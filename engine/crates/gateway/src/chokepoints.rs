//! Pasos estrechos de energía para el globo de la terminal (ADR 0022, #998), **solo lectura**:
//!
//! | Ruta | Contrato |
//! |---|---|
//! | `GET /api/v1/chokepoints` | `gateway_chokepoints.v1` |
//! | `GET /api/v1/chokepoints/presence` | `gateway_chokepoint_presence.v1` |
//!
//! Lee `chokepoint_transit_days` (IMF PortWatch) y `chokepoint_conflict_counts` (GDELT), que
//! escribe Python (`cfds_intel.chokepoints`). Sin mirar el futuro: de cada día sale la última
//! versión disponible hasta la hora del pedido, y el último conteo calculado hasta esa hora. Las
//! cifras van tal cual: el gateway no calcula promedios ni cambios. No es una señal.
//!
//! La presencia de Global Fishing Watch (ADR 0025 §1, #1107) sale de `chokepoint_presence_days`:
//! las celdas del último día con datos de cada paso, en su última versión hasta la hora del
//! pedido. Solo suma el total por paso y el máximo para la escala de color.

use std::future::Future;

use cfds_storage::{ConflictCountRow, PgStore, PresenceCellRow, TransitDayRow};
use chrono::{DateTime, SecondsFormat, Utc};
use serde::{Deserialize, Serialize};

use crate::Reply;

const CHOKEPOINTS: &str = "/api/v1/chokepoints";
const PRESENCE: &str = "/api/v1/chokepoints/presence";
const GFW_CITATION: &str = "Powered by Global Fishing Watch";
const GFW_URL: &str = "https://globalfishingwatch.org";
const GFW_LICENSE: &str = "CC BY-NC 4.0";
const GFW_DELAY: &str = "atraso de 3 a 4 días";
const TRANSITS: &str = "International Monetary Fund, PortWatch, Daily Chokepoint Transit Calls and Trade Volume Estimates";
const CONFLICT: &str = "The GDELT Project";

/// Un paso de `config/chokepoints.toml` (solo lo que muestra el globo).
#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct Chokepoint {
    pub id: String,
    pub name: String,
    pub lon: f64,
    pub lat: f64,
}

/// `[chokepoints]` de `config/gateway.toml` y los pasos de `config/chokepoints.toml`.
#[derive(Debug, Clone, PartialEq)]
pub struct ChokepointsConfig {
    /// Días de PortWatch que devuelve cada paso.
    pub days: u32,
    /// Lado de una celda de presencia de GFW, en grados (LOW = 0,1).
    pub presence_cell_deg: f64,
    pub chokepoints: Vec<Chokepoint>,
}

impl ChokepointsConfig {
    pub fn from_toml(gateway: &str, chokepoints: &str) -> Result<Self, String> {
        #[derive(Deserialize)]
        struct RawGateway {
            chokepoints: RawSection,
        }
        #[derive(Deserialize)]
        #[serde(deny_unknown_fields)]
        struct RawSection {
            days: u32,
            presence_cell_deg: f64,
        }
        #[derive(Deserialize)]
        struct RawList {
            chokepoint: Vec<Chokepoint>,
        }
        let raw = toml::from_str::<RawGateway>(gateway)
            .map_err(|e| e.to_string())?
            .chokepoints;
        let days = raw.days;
        if !(1..=366).contains(&days) {
            return Err("chokepoints.days tiene que estar entre 1 y 366".into());
        }
        if !(raw.presence_cell_deg > 0.0 && raw.presence_cell_deg <= 1.0) {
            return Err("chokepoints.presence_cell_deg tiene que estar en (0, 1]".into());
        }
        let list = toml::from_str::<RawList>(chokepoints)
            .map_err(|e| format!("config/chokepoints.toml: {e}"))?
            .chokepoint;
        if list.is_empty() {
            return Err("config/chokepoints.toml no tiene pasos".into());
        }
        for c in &list {
            if !(-180.0..=180.0).contains(&c.lon) || !(-90.0..=90.0).contains(&c.lat) {
                return Err(format!("{}: lon/lat fuera de rango", c.id));
            }
        }
        Ok(Self {
            days,
            presence_cell_deg: raw.presence_cell_deg,
            chokepoints: list,
        })
    }

    fn ids(&self) -> Vec<String> {
        self.chokepoints.iter().map(|c| c.id.clone()).collect()
    }
}

/// De dónde salen los datos. En producción, PostgreSQL.
pub trait ChokepointsSource: Sync {
    fn latest_days(
        &self,
        ids: &[String],
        at: DateTime<Utc>,
        days: u32,
    ) -> impl Future<Output = Result<Vec<TransitDayRow>, String>> + Send;

    fn latest_conflict(
        &self,
        ids: &[String],
        at: DateTime<Utc>,
    ) -> impl Future<Output = Result<Vec<ConflictCountRow>, String>> + Send;

    fn latest_presence(
        &self,
        ids: &[String],
        at: DateTime<Utc>,
    ) -> impl Future<Output = Result<Vec<PresenceCellRow>, String>> + Send;
}

impl ChokepointsSource for PgStore {
    async fn latest_days(
        &self,
        ids: &[String],
        at: DateTime<Utc>,
        days: u32,
    ) -> Result<Vec<TransitDayRow>, String> {
        self.chokepoint_latest_days(ids, at, days)
            .await
            .map_err(|e| e.to_string())
    }

    async fn latest_conflict(
        &self,
        ids: &[String],
        at: DateTime<Utc>,
    ) -> Result<Vec<ConflictCountRow>, String> {
        self.chokepoint_latest_conflict(ids, at)
            .await
            .map_err(|e| e.to_string())
    }

    async fn latest_presence(
        &self,
        ids: &[String],
        at: DateTime<Utc>,
    ) -> Result<Vec<PresenceCellRow>, String> {
        self.chokepoint_presence_latest(ids, at)
            .await
            .map_err(|e| e.to_string())
    }
}

/// `true` si la ruta es de este módulo.
pub fn is_chokepoints_route(path: &str) -> bool {
    path == CHOKEPOINTS || path == PRESENCE
}

#[derive(Debug, Serialize)]
struct Body {
    as_of: String,
    sources: Sources,
    chokepoints: Vec<ChokepointOut>,
}

#[derive(Debug, Serialize)]
struct Sources {
    transits: &'static str,
    conflict: &'static str,
}

#[derive(Debug, Serialize)]
struct ChokepointOut {
    chokepoint_id: String,
    name: String,
    lon: f64,
    lat: f64,
    days: Vec<DayOut>,
    conflict: Option<ConflictOut>,
}

#[derive(Debug, Serialize)]
struct DayOut {
    date: String,
    n_tanker: i32,
    n_total: i32,
    capacity_tanker: i64,
    available_at: String,
}

#[derive(Debug, Serialize)]
struct ConflictOut {
    computed_at: String,
    window_days: i32,
    n_events: i32,
}

#[derive(Debug, Serialize)]
struct PresenceBody {
    as_of: String,
    source: PresenceSource,
    cell_deg: f64,
    hours_max: f64,
    chokepoints: Vec<PresenceOut>,
}

#[derive(Debug, Serialize)]
struct PresenceSource {
    citation: &'static str,
    url: &'static str,
    license: &'static str,
    delay: &'static str,
}

#[derive(Debug, Serialize)]
struct PresenceOut {
    chokepoint_id: String,
    name: String,
    date: Option<String>,
    available_at: Option<String>,
    dataset: Option<String>,
    hours_total: f64,
    cells: Vec<CellOut>,
}

#[derive(Debug, Serialize)]
struct CellOut {
    lat: f64,
    lon: f64,
    hours: f64,
    vessels: i32,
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

/// Atiende `/api/v1/chokepoints`. Solo `GET`, sin parámetros.
pub async fn respond_chokepoints<S: ChokepointsSource>(
    source: &S,
    cfg: &ChokepointsConfig,
    method: &str,
    path: &str,
    now: DateTime<Utc>,
) -> Reply {
    if !is_chokepoints_route(path) {
        return text(404, "ruta desconocida");
    }
    if method != "GET" {
        return text(405, "solo GET: los pasos estrechos son de solo lectura");
    }
    if path == PRESENCE {
        return presence(source, cfg, now).await;
    }
    let ids = cfg.ids();
    let (days, conflict) = match (
        source.latest_days(&ids, now, cfg.days).await,
        source.latest_conflict(&ids, now).await,
    ) {
        (Ok(d), Ok(c)) => (d, c),
        (Err(e), _) | (_, Err(e)) => {
            eprintln!("gateway: pasos estrechos: {e}");
            return text(500, "error interno");
        }
    };
    let chokepoints = cfg
        .chokepoints
        .iter()
        .map(|c| {
            let mut mine: Vec<&TransitDayRow> = days
                .iter()
                .filter(|r| r.chokepoint_id == c.id && r.available_at <= now)
                .collect();
            mine.sort_by_key(|r| r.date);
            let skip = mine.len().saturating_sub(cfg.days as usize);
            ChokepointOut {
                chokepoint_id: c.id.clone(),
                name: c.name.clone(),
                lon: c.lon,
                lat: c.lat,
                days: mine[skip..]
                    .iter()
                    .map(|r| DayOut {
                        date: r.date.to_string(),
                        n_tanker: r.n_tanker,
                        n_total: r.n_total,
                        capacity_tanker: r.capacity_tanker,
                        available_at: utc(r.available_at),
                    })
                    .collect(),
                conflict: conflict
                    .iter()
                    .filter(|r| r.chokepoint_id == c.id && r.computed_at <= now)
                    .max_by_key(|r| r.computed_at)
                    .map(|r| ConflictOut {
                        computed_at: utc(r.computed_at),
                        window_days: r.window_days,
                        n_events: r.n_events,
                    }),
            }
        })
        .collect();
    let body = Body {
        as_of: utc(now),
        sources: Sources {
            transits: TRANSITS,
            conflict: CONFLICT,
        },
        chokepoints,
    };
    match serde_json::to_string(&body) {
        Ok(body) => Reply {
            status: 200,
            content_type: "application/json",
            body,
        },
        Err(e) => {
            eprintln!("gateway: pasos estrechos: no se pudo serializar: {e}");
            text(500, "error interno")
        }
    }
}

/// Las celdas del último día de cada paso, sin nada disponible después de `now`.
async fn presence<S: ChokepointsSource>(
    source: &S,
    cfg: &ChokepointsConfig,
    now: DateTime<Utc>,
) -> Reply {
    let rows = match source.latest_presence(&cfg.ids(), now).await {
        Ok(r) => r,
        Err(e) => {
            eprintln!("gateway: presencia GFW: {e}");
            return text(500, "error interno");
        }
    };
    let mut hours_max = 0.0_f64;
    let chokepoints = cfg
        .chokepoints
        .iter()
        .map(|c| {
            let mine: Vec<&PresenceCellRow> = rows
                .iter()
                .filter(|r| r.zone_id == c.id && r.available_at <= now)
                .collect();
            // Por si la fuente devolviera más de un día o versión: el último día, su última versión.
            let last = mine.iter().map(|r| (r.date, r.available_at)).max();
            let cells: Vec<CellOut> = mine
                .iter()
                .filter(|r| Some((r.date, r.available_at)) == last)
                .map(|r| CellOut {
                    lat: r.lat,
                    lon: r.lon,
                    hours: f64::from(r.hours),
                    vessels: r.vessels,
                })
                .collect();
            let hours_total: f64 = cells.iter().map(|x| x.hours).sum();
            for x in &cells {
                hours_max = hours_max.max(x.hours);
            }
            let first = mine.iter().find(|r| Some((r.date, r.available_at)) == last);
            PresenceOut {
                chokepoint_id: c.id.clone(),
                name: c.name.clone(),
                date: last.map(|(d, _)| d.to_string()),
                available_at: last.map(|(_, a)| utc(a)),
                dataset: first.map(|r| r.dataset.clone()),
                hours_total,
                cells,
            }
        })
        .collect();
    let body = PresenceBody {
        as_of: utc(now),
        source: PresenceSource {
            citation: GFW_CITATION,
            url: GFW_URL,
            license: GFW_LICENSE,
            delay: GFW_DELAY,
        },
        cell_deg: cfg.presence_cell_deg,
        hours_max,
        chokepoints,
    };
    match serde_json::to_string(&body) {
        Ok(body) => Reply {
            status: 200,
            content_type: "application/json",
            body,
        },
        Err(e) => {
            eprintln!("gateway: presencia GFW: no se pudo serializar: {e}");
            text(500, "error interno")
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::{NaiveDate, TimeDelta, TimeZone};

    const GATEWAY: &str = include_str!("../../../../config/gateway.toml");
    const LIST: &str = include_str!("../../../../config/chokepoints.toml");
    const CONTRACT: &str = include_str!("../../../../contracts/gateway_chokepoints.v1.schema.json");
    const PRESENCE_CONTRACT: &str =
        include_str!("../../../../contracts/gateway_chokepoint_presence.v1.schema.json");

    struct Fake {
        days: Vec<TransitDayRow>,
        conflict: Vec<ConflictCountRow>,
        fail: bool,
        presence: Vec<PresenceCellRow>,
    }

    impl ChokepointsSource for Fake {
        async fn latest_days(
            &self,
            ids: &[String],
            at: DateTime<Utc>,
            _days: u32,
        ) -> Result<Vec<TransitDayRow>, String> {
            if self.fail {
                return Err("sin base".into());
            }
            Ok(self
                .days
                .iter()
                .filter(|r| ids.contains(&r.chokepoint_id) && r.available_at <= at)
                .cloned()
                .collect())
        }

        async fn latest_conflict(
            &self,
            ids: &[String],
            _at: DateTime<Utc>,
        ) -> Result<Vec<ConflictCountRow>, String> {
            // Devuelve todo, incluido lo del futuro: la ruta tiene que filtrarlo igual.
            Ok(self
                .conflict
                .iter()
                .filter(|r| ids.contains(&r.chokepoint_id))
                .cloned()
                .collect())
        }

        async fn latest_presence(
            &self,
            ids: &[String],
            _at: DateTime<Utc>,
        ) -> Result<Vec<PresenceCellRow>, String> {
            if self.fail {
                return Err("sin base".into());
            }
            // Devuelve todo, incluido lo del futuro: la ruta tiene que filtrarlo igual.
            Ok(self
                .presence
                .iter()
                .filter(|r| ids.contains(&r.zone_id))
                .cloned()
                .collect())
        }
    }

    fn cfg() -> ChokepointsConfig {
        ChokepointsConfig::from_toml(GATEWAY, LIST).unwrap()
    }

    fn day(id: &str, d: NaiveDate, n: i32, at: DateTime<Utc>) -> TransitDayRow {
        TransitDayRow {
            chokepoint_id: id.into(),
            date: d,
            n_tanker: n,
            n_total: 100,
            capacity_tanker: 3_000_000,
            available_at: at,
        }
    }

    async fn get(src: &Fake, now: DateTime<Utc>) -> serde_json::Value {
        let r = respond_chokepoints(src, &cfg(), "GET", CHOKEPOINTS, now).await;
        assert_eq!(r.status, 200);
        let v: serde_json::Value = serde_json::from_str(&r.body).unwrap();
        let schema = jsonschema::validator_for(&serde_json::from_str(CONTRACT).unwrap()).unwrap();
        let errors: Vec<String> = schema.iter_errors(&v).map(|e| e.to_string()).collect();
        assert!(
            errors.is_empty(),
            "no valida contra gateway_chokepoints.v1: {errors:?}"
        );
        v
    }

    #[test]
    fn config_reads_the_chokepoints() {
        let c = cfg();
        assert_eq!(c.chokepoints[0].id, "chokepoint6");
        assert_eq!(c.chokepoints[0].name, "Estrecho de Ormuz");
        assert!(c.chokepoints.len() >= 8);
        assert!(
            ChokepointsConfig::from_toml(
                "[chokepoints]\ndays = 0\npresence_cell_deg = 0.1\n",
                LIST
            )
            .is_err()
        );
        assert!(
            ChokepointsConfig::from_toml(
                "[chokepoints]\ndays = 7\npresence_cell_deg = 0.1\nx = 1\n",
                LIST
            )
            .is_err()
        );
        assert!(
            ChokepointsConfig::from_toml("[chokepoints]\ndays = 7\npresence_cell_deg = 0.1\n", "")
                .is_err()
        );
    }

    #[tokio::test]
    async fn every_chokepoint_in_config_order_even_without_data() {
        let now = Utc.with_ymd_and_hms(2026, 11, 30, 18, 0, 0).unwrap();
        let read = now - TimeDelta::hours(2);
        let d = NaiveDate::from_ymd_opt(2026, 11, 20).unwrap();
        let src = Fake {
            days: vec![day("chokepoint6", d, 41, read)],
            conflict: vec![ConflictCountRow {
                chokepoint_id: "chokepoint6".into(),
                computed_at: read,
                window_days: 7,
                n_events: 12,
            }],
            fail: false,
            presence: vec![],
        };
        let v = get(&src, now).await;
        assert_eq!(v["as_of"], "2026-11-30T18:00:00Z");
        assert_eq!(v["sources"]["transits"], TRANSITS);
        let list = v["chokepoints"].as_array().unwrap();
        assert_eq!(list.len(), cfg().chokepoints.len());
        assert_eq!(list[0]["chokepoint_id"], "chokepoint6");
        assert_eq!(list[0]["days"][0]["n_tanker"], 41);
        assert_eq!(list[0]["days"][0]["available_at"], "2026-11-30T16:00:00Z");
        assert_eq!(list[0]["conflict"]["n_events"], 12);
        assert_eq!(list[1]["days"], serde_json::json!([]));
        assert_eq!(list[1]["conflict"], serde_json::Value::Null);
    }

    #[tokio::test]
    async fn nothing_available_after_now_is_shown() {
        let now = Utc.with_ymd_and_hms(2026, 11, 30, 18, 0, 0).unwrap();
        let later = now + TimeDelta::minutes(1);
        let d = NaiveDate::from_ymd_opt(2026, 11, 20).unwrap();
        let src = Fake {
            days: vec![day("chokepoint6", d, 41, later)],
            conflict: vec![
                ConflictCountRow {
                    chokepoint_id: "chokepoint6".into(),
                    computed_at: now - TimeDelta::hours(1),
                    window_days: 7,
                    n_events: 3,
                },
                ConflictCountRow {
                    chokepoint_id: "chokepoint6".into(),
                    computed_at: later,
                    window_days: 7,
                    n_events: 99,
                },
            ],
            fail: false,
            presence: vec![],
        };
        let v = get(&src, now).await;
        assert_eq!(v["chokepoints"][0]["days"], serde_json::json!([]));
        assert_eq!(v["chokepoints"][0]["conflict"]["n_events"], 3);
    }

    #[tokio::test]
    async fn keeps_only_the_last_configured_days() {
        let now = Utc.with_ymd_and_hms(2026, 11, 30, 18, 0, 0).unwrap();
        let n = cfg().days as i64;
        let start = NaiveDate::from_ymd_opt(2026, 11, 20).unwrap();
        let days = (0..n + 5)
            .map(|k| day("chokepoint6", start - TimeDelta::days(k), k as i32, now))
            .collect();
        let v = get(
            &Fake {
                days,
                conflict: vec![],
                fail: false,
                presence: vec![],
            },
            now,
        )
        .await;
        let pts = v["chokepoints"][0]["days"].as_array().unwrap();
        assert_eq!(pts.len() as i64, n);
        assert_eq!(pts.last().unwrap()["date"], "2026-11-20");
        assert_eq!(pts[0]["n_tanker"], n - 1);
    }

    #[tokio::test]
    async fn only_get_on_its_route_and_500_on_db_error() {
        let now = Utc::now();
        let ok = Fake {
            days: vec![],
            conflict: vec![],
            fail: false,
            presence: vec![],
        };
        let c = cfg();
        assert_eq!(
            respond_chokepoints(&ok, &c, "POST", CHOKEPOINTS, now)
                .await
                .status,
            405
        );
        assert_eq!(
            respond_chokepoints(&ok, &c, "GET", "/api/v1/x", now)
                .await
                .status,
            404
        );
        let bad = Fake {
            days: vec![],
            conflict: vec![],
            fail: true,
            presence: vec![],
        };
        assert_eq!(
            respond_chokepoints(&bad, &c, "GET", CHOKEPOINTS, now)
                .await
                .status,
            500
        );
        assert!(is_chokepoints_route(CHOKEPOINTS));
    }

    fn pcell(d: NaiveDate, lat: f64, hours: f32, at: DateTime<Utc>) -> PresenceCellRow {
        PresenceCellRow {
            zone_id: "chokepoint6".into(),
            date: d,
            lat,
            lon: 56.4,
            hours,
            vessels: 3,
            dataset: "public-global-presence:v3.0".into(),
            available_at: at,
        }
    }

    async fn get_presence(src: &Fake, now: DateTime<Utc>) -> serde_json::Value {
        let r = respond_chokepoints(src, &cfg(), "GET", PRESENCE, now).await;
        assert_eq!(r.status, 200);
        let v: serde_json::Value = serde_json::from_str(&r.body).unwrap();
        let schema =
            jsonschema::validator_for(&serde_json::from_str(PRESENCE_CONTRACT).unwrap()).unwrap();
        let errors: Vec<String> = schema.iter_errors(&v).map(|e| e.to_string()).collect();
        assert!(
            errors.is_empty(),
            "no valida contra gateway_chokepoint_presence.v1: {errors:?}"
        );
        v
    }

    #[tokio::test]
    async fn presence_last_day_with_attribution_and_nothing_from_the_future() {
        let now = Utc.with_ymd_and_hms(2026, 12, 20, 6, 0, 0).unwrap();
        let d = NaiveDate::from_ymd_opt(2026, 12, 16).unwrap();
        let src = Fake {
            days: vec![],
            conflict: vec![],
            fail: false,
            presence: vec![
                pcell(
                    d - TimeDelta::days(1),
                    26.5,
                    99.0,
                    now - TimeDelta::hours(30),
                ),
                pcell(d, 26.5, 6.0, now - TimeDelta::hours(2)),
                pcell(d, 26.6, 1.5, now - TimeDelta::hours(2)),
                // Del futuro: no sale.
                pcell(
                    d + TimeDelta::days(1),
                    26.5,
                    50.0,
                    now + TimeDelta::minutes(1),
                ),
            ],
        };
        let v = get_presence(&src, now).await;
        assert_eq!(v["source"]["citation"], GFW_CITATION);
        assert_eq!(v["source"]["url"], GFW_URL);
        assert_eq!(v["cell_deg"], 0.1);
        assert_eq!(v["hours_max"], 6.0);
        let list = v["chokepoints"].as_array().unwrap();
        assert_eq!(list.len(), cfg().chokepoints.len());
        assert_eq!(list[0]["date"], "2026-12-16");
        assert_eq!(list[0]["available_at"], "2026-12-20T04:00:00Z");
        assert_eq!(list[0]["hours_total"], 7.5);
        assert_eq!(list[0]["cells"].as_array().unwrap().len(), 2);
        assert_eq!(list[1]["date"], serde_json::Value::Null);
        assert_eq!(list[1]["cells"], serde_json::json!([]));
    }

    #[tokio::test]
    async fn presence_500_on_db_error_and_get_only() {
        let now = Utc::now();
        let bad = Fake {
            days: vec![],
            conflict: vec![],
            fail: true,
            presence: vec![],
        };
        let c = cfg();
        assert_eq!(
            respond_chokepoints(&bad, &c, "GET", PRESENCE, now)
                .await
                .status,
            500
        );
        assert_eq!(
            respond_chokepoints(&bad, &c, "POST", PRESENCE, now)
                .await
                .status,
            405
        );
        assert!(is_chokepoints_route(PRESENCE));
        assert!(
            ChokepointsConfig::from_toml(
                "[chokepoints]\ndays = 7\npresence_cell_deg = 0.0\n",
                LIST
            )
            .is_err()
        );
    }
}
