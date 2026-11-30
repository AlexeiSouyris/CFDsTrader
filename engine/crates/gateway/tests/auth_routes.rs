//! Ingreso en el gateway (#960, ADR 0014 §1), sin base: la tienda en memoria de `cfds-auth`.
//! Rutas `/api/v1/auth/*`, la guarda de sesión de la API (401 sin sesión), la cookie, el límite
//! de pedidos, la guarda anti-CSRF y que el webhook de TradingView siga andando sin sesión.

use std::path::PathBuf;
use std::sync::Mutex;

use cfds_auth::totp::Totp;
use cfds_auth::{Auth, AuthConfig, BeforeEnrollment, MemStore, REPO_CONFIG};
use cfds_gateway::auth::{
    AuthIn, AuthReply, HEALTH, WEBHOOK, gate, is_exempt, respond_auth, respond_health,
};
use cfds_gateway::tradingview::{
    AlertStore, RateLimiter, TradingViewConfig, TvIn, respond_tradingview,
};
use cfds_storage::{NewTradingViewAlert, TradingViewAlert};
use chrono::{DateTime, TimeDelta, Utc};
use serde_json::{Value, json};

const GATEWAY: &str = include_str!("../../../../config/gateway.toml");
const KEY: &str = "8f1e2d3c4b5a69788796a5b4c3d2e1f00112233445566778899aabbccddeeff0";
const CSRF: &str = "token-local-de-prueba-0123456789";
const EMAIL: &str = "dueno@ejemplo.com";
const PASSWORD: &str = "una contraseña bien larga";

fn contracts() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../../contracts")
}

fn assert_valid(schema_file: &str, def: Option<&str>, doc: &Value) {
    let text = std::fs::read_to_string(contracts().join(schema_file)).unwrap();
    let mut schema: Value = serde_json::from_str(&text).unwrap();
    if let Some(d) = def {
        let defs = schema["$defs"].clone();
        schema = defs[d].clone();
        schema["$defs"] = defs;
    }
    let v = jsonschema::validator_for(&schema).unwrap();
    let errors: Vec<String> = v.iter_errors(doc).map(|e| e.to_string()).collect();
    assert!(
        errors.is_empty(),
        "no valida contra {schema_file} {def:?}: {errors:?}\n{doc}"
    );
}

fn t0() -> DateTime<Utc> {
    "2026-11-30T12:00:00Z".parse().unwrap()
}

const T: Totp = Totp {
    digits: 6,
    step_secs: 30,
    skew_steps: 1,
};

struct Gw {
    auth: Auth<MemStore>,
    limiter: RateLimiter,
}

fn gw() -> Gw {
    let cfg = AuthConfig::from_toml(REPO_CONFIG).unwrap();
    Gw {
        limiter: RateLimiter::new(cfg.rate_per_minute),
        auth: Auth::new(MemStore::default(), cfg, Some(KEY)),
    }
}

struct Req<'a> {
    method: &'a str,
    path: &'a str,
    body: Value,
    cookie: Option<String>,
    origin: Option<&'a str>,
    csrf: Option<&'a str>,
}

fn post<'a>(path: &'a str, body: Value) -> Req<'a> {
    Req {
        method: "POST",
        path,
        body,
        cookie: None,
        origin: Some("http://localhost:5173"),
        csrf: Some(CSRF),
    }
}

async fn call(g: &Gw, r: Req<'_>, at: DateTime<Utc>) -> AuthReply {
    let body = r.body.to_string();
    respond_auth(
        &g.auth,
        &g.limiter,
        Some(CSRF),
        AuthIn {
            method: r.method,
            path: r.path,
            token: r.csrf,
            content_type: Some("application/json"),
            body: body.as_bytes(),
            cookie: r.cookie.as_deref(),
            origin: r.origin,
            forwarded_proto: None,
        },
        at,
    )
    .await
}

fn json_of(r: &AuthReply) -> Value {
    serde_json::from_str(&r.reply.body).unwrap_or_else(|_| panic!("{}", r.reply.body))
}

/// El valor de la cookie de sesión que puso la respuesta.
fn cookie_of(r: &AuthReply) -> String {
    let c = r.set_cookie.as_deref().expect("sin Set-Cookie");
    let v = c.split(';').next().unwrap();
    v.to_owned()
}

/// Alta completa por HTTP. Devuelve la cookie (`cfds_session=…`) y el secreto TOTP.
async fn enroll(g: &Gw) -> (String, Vec<u8>, Vec<String>) {
    let (code, _) = g.auth.issue_enroll_code(t0()).await.unwrap();
    let start = call(
        g,
        post("/api/v1/auth/enroll/start", json!({ "code": code })),
        t0(),
    )
    .await;
    assert_eq!(start.reply.status, 200, "{}", start.reply.body);
    let sj = json_of(&start);
    assert_valid(
        "auth_enroll.v1.schema.json",
        Some("start_request"),
        &json!({ "code": code }),
    );
    assert_valid("auth_enroll.v1.schema.json", Some("start_reply"), &sj);
    let secret = data_encoding::BASE32_NOPAD
        .decode(sj["secret"].as_str().unwrap().as_bytes())
        .unwrap();
    let finish = json!({
        "code": code,
        "email": EMAIL,
        "password": PASSWORD,
        "totp": T.code_at(&secret, T.step(t0())),
    });
    assert_valid(
        "auth_enroll.v1.schema.json",
        Some("finish_request"),
        &finish,
    );
    let done = call(g, post("/api/v1/auth/enroll/finish", finish), t0()).await;
    assert_eq!(done.reply.status, 200, "{}", done.reply.body);
    let dj = json_of(&done);
    assert_valid("auth_enroll.v1.schema.json", Some("finish_reply"), &dj);
    let codes = dj["recovery_codes"]
        .as_array()
        .unwrap()
        .iter()
        .map(|c| c.as_str().unwrap().to_owned())
        .collect();
    (cookie_of(&done), secret, codes)
}

async fn status(g: &Gw, cookie: Option<String>, at: DateTime<Utc>) -> Value {
    let r = call(
        g,
        Req {
            method: "GET",
            cookie,
            ..post("/api/v1/auth/status", Value::Null)
        },
        at,
    )
    .await;
    assert_eq!(r.reply.status, 200);
    let v = json_of(&r);
    assert_valid("auth_status.v1.schema.json", None, &v);
    v
}

#[tokio::test]
async fn before_enrollment_the_api_stays_open_and_status_says_so() {
    let g = gw();
    assert_eq!(gate(&g.auth, None, t0()).await, None);
    let s = status(&g, None, t0()).await;
    assert_eq!(s["enrolled"], false);
    assert_eq!(s["required"], false);
    assert_eq!(s["login_available"], true);
    // Con before_enrollment = "closed", 401 desde ya.
    let mut cfg = AuthConfig::from_toml(REPO_CONFIG).unwrap();
    cfg.before_enrollment = BeforeEnrollment::Closed;
    let closed = Auth::new(MemStore::default(), cfg, Some(KEY));
    let r = gate(&closed, None, t0()).await.unwrap();
    assert_eq!(r.status, 401);
}

#[tokio::test]
async fn after_enrollment_every_protected_route_needs_a_session() {
    let g = gw();
    let (cookie, _, _) = enroll(&g).await;
    assert!(cookie.starts_with("cfds_session="));
    // Sin cookie, con otra cookie o con una inventada: 401 con auth_error.v1.
    for c in [
        None,
        Some("cfds_ui=abc".to_owned()),
        Some(format!("cfds_session={}", "0".repeat(64))),
    ] {
        let r = gate(&g.auth, c.as_deref(), t0())
            .await
            .expect("debería rechazar");
        assert_eq!(r.status, 401);
        let v: Value = serde_json::from_str(&r.body).unwrap();
        assert_valid("auth_error.v1.schema.json", None, &v);
        assert_eq!(v["error"], "no_session");
    }
    // Con la cookie de la sesión: pasa.
    let header = format!("cfds_ui=abc; {cookie}");
    assert_eq!(gate(&g.auth, Some(&header), t0()).await, None);
    let s = status(&g, Some(cookie.clone()), t0()).await;
    assert_eq!(s["signed_in"], true);
    assert_eq!(s["session_expires_at"], "2026-12-07T12:00:00Z");
    // Vencida a los 7 días.
    let r = gate(&g.auth, Some(&cookie), t0() + TimeDelta::days(7)).await;
    assert_eq!(r.map(|r| r.status), Some(401));
    // Las rutas que siempre pasan, y las que no.
    for p in [
        "/api/v1/auth/status",
        HEALTH,
        WEBHOOK,
        "/",
        "/assets/app.js",
    ] {
        assert!(is_exempt(p), "{p}");
    }
    for p in [
        "/api/v1/liquidity",
        "/api/v1/paper/orders",
        "/api/v1/tradingview/alerts",
        "/api/v1/ibkr/live",
    ] {
        assert!(!is_exempt(p), "{p}");
    }
    assert_eq!(respond_health("GET").body, "ok");
    assert_eq!(respond_health("POST").status, 405);
}

#[tokio::test]
async fn login_sets_a_strict_httponly_cookie_and_rejects_bad_credentials() {
    let g = gw();
    let (_, secret, _) = enroll(&g).await;
    let at = t0() + TimeDelta::seconds(60);
    let code = T.code_at(&secret, T.step(at));
    // Contraseña equivocada: 401 genérico, sin cookie.
    let bad = call(
        &g,
        post(
            "/api/v1/auth/login",
            json!({ "email": EMAIL, "password": "otra contraseña larga", "code": code }),
        ),
        at,
    )
    .await;
    assert_eq!(bad.reply.status, 401);
    assert!(bad.set_cookie.is_none());
    assert_eq!(json_of(&bad)["error"], "invalid");
    // Bueno, desde HTTPS (tailscale serve): Secure.
    let body = json!({ "email": EMAIL, "password": PASSWORD, "code": code });
    assert_valid("auth_login.v1.schema.json", None, &body);
    let ok = call(
        &g,
        Req {
            origin: Some("https://mac.tail1234.ts.net"),
            ..post("/api/v1/auth/login", body.clone())
        },
        at,
    )
    .await;
    assert_eq!(ok.reply.status, 200, "{}", ok.reply.body);
    let j = json_of(&ok);
    let reply_schema = "auth_login.v1.schema.json";
    assert_valid(reply_schema, Some("reply"), &j);
    let set = ok.set_cookie.clone().unwrap();
    for part in [
        "HttpOnly",
        "SameSite=Strict",
        "Secure",
        "Path=/",
        "Max-Age=604800",
    ] {
        assert!(set.contains(part), "{set}");
    }
    // El mismo código otra vez (reuso): 401.
    let again = call(&g, post("/api/v1/auth/login", body), at).await;
    assert_eq!(again.reply.status, 401);
    // Por HTTP local: sin Secure.
    let at2 = at + TimeDelta::seconds(30);
    let local = call(
        &g,
        post(
            "/api/v1/auth/login",
            json!({ "email": EMAIL, "password": PASSWORD, "code": T.code_at(&secret, T.step(at2)) }),
        ),
        at2,
    )
    .await;
    assert_eq!(local.reply.status, 200);
    assert!(!local.set_cookie.unwrap().contains("Secure"));
}

#[tokio::test]
async fn lockout_returns_423_with_the_unlock_time() {
    let g = gw();
    let (_, _, _) = enroll(&g).await;
    let at = t0() + TimeDelta::minutes(1);
    let bad = json!({ "email": EMAIL, "password": "equivocada pero larga", "code": "123456" });
    for _ in 0..4 {
        let r = call(&g, post("/api/v1/auth/login", bad.clone()), at).await;
        assert_eq!(r.reply.status, 401);
    }
    let r = call(&g, post("/api/v1/auth/login", bad), at).await;
    assert_eq!(r.reply.status, 423);
    let v = json_of(&r);
    assert_valid("auth_error.v1.schema.json", None, &v);
    assert_eq!(v["error"], "locked");
    assert_eq!(v["locked_until"], "2026-11-30T12:16:00Z");
    assert!(r.log.is_some());
}

#[tokio::test]
async fn recovery_code_login_works_once() {
    let g = gw();
    let (_, _, codes) = enroll(&g).await;
    let at = t0() + TimeDelta::minutes(1);
    let body = json!({ "email": EMAIL, "password": PASSWORD, "recovery_code": codes[0] });
    assert_valid("auth_login.v1.schema.json", None, &body);
    assert_eq!(
        call(&g, post("/api/v1/auth/login", body.clone()), at)
            .await
            .reply
            .status,
        200
    );
    assert_eq!(
        call(&g, post("/api/v1/auth/login", body), at)
            .await
            .reply
            .status,
        401
    );
    // Los dos factores a la vez: 400.
    let both = json!({ "email": EMAIL, "password": PASSWORD, "code": "123456", "recovery_code": codes[1] });
    assert_eq!(
        call(&g, post("/api/v1/auth/login", both), at)
            .await
            .reply
            .status,
        400
    );
}

#[tokio::test]
async fn logout_and_logout_all() {
    let g = gw();
    let (cookie, secret, _) = enroll(&g).await;
    let at = t0() + TimeDelta::minutes(1);
    let second = call(
        &g,
        post(
            "/api/v1/auth/login",
            json!({ "email": EMAIL, "password": PASSWORD, "code": T.code_at(&secret, T.step(at)) }),
        ),
        at,
    )
    .await;
    let cookie2 = cookie_of(&second);
    // Cerrar sesión: borra la cookie y la revoca.
    let out = call(
        &g,
        Req {
            cookie: Some(cookie.clone()),
            ..post("/api/v1/auth/logout", json!({}))
        },
        at,
    )
    .await;
    assert_eq!(out.reply.status, 200);
    assert!(out.set_cookie.as_ref().unwrap().contains("Max-Age=0"));
    assert_valid("auth_login.v1.schema.json", Some("reply"), &json_of(&out));
    assert!(gate(&g.auth, Some(&cookie), at).await.is_some());
    assert!(gate(&g.auth, Some(&cookie2), at).await.is_none());
    // Cerrar todas: sin sesión, 401; con sesión, cierra todas.
    let anon = call(&g, post("/api/v1/auth/logout_all", json!({})), at).await;
    assert_eq!(anon.reply.status, 401);
    let all = call(
        &g,
        Req {
            cookie: Some(cookie2.clone()),
            ..post("/api/v1/auth/logout_all", json!({}))
        },
        at,
    )
    .await;
    assert_eq!(all.reply.status, 200);
    assert!(gate(&g.auth, Some(&cookie2), at).await.is_some());
}

#[tokio::test]
async fn writes_need_the_csrf_token_json_and_respect_the_rate_limit() {
    let g = gw();
    // Sin el token anti-CSRF: 403.
    let r = call(
        &g,
        Req {
            csrf: None,
            ..post(
                "/api/v1/auth/login",
                json!({ "email": EMAIL, "password": PASSWORD, "code": "123456" }),
            )
        },
        t0(),
    )
    .await;
    assert_eq!(r.reply.status, 403);
    // Método y ruta.
    let r = call(
        &g,
        Req {
            method: "GET",
            ..post("/api/v1/auth/login", Value::Null)
        },
        t0(),
    )
    .await;
    assert_eq!(r.reply.status, 405);
    assert_eq!(
        call(&g, post("/api/v1/auth/nada", json!({})), t0())
            .await
            .reply
            .status,
        404
    );
    // Campos desconocidos: 400.
    let r = call(
        &g,
        post(
            "/api/v1/auth/enroll/start",
            json!({ "code": "x", "extra": 1 }),
        ),
        t0(),
    )
    .await;
    assert_eq!(r.reply.status, 400);
    // Código de alta inexistente: 401 invalid_enroll_code.
    let r = call(
        &g,
        post("/api/v1/auth/enroll/start", json!({ "code": "AAAA-BBBB" })),
        t0(),
    )
    .await;
    assert_eq!(r.reply.status, 401);
    assert_eq!(json_of(&r)["error"], "invalid_enroll_code");
    // Límite por minuto (10, ya se usaron 2 arriba que pasaron la guarda).
    let mut last = 0;
    for _ in 0..12 {
        last = call(
            &g,
            post("/api/v1/auth/enroll/start", json!({ "code": "AAAA" })),
            t0(),
        )
        .await
        .reply
        .status;
    }
    assert_eq!(last, 429);
    // Al minuto siguiente, vuelve.
    let later = t0() + TimeDelta::seconds(61);
    let r = call(
        &g,
        post("/api/v1/auth/enroll/start", json!({ "code": "AAAA" })),
        later,
    )
    .await;
    assert_eq!(r.reply.status, 401);
}

#[tokio::test]
async fn without_the_key_login_and_enrollment_are_unavailable() {
    let cfg = AuthConfig::from_toml(REPO_CONFIG).unwrap();
    let g = Gw {
        limiter: RateLimiter::new(cfg.rate_per_minute),
        auth: Auth::new(MemStore::default(), cfg, None),
    };
    let (code, _) = g.auth.issue_enroll_code(t0()).await.unwrap();
    let r = call(
        &g,
        post("/api/v1/auth/enroll/start", json!({ "code": code })),
        t0(),
    )
    .await;
    assert_eq!(r.reply.status, 503);
    assert!(!r.reply.body.contains(KEY));
    assert_eq!(status(&g, None, t0()).await["login_available"], false);
}

#[derive(Default)]
struct Alerts(Mutex<Vec<TradingViewAlert>>);

impl AlertStore for Alerts {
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

#[tokio::test]
async fn the_tradingview_webhook_still_works_without_a_session() {
    let g = gw();
    let _ = enroll(&g).await;
    // La guarda no se aplica al webhook (es exento) y sí a la lista de alertas.
    assert!(is_exempt(WEBHOOK));
    assert!(gate(&g.auth, None, t0()).await.is_some());
    let tv = TradingViewConfig::from_toml(GATEWAY).unwrap();
    let secret_value = "0123456789abcdef0123456789abcdef-test";
    let secret = tv.secret(Some(secret_value.into())).unwrap();
    let store = Alerts::default();
    let body = json!({ "secret": secret_value, "message": "US100 cruzó 21000" }).to_string();
    let r = respond_tradingview(
        &store,
        &tv,
        Ok(&secret),
        &RateLimiter::new(tv.rate_per_minute),
        TvIn {
            method: "POST",
            path: WEBHOOK,
            query: None,
            content_type: Some("application/json"),
            body: body.as_bytes(),
        },
        t0(),
    )
    .await;
    assert_eq!(r.status, 200, "{}", r.body);
}
