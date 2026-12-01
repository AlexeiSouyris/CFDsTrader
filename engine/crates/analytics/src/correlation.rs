//! Correlación móvil (#1039): correlación de Pearson de los cambios diarios entre pares de series
//! (índices, crudo, oro, VIX, bono a 10 años), en ventanas de 20, 60 y 250 días, con marcas de
//! quiebre de régimen.
//!
//! Es **descriptivo**: no es una prueba de hipótesis ni una señal.
//!
//! - Solo barras **cerradas o publicadas** hasta `as_of` (`available_at ≤ as_of`).
//! - El cambio de un día es contra la observación anterior de la misma serie: retorno simple para
//!   precios (`Return`) y diferencia para tasas (`Change`, en puntos porcentuales).
//! - Los pares se alinean por fecha: solo cuentan los días con dato en las dos series.
//! - **Sin repintado**: el valor de un día usa solo días hasta ese día; datos nuevos no lo cambian.
//! - Quiebre de régimen: `|ρ(ventana corta) − ρ(ventana larga)| ≥ umbral` (config). Se marca el día
//!   en que empieza (el anterior no lo cumplía).

use std::collections::BTreeMap;

use chrono::{DateTime, NaiveDate, Utc};
use rust_decimal::{Decimal, MathematicalOps};
use serde::Deserialize;

use crate::{ConfigError, section};

/// Qué cambio diario se correlaciona.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Kind {
    /// Retorno simple (precios, VIX).
    Return,
    /// Diferencia (rendimientos en %).
    Change,
}

/// De qué tabla sale una serie.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SeriesSource {
    DailyCandles,
    FuturesDaily,
    VixDaily,
    TreasuryYields,
}

/// Una serie de `[[correlation.series]]`.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SeriesSpec {
    pub id: String,
    pub label: String,
    pub source: SeriesSource,
    /// Instrumento (daily_candles, futures_bars_1d) o plazo (treasury_yields); vacío para el VIX.
    pub key: String,
    pub kind: Kind,
}

/// `[correlation]` de `config/analytics.toml`.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CorrelationConfig {
    /// Ventanas en días con dato común, de la más corta a la más larga.
    pub windows: Vec<u32>,
    pub break_threshold: Decimal,
    /// Días (con dato común) hacia atrás donde se buscan quiebres.
    pub break_lookback: u32,
    pub decimals: u32,
    /// Días de calendario que se leen hacia atrás.
    pub load_days: u32,
    /// Minutos que el gateway guarda la respuesta.
    pub cache_minutes: u32,
    pub series: Vec<SeriesSpec>,
}

impl CorrelationConfig {
    pub fn from_toml(text: &str) -> Result<Self, ConfigError> {
        let c: Self = section(text, "correlation")?;
        let bad = |m: &str| Err(ConfigError(m.into()));
        if c.windows.is_empty() || c.windows.iter().any(|w| *w < 3) {
            return bad("windows: al menos una, cada una ≥ 3");
        }
        if c.windows.windows(2).any(|w| w[0] >= w[1]) {
            return bad("windows en orden creciente");
        }
        if c.break_threshold <= Decimal::ZERO || c.break_threshold > Decimal::TWO {
            return bad("break_threshold entre 0 y 2");
        }
        if c.break_lookback == 0 || c.decimals > 8 {
            return bad("break_lookback > 0 y decimals ≤ 8");
        }
        let need = c.windows.last().copied().unwrap_or(0) + c.break_lookback;
        if c.load_days < need {
            return bad("load_days no alcanza para la ventana larga más break_lookback");
        }
        if c.series.len() < 2 {
            return bad("al menos dos series");
        }
        let mut ids: Vec<&str> = c.series.iter().map(|s| s.id.as_str()).collect();
        ids.sort_unstable();
        ids.dedup();
        if ids.len() != c.series.len() {
            return bad("ids de serie repetidos");
        }
        Ok(c)
    }
}

/// Una observación diaria y cuándo estuvo disponible (cierre de la vela o publicación).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Obs {
    pub date: NaiveDate,
    pub available_at: DateTime<Utc>,
    pub value: Decimal,
}

/// Cambios diarios por fecha, con lo disponible hasta `as_of`. Si una fecha está dos veces
/// (una corrección), cuenta la última disponible.
pub fn daily_changes(
    obs: &[Obs],
    kind: Kind,
    as_of: DateTime<Utc>,
) -> BTreeMap<NaiveDate, Decimal> {
    let mut by_date: BTreeMap<NaiveDate, (DateTime<Utc>, Decimal)> = BTreeMap::new();
    for o in obs.iter().filter(|o| o.available_at <= as_of) {
        let keep = by_date
            .get(&o.date)
            .is_none_or(|(t, _)| o.available_at >= *t);
        if keep {
            by_date.insert(o.date, (o.available_at, o.value));
        }
    }
    let v: Vec<(NaiveDate, Decimal)> = by_date.into_iter().map(|(d, (_, x))| (d, x)).collect();
    v.windows(2)
        .filter_map(|w| {
            let (prev, (d, cur)) = (w[0].1, w[1]);
            let ch = match kind {
                Kind::Return if prev.is_zero() => return None,
                Kind::Return => cur / prev - Decimal::ONE,
                Kind::Change => cur - prev,
            };
            Some((d, ch))
        })
        .collect()
}

/// Correlación de Pearson. `None` si alguna serie no varía.
pub fn pearson(x: &[Decimal], y: &[Decimal]) -> Option<Decimal> {
    if x.len() != y.len() || x.len() < 2 {
        return None;
    }
    let n = Decimal::from(x.len() as u64);
    let mx = x.iter().sum::<Decimal>() / n;
    let my = y.iter().sum::<Decimal>() / n;
    let (mut sxy, mut sxx, mut syy) = (Decimal::ZERO, Decimal::ZERO, Decimal::ZERO);
    for (a, b) in x.iter().zip(y) {
        let (dx, dy) = (*a - mx, *b - my);
        sxy += dx * dy;
        sxx += dx * dx;
        syy += dy * dy;
    }
    let den = (sxx * syy).sqrt()?;
    if den.is_zero() {
        return None;
    }
    Some((sxy / den).clamp(-Decimal::ONE, Decimal::ONE))
}

/// Correlación móvil de dos series en `window` días comunes, para los últimos `last` días comunes
/// (en orden). Cada valor usa solo días hasta el suyo.
pub fn rolling(
    a: &BTreeMap<NaiveDate, Decimal>,
    b: &BTreeMap<NaiveDate, Decimal>,
    window: usize,
    last: usize,
) -> Vec<(NaiveDate, Option<Decimal>)> {
    let common: Vec<(NaiveDate, Decimal, Decimal)> = a
        .iter()
        .filter_map(|(d, x)| b.get(d).map(|y| (*d, *x, *y)))
        .collect();
    let start = common
        .len()
        .saturating_sub(last)
        .max(window.saturating_sub(1));
    (start..common.len())
        .map(|i| {
            let s = &common[i + 1 - window..=i];
            let x: Vec<Decimal> = s.iter().map(|c| c.1).collect();
            let y: Vec<Decimal> = s.iter().map(|c| c.2).collect();
            (common[i].0, pearson(&x, &y))
        })
        .collect()
}

/// La correlación de un par en cada ventana, a la fecha más nueva con dato común.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PairStudy {
    pub a: usize,
    pub b: usize,
    /// Fecha del último día común (`None` sin días comunes suficientes).
    pub date: Option<NaiveDate>,
    /// Una por ventana, en el orden de `windows`.
    pub values: Vec<Option<Decimal>>,
    /// Días en que empezó un quiebre dentro de `break_lookback`.
    pub breaks: Vec<NaiveDate>,
    /// ¿El último día cumple la regla de quiebre?
    pub in_break: bool,
}

/// El estudio de todos los pares `(i, j)` con `i < j`, en el orden de `changes`.
pub fn study(changes: &[BTreeMap<NaiveDate, Decimal>], cfg: &CorrelationConfig) -> Vec<PairStudy> {
    let lookback = cfg.break_lookback as usize;
    let mut out = Vec::new();
    for i in 0..changes.len() {
        for j in i + 1..changes.len() {
            let per_window: Vec<Vec<(NaiveDate, Option<Decimal>)>> = cfg
                .windows
                .iter()
                .map(|w| rolling(&changes[i], &changes[j], *w as usize, lookback + 1))
                .collect();
            let round = |v: Option<Decimal>| v.map(|x| x.round_dp(cfg.decimals).normalize());
            let date = per_window
                .iter()
                .filter_map(|r| r.last().map(|x| x.0))
                .max();
            let values = per_window
                .iter()
                .map(|r| {
                    r.last()
                        .filter(|x| Some(x.0) == date)
                        .and_then(|x| round(x.1))
                })
                .collect();
            let short = per_window.first().cloned().unwrap_or_default();
            let long: BTreeMap<NaiveDate, Option<Decimal>> = per_window
                .last()
                .cloned()
                .unwrap_or_default()
                .into_iter()
                .collect();
            let flags: Vec<(NaiveDate, bool)> = short
                .iter()
                .map(|(d, s)| {
                    let l = long.get(d).copied().flatten();
                    let hit = matches!((s, l), (Some(s), Some(l)) if (*s - l).abs() >= cfg.break_threshold);
                    (*d, hit)
                })
                .collect();
            let breaks = flags
                .windows(2)
                .filter(|w| w[1].1 && !w[0].1)
                .map(|w| w[1].0)
                .collect();
            out.push(PairStudy {
                a: i,
                b: j,
                date,
                values,
                breaks,
                in_break: flags.last().is_some_and(|f| f.1),
            });
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::{TimeDelta, TimeZone};
    use rust_decimal::dec;

    const CONFIG: &str = include_str!("../../../../config/analytics.toml");

    fn day(k: i64) -> NaiveDate {
        NaiveDate::from_ymd_opt(2024, 1, 1).unwrap() + TimeDelta::days(k)
    }

    fn obs(k: i64, v: Decimal) -> Obs {
        Obs {
            date: day(k),
            available_at: (day(k) + TimeDelta::days(1))
                .and_hms_opt(0, 0, 0)
                .unwrap()
                .and_utc(),
            value: v,
        }
    }

    #[test]
    fn reads_the_repo_config() {
        let c = CorrelationConfig::from_toml(CONFIG).unwrap();
        assert_eq!(c.windows, vec![20, 60, 250]);
        assert!(c.series.len() >= 5);
        let bad = CONFIG.replace("windows = [20, 60, 250]", "windows = [60, 20]");
        assert!(CorrelationConfig::from_toml(&bad).is_err());
    }

    #[test]
    fn pearson_basics() {
        let x = [dec!(1), dec!(2), dec!(3), dec!(4)];
        let y = [dec!(2), dec!(4), dec!(6), dec!(8)];
        let z = [dec!(4), dec!(3), dec!(2), dec!(1)];
        assert_eq!(pearson(&x, &y), Some(dec!(1)));
        assert_eq!(pearson(&x, &z).unwrap().round_dp(10), dec!(-1));
        assert_eq!(pearson(&x, &[dec!(1); 4]), None);
    }

    #[test]
    fn changes_use_only_available_data_and_the_last_correction() {
        let mut o = vec![obs(0, dec!(100)), obs(1, dec!(110)), obs(2, dec!(99))];
        // Corrección del día 1, publicada más tarde.
        o.push(Obs {
            available_at: o[1].available_at + TimeDelta::hours(3),
            value: dec!(120),
            ..o[1].clone()
        });
        let as_of = o[1].available_at + TimeDelta::hours(1);
        let early = daily_changes(&o, Kind::Return, as_of);
        assert_eq!(early.len(), 1);
        assert_eq!(early[&day(1)], dec!(0.1));
        let late = daily_changes(&o, Kind::Change, o[2].available_at);
        assert_eq!((late[&day(1)], late[&day(2)]), (dec!(20), dec!(-21)));
    }

    fn wave(n: i64, f: impl Fn(i64) -> Decimal) -> BTreeMap<NaiveDate, Decimal> {
        (0..n).map(|k| (day(k), f(k))).collect()
    }

    #[test]
    fn no_repaint_when_new_days_arrive() {
        let c = CorrelationConfig::from_toml(CONFIG).unwrap();
        let f = |k: i64| Decimal::from((k * 7919) % 13) - dec!(6);
        let g = |k: i64| Decimal::from((k * 104729) % 11) - dec!(5);
        let a = wave(400, f);
        let b = wave(400, g);
        let before = rolling(&a, &b, 20, 100);
        let a2 = wave(430, f);
        let mut b2 = wave(430, g);
        // Lo que llega después no puede cambiar el pasado.
        b2.insert(day(420), dec!(1000));
        let after = rolling(&a2, &b2, 20, 200);
        for (d, v) in &before {
            let same = after.iter().find(|x| x.0 == *d).unwrap();
            assert_eq!(same.1, *v, "repintó {d}");
        }
        assert_eq!(study(&[a, b], &c).len(), 1);
    }

    #[test]
    fn regime_break_starts_when_short_departs_from_long() {
        let mut c = CorrelationConfig::from_toml(CONFIG).unwrap();
        c.windows = vec![5, 20];
        c.break_lookback = 30;
        c.break_threshold = dec!(0.5);
        // Iguales hasta el día 50; después b va al revés de a.
        let f = |k: i64| Decimal::from((k * 7919) % 13) - dec!(6);
        let a = wave(60, f);
        let b = wave(60, |k| if k < 50 { f(k) } else { -f(k) });
        let s = &study(&[a, b], &c)[0];
        assert_eq!(s.date, Some(day(59)));
        assert_eq!(s.values[0], Some(dec!(-1)));
        assert!(s.in_break);
        assert_eq!(s.breaks.len(), 1);
        assert!(s.breaks[0] >= day(50) && s.breaks[0] <= day(54));
        // Sin días comunes: nada.
        let empty = study(&[BTreeMap::new(), wave(10, f)], &c);
        assert_eq!((empty[0].date, empty[0].in_break), (None, false));
    }

    #[test]
    fn as_of_is_respected() {
        let o = vec![obs(0, dec!(1)), obs(1, dec!(2))];
        let t = Utc.with_ymd_and_hms(2024, 1, 2, 0, 0, 0).unwrap();
        assert!(daily_changes(&o, Kind::Return, t - TimeDelta::seconds(1)).is_empty());
        assert!(daily_changes(&o, Kind::Return, t).is_empty());
        assert_eq!(
            daily_changes(&o, Kind::Return, t + TimeDelta::days(1)).len(),
            1
        );
    }
}
