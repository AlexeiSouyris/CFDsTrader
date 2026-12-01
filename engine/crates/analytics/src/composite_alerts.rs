//! Alertas compuestas (#1121): reglas de `config/composite_alerts.toml` que son un **Y** de
//! condiciones sobre series que el motor ya calcula (ITC, estado de los pasos según el AIS,
//! movimiento del día en ATR, nivel del VIX, sorpresa del calendario).
//!
//! - Cada condición compara el último valor **cerrado o publicado** hasta la hora de la evaluación
//!   (lo arma el gateway) con un umbral. Sin valor, la condición no se cumple: nunca se inventa.
//! - Una regla dispara un **aviso** cuando todas sus condiciones se cumplen y pasó `cooldown_hours`
//!   desde su último aviso. La salida es solo un aviso (toast, notificación del navegador y una
//!   entrada en el Diario): **nunca una orden**.
//! - Funciones puras, decimales exactos.

use cfds_indicators::atr::{Hlc, wilder_atr};
use chrono::{DateTime, Duration, Utc};
use rust_decimal::Decimal;
use serde::Deserialize;

/// Error de `config/composite_alerts.toml`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AlertsConfigError(pub String);

impl std::fmt::Display for AlertsConfigError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "config/composite_alerts.toml inválida: {}", self.0)
    }
}

impl std::error::Error for AlertsConfigError {}

/// Comparación de una condición.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Op {
    Lt,
    Le,
    Gt,
    Ge,
    Eq,
    Ne,
}

impl Op {
    pub fn symbol(self) -> &'static str {
        match self {
            Op::Lt => "<",
            Op::Le => "≤",
            Op::Gt => ">",
            Op::Ge => "≥",
            Op::Eq => "=",
            Op::Ne => "≠",
        }
    }
}

/// Componente del ITC.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TensionPart {
    Transits,
    Ais,
    Conflict,
}

/// De qué serie sale el valor de una condición.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(tag = "series", rename_all = "snake_case")]
pub enum Series {
    /// Puntaje 0–100 del ITC de un paso.
    ItcScore { chokepoint: String },
    /// z de un componente del ITC.
    ItcZ {
        chokepoint: String,
        component: TensionPart,
    },
    /// Estado del paso según el AIS (`normal`, `reducido`, `casi_cerrado`, `sin_datos`).
    ChokepointState { chokepoint: String },
    /// (cierre − cierre anterior) / ATR anterior, del último día cerrado de un futuro.
    AtrMove { instrument: String },
    /// Último cierre publicado del VIX.
    VixLevel,
    /// Sorpresa (dato real − consenso) de un evento publicado en las últimas `within_hours`.
    CalendarSurprise {
        event: String,
        country: String,
        within_hours: u32,
    },
}

/// Una condición: serie, comparación y umbral (número, o estado para `chokepoint_state`).
/// (`flatten` no admite `deny_unknown_fields`: un campo mal escrito falta y da error igual.)
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct Condition {
    #[serde(flatten)]
    pub series: Series,
    pub op: Op,
    pub value: String,
}

/// Una regla: Y de sus condiciones.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Rule {
    pub id: String,
    pub name: String,
    pub conditions: Vec<Condition>,
}

/// `config/composite_alerts.toml`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AlertsConfig {
    pub every_minutes: u32,
    pub cooldown_hours: u32,
    pub events_limit: u32,
    pub atr_period: usize,
    /// Fuente de las velas diarias de futuros (`futures_bars_1d.source`).
    pub atr_source: String,
    /// Días de velas diarias que se leen para el ATR.
    pub load_days: u32,
    /// Un valor más viejo que esto (cierre, VIX) no cuenta.
    pub max_age_hours: u32,
    pub rules: Vec<Rule>,
}

const STATES: [&str; 4] = ["normal", "reducido", "casi_cerrado", "sin_datos"];

impl AlertsConfig {
    pub fn from_toml(text: &str) -> Result<Self, AlertsConfigError> {
        #[derive(Deserialize)]
        #[serde(deny_unknown_fields)]
        struct Raw {
            composite_alerts: Section,
            #[serde(default)]
            rule: Vec<Rule>,
        }
        #[derive(Deserialize)]
        #[serde(deny_unknown_fields)]
        struct Section {
            every_minutes: u32,
            cooldown_hours: u32,
            events_limit: u32,
            atr_period: usize,
            atr_source: String,
            load_days: u32,
            max_age_hours: u32,
        }
        let bad = |m: String| Err(AlertsConfigError(m));
        let raw: Raw = toml::from_str(text).map_err(|e| AlertsConfigError(e.to_string()))?;
        let s = raw.composite_alerts;
        if s.every_minutes == 0 || s.cooldown_hours == 0 || s.events_limit == 0 {
            return bad("every_minutes, cooldown_hours y events_limit > 0".into());
        }
        if s.atr_period < 2 || (s.load_days as usize) < s.atr_period + 2 || s.max_age_hours == 0 {
            return bad("atr_period ≥ 2, load_days > atr_period + 1 y max_age_hours > 0".into());
        }
        let mut ids: Vec<&str> = vec![];
        for r in &raw.rule {
            if r.id.is_empty()
                || !r
                    .id
                    .chars()
                    .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_')
            {
                return bad(format!("id de regla inválido: {:?}", r.id));
            }
            if ids.contains(&r.id.as_str()) {
                return bad(format!("id de regla repetido: {}", r.id));
            }
            ids.push(&r.id);
            if r.name.is_empty() || r.conditions.is_empty() {
                return bad(format!("{}: nombre y al menos una condición", r.id));
            }
            for c in &r.conditions {
                let is_state = matches!(c.series, Series::ChokepointState { .. });
                if is_state {
                    if !matches!(c.op, Op::Eq | Op::Ne) || !STATES.contains(&c.value.as_str()) {
                        return bad(format!(
                            "{}: chokepoint_state solo con eq/ne y un estado",
                            r.id
                        ));
                    }
                } else if matches!(c.op, Op::Eq | Op::Ne) || c.value.parse::<Decimal>().is_err() {
                    return bad(format!(
                        "{}: condición numérica con lt/le/gt/ge y número",
                        r.id
                    ));
                }
            }
        }
        Ok(Self {
            every_minutes: s.every_minutes,
            cooldown_hours: s.cooldown_hours,
            events_limit: s.events_limit,
            atr_period: s.atr_period,
            atr_source: s.atr_source,
            load_days: s.load_days,
            max_age_hours: s.max_age_hours,
            rules: raw.rule,
        })
    }
}

/// El valor observado de una condición.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Observed {
    Num(Decimal),
    State(String),
}

/// Resultado de una condición: su valor (o `None` si no hay) y si se cumple.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ConditionResult {
    pub observed: Option<Observed>,
    pub met: bool,
}

/// ¿Se cumple la condición con este valor? Sin valor, no.
pub fn check(c: &Condition, observed: Option<&Observed>) -> bool {
    match observed {
        Some(Observed::Num(x)) => {
            let Ok(v) = c.value.parse::<Decimal>() else {
                return false;
            };
            match c.op {
                Op::Lt => *x < v,
                Op::Le => *x <= v,
                Op::Gt => *x > v,
                Op::Ge => *x >= v,
                Op::Eq | Op::Ne => false,
            }
        }
        Some(Observed::State(s)) => match c.op {
            Op::Eq => *s == c.value,
            Op::Ne => *s != c.value,
            _ => false,
        },
        None => false,
    }
}

/// Evalúa una regla con un valor por condición (en el mismo orden). La regla se cumple si todas.
pub fn evaluate(rule: &Rule, observed: &[Option<Observed>]) -> (bool, Vec<ConditionResult>) {
    let results: Vec<ConditionResult> = rule
        .conditions
        .iter()
        .enumerate()
        .map(|(i, c)| {
            let o = observed.get(i).cloned().flatten();
            ConditionResult {
                met: check(c, o.as_ref()),
                observed: o,
            }
        })
        .collect();
    let all = !results.is_empty() && results.iter().all(|r| r.met);
    (all, results)
}

/// ¿Va un aviso nuevo? Si la regla se cumple y su último aviso (si hubo) tiene `cooldown_hours`
/// o más.
pub fn should_fire(
    met: bool,
    last_fired: Option<DateTime<Utc>>,
    now: DateTime<Utc>,
    cooldown_hours: u32,
) -> bool {
    met && last_fired.is_none_or(|t| now - t >= Duration::hours(i64::from(cooldown_hours)))
}

/// Una vela diaria cerrada: alto, bajo y cierre.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DayBar {
    pub high: Decimal,
    pub low: Decimal,
    pub close: Decimal,
}

impl Hlc for DayBar {
    fn high(&self) -> Decimal {
        self.high
    }
    fn low(&self) -> Decimal {
        self.low
    }
    fn close(&self) -> Decimal {
        self.close
    }
}

/// Movimiento del último día cerrado en ATR: `(c_t − c_{t−1}) / ATR_{t−1}`, con el ATR de Wilder
/// de `cfds_indicators` (el mismo de siempre) hasta el día anterior: el movimiento se mide contra
/// lo que se sabía antes. `bars` = días cerrados, del más viejo al más nuevo. `None` sin
/// calentamiento o con ATR cero.
pub fn atr_move(bars: &[DayBar], period: usize) -> Option<Decimal> {
    let last = bars.len().checked_sub(1)?;
    if period == 0 || last == 0 {
        return None;
    }
    let atr = wilder_atr(&bars[..last], period)
        .last()
        .copied()
        .flatten()?;
    if atr.is_zero() {
        return None;
    }
    Some(((bars[last].close - bars[last - 1].close) / atr).round_dp(3))
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::TimeZone;
    use rust_decimal::dec;

    const CONFIG: &str = include_str!("../../../../config/composite_alerts.toml");

    fn cfg() -> AlertsConfig {
        AlertsConfig::from_toml(CONFIG).unwrap()
    }

    #[test]
    fn repo_config_is_valid_and_rejects_nonsense() {
        let c = cfg();
        assert!(!c.rules.is_empty());
        assert!(c.rules[0].conditions.len() >= 2);
        for (from, to) in [
            ("cooldown_hours = 24", "cooldown_hours = 0"),
            ("op = \"lt\"", "op = \"eq\""),
        ] {
            let bad = CONFIG.replacen(from, to, 1);
            assert_ne!(bad, CONFIG, "{from}");
            assert!(AlertsConfig::from_toml(&bad).is_err(), "{to}");
        }
        let unknown = format!(
            "{CONFIG}\n[[rule]]\nid = \"x\"\nname = \"x\"\nconditions = [{{ series = \"oro\", op = \"gt\", value = \"1\" }}]\n"
        );
        assert!(AlertsConfig::from_toml(&unknown).is_err());
    }

    #[test]
    fn all_conditions_must_hold_and_missing_values_never_do() {
        let rule = &cfg().rules[0];
        let n = rule.conditions.len();
        // Valores que cumplen cada condición del repo: los armamos desde el umbral.
        let meet: Vec<Option<Observed>> = rule
            .conditions
            .iter()
            .map(|c| {
                let v: Decimal = c.value.parse().unwrap();
                Some(Observed::Num(match c.op {
                    Op::Lt | Op::Le => v - Decimal::ONE,
                    _ => v + Decimal::ONE,
                }))
            })
            .collect();
        assert!(evaluate(rule, &meet).0);
        let mut one_missing = meet.clone();
        one_missing[n - 1] = None;
        let (met, res) = evaluate(rule, &one_missing);
        assert!(!met);
        assert!(!res[n - 1].met && res[0].met);
    }

    #[test]
    fn states_compare_by_name() {
        let c = Condition {
            series: Series::ChokepointState {
                chokepoint: "chokepoint6".into(),
            },
            op: Op::Ne,
            value: "normal".into(),
        };
        assert!(check(&c, Some(&Observed::State("reducido".into()))));
        assert!(!check(&c, Some(&Observed::State("normal".into()))));
        assert!(!check(&c, Some(&Observed::Num(dec!(1)))));
    }

    #[test]
    fn cooldown_limits_repeats() {
        let t = Utc.with_ymd_and_hms(2026, 12, 1, 12, 0, 0).unwrap();
        assert!(should_fire(true, None, t, 24));
        assert!(!should_fire(false, None, t, 24));
        assert!(!should_fire(true, Some(t - Duration::hours(23)), t, 24));
        assert!(should_fire(true, Some(t - Duration::hours(24)), t, 24));
    }

    #[test]
    fn atr_move_uses_the_atr_known_before_the_last_day() {
        // Días de rango 2 sin gaps: ATR = 2. El último cierra 3 arriba: 1,5 ATR.
        let day = |high, low, close| DayBar { high, low, close };
        let mut bars: Vec<DayBar> = (0..20)
            .map(|_| day(dec!(101), dec!(99), dec!(100)))
            .collect();
        bars.push(day(dec!(104), dec!(100), dec!(103)));
        assert_eq!(atr_move(&bars, 14), Some(dec!(1.5)));
        assert_eq!(atr_move(&bars[..10], 14), None);
        let flat: Vec<_> = (0..20).map(|_| day(dec!(1), dec!(1), dec!(1))).collect();
        assert_eq!(atr_move(&flat, 14), None);
    }
}
