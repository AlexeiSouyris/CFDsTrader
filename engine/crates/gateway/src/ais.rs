//! Buques AIS para el globo de Energía (ADR 0022 fase 2, #1033), **solo lectura**:
//!
//! | Ruta | Contrato |
//! |---|---|
//! | `GET /api/v1/ais/vessels` | `gateway_ais_vessels.v1` |
//! | `GET /api/v1/ais/track?mmsi=…` | `gateway_ais_track.v1` |
//! | `GET /api/v1/ais/status` | `gateway_ais_status.v1` |
//!
//! Lee lo que escribe Python (`ais_positions`, `ais_vessel_statics`, `chokepoint_ais_status`),
//! nunca algo recibido después de la hora del pedido. La categoría y el estado de los pasos los
//! calcula Python; acá solo se agregan el puerto de origen **inferido** y la ruta **estimada** al
//! destino declarado (`ais_routes`), marcados como tales. No es una señal.
#![allow(
    clippy::float_arithmetic,
    reason = "millas y horas de la ruta estimada, no dinero"
)]

use std::future::Future;

use cfds_storage::{AisStaticRow, AisTrackRow, AisVesselRow, ChokepointAisStatusRow, PgStore};
use chrono::{DateTime, SecondsFormat, TimeDelta, Utc};
use serde::{Deserialize, Serialize};

use crate::Reply;
use crate::ais_routes::{Geo, length_nm};
use crate::chokepoints::Chokepoint;

const VESSELS: &str = "/api/v1/ais/vessels";
const TRACK: &str = "/api/v1/ais/track";
const STATUS: &str = "/api/v1/ais/status";
const SOURCE: &str = "AISStream.io";

/// `[ais]` de `config/gateway.toml`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct AisConfig {
    pub minutes: u32,
    pub track_hours: u32,
    pub track_max_points: u32,
    pub status_stale_minutes: u32,
    pub origin_max_sog: f32,
    pub min_sog_for_hours: f32,
}

impl AisConfig {
    pub fn from_toml(gateway: &str) -> Result<Self, String> {
        #[derive(Deserialize)]
        struct Raw {
            ais: RawSection,
        }
        #[derive(Deserialize)]
        #[serde(deny_unknown_fields)]
        struct RawSection {
            minutes: u32,
            track_hours: u32,
            track_max_points: u32,
            status_stale_minutes: u32,
            origin_max_sog: f32,
            min_sog_for_hours: f32,
        }
        let r = toml::from_str::<Raw>(gateway)
            .map_err(|e| e.to_string())?
            .ais;
        if !(1..=1440).contains(&r.minutes)
            || !(1..=2160).contains(&r.track_hours)
            || !(2..=5000).contains(&r.track_max_points)
            || !(1..=1440).contains(&r.status_stale_minutes)
            || !(0.0..=5.0).contains(&r.origin_max_sog)
            || !(0.5..=30.0).contains(&r.min_sog_for_hours)
        {
            return Err("[ais] de gateway.toml fuera de rango".into());
        }
        Ok(Self {
            minutes: r.minutes,
            track_hours: r.track_hours,
            track_max_points: r.track_max_points,
            status_stale_minutes: r.status_stale_minutes,
            origin_max_sog: r.origin_max_sog,
            min_sog_for_hours: r.min_sog_for_hours,
        })
    }
}

/// De dónde salen los datos. En producción, PostgreSQL.
pub trait AisSource: Sync {
    fn vessels(
        &self,
        since: DateTime<Utc>,
        until: DateTime<Utc>,
    ) -> impl Future<Output = Result<Vec<AisVesselRow>, String>> + Send;
    fn statics(
        &self,
        mmsi: &str,
        until: DateTime<Utc>,
    ) -> impl Future<Output = Result<Option<AisStaticRow>, String>> + Send;
    fn track(
        &self,
        mmsi: &str,
        since: DateTime<Utc>,
        until: DateTime<Utc>,
        limit: i64,
    ) -> impl Future<Output = Result<Vec<AisTrackRow>, String>> + Send;
    fn status(
        &self,
        until: DateTime<Utc>,
    ) -> impl Future<Output = Result<Vec<ChokepointAisStatusRow>, String>> + Send;
}

impl AisSource for PgStore {
    async fn vessels(
        &self,
        since: DateTime<Utc>,
        until: DateTime<Utc>,
    ) -> Result<Vec<AisVesselRow>, String> {
        self.ais_vessels_latest(since, until)
            .await
            .map_err(|e| e.to_string())
    }
    async fn statics(
        &self,
        mmsi: &str,
        until: DateTime<Utc>,
    ) -> Result<Option<AisStaticRow>, String> {
        self.ais_static(mmsi, until)
            .await
            .map_err(|e| e.to_string())
    }
    async fn track(
        &self,
        mmsi: &str,
        since: DateTime<Utc>,
        until: DateTime<Utc>,
        limit: i64,
    ) -> Result<Vec<AisTrackRow>, String> {
        self.ais_track(mmsi, since, until, limit)
            .await
            .map_err(|e| e.to_string())
    }
    async fn status(&self, until: DateTime<Utc>) -> Result<Vec<ChokepointAisStatusRow>, String> {
        self.chokepoint_ais_status_latest(until)
            .await
            .map_err(|e| e.to_string())
    }
}

/// `true` si la ruta es de este módulo.
pub fn is_ais_route(path: &str) -> bool {
    matches!(path, VESSELS | TRACK | STATUS)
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

fn json<T: Serialize>(body: &T) -> Reply {
    match serde_json::to_string(body) {
        Ok(body) => Reply {
            status: 200,
            content_type: "application/json",
            body,
        },
        Err(e) => {
            eprintln!("gateway: ais: no se pudo serializar: {e}");
            text(500, "error interno")
        }
    }
}

fn r1(x: f64) -> f64 {
    (x * 10.0).round() / 10.0
}

#[derive(Serialize)]
struct VesselOut {
    mmsi: String,
    imo: Option<i32>,
    name: Option<String>,
    ship_type: i16,
    category: Option<String>,
    confidence: Option<String>,
    category_basis: Option<String>,
    length_m: Option<f32>,
    beam_m: Option<f32>,
    draught: Option<f32>,
    destination: Option<String>,
    eta: Option<String>,
    zone_id: String,
    chokepoint_id: Option<String>,
    lat: f64,
    lon: f64,
    sog: Option<f32>,
    cog: Option<f32>,
    heading: Option<i16>,
    nav_status: Option<i16>,
    available_at: String,
    static_at: Option<String>,
}

#[derive(Serialize)]
struct VesselsBody {
    as_of: String,
    window_minutes: u32,
    source: &'static str,
    vessels: Vec<VesselOut>,
}

fn vessel_out(r: AisVesselRow) -> VesselOut {
    let s = r.statics;
    VesselOut {
        mmsi: r.mmsi,
        imo: s.as_ref().and_then(|s| s.imo),
        name: s.as_ref().and_then(|s| s.name.clone()),
        ship_type: r.ship_type,
        category: s.as_ref().map(|s| s.category.clone()),
        confidence: s.as_ref().map(|s| s.confidence.clone()),
        category_basis: s.as_ref().map(|s| s.basis.clone()),
        length_m: s.as_ref().and_then(|s| s.length_m),
        beam_m: s.as_ref().and_then(|s| s.beam_m),
        draught: s.as_ref().and_then(|s| s.draught),
        destination: s.as_ref().and_then(|s| s.destination.clone()),
        eta: s.as_ref().and_then(|s| s.eta).map(utc),
        zone_id: r.zone_id,
        chokepoint_id: r.chokepoint_id,
        lat: r.lat,
        lon: r.lon,
        sog: r.sog,
        cog: r.cog,
        heading: r.heading,
        nav_status: r.nav_status,
        available_at: utc(r.available_at),
        static_at: s.as_ref().map(|s| utc(s.available_at)),
    }
}

#[derive(Serialize)]
struct PortRef {
    id: String,
    name: String,
    lat: f64,
    lon: f64,
}

#[derive(Serialize)]
struct PointOut {
    lat: f64,
    lon: f64,
    sog: Option<f32>,
    available_at: String,
}

#[derive(Serialize)]
struct Origin {
    port: PortRef,
    seen_at: String,
    basis: &'static str,
}

#[derive(Serialize)]
struct Destination {
    declared: Option<String>,
    eta: Option<String>,
    port: Option<PortRef>,
    matched_by: Option<&'static str>,
}

#[derive(Serialize)]
struct Predicted {
    basis: &'static str,
    points: Vec<[f64; 2]>,
    distance_nm: f64,
    hours_at_current_sog: Option<f64>,
}

#[derive(Serialize)]
struct TrackBody {
    as_of: String,
    mmsi: String,
    track_hours: u32,
    source: &'static str,
    past: Vec<PointOut>,
    origin: Option<Origin>,
    destination: Destination,
    predicted: Option<Predicted>,
}

#[derive(Serialize)]
struct StatusOut {
    computed_at: String,
    window_hours: i16,
    n_recent: i32,
    baseline_windows: i16,
    baseline_median: Option<f32>,
    baseline_min: Option<i32>,
    baseline_max: Option<i32>,
    share_as_low: Option<f32>,
    ratio: Option<f32>,
    coverage: f32,
    state: String,
    reason: Option<String>,
}

#[derive(Serialize)]
struct ChokepointOut {
    chokepoint_id: String,
    name: String,
    lat: f64,
    lon: f64,
    status: Option<StatusOut>,
}

#[derive(Serialize)]
struct Feed {
    last_message_at: Option<String>,
    down_since: Option<String>,
    last_computed_at: Option<String>,
    service_running: bool,
}

#[derive(Serialize)]
struct PortOut {
    id: String,
    name: String,
    locode: String,
    lat: f64,
    lon: f64,
    kinds: Vec<String>,
    approx: bool,
    source: String,
}

#[derive(Serialize)]
struct StatusBody {
    as_of: String,
    source: &'static str,
    feed: Feed,
    chokepoints: Vec<ChokepointOut>,
    ports: Vec<PortOut>,
}

fn mmsi_of(query: Option<&str>) -> Option<String> {
    let q = query?;
    let m = q.split('&').find_map(|kv| kv.strip_prefix("mmsi="))?;
    (m.len() == 9 && m.bytes().all(|b| b.is_ascii_digit())).then(|| m.to_owned())
}

/// Atiende las rutas de este módulo. Solo `GET`.
#[allow(clippy::too_many_arguments)]
pub async fn respond_ais<S: AisSource>(
    source: &S,
    cfg: &AisConfig,
    geo: &Geo,
    chokepoints: &[Chokepoint],
    method: &str,
    path: &str,
    query: Option<&str>,
    now: DateTime<Utc>,
) -> Reply {
    if !is_ais_route(path) {
        return text(404, "ruta desconocida");
    }
    if method != "GET" {
        return text(405, "solo GET: los buques son de solo lectura");
    }
    let out = match path {
        VESSELS => vessels(source, cfg, now).await,
        TRACK => match mmsi_of(query) {
            Some(m) => track(source, cfg, geo, &m, now).await,
            None => return text(400, "falta ?mmsi= con 9 dígitos"),
        },
        _ => status(source, cfg, geo, chokepoints, now).await,
    };
    out.unwrap_or_else(|e| {
        eprintln!("gateway: ais: {e}");
        text(500, "error interno")
    })
}

async fn vessels<S: AisSource>(
    source: &S,
    cfg: &AisConfig,
    now: DateTime<Utc>,
) -> Result<Reply, String> {
    let since = now - TimeDelta::minutes(i64::from(cfg.minutes));
    let rows = source.vessels(since, now).await?;
    Ok(json(&VesselsBody {
        as_of: utc(now),
        window_minutes: cfg.minutes,
        source: SOURCE,
        vessels: rows
            .into_iter()
            .filter(|r| r.available_at > since && r.available_at <= now)
            .map(vessel_out)
            .collect(),
    }))
}

async fn track<S: AisSource>(
    source: &S,
    cfg: &AisConfig,
    geo: &Geo,
    mmsi: &str,
    now: DateTime<Utc>,
) -> Result<Reply, String> {
    let since = now - TimeDelta::hours(i64::from(cfg.track_hours));
    let rows: Vec<AisTrackRow> = source
        .track(mmsi, since, now, i64::from(cfg.track_max_points))
        .await?
        .into_iter()
        .filter(|r| r.available_at > since && r.available_at <= now)
        .collect();
    let st = source.statics(mmsi, now).await?;
    let pts: Vec<(f64, f64, Option<f32>)> = rows.iter().map(|r| (r.lat, r.lon, r.sog)).collect();
    let origin = geo
        .infer_origin(&pts, cfg.origin_max_sog)
        .map(|(p, i)| Origin {
            port: PortRef {
                id: p.id.clone(),
                name: p.name.clone(),
                lat: p.lat,
                lon: p.lon,
            },
            seen_at: utc(rows[i].available_at),
            basis: "inferido: último punto guardado quieto dentro del radio del puerto",
        });
    let declared = st.as_ref().and_then(|s| s.destination.clone());
    let matched = declared.as_deref().and_then(|d| geo.match_destination(d));
    let last = rows.last();
    let predicted = match (matched, last) {
        (Some((port, _)), Some(l)) => geo.estimate_route((l.lat, l.lon), port).map(|route| {
            let nm = length_nm(&route);
            Predicted {
                basis: "estimada: por agua (tierra de Natural Earth 1:10m) siguiendo los carriles de config/sea_lanes.toml hasta el destino declarado",
                points: route.into_iter().map(|(a, b)| [a, b]).collect(),
                distance_nm: r1(nm),
                hours_at_current_sog: l
                    .sog
                    .filter(|s| *s >= cfg.min_sog_for_hours)
                    .map(|s| r1(nm / f64::from(s))),
            }
        }),
        _ => None,
    };
    Ok(json(&TrackBody {
        as_of: utc(now),
        mmsi: mmsi.to_owned(),
        track_hours: cfg.track_hours,
        source: SOURCE,
        past: rows
            .iter()
            .map(|r| PointOut {
                lat: r.lat,
                lon: r.lon,
                sog: r.sog,
                available_at: utc(r.available_at),
            })
            .collect(),
        origin,
        destination: Destination {
            declared,
            eta: st.as_ref().and_then(|s| s.eta).map(utc),
            port: matched.map(|(p, _)| PortRef {
                id: p.id.clone(),
                name: p.name.clone(),
                lat: p.lat,
                lon: p.lon,
            }),
            matched_by: matched.map(|(_, how)| how),
        },
        predicted,
    }))
}

async fn status<S: AisSource>(
    source: &S,
    cfg: &AisConfig,
    geo: &Geo,
    chokepoints: &[Chokepoint],
    now: DateTime<Utc>,
) -> Result<Reply, String> {
    let rows: Vec<ChokepointAisStatusRow> = source
        .status(now)
        .await?
        .into_iter()
        .filter(|r| r.computed_at <= now)
        .collect();
    let latest = rows.iter().max_by_key(|r| r.computed_at);
    let running = latest.is_some_and(|r| {
        r.computed_at >= now - TimeDelta::minutes(i64::from(cfg.status_stale_minutes))
    });
    let feed = Feed {
        last_message_at: latest.and_then(|r| r.feed_last_message_at).map(utc),
        down_since: latest.and_then(|r| r.feed_down_since).map(utc),
        last_computed_at: latest.map(|r| utc(r.computed_at)),
        service_running: running,
    };
    let chokepoints = chokepoints
        .iter()
        .map(|c| ChokepointOut {
            chokepoint_id: c.id.clone(),
            name: c.name.clone(),
            lat: c.lat,
            lon: c.lon,
            status: rows
                .iter()
                .find(|r| r.chokepoint_id == c.id)
                .map(|r| StatusOut {
                    computed_at: utc(r.computed_at),
                    window_hours: r.window_hours,
                    n_recent: r.n_recent,
                    baseline_windows: r.baseline_windows,
                    baseline_median: r.baseline_median,
                    baseline_min: r.baseline_min,
                    baseline_max: r.baseline_max,
                    share_as_low: r.share_as_low,
                    ratio: r.ratio,
                    coverage: r.coverage,
                    state: r.state.clone(),
                    reason: r.reason.clone(),
                }),
        })
        .collect();
    let ports = geo
        .ports
        .iter()
        .map(|p| PortOut {
            id: p.id.clone(),
            name: p.name.clone(),
            locode: p.locode.clone(),
            lat: p.lat,
            lon: p.lon,
            kinds: p.kinds.clone(),
            approx: p.approx,
            source: p.source.clone(),
        })
        .collect();
    Ok(json(&StatusBody {
        as_of: utc(now),
        source: SOURCE,
        feed,
        chokepoints,
        ports,
    }))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::chokepoints::ChokepointsConfig;
    use chrono::TimeZone;

    const GATEWAY: &str = include_str!("../../../../config/gateway.toml");
    const CHOKEPOINTS: &str = include_str!("../../../../config/chokepoints.toml");
    const PORTS: &str = include_str!("../../../../config/ports.toml");
    const LANES: &str = include_str!("../../../../config/sea_lanes.toml");

    fn now() -> DateTime<Utc> {
        Utc.with_ymd_and_hms(2026, 12, 1, 12, 0, 0).unwrap()
    }

    fn st(at: DateTime<Utc>) -> AisStaticRow {
        AisStaticRow {
            imo: Some(9_300_001),
            name: Some("TEST TANKER".into()),
            length_m: Some(333.0),
            beam_m: Some(60.0),
            draught: Some(20.5),
            destination: Some("NL RTM".into()),
            eta: Some(at + TimeDelta::days(20)),
            category: "tanker_crude".into(),
            confidence: "baja".into(),
            basis: "tipo AIS 80 + eslora 333 m".into(),
            available_at: at,
        }
    }

    struct Fake {
        fail: bool,
    }

    impl AisSource for Fake {
        async fn vessels(
            &self,
            _s: DateTime<Utc>,
            _u: DateTime<Utc>,
        ) -> Result<Vec<AisVesselRow>, String> {
            if self.fail {
                return Err("sin base".into());
            }
            let n = now();
            let row = |mmsi: &str, at: DateTime<Utc>, s: Option<AisStaticRow>| AisVesselRow {
                mmsi: mmsi.into(),
                ship_type: 80,
                zone_id: "chokepoint6".into(),
                chokepoint_id: Some("chokepoint6".into()),
                lat: 26.5,
                lon: 56.5,
                sog: Some(11.5),
                cog: Some(290.0),
                heading: Some(291),
                nav_status: Some(0),
                available_at: at,
                statics: s,
            };
            Ok(vec![
                row(
                    "538000001",
                    n - TimeDelta::minutes(5),
                    Some(st(n - TimeDelta::hours(2))),
                ),
                row("538000002", n - TimeDelta::minutes(5), None),
                row("538000003", n + TimeDelta::minutes(1), None),
            ])
        }
        async fn statics(
            &self,
            _m: &str,
            _u: DateTime<Utc>,
        ) -> Result<Option<AisStaticRow>, String> {
            Ok(Some(st(now() - TimeDelta::hours(2))))
        }
        async fn track(
            &self,
            _m: &str,
            _s: DateTime<Utc>,
            _u: DateTime<Utc>,
            _l: i64,
        ) -> Result<Vec<AisTrackRow>, String> {
            let n = now();
            let p = |lat, lon, sog, h| AisTrackRow {
                lat,
                lon,
                sog: Some(sog),
                nav_status: None,
                available_at: n - TimeDelta::hours(h),
            };
            Ok(vec![
                p(26.70, 50.10, 0.1, 30),
                p(26.9, 51.0, 12.0, 20),
                p(24.5, 58.8, 12.0, 1),
            ])
        }
        async fn status(&self, _u: DateTime<Utc>) -> Result<Vec<ChokepointAisStatusRow>, String> {
            Ok(vec![ChokepointAisStatusRow {
                chokepoint_id: "chokepoint6".into(),
                computed_at: now() - TimeDelta::minutes(5),
                window_hours: 6,
                n_recent: 3,
                baseline_windows: 10,
                baseline_median: Some(20.0),
                baseline_min: Some(12),
                baseline_max: Some(28),
                share_as_low: Some(0.0),
                ratio: Some(0.15),
                coverage: 1.0,
                state: "casi_cerrado".into(),
                reason: None,
                feed_last_message_at: Some(now() - TimeDelta::minutes(1)),
                feed_down_since: None,
            }])
        }
    }

    fn validate(body: &str, contract: &str) -> serde_json::Value {
        let v: serde_json::Value = serde_json::from_str(body).unwrap();
        let schema = jsonschema::validator_for(&serde_json::from_str(contract).unwrap()).unwrap();
        let errors: Vec<String> = schema.iter_errors(&v).map(|e| e.to_string()).collect();
        assert!(errors.is_empty(), "no valida: {errors:?}");
        v
    }

    async fn get(path: &str, query: Option<&str>, fail: bool) -> Reply {
        let cfg = AisConfig::from_toml(GATEWAY).unwrap();
        let geo = Geo::from_toml(PORTS, LANES).unwrap();
        let cps = ChokepointsConfig::from_toml(GATEWAY, CHOKEPOINTS)
            .unwrap()
            .chokepoints;
        respond_ais(&Fake { fail }, &cfg, &geo, &cps, "GET", path, query, now()).await
    }

    #[tokio::test]
    async fn vessels_window_and_contract() {
        let r = get(VESSELS, None, false).await;
        assert_eq!(r.status, 200);
        let v = validate(
            &r.body,
            include_str!("../../../../contracts/gateway_ais_vessels.v1.schema.json"),
        );
        let list = v["vessels"].as_array().unwrap();
        assert_eq!(list.len(), 2);
        assert_eq!(list[0]["category"], "tanker_crude");
        assert_eq!(list[1]["category"], serde_json::Value::Null);
    }

    #[tokio::test]
    async fn track_with_inferred_origin_and_estimated_route() {
        let r = get(TRACK, Some("mmsi=538000001"), false).await;
        assert_eq!(r.status, 200);
        let v = validate(
            &r.body,
            include_str!("../../../../contracts/gateway_ais_track.v1.schema.json"),
        );
        assert_eq!(v["past"].as_array().unwrap().len(), 3);
        assert_eq!(v["origin"]["port"]["id"], "ras_tanura");
        assert_eq!(v["destination"]["port"]["id"], "rotterdam");
        assert_eq!(v["destination"]["matched_by"], "locode");
        let p = &v["predicted"];
        assert!(p["basis"].as_str().unwrap().starts_with("estimada"));
        assert!(p["points"].as_array().unwrap().len() > 5);
        assert!(p["hours_at_current_sog"].as_f64().unwrap() > 400.0);
    }

    #[tokio::test]
    async fn status_with_feed_ports_and_every_chokepoint() {
        let r = get(STATUS, None, false).await;
        assert_eq!(r.status, 200);
        let v = validate(
            &r.body,
            include_str!("../../../../contracts/gateway_ais_status.v1.schema.json"),
        );
        assert_eq!(v["feed"]["service_running"], true);
        let cps = v["chokepoints"].as_array().unwrap();
        assert_eq!(cps.len(), 8);
        let h = cps
            .iter()
            .find(|c| c["chokepoint_id"] == "chokepoint6")
            .unwrap();
        assert_eq!(h["status"]["state"], "casi_cerrado");
        assert!(cps.iter().any(|c| c["status"].is_null()));
        assert!(v["ports"].as_array().unwrap().len() >= 20);
    }

    #[tokio::test]
    async fn errors() {
        assert_eq!(get(TRACK, Some("mmsi=12"), false).await.status, 400);
        assert_eq!(get(TRACK, None, false).await.status, 400);
        assert_eq!(get(VESSELS, None, true).await.status, 500);
        assert_eq!(get("/api/v1/ais/x", None, false).await.status, 404);
        let cfg = AisConfig::from_toml(GATEWAY).unwrap();
        let geo = Geo::from_toml(PORTS, LANES).unwrap();
        let r = respond_ais(
            &Fake { fail: false },
            &cfg,
            &geo,
            &[],
            "POST",
            VESSELS,
            None,
            now(),
        );
        assert_eq!(r.await.status, 405);
        assert!(AisConfig::from_toml("[ais]\nminutes = 0\n").is_err());
    }
}
