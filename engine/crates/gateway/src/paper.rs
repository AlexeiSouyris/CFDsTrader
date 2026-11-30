//! Rutas del broker simulado y de las corridas guardadas (fase 7 y 10, #278 y #275).
//!
//! | Ruta | Contrato |
//! |---|---|
//! | `POST /api/v1/paper/preview` | `order.v1` → `ticket_verdict.v1` (sin efectos) |
//! | `GET /api/v1/paper/costs?…` | `ticket_costs.v1` (costos previstos, sin efectos, #922; `at` con el tipo de un día pasado, #925) |
//! | `POST /api/v1/paper/orders` | `order.v1` → `order_report.v1` (idempotente, se guarda) |
//! | `GET /api/v1/paper/positions` | `position.v1[]` |
//! | `GET /api/v1/paper/account` | `paper_account.v1` |
//! | `POST /api/v1/paper/kill-switch` | `kill_switch_request.v1` → `paper_account.v1` (solo activa; 409 si ya estaba, #869) |
//! | `GET /api/v1/backtest_runs` | `backtest_run.v1[]` (las más nuevas primero) |
//! | `GET /api/v1/backtest_runs/{run_id}` | `backtest_run_detail.v1` (corrida, curva y operaciones, #299) |
//!
//! Seguridad (además de escuchar solo en 127.0.0.1):
//! - **Solo paper:** `order.v1` solo admite `mode = paper`, el broker real no existe y la tabla
//!   del registro rechaza cualquier otra cosa.
//! - **Anti-CSRF:** los `POST` exigen la cabecera `x-cfds-token` igual al token local (variable
//!   de entorno de `[paper] token_env`) y `content-type: application/json`. Sin token
//!   configurado, la escritura queda **apagada**. Otra web abierta en el navegador no puede mandar
//!   esa cabecera sin un preflight de CORS, que el gateway no contesta, ni conoce el token.
//! - **Tamaño:** body de hasta `[paper] max_body_bytes`.
//! - **Hora de la orden:** `created_at` tiene que estar a menos de `[paper] max_order_age_secs`
//!   de la hora del gateway (nunca en el futuro): nadie elige a qué precio viejo entra.
//!   Como es de ahora, su vela del fill todavía no llegó: si el riesgo la aceptaría, la respuesta
//!   es `pending` y el broker la decide cuando llega esa vela (en la próxima operación, con
//!   `settle_and_record`), igual que la reconstrucción (#471). La pendiente queda guardada
//!   (#479): un reinicio antes de esa vela la retoma al arrancar y la decide igual.
//! - **Arranque y parada (fase 9, #297):** `POST /api/v1/paper/orders` responde 503 mientras la
//!   reconciliación al arrancar no pasó limpia o el gateway se está apagando (ver [`crate::ops`]).

use std::collections::BTreeMap;
use std::future::Future;
use std::sync::Arc;

use cfds_backtest::{AccountFx, DailyRates, FundingRates, FxRates, market_terms_from_catalog};
use cfds_broker::{
    Broker, BrokerConfig, CostEstimateError, Flush, FundingSetup, MarketSetup, PaperBroker,
    ReconcileSchedule, flush_journal, kill_switch_marks, kill_switch_stored_active,
    reconcile_periodically, restore_from_checkpoint, restore_pending_from_store,
    restore_with_kill_switch, save_kill_switch, settle_and_record, stored_checkpoints,
    submit_and_record,
};
use cfds_core::{
    InstrumentId, Order, OrderReport, OrderSide, PaperAccount, Position, TicketCosts,
    TicketVerdict, Timeframe,
};
use cfds_journal::pg::PgJournal;
use cfds_journal::{BacktestRun, RunDetail};
use cfds_market_data::Catalog;
use cfds_obs::{AlertKind, Alerter, Level, Logger, ReqwestPost};
use cfds_storage::PgStore;
use chrono::{DateTime, NaiveDate, TimeDelta, Utc};
use rust_decimal::Decimal;
use serde::Deserialize;
use serde_json::json;
use tokio::sync::Mutex;

use crate::Reply;
use crate::ops::{Gate, GateState, alert_events, gate_after_reconcile, log_events, report_failure};
use crate::status::{ReconcileKind, ReconcileStatus};

/// `[paper]` de `config/gateway.toml`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PaperConfig {
    /// Variable de entorno con el token local de escritura.
    pub token_env: String,
    pub max_body_bytes: usize,
    pub max_order_age: TimeDelta,
    /// Velas de 15m que el broker carga hacia atrás al arrancar (para el ATR y las salidas).
    pub candles_days: u32,
    pub runs_limit: u32,
    /// Tope de noches de `GET /api/v1/paper/costs` (#922).
    pub costs_max_nights: u32,
}

impl PaperConfig {
    pub fn from_toml(text: &str) -> Result<Self, String> {
        #[derive(Deserialize)]
        struct Raw {
            paper: RawPaper,
        }
        #[derive(Deserialize)]
        #[serde(deny_unknown_fields)]
        struct RawPaper {
            token_env: String,
            max_body_bytes: usize,
            max_order_age_secs: u32,
            candles_days: u32,
            runs_limit: u32,
            costs_max_nights: u32,
        }
        let r = toml::from_str::<Raw>(text)
            .map_err(|e| e.to_string())?
            .paper;
        let ok_env = !r.token_env.is_empty()
            && r.token_env
                .bytes()
                .all(|b| b.is_ascii_uppercase() || b.is_ascii_digit() || b == b'_');
        if !ok_env {
            return Err("paper.token_env: nombre de variable inválido".into());
        }
        if r.max_body_bytes == 0
            || r.max_order_age_secs == 0
            || r.candles_days == 0
            || r.runs_limit == 0
            || r.costs_max_nights == 0
        {
            return Err(
                "paper: max_body_bytes, max_order_age_secs, candles_days, runs_limit y \
                 costs_max_nights > 0"
                    .into(),
            );
        }
        Ok(Self {
            token_env: r.token_env,
            max_body_bytes: r.max_body_bytes,
            max_order_age: TimeDelta::seconds(i64::from(r.max_order_age_secs)),
            candles_days: r.candles_days,
            runs_limit: r.runs_limit,
            costs_max_nights: r.costs_max_nights,
        })
    }
}

/// Lo que las rutas necesitan del broker y del diario. En producción, [`PgPaper`].
pub trait PaperService: Sync {
    fn preview(
        &self,
        order: Order,
        now: DateTime<Utc>,
    ) -> impl Future<Output = Result<TicketVerdict, String>> + Send;
    fn submit(&self, order: Order) -> impl Future<Output = Result<OrderReport, String>> + Send;
    /// Costos previstos de ida y vuelta (#922, `ticket_costs.v1`). Sin efectos.
    fn costs(
        &self,
        q: CostQuery,
        now: DateTime<Utc>,
    ) -> impl Future<Output = Result<Result<TicketCosts, CostEstimateError>, String>> + Send;
    fn positions(
        &self,
        now: DateTime<Utc>,
    ) -> impl Future<Output = Result<Vec<Position>, String>> + Send;
    fn account(
        &self,
        now: DateTime<Utc>,
    ) -> impl Future<Output = Result<PaperAccount, String>> + Send;
    fn runs(&self, limit: u32) -> impl Future<Output = Result<Vec<BacktestRun>, String>> + Send;
    /// El detalle de una corrida guardada, o `None` si no existe (#299). Solo lectura.
    fn run_detail(
        &self,
        run_id: &str,
    ) -> impl Future<Output = Result<Option<RunDetail>, String>> + Send;
    /// Activa el kill switch a mano (#869) con el motivo «Manual: <reason>». `None` si ya estaba
    /// activo (no cambia nada). Nunca lo desactiva (spec §1.2).
    fn activate_kill_switch(
        &self,
        reason: String,
        now: DateTime<Utc>,
    ) -> impl Future<Output = Result<Option<PaperAccount>, String>> + Send;
    /// La etapa del broker (fase 9): solo en `Ready` se aceptan órdenes.
    fn gate(&self) -> GateState {
        GateState::Ready
    }
}

/// Un pedido HTTP ya leído (el body, con el límite de tamaño aplicado).
#[derive(Debug, Clone, Copy)]
pub struct HttpIn<'a> {
    pub method: &'a str,
    pub path: &'a str,
    pub token: Option<&'a str>,
    pub content_type: Option<&'a str>,
    pub body: &'a [u8],
}

/// `GET /api/v1/paper/costs` (#922).
pub const COSTS: &str = "/api/v1/paper/costs";

/// El pedido de `GET /api/v1/paper/costs`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CostQuery {
    pub instrument_id: InstrumentId,
    pub side: OrderSide,
    pub size: Decimal,
    pub nights: u32,
    /// Precio medio supuesto (calculadora); `None` = el último cierre.
    pub price: Option<Decimal>,
    /// Día del tipo de referencia (#925, lección 2.2): el vigente al final de ese día (UTC) en la
    /// misma serie. Solo con `price`; `None` = el de ahora.
    pub at: Option<NaiveDate>,
}

impl CostQuery {
    /// El momento con el que se calcula: el final del día `at` (23:59:59 UTC) o `now`.
    pub fn priced_at(&self, now: DateTime<Utc>) -> DateTime<Utc> {
        self.at
            .and_then(|d| d.and_hms_opt(23, 59, 59))
            .map_or(now, |t| t.and_utc())
    }
}

/// Un decimal positivo del formato de los contratos (`^\d+(\.\d+)?$`, hasta 20 caracteres).
fn positive_decimal(v: &str) -> Option<Decimal> {
    let mut parts = v.splitn(2, '.');
    let digits = |p: &str| !p.is_empty() && p.bytes().all(|b| b.is_ascii_digit());
    let ok = v.len() <= 20 && parts.next().is_some_and(digits) && parts.next().is_none_or(digits);
    ok.then(|| v.parse::<Decimal>().ok())
        .flatten()
        .filter(|d| *d > Decimal::ZERO)
}

/// Lee `instrument_id`, `side`, `size`, `nights`, `price` y `at` (opcionales), cada uno una sola vez y
/// nada más. `Err` con el motivo si el pedido está mal armado.
pub fn parse_cost_query(query: Option<&str>, max_nights: u32) -> Result<CostQuery, String> {
    let mut seen: BTreeMap<&str, &str> = BTreeMap::new();
    for pair in query.unwrap_or("").split('&').filter(|p| !p.is_empty()) {
        let (k, v) = pair.split_once('=').ok_or("parámetro sin valor")?;
        if !matches!(
            k,
            "instrument_id" | "side" | "size" | "nights" | "price" | "at"
        ) {
            return Err(format!("parámetro desconocido: {k}"));
        }
        if seen.insert(k, v).is_some() {
            return Err(format!("parámetro repetido: {k}"));
        }
    }
    let need = |k: &str| seen.get(k).copied().ok_or(format!("falta {k}"));
    let instrument_id = need("instrument_id")?
        .parse::<InstrumentId>()
        .map_err(|_| "instrument_id inválido".to_owned())?;
    let side = match need("side")? {
        "long" => OrderSide::Long,
        "short" => OrderSide::Short,
        _ => return Err("side tiene que ser long o short".into()),
    };
    let size = positive_decimal(need("size")?).ok_or("size tiene que ser un decimal > 0")?;
    let nights_text = need("nights")?;
    let nights = (nights_text.len() <= 4 && nights_text.bytes().all(|b| b.is_ascii_digit()))
        .then(|| nights_text.parse::<u32>().ok())
        .flatten()
        .filter(|n| *n <= max_nights)
        .ok_or(format!(
            "nights tiene que ser un entero entre 0 y {max_nights}"
        ))?;
    let price = match seen.get("price") {
        Some(v) => Some(positive_decimal(v).ok_or("price tiene que ser un decimal > 0")?),
        None => None,
    };
    let at = match seen.get("at") {
        Some(v) => Some(
            NaiveDate::parse_from_str(v, "%Y-%m-%d")
                .ok()
                .filter(|_| v.len() == 10)
                .ok_or("at tiene que ser una fecha AAAA-MM-DD")?,
        ),
        None => None,
    };
    if at.is_some() && price.is_none() {
        return Err("con at hace falta price (el último cierre es de hoy)".into());
    }
    Ok(CostQuery {
        instrument_id,
        side,
        size,
        nights,
        price,
        at,
    })
}

/// Atiende `GET /api/v1/paper/costs` (#922). Solo lectura: no pide token.
pub async fn respond_costs<P: PaperService>(
    paper: Option<&P>,
    cfg: &PaperConfig,
    method: &str,
    query: Option<&str>,
    now: DateTime<Utc>,
) -> Reply {
    if method != "GET" {
        return text(405, "solo GET");
    }
    let q = match parse_cost_query(query, cfg.costs_max_nights) {
        Ok(q) => q,
        Err(e) => return text(400, &e),
    };
    if q.priced_at(now) > now {
        return text(400, "at no puede ser un día que todavía no terminó");
    }
    let Some(paper) = paper else {
        return text(503, "el broker simulado no está disponible");
    };
    match paper.costs(q, now).await {
        Ok(Ok(c)) => json(&c),
        Ok(Err(CostEstimateError::UnknownInstrument)) => text(
            404,
            "el broker simulado no opera ese instrumento (o al catálogo le falta algún costo)",
        ),
        Ok(Err(CostEstimateError::InvalidInput)) => text(400, "tamaño o precio no positivos"),
        Ok(Err(CostEstimateError::NoPrice)) => text(
            409,
            "todavía no hay una vela cerrada de ese instrumento: pasá un price",
        ),
        Ok(Err(CostEstimateError::NoFundingRate)) => text(
            409,
            "todavía no hay tipo de referencia publicado para la financiación",
        ),
        Err(e) => internal(e),
    }
}

/// `true` si la ruta es de este módulo.
pub fn is_paper_route(path: &str) -> bool {
    path.starts_with("/api/v1/paper/")
        || path == "/api/v1/backtest_runs"
        || path.starts_with(RUN_DETAIL)
}

const RUN_DETAIL: &str = "/api/v1/backtest_runs/";

/// El `run_id` de `/api/v1/backtest_runs/{run_id}`, con el mismo formato que `backtest_run.v1`
/// (`^[A-Za-z0-9._-]{1,100}$`). `None` si la ruta no es esa; `Some(Err)` si el id no vale.
fn run_detail_id(path: &str) -> Option<Result<&str, ()>> {
    let id = path.strip_prefix(RUN_DETAIL)?;
    let ok = (1..=100).contains(&id.len())
        && id
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'_' | b'-'))
        && id != "."
        && id != "..";
    Some(if ok { Ok(id) } else { Err(()) })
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
            eprintln!("gateway: no se pudo serializar: {e}");
            text(500, "error interno")
        }
    }
}

fn internal(e: String) -> Reply {
    eprintln!("gateway: {e}");
    text(500, "error interno")
}

/// Comparación en tiempo constante (el token no se filtra por el tiempo de respuesta).
pub(crate) fn same_token(a: &str, b: &str) -> bool {
    a.len() == b.len()
        && a.bytes()
            .zip(b.bytes())
            .fold(0u8, |acc, (x, y)| acc | (x ^ y))
            == 0
}

/// Solo el token anti-CSRF (para una escritura sin body, como cancelar un trabajo del
/// laboratorio). `None` si pasa.
pub(crate) fn token_guard(token: Option<&str>, req: &HttpIn) -> Option<Reply> {
    let Some(expected) = token else {
        return Some(text(
            403,
            "escritura apagada: falta el token local del gateway",
        ));
    };
    (!req.token.is_some_and(|t| same_token(t, expected)))
        .then(|| text(403, "falta la cabecera x-cfds-token o no coincide"))
}

/// Los chequeos de toda ruta de escritura del gateway (paper, Academia): token anti-CSRF, tipo de
/// contenido y tamaño, en ese orden. `None` si pasa; si no, la respuesta de rechazo.
pub(crate) fn write_guard(token: Option<&str>, req: &HttpIn, max_body: usize) -> Option<Reply> {
    if let Some(refused) = token_guard(token, req) {
        return Some(refused);
    }
    let json = |c: &str| {
        c.split(';')
            .next()
            .is_some_and(|m| m.trim() == "application/json")
    };
    if !req.content_type.is_some_and(json) {
        return Some(text(415, "el body tiene que ser application/json"));
    }
    (req.body.len() > max_body).then(|| text(413, "body demasiado grande"))
}

/// Atiende las rutas del broker simulado. `paper` es `None` si el broker no arrancó; `token` es
/// el token local esperado (`None`: escritura apagada).
pub async fn respond_paper<P: PaperService>(
    paper: Option<&P>,
    cfg: &PaperConfig,
    token: Option<&str>,
    req: HttpIn<'_>,
    now: DateTime<Utc>,
) -> Reply {
    let route = (req.method, req.path);
    if let Some(id) = run_detail_id(req.path) {
        if req.method != "GET" {
            return text(405, "solo GET");
        }
        let Ok(id) = id else {
            return text(400, "run_id inválido");
        };
        let Some(paper) = paper else {
            return text(503, "el broker simulado no está disponible");
        };
        return match paper.run_detail(id).await {
            Ok(Some(d)) => json(&d),
            Ok(None) => text(404, "no hay una corrida con ese run_id"),
            Err(e) => internal(e),
        };
    }
    if req.path == KILL_SWITCH {
        return kill_switch_route(paper, cfg, token, req, now).await;
    }
    let write = matches!(req.path, "/api/v1/paper/preview" | "/api/v1/paper/orders");
    let read = matches!(
        req.path,
        "/api/v1/paper/positions" | "/api/v1/paper/account" | "/api/v1/backtest_runs"
    );
    if !write && !read {
        return text(404, "ruta desconocida");
    }
    if (write && req.method != "POST") || (read && req.method != "GET") {
        return text(405, if write { "solo POST" } else { "solo GET" });
    }
    let Some(paper) = paper else {
        return text(503, "el broker simulado no está disponible");
    };
    if read {
        return match route.1 {
            "/api/v1/paper/positions" => paper
                .positions(now)
                .await
                .map_or_else(internal, |p| json(&p)),
            "/api/v1/paper/account" => paper.account(now).await.map_or_else(internal, |a| json(&a)),
            _ => paper
                .runs(cfg.runs_limit)
                .await
                .map_or_else(internal, |r| json(&r)),
        };
    }
    if let Some(refused) = write_guard(token, &req, cfg.max_body_bytes) {
        return refused;
    }
    if req.path == "/api/v1/paper/orders" {
        match paper.gate() {
            GateState::Ready => {}
            GateState::Starting => {
                return text(
                    503,
                    "el broker simulado no acepta órdenes: la reconciliación al arrancar no pasó",
                );
            }
            GateState::Stopping => {
                return text(503, "el gateway se está apagando: no acepta órdenes nuevas");
            }
        }
    }
    let order: Order = match serde_json::from_slice(req.body) {
        Ok(o) => o,
        Err(e) => return text(400, &format!("no es un order.v1 válido: {e}")),
    };
    if order.created_at > now || now - order.created_at > cfg.max_order_age {
        return text(400, "created_at fuera de tiempo: tiene que ser de ahora");
    }
    let result = if req.path == "/api/v1/paper/preview" {
        paper.preview(order, now).await.map(|v| json(&v))
    } else {
        paper.submit(order).await.map(|r| json(&r))
    };
    result.unwrap_or_else(internal)
}

const KILL_SWITCH: &str = "/api/v1/paper/kill-switch";

/// `kill_switch_request.v1` (#869).
#[derive(Debug, serde::Deserialize)]
#[serde(deny_unknown_fields)]
struct KillSwitchRequest {
    confirm: bool,
    reason: String,
}

/// `POST /api/v1/paper/kill-switch`: mismo token anti-CSRF que las órdenes. Funciona aunque la
/// compuerta no esté en `Ready`: parar tiene que poder hacerse siempre.
async fn kill_switch_route<P: PaperService>(
    paper: Option<&P>,
    cfg: &PaperConfig,
    token: Option<&str>,
    req: HttpIn<'_>,
    now: DateTime<Utc>,
) -> Reply {
    if req.method != "POST" {
        return text(405, "solo POST");
    }
    if let Some(refused) = write_guard(token, &req, cfg.max_body_bytes) {
        return refused;
    }
    let ks: KillSwitchRequest = match serde_json::from_slice(req.body) {
        Ok(k) => k,
        Err(e) => return text(400, &format!("no es un kill_switch_request.v1 válido: {e}")),
    };
    if !ks.confirm {
        return text(400, "falta confirmar: confirm tiene que ser true");
    }
    let reason = ks.reason.trim();
    if reason.is_empty() || reason.chars().count() > 200 || reason.chars().any(char::is_control) {
        return text(
            400,
            "el motivo tiene que tener entre 1 y 200 caracteres, sin saltos de línea",
        );
    }
    let Some(paper) = paper else {
        return text(503, "el broker simulado no está disponible");
    };
    match paper.activate_kill_switch(reason.to_owned(), now).await {
        Ok(Some(a)) => json(&a),
        Ok(None) => text(409, "el kill switch ya estaba activo: no se cambió nada"),
        Err(e) => internal(e),
    }
}

/// Logs y alertas del gateway.
pub struct Ops {
    pub log: Arc<Logger>,
    pub alerts: Alerter<ReqwestPost>,
}

/// El broker simulado del gateway: en memoria, con su registro en PostgreSQL.
pub struct PgPaper {
    pub(crate) state: Mutex<(PaperBroker, ReconcileSchedule)>,
    /// Sesión de solo lectura salvo la transacción del registro (`insert_paper_order`).
    pub(crate) store: PgStore,
    pub(crate) journal: PgJournal,
    pub(crate) gate: Gate,
    pub(crate) ops: Arc<Ops>,
    /// La última reconciliación (al arrancar o periódica), para `GET /api/v1/ops/status` (#314).
    last_reconcile: std::sync::Mutex<Option<ReconcileStatus>>,
    /// Si el kill switch activo ya está guardado (#441). Se mira con el candado del broker.
    kill_switch_saved: std::sync::atomic::AtomicBool,
    /// `[paper] candles_days`: las velas del broker empiezan esto antes de la primera orden del
    /// registro (#438).
    candles_window: TimeDelta,
    /// Desde cuándo están cargadas las velas del broker (#481). Con el registro vacío, una
    /// primera orden anterior a esto más la ventana trae antes las velas que le faltan
    /// ([`Self::cover_first_order`]).
    candles_loaded_from: std::sync::Mutex<DateTime<Utc>>,
    /// Instrumentos cuya financiación usa una serie guardada (`reference_rates`), con su serie:
    /// se vuelve a leer en cada `refresh` (#439).
    funding_series: BTreeMap<InstrumentId, String>,
    /// Instrumentos en otra moneda que la cuenta, con su par de `fx_rates` (ADR 0013): también
    /// se vuelve a leer en cada `refresh` (#439).
    fx_pairs: BTreeMap<InstrumentId, String>,
}

/// Desde cuándo carga velas el broker (#438): `window` antes de la **primera** orden del
/// registro, para que la reconstrucción tenga las velas de todas las órdenes y el ATR salga
/// igual que en la sesión que las procesó ([`PaperBroker::start_candles_at`]). Sin órdenes,
/// `window` antes de la pendiente guardada más vieja (#479: la primera en entrar al registro
/// puede ser una de ellas, y ahí se recortan) o de `now`.
pub fn candles_from(
    journal: &[(Order, OrderReport)],
    pending: &[Order],
    window: TimeDelta,
    now: DateTime<Utc>,
) -> DateTime<Utc> {
    let first = journal.first().map_or_else(
        || {
            pending
                .iter()
                .map(|o| o.created_at)
                .fold(now, DateTime::min)
        },
        |(o, _)| o.created_at,
    );
    first - window
}

/// Los mercados del broker armados desde el catálogo y lo guardado (velas de 15m desde
/// `from(id)`, tipos de cambio y tasas de financiación hasta `now`).
struct Loaded {
    markets: BTreeMap<InstrumentId, MarketSetup>,
    /// Instrumentos que no se operan, con el motivo.
    skipped: Vec<String>,
    funding_series: BTreeMap<InstrumentId, String>,
    fx_pairs: BTreeMap<InstrumentId, String>,
}

async fn load_markets(
    store: &PgStore,
    catalog: &Catalog,
    now: DateTime<Utc>,
    from: impl Fn(&InstrumentId) -> DateTime<Utc>,
) -> Result<Loaded, String> {
    let mut markets = BTreeMap::new();
    let mut skipped = Vec::new();
    let mut funding_series = BTreeMap::new();
    let mut fx_pairs = BTreeMap::new();
    for id in catalog.instruments.keys() {
        let terms = match market_terms_from_catalog(catalog, id) {
            Ok(t) => t,
            Err(e) => {
                skipped.push(format!("{id}: {e}"));
                continue;
            }
        };
        // Contrato en otra moneda que la cuenta (el oro, en USD; ADR 0013 §4): el tipo de
        // cambio diario guardado hasta `now`. Sin ninguno guardado, no entra.
        let mut fx = terms.account_to_instrument.clone();
        if let AccountFx::Missing { pair } = &fx {
            let saved = store.fx_rates(pair, now).await.map_err(|e| e.to_string())?;
            match FxRates::new(saved) {
                Some(daily) => {
                    fx_pairs.insert(id.clone(), pair.clone());
                    fx = AccountFx::Daily(daily);
                }
                None => {
                    skipped.push(format!("{id}: no hay tipos de {pair} guardados"));
                    continue;
                }
            }
        }
        // Financiación con la serie diaria guardada (#79) si existe; si no, la constante
        // documentada del catálogo (`[funding_benchmarks]`).
        let mut rates = terms.funding_rates.clone();
        if let Some(series) = catalog.instruments[id].terms.funding_benchmark.value() {
            let saved = store
                .reference_rates(series, now)
                .await
                .map_err(|e| e.to_string())?;
            if let Some(daily) = DailyRates::new(saved) {
                rates = FundingRates::Daily(daily);
                // Solo si ya había serie al arrancar: pasar de la constante a la serie
                // cambiaría los cortes ya valuados.
                funding_series.insert(id.clone(), series.to_owned());
            }
        }
        let candles = store
            .candles(id, Timeframe::M15, from(id), now)
            .await
            .map_err(|e| e.to_string())?
            .into_iter()
            .filter(|c| c.is_closed_at(now))
            .collect();
        markets.insert(
            id.clone(),
            MarketSetup {
                limits: terms.limits,
                costs: terms.costs,
                account_to_instrument: fx,
                candles,
                funding: FundingSetup {
                    cutoff: terms.funding_cutoff,
                    tz: terms.funding_tz,
                    rates,
                },
            },
        );
    }
    Ok(Loaded {
        markets,
        skipped,
        funding_series,
        fx_pairs,
    })
}

impl PgPaper {
    /// Arma los mercados desde el catálogo y las velas de 15m guardadas, reconstruye el broker
    /// desde el registro y lo reconcilia (kill switch si algo no coincide). Los instrumentos con
    /// datos del broker pendientes en el catálogo no se operan: se devuelven aparte.
    ///
    /// Solo con la reconciliación limpia queda en [`GateState::Ready`]; si no, se queda en
    /// `Starting` y las órdenes responden 503.
    pub async fn start(
        store: PgStore,
        catalog: &Catalog,
        cfg: BrokerConfig,
        paper: &PaperConfig,
        ops: Arc<Ops>,
        now: DateTime<Utc>,
    ) -> Result<(Self, Vec<String>), String> {
        let journal = store.paper_journal().await.map_err(|e| e.to_string())?;
        // Las pendientes guardadas (#479) se retoman después de reconstruir; acá solo cuentan
        // para saber desde cuándo cargar velas.
        let pending = store.paper_pending().await.map_err(|e| e.to_string())?;
        let candles_window = TimeDelta::days(i64::from(paper.candles_days));
        let from = candles_from(&journal, &pending, candles_window, now);
        // El kill switch guardado (#441) vuelve en el mismo punto del registro: sobrevive al
        // reinicio y solo lo apaga una liberación guardada (votación de la spec §1.2).
        let marks = kill_switch_marks(&store).await.map_err(|e| e.to_string())?;
        // En paper, el "broker" es el mismo simulador: se reconstruye y se exige que cada
        // informe salga igual al guardado (drift = repintado → kill switch). Primero desde el
        // último punto de control que verifica (#463), con las velas desde su corte; si no
        // verifica, desde la primera orden, como antes.
        let checkpoints = stored_checkpoints(&store)
            .await
            .map_err(|e| e.to_string())?;
        let mut restored = None;
        if let Some((ck, _)) = checkpoints.last() {
            let loaded = load_markets(&store, catalog, now, |id| {
                ck.cuts.get(id).and_then(|c| c.first_start).unwrap_or(from)
            })
            .await?;
            let rebuild = |positions: &[Position]| {
                restore_from_checkpoint(
                    cfg.clone(),
                    loaded.markets.clone(),
                    ck,
                    &journal,
                    &marks,
                    positions,
                    now,
                )
            };
            if let Ok((mut probe, _)) = rebuild(&[]) {
                let positions = probe.positions(now);
                if let Ok((broker, rec)) = rebuild(&positions) {
                    restored = Some((broker, rec, loaded, Some(ck.after_orders)));
                }
            }
        }
        let (mut broker, rec, loaded, from_checkpoint) = match restored {
            Some(r) => r,
            None => {
                let loaded = load_markets(&store, catalog, now, |_| from).await?;
                let (mut probe, _) = restore_with_kill_switch(
                    cfg.clone(),
                    loaded.markets.clone(),
                    &journal,
                    &marks,
                    &[],
                    now,
                );
                let positions = probe.positions(now);
                let (broker, rec) = restore_with_kill_switch(
                    cfg,
                    loaded.markets.clone(),
                    &journal,
                    &marks,
                    &positions,
                    now,
                );
                (broker, rec, loaded, None)
            }
        };
        let Loaded {
            skipped,
            funding_series,
            fx_pairs,
            ..
        } = loaded;
        let gate = Gate::default();
        gate.set(gate_after_reconcile(&rec));
        ops.log.log(
            if rec.is_clean() {
                Level::Info
            } else {
                Level::Error
            },
            "gateway",
            "startup_reconcile",
            json!({
                "clean": rec.is_clean(),
                "matched": rec.matched,
                "mismatches": rec.mismatches.len(),
                "drifts": rec.drifts.len(),
                "orders_accepted": gate.state() == GateState::Ready,
                "from_checkpoint_after_orders": from_checkpoint,
            }),
        );
        // Las velas se recortan antes de la primera orden que entre al registro (#438), también
        // si la primera es una pendiente retomada que se decide antes de cualquier envío.
        broker.anchor_candles_before_first_order(candles_window);
        // Las pendientes guardadas (#479), sobre el broker reconstruido (con su kill switch):
        // se deciden cuando llegue su vela del fill, como si no hubiera habido reinicio.
        let resumed = restore_pending_from_store(&mut broker, &store, now)
            .await
            .map_err(|e| format!("retomar órdenes pendientes guardadas: {e}"))?;
        ops.log.log(
            if resumed.dropped.is_empty() {
                Level::Info
            } else {
                Level::Warn
            },
            "gateway",
            "pending_restored",
            json!({
                "restored": resumed.restored,
                "dropped": resumed.dropped,
                "skipped": resumed.skipped,
            }),
        );
        if !resumed.dropped.is_empty() {
            ops.alerts
                .raise(
                    AlertKind::DataError,
                    &format!(
                        "{} órdenes pendientes guardadas no se retomaron: su instrumento no se \
                         opera en este arranque",
                        resumed.dropped.len()
                    ),
                    now,
                )
                .await;
        }
        let events = broker.take_events();
        log_events(&ops.log, &events);
        alert_events(&ops.alerts, &events, now).await;
        let journal_db = PgJournal::new(store.pool().clone());
        let saved = kill_switch_stored_active(&marks);
        let paper = Self {
            state: Mutex::new((broker, ReconcileSchedule::default())),
            store,
            journal: journal_db,
            gate,
            ops,
            last_reconcile: std::sync::Mutex::new(Some(ReconcileStatus::new(
                ReconcileKind::Startup,
                now,
                &rec,
            ))),
            kill_switch_saved: std::sync::atomic::AtomicBool::new(saved),
            candles_window,
            candles_loaded_from: std::sync::Mutex::new(from),
            funding_series,
            fx_pairs,
        };
        // El kill switch de la reconciliación al arrancar también se guarda.
        {
            let mut guard = paper.state.lock().await;
            paper.save_kill_switch(&mut guard.0, now).await;
        }
        Ok((paper, skipped))
    }

    /// Guarda el kill switch activo si todavía no estaba guardado (#441). Si el guardado falla,
    /// se alerta y se reintenta en la operación siguiente: el broker en marcha sigue con el
    /// kill switch activo igual.
    pub(crate) async fn save_kill_switch(&self, broker: &mut PaperBroker, now: DateTime<Utc>) {
        use std::sync::atomic::Ordering;
        let saved = self.kill_switch_saved.load(Ordering::SeqCst);
        match save_kill_switch(broker, &self.store, saved).await {
            Ok(s) => self.kill_switch_saved.store(s, Ordering::SeqCst),
            Err(e) => {
                self.fail(
                    AlertKind::Disconnect,
                    "kill_switch_write_failed",
                    &e.to_string(),
                    now,
                )
                .await;
            }
        }
    }

    /// Parada segura: deja de aceptar órdenes, espera a la que esté en curso (el candado),
    /// guarda en el registro lo que falte y verifica que no quede ninguna orden sin guardar.
    pub async fn shutdown(&self, now: DateTime<Utc>) -> Result<Flush, String> {
        self.gate.set(GateState::Stopping);
        let guard = self.state.lock().await;
        let flush = flush_journal(&guard.0, &self.store).await;
        match &flush {
            Ok(f) => {
                self.ops.log.log(
                    if f.is_clean() {
                        Level::Info
                    } else {
                        Level::Error
                    },
                    "gateway",
                    "shutdown",
                    json!({
                        "clean": f.is_clean(),
                        "saved_now": f.saved_now,
                        "orphans": f.orphans,
                        "pending_dropped": f.pending_dropped,
                        "pending_kept": f.pending_kept,
                    }),
                );
                if !f.pending_dropped.is_empty() {
                    self.ops
                        .alerts
                        .raise(
                            AlertKind::Disconnect,
                            &format!(
                                "apagado con {} órdenes pendientes de su vela sin guardar: \
                                 se pierden",
                                f.pending_dropped.len()
                            ),
                            now,
                        )
                        .await;
                }
                if !f.is_clean() {
                    self.ops
                        .alerts
                        .raise(
                            AlertKind::Disconnect,
                            &format!("apagado con {} órdenes sin guardar", f.orphans.len()),
                            now,
                        )
                        .await;
                }
            }
            Err(e) => {
                self.fail(AlertKind::Disconnect, "shutdown_failed", e, now)
                    .await;
            }
        }
        flush
    }

    pub(crate) async fn fail(&self, kind: AlertKind, event: &str, error: &str, now: DateTime<Utc>) {
        report_failure(&self.ops.log, &self.ops.alerts, kind, event, error, now).await;
    }

    /// Después de cada operación: los eventos del broker al log y a las alertas, y el kill
    /// switch guardado si se activó (#441).
    pub(crate) async fn drain(&self, broker: &mut PaperBroker, now: DateTime<Utc>) {
        let events = broker.take_events();
        log_events(&self.ops.log, &events);
        alert_events(&self.ops.alerts, &events, now).await;
        self.save_kill_switch(broker, now).await;
    }

    /// Antes de mandar una orden: las velas del broker empiezan `[paper] candles_days` antes de
    /// la primera orden que entre al registro, como las cargará la reconstrucción (#438). El
    /// recorte lo hace el broker cuando esa orden entra (con órdenes pendientes, #471, la
    /// primera en llegar puede no ser la primera del registro).
    pub(crate) fn anchor_candles(&self, broker: &mut PaperBroker) {
        broker.anchor_candles_before_first_order(self.candles_window);
    }

    /// Antes de mandar una orden con el registro vacío (#481): la reconstrucción cargará las
    /// velas desde `created_at` de la primera orden menos `[paper] candles_days`, pero al
    /// arrancar se cargaron desde `now` menos esa ventana. Una orden anterior al arranque (la del
    /// runner, con `created_at` = cierre de la vela de la decisión, o una manual de hasta
    /// `[paper] max_order_age_secs`) se quedaría sin las velas de ese tramo y su ATR saldría
    /// distinto del de la reconstrucción. Acá se traen esas velas (todas cerradas) antes de
    /// decidirla. Con órdenes en el registro no hace nada. Si la lectura falla no cambia nada y
    /// devuelve el error: la orden no se manda.
    pub(crate) async fn cover_first_order(
        &self,
        broker: &mut PaperBroker,
        order: &Order,
        now: DateTime<Utc>,
    ) -> Result<(), String> {
        if !broker.journal().is_empty() {
            return Ok(());
        }
        let need = order.created_at - self.candles_window;
        let loaded = *self
            .candles_loaded_from
            .lock()
            .map_err(|_| "candado de las velas cargadas".to_owned())?;
        if need >= loaded {
            return Ok(());
        }
        // Primero se leen todas; recién después se agregan (todo o nada).
        let mut older = Vec::new();
        for id in broker.markets().keys() {
            let candles: Vec<_> = self
                .store
                .candles(id, Timeframe::M15, need, loaded)
                .await
                .map_err(|e| e.to_string())?
                .into_iter()
                .filter(|c| c.is_closed_at(now))
                .collect();
            older.push((id.clone(), candles));
        }
        for (id, candles) in older {
            broker
                .prepend_candles(&id, candles)
                .map_err(|e| format!("{id}: {e}"))?;
        }
        if let Ok(mut l) = self.candles_loaded_from.lock() {
            *l = need;
        }
        Ok(())
    }

    /// `refresh` con sus errores logueados y alertados.
    pub(crate) async fn refresh_checked(
        &self,
        broker: &mut PaperBroker,
        sched: &mut ReconcileSchedule,
        now: DateTime<Utc>,
    ) -> Result<(), String> {
        let r = self.refresh(broker, sched, now).await;
        if let Err(e) = &r {
            self.fail(AlertKind::Disconnect, "store_failed", e, now)
                .await;
        }
        self.drain(broker, now).await;
        r
    }

    /// Antes de cada operación: velas nuevas cerradas y, si toca, la reconciliación periódica.
    async fn refresh(
        &self,
        broker: &mut PaperBroker,
        sched: &mut ReconcileSchedule,
        now: DateTime<Utc>,
    ) -> Result<(), String> {
        let ids: Vec<InstrumentId> = broker.markets().keys().cloned().collect();
        for id in ids {
            let from = broker.markets()[&id]
                .candles
                .last()
                .map_or(now - TimeDelta::days(1), |c| {
                    c.start + TimeDelta::seconds(1)
                });
            let fresh = self
                .store
                .candles(&id, Timeframe::M15, from, now)
                .await
                .map_err(|e| e.to_string())?;
            for c in fresh.into_iter().filter(|c| c.is_closed_at(now)) {
                // Una vela fuera de orden no se agrega (la validación de datos es de la ingesta),
                // pero se avisa: es un error de datos.
                let start = c.start;
                if let Err(e) = broker.push_candle(c) {
                    self.fail(
                        AlertKind::DataError,
                        "candle_rejected",
                        &format!("{id} {start}: {e}"),
                        now,
                    )
                    .await;
                }
            }
        }
        // Las tasas de la financiación publicadas desde el arranque (#439), antes de valuar.
        for (id, series) in &self.funding_series {
            let saved = self
                .store
                .reference_rates(series, now)
                .await
                .map_err(|e| e.to_string())?;
            if let Some(daily) = DailyRates::new(saved) {
                broker
                    .update_funding_rates(id, FundingRates::Daily(daily))
                    .map_err(|e| format!("{id}: {e}"))?;
            }
        }
        // Y los tipos de cambio (ADR 0013), con la misma regla: cada uno desde su publicación.
        for (id, pair) in &self.fx_pairs {
            let saved = self
                .store
                .fx_rates(pair, now)
                .await
                .map_err(|e| e.to_string())?;
            if let Some(daily) = FxRates::new(saved) {
                broker
                    .update_account_fx(id, AccountFx::Daily(daily))
                    .map_err(|e| format!("{id}: {e}"))?;
            }
        }
        // Las órdenes pendientes cuya vela del fill ya llegó (#471): se deciden y se guardan,
        // con las velas, tasas y tipos de ahora y antes de reconciliar.
        settle_and_record(broker, &self.store)
            .await
            .map_err(|e| format!("guardar órdenes pendientes decididas: {e}"))?;
        let markets = broker.markets().clone();
        let rec = reconcile_periodically(&self.store, broker, markets, sched, now)
            .await
            .map_err(|e| e.to_string())?;
        if let (Some(rec), Ok(mut last)) = (rec, self.last_reconcile.lock()) {
            *last = Some(ReconcileStatus::new(ReconcileKind::Periodic, now, &rec));
        }
        Ok(())
    }

    /// La última reconciliación (al arrancar o periódica).
    pub fn last_reconcile(&self) -> Option<ReconcileStatus> {
        self.last_reconcile.lock().ok().and_then(|l| l.clone())
    }
}

impl PaperService for PgPaper {
    async fn preview(&self, order: Order, now: DateTime<Utc>) -> Result<TicketVerdict, String> {
        let mut guard = self.state.lock().await;
        let (broker, sched) = &mut *guard;
        self.refresh_checked(broker, sched, now).await?;
        Ok(broker.preview(&order, now))
    }

    async fn costs(
        &self,
        q: CostQuery,
        now: DateTime<Utc>,
    ) -> Result<Result<TicketCosts, CostEstimateError>, String> {
        let mut guard = self.state.lock().await;
        let (broker, sched) = &mut *guard;
        self.refresh_checked(broker, sched, now).await?;
        let when = q.priced_at(now);
        Ok(broker.cost_estimate(&q.instrument_id, q.side, q.size, q.nights, q.price, when))
    }

    async fn submit(&self, order: Order) -> Result<OrderReport, String> {
        let mut guard = self.state.lock().await;
        let (broker, sched) = &mut *guard;
        // Una orden que esperaba el candado mientras empezaba la parada no se procesa.
        if self.gate.state() != GateState::Ready {
            return Err("el broker simulado no acepta órdenes ahora".into());
        }
        let now = order.created_at;
        self.refresh_checked(broker, sched, now).await?;
        self.cover_first_order(broker, &order, now).await?;
        self.anchor_candles(broker);
        let r = submit_and_record(broker, &self.store, &order)
            .await
            .map_err(|e| e.to_string());
        if let Err(e) = &r {
            // El informe quedó en el broker: la parada segura lo guarda si la base vuelve.
            self.fail(AlertKind::Disconnect, "journal_write_failed", e, now)
                .await;
        }
        self.drain(broker, now).await;
        r
    }

    async fn positions(&self, now: DateTime<Utc>) -> Result<Vec<Position>, String> {
        let mut guard = self.state.lock().await;
        let (broker, sched) = &mut *guard;
        self.refresh_checked(broker, sched, now).await?;
        Ok(broker.positions(now))
    }

    async fn account(&self, now: DateTime<Utc>) -> Result<PaperAccount, String> {
        let mut guard = self.state.lock().await;
        let (broker, sched) = &mut *guard;
        self.refresh_checked(broker, sched, now).await?;
        Ok(broker.account(now))
    }

    async fn runs(&self, limit: u32) -> Result<Vec<BacktestRun>, String> {
        self.journal.runs(limit).await.map_err(|e| e.to_string())
    }
    async fn run_detail(&self, run_id: &str) -> Result<Option<RunDetail>, String> {
        self.journal
            .run_detail(run_id)
            .await
            .map_err(|e| e.to_string())
    }

    async fn activate_kill_switch(
        &self,
        reason: String,
        now: DateTime<Utc>,
    ) -> Result<Option<PaperAccount>, String> {
        let mut guard = self.state.lock().await;
        let (broker, _) = &mut *guard;
        if broker.kill_switch_active() {
            return Ok(None);
        }
        // Sin refrescar velas: parar no puede depender de que los datos estén bien.
        broker.activate_kill_switch(format!("Manual: {reason}"), now);
        self.drain(broker, now).await;
        Ok(Some(broker.account(now)))
    }

    fn gate(&self) -> GateState {
        self.gate.state()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use cfds_core::{OrderSide, OrderStatus, PaperMode};
    use rust_decimal::dec;

    fn order(id: &str, at: &str) -> Order {
        Order {
            order_id: id.parse().unwrap(),
            mode: PaperMode::Paper,
            instrument_id: "US100".parse().unwrap(),
            side: OrderSide::Long,
            stop: dec!(98),
            tp1: None,
            proposal_id: None,
            created_at: at.parse().unwrap(),
        }
    }

    /// #438 y #479: velas desde la primera orden del registro; sin registro, desde la pendiente
    /// guardada más vieja (o `now`), siempre menos la ventana.
    #[test]
    fn candles_start_before_the_first_order_or_the_oldest_pending_one() {
        let w = TimeDelta::days(5);
        let now: DateTime<Utc> = "2026-11-24T12:00:00Z".parse().unwrap();
        let first = order("a", "2026-11-20T10:00:00Z");
        let report = OrderReport {
            order_id: first.order_id.clone(),
            status: OrderStatus::Rejected,
            rejection: None,
            position_id: None,
            size: None,
            fill_price: None,
            commission: None,
            at: first.created_at,
        };
        let pending = [
            order("p2", "2026-11-24T11:07:00Z"),
            order("p1", "2026-11-24T10:07:00Z"),
        ];
        let journal = [(first.clone(), report)];
        assert_eq!(
            candles_from(&journal, &pending, w, now),
            first.created_at - w
        );
        assert_eq!(
            candles_from(&[], &pending, w, now),
            pending[1].created_at - w
        );
        assert_eq!(candles_from(&[], &[], w, now), now - w);
    }
}
