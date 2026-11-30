//! Webhook de alertas de TradingView (#944), sin base: una tienda en memoria. Lo de PostgreSQL
//! (solo agregar, sesión de solo lectura) está en `cfds-storage/tests/tradingview_alerts.rs`.

use std::path::PathBuf;
use std::sync::Mutex;

use cfds_gateway::Reply;
use cfds_gateway::tradingview::{
    AlertStore, RateLimiter, Secret, TradingViewConfig, TvIn, constant_time_eq, respond_tradingview,
};
use cfds_storage::{NewTradingViewAlert, TradingViewAlert};
use chrono::{DateTime, TimeDelta, Utc};
use serde_json::{Value, json};

const CONFIG: &str = include_str!("../../../../config/gateway.toml");
const SECRET: &str = "0123456789abcdef0123456789abcdef-test";

fn contracts() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../../contracts")
}

fn assert_valid(schema_file: &str, doc: &Value) {
    let text = std::fs::read_to_string(contracts().join(schema_file)).unwrap();
    let schema: Value = serde_json::from_str(&text).unwrap();
    let v = jsonschema::validator_for(&schema).unwrap();
    let errors: Vec<String> = v.iter_errors(doc).map(|e| e.to_string()).collect();
    assert!(
        errors.is_empty(),
        "no valida contra {schema_file}: {errors:?}"
    );
}

#[derive(Default)]
struct Mem(Mutex<Vec<TradingViewAlert>>);

impl AlertStore for Mem {
    async fn append(&self, a: &NewTradingViewAlert) -> Result<TradingViewAlert, String> {
        let mut v = self.0.lock().unwrap();
        let saved = TradingViewAlert {
            seq: v.len() as i64 + 1,
            received_at: a.received_at,
            ticker: a.ticker.clone(),
            exchange: a.exchange.clone(),
            interval: a.interval.clone(),
            price: a.price,
            alert_time: a.alert_time,
            message: a.message.clone(),
        };
        v.push(saved.clone());
        Ok(saved)
    }

    async fn latest(&self, limit: u32) -> Result<Vec<TradingViewAlert>, String> {
        let v = self.0.lock().unwrap();
        Ok(v.iter().rev().take(limit as usize).cloned().collect())
    }
}

fn now() -> DateTime<Utc> {
    "2026-11-30T12:00:00Z".parse().unwrap()
}

fn cfg() -> TradingViewConfig {
    TradingViewConfig::from_toml(CONFIG).unwrap()
}

fn secret() -> Secret {
    cfg().secret(Some(SECRET.into())).unwrap()
}

struct Call<'a> {
    method: &'a str,
    path: &'a str,
    query: Option<&'a str>,
    content_type: Option<&'a str>,
    body: String,
}

fn post(body: &Value) -> Call<'static> {
    Call {
        method: "POST",
        path: "/api/v1/tradingview/webhook",
        query: None,
        content_type: Some("application/json; charset=utf-8"),
        body: body.to_string(),
    }
}

fn alert() -> Value {
    json!({
        "secret": SECRET,
        "message": "US100 cruzó 21000",
        "ticker": "US100",
        "exchange": "CAPITALCOM",
        "interval": "15",
        "price": "21000.25",
        "time": "2026-11-30T11:59:00Z"
    })
}

async fn call(store: &Mem, limiter: &RateLimiter, c: Call<'_>, at: DateTime<Utc>) -> Reply {
    let s = secret();
    respond_tradingview(
        store,
        &cfg(),
        Ok(&s),
        limiter,
        TvIn {
            method: c.method,
            path: c.path,
            query: c.query,
            content_type: c.content_type,
            body: c.body.as_bytes(),
        },
        at,
    )
    .await
}

fn limiter() -> RateLimiter {
    RateLimiter::new(cfg().rate_per_minute)
}

#[tokio::test]
async fn a_valid_alert_is_saved_in_utc_and_listed() {
    let store = Mem::default();
    let l = limiter();
    assert_valid("tradingview_webhook.v1.schema.json", &alert());
    let r = call(&store, &l, post(&alert()), now()).await;
    assert_eq!(r.status, 200, "{}", r.body);
    let saved: Value = serde_json::from_str(&r.body).unwrap();
    assert_valid("tradingview_alert.v1.schema.json", &saved);
    assert_eq!(saved["received_at"], "2026-11-30T12:00:00Z");
    assert_eq!(saved["price"], "21000.25");
    assert_eq!(saved["alert_time"], "2026-11-30T11:59:00Z");
    // el secreto nunca se guarda ni se devuelve
    assert!(!r.body.contains(SECRET));

    let list = call(
        &store,
        &l,
        Call {
            method: "GET",
            path: "/api/v1/tradingview/alerts",
            query: Some("limit=5"),
            content_type: None,
            body: String::new(),
        },
        now(),
    )
    .await;
    assert_eq!(list.status, 200);
    let arr: Value = serde_json::from_str(&list.body).unwrap();
    assert_eq!(arr.as_array().unwrap().len(), 1);
    assert_valid("tradingview_alert.v1.schema.json", &arr[0]);
}

#[tokio::test]
async fn only_message_and_secret_are_required() {
    let store = Mem::default();
    let body = json!({ "secret": SECRET, "message": "hola" });
    let r = call(&store, &limiter(), post(&body), now()).await;
    assert_eq!(r.status, 200, "{}", r.body);
    let saved: Value = serde_json::from_str(&r.body).unwrap();
    assert_valid("tradingview_alert.v1.schema.json", &saved);
    assert_eq!(saved["ticker"], Value::Null);
}

#[tokio::test]
async fn a_wrong_or_missing_secret_is_401_and_nothing_is_saved() {
    let store = Mem::default();
    let l = limiter();
    for secret in [
        json!("otro"),
        json!(""),
        json!(&SECRET[..SECRET.len() - 1]),
        json!(1),
    ] {
        let mut b = alert();
        b["secret"] = secret;
        assert_eq!(call(&store, &l, post(&b), now()).await.status, 401);
    }
    let mut b = alert();
    b.as_object_mut().unwrap().remove("secret");
    assert_eq!(call(&store, &l, post(&b), now()).await.status, 401);
    assert!(store.0.lock().unwrap().is_empty());
}

#[tokio::test]
async fn off_without_a_secret() {
    let store = Mem::default();
    for value in [None, Some("corto".to_string())] {
        let why = cfg().secret(value).unwrap_err();
        let r = respond_tradingview(
            &store,
            &cfg(),
            Err(why),
            &limiter(),
            TvIn {
                method: "POST",
                path: "/api/v1/tradingview/webhook",
                query: None,
                content_type: Some("application/json"),
                body: alert().to_string().as_bytes(),
            },
            now(),
        )
        .await;
        assert_eq!(r.status, 503);
    }
    assert!(store.0.lock().unwrap().is_empty());
}

#[tokio::test]
async fn bad_requests_are_4xx() {
    let store = Mem::default();
    let l = limiter();
    let mut text = post(&alert());
    text.content_type = Some("text/plain; charset=utf-8");
    assert_eq!(call(&store, &l, text, now()).await.status, 415);
    let mut broken = post(&alert());
    broken.body = "{no es json".into();
    assert_eq!(call(&store, &l, broken, now()).await.status, 400);
    let mut get = post(&alert());
    get.method = "GET";
    assert_eq!(call(&store, &l, get, now()).await.status, 405);
    for (field, value) in [
        ("price", json!(21000.25)),
        ("price", json!("1e5")),
        ("price", json!("21,000")),
        ("time", json!("2026-11-30T11:59:00+01:00")),
        ("ticker", json!("US 100")),
        ("interval", json!("15 min")),
        ("message", json!("   ")),
        ("message", json!("x".repeat(501))),
        ("order", json!("buy")),
    ] {
        let mut b = alert();
        b[field] = value;
        let r = call(&store, &l, post(&b), now()).await;
        assert_eq!(r.status, 400, "{field}: {}", r.body);
    }
    assert!(store.0.lock().unwrap().is_empty());
}

#[tokio::test]
async fn the_rate_limit_counts_every_request_and_frees_after_a_minute() {
    let store = Mem::default();
    let l = RateLimiter::new(2);
    let mut wrong = alert();
    wrong["secret"] = json!("otro");
    assert_eq!(call(&store, &l, post(&wrong), now()).await.status, 401);
    assert_eq!(call(&store, &l, post(&alert()), now()).await.status, 200);
    assert_eq!(call(&store, &l, post(&alert()), now()).await.status, 429);
    let later = now() + TimeDelta::seconds(61);
    assert_eq!(call(&store, &l, post(&alert()), later).await.status, 200);
}

#[tokio::test]
async fn the_list_limit_is_validated() {
    let store = Mem::default();
    for (q, status) in [
        (Some("limit=0"), 400),
        (Some("limit=101"), 400),
        (None, 200),
    ] {
        let r = call(
            &store,
            &limiter(),
            Call {
                method: "GET",
                path: "/api/v1/tradingview/alerts",
                query: q,
                content_type: None,
                body: String::new(),
            },
            now(),
        )
        .await;
        assert_eq!(r.status, status, "{q:?}");
    }
}

#[test]
fn constant_time_eq_compares_whole_values() {
    assert!(constant_time_eq(b"abc", b"abc"));
    assert!(!constant_time_eq(b"abc", b"abd"));
    assert!(!constant_time_eq(b"abc", b"abcd"));
    assert!(!constant_time_eq(b"", b"a"));
    assert!(constant_time_eq(b"", b""));
}

#[test]
fn the_secret_is_not_printed() {
    assert_eq!(format!("{:?}", secret()), "Secret(…)");
}

#[test]
fn the_section_is_validated() {
    let c = cfg();
    assert_eq!(c.secret_env, "CFDS_TV_WEBHOOK_SECRET");
    assert!(c.min_secret_chars >= 32);
    for (from, to) in [
        ("min_secret_chars = 32", "min_secret_chars = 8"),
        ("rate_per_minute = 30", "rate_per_minute = 0"),
        ("max_message_chars = 500", "max_message_chars = 1001"),
        (
            "secret_env = \"CFDS_TV_WEBHOOK_SECRET\"",
            "secret_env = \"bad name\"",
        ),
    ] {
        let bad = CONFIG.replace(from, to);
        assert_ne!(bad, CONFIG, "{from}");
        assert!(TradingViewConfig::from_toml(&bad).is_err(), "{to}");
    }
}

/// Solo informativas: el módulo del webhook no usa el broker, el runner, el riesgo ni las órdenes.
#[test]
fn alerts_never_reach_orders() {
    let src = include_str!("../src/tradingview.rs");
    for banned in [
        "cfds_broker",
        "cfds_runner",
        "cfds_risk",
        "crate::paper",
        "paper_runner",
        "submit",
        "kill_switch",
    ] {
        assert!(
            !src.contains(banned),
            "tradingview.rs no debe usar {banned}"
        );
    }
    // y nada fuera del gateway y la UI lee la tabla
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("..");
    for krate in ["runner", "broker", "risk", "strategy"] {
        let dir = root.join(krate).join("src");
        for entry in std::fs::read_dir(&dir).unwrap() {
            let path = entry.unwrap().path();
            if path.extension().is_some_and(|e| e == "rs") {
                let text = std::fs::read_to_string(&path).unwrap();
                assert!(
                    !text.contains("tradingview"),
                    "{} lee alertas de TradingView",
                    path.display()
                );
            }
        }
    }
}
