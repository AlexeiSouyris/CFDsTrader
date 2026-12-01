//! Estudios descriptivos de la vista Estudios (#1031), **solo lectura**:
//!
//! | Ruta | Contrato |
//! |---|---|
//! | `GET /api/v1/analytics/seasonality` | `gateway_seasonality.v1` (#1037) |
//!
//! El cálculo vive en `cfds_analytics` (funciones puras); acá solo se lee de PostgreSQL y se
//! serializa. Sin mirar el futuro: de la EIA sale lo leído hasta la hora del pedido
//! (`retrieved_at ≤ ahora`) y de las velas diarias, solo las cerradas (`end ≤ ahora`). Es
//! descriptivo, no es un pronóstico ni una señal.

use std::future::Future;
use std::str::FromStr;

use cfds_analytics::seasonality::{
    self, DailyClose, EiaBand, MonthReturn, MonthStat, SeasonalityConfig, WeekValue,
};
use cfds_core::InstrumentId;
use cfds_storage::{EiaValueRow, PgStore};
use chrono::{DateTime, Datelike, NaiveDate, SecondsFormat, Utc};
use rust_decimal::Decimal;
use serde::{Deserialize, Serialize};

use crate::Reply;
use crate::energy::EiaSeries;

const PREFIX: &str = "/api/v1/analytics/";
const SEASONALITY: &str = "/api/v1/analytics/seasonality";
const EIA_SOURCE: &str = "U.S. Energy Information Administration";
const LABEL: &str = "descriptivo, no es un pronóstico";

/// `config/analytics.toml` y las series de `config/eia.toml`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AnalyticsConfig {
    pub seasonality: SeasonalityConfig,
    pub eia_series: Vec<EiaSeries>,
}

impl AnalyticsConfig {
    pub fn from_toml(analytics: &str, eia: &str) -> Result<Self, String> {
        #[derive(Deserialize)]
        struct RawEia {
            series: Vec<EiaSeries>,
        }
        let eia_series = toml::from_str::<RawEia>(eia)
            .map_err(|e| format!("config/eia.toml: {e}"))?
            .series;
        Ok(Self {
            seasonality: SeasonalityConfig::from_toml(analytics).map_err(|e| e.to_string())?,
            eia_series,
        })
    }
}

/// De dónde salen los datos. En producción, PostgreSQL.
pub trait AnalyticsSource: Sync {
    /// Las últimas `weeks` semanas de cada serie, con la última lectura hecha hasta `at`.
    fn eia_weeks(
        &self,
        series_ids: &[String],
        at: DateTime<Utc>,
        weeks: u32,
    ) -> impl Future<Output = Result<Vec<EiaValueRow>, String>> + Send;

    /// Cierres diarios de un instrumento con día en `[from, to)`.
    fn daily_closes(
        &self,
        instrument: &InstrumentId,
        from: NaiveDate,
        to: NaiveDate,
    ) -> impl Future<Output = Result<Vec<DailyClose>, String>> + Send;
}

impl AnalyticsSource for PgStore {
    async fn eia_weeks(
        &self,
        series_ids: &[String],
        at: DateTime<Utc>,
        weeks: u32,
    ) -> Result<Vec<EiaValueRow>, String> {
        self.eia_latest_weeks(series_ids, at, weeks)
            .await
            .map_err(|e| e.to_string())
    }

    async fn daily_closes(
        &self,
        instrument: &InstrumentId,
        from: NaiveDate,
        to: NaiveDate,
    ) -> Result<Vec<DailyClose>, String> {
        Ok(self
            .daily_candles(instrument, from, to)
            .await
            .map_err(|e| e.to_string())?
            .into_iter()
            .map(|c| DailyClose {
                day: c.day,
                end: c.end,
                close: c.close,
            })
            .collect())
    }
}

/// `true` si la ruta es de este módulo.
pub fn is_analytics_route(path: &str) -> bool {
    path.starts_with(PREFIX)
}

fn utc(t: DateTime<Utc>) -> String {
    t.to_rfc3339_opts(SecondsFormat::Secs, true)
}

fn dec(d: Decimal) -> String {
    d.normalize().to_string()
}

fn text(status: u16, body: &str) -> Reply {
    Reply {
        status,
        content_type: "text/plain; charset=utf-8",
        body: body.to_owned(),
    }
}

fn json<T: Serialize>(body: &T) -> Reply {
    match serde_json::to_string(body) {
        Ok(body) => Reply {
            status: 200,
            content_type: "application/json",
            body,
        },
        Err(e) => {
            eprintln!("gateway: estudios: no se pudo serializar: {e}");
            text(500, "error interno")
        }
    }
}

#[derive(Debug, Serialize)]
struct Seasonality {
    as_of: String,
    label: &'static str,
    eia: EiaOut,
    monthly: MonthlyOut,
}

#[derive(Debug, Serialize)]
struct EiaOut {
    source: &'static str,
    band_years: u32,
    series: Vec<EiaSeriesOut>,
}

#[derive(Debug, Serialize)]
struct EiaSeriesOut {
    series_id: String,
    title: String,
    unit: String,
    year: Option<i32>,
    band_from: Option<i32>,
    band_to: Option<i32>,
    weeks: Vec<WeekOut>,
}

#[derive(Debug, Serialize)]
struct WeekOut {
    week: u32,
    period_end: Option<String>,
    value: Option<String>,
    min: Option<String>,
    max: Option<String>,
    avg: Option<String>,
    years: u32,
}

#[derive(Debug, Serialize)]
struct MonthlyOut {
    years: u32,
    instruments: Vec<InstrumentOut>,
}

#[derive(Debug, Serialize)]
struct InstrumentOut {
    instrument_id: String,
    rows: Vec<YearRow>,
    stats: Vec<StatOut>,
}

#[derive(Debug, Serialize)]
struct YearRow {
    year: i32,
    /// Enero a diciembre: retorno en % o `null`.
    months: Vec<Option<String>>,
}

#[derive(Debug, Serialize)]
struct StatOut {
    month: u32,
    n: u32,
    mean: Option<String>,
    positive: u32,
}

fn eia_out(s: &EiaSeries, band: Option<EiaBand>) -> EiaSeriesOut {
    let (year, band_from, band_to, weeks) = match band {
        None => (None, None, None, vec![]),
        Some(b) => (
            Some(b.year),
            Some(b.band_from),
            Some(b.band_to),
            b.weeks
                .into_iter()
                .map(|w| WeekOut {
                    week: w.week,
                    period_end: w.current.as_ref().map(|c| c.period_end.to_string()),
                    value: w.current.map(|c| dec(c.value)),
                    min: w.min.map(dec),
                    max: w.max.map(dec),
                    avg: w.avg.map(dec),
                    years: w.years,
                })
                .collect(),
        ),
    };
    EiaSeriesOut {
        series_id: s.id.clone(),
        title: s.title.clone(),
        unit: s.unit.clone(),
        year,
        band_from,
        band_to,
        weeks,
    }
}

fn instrument_out(id: &str, returns: &[MonthReturn], stats: Vec<MonthStat>) -> InstrumentOut {
    let mut years: Vec<i32> = returns.iter().map(|r| r.year).collect();
    years.dedup();
    InstrumentOut {
        instrument_id: id.to_owned(),
        rows: years
            .into_iter()
            .rev()
            .map(|year| YearRow {
                year,
                months: (1..=12)
                    .map(|m| {
                        returns
                            .iter()
                            .find(|r| r.year == year && r.month == m)
                            .map(|r| dec(r.pct))
                    })
                    .collect(),
            })
            .collect(),
        stats: stats
            .into_iter()
            .map(|s| StatOut {
                month: s.month,
                n: s.n,
                mean: s.mean.map(dec),
                positive: s.positive,
            })
            .collect(),
    }
}

async fn seasonality_reply<S: AnalyticsSource>(
    source: &S,
    cfg: &AnalyticsConfig,
    now: DateTime<Utc>,
) -> Result<Seasonality, String> {
    let sc = &cfg.seasonality;
    let ids: Vec<String> = cfg.eia_series.iter().map(|s| s.id.clone()).collect();
    // El año en curso y los de la banda, con un año de margen por las semanas 53.
    let weeks = (sc.band_years + 2) * 53;
    let rows = source.eia_weeks(&ids, now, weeks).await?;
    let series = cfg
        .eia_series
        .iter()
        .map(|s| {
            let values: Vec<WeekValue> = rows
                .iter()
                .filter(|r| r.series_id == s.id && r.retrieved_at <= now)
                .map(|r| WeekValue {
                    period_end: r.period_end,
                    value: r.value,
                })
                .collect();
            eia_out(
                s,
                seasonality::eia_band(&values, sc.band_years, sc.avg_decimals),
            )
        })
        .collect();

    // Un mes antes del primer año, para el retorno de su enero.
    let first_year = now.year() - sc.monthly_years as i32;
    let from = NaiveDate::from_ymd_opt(first_year, 12, 1).unwrap_or_default();
    let to = now.date_naive().succ_opt().unwrap_or(now.date_naive());
    let mut instruments = Vec::with_capacity(sc.monthly_instruments.len());
    for id in &sc.monthly_instruments {
        let inst = InstrumentId::from_str(id).map_err(|e| format!("{id}: {e}"))?;
        let closes = source.daily_closes(&inst, from, to).await?;
        let mut returns = seasonality::monthly_returns(&closes, now, sc.return_decimals);
        // Solo los últimos `monthly_years` años con algún mes terminado.
        if let Some(last) = returns.last().map(|r| r.year) {
            returns.retain(|r| r.year > last - sc.monthly_years as i32);
        }
        let stats = seasonality::month_stats(&returns, sc.return_decimals);
        instruments.push(instrument_out(id, &returns, stats));
    }
    Ok(Seasonality {
        as_of: utc(now),
        label: LABEL,
        eia: EiaOut {
            source: EIA_SOURCE,
            band_years: sc.band_years,
            series,
        },
        monthly: MonthlyOut {
            years: sc.monthly_years,
            instruments,
        },
    })
}

/// Atiende `/api/v1/analytics/*`. Solo `GET`, sin parámetros.
pub async fn respond_analytics<S: AnalyticsSource>(
    source: &S,
    cfg: &AnalyticsConfig,
    method: &str,
    path: &str,
    now: DateTime<Utc>,
) -> Reply {
    if path != SEASONALITY {
        return text(404, "ruta desconocida");
    }
    if method != "GET" {
        return text(405, "solo GET: los estudios son de solo lectura");
    }
    match seasonality_reply(source, cfg, now).await {
        Ok(body) => json(&body),
        Err(e) => {
            eprintln!("gateway: estudios: {e}");
            text(500, "error interno")
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::{TimeDelta, TimeZone};
    use rust_decimal::dec;

    const ANALYTICS: &str = include_str!("../../../../config/analytics.toml");
    const EIA: &str = include_str!("../../../../config/eia.toml");
    const CONTRACT: &str = include_str!("../../../../contracts/gateway_seasonality.v1.schema.json");

    struct Fake {
        eia: Vec<EiaValueRow>,
        daily: Vec<(String, DailyClose)>,
    }

    impl AnalyticsSource for Fake {
        async fn eia_weeks(
            &self,
            ids: &[String],
            at: DateTime<Utc>,
            _weeks: u32,
        ) -> Result<Vec<EiaValueRow>, String> {
            Ok(self
                .eia
                .iter()
                .filter(|r| ids.contains(&r.series_id) && r.retrieved_at <= at)
                .cloned()
                .collect())
        }

        async fn daily_closes(
            &self,
            instrument: &InstrumentId,
            from: NaiveDate,
            to: NaiveDate,
        ) -> Result<Vec<DailyClose>, String> {
            Ok(self
                .daily
                .iter()
                .filter(|(id, c)| id == instrument.as_str() && c.day >= from && c.day < to)
                .map(|(_, c)| c.clone())
                .collect())
        }
    }

    fn cfg() -> AnalyticsConfig {
        AnalyticsConfig::from_toml(ANALYTICS, EIA).unwrap()
    }

    fn day(y: i32, m: u32, d: u32) -> NaiveDate {
        NaiveDate::from_ymd_opt(y, m, d).unwrap()
    }

    fn eia(week: NaiveDate, v: Decimal, read: DateTime<Utc>) -> EiaValueRow {
        EiaValueRow {
            series_id: "PET.WCESTUS1.W".into(),
            period_end: week,
            value: v,
            vintage: "first".into(),
            released_at: Some(read),
            retrieved_at: read,
        }
    }

    fn close(d: NaiveDate, c: Decimal) -> (String, DailyClose) {
        (
            "US500.FUT".into(),
            DailyClose {
                day: d,
                end: d
                    .succ_opt()
                    .unwrap()
                    .and_hms_opt(5, 0, 0)
                    .unwrap()
                    .and_utc(),
                close: c,
            },
        )
    }

    async fn get(src: &Fake, now: DateTime<Utc>) -> serde_json::Value {
        let r = respond_analytics(src, &cfg(), "GET", SEASONALITY, now).await;
        assert_eq!(r.status, 200, "{}", r.body);
        let v: serde_json::Value = serde_json::from_str(&r.body).unwrap();
        let schema = jsonschema::validator_for(&serde_json::from_str(CONTRACT).unwrap()).unwrap();
        let errors: Vec<String> = schema.iter_errors(&v).map(|e| e.to_string()).collect();
        assert!(
            errors.is_empty(),
            "no valida contra el contrato: {errors:?}"
        );
        v
    }

    #[tokio::test]
    async fn seasonality_shows_the_band_and_closed_months_only() {
        let now = Utc.with_ymd_and_hms(2026, 3, 10, 12, 0, 0).unwrap();
        let mut rows = Vec::new();
        for (y, v) in [(2021, 10), (2022, 20), (2023, 30), (2024, 40), (2025, 50)] {
            // La semana ISO 2 de cada año (un viernes).
            let fri = NaiveDate::from_isoywd_opt(y, 2, chrono::Weekday::Fri).unwrap();
            rows.push(eia(fri, Decimal::from(v), now - TimeDelta::days(400)));
        }
        let w2 = NaiveDate::from_isoywd_opt(2026, 2, chrono::Weekday::Fri).unwrap();
        rows.push(eia(w2, dec!(99), now - TimeDelta::days(50)));
        // Leído después del pedido: no existe.
        let w3 = NaiveDate::from_isoywd_opt(2026, 3, chrono::Weekday::Fri).unwrap();
        rows.push(eia(w3, dec!(1), now + TimeDelta::hours(1)));
        let src = Fake {
            eia: rows,
            daily: vec![
                close(day(2025, 12, 31), dec!(100)),
                close(day(2026, 1, 30), dec!(105)),
                close(day(2026, 2, 27), dec!(105)),
                close(day(2026, 3, 9), dec!(200)),
            ],
        };
        let v = get(&src, now).await;
        assert_eq!(v["label"], LABEL);
        let crude = &v["eia"]["series"][0];
        assert_eq!(crude["year"], 2026);
        assert_eq!(
            (crude["band_from"].clone(), crude["band_to"].clone()),
            (2021.into(), 2025.into())
        );
        let wk2 = &crude["weeks"][1];
        assert_eq!(wk2["value"], "99");
        assert_eq!(
            (wk2["min"].clone(), wk2["max"].clone(), wk2["avg"].clone()),
            ("10".into(), "50".into(), "30".into())
        );
        assert_eq!(crude["weeks"][2]["value"], serde_json::Value::Null);
        // Series sin datos: vacías, en el orden de config/eia.toml.
        assert_eq!(v["eia"]["series"][7]["weeks"], serde_json::json!([]));
        let spx = &v["monthly"]["instruments"][0];
        assert_eq!(spx["instrument_id"], "US500.FUT");
        assert_eq!(spx["rows"][0]["year"], 2026);
        let months = spx["rows"][0]["months"].as_array().unwrap();
        assert_eq!(months[0], "5");
        assert_eq!(months[1], "0");
        // Marzo sigue abierto.
        assert_eq!(months[2], serde_json::Value::Null);
        assert_eq!(spx["stats"][0]["n"], 1);
        assert_eq!(spx["stats"][1]["positive"], 0);
    }

    #[tokio::test]
    async fn only_get_on_known_routes() {
        let now = Utc::now();
        let src = Fake {
            eia: vec![],
            daily: vec![],
        };
        assert_eq!(
            respond_analytics(&src, &cfg(), "POST", SEASONALITY, now)
                .await
                .status,
            405
        );
        assert_eq!(
            respond_analytics(&src, &cfg(), "GET", "/api/v1/analytics/x", now)
                .await
                .status,
            404
        );
        assert!(is_analytics_route(SEASONALITY));
        assert!(!is_analytics_route("/api/v1/energy"));
        let v = get(&src, now).await;
        assert_eq!(v["eia"]["series"][0]["year"], serde_json::Value::Null);
    }
}
