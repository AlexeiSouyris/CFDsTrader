//! Flota oscura (#1120), **solo lectura**:
//!
//! | Ruta | Contrato |
//! |---|---|
//! | `GET /api/v1/ais/dark-fleet` | `gateway_dark_fleet.v1` |
//!
//! Lee de PostgreSQL las posiciones de los buques tanque que pasaron por las cajas de transbordo y
//! las horas en que la fuente veía cada caja, y llama a `cfds_analytics::dark_fleet` (el cálculo).
//! El almacenamiento flotante no se recalcula: sale de la última foto de `tanker_estimates`
//! (#1058). Nada posterior a la hora del pedido. La respuesta se guarda `cache_minutes`.

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::future::Future;
use std::sync::Mutex;

use cfds_analytics::dark_fleet::{DarkFleetConfig, Fix, find_gaps};
use cfds_storage::{AisBoxFixRow, PgStore};
use chrono::{DateTime, SecondsFormat, TimeDelta, Utc};
use rust_decimal::Decimal;
use rust_decimal::prelude::ToPrimitive;
use serde::Serialize;

use crate::Reply;

pub const DARK_FLEET: &str = "/api/v1/ais/dark-fleet";
const SOURCE: &str = "AIS propio (ais_positions)";
const UNCERTAINTY: &str = "Hueco de AIS ≠ apagado intencional: la cobertura tiene zonas ciegas, hay interferencia y pasados 7 días se guarda una posición por hora. Es contexto con incertidumbre, no una acusación ni una señal.";

/// De dónde salen los datos. En producción, PostgreSQL.
pub trait DarkFleetSource: Sync {
    fn box_tracks(
        &self,
        boxes: &[[f64; 4]],
        categories: &[String],
        since: DateTime<Utc>,
        until: DateTime<Utc>,
    ) -> impl Future<Output = Result<Vec<AisBoxFixRow>, String>> + Send;

    fn box_hours(
        &self,
        bounds: [f64; 4],
        since: DateTime<Utc>,
        until: DateTime<Utc>,
    ) -> impl Future<Output = Result<Vec<DateTime<Utc>>, String>> + Send;

    /// MMSI marcados como posible almacenamiento flotante en la última foto hasta `until`.
    fn floating_storage(
        &self,
        since: DateTime<Utc>,
        until: DateTime<Utc>,
    ) -> impl Future<Output = Result<Vec<String>, String>> + Send;
}

impl DarkFleetSource for PgStore {
    async fn box_tracks(
        &self,
        boxes: &[[f64; 4]],
        categories: &[String],
        since: DateTime<Utc>,
        until: DateTime<Utc>,
    ) -> Result<Vec<AisBoxFixRow>, String> {
        self.ais_box_tracks(boxes, categories, since, until)
            .await
            .map_err(|e| e.to_string())
    }

    async fn box_hours(
        &self,
        bounds: [f64; 4],
        since: DateTime<Utc>,
        until: DateTime<Utc>,
    ) -> Result<Vec<DateTime<Utc>>, String> {
        self.ais_box_hours(bounds, since, until)
            .await
            .map_err(|e| e.to_string())
    }

    async fn floating_storage(
        &self,
        since: DateTime<Utc>,
        until: DateTime<Utc>,
    ) -> Result<Vec<String>, String> {
        Ok(self
            .tankers_latest(since, until)
            .await
            .map_err(|e| e.to_string())?
            .into_iter()
            .filter(|r| r.floating_storage)
            .map(|r| r.mmsi)
            .collect())
    }
}

/// La respuesta guardada en memoria.
#[derive(Debug, Default)]
pub struct DarkFleetCache(Mutex<Option<(DateTime<Utc>, Reply)>>);

/// `true` si la ruta es de este módulo.
pub fn is_dark_fleet_route(path: &str) -> bool {
    path == DARK_FLEET
}

#[derive(Debug, Serialize)]
struct Body<'a> {
    as_of: String,
    uncertainty: &'static str,
    source: &'static str,
    definition: Definition<'a>,
    boxes: Vec<BoxOut<'a>>,
    gaps: Vec<GapOut>,
}

#[derive(Debug, Serialize)]
struct Definition<'a> {
    categories: &'a [String],
    min_gap_hours: u32,
    lookback_days: u32,
    min_coverage: f64,
}

#[derive(Debug, Serialize)]
struct BoxOut<'a> {
    id: &'a str,
    name: &'a str,
    bounds: [f64; 4],
}

#[derive(Debug, Serialize)]
struct FixOut {
    at: String,
    lat: f64,
    lon: f64,
}

#[derive(Debug, Serialize)]
struct GapOut {
    mmsi: String,
    imo: Option<i32>,
    name: Option<String>,
    category: String,
    box_id: String,
    last_seen: FixOut,
    reappeared: FixOut,
    hours: f64,
    moved_km: f64,
    reappeared_inside: bool,
    coverage: f64,
    floating_storage: bool,
}

fn utc(t: DateTime<Utc>) -> String {
    t.to_rfc3339_opts(SecondsFormat::Secs, true)
}

fn num(d: Decimal) -> f64 {
    d.to_f64().unwrap_or_default()
}

fn fix_out(f: &Fix) -> FixOut {
    FixOut {
        at: utc(f.at),
        lat: f.lat,
        lon: f.lon,
    }
}

fn text(status: u16, body: &str) -> Reply {
    Reply {
        status,
        content_type: "text/plain; charset=utf-8",
        body: body.to_owned(),
    }
}

async fn build<S: DarkFleetSource>(
    source: &S,
    cfg: &DarkFleetConfig,
    floating_max_age_minutes: u32,
    now: DateTime<Utc>,
) -> Result<String, String> {
    // Un día más que lookback_days: la posición anterior a un hueco que empieza en el borde.
    let since = now - TimeDelta::days(i64::from(cfg.lookback_days) + 1);
    let bounds: Vec<[f64; 4]> = cfg.boxes.iter().map(|b| b.bounds).collect();
    let rows = source
        .box_tracks(&bounds, &cfg.categories, since, now)
        .await?;
    let mut hours: BTreeMap<String, BTreeSet<DateTime<Utc>>> = BTreeMap::new();
    for b in &cfg.boxes {
        let h = source.box_hours(b.bounds, since, now).await?;
        hours.insert(b.id.clone(), h.into_iter().filter(|h| *h <= now).collect());
    }
    let floating: BTreeSet<String> = source
        .floating_storage(
            now - TimeDelta::minutes(i64::from(floating_max_age_minutes)),
            now,
        )
        .await?
        .into_iter()
        .collect();
    let info: HashMap<&str, &AisBoxFixRow> = rows.iter().map(|r| (r.mmsi.as_str(), r)).collect();
    let fixes: Vec<Fix> = rows
        .iter()
        .filter(|r| r.available_at <= now)
        .map(|r| Fix {
            mmsi: r.mmsi.clone(),
            lat: r.lat,
            lon: r.lon,
            at: r.available_at,
        })
        .collect();
    let gaps = find_gaps(&fixes, &hours, now, cfg)
        .into_iter()
        .map(|g| {
            let i = info.get(g.mmsi.as_str());
            GapOut {
                imo: i.and_then(|r| r.imo),
                name: i.and_then(|r| r.name.clone()),
                category: i.map(|r| r.category.clone()).unwrap_or_default(),
                floating_storage: floating.contains(&g.mmsi),
                box_id: g.box_id,
                last_seen: fix_out(&g.last_seen),
                reappeared: fix_out(&g.reappeared),
                hours: num(g.hours),
                moved_km: num(g.moved_km),
                reappeared_inside: g.reappeared_inside,
                coverage: num(g.coverage),
                mmsi: g.mmsi,
            }
        })
        .collect();
    let body = Body {
        as_of: utc(now),
        uncertainty: UNCERTAINTY,
        source: SOURCE,
        definition: Definition {
            categories: &cfg.categories,
            min_gap_hours: cfg.min_gap_hours,
            lookback_days: cfg.lookback_days,
            min_coverage: num(cfg.min_coverage),
        },
        boxes: cfg
            .boxes
            .iter()
            .map(|b| BoxOut {
                id: &b.id,
                name: &b.name,
                bounds: b.bounds,
            })
            .collect(),
        gaps,
    };
    serde_json::to_string(&body).map_err(|e| format!("no se pudo serializar: {e}"))
}

/// Atiende `/api/v1/ais/dark-fleet`. Solo `GET`, sin parámetros.
pub async fn respond_dark_fleet<S: DarkFleetSource>(
    source: &S,
    cfg: &DarkFleetConfig,
    floating_max_age_minutes: u32,
    cache: &DarkFleetCache,
    method: &str,
    path: &str,
    now: DateTime<Utc>,
) -> Reply {
    if !is_dark_fleet_route(path) {
        return text(404, "ruta desconocida");
    }
    if method != "GET" {
        return text(405, "solo GET: la flota oscura es de solo lectura");
    }
    let ttl = TimeDelta::minutes(i64::from(cfg.cache_minutes));
    if let Ok(g) = cache.0.lock()
        && let Some((at, r)) = g.as_ref()
        && now >= *at
        && now - *at < ttl
    {
        return r.clone();
    }
    match build(source, cfg, floating_max_age_minutes, now).await {
        Ok(body) => {
            let reply = Reply {
                status: 200,
                content_type: "application/json",
                body,
            };
            if let Ok(mut g) = cache.0.lock() {
                *g = Some((now, reply.clone()));
            }
            reply
        }
        Err(e) => {
            eprintln!("gateway: flota oscura: {e}");
            text(500, "error interno")
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::{DurationRound, TimeZone};

    const ANALYTICS: &str = include_str!("../../../../config/analytics.toml");
    const CONTRACT: &str = include_str!("../../../../contracts/gateway_dark_fleet.v1.schema.json");

    struct Fake {
        rows: Vec<AisBoxFixRow>,
        fail: bool,
    }

    impl DarkFleetSource for Fake {
        async fn box_tracks(
            &self,
            _boxes: &[[f64; 4]],
            _categories: &[String],
            _since: DateTime<Utc>,
            _until: DateTime<Utc>,
        ) -> Result<Vec<AisBoxFixRow>, String> {
            if self.fail {
                return Err("sin base".into());
            }
            // Todo, incluido lo del futuro: la ruta lo tiene que filtrar igual.
            Ok(self.rows.clone())
        }

        async fn box_hours(
            &self,
            _bounds: [f64; 4],
            since: DateTime<Utc>,
            until: DateTime<Utc>,
        ) -> Result<Vec<DateTime<Utc>>, String> {
            let mut h = since.duration_trunc(TimeDelta::hours(1)).unwrap();
            let mut out = vec![];
            while h <= until {
                out.push(h);
                h += TimeDelta::hours(1);
            }
            Ok(out)
        }

        async fn floating_storage(
            &self,
            _since: DateTime<Utc>,
            _until: DateTime<Utc>,
        ) -> Result<Vec<String>, String> {
            Ok(vec!["538000001".into()])
        }
    }

    fn now() -> DateTime<Utc> {
        Utc.with_ymd_and_hms(2026, 12, 1, 18, 0, 0).unwrap()
    }

    fn row(mmsi: &str, lat: f64, lon: f64, hours_ago: i64) -> AisBoxFixRow {
        AisBoxFixRow {
            mmsi: mmsi.into(),
            lat,
            lon,
            available_at: now() - TimeDelta::hours(hours_ago),
            category: "tanker_crude".into(),
            name: Some("TEST VLCC".into()),
            imo: Some(9_123_456),
        }
    }

    fn cfg() -> DarkFleetConfig {
        DarkFleetConfig::from_toml(ANALYTICS).unwrap()
    }

    #[tokio::test]
    async fn gap_inside_fujairah_with_floating_storage_flag() {
        let src = Fake {
            rows: vec![
                row("538000001", 25.25, 56.55, 40),
                row("538000001", 25.3, 56.6, 20),
                // Del futuro: no cuenta.
                row("538000002", 25.25, 56.55, 30),
                row("538000002", 25.25, 56.55, -5),
            ],
            fail: false,
        };
        let r = respond_dark_fleet(
            &src,
            &cfg(),
            180,
            &DarkFleetCache::default(),
            "GET",
            DARK_FLEET,
            now(),
        )
        .await;
        assert_eq!(r.status, 200, "{}", r.body);
        let v: serde_json::Value = serde_json::from_str(&r.body).unwrap();
        let schema = jsonschema::validator_for(&serde_json::from_str(CONTRACT).unwrap()).unwrap();
        let errors: Vec<String> = schema.iter_errors(&v).map(|e| e.to_string()).collect();
        assert!(
            errors.is_empty(),
            "no valida contra el contrato: {errors:?}"
        );
        let gaps = v["gaps"].as_array().unwrap();
        assert_eq!(gaps.len(), 1);
        assert_eq!(gaps[0]["mmsi"], "538000001");
        assert_eq!(gaps[0]["box_id"], "fujairah");
        assert_eq!(gaps[0]["hours"], 20.0);
        assert_eq!(gaps[0]["floating_storage"], true);
        assert_eq!(gaps[0]["reappeared_inside"], true);
        assert!(
            v["uncertainty"]
                .as_str()
                .unwrap()
                .contains("≠ apagado intencional")
        );
    }

    #[tokio::test]
    async fn get_only_404_elsewhere_and_500_on_db_error() {
        let c = cfg();
        let cache = DarkFleetCache::default();
        let bad = Fake {
            rows: vec![],
            fail: true,
        };
        assert_eq!(
            respond_dark_fleet(&bad, &c, 180, &cache, "POST", DARK_FLEET, now())
                .await
                .status,
            405
        );
        assert_eq!(
            respond_dark_fleet(&bad, &c, 180, &cache, "GET", "/api/v1/x", now())
                .await
                .status,
            404
        );
        assert_eq!(
            respond_dark_fleet(&bad, &c, 180, &cache, "GET", DARK_FLEET, now())
                .await
                .status,
            500
        );
    }
}
