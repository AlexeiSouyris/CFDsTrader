//! Estudio de evento (#1038): el camino promedio del precio en las `hours` horas siguientes a la
//! **hora de publicación** de un dato, separado por sorpresa positiva o negativa, con una banda de
//! percentiles y el tamaño de muestra `n`.
//!
//! Es **descriptivo**: no es una prueba de hipótesis, no vota y no usa el presupuesto de error.
//!
//! Reglas (anti look-ahead y fuera de muestra intocable):
//! - Solo entran eventos cuyo camino entero termina **antes** del inicio del fuera de muestra
//!   (`at + hours ≤ oos_from`), y solo velas que cerraron antes de ese corte.
//! - El precio base es el cierre de la última vela **cerrada en o antes** de la publicación
//!   (`end ≤ at`): la vela que contiene la publicación nunca es la base.
//! - El precio a `h` horas es el cierre de la última vela cerrada en o antes de `at + h`. Si el
//!   mercado está cerrado, queda el último cierre (no se inventa un precio).
//! - Si la base es más vieja que `max_base_age_hours` (mercado cerrado a la hora del dato), el
//!   evento no entra.
//! - La sorpresa de cada tipo se calcula solo con lo publicado antes de la hora del evento.

use chrono::{DateTime, Datelike, NaiveDate, TimeDelta, Utc};
use rust_decimal::Decimal;
use serde::Deserialize;

use crate::{ConfigError, section};

/// `[event_study]` de `config/analytics.toml`.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct EventStudyConfig {
    /// Inicio del fuera de muestra: nada desde acá entra (CLAUDE.md §5b).
    pub oos_from: DateTime<Utc>,
    /// Horas después de la publicación.
    pub hours: u32,
    /// Percentiles de la banda (por ejemplo 25 y 75).
    pub band_low_pct: u32,
    pub band_high_pct: u32,
    /// Con menos eventos que esto no se muestra el camino (solo `n`).
    pub min_events: u32,
    /// Base más vieja que esto: el mercado estaba cerrado y el evento no entra.
    pub max_base_age_hours: u32,
    pub return_decimals: u32,
    /// Instrumentos (velas de 1h de `candle_source` en `futures_candles`).
    pub instruments: Vec<String>,
    pub candle_source: String,
    /// Serie de la EIA y años de su norma estacional.
    pub eia_series: String,
    pub eia_norm_years: u32,
    /// Método y versión de la novedad del FOMC, y el umbral de "alta novedad".
    pub fomc_method: String,
    pub fomc_method_version: String,
    pub fomc_novelty_threshold: Decimal,
    /// Minutos que dura la respuesta guardada en el gateway.
    pub cache_minutes: u32,
}

impl EventStudyConfig {
    pub fn from_toml(text: &str) -> Result<Self, ConfigError> {
        let c: Self = section(text, "event_study")?;
        let bad = |m: &str| Err(ConfigError(m.into()));
        if !(1..=168).contains(&c.hours) {
            return bad("hours tiene que estar entre 1 y 168");
        }
        if !(c.band_low_pct < c.band_high_pct && c.band_high_pct <= 100 && c.band_low_pct > 0) {
            return bad("band_low_pct < band_high_pct, entre 1 y 100");
        }
        if c.min_events == 0 || c.max_base_age_hours == 0 || c.return_decimals > 8 {
            return bad("min_events y max_base_age_hours > 0; return_decimals ≤ 8");
        }
        if c.instruments.is_empty() || c.candle_source.trim().is_empty() {
            return bad("faltan instrumentos o candle_source");
        }
        if !(1..=20).contains(&c.eia_norm_years) {
            return bad("eia_norm_years tiene que estar entre 1 y 20");
        }
        if c.fomc_novelty_threshold.is_sign_negative() {
            return bad("fomc_novelty_threshold ≥ 0");
        }
        Ok(c)
    }
}

/// Hacia dónde salió la sorpresa. Una sorpresa de exactamente cero no entra en ninguno.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Side {
    Positive,
    Negative,
}

/// Un evento con su hora de **publicación** y el lado de su sorpresa.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Event {
    pub at: DateTime<Utc>,
    pub side: Side,
}

/// Una vela cerrada: cuándo cerró y su cierre.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Bar {
    pub end: DateTime<Utc>,
    pub close: Decimal,
}

fn side_of(x: Decimal) -> Option<Side> {
    if x.is_zero() {
        None
    } else if x.is_sign_positive() {
        Some(Side::Positive)
    } else {
        Some(Side::Negative)
    }
}

/// Cierre de la última vela con `end ≤ t` (`bars` en orden de `end`).
fn close_at(bars: &[Bar], t: DateTime<Utc>) -> Option<Bar> {
    let i = bars.partition_point(|b| b.end <= t);
    i.checked_sub(1).map(|j| bars[j])
}

/// El camino de un evento: retorno en % contra la base, para `h = 1..=hours`. `None` si no hay
/// base o es más vieja que `max_base_age`.
pub fn path(
    bars: &[Bar],
    at: DateTime<Utc>,
    hours: u32,
    max_base_age: TimeDelta,
) -> Option<Vec<Decimal>> {
    let base = close_at(bars, at)?;
    if at - base.end > max_base_age || base.close.is_zero() {
        return None;
    }
    (1..=hours)
        .map(|h| {
            let p = close_at(bars, at + TimeDelta::hours(i64::from(h)))?;
            Some((p.close / base.close - Decimal::ONE) * Decimal::ONE_HUNDRED)
        })
        .collect()
}

/// Percentil por rango más cercano de una muestra ordenada (no vacía).
fn percentile(sorted: &[Decimal], pct: u32) -> Decimal {
    let n = sorted.len();
    let rank = (pct as usize * n).div_ceil(100).max(1);
    sorted[rank.min(n) - 1]
}

/// Promedio y banda por hora de un grupo de eventos.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Aggregate {
    pub n: u32,
    /// Vacíos si `n < min_events`.
    pub mean: Vec<Decimal>,
    pub low: Vec<Decimal>,
    pub high: Vec<Decimal>,
}

/// El estudio de un grupo: solo eventos con el camino entero antes de `oos_from`, y solo velas
/// cerradas antes de ese corte.
pub fn study(events: &[Event], side: Side, bars: &[Bar], cfg: &EventStudyConfig) -> Aggregate {
    let mut bars: Vec<Bar> = bars
        .iter()
        .copied()
        .filter(|b| b.end <= cfg.oos_from)
        .collect();
    bars.sort_by_key(|b| b.end);
    let horizon = TimeDelta::hours(i64::from(cfg.hours));
    let max_age = TimeDelta::hours(i64::from(cfg.max_base_age_hours));
    let paths: Vec<Vec<Decimal>> = events
        .iter()
        .filter(|e| e.side == side && e.at + horizon <= cfg.oos_from)
        .filter_map(|e| path(&bars, e.at, cfg.hours, max_age))
        .collect();
    let n = paths.len() as u32;
    if n < cfg.min_events {
        return Aggregate {
            n,
            mean: vec![],
            low: vec![],
            high: vec![],
        };
    }
    let dp = cfg.return_decimals;
    let mut mean = Vec::new();
    let mut low = Vec::new();
    let mut high = Vec::new();
    for h in 0..cfg.hours as usize {
        let mut col: Vec<Decimal> = paths.iter().map(|p| p[h]).collect();
        col.sort();
        let sum: Decimal = col.iter().sum();
        mean.push((sum / Decimal::from(n)).round_dp(dp).normalize());
        low.push(percentile(&col, cfg.band_low_pct).round_dp(dp).normalize());
        high.push(percentile(&col, cfg.band_high_pct).round_dp(dp).normalize());
    }
    Aggregate { n, mean, low, high }
}

/// Un valor semanal de la EIA como primer dato, con su hora de publicación.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EiaFirst {
    pub period_end: NaiveDate,
    pub value: Decimal,
    pub released_at: DateTime<Utc>,
}

/// Eventos de la EIA: la sorpresa es el **cambio semanal menos el cambio promedio de la misma
/// semana ISO** en los `norm_years` años anteriores (no es el consenso del mercado, que no
/// guardamos). Solo con primeros datos publicados antes del evento.
pub fn eia_events(values: &[EiaFirst], norm_years: u32) -> Vec<Event> {
    let mut v: Vec<&EiaFirst> = values.iter().collect();
    v.sort_by_key(|x| x.period_end);
    // (semana, cambio, publicación)
    let changes: Vec<(NaiveDate, Decimal, DateTime<Utc>)> = v
        .windows(2)
        .filter(|w| w[1].period_end - w[0].period_end == TimeDelta::days(7))
        .map(|w| (w[1].period_end, w[1].value - w[0].value, w[1].released_at))
        .collect();
    changes
        .iter()
        .filter_map(|&(week, change, at)| {
            let iw = week.iso_week();
            let past: Vec<Decimal> = changes
                .iter()
                .filter(|(d, _, r)| {
                    let w = d.iso_week();
                    *r < at
                        && w.week() == iw.week()
                        && (iw.year() - norm_years as i32..iw.year()).contains(&w.year())
                })
                .map(|(_, c, _)| *c)
                .collect();
            if past.len() < norm_years as usize {
                return None;
            }
            let norm = past.iter().sum::<Decimal>() / Decimal::from(past.len() as u32);
            Some(Event {
                at,
                side: side_of(change - norm)?,
            })
        })
        .collect()
}

/// Una novedad del comunicado del FOMC con la hora en que estuvo disponible.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FomcNovelty {
    pub available_at: DateTime<Utc>,
    pub value: Decimal,
}

/// Eventos del FOMC: la novedad no tiene signo; "positiva" = alta novedad (`≥ threshold`) y
/// "negativa" = baja novedad. El umbral es fijo (config), no sale de la muestra.
pub fn fomc_events(values: &[FomcNovelty], threshold: Decimal) -> Vec<Event> {
    values
        .iter()
        .map(|x| Event {
            at: x.available_at,
            side: if x.value >= threshold {
                Side::Positive
            } else {
                Side::Negative
            },
        })
        .collect()
}

/// Eventos con sorpresa ya calculada (`actual − consenso`, por ejemplo la del calendario): el
/// lado es su signo.
pub fn signed_events(values: &[(DateTime<Utc>, Decimal)]) -> Vec<Event> {
    values
        .iter()
        .filter_map(|&(at, s)| {
            Some(Event {
                at,
                side: side_of(s)?,
            })
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::TimeZone;
    use rust_decimal::dec;

    const CONFIG: &str = include_str!("../../../../config/analytics.toml");

    fn cfg() -> EventStudyConfig {
        EventStudyConfig::from_toml(CONFIG).unwrap()
    }

    fn t(y: i32, m: u32, d: u32, h: u32) -> DateTime<Utc> {
        Utc.with_ymd_and_hms(y, m, d, h, 0, 0).unwrap()
    }

    /// Velas de 1h que cierran cada hora con cierre `f(k)`.
    fn hourly(from: DateTime<Utc>, n: i64, f: impl Fn(i64) -> Decimal) -> Vec<Bar> {
        (1..=n)
            .map(|k| Bar {
                end: from + TimeDelta::hours(k),
                close: f(k),
            })
            .collect()
    }

    #[test]
    fn reads_the_repo_config() {
        let c = cfg();
        assert_eq!(c.oos_from, t(2025, 11, 1, 0));
        assert!(c.band_low_pct < c.band_high_pct);
        let bad = CONFIG.replace("hours = 24", "hours = 0");
        assert!(EventStudyConfig::from_toml(&bad).is_err());
    }

    #[test]
    fn base_is_the_last_closed_bar_before_publication() {
        // Publicación a las 14:30: la vela 14:00–15:00 no cerró; la base es el cierre de las 14:00.
        let bars = hourly(t(2024, 3, 6, 0), 30, |k| Decimal::from(100 + k));
        let at = t(2024, 3, 6, 14) + TimeDelta::minutes(30);
        let p = path(&bars, at, 2, TimeDelta::hours(3)).unwrap();
        // Base 114 (cierra 14:00). A 1 h (15:30): última cerrada 15:00 → 115.
        assert_eq!(p[0], (dec!(115) / dec!(114) - Decimal::ONE) * dec!(100));
        assert_eq!(p[1], (dec!(116) / dec!(114) - Decimal::ONE) * dec!(100));
        // Mercado cerrado: base de hace más de 3 h → no entra.
        let late = t(2024, 3, 8, 0);
        assert!(path(&bars, late, 2, TimeDelta::hours(3)).is_none());
    }

    #[test]
    fn no_look_ahead_and_oos_is_untouchable() {
        let c = cfg();
        let at = t(2024, 3, 6, 14) + TimeDelta::minutes(30);
        let bars = hourly(t(2024, 3, 6, 0), 72, |_| dec!(100));
        let events: Vec<Event> = (0..c.min_events)
            .map(|k| Event {
                at: at + TimeDelta::minutes(i64::from(k)),
                side: Side::Positive,
            })
            .collect();
        let a = study(&events, Side::Positive, &bars, &c);
        assert_eq!(a.n, c.min_events);
        assert!(a.mean.iter().all(|m| m.is_zero()));
        // Cambiar velas después del horizonte (o dentro de la vela de la publicación, antes de que
        // cierre la base) no cambia nada de lo anterior al horizonte.
        let mut later = bars.clone();
        let horizon = at + TimeDelta::hours(i64::from(c.hours) + 1);
        for b in later.iter_mut().filter(|b| b.end > horizon) {
            b.close = dec!(999);
        }
        assert_eq!(study(&events, Side::Positive, &later, &c), a);
        // Un evento cuyo camino cruza el inicio del fuera de muestra no entra, aunque haya velas.
        let oos = c.oos_from - TimeDelta::hours(2);
        let oos_bars = hourly(oos - TimeDelta::hours(5), 60, Decimal::from);
        let e = vec![Event {
            at: oos,
            side: Side::Negative,
        }];
        assert_eq!(study(&e, Side::Negative, &oos_bars, &c).n, 0);
    }

    #[test]
    fn band_is_nearest_rank_percentiles_and_small_samples_hide_the_path() {
        let s = [dec!(1), dec!(2), dec!(3), dec!(4)];
        assert_eq!(percentile(&s, 25), dec!(1));
        assert_eq!(percentile(&s, 75), dec!(3));
        assert_eq!(percentile(&s, 100), dec!(4));
        let c = cfg();
        let bars = hourly(t(2024, 1, 1, 0), 100, |k| Decimal::from(100 + k));
        let one = vec![Event {
            at: t(2024, 1, 1, 10),
            side: Side::Positive,
        }];
        let a = study(&one, Side::Positive, &bars, &c);
        assert_eq!(a.n, 1);
        assert!(a.mean.is_empty());
        assert_eq!(study(&one, Side::Negative, &bars, &c).n, 0);
    }

    fn first(y: i32, week: u32, v: i64) -> EiaFirst {
        let d = NaiveDate::from_isoywd_opt(y, week, chrono::Weekday::Fri).unwrap();
        EiaFirst {
            period_end: d,
            value: Decimal::from(v),
            released_at: (d + TimeDelta::days(5))
                .and_hms_opt(15, 30, 0)
                .unwrap()
                .and_utc(),
        }
    }

    #[test]
    fn eia_surprise_is_change_against_the_seasonal_norm_known_before() {
        // Semana 10 sube 5 todos los años; en 2024 sube 8 (sorpresa +3), en 2025 sube 1 (−).
        let mut v = Vec::new();
        for (y, ch) in [
            (2019, 5),
            (2020, 5),
            (2021, 5),
            (2022, 5),
            (2023, 5),
            (2024, 8),
            (2025, 1),
        ] {
            v.push(first(y, 9, 100));
            v.push(first(y, 10, 100 + ch));
        }
        let e = eia_events(&v, 5);
        assert_eq!(e.len(), 2);
        assert_eq!(e[0].side, Side::Positive);
        assert_eq!(e[0].at, first(2024, 10, 0).released_at);
        // 2025: norma = (5+5+5+5+8)/5 = 5,6 → 1 − 5,6 < 0.
        assert_eq!(e[1].side, Side::Negative);
        // Sin semana anterior no hay cambio; sin años suficientes no hay norma.
        assert!(eia_events(&v[..4], 5).is_empty());
    }

    #[test]
    fn fomc_and_signed_events() {
        let at = t(2024, 6, 12, 18);
        let f = fomc_events(
            &[
                FomcNovelty {
                    available_at: at,
                    value: dec!(0.4),
                },
                FomcNovelty {
                    available_at: at,
                    value: dec!(0.1),
                },
            ],
            dec!(0.3),
        );
        assert_eq!((f[0].side, f[1].side), (Side::Positive, Side::Negative));
        let s = signed_events(&[(at, dec!(0.2)), (at, dec!(0)), (at, dec!(-1))]);
        assert_eq!(s.len(), 2);
        assert_eq!(s[1].side, Side::Negative);
    }
}
