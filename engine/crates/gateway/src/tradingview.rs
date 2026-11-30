//! Alertas de TradingView por webhook (#944). **Solo informativas**: se guardan y se muestran en
//! la Terminal y el Diario; nunca disparan ni influyen órdenes. Este módulo no usa el broker
//! simulado, el runner ni el riesgo (hay un test que lo verifica).
//!
//! - `POST /api/v1/tradingview/webhook` (`contracts/tradingview_webhook.v1` →
//!   `tradingview_alert.v1`): el cuerpo que manda TradingView, un JSON con `secret`. En orden:
//!   sin secreto configurado, 503 (apagado); más pedidos que `[tradingview] rate_per_minute` en el
//!   último minuto, 429 (también a los que no saben el secreto); otro `Content-Type` que
//!   `application/json`, 415; JSON ilegible, 400; `secret` distinto (comparado en tiempo
//!   constante), 401; un campo inválido, 400; si no, se guarda (solo agregar) y responde 200 con
//!   la alerta. El tope del cuerpo (`max_body_bytes`, 413) lo aplica `main` al leerlo. El
//!   secreto nunca se guarda, se muestra ni se escribe en el log.
//! - `GET /api/v1/tradingview/alerts[?limit=<n>]` → `tradingview_alert.v1[]`, la más nueva
//!   primero, hasta `list_limit`.
//!
//! El secreto sale de la variable de entorno `[tradingview] secret_env` (`.env`): sin ella, o con
//! menos de `min_secret_chars` caracteres, el webhook queda apagado. Cómo exponer la ruta a
//! internet lo decide el dueño (`docs/guides/tradingview-alertas.md`): el gateway sigue
//! escuchando solo en `[server] bind`.

use std::collections::VecDeque;
use std::future::Future;
use std::str::FromStr;
use std::sync::Mutex;

use cfds_storage::{NewTradingViewAlert, PgStore, TradingViewAlert};
use chrono::{DateTime, TimeDelta, Utc};
use rust_decimal::Decimal;
use serde::Deserialize;
use serde_json::Value;

use crate::{Reply, param};

const WEBHOOK: &str = "/api/v1/tradingview/webhook";
const ALERTS: &str = "/api/v1/tradingview/alerts";
/// Tope del mensaje que acepta el contrato (y la tabla).
pub const MESSAGE_MAX: usize = 1000;

/// `[tradingview]` de `config/gateway.toml`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TradingViewConfig {
    pub secret_env: String,
    pub min_secret_chars: usize,
    pub max_body_bytes: usize,
    pub rate_per_minute: usize,
    pub list_limit: u32,
    pub max_message_chars: usize,
}

impl TradingViewConfig {
    pub fn from_toml(text: &str) -> Result<Self, String> {
        #[derive(Deserialize)]
        struct Raw {
            tradingview: RawTv,
        }
        #[derive(Deserialize)]
        #[serde(deny_unknown_fields)]
        struct RawTv {
            secret_env: String,
            min_secret_chars: usize,
            max_body_bytes: usize,
            rate_per_minute: usize,
            list_limit: u32,
            max_message_chars: usize,
        }
        let r = toml::from_str::<Raw>(text)
            .map_err(|e| e.to_string())?
            .tradingview;
        let ok_env = !r.secret_env.is_empty()
            && r.secret_env
                .bytes()
                .all(|b| b.is_ascii_uppercase() || b.is_ascii_digit() || b == b'_');
        if !ok_env {
            return Err("tradingview.secret_env: nombre de variable inválido".into());
        }
        if !(24..=256).contains(&r.min_secret_chars) {
            return Err("tradingview.min_secret_chars: de 24 a 256".into());
        }
        if !(256..=16_384).contains(&r.max_body_bytes) {
            return Err("tradingview.max_body_bytes: de 256 a 16384".into());
        }
        if !(1..=600).contains(&r.rate_per_minute) {
            return Err("tradingview.rate_per_minute: de 1 a 600".into());
        }
        if !(1..=500).contains(&r.list_limit) {
            return Err("tradingview.list_limit: de 1 a 500".into());
        }
        if !(1..=MESSAGE_MAX).contains(&r.max_message_chars) {
            return Err(format!(
                "tradingview.max_message_chars: de 1 a {MESSAGE_MAX}"
            ));
        }
        Ok(Self {
            secret_env: r.secret_env,
            min_secret_chars: r.min_secret_chars,
            max_body_bytes: r.max_body_bytes,
            rate_per_minute: r.rate_per_minute,
            list_limit: r.list_limit,
            max_message_chars: r.max_message_chars,
        })
    }

    /// El secreto de la variable de entorno, si está y es largo. Nunca se escribe en el log.
    pub fn secret(&self, value: Option<String>) -> Result<Secret, &'static str> {
        match value {
            None => Err("sin la variable del secreto: webhook de TradingView apagado"),
            Some(v) if v.chars().count() < self.min_secret_chars => {
                Err("secreto demasiado corto: webhook de TradingView apagado")
            }
            Some(v) => Ok(Secret(v)),
        }
    }
}

/// El secreto compartido. `Debug` no lo muestra.
#[derive(Clone)]
pub struct Secret(String);

impl std::fmt::Debug for Secret {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Secret(…)")
    }
}

/// Compara sin cortar en el primer byte distinto: el tiempo depende solo de los largos.
pub fn constant_time_eq(a: &[u8], b: &[u8]) -> bool {
    let mut diff = a.len() ^ b.len();
    for i in 0..a.len().max(b.len()) {
        let x = a.get(i).copied().unwrap_or(0);
        let y = b.get(i).copied().unwrap_or(0);
        diff |= usize::from(std::hint::black_box(x ^ y));
    }
    diff == 0
}

/// Tope de pedidos al webhook en el último minuto (ventana móvil, en memoria, para todos).
#[derive(Debug)]
pub struct RateLimiter {
    per_minute: usize,
    hits: Mutex<VecDeque<DateTime<Utc>>>,
}

impl RateLimiter {
    pub fn new(per_minute: usize) -> Self {
        Self {
            per_minute,
            hits: Mutex::new(VecDeque::new()),
        }
    }

    /// `true` y cuenta el pedido si todavía hay lugar en el último minuto.
    pub fn allow(&self, now: DateTime<Utc>) -> bool {
        let mut hits = match self.hits.lock() {
            Ok(h) => h,
            Err(p) => p.into_inner(),
        };
        while hits
            .front()
            .is_some_and(|t| *t <= now - TimeDelta::minutes(1))
        {
            hits.pop_front();
        }
        if hits.len() >= self.per_minute {
            return false;
        }
        hits.push_back(now);
        true
    }
}

/// Dónde se guardan las alertas. En producción, PostgreSQL.
pub trait AlertStore: Sync {
    fn append(
        &self,
        alert: &NewTradingViewAlert,
    ) -> impl Future<Output = Result<TradingViewAlert, String>> + Send;
    fn latest(
        &self,
        limit: u32,
    ) -> impl Future<Output = Result<Vec<TradingViewAlert>, String>> + Send;
}

impl AlertStore for PgStore {
    async fn append(&self, alert: &NewTradingViewAlert) -> Result<TradingViewAlert, String> {
        self.insert_tradingview_alert(alert)
            .await
            .map_err(|e| e.to_string())
    }

    async fn latest(&self, limit: u32) -> Result<Vec<TradingViewAlert>, String> {
        self.latest_tradingview_alerts(limit)
            .await
            .map_err(|e| e.to_string())
    }
}

/// Un pedido HTTP ya leído (el cuerpo, con su tope aplicado).
#[derive(Debug, Clone, Copy)]
pub struct TvIn<'a> {
    pub method: &'a str,
    pub path: &'a str,
    pub query: Option<&'a str>,
    pub content_type: Option<&'a str>,
    pub body: &'a [u8],
}

pub fn is_tradingview_route(path: &str) -> bool {
    path == WEBHOOK || path == ALERTS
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
            eprintln!("gateway: tradingview: no se pudo serializar: {e}");
            text(500, "error interno")
        }
    }
}

/// El cuerpo de `tradingview_webhook.v1`.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Body {
    /// Ya comparado antes de leer el resto; no se usa más.
    #[serde(rename = "secret")]
    _secret: String,
    message: String,
    ticker: Option<String>,
    exchange: Option<String>,
    interval: Option<String>,
    price: Option<String>,
    time: Option<String>,
}

fn chars_ok(s: &str, max: usize, extra: &[u8]) -> bool {
    (1..=max).contains(&s.len())
        && s.bytes()
            .all(|b| b.is_ascii_alphanumeric() || extra.contains(&b))
}

/// Un decimal en texto: `-?dígitos(.dígitos)?`, sin exponente.
fn decimal(s: &str) -> Option<Decimal> {
    let digits = s.strip_prefix('-').unwrap_or(s);
    let (int, frac) = digits.split_once('.').unwrap_or((digits, "0"));
    let ok = !int.is_empty()
        && !frac.is_empty()
        && int.bytes().all(|b| b.is_ascii_digit())
        && frac.bytes().all(|b| b.is_ascii_digit());
    ok.then(|| Decimal::from_str(s).ok()).flatten()
}

fn validate(
    b: Body,
    cfg: &TradingViewConfig,
    now: DateTime<Utc>,
) -> Result<NewTradingViewAlert, &'static str> {
    let message = b.message.trim().to_owned();
    if message.is_empty() || message.chars().count() > cfg.max_message_chars {
        return Err("message: de 1 a [tradingview] max_message_chars caracteres");
    }
    if b.ticker
        .as_deref()
        .is_some_and(|t| !chars_ok(t, 64, b"._:!/-"))
    {
        return Err("ticker inválido");
    }
    if b.exchange
        .as_deref()
        .is_some_and(|t| !chars_ok(t, 32, b"._-"))
    {
        return Err("exchange inválido");
    }
    if b.interval.as_deref().is_some_and(|t| !chars_ok(t, 8, b"")) {
        return Err("interval inválido");
    }
    let price = match b.price.as_deref() {
        None => None,
        Some(p) => Some(decimal(p).ok_or("price: decimal en texto, por ejemplo \"21000.25\"")?),
    };
    let alert_time = match b.time.as_deref() {
        None => None,
        Some(t) if t.ends_with('Z') => Some(
            t.parse::<DateTime<Utc>>()
                .map_err(|_| "time: RFC 3339 en UTC (…Z)")?,
        ),
        Some(_) => return Err("time: RFC 3339 en UTC (…Z)"),
    };
    Ok(NewTradingViewAlert {
        received_at: now,
        ticker: b.ticker,
        exchange: b.exchange,
        interval: b.interval,
        price,
        alert_time,
        message,
    })
}

/// Atiende las rutas de este módulo. `secret`: `Err` con el motivo si el webhook está apagado.
pub async fn respond_tradingview<S: AlertStore>(
    store: &S,
    cfg: &TradingViewConfig,
    secret: Result<&Secret, &str>,
    limiter: &RateLimiter,
    req: TvIn<'_>,
    now: DateTime<Utc>,
) -> Reply {
    if req.path == ALERTS {
        if req.method != "GET" {
            return text(405, "solo GET");
        }
        let limit = match param(req.query, "limit") {
            None => cfg.list_limit,
            Some(s) => match s.parse::<u32>() {
                Ok(n) if (1..=cfg.list_limit).contains(&n) => n,
                _ => return text(400, "limit: de 1 a [tradingview] list_limit"),
            },
        };
        return match store.latest(limit).await {
            Ok(v) => json(&v),
            Err(e) => {
                eprintln!("gateway: tradingview: error leyendo las alertas: {e}");
                text(500, "error interno")
            }
        };
    }
    if req.path != WEBHOOK {
        return text(404, "ruta desconocida");
    }
    if req.method != "POST" {
        return text(405, "solo POST");
    }
    let Ok(secret) = secret else {
        return text(503, "webhook de TradingView apagado");
    };
    if !limiter.allow(now) {
        return text(429, "demasiados pedidos");
    }
    let is_json = req
        .content_type
        .and_then(|c| c.split(';').next())
        .is_some_and(|c| c.trim().eq_ignore_ascii_case("application/json"));
    if !is_json {
        return text(415, "Content-Type: application/json");
    }
    let Ok(value) = serde_json::from_slice::<Value>(req.body) else {
        return text(400, "JSON inválido");
    };
    let given = value.get("secret").and_then(Value::as_str).unwrap_or("");
    if !constant_time_eq(given.as_bytes(), secret.0.as_bytes()) {
        return text(401, "no autorizado");
    }
    let body = match serde_json::from_value::<Body>(value) {
        Ok(b) => b,
        Err(_) => return text(400, "cuerpo fuera de tradingview_webhook.v1"),
    };
    let alert = match validate(body, cfg, now) {
        Ok(a) => a,
        Err(why) => return text(400, why),
    };
    match store.append(&alert).await {
        Ok(saved) => json(&saved),
        Err(e) => {
            eprintln!("gateway: tradingview: error guardando la alerta: {e}");
            text(500, "error interno")
        }
    }
}
