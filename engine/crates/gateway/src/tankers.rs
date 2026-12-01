//! Buques tanque con carga estimada, para la vista Energía (#1049), **solo lectura**:
//!
//! | Ruta | Contrato |
//! |---|---|
//! | `GET /api/v1/tankers` | `gateway_tankers.v1` |
//!
//! Lee la foto más nueva de `tanker_estimates` (la escribe Python, `cfds_intel.tankers snapshot`,
//! #1048) con `computed_at` en los últimos `[tankers] max_age_minutes`, hasta la hora del pedido.
//! La carga es una estimación por calado, no una medición. No es una señal.

use std::future::Future;

use cfds_storage::{PgStore, TankerRow};
use chrono::{DateTime, TimeDelta, Utc};
use rust_decimal::Decimal;
use rust_decimal::prelude::ToPrimitive;
use serde::{Deserialize, Serialize};

use crate::{Reply, json, text, utc_secs};

const TANKERS: &str = "/api/v1/tankers";
const SOURCE: &str = "AISStream.io; carga estimada por calado (adaptado de Tanker Tracker, MIT)";

/// `[tankers]` de `config/gateway.toml`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TankersConfig {
    pub max_age_minutes: u32,
}

impl TankersConfig {
    pub fn from_toml(gateway: &str) -> Result<Self, String> {
        #[derive(Deserialize)]
        struct Raw {
            tankers: RawSection,
        }
        #[derive(Deserialize)]
        #[serde(deny_unknown_fields)]
        struct RawSection {
            max_age_minutes: u32,
        }
        let max_age_minutes = toml::from_str::<Raw>(gateway)
            .map_err(|e| e.to_string())?
            .tankers
            .max_age_minutes;
        if !(1..=1440).contains(&max_age_minutes) {
            return Err("tankers.max_age_minutes tiene que estar entre 1 y 1440".into());
        }
        Ok(Self { max_age_minutes })
    }
}

/// De dónde sale la foto. En producción, PostgreSQL.
pub trait TankersSource: Sync {
    fn latest(
        &self,
        since: DateTime<Utc>,
        until: DateTime<Utc>,
    ) -> impl Future<Output = Result<Vec<TankerRow>, String>> + Send;
}

impl TankersSource for PgStore {
    async fn latest(
        &self,
        since: DateTime<Utc>,
        until: DateTime<Utc>,
    ) -> Result<Vec<TankerRow>, String> {
        self.tankers_latest(since, until)
            .await
            .map_err(|e| e.to_string())
    }
}

/// `true` si la ruta es de este módulo.
pub fn is_tankers_route(path: &str) -> bool {
    path == TANKERS
}

#[derive(Debug, Serialize)]
struct Body {
    as_of: String,
    computed_at: Option<String>,
    max_age_minutes: u32,
    source: &'static str,
    summary: Summary,
    vessels: Vec<TankerOut>,
}

#[derive(Debug, Default, Serialize)]
struct Summary {
    vessels: usize,
    laden: usize,
    partly_laden: usize,
    ballast: usize,
    unknown: usize,
    cargo_t: f64,
    floating_storage: usize,
    sanctioned: usize,
}

#[derive(Debug, Serialize)]
struct TankerOut {
    mmsi: String,
    imo: Option<i32>,
    name: Option<String>,
    category: String,
    lat: f64,
    lon: f64,
    zone_id: String,
    position_at: String,
    load_state: String,
    reason: Option<String>,
    warning: Option<String>,
    size_class: Option<String>,
    load_fraction: Option<f32>,
    cargo_t: Option<f32>,
    barrels_low: Option<f32>,
    barrels_high: Option<f32>,
    basis: Option<String>,
    stationary_since: Option<String>,
    floating_storage: bool,
    sanction_list_at: Option<String>,
    sanction_name: Option<String>,
    sanction_programs: Option<String>,
}

fn summarize(rows: &[TankerRow]) -> Summary {
    let mut s = Summary {
        vessels: rows.len(),
        ..Summary::default()
    };
    // La suma en decimal: el lint del motor no deja aritmética de float.
    let mut cargo = Decimal::ZERO;
    for r in rows {
        match r.load_state.as_str() {
            "laden" => s.laden += 1,
            "partly_laden" => s.partly_laden += 1,
            "ballast" => s.ballast += 1,
            _ => s.unknown += 1,
        }
        cargo += r
            .cargo_t
            .and_then(Decimal::from_f32_retain)
            .unwrap_or_default();
        s.floating_storage += usize::from(r.floating_storage);
        s.sanctioned += usize::from(r.sanction_name.is_some());
    }
    s.cargo_t = cargo.round().to_f64().unwrap_or_default();
    s
}

/// Atiende `/api/v1/tankers`. Solo `GET`, sin parámetros.
pub async fn respond_tankers<S: TankersSource>(
    source: &S,
    cfg: &TankersConfig,
    method: &str,
    path: &str,
    now: DateTime<Utc>,
) -> Reply {
    if !is_tankers_route(path) {
        return text(404, "ruta desconocida");
    }
    if method != "GET" {
        return text(405, "solo GET: los buques son de solo lectura");
    }
    let since = now - TimeDelta::minutes(i64::from(cfg.max_age_minutes));
    let rows: Vec<TankerRow> = match source.latest(since, now).await {
        Ok(r) => r
            .into_iter()
            .filter(|r| r.computed_at > since && r.computed_at <= now && r.position_at <= now)
            .collect(),
        Err(e) => {
            eprintln!("gateway: buques tanque: {e}");
            return text(500, "error interno");
        }
    };
    let body = Body {
        as_of: utc_secs(now),
        computed_at: rows.iter().map(|r| r.computed_at).max().map(utc_secs),
        max_age_minutes: cfg.max_age_minutes,
        source: SOURCE,
        summary: summarize(&rows),
        vessels: rows
            .into_iter()
            .map(|r| TankerOut {
                mmsi: r.mmsi,
                imo: r.imo,
                name: r.name,
                category: r.category,
                lat: r.lat,
                lon: r.lon,
                zone_id: r.zone_id,
                position_at: utc_secs(r.position_at),
                load_state: r.load_state,
                reason: r.reason,
                warning: r.warning,
                size_class: r.size_class,
                load_fraction: r.load_fraction,
                cargo_t: r.cargo_t,
                barrels_low: r.barrels_low,
                barrels_high: r.barrels_high,
                basis: r.basis,
                stationary_since: r.stationary_since.map(utc_secs),
                floating_storage: r.floating_storage,
                sanction_list_at: r.sanction_list_at.map(utc_secs),
                sanction_name: r.sanction_name,
                sanction_programs: r.sanction_programs,
            })
            .collect(),
    };
    json(&body, "buques tanque")
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::TimeZone;

    const GATEWAY: &str = include_str!("../../../../config/gateway.toml");
    const CONTRACT: &str = include_str!("../../../../contracts/gateway_tankers.v1.schema.json");

    struct Fake(Vec<TankerRow>, bool);

    impl TankersSource for Fake {
        async fn latest(
            &self,
            _since: DateTime<Utc>,
            _until: DateTime<Utc>,
        ) -> Result<Vec<TankerRow>, String> {
            if self.1 {
                return Err("sin base".into());
            }
            Ok(self.0.clone())
        }
    }

    fn row(mmsi: &str, at: DateTime<Utc>, state: &str) -> TankerRow {
        TankerRow {
            mmsi: mmsi.into(),
            computed_at: at,
            imo: Some(9_123_456),
            name: Some("TEST VLCC".into()),
            category: "tanker_crude".into(),
            lat: 25.9,
            lon: 56.6,
            zone_id: "chokepoint6".into(),
            position_at: at - TimeDelta::minutes(10),
            load_state: state.into(),
            reason: None,
            warning: None,
            size_class: Some("VLCC".into()),
            load_fraction: Some(0.9),
            cargo_t: Some(250_000.0),
            barrels_low: Some(1_700_000.0),
            barrels_high: Some(1_900_000.0),
            basis: Some("class".into()),
            stationary_since: Some(at - TimeDelta::days(8)),
            floating_storage: state == "laden",
            sanction_list_at: Some(at - TimeDelta::days(1)),
            sanction_name: Some("TEST VLCC".into()),
            sanction_programs: Some("IRAN".into()),
        }
    }

    #[test]
    fn config_reads_max_age() {
        assert_eq!(
            TankersConfig::from_toml(GATEWAY).unwrap().max_age_minutes,
            180
        );
        assert!(TankersConfig::from_toml("[tankers]\nmax_age_minutes = 0\n").is_err());
        assert!(TankersConfig::from_toml("[tankers]\nmax_age_minutes = 5\nx = 1\n").is_err());
    }

    #[tokio::test]
    async fn summary_window_and_contract() {
        let now = Utc.with_ymd_and_hms(2026, 12, 1, 12, 0, 0).unwrap();
        let at = now - TimeDelta::minutes(30);
        let src = Fake(
            vec![
                row("538000001", at, "laden"),
                row("538000002", at, "ballast"),
                row("538000003", now + TimeDelta::minutes(5), "laden"),
            ],
            false,
        );
        let cfg = TankersConfig::from_toml(GATEWAY).unwrap();
        let r = respond_tankers(&src, &cfg, "GET", TANKERS, now).await;
        assert_eq!(r.status, 200);
        let v: serde_json::Value = serde_json::from_str(&r.body).unwrap();
        let schema = jsonschema::validator_for(&serde_json::from_str(CONTRACT).unwrap()).unwrap();
        let errors: Vec<String> = schema.iter_errors(&v).map(|e| e.to_string()).collect();
        assert!(
            errors.is_empty(),
            "no valida contra gateway_tankers.v1: {errors:?}"
        );
        assert_eq!(v["computed_at"], "2026-12-01T11:30:00Z");
        assert_eq!(v["summary"]["vessels"], 2);
        assert_eq!(v["summary"]["laden"], 1);
        assert_eq!(v["summary"]["ballast"], 1);
        assert_eq!(v["summary"]["floating_storage"], 1);
        assert_eq!(v["summary"]["sanctioned"], 2);
        assert_eq!(v["summary"]["cargo_t"], 500_000.0);

        let empty = respond_tankers(&Fake(vec![], false), &cfg, "GET", TANKERS, now).await;
        let v: serde_json::Value = serde_json::from_str(&empty.body).unwrap();
        assert!(v["computed_at"].is_null());
        assert!(schema.is_valid(&v));
    }

    #[tokio::test]
    async fn only_get_on_its_route_and_500_on_db_error() {
        let now = Utc::now();
        let cfg = TankersConfig {
            max_age_minutes: 60,
        };
        let ok = Fake(vec![], false);
        assert_eq!(
            respond_tankers(&ok, &cfg, "POST", TANKERS, now)
                .await
                .status,
            405
        );
        assert_eq!(
            respond_tankers(&ok, &cfg, "GET", "/api/v1/x", now)
                .await
                .status,
            404
        );
        let bad = Fake(vec![], true);
        assert_eq!(
            respond_tankers(&bad, &cfg, "GET", TANKERS, now)
                .await
                .status,
            500
        );
        assert!(is_tankers_route(TANKERS));
    }
}
