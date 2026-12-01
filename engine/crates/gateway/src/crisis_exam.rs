//! Rutas de los exámenes de crisis de la Academia (#1040). Todo lo calcula
//! `cfds_academy::crisis`; acá solo se lee la base y se guardan las sesiones abiertas en memoria
//! (como mucho `[replay] max_sessions`; al llenarse se cierra la más vieja).
//!
//! | Ruta | Contrato |
//! |---|---|
//! | `GET /api/v1/academy/crisis` | `crisis_exam_catalog.v1` |
//! | `POST /api/v1/academy/crisis` | `crisis_exam_view.v1#/$defs/open_request` → `crisis_exam_view.v1` |
//! | `POST /api/v1/academy/crisis/{id}/forecast` | `crisis_exam_view.v1#/$defs/forecast_request` → `crisis_exam_view.v1` |
//! | `POST /api/v1/academy/crisis/{id}/finish` | → `crisis_exam_result.v1` (y la sesión se cierra) |
//!
//! Los `POST` pasan por los chequeos de escritura del gateway ([`crate::paper::write_guard`]).
//! Nada de esto escribe en la base.

use std::collections::BTreeMap;
use std::sync::Mutex;

use cfds_academy::crisis::{
    Bar, CrisisConfig, CrisisError, CrisisSession, CrisisStore, ForecastRequest, InfoItem,
    InfoSource, OpenRequest, Series, SeriesRange, SourceId, Tf, catalog, load_event, sources,
};
use cfds_backtest::research::program4::SplitMix64;
use cfds_core::{InstrumentId, Timeframe};
use cfds_market_data::SplitConfig;
use cfds_storage::{PgStore, PublishedSource};
use chrono::{DateTime, Utc};

use crate::paper::{HttpIn, write_guard};
use crate::{Reply, json, text};

const PREFIX: &str = "/api/v1/academy/crisis";

pub fn is_crisis_route(path: &str) -> bool {
    path == PREFIX || path.starts_with("/api/v1/academy/crisis/")
}

/// Las velas y la información guardadas. `source` es la fuente de `futures_candles` (la misma
/// del replay); las diarias salen de `futures_bars_1d`.
pub struct PgCrisis<'a> {
    pub store: &'a PgStore,
    pub source: &'a str,
}

fn err(e: impl std::fmt::Display) -> String {
    e.to_string()
}

impl CrisisStore for PgCrisis<'_> {
    async fn range(&self, s: &Series) -> Result<Option<SeriesRange>, String> {
        match s.timeframe {
            Tf::H1 => {
                let id = s.instrument_id.parse::<InstrumentId>().map_err(err)?;
                self.store
                    .futures_candle_range(self.source, &id, Timeframe::H1)
                    .await
                    .map_err(err)
            }
            Tf::D1 => self
                .store
                .futures_daily_range(self.source, &s.instrument_id)
                .await
                .map_err(err),
        }
    }

    async fn bars(
        &self,
        s: &Series,
        from: DateTime<Utc>,
        to: DateTime<Utc>,
    ) -> Result<Vec<Bar>, String> {
        match s.timeframe {
            Tf::H1 => {
                let id = s.instrument_id.parse::<InstrumentId>().map_err(err)?;
                let candles = self
                    .store
                    .futures_candles(self.source, &id, Timeframe::H1, from, to)
                    .await
                    .map_err(err)?;
                Ok(candles
                    .iter()
                    .map(|c| Bar {
                        start: c.start,
                        end: c.end(),
                        open: c.open,
                        high: c.high,
                        low: c.low,
                        close: c.close,
                    })
                    .collect())
            }
            Tf::D1 => {
                let rows = self
                    .store
                    .futures_daily_bars(self.source, &s.instrument_id, from, to)
                    .await
                    .map_err(err)?;
                Ok(rows
                    .into_iter()
                    .map(|(start, open, high, low, close)| Bar {
                        start,
                        end: start + Tf::D1.duration(),
                        open,
                        high,
                        low,
                        close,
                    })
                    .collect())
            }
        }
    }

    async fn info(&self, from: DateTime<Utc>, to: DateTime<Utc>) -> Result<Vec<InfoItem>, String> {
        let mut out = Vec::new();
        let releases = self
            .store
            .official_releases_between(from, to, to)
            .await
            .map_err(err)?;
        let mut seen = std::collections::BTreeSet::new();
        for r in releases {
            let Some(at) = r.scheduled_at else { continue };
            if !seen.insert((
                r.source.clone(),
                r.series.clone(),
                r.reference_period.clone(),
            )) {
                continue;
            }
            let name = release_name(&r.series);
            if r.status == "unscheduled" {
                out.push(InfoItem {
                    at,
                    source: InfoSource::Calendar,
                    text: format!("{name}: publicación no programada"),
                    value: None,
                });
                continue;
            }
            out.push(InfoItem {
                at: r.published_at.max(from),
                source: InfoSource::Calendar,
                text: format!(
                    "{name} ({}) programado para {}",
                    r.reference_period,
                    crate::utc(at)
                ),
                value: None,
            });
            out.push(InfoItem {
                at,
                source: InfoSource::Calendar,
                text: format!("{name} ({}) publicado", r.reference_period),
                value: None,
            });
        }
        let vix = self.store.vix_published(from, to).await.map_err(err)?;
        out.extend(vix.into_iter().map(|(d, at, v)| InfoItem {
            at,
            source: InfoSource::Vix,
            text: format!("VIX al cierre del {d}"),
            value: Some(v),
        }));
        let ust = self
            .store
            .treasury_published("10Y", from, to)
            .await
            .map_err(err)?;
        out.extend(ust.into_iter().map(|(d, at, v)| InfoItem {
            at,
            source: InfoSource::Ust10y,
            text: format!("Bono del Tesoro a 10 años, rendimiento del {d} (%)"),
            value: Some(v),
        }));
        Ok(out)
    }
}

fn release_name(series: &str) -> &str {
    match series {
        "fomc_statement" => "Comunicado del FOMC",
        "cpi" => "IPC de EE. UU. (CPI)",
        "employment_situation" => "Empleo de EE. UU. (nóminas)",
        other => other,
    }
}

/// Primer dato guardado de cada fuente, por hora de publicación.
async fn source_starts(store: &PgStore) -> Result<BTreeMap<SourceKey, DateTime<Utc>>, String> {
    let mut out = BTreeMap::new();
    for id in [
        SourceId::Calendar,
        SourceId::Vix,
        SourceId::Ust10y,
        SourceId::News,
        SourceId::Gdelt,
        SourceId::Chokepoints,
        SourceId::Eia,
    ] {
        let Some(src) = published_source(id) else {
            continue;
        };
        if let Some(v) = store.first_published(src).await.map_err(err)? {
            out.insert(source_key(id), v);
        }
    }
    Ok(out)
}

type SourceKey = &'static str;

fn source_key(id: SourceId) -> SourceKey {
    match id {
        SourceId::Briefing => "briefing",
        SourceId::Calendar => "calendar",
        SourceId::Vix => "vix",
        SourceId::Ust10y => "ust10y",
        SourceId::News => "news",
        SourceId::Gdelt => "gdelt",
        SourceId::Chokepoints => "chokepoints",
        SourceId::Eia => "eia",
    }
}

fn published_source(id: SourceId) -> Option<PublishedSource> {
    Some(match id {
        SourceId::Briefing => return None,
        SourceId::Calendar => PublishedSource::OfficialReleases,
        SourceId::Vix => PublishedSource::Vix,
        SourceId::Ust10y => PublishedSource::Treasury10y,
        SourceId::News => PublishedSource::News,
        SourceId::Gdelt => PublishedSource::Gdelt,
        SourceId::Chokepoints => PublishedSource::Chokepoints,
        SourceId::Eia => PublishedSource::Eia,
    })
}

/// Cuántas sesiones se crearon, y cada sesión abierta con su número de creación.
type Open = (u64, BTreeMap<String, (u64, CrisisSession)>);

#[derive(Default)]
pub struct CrisisSessions(Mutex<Open>);

impl CrisisSessions {
    fn insert(&self, s: CrisisSession, max: usize) {
        let mut guard = self.0.lock().unwrap_or_else(|e| e.into_inner());
        let (counter, map) = &mut *guard;
        while map.len() >= max.max(1) {
            let oldest = map
                .iter()
                .min_by_key(|(_, (n, _))| *n)
                .map(|(k, _)| k.clone());
            match oldest {
                Some(k) => map.remove(&k),
                None => break,
            };
        }
        *counter += 1;
        map.insert(s.id.clone(), (*counter, s));
    }

    fn next_id(&self, salt: u64) -> String {
        let guard = self.0.lock().unwrap_or_else(|e| e.into_inner());
        let n = guard.0.wrapping_add(1);
        format!("cx-{:016x}", SplitMix64::new(salt ^ n).next_u64())
    }

    fn with<T>(&self, id: &str, f: impl FnOnce(&mut CrisisSession) -> T) -> Option<T> {
        let mut guard = self.0.lock().unwrap_or_else(|e| e.into_inner());
        guard.1.get_mut(id).map(|(_, s)| f(s))
    }

    fn take(&self, id: &str) -> Option<CrisisSession> {
        let mut guard = self.0.lock().unwrap_or_else(|e| e.into_inner());
        guard.1.remove(id).map(|(_, s)| s)
    }
}

/// Lo que las rutas leen de config, validado al arrancar.
pub struct CrisisDeps {
    pub cfg: CrisisConfig,
    pub split: SplitConfig,
    pub max_sessions: usize,
    pub max_body_bytes: usize,
}

fn error(e: CrisisError) -> Reply {
    match e {
        CrisisError::Store(m) => {
            eprintln!("gateway: crisis: {m}");
            text(500, "error interno")
        }
        CrisisError::Config(m) => {
            eprintln!("gateway: crisis: {m}");
            text(500, "error interno")
        }
        CrisisError::UnknownEvent(_) => text(404, &e.to_string()),
        CrisisError::Unavailable(_) => text(503, &e.to_string()),
        CrisisError::Finished => text(409, &e.to_string()),
        CrisisError::Bad(_) => text(400, &e.to_string()),
    }
}

/// Atiende las rutas de los exámenes de crisis.
pub async fn respond_crisis(
    store: &PgCrisis<'_>,
    sessions: &CrisisSessions,
    deps: &CrisisDeps,
    token: Option<&str>,
    req: HttpIn<'_>,
    now: DateTime<Utc>,
) -> Reply {
    let rest = req.path.strip_prefix(PREFIX).unwrap_or_default();
    if rest.is_empty() && req.method == "GET" {
        let starts = match source_starts(store.store).await {
            Ok(s) => s,
            Err(e) => return error(CrisisError::Store(e)),
        };
        let src = sources(|id| starts.get(source_key(id)).copied());
        return match catalog(store, &deps.split, &deps.cfg, src).await {
            Ok(c) => json(&c, "crisis"),
            Err(e) => error(e),
        };
    }
    let action = rest.strip_prefix('/').and_then(|r| r.split_once('/'));
    if !rest.is_empty() && action.is_none() {
        return text(404, "ruta desconocida");
    }
    if req.method != "POST" {
        return text(405, "solo GET del catálogo o POST");
    }
    if let Some(refused) = write_guard(token, &req, deps.max_body_bytes) {
        return refused;
    }
    let Some((id, action)) = action else {
        let open: OpenRequest = match serde_json::from_slice(req.body) {
            Ok(r) => r,
            Err(e) => return text(400, &format!("no es un pedido de examen válido: {e}")),
        };
        let event = match deps.cfg.event(&open.event_id) {
            Ok(e) => e,
            Err(e) => return error(e),
        };
        let data = match load_event(store, &deps.split, event).await {
            Ok(d) => d,
            Err(e) => return error(e),
        };
        let salt = u64::try_from(now.timestamp_nanos_opt().unwrap_or_default()).unwrap_or(0);
        let s = CrisisSession::new(sessions.next_id(salt), data);
        let view = s.view();
        sessions.insert(s, deps.max_sessions);
        return json(&view, "crisis");
    };
    match action {
        "forecast" => {
            let r: ForecastRequest = match serde_json::from_slice(req.body) {
                Ok(r) => r,
                Err(e) => return text(400, &format!("no es un pronóstico válido: {e}")),
            };
            match sessions.with(id, |s| s.forecast(r)) {
                Some(Ok(v)) => json(&v, "crisis"),
                Some(Err(e)) => error(e),
                None => text(404, "no hay una sesión abierta con ese id"),
            }
        }
        "finish" => match sessions.take(id) {
            Some(s) => {
                let c = &deps.cfg;
                json(&s.grade(&c.scoring, &c.pass, c.version, now), "crisis")
            }
            None => text(404, "no hay una sesión abierta con ese id"),
        },
        _ => text(404, "ruta desconocida"),
    }
}
