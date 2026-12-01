//! Rutas del replay de exámenes de la Academia (#723, docs/design/2026-11-academia.md §5). Las
//! sesiones viven en memoria (como mucho `[replay] max_sessions`; al llenarse se cierra la más
//! vieja) y todo lo calcula `cfds_academy::replay` y `cfds_academy::grade`.
//!
//! | Ruta | Contrato |
//! |---|---|
//! | `POST /api/v1/academy/replay` | `replay_session.v1#/$defs/request` → `replay_session.v1` |
//! | `POST /api/v1/academy/replay/{id}/step` | `replay_step.v1#/$defs/request` → `replay_step.v1` |
//! | `POST /api/v1/academy/replay/{id}/marks` | `replay_mark.v1#/$defs/request` → `replay_mark.v1` |
//! | `POST /api/v1/academy/replay/{id}/orders` | `replay_order.v1#/$defs/request` → `replay_order.v1` |
//! | `POST /api/v1/academy/replay/{id}/judgements` | `replay_judgement.v1#/$defs/request` → `replay_judgement.v1` (#968) |
//! | `POST /api/v1/academy/replay/{id}/lens` | → `bruni_lens.v1` con las velas hasta el cursor, sin fechas (#968) |
//! | `POST /api/v1/academy/replay/{id}/flow` | `replay_flow_answer.v1#/$defs/request` → `replay_flow_answer.v1` (examen de flujo, #981) |
//! | `POST /api/v1/academy/replay/{id}/vwap` | `replay_vwap_answer.v1#/$defs/request` → `replay_vwap_answer.v1` (examen VWAP, #1089) |
//! | `POST /api/v1/academy/replay/{id}/finish` | → `exam_result.v1` (y la sesión se cierra) |
//!
//! Todas son `POST` con los chequeos de escritura del gateway ([`crate::paper::write_guard`]):
//! crean o cambian una sesión. Ninguna devuelve una vela posterior al cursor ni la fecha real
//! antes de terminar. La única que escribe en la base es `finish` de una sesión **de una lección**
//! (#759): guarda el intento (`academy_event.v1` con `replay`) **antes** de responder; si no se
//! puede guardar, no hay nota y la sesión sigue abierta para volver a terminarla. Una práctica no
//! escribe nada.

use std::collections::BTreeMap;
use std::sync::Mutex;

use cfds_academy::bruni::{JudgementRequest, LensDeps, session_lens};
use cfds_academy::flow_exam::{FlowAnswerRequest, open_flow_session};
use cfds_academy::grade::{GradeConfig, ReplayCosts, grade, with_bruni};
use cfds_academy::replay::{
    BarRange, BarStore, MarkRequest, OrderRequest, ProcessRules, ReplayError, ReplayKind,
    ReplaySession, SessionRequest, StepRequest, open_session,
};
use cfds_academy::session_flow::SessionFlowDeps;
use cfds_academy::vwap_exam::{VwapAnswerRequest, open_vwap_session};
use cfds_academy::{AcademyConfig, EventBody, ExamKind};
use cfds_backtest::research::program4::SplitMix64;
use cfds_backtest::{BacktestConfig, Commission, market_terms_from_catalog};
use cfds_core::{Candle, FuturesBar, InstrumentId, Timeframe};
use cfds_liquidity::SessionFlowConfig;
use cfds_market_data::{CandleSources, Catalog, ExchangeCalendar, FuturesFeeds, SplitConfig};
use cfds_patterns::PatternsConfig;
use cfds_risk::RiskConfig;
use cfds_storage::PgStore;
use chrono::{DateTime, Utc};
use serde::de::DeserializeOwned;

use crate::Reply;
use crate::academy::{AcademyRoutes, AcademyStore};
use crate::paper::{HttpIn, write_guard};

const PREFIX: &str = "/api/v1/academy/replay";

/// Las velas de los futuros guardadas (`futures_candles` de `source`), y para la «Lente Bruni»
/// (#968) sus barras de 1 minuto (`futures_bars_1m` del futuro de `feeds`) y los datos fuertes de
/// `official_releases`.
pub struct PgBars<'a> {
    pub store: &'a PgStore,
    pub source: &'a str,
    pub feeds: &'a FuturesFeeds,
}

impl BarStore for PgBars<'_> {
    async fn range(&self, id: &InstrumentId, tf: Timeframe) -> Result<Option<BarRange>, String> {
        self.store
            .futures_candle_range(self.source, id, tf)
            .await
            .map_err(|e| e.to_string())
    }

    async fn bars(
        &self,
        id: &InstrumentId,
        tf: Timeframe,
        from: DateTime<Utc>,
        to: DateTime<Utc>,
    ) -> Result<Vec<Candle>, String> {
        self.store
            .futures_candles(self.source, id, tf, from, to)
            .await
            .map_err(|e| e.to_string())
    }

    async fn minute_bars(
        &self,
        id: &InstrumentId,
        from: DateTime<Utc>,
        to: DateTime<Utc>,
    ) -> Result<Vec<FuturesBar>, String> {
        let Some(f) = self.feeds.get(id) else {
            return Ok(Vec::new());
        };
        self.store
            .futures_bars(self.source, &f.dataset, &f.symbol, id, from, to)
            .await
            .map_err(|e| e.to_string())
    }

    async fn scheduled_releases(
        &self,
        series: &[(String, String)],
        rescheduled: bool,
        until: DateTime<Utc>,
    ) -> Result<Vec<DateTime<Utc>>, String> {
        let mut out = Vec::new();
        for (source, name) in series {
            let rows = self
                .store
                .official_releases(source, name, until)
                .await
                .map_err(|e| e.to_string())?;
            out.extend(
                rows.iter()
                    .filter(|r| {
                        r.status == "scheduled" || (rescheduled && r.status == "rescheduled")
                    })
                    .filter_map(|r| r.scheduled_at),
            );
        }
        Ok(out)
    }
}

/// Lo que el replay lee de config, validado al arrancar.
pub struct ReplayDeps {
    pub split: SplitConfig,
    pub patterns: PatternsConfig,
    pub rules: ProcessRules,
    /// Costos del CFD de cada instrumento de `[replay] instruments`.
    pub costs: BTreeMap<InstrumentId, ReplayCosts>,
    /// Niveles de sesión y flujo estimado del interactivo de las lecciones 11.5 a 11.7 (#967);
    /// sin esto, ese interactivo responde 503.
    pub session_flow: Option<SessionFlowDeps>,
    /// La «Lente Bruni» de la práctica de sus reglas (#968); sin esto, sus rutas responden 503.
    pub bruni: Option<LensDeps>,
    /// `config/vwap.toml` del examen VWAP (#1089); sin esto (o sin `session_flow`), responde 503.
    pub vwap: Option<cfds_indicators::VwapConfig>,
}

impl ReplayDeps {
    /// Arma la config del replay al arrancar. Cada instrumento de `[replay]` tiene que estar en el
    /// catálogo, con sus costos completos y sin comisión por ejecución.
    pub fn from_config(
        academy: &AcademyConfig,
        catalog: &Catalog,
        risk: &RiskConfig,
        backtest: &BacktestConfig,
        data_split: &str,
        patterns: &str,
    ) -> Result<Self, String> {
        let mut costs = BTreeMap::new();
        for id in &academy.replay.instruments {
            let terms =
                market_terms_from_catalog(catalog, id).map_err(|e| format!("replay: {id}: {e}"))?;
            if terms.costs.commission != Commission::None {
                return Err(format!(
                    "replay: {id} tiene comisión por ejecución (solo índices)"
                ));
            }
            let c = ReplayCosts {
                costs: terms.costs,
                execution: backtest.costs,
                funding_cutoff: terms.funding_cutoff,
                funding_tz: terms.funding_tz,
            };
            costs.insert(id.clone(), c);
        }
        Ok(Self {
            split: SplitConfig::from_toml(data_split).map_err(|e| e.to_string())?,
            patterns: PatternsConfig::from_toml(patterns)?,
            rules: ProcessRules {
                stop_min_atr: risk.min_stop_atr,
                stop_max_atr: risk.max_stop_atr,
                max_risk_pct: risk.risk_per_trade_pct,
                provisional: academy.catalog.thresholds.provisional,
            },
            costs,
            session_flow: None,
            bruni: None,
            vwap: None,
        })
    }

    /// Suma lo de la práctica de Bruni (#968): las reglas congeladas de `config/research.toml`,
    /// los vencimientos de `config/candle_sources.toml` y la sesión de cada instrumento de
    /// `[replay] bruni_instruments`.
    pub fn with_bruni(
        mut self,
        academy: &AcademyConfig,
        research: &str,
        sources: &CandleSources,
        calendar: &ExchangeCalendar,
    ) -> Result<Self, String> {
        let r = cfds_backtest::research::ResearchConfig::from_toml(research)?;
        let mut sessions = BTreeMap::new();
        for id in &academy.replay.bruni_instruments {
            let s = calendar
                .session_for(id)
                .ok_or_else(|| format!("bruni: {id} no tiene sesión en el calendario"))?;
            if !self.costs.contains_key(id) {
                return Err(format!(
                    "bruni: {id} tiene que estar en [replay] instruments"
                ));
            }
            sessions.insert(id.clone(), s.clone());
        }
        self.bruni = Some(LensDeps {
            cfg4: r.program4,
            cfg: r.program4_c,
            sources: sources.clone(),
            sessions,
        });
        Ok(self)
    }

    /// Suma lo del examen VWAP (#1089): `config/vwap.toml`.
    pub fn with_vwap(mut self, vwap: &str) -> Result<Self, String> {
        self.vwap = Some(cfds_indicators::VwapConfig::from_toml(vwap)?);
        Ok(self)
    }

    /// Suma lo del interactivo de niveles de sesión (#967): `config/session_flow.toml` y la sesión
    /// de cada instrumento de `[replay]` del calendario.
    pub fn with_session_flow(
        mut self,
        academy: &AcademyConfig,
        session_flow: &str,
        calendar: &ExchangeCalendar,
    ) -> Result<Self, String> {
        let cfg = SessionFlowConfig::from_toml(session_flow)?;
        let mut sessions = BTreeMap::new();
        for id in &academy.replay.instruments {
            let s = calendar
                .session_for(id)
                .ok_or_else(|| format!("session_flow: {id} no tiene sesión en el calendario"))?;
            if !cfg.ticks.contains_key(id) {
                return Err(format!("session_flow: {id} no tiene tick en ticks"));
            }
            sessions.insert(id.clone(), s.clone());
        }
        self.session_flow = Some(SessionFlowDeps {
            cfg,
            sessions,
            pivot_strength: self.patterns.pivots.strength,
            atr_period: self.patterns.candles.atr_period,
        });
        Ok(self)
    }
}

/// Cuántas sesiones se crearon, y cada sesión abierta con su número de creación.
type Open = (u64, BTreeMap<String, (u64, ReplaySession)>);

/// Las sesiones abiertas, con su orden de creación.
#[derive(Default)]
pub struct ReplaySessions(Mutex<Open>);

impl ReplaySessions {
    fn insert(&self, s: ReplaySession, max: usize) {
        let mut guard = self.0.lock().unwrap_or_else(|e| e.into_inner());
        let (counter, map) = &mut *guard;
        while map.len() >= max {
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

    /// Corre `f` sobre la sesión `id`; `None` si no existe.
    fn with<T>(&self, id: &str, f: impl FnOnce(&mut ReplaySession) -> T) -> Option<T> {
        let mut guard = self.0.lock().unwrap_or_else(|e| e.into_inner());
        guard.1.get_mut(id).map(|(_, s)| f(s))
    }

    /// Saca la sesión `id` (con su número de creación): nadie más la puede terminar a la vez.
    fn take(&self, id: &str) -> Option<(u64, ReplaySession)> {
        let mut guard = self.0.lock().unwrap_or_else(|e| e.into_inner());
        guard.1.remove(id)
    }

    /// Devuelve una sesión que se sacó con [`Self::take`].
    fn restore(&self, n: u64, s: ReplaySession) {
        let mut guard = self.0.lock().unwrap_or_else(|e| e.into_inner());
        guard.1.insert(s.id.clone(), (n, s));
    }
}

pub fn is_replay_route(path: &str) -> bool {
    path == PREFIX || path.starts_with("/api/v1/academy/replay/")
}

fn text(status: u16, body: &str) -> Reply {
    Reply {
        status,
        content_type: "text/plain; charset=utf-8",
        body: body.to_owned(),
    }
}

fn json<T: serde::Serialize>(v: &T) -> Reply {
    match serde_json::to_string(v) {
        Ok(body) => Reply {
            status: 200,
            content_type: "application/json",
            body,
        },
        Err(e) => {
            eprintln!("gateway: replay: {e}");
            text(500, "error interno")
        }
    }
}

fn internal(e: String) -> Reply {
    eprintln!("gateway: replay: {e}");
    text(500, "error interno")
}

fn error(e: ReplayError) -> Reply {
    match e {
        ReplayError::Store(msg) => {
            eprintln!("gateway: replay: {msg}");
            text(500, "error interno")
        }
        ReplayError::NoData(_) | ReplayError::NoWindow(_) => text(503, &e.to_string()),
        ReplayError::Finished | ReplayError::AfterCursor { .. } => text(409, &e.to_string()),
        ReplayError::Bad(_) => text(400, &e.to_string()),
    }
}

fn parse<T: DeserializeOwned>(body: &[u8], what: &str) -> Result<T, Reply> {
    serde_json::from_slice(body).map_err(|e| text(400, &format!("no es un {what} válido: {e}")))
}

/// Atiende las rutas del replay. `store` guarda el intento de una sesión de una lección.
#[allow(clippy::too_many_arguments)]
pub async fn respond_replay<B: BarStore, S: AcademyStore>(
    bars: &B,
    store: &S,
    sessions: &ReplaySessions,
    deps: &ReplayDeps,
    academy: &AcademyConfig,
    routes: &AcademyRoutes,
    token: Option<&str>,
    req: HttpIn<'_>,
    now: DateTime<Utc>,
) -> Reply {
    let rest = req.path.strip_prefix(PREFIX).unwrap_or_default();
    let action = rest.strip_prefix('/').and_then(|r| r.split_once('/'));
    if !rest.is_empty() && action.is_none() {
        return text(404, "ruta desconocida");
    }
    if req.method != "POST" {
        return text(405, "solo POST");
    }
    if let Some(refused) = write_guard(token, &req, routes.max_body_bytes) {
        return refused;
    }
    let cfg = &academy.replay;
    let Some((id, action)) = action else {
        return open(bars, sessions, deps, academy, req.body, now).await;
    };
    let found = match action {
        "step" => match parse::<StepRequest>(req.body, "pedido de paso") {
            Ok(r) => sessions.with(id, |s| s.step(r.bars, cfg.max_step_bars).map(|v| json(&v))),
            Err(reply) => return reply,
        },
        "marks" => match parse::<MarkRequest>(req.body, "replay_mark") {
            Ok(r) => sessions.with(id, |s| s.mark(r).map(|v| json(&v))),
            Err(reply) => return reply,
        },
        "orders" => match parse::<OrderRequest>(req.body, "replay_order") {
            Ok(r) => sessions.with(id, |s| s.order(r).map(|v| json(&v))),
            Err(reply) => return reply,
        },
        "judgements" => match parse::<JudgementRequest>(req.body, "replay_judgement") {
            Ok(r) => sessions.with(id, |s| s.judge(r).map(|v| json(&v))),
            Err(reply) => return reply,
        },
        "lens" => return lens(bars, sessions, deps, id).await,
        "flow" => match parse::<FlowAnswerRequest>(req.body, "replay_flow_answer") {
            Ok(r) => sessions.with(id, |s| s.answer_flow(r).map(|v| json(&v))),
            Err(reply) => return reply,
        },
        "vwap" => match parse::<VwapAnswerRequest>(req.body, "replay_vwap_answer") {
            Ok(r) => sessions.with(id, |s| s.answer_vwap(r).map(|v| json(&v))),
            Err(reply) => return reply,
        },
        "finish" => {
            let member = routes.member_id.as_str();
            return finish(bars, store, member, sessions, deps, academy, id, now).await;
        }
        _ => return text(404, "ruta desconocida"),
    };
    match found {
        Some(Ok(reply)) => reply,
        Some(Err(e)) => error(e),
        None => text(404, "no hay una sesión abierta con ese id"),
    }
}

/// La lente de la sesión `id` con las velas hasta el cursor (#968). Copia la sesión para no tener
/// el candado mientras lee la base.
async fn lens<B: BarStore>(
    bars: &B,
    sessions: &ReplaySessions,
    deps: &ReplayDeps,
    id: &str,
) -> Reply {
    let Some(lens_deps) = &deps.bruni else {
        return text(503, "la lente Bruni no está configurada");
    };
    let Some(s) = sessions.with(id, |s| s.clone()) else {
        return text(404, "no hay una sesión abierta con ese id");
    };
    if !lens_deps.sessions.contains_key(&s.draw.instrument_id) || s.draw.timeframe != Timeframe::M15
    {
        return text(
            409,
            "la lente solo existe en 15 m y en los instrumentos de la práctica",
        );
    }
    match session_lens(bars, &s, s.cursor(), lens_deps).await {
        Ok(v) => json(&v),
        Err(e) => error(e),
    }
}

/// Termina y califica la sesión `id`. Si es el examen de una lección, guarda el intento **antes**
/// de responder (#759): si no se puede, no hay nota y la sesión vuelve tal como estaba (sin
/// terminar), para pedir `finish` otra vez.
#[allow(clippy::too_many_arguments)]
async fn finish<B: BarStore, S: AcademyStore>(
    bars: &B,
    store: &S,
    member: &str,
    sessions: &ReplaySessions,
    deps: &ReplayDeps,
    academy: &AcademyConfig,
    id: &str,
    now: DateTime<Utc>,
) -> Reply {
    // Afuera del mapa mientras se termina: dos `finish` a la vez no guardan dos intentos.
    let Some((n, open)) = sessions.take(id) else {
        return text(404, "no hay una sesión abierta con ese id");
    };
    let mut done = open.clone();
    let graded = done.finish().and_then(|()| {
        let costs = deps.costs.get(&done.draw.instrument_id).ok_or_else(|| {
            ReplayError::Bad(format!(
                "{} sin costos en el catálogo",
                done.draw.instrument_id
            ))
        })?;
        let g = GradeConfig {
            replay: &academy.replay,
            rules: deps.rules,
            patterns: &deps.patterns,
            pass_pct: academy.catalog.thresholds.quiz_pass_pct,
            catalog_version: &academy.catalog.catalog_version,
        };
        grade(&done, g, costs, now)
    });
    let mut result = match graded {
        Ok(r) => r,
        Err(e) => return error(e),
    };
    // Los juicios de Bruni (#968) contra la lente de todas las velas (no repinta: lo de cada vela
    // juzgada es lo mismo que se veía con el cursor ahí).
    if done.kind == ReplayKind::Bruni || !done.judgements.is_empty() {
        let Some(lens_deps) = &deps.bruni else {
            sessions.restore(n, open);
            return text(503, "la lente Bruni no está configurada");
        };
        match session_lens(bars, &done, done.last_index(), lens_deps).await {
            Ok(view) => {
                result = with_bruni(
                    result,
                    &done,
                    &view.candles,
                    academy.catalog.thresholds.quiz_pass_pct,
                    academy.replay.judgements_per_exam,
                );
            }
            Err(e) => {
                sessions.restore(n, open);
                return error(e);
            }
        }
    }
    if let Some(lesson_id) = result.lesson_id.clone() {
        let attempt = EventBody::ReplayAttempt {
            lesson_id,
            replay: Box::new(result.clone()),
        };
        let version = &academy.catalog.catalog_version;
        if let Err(e) = store.append(member, attempt, version, now).await {
            sessions.restore(n, open);
            return internal(e);
        }
    }
    json(&result)
}

async fn open<B: BarStore>(
    bars: &B,
    sessions: &ReplaySessions,
    deps: &ReplayDeps,
    academy: &AcademyConfig,
    body: &[u8],
    now: DateTime<Utc>,
) -> Reply {
    let r: SessionRequest = match parse(body, "pedido de sesión") {
        Ok(r) => r,
        Err(reply) => return reply,
    };
    // Un examen de una lección solo si esa lección tiene examen de replay, y de su tipo (#759).
    let replay_exam = |l: &String| {
        academy
            .lesson(l)
            .is_some_and(|l| l.exam.kind == ExamKind::Replay && l.exam.replay_kind == Some(r.kind))
    };
    if r.lesson_id.as_ref().is_some_and(|l| !replay_exam(l)) {
        return text(400, "esa lección no tiene examen de replay de ese tipo");
    }
    let nanos = u64::try_from(now.timestamp_nanos_opt().unwrap_or_default()).unwrap_or_default();
    let seed = match r.seed() {
        Ok(s) => s.unwrap_or_else(|| SplitMix64::new(nanos).next_u64()),
        Err(e) => return error(e),
    };
    let cfg = &academy.replay;
    let opened = if r.kind == ReplayKind::Flow {
        // el examen de flujo (#981) sortea un día con sesión y necesita config/session_flow.toml
        let Some(flow) = deps.session_flow.as_ref() else {
            return text(
                503,
                "el examen de flujo no está disponible (sin config/session_flow.toml)",
            );
        };
        open_flow_session(bars, cfg, &deps.split, flow, r.lesson_id, seed, nanos).await
    } else if r.kind == ReplayKind::Vwap {
        // el examen VWAP (#1089) sortea igual que el de flujo y además necesita config/vwap.toml
        let (Some(flow), Some(vwap)) = (deps.session_flow.as_ref(), deps.vwap.as_ref()) else {
            return text(
                503,
                "el examen VWAP no está disponible (sin config/vwap.toml)",
            );
        };
        open_vwap_session(bars, cfg, &deps.split, flow, vwap, r.lesson_id, seed, nanos).await
    } else {
        open_session(bars, cfg, &deps.split, r.kind, r.lesson_id, seed, nanos).await
    };
    match opened {
        Ok(s) => {
            let view = json(&s.view(cfg, deps.rules));
            sessions.insert(s, cfg.max_sessions);
            view
        }
        Err(e) => error(e),
    }
}
