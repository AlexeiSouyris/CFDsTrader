//! Índice de Tensión de Chokepoints (ITC, #1119): un puntaje de 0 a 100 por paso estrecho que
//! junta tres desvíos frente al pasado del mismo paso:
//!
//! | Componente | Dato | Más tensión cuando |
//! |---|---|---|
//! | `transits` | tránsitos diarios de IMF PortWatch (`chokepoint_transit_days`) | bajan |
//! | `ais` | cociente buques/mediana del AIS en vivo (`chokepoint_ais_status.ratio`) | baja |
//! | `conflict` | eventos de conflicto de GDELT cerca del paso (`chokepoint_conflict_counts`) | suben |
//!
//! Cada componente da un z-score: `(actual − media de la línea base) / desvío de la línea base`.
//! La contribución es `clamp(signo · z / z_full, 0, 1)` y el puntaje es `100 · Σ peso·contribución /
//! Σ peso` sobre los componentes con dato (los que no tienen dato no cuentan y salen como `None`).
//!
//! - **Solo pasado**: el valor a la hora `t` usa solo filas disponibles hasta `t` (`available_at`
//!   o `computed_at ≤ t`), y la línea base son días anteriores al actual. Sin repintado: datos
//!   nuevos no cambian un valor ya calculado (hay test).
//! - Funciones puras con decimales exactos; pesos, ventanas y bandas en `[chokepoint_tension]` de
//!   `config/analytics.toml`.
//! - Es **descriptivo**: no es una señal, no vota y no va al registro de resultados.

use std::collections::BTreeMap;

use chrono::{DateTime, Duration, NaiveDate, TimeZone, Utc};
use rust_decimal::{Decimal, MathematicalOps};
use serde::Deserialize;

use crate::{ConfigError, section};

/// Qué columna de PortWatch se usa como tránsitos.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TransitField {
    NTotal,
    NTanker,
}

/// Pesos de los tres componentes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Weights {
    pub transits: Decimal,
    pub ais: Decimal,
    pub conflict: Decimal,
}

/// Una banda: desde `from` (incluido) hasta la siguiente.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Band {
    pub name: String,
    pub from: Decimal,
}

/// `[chokepoint_tension]` de `config/analytics.toml`.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TensionConfig {
    /// Pasos (ids de PortWatch) que reciben índice, en el orden en que se muestran.
    pub chokepoints: Vec<String>,
    pub transit_field: TransitField,
    /// Días de PortWatch que forman el valor actual (su promedio).
    pub transit_recent_days: u32,
    /// Días de PortWatch anteriores a esos que forman la línea base.
    pub transit_baseline_days: u32,
    /// Si el último día de PortWatch disponible es más viejo que esto, el componente no cuenta.
    pub transit_max_stale_days: u32,
    /// Días anteriores (el último valor de cada día UTC) de la línea base del AIS.
    pub ais_baseline_days: u32,
    /// El último cociente del AIS cuenta solo si tiene menos de tantas horas.
    pub ais_max_age_hours: u32,
    /// Ídem para GDELT.
    pub conflict_baseline_days: u32,
    pub conflict_max_age_hours: u32,
    /// Mínimo de puntos en una línea base para dar z.
    pub min_baseline: u32,
    /// z con el que un componente llega a su máximo.
    pub z_full: Decimal,
    pub weights: Weights,
    /// Bandas en orden creciente; la primera empieza en 0.
    pub bands: Vec<Band>,
    /// Días de historia diaria (a las 00:00 UTC) que se devuelven.
    pub history_days: u32,
    pub decimals: u32,
    /// Minutos que el gateway guarda la respuesta.
    pub cache_minutes: u32,
}

impl TensionConfig {
    pub fn from_toml(text: &str) -> Result<Self, ConfigError> {
        let c: Self = section(text, "chokepoint_tension")?;
        let bad = |m: &str| Err(ConfigError(format!("[chokepoint_tension] {m}")));
        if c.chokepoints.is_empty() {
            return bad("chokepoints vacío");
        }
        if c.transit_recent_days == 0 || c.transit_baseline_days < 2 {
            return bad("transit_recent_days ≥ 1 y transit_baseline_days ≥ 2");
        }
        if c.ais_baseline_days < 2 || c.conflict_baseline_days < 2 {
            return bad("ais_baseline_days y conflict_baseline_days ≥ 2");
        }
        if c.min_baseline < 2 {
            return bad("min_baseline ≥ 2");
        }
        if c.z_full <= Decimal::ZERO {
            return bad("z_full > 0");
        }
        let w = c.weights;
        let ws = [w.transits, w.ais, w.conflict];
        if ws.iter().any(Decimal::is_sign_negative) || ws.iter().sum::<Decimal>().is_zero() {
            return bad("pesos ≥ 0 con suma > 0");
        }
        if c.bands.is_empty() || !c.bands[0].from.is_zero() {
            return bad("la primera banda empieza en 0");
        }
        if c.bands.windows(2).any(|b| b[0].from >= b[1].from)
            || c.bands.iter().any(|b| b.from > Decimal::ONE_HUNDRED)
        {
            return bad("bandas en orden creciente, hasta 100");
        }
        if c.history_days == 0 || c.history_days > 366 || c.decimals > 4 {
            return bad("history_days en 1..=366 y decimals ≤ 4");
        }
        Ok(c)
    }

    /// Días de calendario que hay que leer hacia atrás desde `now` para la historia entera.
    pub fn load_days(&self) -> u32 {
        let longest =
            (self.transit_recent_days + self.transit_baseline_days + self.transit_max_stale_days)
                .max(self.ais_baseline_days)
                .max(self.conflict_baseline_days);
        longest + self.history_days + 2
    }

    /// Nombre de la banda de un puntaje.
    pub fn band(&self, score: Decimal) -> &str {
        self.bands
            .iter()
            .rev()
            .find(|b| score >= b.from)
            .map_or(self.bands[0].name.as_str(), |b| b.name.as_str())
    }
}

/// Una versión de un día de PortWatch.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TransitObs {
    pub date: NaiveDate,
    pub value: Decimal,
    pub available_at: DateTime<Utc>,
}

/// Una observación con hora (AIS o GDELT).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PointObs {
    pub at: DateTime<Utc>,
    pub value: Decimal,
}

/// Los datos de un paso.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Inputs {
    pub transits: Vec<TransitObs>,
    pub ais: Vec<PointObs>,
    pub conflict: Vec<PointObs>,
}

/// Un componente calculado.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Component {
    /// Valor actual (en PortWatch, el promedio de los días recientes).
    pub value: Decimal,
    pub baseline_mean: Decimal,
    pub baseline_sd: Decimal,
    pub n_baseline: usize,
    pub z: Decimal,
    /// En `[0, 1]`.
    pub contribution: Decimal,
    /// Hora (o fin del último día) del dato actual.
    pub observed_at: DateTime<Utc>,
}

/// El índice de un paso a una hora.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Reading {
    pub at: DateTime<Utc>,
    /// `None` si ningún componente tiene dato.
    pub score: Option<Decimal>,
    pub transits: Option<Component>,
    pub ais: Option<Component>,
    pub conflict: Option<Component>,
}

fn mean(xs: &[Decimal]) -> Decimal {
    xs.iter().sum::<Decimal>() / Decimal::from(xs.len())
}

/// Media y desvío muestral (n − 1). `xs` tiene al menos dos valores.
fn mean_sd(xs: &[Decimal]) -> (Decimal, Decimal) {
    let m = mean(xs);
    let var = xs.iter().map(|x| (x - m) * (x - m)).sum::<Decimal>() / Decimal::from(xs.len() - 1);
    (m, var.sqrt().unwrap_or_default())
}

/// z de `value` frente a `base`; `None` con muestra chica. Desvío cero: z = 0 si es igual.
fn zscore(value: Decimal, base: &[Decimal], min: u32) -> Option<(Decimal, Decimal, Decimal)> {
    if base.len() < (min as usize).max(2) {
        return None;
    }
    let (m, sd) = mean_sd(base);
    let z = if sd > Decimal::ZERO {
        (value - m) / sd
    } else if value == m {
        Decimal::ZERO
    } else {
        return None;
    };
    Some((m, sd, z))
}

fn contribution(z: Decimal, sign: Decimal, z_full: Decimal) -> Decimal {
    (sign * z / z_full).clamp(Decimal::ZERO, Decimal::ONE)
}

fn end_of(d: NaiveDate) -> DateTime<Utc> {
    Utc.from_utc_datetime(&d.and_hms_opt(0, 0, 0).unwrap_or_default()) + Duration::days(1)
}

/// Tránsitos a `t`: la última versión de cada día disponible hasta `t`.
pub fn transit_component(
    obs: &[TransitObs],
    t: DateTime<Utc>,
    cfg: &TensionConfig,
) -> Option<Component> {
    let mut by_date: BTreeMap<NaiveDate, (DateTime<Utc>, Decimal)> = BTreeMap::new();
    for o in obs.iter().filter(|o| o.available_at <= t) {
        if by_date
            .get(&o.date)
            .is_none_or(|(a, _)| o.available_at >= *a)
        {
            by_date.insert(o.date, (o.available_at, o.value));
        }
    }
    let days: Vec<(NaiveDate, Decimal)> = by_date.into_iter().map(|(d, (_, v))| (d, v)).collect();
    let recent_n = cfg.transit_recent_days as usize;
    if days.len() < recent_n {
        return None;
    }
    let (last_date, _) = *days.last()?;
    if t - end_of(last_date) > Duration::days(i64::from(cfg.transit_max_stale_days)) {
        return None;
    }
    let split = days.len() - recent_n;
    let recent: Vec<Decimal> = days[split..].iter().map(|(_, v)| *v).collect();
    let from = split.saturating_sub(cfg.transit_baseline_days as usize);
    let base: Vec<Decimal> = days[from..split].iter().map(|(_, v)| *v).collect();
    let value = mean(&recent);
    let (m, sd, z) = zscore(value, &base, cfg.min_baseline)?;
    Some(Component {
        value,
        baseline_mean: m,
        baseline_sd: sd,
        n_baseline: base.len(),
        z,
        contribution: contribution(z, Decimal::NEGATIVE_ONE, cfg.z_full),
        observed_at: end_of(last_date).min(t),
    })
}

/// AIS o GDELT a `t`: el último valor hasta `t` (de menos de `max_age_hours`) frente al último
/// valor de cada uno de los `baseline_days` días UTC anteriores al día de `t`.
pub fn point_component(
    obs: &[PointObs],
    t: DateTime<Utc>,
    baseline_days: u32,
    max_age_hours: u32,
    sign: Decimal,
    cfg: &TensionConfig,
) -> Option<Component> {
    let past: Vec<&PointObs> = obs.iter().filter(|o| o.at <= t).collect();
    let current = past.iter().max_by_key(|o| o.at)?;
    if t - current.at > Duration::hours(i64::from(max_age_hours)) {
        return None;
    }
    let today = t.date_naive();
    let first = today - Duration::days(i64::from(baseline_days));
    let mut last_of_day: BTreeMap<NaiveDate, (DateTime<Utc>, Decimal)> = BTreeMap::new();
    for o in &past {
        let d = o.at.date_naive();
        if d < first || d >= today {
            continue;
        }
        if last_of_day.get(&d).is_none_or(|(a, _)| o.at >= *a) {
            last_of_day.insert(d, (o.at, o.value));
        }
    }
    // El valor actual no se compara consigo mismo: fuera su día si cayó en la línea base.
    let base: Vec<Decimal> = last_of_day
        .values()
        .filter(|(a, _)| *a != current.at)
        .map(|(_, v)| *v)
        .collect();
    let (m, sd, z) = zscore(current.value, &base, cfg.min_baseline)?;
    Some(Component {
        value: current.value,
        baseline_mean: m,
        baseline_sd: sd,
        n_baseline: base.len(),
        z,
        contribution: contribution(z, sign, cfg.z_full),
        observed_at: current.at,
    })
}

/// El índice de un paso a la hora `t`.
pub fn reading(inputs: &Inputs, t: DateTime<Utc>, cfg: &TensionConfig) -> Reading {
    let transits = transit_component(&inputs.transits, t, cfg);
    let ais = point_component(
        &inputs.ais,
        t,
        cfg.ais_baseline_days,
        cfg.ais_max_age_hours,
        Decimal::NEGATIVE_ONE,
        cfg,
    );
    let conflict = point_component(
        &inputs.conflict,
        t,
        cfg.conflict_baseline_days,
        cfg.conflict_max_age_hours,
        Decimal::ONE,
        cfg,
    );
    let w = cfg.weights;
    let parts = [
        (&transits, w.transits),
        (&ais, w.ais),
        (&conflict, w.conflict),
    ];
    let (num, den) = parts
        .iter()
        .filter(|(_, w)| *w > Decimal::ZERO)
        .filter_map(|(c, w)| c.as_ref().map(|c| (c.contribution * w, *w)))
        .fold((Decimal::ZERO, Decimal::ZERO), |(n, d), (a, b)| {
            (n + a, d + b)
        });
    let score = (den > Decimal::ZERO).then(|| {
        (Decimal::ONE_HUNDRED * num / den)
            .round_dp(cfg.decimals)
            .normalize()
    });
    Reading {
        at: t,
        score,
        transits,
        ais,
        conflict,
    }
}

/// Las horas de la historia: las 00:00 UTC de los últimos `history_days` días, hasta `now`.
pub fn history_times(now: DateTime<Utc>, cfg: &TensionConfig) -> Vec<DateTime<Utc>> {
    let today = end_of(now.date_naive()) - Duration::days(1);
    (0..i64::from(cfg.history_days))
        .rev()
        .map(|k| today - Duration::days(k))
        .filter(|t| *t <= now)
        .collect()
}

/// Cambio del puntaje en 24 h (`None` si falta alguno de los dos).
pub fn change_24h(inputs: &Inputs, now: DateTime<Utc>, cfg: &TensionConfig) -> Option<Decimal> {
    let a = reading(inputs, now, cfg).score?;
    let b = reading(inputs, now - Duration::hours(24), cfg).score?;
    Some((a - b).normalize())
}

#[cfg(test)]
mod tests {
    use super::*;
    use rust_decimal::dec;

    const ANALYTICS: &str = include_str!("../../../../config/analytics.toml");

    fn cfg() -> TensionConfig {
        TensionConfig::from_toml(ANALYTICS).unwrap()
    }

    fn at(d: u32, h: u32) -> DateTime<Utc> {
        Utc.with_ymd_and_hms(2026, 10, 1, h, 0, 0).unwrap() + Duration::days(i64::from(d))
    }

    fn date(d: u32) -> NaiveDate {
        at(d, 0).date_naive()
    }

    fn wiggle(k: u32) -> Decimal {
        Decimal::from(k % 5) - dec!(2)
    }

    /// 80 días de PortWatch alrededor de 40 tránsitos (publicados con 3 días de atraso) y
    /// conflicto y AIS diarios estables, con algo de ruido determinístico.
    fn calm() -> Inputs {
        Inputs {
            transits: (0..80)
                .map(|k| TransitObs {
                    date: date(k),
                    value: dec!(40) + wiggle(k),
                    available_at: at(k + 3, 6),
                })
                .collect(),
            ais: (0..83)
                .flat_map(|k| {
                    [6, 18].map(|h| PointObs {
                        at: at(k, h),
                        value: Decimal::ONE + wiggle(k + h) / dec!(20),
                    })
                })
                .collect(),
            conflict: (0..83)
                .map(|k| PointObs {
                    at: at(k, 12),
                    value: dec!(10) + wiggle(k),
                })
                .collect(),
        }
    }

    #[test]
    fn config_is_valid_and_rejects_nonsense() {
        let c = cfg();
        assert_eq!(c.chokepoints[0], "chokepoint6");
        assert_eq!(c.band(Decimal::ZERO), c.bands[0].name);
        assert_eq!(c.band(Decimal::ONE_HUNDRED), c.bands.last().unwrap().name);
        let broken = ANALYTICS.replace("z_full = \"3\"", "z_full = \"0\"");
        assert_ne!(broken, ANALYTICS);
        assert!(TensionConfig::from_toml(&broken).is_err());
        assert!(TensionConfig::from_toml("[x]\n").is_err());
    }

    #[test]
    fn calm_inputs_give_a_low_score_with_all_components() {
        let r = reading(&calm(), at(83, 0), &cfg());
        assert!(r.transits.is_some() && r.ais.is_some() && r.conflict.is_some());
        let s = r.score.unwrap();
        assert!(s < dec!(25), "score {s}");
    }

    #[test]
    fn falling_transits_and_more_conflict_raise_the_score() {
        let mut x = calm();
        for o in x.transits.iter_mut().filter(|o| o.date >= date(73)) {
            o.value = dec!(20);
        }
        for o in x.conflict.iter_mut().filter(|o| o.at >= at(82, 0)) {
            o.value = dec!(40);
        }
        for o in x.ais.iter_mut().filter(|o| o.at >= at(82, 0)) {
            o.value = dec!(0.3);
        }
        let r = reading(&x, at(83, 0), &cfg());
        assert!(r.transits.as_ref().unwrap().z < dec!(-3));
        assert!(r.conflict.as_ref().unwrap().z > dec!(3));
        assert_eq!(r.score, Some(Decimal::ONE_HUNDRED));
    }

    #[test]
    fn no_data_or_short_baseline_gives_none() {
        let r = reading(&Inputs::default(), at(10, 0), &cfg());
        assert_eq!(r.score, None);
        let mut short = calm();
        short.transits.truncate(10);
        short.ais.clear();
        short.conflict.clear();
        assert_eq!(reading(&short, at(14, 0), &cfg()).score, None);
    }

    #[test]
    fn stale_sources_do_not_count() {
        let c = cfg();
        let late = at(83, 0) + Duration::days(i64::from(c.transit_max_stale_days) + 10);
        let r = reading(&calm(), late, &c);
        assert!(r.transits.is_none() && r.ais.is_none() && r.conflict.is_none());
        assert_eq!(r.score, None);
    }

    #[test]
    fn a_missing_component_renormalizes_the_weights() {
        let mut x = calm();
        for o in x.conflict.iter_mut().filter(|o| o.at >= at(82, 0)) {
            o.value = dec!(400);
        }
        let all = reading(&x, at(83, 0), &cfg()).score.unwrap();
        x.ais.clear();
        x.transits.clear();
        let r = reading(&x, at(83, 0), &cfg());
        assert!(r.ais.is_none() && r.transits.is_none());
        // Solo el conflicto, saturado: 100, no 30.
        assert_eq!(r.score, Some(Decimal::ONE_HUNDRED));
        assert!(all < Decimal::ONE_HUNDRED);
    }

    /// Sin repintado: el valor a una hora ya pasada no cambia con datos que llegan después, ni
    /// con revisiones de PortWatch publicadas después.
    #[test]
    fn never_repaints() {
        let c = cfg();
        let base = calm();
        let times: Vec<DateTime<Utc>> = (60..83).map(|d| at(d, 0)).collect();
        let before: Vec<Reading> = times.iter().map(|t| reading(&base, *t, &c)).collect();
        let mut more = base.clone();
        // Revisión del día 70, publicada el día 90.
        more.transits.push(TransitObs {
            date: date(70),
            value: Decimal::ZERO,
            available_at: at(90, 0),
        });
        for k in 83..100 {
            more.transits.push(TransitObs {
                date: date(k),
                value: dec!(5),
                available_at: at(k + 3, 6),
            });
            more.conflict.push(PointObs {
                at: at(k, 12),
                value: dec!(500),
            });
            more.ais.push(PointObs {
                at: at(k, 6),
                value: Decimal::ZERO,
            });
        }
        let after: Vec<Reading> = times.iter().map(|t| reading(&more, *t, &c)).collect();
        assert_eq!(before, after);
    }

    /// El valor a una hora no ve nada posterior, ni por un segundo.
    #[test]
    fn nothing_after_t_is_used() {
        let c = cfg();
        let mut x = calm();
        let t = at(83, 0);
        let r0 = reading(&x, t, &c);
        x.conflict.push(PointObs {
            at: t + Duration::seconds(1),
            value: dec!(999),
        });
        assert_eq!(reading(&x, t, &c), r0);
    }

    #[test]
    fn history_is_daily_and_ends_today() {
        let c = cfg();
        let h = history_times(at(83, 15), &c);
        assert_eq!(h.len(), c.history_days as usize);
        assert_eq!(*h.last().unwrap(), at(83, 0));
        assert!(h.windows(2).all(|w| w[1] - w[0] == Duration::days(1)));
        assert!(change_24h(&calm(), at(82, 12), &c).is_some());
    }
}
