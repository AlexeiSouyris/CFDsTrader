//! Servidor del gateway (#231, #278): API para la UI. Lectura, más las rutas del broker simulado
//! (`/api/v1/paper/*`, solo paper; ver `cfds_gateway::paper`).
//!
//! ```text
//! DATABASE_URL=... cargo run -p cfds-gateway
//! ```
//! Escucha en `[server] bind` de `config/gateway.toml` (por defecto solo 127.0.0.1). No corre
//! migraciones. La sesión de PostgreSQL es de solo lectura; las únicas escrituras son el registro
//! del broker simulado, los eventos de la Academia (`academy_events`, #719) y la cola del
//! laboratorio (encolar y cancelar en `lab_jobs` y `lab_job_events`, #776), cada una en una
//! transacción que se declara de escritura. La escritura exige el token local de
//! `[paper] token_env`; sin él queda apagada. En modo dev la UI llega con el proxy de Vite (`/api`
//! → este servidor); en producción la sirve este mismo servidor desde `ui/dist` (`[ui]`, #878,
//! módulo `ui`), que agrega el token a los pedidos de la propia UI sin mandarlo al navegador.
//!
//! Fase 9 (#297): logs en líneas JSON por la salida de errores (sin secretos: el token y la
//! contraseña de la base se registran para taparlos), alertas de `config/alerts.toml` y parada
//! segura con SIGTERM o Ctrl-C (deja de aceptar órdenes, guarda el registro, verifica).
//!
//! Fase 8 (#305): con `[runner] enabled = true` en `config/runner.toml`, corre además el runner de
//! paper trading sobre el mismo broker simulado (`cfds_gateway::paper_runner`). Nunca llama a IG.

use std::convert::Infallible;
use std::path::PathBuf;
use std::sync::Arc;

use cfds_academy::crisis::CrisisConfig;
use cfds_academy::pg::PgAcademy;
use cfds_academy::{AcademyConfig, LessonDocs};
use cfds_analytics::composite_alerts::AlertsConfig;
use cfds_analytics::dark_fleet::DarkFleetConfig;
use cfds_analytics::tension::TensionConfig;
use cfds_auth::pg::PgAuthStore;
use cfds_auth::{Auth, AuthConfig};
use cfds_backtest::BacktestConfig;
use cfds_broker::BrokerConfig;
use cfds_core::Instrument;
use cfds_fund::FundConfig;
use cfds_fund::pg::PgFund;
use cfds_gateway::academy::{AcademyRoutes, is_academy_route, respond_academy};
use cfds_gateway::academy_replay::{
    PgBars, ReplayDeps, ReplaySessions, is_replay_route, respond_replay,
};
use cfds_gateway::academy_widgets::{
    self, AcademyDataDeps, PgReleases, WidgetRoute, respond_academy_data, respond_academy_tools,
    respond_widgets,
};
use cfds_gateway::ais::{AisConfig, is_ais_route, respond_ais};
use cfds_gateway::ais_routes::Geo;
use cfds_gateway::analytics::{
    AnalyticsCache, AnalyticsConfig, is_analytics_route, respond_analytics,
};
use cfds_gateway::auth::{
    AuthIn, HEALTH, MAX_BODY as AUTH_MAX_BODY, gate as auth_gate, is_auth_route, is_exempt,
    respond_auth, respond_health,
};
use cfds_gateway::backtest_replay::{
    BacktestReplayDeps, ReplayConfigTexts, is_backtest_replay_route, respond_backtest_replay,
};
use cfds_gateway::backtest_sweep::{
    SweepDeps, SweepReply, is_backtest_sweep_route, respond_backtest_sweep,
};
use cfds_gateway::brief::{is_brief_route, respond_brief};
use cfds_gateway::chart_events::{ChartEventsConfig, is_chart_events_route, respond_chart_events};
use cfds_gateway::chokepoint_tension::{TensionCache, is_tension_route, respond_tension};
use cfds_gateway::chokepoints::{ChokepointsConfig, is_chokepoints_route, respond_chokepoints};
use cfds_gateway::composite_alerts::{
    AlertsCache, AlertsDeps, is_composite_route, respond_composite, run_once as run_composite,
};
use cfds_gateway::context::{ContextConfig, is_context_route, respond_context};
use cfds_gateway::copilot::{CopilotConfig, CopilotReply, is_copilot_route, respond_copilot};
use cfds_gateway::crisis_exam::{
    CrisisDeps, CrisisSessions, PgCrisis, is_crisis_route, respond_crisis,
};
use cfds_gateway::dark_fleet::{DarkFleetCache, is_dark_fleet_route, respond_dark_fleet};
use cfds_gateway::degree_days::{DegreeDaysConfig, is_degree_days_route, respond_degree_days};
use cfds_gateway::emotions::{is_emotions_route, respond_emotions};
use cfds_gateway::energy::{EnergyConfig, is_energy_route, respond_energy};
use cfds_gateway::fund::{is_fund_route, respond_fund};
use cfds_gateway::gex::{GexConfig, is_gex_route, respond_gex};
use cfds_gateway::ibkr::{IbkrViewConfig, is_ibkr_route, respond_ibkr};
use cfds_gateway::ibkr_live::{
    HubEvent, LiveHub, LiveReply, is_ibkr_live_route, respond_ibkr_live,
};
use cfds_gateway::journal::{
    MAX_NOTE_BODY, is_journal_route, is_notes_route, respond_journal, respond_notes,
};
use cfds_gateway::lab::{
    LabDeps, LabEventsReply, LabSseClients, PgLabStore, is_lab_route, lab_events_job, respond_lab,
    respond_lab_events,
};
use cfds_gateway::learning::{PgLearning, is_learning_route, respond_learning};
use cfds_gateway::ml::{is_ml_route, respond_ml};
use cfds_gateway::news::{NewsConfig, is_news_route, respond_news};
use cfds_gateway::ops::{connection_end, url_password};
use cfds_gateway::ops_store::{persistence, run_persister};
use cfds_gateway::paper::{
    COSTS, HttpIn, Ops, PaperConfig, PgPaper, is_paper_route, respond_costs, respond_paper,
};
use cfds_gateway::paper_runner::RunnerDeps;
use cfds_gateway::prediction_markets::{
    PredictionMarketsConfig, is_prediction_markets_route, respond_prediction_markets,
};
use cfds_gateway::status::{
    Feed, FeedWriter, StatusConfig, StatusDeps, is_status_route, respond_status,
};
use cfds_gateway::tankers::{TankersConfig, is_tankers_route, respond_tankers};
use cfds_gateway::tradingview::{
    RateLimiter, Secret, TradingViewConfig, TvIn, is_tradingview_route, respond_tradingview,
};
use cfds_gateway::ui::{
    HOST_REJECTED, RequestMeta, UiConfig, UiFiles, UiSession, host_rejected, is_ui_path,
    request_token, respond_ui,
};
use cfds_gateway::vessels::{VesselsConfig, is_vessels_route, respond_vessels};
use cfds_gateway::walk_forward::{is_walk_forward_route, respond_walk_forward};
use cfds_gateway::whatif::{is_whatif_route, respond_whatif};
use cfds_gateway::{GatewayConfig, PgSource, Reply, ViewAnalysis, read_only_url, respond};
use cfds_ibkr::IbkrConfig;
use cfds_ibkr::live_feed::FeedStatus;
use cfds_journal::votes::VoteRules;
use cfds_liquidity::StatsConfig;
use cfds_market_data::{CandleSources, Catalog};
use cfds_obs::{AlertConfig, AlertKind, Alerter, Level, Logger, ReqwestPost, TelegramSink};
use cfds_risk::RiskConfig;
use cfds_runner::RunnerConfig;
use cfds_storage::PgStore;
use http_body_util::combinators::BoxBody;
use http_body_util::{BodyExt, Full, Limited};
use hyper::body::{Bytes, Incoming};
use hyper::header::{CACHE_CONTROL, CONTENT_TYPE, HeaderValue, SET_COOKIE};
use hyper::service::service_fn;
use hyper::{Request, Response};
use hyper_util::rt::TokioIo;
use serde_json::json;
use tokio::net::TcpListener;

const GATEWAY: &str = include_str!("../../../../config/gateway.toml");
const CATALOG: &str = include_str!("../../../../config/instruments.toml");
const LIQUIDITY: &str = include_str!("../../../../config/liquidity.toml");
const SOURCES: &str = include_str!("../../../../config/candle_sources.toml");
const RISK: &str = include_str!("../../../../config/risk.toml");
const BACKTEST: &str = include_str!("../../../../config/backtest.toml");
const BROKER: &str = include_str!("../../../../config/broker.toml");
const ALERTS: &str = include_str!("../../../../config/alerts.toml");
const FUND: &str = include_str!("../../../../config/fund.toml");
const VOTES: &str = include_str!("../../../../config/votes.toml");
const AUTH: &str = include_str!("../../../../config/auth.toml");
const RUNNER: &str = include_str!("../../../../config/runner.toml");
const ANALYSIS: &str = include_str!("../../../../config/analysis.toml");
const PATTERNS: &str = include_str!("../../../../config/patterns.toml");
const INDICATORS: &str = include_str!("../../../../config/indicators.toml");
const VWAP: &str = include_str!("../../../../config/vwap.toml");
const TERMINAL: &str = include_str!("../../../../config/terminal.toml");
const IBKR: &str = include_str!("../../../../config/ibkr.toml");
const ACADEMY: &str = include_str!("../../../../config/academy.toml");
const CRISIS_EXAMS: &str = include_str!("../../../../config/crisis_exams.toml");
const DATA_SPLIT: &str = include_str!("../../../../config/data_split.toml");
const EIA: &str = include_str!("../../../../config/eia.toml");
const ANALYTICS: &str = include_str!("../../../../config/analytics.toml");
const CHOKEPOINTS: &str = include_str!("../../../../config/chokepoints.toml");
const CALENDAR_SURPRISE: &str = include_str!("../../../../config/calendar_surprise.toml");
const COMPOSITE_ALERTS: &str = include_str!("../../../../config/composite_alerts.toml");
const PORTS: &str = include_str!("../../../../config/ports.toml");
const SEA_LANES: &str = include_str!("../../../../config/sea_lanes.toml");
const LAB: &str = include_str!("../../../../config/lab.toml");
const PROPSIM: &str = include_str!("../../../../config/propsim.toml");
const RESEARCH: &str = include_str!("../../../../config/research.toml");
const DATABENTO: &str = include_str!("../../../../config/databento.toml");
const SESSION_FLOW: &str = include_str!("../../../../config/session_flow.toml");
const DATA_VALIDATION: &str = include_str!("../../../../config/data_validation.toml");
const TRADING_WINDOW: &str = include_str!("../../../../config/trading_window.toml");
const STRATEGY: &str = include_str!("../../../../config/strategy.toml");
const BACKTEST_SWEEP: &str = include_str!("../../../../config/backtest_sweep.toml");
/// El libro del presupuesto global (#925, lección 10.2).
const REGISTRO: &str = include_str!("../../../../docs/analysis/registro-de-resultados.md");
/// Los retornos mensuales de R016 (#925, lección 10.5).
const RONDA2_EUR: &str = include_str!("../../../../docs/analysis/2026-11-ronda2-retornos-eur.csv");
/// H5.1 mes a mes (#925, lección 5.4).
const P5_SERIE: &str =
    include_str!("../../../../docs/analysis/2026-11-programa-5-h51-serie-mensual.csv");

/// `config/` del repo (sesiones y feriados del calendario se leen de ahí).
fn config_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../../config")
}

/// La raíz del repo (el texto de las lecciones de la Academia está en `docs/academia/`).
fn repo_root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../..")
}

struct State {
    source: PgSource,
    catalog: Vec<Instrument>,
    paper: Option<PgPaper>,
    paper_cfg: PaperConfig,
    /// Token local de escritura; `None`: escritura apagada.
    token: Option<String>,
    context_cfg: ContextConfig,
    energy_cfg: EnergyConfig,
    /// Estudios descriptivos (#1031), solo lectura.
    analytics_cfg: AnalyticsConfig,
    analytics_cache: AnalyticsCache,
    chokepoints_cfg: ChokepointsConfig,
    tension_cfg: TensionConfig,
    tension_cache: TensionCache,
    dark_fleet_cfg: DarkFleetConfig,
    dark_fleet_cache: DarkFleetCache,
    alerts_deps: AlertsDeps,
    alerts_cache: AlertsCache,
    vessels_cfg: VesselsConfig,
    /// Buques AIS del globo (#1033): config, puertos y carriles.
    ais_cfg: AisConfig,
    ais_geo: Geo,
    tankers_cfg: TankersConfig,
    /// Niveles de GEX del SPX (#1086), solo lectura.
    gex_cfg: GexConfig,
    degree_days_cfg: DegreeDaysConfig,
    prediction_markets_cfg: PredictionMarketsConfig,
    /// Noticias y calendario de la vista Noticias (#600), solo lectura.
    news_cfg: NewsConfig,
    /// Línea de tiempo de eventos del gráfico (#1034), solo lectura.
    chart_events_cfg: ChartEventsConfig,
    /// Fondo del grupo (#312): solo lectura.
    fund: PgFund,
    fund_cfg: FundConfig,
    /// Estado de la operación (#314): eventos en memoria, límite de pérdida diaria y el
    /// `Logger` (para tapar secretos). Solo lectura.
    feed: Arc<Feed>,
    /// `[ops] events_limit` y `group_scan` (#576).
    ops_events_limit: usize,
    ops_group_scan: usize,
    daily_loss_limit_pct: rust_decimal::Decimal,
    log: Arc<Logger>,
    /// Reportes de walk-forward (#316), experimentos de ML (#426) y diario de paper (#615): solo
    /// lectura del diario.
    walk_forward: cfds_journal::pg::PgJournal,
    /// Informe de aprendizaje y estado de sus propuestas (#331), solo lectura.
    learning: PgLearning,
    /// Velas de IBKR para la terminal de la app (#551), solo lectura.
    ibkr_cfg: IbkrViewConfig,
    /// Vela en formación de IBKR (#558), solo visual.
    live_hub: Arc<LiveHub>,
    /// Academia (#719): catálogo validado al arrancar y sus eventos de solo agregar.
    academy: PgAcademy,
    academy_cfg: AcademyConfig,
    /// El texto de cada lección (#798), leído y validado al arrancar.
    lesson_docs: LessonDocs,
    academy_routes: AcademyRoutes,
    /// Herramientas de las lecciones con datos o config (#925).
    academy_data: AcademyDataDeps,
    /// Replay de exámenes (#723): sesiones en memoria y su config.
    replay_sessions: ReplaySessions,
    replay_deps: ReplayDeps,
    /// Exámenes de crisis (#1040): sesiones en memoria y su config.
    crisis_sessions: CrisisSessions,
    crisis_deps: CrisisDeps,
    /// Laboratorio (#776): catálogo, separación y la cola en PostgreSQL; el progreso por SSE.
    lab: LabDeps,
    lab_store: PgLabStore,
    lab_clients: Arc<LabSseClients>,
    /// Backtest visual (#965): lee las velas de futuros con el store del Laboratorio.
    backtest_replay: Arc<BacktestReplayDeps>,
    /// Barrido de variantes (#1028): SSE con cada corrida apenas sale.
    backtest_sweep: Arc<SweepDeps>,
    /// La UI compilada (#878): `None` si no se sirve (modo dev con Vite, o sin build).
    ui: Option<ServedUi>,
    /// `[ui]` de la config, para la lista de hosts permitidos (#883). Se usa siempre, se sirva o
    /// no la UI.
    hosts: UiConfig,
    /// Webhook de alertas de TradingView (#944): solo informativas, nunca tocan órdenes.
    tv_cfg: TradingViewConfig,
    /// El secreto de `[tradingview] secret_env`, o por qué el webhook está apagado.
    tv_secret: Result<Secret, &'static str>,
    tv_limiter: RateLimiter,
    /// Copiloto local (#1125): servicio Python y límite de preguntas por minuto.
    copilot_cfg: CopilotConfig,
    copilot_limiter: RateLimiter,
    /// «Lente Bruni» (#968): su config, los futuros de Databento y el calendario de las bolsas.
    lens_cfg: cfds_gateway::bruni_lens::LensConfig,
    lens_feeds: cfds_market_data::FuturesFeeds,
    calendar: cfds_market_data::ExchangeCalendar,
    /// Absorción aproximada desde velas (#916): ventana y reglas provisorias.
    absorption_cfg: cfds_gateway::absorption::AbsorptionViewConfig,
    /// Ingreso con contraseña y TOTP (#960): la guarda de sesión de toda la API y sus rutas.
    auth: Auth<PgAuthStore>,
    auth_limiter: RateLimiter,
}

/// `/api/v1/auth/*` (#960): la respuesta con su cookie de sesión.
async fn auth_response(state: &State, req: Request<Incoming>) -> Response<Body> {
    let cookie = header(&req, "cookie").map(str::to_owned);
    let origin = header(&req, "origin").map(str::to_owned);
    let proto = header(&req, "x-forwarded-proto").map(str::to_owned);
    let out = match read_request(state, req, AUTH_MAX_BODY).await {
        Err(reply) => cfds_gateway::auth::AuthReply::from(reply),
        Ok((method, path, token, content_type, body)) => {
            respond_auth(
                &state.auth,
                &state.auth_limiter,
                state.token.as_deref(),
                AuthIn {
                    method: &method,
                    path: &path,
                    token: token.as_deref(),
                    content_type: content_type.as_deref(),
                    body: &body,
                    cookie: cookie.as_deref(),
                    origin: origin.as_deref(),
                    forwarded_proto: proto.as_deref(),
                },
                chrono::Utc::now(),
            )
            .await
        }
    };
    if let Some(note) = &out.log {
        state
            .log
            .log(Level::Warn, "gateway", "auth", json!({ "note": note }));
    }
    let mut res = reply_response(out.reply);
    if let Some(c) = out.set_cookie
        && let Ok(v) = HeaderValue::from_str(&c)
    {
        res.headers_mut().insert(SET_COOKIE, v);
    }
    res
}

fn reply_response(reply: Reply) -> Response<Body> {
    let mut res = Response::new(Full::new(Bytes::from(reply.body)).boxed());
    *res.status_mut() = hyper::StatusCode::from_u16(reply.status)
        .unwrap_or(hyper::StatusCode::INTERNAL_SERVER_ERROR);
    no_store(&mut res, reply.content_type);
    res
}

async fn tradingview_reply(state: &State, req: Request<Incoming>) -> Reply {
    let query = req.uri().query().map(str::to_owned);
    let (method, path, _token, content_type, body) =
        match read_request(state, req, state.tv_cfg.max_body_bytes).await {
            Ok(r) => r,
            Err(reply) => return reply,
        };
    respond_tradingview(
        &state.source.store,
        &state.tv_cfg,
        state.tv_secret.as_ref().map_err(|e| *e),
        &state.tv_limiter,
        TvIn {
            method: &method,
            path: &path,
            query: query.as_deref(),
            content_type: content_type.as_deref(),
            body: &body,
        },
        chrono::Utc::now(),
    )
    .await
}

/// La UI servida por el gateway y su sesión (#878).
struct ServedUi {
    cfg: UiConfig,
    files: UiFiles,
    session: UiSession,
}

fn header<'a>(req: &'a Request<Incoming>, name: &str) -> Option<&'a str> {
    req.headers().get(name).and_then(|v| v.to_str().ok())
}

/// Método, ruta, token, tipo de contenido y body de un pedido de escritura. El body se lee con
/// límite: uno más grande se corta sin leerlo entero (`Err` con la respuesta 413).
///
/// El token es la cabecera `x-cfds-token` del cliente o, si la UI la sirve el gateway y el pedido
/// viene de ella (cookie de sesión, `Host` permitido y `Origin` igual), el del propio gateway
/// (#878, [`request_token`]).
async fn read_request(
    state: &State,
    req: Request<Incoming>,
    max_body: usize,
) -> Result<(String, String, Option<String>, Option<String>, Bytes), Reply> {
    let method = req.method().as_str().to_owned();
    let path = req.uri().path().to_owned();
    let token = request_token(
        &RequestMeta {
            method: &method,
            host: header(&req, "host"),
            origin: header(&req, "origin"),
            sec_fetch_site: header(&req, "sec-fetch-site"),
            cookie: header(&req, "cookie"),
            header_token: header(&req, "x-cfds-token"),
        },
        state.ui.as_ref().map(|u| (&u.cfg, &u.session)),
        state.token.as_deref(),
    );
    let content_type = header(&req, "content-type").map(str::to_owned);
    match Limited::new(req.into_body(), max_body).collect().await {
        Ok(b) => Ok((method, path, token, content_type, b.to_bytes())),
        Err(_) => Err(Reply {
            status: 413,
            content_type: "text/plain; charset=utf-8",
            body: "body demasiado grande".into(),
        }),
    }
}

async fn academy_reply(state: &State, req: Request<Incoming>) -> Reply {
    let max = state.academy_routes.max_body_bytes;
    let (method, path, token, content_type, body) = match read_request(state, req, max).await {
        Ok(r) => r,
        Err(reply) => return reply,
    };
    respond_academy(
        &state.academy,
        &state.academy_cfg,
        &state.lesson_docs,
        &state.academy_routes,
        state.token.as_deref(),
        HttpIn {
            method: &method,
            path: &path,
            token: token.as_deref(),
            content_type: content_type.as_deref(),
            body: &body,
        },
        chrono::Utc::now(),
    )
    .await
}

async fn notes_reply(state: &State, req: Request<Incoming>) -> Reply {
    let query = req.uri().query().map(str::to_owned);
    let (method, path, token, content_type, body) =
        match read_request(state, req, MAX_NOTE_BODY).await {
            Ok(r) => r,
            Err(reply) => return reply,
        };
    respond_notes(
        &state.walk_forward,
        state.token.as_deref(),
        query.as_deref(),
        HttpIn {
            method: &method,
            path: &path,
            token: token.as_deref(),
            content_type: content_type.as_deref(),
            body: &body,
        },
        chrono::Utc::now(),
    )
    .await
}

async fn replay_reply(state: &State, req: Request<Incoming>) -> Reply {
    let max = state.academy_routes.max_body_bytes;
    let (method, path, token, content_type, body) = match read_request(state, req, max).await {
        Ok(r) => r,
        Err(reply) => return reply,
    };
    let bars = PgBars {
        store: &state.source.store,
        source: &state.academy_cfg.replay.futures_source,
        feeds: &state.lens_feeds,
    };
    respond_replay(
        &bars,
        &state.academy,
        &state.replay_sessions,
        &state.replay_deps,
        &state.academy_cfg,
        &state.academy_routes,
        state.token.as_deref(),
        HttpIn {
            method: &method,
            path: &path,
            token: token.as_deref(),
            content_type: content_type.as_deref(),
            body: &body,
        },
        chrono::Utc::now(),
    )
    .await
}

/// ¿Y si…? (#1041): el riesgo es el de `config/risk.toml` (el mismo del Laboratorio).
async fn whatif_reply(state: &State, req: Request<Incoming>) -> Reply {
    let max = state.paper_cfg.max_body_bytes;
    let (method, path, token, content_type, body) = match read_request(state, req, max).await {
        Ok(r) => r,
        Err(reply) => return reply,
    };
    respond_whatif(
        &state.source.store,
        state.paper.as_ref(),
        &state.lab.risk,
        state.token.as_deref(),
        max,
        HttpIn {
            method: &method,
            path: &path,
            token: token.as_deref(),
            content_type: content_type.as_deref(),
            body: &body,
        },
        chrono::Utc::now(),
    )
    .await
}

/// Exámenes de crisis (#1040).
async fn crisis_reply(state: &State, req: Request<Incoming>) -> Reply {
    let max = state.crisis_deps.max_body_bytes;
    let (method, path, token, content_type, body) = match read_request(state, req, max).await {
        Ok(r) => r,
        Err(reply) => return reply,
    };
    let store = PgCrisis {
        store: &state.source.store,
        source: &state.academy_cfg.replay.futures_source,
    };
    respond_crisis(
        &store,
        &state.crisis_sessions,
        &state.crisis_deps,
        state.token.as_deref(),
        HttpIn {
            method: &method,
            path: &path,
            token: token.as_deref(),
            content_type: content_type.as_deref(),
            body: &body,
        },
        chrono::Utc::now(),
    )
    .await
}

/// Los interactivos de las lecciones (#925, #956): un solo despacho para sus tres submódulos.
async fn academy_widget_reply(state: &State, kind: WidgetRoute, req: Request<Incoming>) -> Reply {
    match kind {
        WidgetRoute::Data => {
            respond_academy_data(
                &state.source.store,
                &state.academy_data,
                req.method().as_str(),
                req.uri().path(),
                req.uri().query(),
                chrono::Utc::now(),
            )
            .await
        }
        WidgetRoute::Tools => respond_academy_tools(
            &state.lab.risk,
            req.method().as_str(),
            req.uri().path(),
            req.uri().query(),
        ),
        WidgetRoute::Market => widget_reply(state, req).await,
    }
}

async fn widget_reply(state: &State, req: Request<Incoming>) -> Reply {
    let max = state.academy_routes.max_body_bytes;
    let (method, path, token, content_type, body) = match read_request(state, req, max).await {
        Ok(r) => r,
        Err(reply) => return reply,
    };
    let bars = PgBars {
        store: &state.source.store,
        source: &state.academy_cfg.replay.futures_source,
        feeds: &state.lens_feeds,
    };
    respond_widgets(
        &bars,
        &PgReleases(&state.source.store),
        &state.replay_deps,
        &state.academy_cfg,
        &state.academy_routes,
        state.token.as_deref(),
        HttpIn {
            method: &method,
            path: &path,
            token: token.as_deref(),
            content_type: content_type.as_deref(),
            body: &body,
        },
        chrono::Utc::now(),
    )
    .await
}

async fn lab_reply(state: &State, req: Request<Incoming>) -> Reply {
    let max = state.lab.routes.body_cap(req.uri().path());
    let (method, path, token, content_type, body) = match read_request(state, req, max).await {
        Ok(r) => r,
        Err(reply) => return reply,
    };
    respond_lab(
        &state.lab_store,
        &state.lab,
        state.token.as_deref(),
        HttpIn {
            method: &method,
            path: &path,
            token: token.as_deref(),
            content_type: content_type.as_deref(),
            body: &body,
        },
        chrono::Utc::now(),
    )
    .await
}

async fn backtest_replay_reply(state: &State, req: Request<Incoming>) -> Reply {
    let max = state.backtest_replay.limits.max_body_bytes;
    let (method, path, token, content_type, body) = match read_request(state, req, max).await {
        Ok(r) => r,
        Err(reply) => return reply,
    };
    respond_backtest_replay(
        &state.lab_store,
        &state.backtest_replay,
        state.token.as_deref(),
        HttpIn {
            method: &method,
            path: &path,
            token: token.as_deref(),
            content_type: content_type.as_deref(),
            body: &body,
        },
    )
    .await
}

/// Barrido de variantes (#1028): el `POST` del barrido responde con un SSE.
async fn backtest_sweep_response(state: &State, req: Request<Incoming>) -> Response<Body> {
    let max = state.backtest_sweep.cfg.max_body_bytes;
    let (method, path, token, content_type, body) = match read_request(state, req, max).await {
        Ok(r) => r,
        Err(reply) => return reply_response(reply),
    };
    let reply = respond_backtest_sweep(
        &state.lab_store,
        &state.backtest_replay,
        &state.backtest_sweep,
        state.token.as_deref(),
        HttpIn {
            method: &method,
            path: &path,
            token: token.as_deref(),
            content_type: content_type.as_deref(),
            body: &body,
        },
    )
    .await;
    match reply {
        SweepReply::Reply(r) => reply_response(r),
        SweepReply::Stream(body) => {
            let mut res = Response::new(body.boxed());
            no_store(&mut res, "text/event-stream");
            res.headers_mut().insert(
                "x-accel-buffering",
                hyper::header::HeaderValue::from_static("no"),
            );
            res
        }
    }
}

/// Copiloto local (#1125): reenvía al servicio Python y pasa su respuesta en streaming (NDJSON).
async fn copilot_response(state: &State, req: Request<Incoming>) -> Response<Body> {
    let cookie = header(&req, "cookie").map(str::to_owned);
    let max = state.copilot_cfg.max_body_bytes;
    let (method, path, token, content_type, body) = match read_request(state, req, max).await {
        Ok(r) => r,
        Err(reply) => return reply_response(reply),
    };
    let reply = respond_copilot(
        &state.copilot_cfg,
        &state.copilot_limiter,
        state.token.as_deref(),
        cookie.as_deref(),
        HttpIn {
            method: &method,
            path: &path,
            token: token.as_deref(),
            content_type: content_type.as_deref(),
            body: &body,
        },
        chrono::Utc::now(),
    );
    match reply {
        CopilotReply::Reply(r) => reply_response(r),
        CopilotReply::Stream(body) => {
            let mut res = Response::new(body.boxed());
            no_store(&mut res, "application/x-ndjson; charset=utf-8");
            res.headers_mut().insert(
                "x-accel-buffering",
                hyper::header::HeaderValue::from_static("no"),
            );
            res
        }
    }
}

async fn paper_reply(state: &State, req: Request<Incoming>) -> Reply {
    let (method, path, token, content_type, body) =
        match read_request(state, req, state.paper_cfg.max_body_bytes).await {
            Ok(r) => r,
            Err(reply) => return reply,
        };
    respond_paper(
        state.paper.as_ref(),
        &state.paper_cfg,
        state.token.as_deref(),
        HttpIn {
            method: &method,
            path: &path,
            token: token.as_deref(),
            content_type: content_type.as_deref(),
            body: &body,
        },
        chrono::Utc::now(),
    )
    .await
}

type Body = BoxBody<Bytes, Infallible>;

fn no_store(res: &mut Response<Body>, content_type: &'static str) {
    res.headers_mut().insert(
        CONTENT_TYPE,
        hyper::header::HeaderValue::from_static(content_type),
    );
    res.headers_mut().insert(
        CACHE_CONTROL,
        hyper::header::HeaderValue::from_static("no-store"),
    );
}

/// Una ruta de la UI compilada (#878), con cabeceras contra clickjacking y sniffing.
fn ui_response(ui: &ServedUi, req: &Request<Incoming>) -> Response<Body> {
    let r = respond_ui(
        &ui.files,
        &ui.cfg,
        req.method().as_str(),
        req.uri().path(),
        header(req, "host"),
    );
    let mut res = Response::new(Full::new(r.body).boxed());
    *res.status_mut() =
        hyper::StatusCode::from_u16(r.status).unwrap_or(hyper::StatusCode::INTERNAL_SERVER_ERROR);
    let h = res.headers_mut();
    h.insert(CONTENT_TYPE, HeaderValue::from_static(r.content_type));
    h.insert(CACHE_CONTROL, HeaderValue::from_static(r.cache_control));
    h.insert(
        "x-content-type-options",
        HeaderValue::from_static("nosniff"),
    );
    h.insert("x-frame-options", HeaderValue::from_static("DENY"));
    h.insert(
        "content-security-policy",
        HeaderValue::from_static("frame-ancestors 'none'"),
    );
    h.insert("referrer-policy", HeaderValue::from_static("same-origin"));
    if r.set_cookie
        && let Ok(v) = HeaderValue::from_str(&ui.session.set_cookie())
    {
        h.insert(SET_COOKIE, v);
    }
    res
}

async fn handle(state: Arc<State>, req: Request<Incoming>) -> Result<Response<Body>, Infallible> {
    // Anti DNS rebinding (#883): antes que cualquier ruta, `/api/*` incluidas las lecturas y los
    // SSE. Un `Host` que no es localhost, una IP ni un dominio permitido no lee nada.
    if host_rejected(&state.hosts, header(&req, "host")) {
        let mut res =
            Response::new(Full::new(Bytes::from_static(HOST_REJECTED.as_bytes())).boxed());
        *res.status_mut() = hyper::StatusCode::FORBIDDEN;
        no_store(&mut res, "text/plain; charset=utf-8");
        return Ok(res);
    }
    if let Some(ui) = &state.ui
        && is_ui_path(req.uri().path())
    {
        return Ok(ui_response(ui, &req));
    }
    // Sesión (#960): toda la API salvo el ingreso, la salud y el webhook de TradingView. Va antes
    // que cualquier otra ruta, los SSE incluidos.
    if !is_exempt(req.uri().path())
        && let Some(refused) =
            auth_gate(&state.auth, header(&req, "cookie"), chrono::Utc::now()).await
    {
        return Ok(reply_response(refused));
    }
    if req.uri().path() == HEALTH {
        return Ok(reply_response(respond_health(req.method().as_str())));
    }
    if is_auth_route(req.uri().path()) {
        return Ok(auth_response(&state, req).await);
    }
    if is_ibkr_live_route(req.uri().path()) {
        // Vela en formación (#558): SSE, un mensaje por segundo como mucho.
        let mut res = match respond_ibkr_live(
            &state.live_hub,
            req.method().as_str(),
            req.uri().query(),
            state.ibkr_cfg.live_max_clients,
            state.ibkr_cfg.live_heartbeat,
        ) {
            LiveReply::Stream(body) => {
                let mut res = Response::new(body.boxed());
                no_store(&mut res, "text/event-stream");
                res
            }
            LiveReply::Error { status, body } => {
                let mut res = Response::new(Full::new(Bytes::from(body)).boxed());
                *res.status_mut() = hyper::StatusCode::from_u16(status)
                    .unwrap_or(hyper::StatusCode::INTERNAL_SERVER_ERROR);
                no_store(&mut res, "text/plain; charset=utf-8");
                res
            }
        };
        res.headers_mut().insert(
            "x-accel-buffering",
            hyper::header::HeaderValue::from_static("no"),
        );
        return Ok(res);
    }
    if is_copilot_route(req.uri().path()) {
        return Ok(copilot_response(&state, req).await);
    }
    if is_backtest_sweep_route(req.uri().path()) {
        return Ok(backtest_sweep_response(&state, req).await);
    }
    if lab_events_job(req.uri().path()).is_some() {
        // Progreso de un trabajo del laboratorio (#776): SSE hasta su final.
        let reply = respond_lab_events(
            &state.lab_store,
            &state.lab,
            &state.lab_clients,
            req.method().as_str(),
            req.uri().path(),
            header(&req, "last-event-id"),
        )
        .await;
        let mut res = match reply {
            LabEventsReply::Stream(body) => {
                let mut res = Response::new(body.boxed());
                no_store(&mut res, "text/event-stream");
                res
            }
            LabEventsReply::Error { status, body } => {
                let mut res = Response::new(Full::new(Bytes::from(body)).boxed());
                *res.status_mut() = hyper::StatusCode::from_u16(status)
                    .unwrap_or(hyper::StatusCode::INTERNAL_SERVER_ERROR);
                no_store(&mut res, "text/plain; charset=utf-8");
                res
            }
        };
        res.headers_mut().insert(
            "x-accel-buffering",
            hyper::header::HeaderValue::from_static("no"),
        );
        return Ok(res);
    }
    let reply = if is_lab_route(req.uri().path()) {
        lab_reply(&state, req).await
    } else if is_backtest_replay_route(req.uri().path()) {
        backtest_replay_reply(&state, req).await
    } else if req.uri().path() == COSTS {
        respond_costs(
            state.paper.as_ref(),
            &state.paper_cfg,
            req.method().as_str(),
            req.uri().query(),
            chrono::Utc::now(),
        )
        .await
    } else if is_tradingview_route(req.uri().path()) {
        tradingview_reply(&state, req).await
    } else if is_paper_route(req.uri().path()) {
        paper_reply(&state, req).await
    } else if is_replay_route(req.uri().path()) {
        replay_reply(&state, req).await
    } else if is_crisis_route(req.uri().path()) {
        crisis_reply(&state, req).await
    } else if is_whatif_route(req.uri().path()) {
        whatif_reply(&state, req).await
    } else if cfds_gateway::absorption::is_absorption_route(req.uri().path()) {
        let store = cfds_gateway::absorption::PgAbsorption {
            store: &state.source.store,
            sources: &state.source.sources,
        };
        cfds_gateway::absorption::respond_absorption(
            &store,
            &state.absorption_cfg,
            &state.calendar,
            req.method().as_str(),
            req.uri().query(),
            chrono::Utc::now(),
        )
        .await
    } else if cfds_gateway::bruni_lens::is_bruni_lens_route(req.uri().path()) {
        let lens = cfds_gateway::bruni_lens::PgLens {
            store: &state.source.store,
            sources: &state.source.sources,
            feeds: &state.lens_feeds,
            calendar: &state.calendar,
        };
        cfds_gateway::bruni_lens::respond_bruni_lens(
            &lens,
            &state.lens_cfg,
            &state.calendar,
            req.method().as_str(),
            req.uri().query(),
            chrono::Utc::now(),
        )
        .await
    } else if let Some(kind) = academy_widgets::route(req.uri().path()) {
        academy_widget_reply(&state, kind, req).await
    } else if is_academy_route(req.uri().path()) {
        academy_reply(&state, req).await
    } else if is_status_route(req.uri().path()) {
        let scrub = |t: &str| state.log.scrub(t);
        let deps = StatusDeps {
            feed: &state.feed,
            events: Some(&state.source.store),
            events_limit: state.ops_events_limit,
            group_scan: state.ops_group_scan,
            daily_loss_limit_pct: state.daily_loss_limit_pct,
            scrub: &scrub,
        };
        respond_status(
            state.paper.as_ref(),
            &deps,
            req.method().as_str(),
            req.uri().path(),
            req.uri().query(),
            chrono::Utc::now(),
        )
        .await
    } else if is_fund_route(req.uri().path()) {
        respond_fund(
            &state.fund,
            &state.fund_cfg,
            req.method().as_str(),
            req.uri().path(),
        )
        .await
    } else if is_learning_route(req.uri().path()) {
        // Fases 8 y 8b (#331): comparaciones, el último informe y el estado de sus propuestas.
        respond_learning(
            &state.walk_forward,
            &state.learning,
            req.method().as_str(),
            req.uri().path(),
            chrono::Utc::now(),
        )
        .await
    } else if is_notes_route(req.uri().path()) {
        // Notas del Diario (#923): GET y POST (con token anti-CSRF).
        notes_reply(&state, req).await
    } else if is_journal_route(req.uri().path()) {
        // Diario de paper para la vista Diario (#615): solo lectura.
        respond_journal(
            &state.walk_forward,
            req.method().as_str(),
            req.uri().path(),
            req.uri().query(),
        )
        .await
    } else if is_ml_route(req.uri().path()) {
        // Experimentos de ML (#426): solo lectura, el modelo es informativo.
        respond_ml(
            &state.walk_forward,
            req.method().as_str(),
            req.uri().path(),
            req.uri().query(),
        )
        .await
    } else if is_walk_forward_route(req.uri().path()) {
        respond_walk_forward(
            &state.walk_forward,
            req.method().as_str(),
            req.uri().path(),
            req.uri().query(),
        )
        .await
    } else if is_emotions_route(req.uri().path()) {
        respond_emotions(
            &state.source.store,
            req.method().as_str(),
            req.uri().path(),
            req.uri().query(),
            chrono::Utc::now(),
        )
        .await
    } else if is_ibkr_route(req.uri().path()) {
        respond_ibkr(
            &state.source.store,
            &state.ibkr_cfg,
            req.method().as_str(),
            req.uri().path(),
            req.uri().query(),
            chrono::Utc::now(),
        )
        .await
    } else if is_news_route(req.uri().path()) {
        respond_news(
            &state.source.store,
            &state.news_cfg,
            req.method().as_str(),
            req.uri().path(),
            req.uri().query(),
            chrono::Utc::now(),
        )
        .await
    } else if is_chart_events_route(req.uri().path()) {
        respond_chart_events(
            &state.source,
            &state.chart_events_cfg,
            &state.catalog,
            req.method().as_str(),
            req.uri().path(),
            req.uri().query(),
            chrono::Utc::now(),
        )
        .await
    } else if is_context_route(req.uri().path()) {
        respond_context(
            &state.source.store,
            &state.context_cfg,
            req.method().as_str(),
            req.uri().path(),
            req.uri().query(),
            chrono::Utc::now(),
        )
        .await
    } else if is_analytics_route(req.uri().path()) {
        respond_analytics(
            &state.source.store,
            &state.analytics_cfg,
            &state.analytics_cache,
            req.method().as_str(),
            req.uri().path(),
            chrono::Utc::now(),
        )
        .await
    } else if is_energy_route(req.uri().path()) {
        respond_energy(
            &state.source.store,
            &state.energy_cfg,
            req.method().as_str(),
            req.uri().path(),
            chrono::Utc::now(),
        )
        .await
    } else if is_tension_route(req.uri().path()) {
        respond_tension(
            &state.source.store,
            &state.tension_cfg,
            &state.chokepoints_cfg.chokepoints,
            &state.tension_cache,
            req.method().as_str(),
            req.uri().path(),
            chrono::Utc::now(),
        )
        .await
    } else if is_chokepoints_route(req.uri().path()) {
        respond_chokepoints(
            &state.source.store,
            &state.chokepoints_cfg,
            req.method().as_str(),
            req.uri().path(),
            chrono::Utc::now(),
        )
        .await
    } else if is_composite_route(req.uri().path()) {
        respond_composite(
            &state.source.store,
            &state.alerts_deps,
            &state.alerts_cache,
            req.method().as_str(),
            req.uri().path(),
            chrono::Utc::now(),
        )
        .await
    } else if is_dark_fleet_route(req.uri().path()) {
        respond_dark_fleet(
            &state.source.store,
            &state.dark_fleet_cfg,
            state.tankers_cfg.max_age_minutes,
            &state.dark_fleet_cache,
            req.method().as_str(),
            req.uri().path(),
            chrono::Utc::now(),
        )
        .await
    } else if is_ais_route(req.uri().path()) {
        respond_ais(
            &state.source.store,
            &state.ais_cfg,
            &state.ais_geo,
            &state.chokepoints_cfg.chokepoints,
            req.method().as_str(),
            req.uri().path(),
            req.uri().query(),
            chrono::Utc::now(),
        )
        .await
    } else if is_degree_days_route(req.uri().path()) {
        respond_degree_days(
            &state.source.store,
            &state.degree_days_cfg,
            req.method().as_str(),
            req.uri().path(),
            chrono::Utc::now(),
        )
        .await
    } else if is_brief_route(req.uri().path()) {
        respond_brief(
            &state.source.store,
            req.method().as_str(),
            req.uri().query(),
            chrono::Utc::now(),
        )
        .await
    } else if is_prediction_markets_route(req.uri().path()) {
        respond_prediction_markets(
            &state.source.store,
            &state.prediction_markets_cfg,
            req.method().as_str(),
            req.uri().path(),
            chrono::Utc::now(),
        )
        .await
    } else if is_gex_route(req.uri().path()) {
        respond_gex(
            &state.source.store,
            &state.gex_cfg,
            req.method().as_str(),
            req.uri().path(),
            chrono::Utc::now(),
        )
        .await
    } else if is_tankers_route(req.uri().path()) {
        respond_tankers(
            &state.source.store,
            &state.tankers_cfg,
            req.method().as_str(),
            req.uri().path(),
            chrono::Utc::now(),
        )
        .await
    } else if is_vessels_route(req.uri().path()) {
        respond_vessels(
            &state.source.store,
            &state.vessels_cfg,
            req.method().as_str(),
            req.uri().path(),
            chrono::Utc::now(),
        )
        .await
    } else {
        liquidity_reply(&state, &req).await
    };
    let mut res = Response::new(Full::new(Bytes::from(reply.body)).boxed());
    *res.status_mut() = hyper::StatusCode::from_u16(reply.status)
        .unwrap_or(hyper::StatusCode::INTERNAL_SERVER_ERROR);
    no_store(&mut res, reply.content_type);
    Ok(res)
}

async fn liquidity_reply(state: &State, req: &Request<Incoming>) -> Reply {
    let uri = req.uri();
    respond(
        &state.source,
        &state.source.config,
        &state.source.sources,
        &state.catalog,
        req.method().as_str(),
        uri.path(),
        uri.query(),
        chrono::Utc::now(),
    )
    .await
}

/// Espera SIGTERM (o Ctrl-C).
async fn shutdown_signal() {
    let term = async {
        match tokio::signal::unix::signal(tokio::signal::unix::SignalKind::terminate()) {
            Ok(mut s) => {
                s.recv().await;
            }
            Err(_) => std::future::pending::<()>().await,
        }
    };
    tokio::select! {
        () = term => {}
        _ = tokio::signal::ctrl_c() => {}
    }
}

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    // Toda la configuración se valida al arrancar (CLAUDE.md §5b).
    let cfg = GatewayConfig::from_toml(GATEWAY)?;
    let catalog = Catalog::from_toml(CATALOG)?;
    let stats = StatsConfig::from_toml(LIQUIDITY)?;
    let paper_cfg = PaperConfig::from_toml(GATEWAY)?;
    let ibkr_cfg = IbkrViewConfig::from_toml(GATEWAY, TERMINAL, IBKR)?;
    let ibkr_conn = IbkrConfig::from_toml(IBKR)?;
    if ibkr_cfg.live && ibkr_conn.live.is_none() {
        return Err(
            "[ibkr] live = true en config/gateway.toml pero config/ibkr.toml no tiene [live]"
                .into(),
        );
    }
    let alert_cfg = AlertConfig::from_toml(ALERTS)?;
    let runner_cfg = RunnerConfig::from_toml(RUNNER)?;
    // Si el runner está prendido, toda su config se valida antes de abrir nada.
    let runner = if runner_cfg.enabled {
        Some(RunnerDeps::from_repo_config(&catalog, &config_dir())?)
    } else {
        None
    };
    let risk = RiskConfig::from_toml(RISK)?;
    let academy_cfg = AcademyConfig::from_toml(ACADEMY)?;
    let lesson_docs = LessonDocs::load(&academy_cfg, &repo_root())?;
    let academy_routes = AcademyRoutes::from_toml(GATEWAY)?;
    let academy_data =
        AcademyDataDeps::from_config(RESEARCH, INDICATORS, REGISTRO, RONDA2_EUR, P5_SERIE)?;
    let ui_cfg = UiConfig::from_toml(GATEWAY)?;
    let crisis_deps = CrisisDeps {
        cfg: CrisisConfig::from_toml(CRISIS_EXAMS)?,
        split: cfds_market_data::SplitConfig::from_toml(DATA_SPLIT)?,
        max_sessions: academy_cfg.replay.max_sessions,
        max_body_bytes: academy_routes.max_body_bytes,
    };
    let replay_deps = ReplayDeps::from_config(
        &academy_cfg,
        &catalog,
        &risk,
        &BacktestConfig::from_toml(BACKTEST)?,
        DATA_SPLIT,
        PATTERNS,
    )?
    .with_session_flow(
        &academy_cfg,
        SESSION_FLOW,
        &cfds_market_data::ExchangeCalendar::load(&config_dir(), catalog.exchange_map())?,
    )?
    .with_vwap(VWAP)?
    .with_bruni(
        &academy_cfg,
        RESEARCH,
        &cfds_market_data::CandleSources::from_toml(SOURCES)?,
        &cfds_market_data::ExchangeCalendar::load(&config_dir(), catalog.exchange_map())?,
    )?;
    // Logs sin secretos: el token local y la base se registran antes del primer log. Las líneas
    // ya redactadas del broker y de las alertas quedan además en memoria para la UI (#314) y se
    // guardan en `ops_events` en segundo plano (#337): la cola existe desde ya y la tarea que la
    // vacía arranca cuando hay base. El broker nunca espera a la base.
    let status_cfg = StatusConfig::from_toml(GATEWAY)?;
    let feed = Feed::new(status_cfg);
    let (sink, events_rx) = persistence(status_cfg.persist_queue);
    feed.attach(sink);
    let log = Arc::new(Logger::new(Box::new(FeedWriter::new(
        feed.clone(),
        Box::new(std::io::stderr()),
    ))));
    let database_url = std::env::var("DATABASE_URL")?;
    log.register_secret(&database_url);
    if let Some(pass) = url_password(&database_url) {
        log.register_secret(pass);
    }
    // Redis de los streams de progreso del laboratorio (#776); sin él, el SSE lee PostgreSQL.
    let redis_url = std::env::var("REDIS_URL").ok();
    if let Some(u) = &redis_url {
        log.register_secret(u);
        if let Some(pass) = url_password(u) {
            log.register_secret(pass);
        }
    }
    let token = std::env::var(&paper_cfg.token_env)
        .ok()
        .filter(|t| t.len() >= 16);
    if let Some(t) = &token {
        log.register_secret(t);
    }
    // Webhook de TradingView (#944): el secreto nunca va al log; sin él, apagado.
    let tv_cfg = TradingViewConfig::from_toml(GATEWAY)?;
    let tv_secret = tv_cfg.secret(std::env::var(&tv_cfg.secret_env).ok());
    if let Ok(v) = std::env::var(&tv_cfg.secret_env) {
        log.register_secret(&v);
    }
    if let Err(why) = &tv_secret {
        eprintln!("gateway: {why} ({})", tv_cfg.secret_env);
    }
    let tv_limiter = RateLimiter::new(tv_cfg.rate_per_minute);
    let copilot_cfg = CopilotConfig::from_toml(GATEWAY)?;
    let copilot_limiter = RateLimiter::new(copilot_cfg.rate_per_minute);
    // Ingreso (#960): la clave que cifra el secreto TOTP nunca va al log; sin ella, el ingreso y
    // el alta quedan apagados (503) y las sesiones que existen siguen valiendo.
    let auth_cfg = AuthConfig::from_toml(AUTH)?;
    let auth_key = std::env::var(&auth_cfg.key_env).ok();
    if let Some(k) = &auth_key {
        log.register_secret(k);
    }
    let auth_limiter = RateLimiter::new(auth_cfg.rate_per_minute);
    let telegram = TelegramSink::from_env(
        &alert_cfg,
        ReqwestPost::new(alert_cfg.telegram_timeout)?,
        |name| std::env::var(name).ok(),
    );
    let alerts = Alerter::new(alert_cfg, log.clone(), telegram);
    log.log(
        Level::Info,
        "gateway",
        "alerts",
        json!({ "telegram": alerts.telegram_enabled() }),
    );
    let ops = Arc::new(Ops {
        log: log.clone(),
        alerts,
    });
    // La sesión de PostgreSQL se abre en solo lectura: aunque hubiera un error, no puede escribir.
    let store = match PgStore::connect(&read_only_url(&database_url)).await {
        Ok(s) => s,
        Err(e) => {
            ops.alerts
                .raise(
                    AlertKind::Disconnect,
                    &format!("sin base al arrancar: {e}"),
                    chrono::Utc::now(),
                )
                .await;
            return Err(log.scrub(&e.to_string()).into());
        }
    };
    {
        // Si la base no responde, avisa con la alerta de desconexión de siempre (con su intervalo
        // mínimo) y reintenta; el feed en memoria sigue.
        let ops = ops.clone();
        tokio::spawn(run_persister(
            events_rx,
            Arc::new(store.clone()),
            status_cfg.persist_queue,
            status_cfg.retry,
            move |msg: String| {
                let ops = ops.clone();
                async move {
                    ops.alerts
                        .raise(AlertKind::Disconnect, &msg, chrono::Utc::now())
                        .await;
                }
            },
        ));
    }
    let backtest = BacktestConfig::from_toml(BACKTEST)?;
    // Con la sesión de cada instrumento: el cierre de fin de semana de la spec §8 (#334).
    let calendar = cfds_market_data::ExchangeCalendar::load(&config_dir(), catalog.exchange_map())?;
    let broker_cfg = BrokerConfig::from_toml(
        BROKER,
        risk.clone(),
        backtest.costs,
        backtest.exits,
        backtest.day_tz,
    )?
    .with_calendar(&calendar, catalog.instruments.keys())?;
    let paper = match PgPaper::start(
        store.clone(),
        &catalog,
        broker_cfg,
        &paper_cfg,
        ops.clone(),
        chrono::Utc::now(),
    )
    .await
    {
        Ok((p, skipped)) => {
            for s in skipped {
                log.log(
                    Level::Warn,
                    "gateway",
                    "instrument_skipped",
                    json!({ "detail": s }),
                );
            }
            Some(p)
        }
        Err(e) => {
            // Las rutas /api/v1/paper responden 503.
            ops.alerts
                .raise(
                    AlertKind::Disconnect,
                    &format!("el broker simulado no arrancó: {e}"),
                    chrono::Utc::now(),
                )
                .await;
            None
        }
    };
    if token.is_none() {
        log.log(
            Level::Warn,
            "gateway",
            "writes_disabled",
            json!({ "missing_env": paper_cfg.token_env }),
        );
    }
    // Vela en formación (#558): la conexión de streaming solo con [ibkr] live = true. Si IB Gateway
    // está cerrado, el gateway sigue y la ruta informa "disconnected" (reintenta solo).
    let live_hub = {
        let (instruments, timeframes) = ibkr_conn
            .live
            .as_ref()
            .map(|l| (l.instruments.clone(), l.timeframes.clone()))
            .unwrap_or_default();
        let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel();
        let status = if ibkr_cfg.live {
            FeedStatus::Connecting
        } else {
            FeedStatus::Disabled
        };
        let hub = Arc::new(LiveHub::new(
            &ibkr_cfg.source,
            instruments,
            timeframes,
            status,
            Some(tx),
        ));
        let (log, ops) = (log.clone(), ops.clone());
        tokio::spawn(async move {
            while let Some(ev) = rx.recv().await {
                match ev {
                    HubEvent::Status(s) => log.log(
                        if s.reason().is_some() {
                            Level::Warn
                        } else {
                            Level::Info
                        },
                        "ibkr_live",
                        s.as_str(),
                        json!({ "reason": s.reason() }),
                    ),
                    HubEvent::Trip(t) => {
                        ops.alerts
                            .raise(
                                t.kind,
                                &format!("IBKR vela en formación: {}", t.reason),
                                t.at,
                            )
                            .await;
                    }
                }
            }
        });
        if ibkr_cfg.live {
            tokio::spawn(cfds_ibkr::live_feed::run(
                ibkr_conn,
                |k| std::env::var(k).ok(),
                hub.clone(),
            ));
        }
        hub
    };
    let sources = CandleSources::from_toml(SOURCES)?;
    let lab = LabDeps::from_config(
        GATEWAY,
        LAB,
        &risk,
        &sources,
        DATA_SPLIT,
        redis_url,
        &catalog,
        backtest.costs,
        PROPSIM,
    )?;
    let backtest_replay = BacktestReplayDeps::from_config(
        &ReplayConfigTexts {
            gateway: GATEWAY,
            data_validation: DATA_VALIDATION,
            trading_window: TRADING_WINDOW,
            patterns: PATTERNS,
            liquidity: LIQUIDITY,
            indicators: INDICATORS,
            strategy: STRATEGY,
        },
        &config_dir(),
        &catalog,
        &sources,
        &risk,
        &backtest,
        &lab.catalog,
        &lab.split_cfg,
        lab.load_from,
    )?;
    let lab_store = PgLabStore {
        lab: cfds_journal::lab::PgLab::new(store.pool().clone()),
        store: store.clone(),
        futures_source: sources.futures_source.clone(),
    };
    let fund_cfg = FundConfig::from_toml(FUND)?;
    let fund = PgFund::new(store.pool().clone());
    // La UI compilada (#878). Sin build (modo dev), solo /api, como siempre.
    let ui = if ui_cfg.serve {
        let dir = ui_cfg.dist_dir(&repo_root());
        match UiFiles::load(&dir, ui_cfg.max_bytes) {
            Ok(files) => {
                log.log(
                    Level::Info,
                    "gateway",
                    "ui_served",
                    json!({ "dist": ui_cfg.dist.display().to_string(), "files": files.len(), "bytes": files.total_bytes() }),
                );
                Some(ServedUi {
                    cfg: ui_cfg.clone(),
                    files,
                    session: UiSession::random()?,
                })
            }
            Err(reason) => {
                log.log(
                    Level::Warn,
                    "gateway",
                    "ui_not_served",
                    json!({ "reason": reason }),
                );
                None
            }
        }
    } else {
        None
    };
    let auth = Auth::new(
        PgAuthStore::new(store.pool().clone()),
        auth_cfg,
        auth_key.as_deref(),
    );
    if let Some(why) = auth.key_problem() {
        log.log(
            Level::Warn,
            "gateway",
            "auth",
            json!({ "login": "apagado", "why": why, "env": auth.cfg.key_env }),
        );
    }
    let state = Arc::new(State {
        lens_cfg: cfds_gateway::bruni_lens::LensConfig::from_toml(GATEWAY, RESEARCH)?,
        lens_feeds: cfds_market_data::FuturesFeeds::from_toml(DATABENTO)?,
        absorption_cfg: cfds_gateway::absorption::AbsorptionViewConfig::from_toml(
            GATEWAY,
            LIQUIDITY,
            PATTERNS,
            SESSION_FLOW,
        )?,
        calendar,
        auth,
        auth_limiter,
        tv_cfg,
        tv_secret,
        tv_limiter,
        copilot_cfg,
        copilot_limiter,
        feed,
        ops_events_limit: status_cfg.events_limit,
        ops_group_scan: status_cfg.group_scan,
        daily_loss_limit_pct: risk.max_daily_loss_pct,
        log: log.clone(),
        walk_forward: cfds_journal::pg::PgJournal::new(store.pool().clone()),
        learning: PgLearning {
            journal: cfds_journal::pg::PgJournal::new(store.pool().clone()),
            rules: VoteRules::from_toml(VOTES)?,
        },
        fund,
        fund_cfg,
        paper,
        paper_cfg,
        token,
        context_cfg: ContextConfig::from_toml(GATEWAY)?,
        energy_cfg: EnergyConfig::from_toml(GATEWAY, EIA)?,
        analytics_cfg: AnalyticsConfig::from_toml(ANALYTICS, EIA, CALENDAR_SURPRISE)?,
        analytics_cache: AnalyticsCache::default(),
        chokepoints_cfg: ChokepointsConfig::from_toml(GATEWAY, CHOKEPOINTS)?,
        tension_cfg: TensionConfig::from_toml(ANALYTICS).map_err(|e| e.to_string())?,
        tension_cache: TensionCache::default(),
        dark_fleet_cfg: DarkFleetConfig::from_toml(ANALYTICS).map_err(|e| e.to_string())?,
        dark_fleet_cache: DarkFleetCache::default(),
        alerts_deps: AlertsDeps {
            cfg: AlertsConfig::from_toml(COMPOSITE_ALERTS).map_err(|e| e.to_string())?,
            tension: TensionConfig::from_toml(ANALYTICS).map_err(|e| e.to_string())?,
            chokepoints: ChokepointsConfig::from_toml(GATEWAY, CHOKEPOINTS)?.chokepoints,
            surprise: cfds_market_data::surprise::SurpriseConfig::from_toml(CALENDAR_SURPRISE)
                .map_err(|e| e.to_string())?,
        },
        alerts_cache: AlertsCache::default(),
        vessels_cfg: VesselsConfig::from_toml(GATEWAY)?,
        ais_cfg: AisConfig::from_toml(GATEWAY)?,
        ais_geo: Geo::from_toml(PORTS, SEA_LANES)?,
        tankers_cfg: TankersConfig::from_toml(GATEWAY)?,
        gex_cfg: GexConfig::from_toml(GATEWAY)?,
        degree_days_cfg: DegreeDaysConfig::from_toml(GATEWAY)?,
        prediction_markets_cfg: PredictionMarketsConfig::from_toml(GATEWAY)?,
        news_cfg: NewsConfig::from_toml(GATEWAY)?,
        chart_events_cfg: ChartEventsConfig::from_toml(GATEWAY, CALENDAR_SURPRISE)?,
        ibkr_cfg,
        live_hub,
        academy: PgAcademy::new(store.pool().clone()),
        academy_cfg,
        lesson_docs,
        academy_routes,
        academy_data,
        replay_sessions: ReplaySessions::default(),
        replay_deps,
        crisis_sessions: CrisisSessions::default(),
        crisis_deps,
        lab,
        lab_store,
        lab_clients: Arc::default(),
        backtest_replay: Arc::new(backtest_replay),
        backtest_sweep: Arc::new(SweepDeps::from_config(
            BACKTEST_SWEEP,
            STRATEGY,
            BACKTEST,
            RESEARCH,
        )?),
        ui,
        hosts: ui_cfg,
        source: PgSource {
            store,
            config: cfg.clone(),
            reaction_bars: stats.reaction_bars,
            sources,
            analysis: Some(ViewAnalysis::from_toml(ANALYSIS, PATTERNS, INDICATORS)?),
            cache: Default::default(),
            vwap: Some(cfds_gateway::vwap::ViewVwap {
                config: cfds_indicators::VwapConfig::from_toml(VWAP)?,
                calendar: cfds_market_data::ExchangeCalendar::load(
                    &config_dir(),
                    catalog.exchange_map(),
                )?,
            }),
        },
        catalog: catalog
            .instruments
            .values()
            .map(|s| s.instrument.clone())
            .collect(),
    });
    // La probabilidad mostrada de las propuestas de paper (§13, #333), si está configurada.
    let runner = match runner {
        Some(mut deps) => {
            let journal = cfds_journal::pg::PgJournal::new(state.source.store.pool().clone());
            match deps.load_probability(&journal).await {
                Ok(()) => Some(deps),
                Err(e) => {
                    log.log(
                        Level::Error,
                        "runner",
                        "not_started",
                        json!({ "reason": format!("probabilidad mostrada: {e}") }),
                    );
                    None
                }
            }
        }
        None => None,
    };
    match (runner, &state.paper) {
        (Some(deps), Some(_)) => {
            log.log(
                Level::Info,
                "runner",
                "started",
                json!({ "poll_secs": runner_cfg.poll.as_secs(), "mode": "paper" }),
            );
            let state = state.clone();
            tokio::spawn(async move {
                let mut tick = tokio::time::interval(runner_cfg.poll);
                tick.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
                loop {
                    tick.tick().await;
                    let Some(paper) = &state.paper else { break };
                    // Los errores ya quedan en el log y en las alertas; se reintenta en el
                    // próximo tick.
                    let _ = paper.run_once(&deps, chrono::Utc::now()).await;
                }
            });
        }
        (Some(_), None) => log.log(
            Level::Error,
            "runner",
            "not_started",
            json!({ "reason": "el broker simulado no arrancó" }),
        ),
        (None, _) => {}
    }
    // Alertas compuestas (#1121): solo avisos, cada `every_minutes`. Un error queda en el log y se
    // reintenta en el próximo tick.
    {
        let state = state.clone();
        let log = log.clone();
        let every =
            std::time::Duration::from_secs(u64::from(state.alerts_deps.cfg.every_minutes) * 60);
        tokio::spawn(async move {
            let mut tick = tokio::time::interval(every);
            tick.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
            loop {
                tick.tick().await;
                match run_composite(&state.source.store, &state.alerts_deps, chrono::Utc::now())
                    .await
                {
                    Ok(fired) if !fired.is_empty() => log.log(
                        Level::Info,
                        "composite_alerts",
                        "fired",
                        json!({ "rules": fired }),
                    ),
                    Ok(_) => {}
                    Err(e) => log.log(
                        Level::Warn,
                        "composite_alerts",
                        "evaluation_failed",
                        json!({ "error": e }),
                    ),
                }
            }
        });
    }
    let listener = TcpListener::bind(cfg.bind).await?;
    log.log(
        Level::Info,
        "gateway",
        "listening",
        json!({ "bind": cfg.bind.to_string(), "mode": "paper" }),
    );
    let stop = shutdown_signal();
    tokio::pin!(stop);
    loop {
        let (stream, _) = tokio::select! {
            accepted = listener.accept() => match accepted {
                Ok(a) => a,
                Err(e) => {
                    ops.alerts
                        .raise(
                            AlertKind::Disconnect,
                            &format!("el gateway no acepta conexiones: {e}"),
                            chrono::Utc::now(),
                        )
                        .await;
                    continue;
                }
            },
            () = &mut stop => break,
        };
        let state = state.clone();
        let log = log.clone();
        tokio::spawn(async move {
            let service = service_fn(move |req| handle(state.clone(), req));
            if let Err(e) = hyper::server::conn::http1::Builder::new()
                .serve_connection(TokioIo::new(stream), service)
                .await
            {
                // Que el cliente cierre (recarga, cambio de vista, fin de un SSE) es lo
                // esperable: `info`, fuera del feed y de la base (#576).
                let (level, event) = connection_end(&e);
                log.log(level, "gateway", event, json!({ "error": e.to_string() }));
            }
        });
    }
    // Parada segura: sin órdenes nuevas, registro guardado y verificado.
    log.log(Level::Info, "gateway", "shutdown_requested", json!({}));
    if let Some(paper) = &state.paper {
        let flush = paper.shutdown(chrono::Utc::now()).await?;
        if !flush.is_clean() {
            return Err(format!("{} órdenes sin guardar al apagar", flush.orphans.len()).into());
        }
    }
    Ok(())
}
