//! Energía semanal de la EIA para el panel de la terminal (#882, ADR 0021), **solo lectura**:
//!
//! | Ruta | Contrato |
//! |---|---|
//! | `GET /api/v1/energy` | `gateway_energy.v1` |
//!
//! Lee `eia_weekly_values`, que escribe Python (`cfds_intel.energy`). Sin mirar el futuro: de cada
//! semana sale la última lectura hecha hasta la hora del pedido (`retrieved_at ≤ ahora`). Los
//! valores van tal cual los dio la EIA. El único cálculo, `change` (valor menos el de la semana
//! anterior), es **nuestro** y se rotula así en la UI (ADR 0021 §6.2). No es una señal.

use std::future::Future;

use cfds_storage::{EiaValueRow, PgStore};
use chrono::{DateTime, SecondsFormat, TimeDelta, Utc};
use rust_decimal::Decimal;
use serde::{Deserialize, Serialize};

use crate::Reply;

const ENERGY: &str = "/api/v1/energy";
const SOURCE: &str = "U.S. Energy Information Administration";

/// Una serie de `config/eia.toml` (solo lo que muestra el panel).
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct EiaSeries {
    pub id: String,
    pub title: String,
    pub report: String,
    pub unit: String,
}

/// `[energy]` de `config/gateway.toml` y las series de `config/eia.toml`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EnergyConfig {
    /// Semanas que devuelve cada serie.
    pub weeks: u32,
    pub series: Vec<EiaSeries>,
}

impl EnergyConfig {
    pub fn from_toml(gateway: &str, eia: &str) -> Result<Self, String> {
        #[derive(Deserialize)]
        struct RawGateway {
            energy: RawEnergy,
        }
        #[derive(Deserialize)]
        #[serde(deny_unknown_fields)]
        struct RawEnergy {
            weeks: u32,
        }
        #[derive(Deserialize)]
        struct RawEia {
            series: Vec<EiaSeries>,
        }
        let weeks = toml::from_str::<RawGateway>(gateway)
            .map_err(|e| e.to_string())?
            .energy
            .weeks;
        if !(1..=520).contains(&weeks) {
            return Err("energy.weeks tiene que estar entre 1 y 520".into());
        }
        let series = toml::from_str::<RawEia>(eia)
            .map_err(|e| format!("config/eia.toml: {e}"))?
            .series;
        if series.is_empty() {
            return Err("config/eia.toml no tiene series".into());
        }
        Ok(Self { weeks, series })
    }
}

/// De dónde salen los valores. En producción, PostgreSQL.
pub trait EnergySource: Sync {
    fn latest_weeks(
        &self,
        series_ids: &[String],
        at: DateTime<Utc>,
        weeks: u32,
    ) -> impl Future<Output = Result<Vec<EiaValueRow>, String>> + Send;
}

impl EnergySource for PgStore {
    async fn latest_weeks(
        &self,
        series_ids: &[String],
        at: DateTime<Utc>,
        weeks: u32,
    ) -> Result<Vec<EiaValueRow>, String> {
        self.eia_latest_weeks(series_ids, at, weeks)
            .await
            .map_err(|e| e.to_string())
    }
}

/// `true` si la ruta es de este módulo.
pub fn is_energy_route(path: &str) -> bool {
    path == ENERGY
}

#[derive(Debug, Serialize)]
struct Energy {
    as_of: String,
    source: &'static str,
    series: Vec<SeriesOut>,
}

#[derive(Debug, Serialize)]
struct SeriesOut {
    series_id: String,
    title: String,
    report: String,
    unit: String,
    points: Vec<PointOut>,
}

#[derive(Debug, Serialize, PartialEq, Eq)]
struct PointOut {
    period_end: String,
    value: String,
    vintage: String,
    released_at: Option<String>,
    retrieved_at: String,
    change: Option<String>,
}

fn utc(t: DateTime<Utc>) -> String {
    t.to_rfc3339_opts(SecondsFormat::Secs, true)
}

fn dec(d: Decimal) -> String {
    d.normalize().to_string()
}

/// Puntos de una serie (en orden de semana, con una semana de más al principio para el cambio
/// de la más vieja): el cambio contra la semana anterior solo si esa semana está.
fn points(rows: &[&EiaValueRow], weeks: usize) -> Vec<PointOut> {
    let mut out: Vec<PointOut> = rows
        .iter()
        .enumerate()
        .map(|(i, r)| {
            let prev = i.checked_sub(1).map(|j| rows[j]);
            let change = prev
                .filter(|p| r.period_end - p.period_end == TimeDelta::days(7))
                .map(|p| dec(r.value - p.value));
            PointOut {
                period_end: r.period_end.to_string(),
                value: dec(r.value),
                vintage: r.vintage.clone(),
                released_at: r.released_at.map(utc),
                retrieved_at: utc(r.retrieved_at),
                change,
            }
        })
        .collect();
    let extra = out.len().saturating_sub(weeks);
    out.drain(..extra);
    out
}

fn text(status: u16, body: &str) -> Reply {
    Reply {
        status,
        content_type: "text/plain; charset=utf-8",
        body: body.to_owned(),
    }
}

/// Atiende `/api/v1/energy`. Solo `GET`, sin parámetros.
pub async fn respond_energy<S: EnergySource>(
    source: &S,
    cfg: &EnergyConfig,
    method: &str,
    path: &str,
    now: DateTime<Utc>,
) -> Reply {
    if !is_energy_route(path) {
        return text(404, "ruta desconocida");
    }
    if method != "GET" {
        return text(405, "solo GET: la energía es de solo lectura");
    }
    let ids: Vec<String> = cfg.series.iter().map(|s| s.id.clone()).collect();
    let rows = match source.latest_weeks(&ids, now, cfg.weeks + 1).await {
        Ok(r) => r,
        Err(e) => {
            eprintln!("gateway: energía: {e}");
            return text(500, "error interno");
        }
    };
    let series = cfg
        .series
        .iter()
        .map(|s| {
            let mut mine: Vec<&EiaValueRow> = rows
                .iter()
                .filter(|r| r.series_id == s.id && r.retrieved_at <= now)
                .collect();
            mine.sort_by_key(|r| r.period_end);
            SeriesOut {
                series_id: s.id.clone(),
                title: s.title.clone(),
                report: s.report.clone(),
                unit: s.unit.clone(),
                points: points(&mine, cfg.weeks as usize),
            }
        })
        .collect();
    let body = Energy {
        as_of: utc(now),
        source: SOURCE,
        series,
    };
    match serde_json::to_string(&body) {
        Ok(body) => Reply {
            status: 200,
            content_type: "application/json",
            body,
        },
        Err(e) => {
            eprintln!("gateway: energía: no se pudo serializar: {e}");
            text(500, "error interno")
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::{NaiveDate, TimeZone};
    use std::str::FromStr;

    const GATEWAY: &str = include_str!("../../../../config/gateway.toml");
    const EIA: &str = include_str!("../../../../config/eia.toml");

    struct Fake(Vec<EiaValueRow>);

    impl EnergySource for Fake {
        async fn latest_weeks(
            &self,
            ids: &[String],
            at: DateTime<Utc>,
            weeks: u32,
        ) -> Result<Vec<EiaValueRow>, String> {
            assert!(weeks >= 2);
            Ok(self
                .0
                .iter()
                .filter(|r| ids.contains(&r.series_id) && r.retrieved_at <= at)
                .cloned()
                .collect())
        }
    }

    fn day(y: i32, m: u32, d: u32) -> NaiveDate {
        NaiveDate::from_ymd_opt(y, m, d).unwrap()
    }

    fn row(id: &str, week: NaiveDate, v: &str, read: DateTime<Utc>) -> EiaValueRow {
        EiaValueRow {
            series_id: id.into(),
            period_end: week,
            value: Decimal::from_str(v).unwrap(),
            vintage: "first".into(),
            released_at: Some(Utc.with_ymd_and_hms(2026, 11, 18, 15, 30, 0).unwrap()),
            retrieved_at: read,
        }
    }

    fn cfg() -> EnergyConfig {
        EnergyConfig::from_toml(GATEWAY, EIA).unwrap()
    }

    #[test]
    fn config_reads_the_eia_series() {
        let c = cfg();
        assert_eq!(c.series.len(), 8);
        assert_eq!(c.series[0].id, "PET.WCESTUS1.W");
        assert_eq!(c.series[7].unit, "bcf");
        assert!(EnergyConfig::from_toml("[energy]\nweeks = 0\n", EIA).is_err());
        assert!(EnergyConfig::from_toml("[energy]\nweeks = 4\nx = 1\n", EIA).is_err());
    }

    const CONTRACT: &str = include_str!("../../../../contracts/gateway_energy.v1.schema.json");

    async fn get(src: &Fake, now: DateTime<Utc>) -> serde_json::Value {
        let r = respond_energy(src, &cfg(), "GET", ENERGY, now).await;
        assert_eq!(r.status, 200);
        let v: serde_json::Value = serde_json::from_str(&r.body).unwrap();
        let schema = jsonschema::validator_for(&serde_json::from_str(CONTRACT).unwrap()).unwrap();
        let errors: Vec<String> = schema.iter_errors(&v).map(|e| e.to_string()).collect();
        assert!(
            errors.is_empty(),
            "no valida contra gateway_energy.v1: {errors:?}"
        );
        v
    }

    #[tokio::test]
    async fn weekly_change_only_between_consecutive_weeks() {
        let read = Utc.with_ymd_and_hms(2026, 11, 26, 16, 0, 0).unwrap();
        let src = Fake(vec![
            row("PET.WCESTUS1.W", day(2026, 10, 30), "430000", read),
            row("PET.WCESTUS1.W", day(2026, 11, 13), "431165.50", read),
            row("PET.WCESTUS1.W", day(2026, 11, 20), "430000", read),
        ]);
        let v = get(&src, read).await;
        assert_eq!(v["source"], SOURCE);
        assert_eq!(v["as_of"], "2026-11-26T16:00:00Z");
        let crude = &v["series"][0]["points"];
        assert_eq!(crude[0]["change"], serde_json::Value::Null);
        // Falta la semana del 6-11: no hay cambio para la del 13-11.
        assert_eq!(crude[1]["value"], "431165.5");
        assert_eq!(crude[1]["change"], serde_json::Value::Null);
        assert_eq!(crude[2]["change"], "-1165.5");
        assert_eq!(crude[2]["released_at"], "2026-11-18T15:30:00Z");
        // Las series sin valores salen vacías, en el orden de config/eia.toml.
        assert_eq!(v["series"].as_array().unwrap().len(), 8);
        assert_eq!(v["series"][7]["points"], serde_json::json!([]));
    }

    #[tokio::test]
    async fn nothing_read_after_now_is_shown() {
        let before = Utc.with_ymd_and_hms(2026, 11, 25, 15, 0, 0).unwrap();
        let after = Utc.with_ymd_and_hms(2026, 11, 25, 15, 31, 0).unwrap();
        let src = Fake(vec![
            row("PET.WCESTUS1.W", day(2026, 11, 13), "1", before),
            row("PET.WCESTUS1.W", day(2026, 11, 20), "2", after),
        ]);
        let v = get(&src, before).await;
        let pts = v["series"][0]["points"].as_array().unwrap();
        assert_eq!(pts.len(), 1);
        assert_eq!(pts[0]["period_end"], "2026-11-13");
    }

    #[tokio::test]
    async fn keeps_only_configured_weeks_with_change_on_the_oldest() {
        let read = Utc.with_ymd_and_hms(2026, 11, 26, 16, 0, 0).unwrap();
        let weeks = cfg().weeks as usize;
        let start = day(2026, 11, 20);
        let rows: Vec<EiaValueRow> = (0..=weeks as i64)
            .map(|k| {
                let d = start - TimeDelta::days(7 * k);
                row("PET.WCESTUS1.W", d, &k.to_string(), read)
            })
            .collect();
        let v = get(&Fake(rows), read).await;
        let pts = v["series"][0]["points"].as_array().unwrap();
        assert_eq!(pts.len(), weeks);
        assert_eq!(pts[0]["change"], "-1");
    }

    #[tokio::test]
    async fn only_get_on_its_route() {
        let now = Utc::now();
        let src = Fake(vec![]);
        assert_eq!(
            respond_energy(&src, &cfg(), "POST", ENERGY, now)
                .await
                .status,
            405
        );
        assert_eq!(
            respond_energy(&src, &cfg(), "GET", "/api/v1/x", now)
                .await
                .status,
            404
        );
        assert!(is_energy_route(ENERGY));
    }
}
