//! Buques tanque cerca de los pasos estrechos, para el globo (ADR 0022 fase 2, #1016), **solo
//! lectura**:
//!
//! | Ruta | Contrato |
//! |---|---|
//! | `GET /api/v1/vessels` | `gateway_vessels.v1` |
//!
//! Lee `vessel_positions`, que escribe Python (`cfds_intel.chokepoints ais --serve`). De cada
//! buque sale su última posición en los últimos `[vessels] minutes`, solo lo recibido hasta la hora
//! del pedido. Datos de AISStream tal cual. No es una señal.

use std::future::Future;

use cfds_storage::{PgStore, VesselRow};
use chrono::{DateTime, SecondsFormat, TimeDelta, Utc};
use serde::{Deserialize, Serialize};

use crate::Reply;

const VESSELS: &str = "/api/v1/vessels";
const SOURCE: &str = "AISStream.io";

/// `[vessels]` de `config/gateway.toml`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct VesselsConfig {
    pub minutes: u32,
}

impl VesselsConfig {
    pub fn from_toml(gateway: &str) -> Result<Self, String> {
        #[derive(Deserialize)]
        struct Raw {
            vessels: RawSection,
        }
        #[derive(Deserialize)]
        #[serde(deny_unknown_fields)]
        struct RawSection {
            minutes: u32,
        }
        let minutes = toml::from_str::<Raw>(gateway)
            .map_err(|e| e.to_string())?
            .vessels
            .minutes;
        if !(1..=1440).contains(&minutes) {
            return Err("vessels.minutes tiene que estar entre 1 y 1440".into());
        }
        Ok(Self { minutes })
    }
}

/// De dónde salen las posiciones. En producción, PostgreSQL.
pub trait VesselsSource: Sync {
    fn latest(
        &self,
        since: DateTime<Utc>,
        until: DateTime<Utc>,
    ) -> impl Future<Output = Result<Vec<VesselRow>, String>> + Send;
}

impl VesselsSource for PgStore {
    async fn latest(
        &self,
        since: DateTime<Utc>,
        until: DateTime<Utc>,
    ) -> Result<Vec<VesselRow>, String> {
        self.vessels_latest(since, until)
            .await
            .map_err(|e| e.to_string())
    }
}

/// `true` si la ruta es de este módulo.
pub fn is_vessels_route(path: &str) -> bool {
    path == VESSELS
}

#[derive(Debug, Serialize)]
struct Body {
    as_of: String,
    window_minutes: u32,
    source: &'static str,
    vessels: Vec<VesselOut>,
}

#[derive(Debug, Serialize)]
struct VesselOut {
    mmsi: String,
    name: Option<String>,
    ship_type: i16,
    chokepoint_id: String,
    lat: f64,
    lon: f64,
    sog: Option<f32>,
    cog: Option<f32>,
    destination: Option<String>,
    available_at: String,
}

fn utc(t: DateTime<Utc>) -> String {
    t.to_rfc3339_opts(SecondsFormat::Secs, true)
}

fn text(status: u16, body: &str) -> Reply {
    Reply {
        status,
        content_type: "text/plain; charset=utf-8",
        body: body.to_owned(),
    }
}

/// Atiende `/api/v1/vessels`. Solo `GET`, sin parámetros.
pub async fn respond_vessels<S: VesselsSource>(
    source: &S,
    cfg: &VesselsConfig,
    method: &str,
    path: &str,
    now: DateTime<Utc>,
) -> Reply {
    if !is_vessels_route(path) {
        return text(404, "ruta desconocida");
    }
    if method != "GET" {
        return text(405, "solo GET: los buques son de solo lectura");
    }
    let since = now - TimeDelta::minutes(i64::from(cfg.minutes));
    let rows = match source.latest(since, now).await {
        Ok(r) => r,
        Err(e) => {
            eprintln!("gateway: buques: {e}");
            return text(500, "error interno");
        }
    };
    let vessels = rows
        .into_iter()
        .filter(|r| r.available_at > since && r.available_at <= now)
        .map(|r| VesselOut {
            mmsi: r.mmsi,
            name: r.name,
            ship_type: r.ship_type,
            chokepoint_id: r.chokepoint_id,
            lat: r.lat,
            lon: r.lon,
            sog: r.sog,
            cog: r.cog,
            destination: r.destination,
            available_at: utc(r.available_at),
        })
        .collect();
    let body = Body {
        as_of: utc(now),
        window_minutes: cfg.minutes,
        source: SOURCE,
        vessels,
    };
    match serde_json::to_string(&body) {
        Ok(body) => Reply {
            status: 200,
            content_type: "application/json",
            body,
        },
        Err(e) => {
            eprintln!("gateway: buques: no se pudo serializar: {e}");
            text(500, "error interno")
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::TimeZone;

    const GATEWAY: &str = include_str!("../../../../config/gateway.toml");
    const CONTRACT: &str = include_str!("../../../../contracts/gateway_vessels.v1.schema.json");

    struct Fake(Vec<VesselRow>, bool);

    impl VesselsSource for Fake {
        async fn latest(
            &self,
            _since: DateTime<Utc>,
            _until: DateTime<Utc>,
        ) -> Result<Vec<VesselRow>, String> {
            if self.1 {
                return Err("sin base".into());
            }
            // Devuelve todo: la ruta tiene que filtrar la ventana igual.
            Ok(self.0.clone())
        }
    }

    fn row(mmsi: &str, at: DateTime<Utc>) -> VesselRow {
        VesselRow {
            mmsi: mmsi.into(),
            name: Some("TEST TANKER".into()),
            ship_type: 80,
            chokepoint_id: "chokepoint6".into(),
            lat: 26.5,
            lon: 56.5,
            sog: Some(11.5),
            cog: None,
            destination: None,
            available_at: at,
        }
    }

    #[test]
    fn config_reads_minutes() {
        assert_eq!(VesselsConfig::from_toml(GATEWAY).unwrap().minutes, 60);
        assert!(VesselsConfig::from_toml("[vessels]\nminutes = 0\n").is_err());
        assert!(VesselsConfig::from_toml("[vessels]\nminutes = 5\nx = 1\n").is_err());
    }

    #[tokio::test]
    async fn only_the_window_and_validates_against_the_contract() {
        let now = Utc.with_ymd_and_hms(2026, 11, 30, 20, 0, 0).unwrap();
        let src = Fake(
            vec![
                row("538000001", now - TimeDelta::minutes(5)),
                row("538000002", now - TimeDelta::minutes(61)),
                row("538000003", now + TimeDelta::minutes(1)),
            ],
            false,
        );
        let cfg = VesselsConfig::from_toml(GATEWAY).unwrap();
        let r = respond_vessels(&src, &cfg, "GET", VESSELS, now).await;
        assert_eq!(r.status, 200);
        let v: serde_json::Value = serde_json::from_str(&r.body).unwrap();
        let schema = jsonschema::validator_for(&serde_json::from_str(CONTRACT).unwrap()).unwrap();
        let errors: Vec<String> = schema.iter_errors(&v).map(|e| e.to_string()).collect();
        assert!(
            errors.is_empty(),
            "no valida contra gateway_vessels.v1: {errors:?}"
        );
        let list = v["vessels"].as_array().unwrap();
        assert_eq!(list.len(), 1);
        assert_eq!(list[0]["mmsi"], "538000001");
        assert_eq!(list[0]["available_at"], "2026-11-30T19:55:00Z");
        assert_eq!(v["window_minutes"], 60);
        assert_eq!(v["source"], SOURCE);
    }

    #[tokio::test]
    async fn only_get_on_its_route_and_500_on_db_error() {
        let now = Utc::now();
        let cfg = VesselsConfig { minutes: 60 };
        let ok = Fake(vec![], false);
        assert_eq!(
            respond_vessels(&ok, &cfg, "POST", VESSELS, now)
                .await
                .status,
            405
        );
        assert_eq!(
            respond_vessels(&ok, &cfg, "GET", "/api/v1/x", now)
                .await
                .status,
            404
        );
        let bad = Fake(vec![], true);
        assert_eq!(
            respond_vessels(&bad, &cfg, "GET", VESSELS, now)
                .await
                .status,
            500
        );
        assert!(is_vessels_route(VESSELS));
    }
}
