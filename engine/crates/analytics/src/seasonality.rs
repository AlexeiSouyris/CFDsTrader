//! Estacionalidad (#1037): el año en curso de cada serie semanal de la EIA contra la banda
//! (mínimo, máximo y promedio por semana del año) de los años anteriores, y los retornos
//! mensuales de cada instrumento con velas diarias **cerradas**.
//!
//! Es **descriptivo, no es un pronóstico**: muestra cómo fueron los años pasados, no cómo va a
//! ser el que viene.
//!
//! - La semana del año es la **semana ISO** del fin de período de la EIA (`period_end`, un
//!   viernes), y el año es el año ISO de esa semana.
//! - Un mes entra al mapa solo si **terminó**: hay una vela cerrada de un mes posterior. Su retorno
//!   es el último cierre del mes contra el último cierre del mes anterior; sin mes anterior, no
//!   hay retorno (no se rellena).

use std::collections::BTreeMap;

use chrono::{DateTime, Datelike, NaiveDate, Utc};
use rust_decimal::Decimal;
use serde::Deserialize;

use crate::{ConfigError, section};

/// `[seasonality]` de `config/analytics.toml`.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SeasonalityConfig {
    /// Años anteriores que forman la banda.
    pub band_years: u32,
    /// Decimales del promedio de la banda.
    pub avg_decimals: u32,
    /// Instrumentos del mapa de retornos mensuales (velas de `daily_candles`).
    pub monthly_instruments: Vec<String>,
    /// Años que muestra el mapa (los últimos, contando el del último mes terminado).
    pub monthly_years: u32,
    /// Decimales del retorno mensual, en %.
    pub return_decimals: u32,
}

impl SeasonalityConfig {
    pub fn from_toml(text: &str) -> Result<Self, ConfigError> {
        let cfg: Self = section(text, "seasonality")?;
        if !(1..=20).contains(&cfg.band_years) {
            return Err(ConfigError(
                "band_years tiene que estar entre 1 y 20".into(),
            ));
        }
        if !(1..=30).contains(&cfg.monthly_years) {
            return Err(ConfigError(
                "monthly_years tiene que estar entre 1 y 30".into(),
            ));
        }
        if cfg.avg_decimals > 8 || cfg.return_decimals > 8 {
            return Err(ConfigError("como mucho 8 decimales".into()));
        }
        if cfg.monthly_instruments.is_empty()
            || cfg.monthly_instruments.iter().any(|i| i.trim().is_empty())
        {
            return Err(ConfigError(
                "monthly_instruments vacío o con un id vacío".into(),
            ));
        }
        Ok(cfg)
    }
}

/// Un valor semanal de una serie (la última lectura de esa semana).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WeekValue {
    pub period_end: NaiveDate,
    pub value: Decimal,
}

/// Una semana del año: el valor del año en curso y la banda de los años anteriores.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BandWeek {
    /// Semana ISO (1 a 53).
    pub week: u32,
    pub current: Option<WeekValue>,
    pub min: Option<Decimal>,
    pub max: Option<Decimal>,
    pub avg: Option<Decimal>,
    /// Años de la banda con dato en esta semana.
    pub years: u32,
}

/// El año en curso de una serie contra la banda de `[band_from, band_to]`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EiaBand {
    pub year: i32,
    pub band_from: i32,
    pub band_to: i32,
    pub weeks: Vec<BandWeek>,
}

fn iso(d: NaiveDate) -> (i32, u32) {
    let w = d.iso_week();
    (w.year(), w.week())
}

/// La banda de una serie. El año en curso es el año ISO de la semana más nueva. `None` si no hay
/// valores. Si una semana aparece dos veces, cuenta la última de `values`.
pub fn eia_band(values: &[WeekValue], band_years: u32, avg_decimals: u32) -> Option<EiaBand> {
    let mut by_week: BTreeMap<NaiveDate, Decimal> = BTreeMap::new();
    for v in values {
        by_week.insert(v.period_end, v.value);
    }
    let (&last, _) = by_week.iter().next_back()?;
    let year = iso(last).0;
    let band_from = year - band_years as i32;
    let band_to = year - 1;
    let in_scope = |y: i32| (band_from..=year).contains(&y);
    let max_week = by_week
        .keys()
        .map(|d| iso(*d))
        .filter(|(y, _)| in_scope(*y))
        .map(|(_, w)| w)
        .max()
        .unwrap_or(52)
        .max(52);
    let weeks = (1..=max_week)
        .map(|week| {
            let mut current = None;
            let mut band: Vec<Decimal> = Vec::new();
            for (d, v) in &by_week {
                let (y, w) = iso(*d);
                if w != week {
                    continue;
                }
                if y == year {
                    current = Some(WeekValue {
                        period_end: *d,
                        value: *v,
                    });
                } else if (band_from..=band_to).contains(&y) {
                    band.push(*v);
                }
            }
            let n = band.len() as u32;
            let avg = (n > 0).then(|| {
                (band.iter().sum::<Decimal>() / Decimal::from(n))
                    .round_dp(avg_decimals)
                    .normalize()
            });
            BandWeek {
                week,
                current,
                min: band.iter().min().copied(),
                max: band.iter().max().copied(),
                avg,
                years: n,
            }
        })
        .collect();
    Some(EiaBand {
        year,
        band_from,
        band_to,
        weeks,
    })
}

/// El cierre de una vela diaria y cuándo cerró.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DailyClose {
    pub day: NaiveDate,
    pub end: DateTime<Utc>,
    pub close: Decimal,
}

/// El retorno de un mes terminado, en % (último cierre del mes contra el del mes anterior).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MonthReturn {
    pub year: i32,
    pub month: u32,
    pub pct: Decimal,
}

fn previous_month((y, m): (i32, u32)) -> (i32, u32) {
    if m == 1 { (y - 1, 12) } else { (y, m - 1) }
}

/// Los retornos de los meses terminados hasta `as_of`, solo con velas cerradas (`end ≤ as_of`).
pub fn monthly_returns(
    closes: &[DailyClose],
    as_of: DateTime<Utc>,
    decimals: u32,
) -> Vec<MonthReturn> {
    let mut sorted: Vec<&DailyClose> = closes.iter().filter(|c| c.end <= as_of).collect();
    sorted.sort_by_key(|c| c.day);
    let mut last: BTreeMap<(i32, u32), Decimal> = BTreeMap::new();
    for c in sorted {
        last.insert((c.day.year(), c.day.month()), c.close);
    }
    // El último mes con datos puede seguir abierto: no entra.
    let open = last.keys().next_back().copied();
    last.iter()
        .filter(|(k, _)| Some(**k) != open)
        .filter_map(|(&(y, m), &close)| {
            let prev = *last.get(&previous_month((y, m)))?;
            if prev.is_zero() {
                return None;
            }
            let pct = ((close / prev - Decimal::ONE) * Decimal::ONE_HUNDRED)
                .round_dp(decimals)
                .normalize();
            Some(MonthReturn {
                year: y,
                month: m,
                pct,
            })
        })
        .collect()
}

/// Resumen de un mes del calendario sobre todos los años: cuántos, el promedio y cuántos
/// subieron. Descriptivo.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MonthStat {
    pub month: u32,
    pub n: u32,
    pub mean: Option<Decimal>,
    pub positive: u32,
}

/// Un resumen por mes (enero a diciembre), siempre los 12.
pub fn month_stats(returns: &[MonthReturn], decimals: u32) -> Vec<MonthStat> {
    (1..=12)
        .map(|month| {
            let r: Vec<Decimal> = returns
                .iter()
                .filter(|x| x.month == month)
                .map(|x| x.pct)
                .collect();
            let n = r.len() as u32;
            MonthStat {
                month,
                n,
                mean: (n > 0).then(|| {
                    (r.iter().sum::<Decimal>() / Decimal::from(n))
                        .round_dp(decimals)
                        .normalize()
                }),
                positive: r
                    .iter()
                    .filter(|x| x.is_sign_positive() && !x.is_zero())
                    .count() as u32,
            }
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::{TimeDelta, TimeZone};
    use rust_decimal::dec;

    fn d(y: i32, m: u32, day: u32) -> NaiveDate {
        NaiveDate::from_ymd_opt(y, m, day).unwrap()
    }

    const CONFIG: &str = include_str!("../../../../config/analytics.toml");

    #[test]
    fn reads_the_repo_config_and_rejects_bad_values() {
        let c = SeasonalityConfig::from_toml(CONFIG).unwrap();
        assert_eq!(c.band_years, 5);
        assert!(!c.monthly_instruments.is_empty());
        let bad = "[seasonality]\nband_years = 0\navg_decimals = 1\nmonthly_instruments = [\"X\"]\nmonthly_years = 3\nreturn_decimals = 2\n";
        assert!(SeasonalityConfig::from_toml(bad).is_err());
        let extra = "[seasonality]\nband_years = 5\navg_decimals = 1\nmonthly_instruments = [\"X\"]\nmonthly_years = 3\nreturn_decimals = 2\nx = 1\n";
        assert!(SeasonalityConfig::from_toml(extra).is_err());
        assert!(SeasonalityConfig::from_toml("[otra]\nx = 1\n").is_err());
    }

    /// Una serie semanal: el valor de cada viernes es `base + año`.
    fn weekly(from: NaiveDate, weeks: i64, value: impl Fn(NaiveDate) -> Decimal) -> Vec<WeekValue> {
        (0..weeks)
            .map(|k| {
                let p = from + TimeDelta::days(7 * k);
                WeekValue {
                    period_end: p,
                    value: value(p),
                }
            })
            .collect()
    }

    #[test]
    fn band_is_min_max_avg_of_the_previous_years_by_iso_week() {
        // 2020-01-03 es viernes; hasta noviembre de 2026.
        let values = weekly(d(2020, 1, 3), 360, |p| Decimal::from(p.year()));
        let band = eia_band(&values, 5, 1).unwrap();
        assert_eq!(
            (band.year, band.band_from, band.band_to),
            (2026, 2021, 2025)
        );
        let w10 = &band.weeks[9];
        assert_eq!(w10.week, 10);
        assert_eq!(w10.current.as_ref().unwrap().value, dec!(2026));
        assert_eq!(
            (w10.min, w10.max, w10.avg),
            (Some(dec!(2021)), Some(dec!(2025)), Some(dec!(2023)))
        );
        assert_eq!(w10.years, 5);
        // Semana sin dato todavía este año: banda sí, valor no.
        let w52 = band.weeks.iter().find(|w| w.week == 52).unwrap();
        assert!(w52.current.is_none());
        assert!(w52.years >= 4);
        // 2020 queda fuera de la banda (6 años atrás).
        assert!(band.weeks.iter().all(|w| w.min.unwrap() >= dec!(2021)));
    }

    #[test]
    fn band_average_is_rounded_and_missing_years_are_counted() {
        let values = vec![
            WeekValue {
                period_end: d(2024, 3, 8),
                value: dec!(1),
            },
            WeekValue {
                period_end: d(2025, 3, 7),
                value: dec!(2),
            },
            WeekValue {
                period_end: d(2025, 3, 14),
                value: dec!(2),
            },
            WeekValue {
                period_end: d(2023, 3, 10),
                value: dec!(2),
            },
            WeekValue {
                period_end: d(2026, 3, 6),
                value: dec!(9),
            },
        ];
        let band = eia_band(&values, 5, 2).unwrap();
        let w10 = &band.weeks[9];
        assert_eq!(w10.avg, Some(dec!(1.67)));
        assert_eq!(w10.years, 3);
        assert!(eia_band(&[], 5, 1).is_none());
    }

    fn close(day: NaiveDate, c: Decimal) -> DailyClose {
        DailyClose {
            day,
            end: day
                .succ_opt()
                .unwrap()
                .and_hms_opt(5, 0, 0)
                .unwrap()
                .and_utc(),
            close: c,
        }
    }

    #[test]
    fn monthly_return_uses_last_close_of_each_month_and_skips_the_open_month() {
        let closes = vec![
            close(d(2025, 12, 30), dec!(90)),
            close(d(2025, 12, 31), dec!(100)),
            close(d(2026, 1, 15), dec!(500)),
            close(d(2026, 1, 30), dec!(110)),
            close(d(2026, 2, 27), dec!(99)),
            close(d(2026, 3, 2), dec!(1)),
        ];
        let as_of = Utc.with_ymd_and_hms(2026, 3, 10, 0, 0, 0).unwrap();
        let r = monthly_returns(&closes, as_of, 2);
        assert_eq!(
            r,
            vec![
                MonthReturn {
                    year: 2026,
                    month: 1,
                    pct: dec!(10)
                },
                MonthReturn {
                    year: 2026,
                    month: 2,
                    pct: dec!(-10)
                },
            ]
        );
        let s = month_stats(&r, 2);
        assert_eq!(s.len(), 12);
        assert_eq!((s[0].n, s[0].mean, s[0].positive), (1, Some(dec!(10)), 1));
        assert_eq!((s[1].positive, s[2].n, s[2].mean), (0, 0, None));
    }

    #[test]
    fn a_candle_not_closed_at_as_of_is_ignored_and_no_month_is_filled() {
        let closes = vec![
            close(d(2026, 1, 30), dec!(100)),
            close(d(2026, 2, 27), dec!(110)),
            close(d(2026, 3, 31), dec!(121)),
        ];
        // La vela del 31-3 cierra el 1-4 a las 05:00: un minuto antes no existe, así que marzo
        // queda abierto y febrero también (no hay vela cerrada de un mes posterior).
        let before = Utc.with_ymd_and_hms(2026, 4, 1, 4, 59, 0).unwrap();
        assert_eq!(monthly_returns(&closes, before, 2), vec![]);
        let after = Utc.with_ymd_and_hms(2026, 4, 1, 5, 0, 0).unwrap();
        assert_eq!(monthly_returns(&closes, after, 2).len(), 1);
        // Falta un mes en el medio: el siguiente no tiene retorno.
        let gap = vec![
            close(d(2026, 1, 30), dec!(100)),
            close(d(2026, 3, 31), dec!(121)),
            close(d(2026, 4, 30), dec!(121)),
        ];
        let r = monthly_returns(&gap, after + TimeDelta::days(60), 2);
        assert_eq!(r, vec![]);
    }
}
