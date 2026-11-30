//! Niveles de sesión y flujo **estimado** desde velas (#967; lecciones 11.5 a 11.7 de la
//! Academia). Solo informativo: no suma al puntaje ni es señal. Parámetros en
//! `config/session_flow.toml`; la sesión es la de `config/sessions.toml` (hora local de la bolsa,
//! feriados incluidos), y todo instante va en UTC.
//!
//! ```text
//! sesión del día D      [apertura, cierre) de D (Session::hours); sesión anterior = el último día
//!                       hábil antes de D que tuvo sesión (salta fines de semana y feriados)
//! ORB                   máx. y mín. de las velas de [apertura, apertura + opening_range_minutes)
//! IB (initial balance)  máx. y mín. de las velas de [apertura, apertura + initial_balance_minutes)
//! overnight (ON)        máx. y mín. de las velas de [cierre anterior, apertura) (las que haya)
//! día anterior (PD)     máx. y mín. de las velas de la sesión anterior
//! área de valor PD      POC, VAH y VAL del perfil de la sesión anterior (crate::profile), con el
//!                       casillero de su primera vela; solo si todas traen volumen
//! existe desde          el fin de su ventana: nadie lo ve antes de que cierre su última vela
//!
//! delta estimado de t   V × (2C − H − L) ÷ (H − L); 0 si H = L; sin volumen, no hay
//! delta acumulado       suma del delta estimado desde la apertura de D; fuera de la sesión, no hay
//! toque de t a L        L ya existía al empezar t y mínimo − tol ≤ L ≤ máximo + tol,
//!                       tol = touch_tolerance_atr × ATR[t]
//! agotamiento en t      t toca L; las últimas exhaustion_bars velas de la sesión tienen delta
//!                       estimado del mismo signo y cada |delta| es menor que el anterior;
//!                       vendedor: deltas < 0 y cierre de t ≥ L (L hace de soporte);
//!                       comprador: deltas > 0 y cierre de t ≤ L
//! divergencia en t      t confirma un pivote P2 (crate cfds-patterns, N velas) y el pivote
//!                       anterior del mismo tipo P1 también es de la sesión de D;
//!                       bajista: máx. P2 > máx. P1 y acumulado(P2) < acumulado(P1);
//!                       alcista: mín. P2 < mín. P1 y acumulado(P2) > acumulado(P1)
//! ```
//!
//! Reglas:
//! - Solo velas cerradas. Funciones puras: con más velas, lo que ya existía no cambia (no hay
//!   repintado; hay test).
//! - Datos faltantes: ORB, IB y el día anterior necesitan **todas** sus velas (sin una, no hay
//!   nivel: no se inventa); el overnight usa las que haya (el futuro tiene la pausa diaria y el fin
//!   de semana) y sin ninguna no hay.
//! - El delta estimado **no es delta**: el delta real necesita cada operación con su lado
//!   (comprador o vendedor agresor). Desde una vela solo se reparte el volumen según dónde cerró.

use std::collections::BTreeMap;
use std::str::FromStr;

use cfds_core::{Candle, InstrumentId, decimal_str};
use cfds_market_data::Session;
use cfds_patterns::{PivotKind, confirmed_pivots};
use chrono::{DateTime, NaiveDate, TimeDelta, Utc};
use rust_decimal::Decimal;
use serde::{Deserialize, Serialize};

use crate::profile::{ProfileBuilder, bin_width};

/// Días hacia atrás donde se busca la sesión anterior (feriados largos incluidos).
const PRIOR_SEARCH_DAYS: u64 = 10;

/// `config/session_flow.toml`, validado al cargar.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SessionFlowConfig {
    pub opening_range_minutes: u32,
    pub initial_balance_minutes: u32,
    pub value_area: Decimal,
    pub profile_bin_fraction: Decimal,
    pub ticks: BTreeMap<InstrumentId, Decimal>,
    pub touch_tolerance_atr: Decimal,
    pub exhaustion_bars: usize,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Raw {
    session_levels: RawLevels,
    flow: RawFlow,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RawLevels {
    opening_range_minutes: u32,
    initial_balance_minutes: u32,
    value_area: String,
    profile_bin_fraction: String,
    ticks: BTreeMap<String, String>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RawFlow {
    touch_tolerance_atr: String,
    exhaustion_bars: usize,
}

fn positive(name: &str, s: &str) -> Result<Decimal, String> {
    let d = Decimal::from_str(s).map_err(|e| format!("{name}: {e}"))?;
    if d <= Decimal::ZERO {
        return Err(format!("{name} tiene que ser mayor que 0"));
    }
    Ok(d)
}

impl SessionFlowConfig {
    pub fn from_toml(text: &str) -> Result<Self, String> {
        let raw: Raw = toml::from_str(text).map_err(|e| e.to_string())?;
        let l = raw.session_levels;
        if l.opening_range_minutes == 0 || l.initial_balance_minutes == 0 {
            return Err("session_levels: los minutos tienen que ser mayores que 0".into());
        }
        let value_area = positive("session_levels.value_area", &l.value_area)?;
        if value_area > Decimal::ONE {
            return Err("session_levels.value_area tiene que estar en (0, 1]".into());
        }
        let mut ticks = BTreeMap::new();
        for (id, t) in l.ticks {
            let id = id
                .parse::<InstrumentId>()
                .map_err(|e| format!("session_levels.ticks: {e}"))?;
            ticks.insert(id, positive("session_levels.ticks", &t)?);
        }
        if raw.flow.exhaustion_bars < 2 {
            return Err("flow.exhaustion_bars tiene que ser ≥ 2".into());
        }
        Ok(Self {
            opening_range_minutes: l.opening_range_minutes,
            initial_balance_minutes: l.initial_balance_minutes,
            value_area,
            profile_bin_fraction: positive(
                "session_levels.profile_bin_fraction",
                &l.profile_bin_fraction,
            )?,
            ticks,
            touch_tolerance_atr: positive(
                "flow.touch_tolerance_atr",
                &raw.flow.touch_tolerance_atr,
            )?,
            exhaustion_bars: raw.flow.exhaustion_bars,
        })
    }
}

/// Qué nivel de sesión es.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SessionLevelKind {
    /// Máximo del rango de apertura.
    OrHigh,
    OrLow,
    /// Máximo del initial balance.
    IbHigh,
    IbLow,
    /// Máximo del overnight.
    OnHigh,
    OnLow,
    /// Máximo del día anterior.
    PdHigh,
    PdLow,
    /// Borde de arriba del área de valor del día anterior.
    PdVah,
    /// POC del día anterior.
    PdPoc,
    /// Borde de abajo del área de valor del día anterior.
    PdVal,
}

/// Un nivel: su precio, desde dónde se mide y desde cuándo existe.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SessionLevel {
    pub kind: SessionLevelKind,
    #[serde(with = "decimal_str")]
    pub price: Decimal,
    /// Inicio de la ventana de velas que lo forma.
    pub window_start: DateTime<Utc>,
    /// Fin de esa ventana: el nivel existe desde acá (nunca antes).
    pub exists_from: DateTime<Utc>,
}

/// Los niveles de la sesión de un día.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SessionLevels {
    pub day: NaiveDate,
    pub open: DateTime<Utc>,
    pub close: DateTime<Utc>,
    /// La sesión anterior (día local y su apertura y cierre), si el calendario la cubre.
    pub prior: Option<(NaiveDate, DateTime<Utc>, DateTime<Utc>)>,
    /// Ordenados por `exists_from` y tipo.
    pub levels: Vec<SessionLevel>,
}

/// La última sesión antes de `day`, o `None` si el calendario no la cubre.
pub fn prior_session(
    session: &Session,
    day: NaiveDate,
) -> Option<(NaiveDate, DateTime<Utc>, DateTime<Utc>)> {
    let mut d = day;
    for _ in 0..PRIOR_SEARCH_DAYS {
        d = d.pred_opt()?;
        if let Some((open, close)) = session.hours(d)? {
            return Some((d, open, close));
        }
    }
    None
}

/// Las velas con inicio en `[from, to)`, solo si están **todas** (una por cada paso de `tf`).
fn complete_window(
    candles: &[Candle],
    from: DateTime<Utc>,
    to: DateTime<Utc>,
    tf: TimeDelta,
) -> Option<&[Candle]> {
    let a = candles.partition_point(|c| c.start < from);
    let b = candles.partition_point(|c| c.start < to);
    let w = &candles[a..b];
    let expected = (to - from).num_seconds() / tf.num_seconds().max(1);
    let complete = !w.is_empty()
        && i64::try_from(w.len()).ok() == Some(expected)
        && w.iter()
            .zip(0..)
            .all(|(c, k)| c.start == from + tf * k && c.end() <= to);
    complete.then_some(w)
}

fn extremes(w: &[Candle]) -> Option<(Decimal, Decimal)> {
    w.iter().fold(None, |acc, c| match acc {
        None => Some((c.high, c.low)),
        Some((h, l)) => Some((h.max(c.high), l.min(c.low))),
    })
}

fn push_pair(
    out: &mut Vec<SessionLevel>,
    (high, low): (SessionLevelKind, SessionLevelKind),
    (h, l): (Decimal, Decimal),
    window_start: DateTime<Utc>,
    exists_from: DateTime<Utc>,
) {
    for (kind, price) in [(high, h), (low, l)] {
        out.push(SessionLevel {
            kind,
            price,
            window_start,
            exists_from,
        });
    }
}

/// Niveles de la sesión de `day` con las velas **cerradas** de `candles` (un solo timeframe, en
/// orden). `tick` es el del futuro del instrumento (`ticks` de la config). `None` si ese día no
/// hay sesión o el calendario no lo cubre. Un nivel sin sus velas no sale.
pub fn session_levels(
    candles: &[Candle],
    session: &Session,
    day: NaiveDate,
    tick: Decimal,
    cfg: &SessionFlowConfig,
) -> Option<SessionLevels> {
    use SessionLevelKind as K;
    let (open, close) = session.hours(day)??;
    let prior = prior_session(session, day);
    let mut levels = Vec::new();
    if let Some(tf) = candles.first().map(|c| c.timeframe.duration()) {
        if let Some((_, p_open, p_close)) = prior {
            if let Some(w) = complete_window(candles, p_open, p_close, tf) {
                if let Some(hl) = extremes(w) {
                    push_pair(&mut levels, (K::PdHigh, K::PdLow), hl, p_open, p_close);
                }
                let volumes: Option<Vec<Decimal>> = w.iter().map(|c| c.volume).collect();
                if let Some(volumes) = volumes {
                    let mut b =
                        ProfileBuilder::new(bin_width(w[0].open, cfg.profile_bin_fraction, tick));
                    for (c, v) in w.iter().zip(volumes) {
                        b.add(c.high, c.low, v);
                    }
                    if let Some(p) = b.profile(cfg.value_area) {
                        for (kind, price) in
                            [(K::PdVah, p.vah), (K::PdPoc, p.poc), (K::PdVal, p.val)]
                        {
                            levels.push(SessionLevel {
                                kind,
                                price,
                                window_start: p_open,
                                exists_from: p_close,
                            });
                        }
                    }
                }
            }
            let a = candles.partition_point(|c| c.start < p_close);
            let b = candles.partition_point(|c| c.start < open);
            let night: Vec<Candle> = candles[a..b]
                .iter()
                .filter(|c| c.end() <= open)
                .cloned()
                .collect();
            if let Some(hl) = extremes(&night) {
                push_pair(&mut levels, (K::OnHigh, K::OnLow), hl, p_close, open);
            }
        }
        for (minutes, kinds) in [
            (cfg.opening_range_minutes, (K::OrHigh, K::OrLow)),
            (cfg.initial_balance_minutes, (K::IbHigh, K::IbLow)),
        ] {
            let end = open + TimeDelta::minutes(i64::from(minutes));
            if end <= close
                && let Some(hl) = complete_window(candles, open, end, tf).and_then(extremes)
            {
                push_pair(&mut levels, kinds, hl, open, end);
            }
        }
    }
    levels.sort_by_key(|l| (l.exists_from, l.kind));
    Some(SessionLevels {
        day,
        open,
        close,
        prior,
        levels,
    })
}

/// Delta estimado de una vela: `V × (2C − H − L) ÷ (H − L)`, a 2 decimales; 0 si no tuvo rango;
/// `None` sin volumen. **No es el delta real** (ver el módulo).
pub fn estimated_delta(c: &Candle) -> Option<Decimal> {
    let v = c.volume?;
    let range = c.high - c.low;
    if range <= Decimal::ZERO {
        return Some(Decimal::ZERO);
    }
    let share = (Decimal::TWO * c.close - c.high - c.low).checked_div(range)?;
    Some((v * share).round_dp(2))
}

/// Qué lado se agota.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Exhaustion {
    /// Deltas negativos cada vez más chicos en un soporte.
    Sellers,
    /// Deltas positivos cada vez más chicos en una resistencia.
    Buyers,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Divergence {
    Bearish,
    Bullish,
}

/// Lo que dice el flujo estimado al cierre de una vela.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FlowBar {
    #[serde(with = "decimal_str::option")]
    pub est_delta: Option<Decimal>,
    /// Acumulado desde la apertura de la sesión del día; fuera de la sesión, `None`.
    #[serde(with = "decimal_str::option")]
    pub cum_delta: Option<Decimal>,
    /// Niveles que la vela tocó (ya existían al empezar la vela).
    pub touched: Vec<SessionLevelKind>,
    pub exhaustion: Option<Exhaustion>,
    pub divergence: Option<Divergence>,
}

/// El flujo estimado de cada vela de `candles` (las mismas con que se armaron `levels`), con el
/// ATR alineado (`atr`) y la fuerza de los pivotes (`pivot_strength`, la de
/// `config/patterns.toml`). Función pura: lo de la vela `t` solo usa velas hasta `t`.
pub fn session_flow(
    candles: &[Candle],
    atr: &[Option<Decimal>],
    levels: &SessionLevels,
    pivot_strength: usize,
    cfg: &SessionFlowConfig,
) -> Vec<FlowBar> {
    let in_session = |c: &Candle| c.start >= levels.open && c.end() <= levels.close;
    let est: Vec<Option<Decimal>> = candles.iter().map(estimated_delta).collect();
    let mut cum: Vec<Option<Decimal>> = Vec::with_capacity(candles.len());
    let mut acc = Some(Decimal::ZERO);
    for (c, d) in candles.iter().zip(&est) {
        if in_session(c) {
            acc = acc.zip(*d).map(|(a, d)| a + d);
            cum.push(acc);
        } else {
            cum.push(None);
        }
    }
    let pivots = confirmed_pivots(candles, pivot_strength);
    let k = cfg.exhaustion_bars;
    let mut out = Vec::with_capacity(candles.len());
    for (t, c) in candles.iter().enumerate() {
        let tol = atr
            .get(t)
            .copied()
            .flatten()
            .map(|a| a * cfg.touch_tolerance_atr);
        let touched: Vec<(SessionLevelKind, Decimal)> = match tol {
            Some(tol) if in_session(c) => levels
                .levels
                .iter()
                .filter(|l| l.exists_from <= c.start)
                .filter(|l| c.low - tol <= l.price && l.price <= c.high + tol)
                .map(|l| (l.kind, l.price))
                .collect(),
            _ => Vec::new(),
        };
        let exhaustion = exhaustion_at(candles, &est, t, k, in_session).and_then(|side| {
            let fits = |p: Decimal| match side {
                Exhaustion::Sellers => c.close >= p,
                Exhaustion::Buyers => c.close <= p,
            };
            touched.iter().any(|(_, p)| fits(*p)).then_some(side)
        });
        let divergence = pivots
            .iter()
            .enumerate()
            .filter(|(_, p)| p.confirmed_at == t && in_session(&candles[p.index]))
            .find_map(|(j, p2)| {
                let p1 = pivots[..j].iter().rev().find(|q| q.kind == p2.kind)?;
                if !in_session(&candles[p1.index]) {
                    return None;
                }
                let (c1, c2) = (cum[p1.index]?, cum[p2.index]?);
                match p2.kind {
                    PivotKind::High => {
                        (p2.price > p1.price && c2 < c1).then_some(Divergence::Bearish)
                    }
                    PivotKind::Low => {
                        (p2.price < p1.price && c2 > c1).then_some(Divergence::Bullish)
                    }
                }
            });
        out.push(FlowBar {
            est_delta: est[t],
            cum_delta: cum[t],
            touched: touched.into_iter().map(|(k, _)| k).collect(),
            exhaustion,
            divergence,
        });
    }
    out
}

/// Si las últimas `k` velas hasta `t` (todas de la sesión) tienen delta estimado del mismo signo
/// y cada vez más chico en valor absoluto: qué lado se agota.
fn exhaustion_at(
    candles: &[Candle],
    est: &[Option<Decimal>],
    t: usize,
    k: usize,
    in_session: impl Fn(&Candle) -> bool,
) -> Option<Exhaustion> {
    let first = (t + 1).checked_sub(k)?;
    if !candles[first..=t].iter().all(&in_session) {
        return None;
    }
    let d: Vec<Decimal> = est[first..=t].iter().copied().collect::<Option<_>>()?;
    let shrinking = d.windows(2).all(|w| w[1].abs() < w[0].abs());
    if !shrinking {
        return None;
    }
    if d.iter().all(|x| *x < Decimal::ZERO) {
        Some(Exhaustion::Sellers)
    } else if d.iter().all(|x| *x > Decimal::ZERO) {
        Some(Exhaustion::Buyers)
    } else {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use rust_decimal::dec;

    const REAL: &str = include_str!("../../../../config/session_flow.toml");
    const RESEARCH: &str = include_str!("../../../../config/research.toml");
    const CONTRACTS: &str = include_str!("../../../../config/futures_contracts.toml");

    fn value(text: &str, section: &str, key: &str) -> String {
        let t: toml::Table = toml::from_str(text).unwrap();
        t[section][key].to_string().trim_matches('"').to_owned()
    }

    #[test]
    fn the_repository_config_loads_and_matches_its_sources() {
        let c = SessionFlowConfig::from_toml(REAL).unwrap();
        let range_candles: u32 = value(RESEARCH, "orb", "range_candles").parse().unwrap();
        assert_eq!(c.opening_range_minutes, range_candles * 15);
        assert_eq!(
            c.value_area,
            Decimal::from_str(&value(RESEARCH, "program4_c", "value_area")).unwrap()
        );
        assert_eq!(
            c.profile_bin_fraction,
            Decimal::from_str(&value(RESEARCH, "program4_c", "profile_bin_fraction")).unwrap()
        );
        let t: toml::Table = toml::from_str(CONTRACTS).unwrap();
        let tick_of = |future: &str| {
            t["contracts"]
                .as_array()
                .unwrap()
                .iter()
                .find(|c| c["id"].as_str() == Some(future))
                .map(|c| Decimal::from_str(c["tick_size"].as_str().unwrap()).unwrap())
                .unwrap()
        };
        for (cfd, future) in [("US500", "ES"), ("US100", "NQ"), ("US30", "YM")] {
            assert_eq!(
                c.ticks[&cfd.parse::<InstrumentId>().unwrap()],
                tick_of(future)
            );
        }
    }

    #[test]
    fn rejects_invalid_values() {
        for bad in [
            REAL.replace("opening_range_minutes = 30", "opening_range_minutes = 0"),
            REAL.replace(r#"value_area = "0.7""#, r#"value_area = "1.5""#),
            REAL.replace("exhaustion_bars = 3", "exhaustion_bars = 1"),
            REAL.replace(
                r#"touch_tolerance_atr = "0.1""#,
                r#"touch_tolerance_atr = "0""#,
            ),
            REAL.replace("US30 = \"1\"", "US30 = \"-1\""),
            REAL.replace("[flow]", "[flujo]"),
        ] {
            assert!(SessionFlowConfig::from_toml(&bad).is_err(), "{bad}");
        }
    }

    fn candle(h: Decimal, l: Decimal, c: Decimal, v: Option<Decimal>) -> Candle {
        Candle {
            instrument_id: "US500".parse().unwrap(),
            timeframe: cfds_core::Timeframe::M15,
            start: "2014-01-06T14:30:00Z".parse().unwrap(),
            open: l,
            high: h,
            low: l,
            close: c,
            volume: v,
        }
    }

    #[test]
    fn the_estimated_delta_splits_the_volume_by_where_the_candle_closed() {
        // cierra arriba de todo: todo el volumen "comprador"
        assert_eq!(
            estimated_delta(&candle(dec!(10), dec!(0), dec!(10), Some(dec!(1000)))),
            Some(dec!(1000))
        );
        // cierra en el medio: 0
        assert_eq!(
            estimated_delta(&candle(dec!(10), dec!(0), dec!(5), Some(dec!(1000)))),
            Some(dec!(0))
        );
        // cierra a un cuarto: −500
        assert_eq!(
            estimated_delta(&candle(dec!(10), dec!(0), dec!(2.5), Some(dec!(1000)))),
            Some(dec!(-500))
        );
        // sin rango: 0; sin volumen (IG): no hay
        assert_eq!(
            estimated_delta(&candle(dec!(5), dec!(5), dec!(5), Some(dec!(1000)))),
            Some(dec!(0))
        );
        assert_eq!(
            estimated_delta(&candle(dec!(10), dec!(0), dec!(10), None)),
            None
        );
    }
}
