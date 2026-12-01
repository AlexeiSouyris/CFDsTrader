//! Ingreso con contraseña y verificación en dos pasos en el gateway (#960, ADR 0014 §1). La
//! lógica vive en `cfds-auth`; acá están las rutas y la guarda de sesión.
//!
//! - **Guarda ([`gate`]):** toda ruta de `/api` pide una sesión válida (cookie `[session] cookie`
//!   de `config/auth.toml`), salvo las exentas de [`is_exempt`]: las rutas de ingreso y alta
//!   (`/api/v1/auth/*`, que se cuidan solas), `GET /api/v1/health` y el webhook de TradingView
//!   (`/api/v1/tradingview/webhook`, que tiene su propio secreto y es lo único que se publica con
//!   Tailscale Funnel). Lo que no es `/api` es la UI compilada: archivos estáticos sin datos, que
//!   hacen falta para dibujar la pantalla de ingreso. Sin sesión: 401 con `auth_error.v1`.
//! - **Antes del alta**, con `before_enrollment = "open"`, la API sigue como hasta hoy (solo en la
//!   tailnet), para que el dueño no quede afuera antes de darse de alta. Desde que la cuenta
//!   existe, siempre se pide sesión (ni `auth_reset` la abre).
//! - **Rutas** (`/api/v1/auth/*`): `GET status`, `POST login`, `POST enroll/start`,
//!   `POST enroll/finish`, `POST logout`, `POST logout_all`. Los `POST` pasan por la misma guarda
//!   anti-CSRF que el resto de las escrituras (token local `x-cfds-token`, JSON y tope del body);
//!   el ingreso y el alta, además, por un límite de pedidos por minuto.
//! - **Cookie:** `HttpOnly`, `SameSite=Strict`, `Path=/`, `Max-Age` de la sesión y `Secure` cuando
//!   el pedido llegó por HTTPS (`Origin: https://…` o `X-Forwarded-Proto: https`, como con
//!   `tailscale serve`).

use cfds_auth::{Auth, AuthError, AuthStore, EnrollFinish, Gate, LoginRequest, Status};
use chrono::{DateTime, SecondsFormat, Utc};
use serde::Deserialize;
use serde_json::json;

use crate::Reply;
use crate::paper::{HttpIn, token_guard, write_guard};
use crate::tradingview::RateLimiter;

/// Prefijo de las rutas del ingreso.
pub const AUTH_PREFIX: &str = "/api/v1/auth/";
/// `GET /api/v1/health`: "ok" en texto, sin sesión ni base (para los scripts que esperan al
/// gateway, como `infra/scripts/ui_liquidez.sh`).
pub const HEALTH: &str = "/api/v1/health";
/// El webhook de TradingView (#944): su propio secreto.
pub const WEBHOOK: &str = "/api/v1/tradingview/webhook";
/// Tope del body de un pedido de ingreso o alta.
pub const MAX_BODY: usize = 4096;

/// `true` si es una ruta del ingreso.
pub fn is_auth_route(path: &str) -> bool {
    path.starts_with(AUTH_PREFIX)
}

/// `true` si la ruta no pide sesión: lo que no es `/api` (la UI estática), el ingreso, la salud y
/// el webhook de TradingView.
pub fn is_exempt(path: &str) -> bool {
    let api = path == "/api" || path.starts_with("/api/");
    !api || is_auth_route(path) || path == HEALTH || path == WEBHOOK
}

/// `GET /api/v1/health`.
pub fn respond_health(method: &str) -> Reply {
    if method == "GET" || method == "HEAD" {
        text_reply(200, "ok")
    } else {
        text_reply(405, "método no permitido")
    }
}

fn text_reply(status: u16, body: &str) -> Reply {
    Reply {
        status,
        content_type: "text/plain; charset=utf-8",
        body: body.to_owned(),
    }
}

fn json_reply(status: u16, value: &serde_json::Value) -> Reply {
    Reply {
        status,
        content_type: "application/json",
        body: value.to_string(),
    }
}

fn utc(t: DateTime<Utc>) -> String {
    t.to_rfc3339_opts(SecondsFormat::Secs, true)
}

/// El cuerpo `auth_error.v1`.
fn error(status: u16, code: &str, message: &str) -> Reply {
    json_reply(status, &json!({ "error": code, "message": message }))
}

/// La cookie de sesión del encabezado `Cookie`, si está.
pub fn session_cookie<'a>(cookie_header: Option<&'a str>, name: &str) -> Option<&'a str> {
    cookie_header?
        .split(';')
        .filter_map(|kv| kv.trim().split_once('='))
        .find(|(k, _)| *k == name)
        .map(|(_, v)| v.trim())
}

/// La respuesta de la guarda a una ruta protegida: `None` si pasa.
pub async fn gate<S: AuthStore>(
    auth: &Auth<S>,
    cookie_header: Option<&str>,
    now: DateTime<Utc>,
) -> Option<Reply> {
    let token = session_cookie(cookie_header, &auth.cfg.cookie);
    match auth.gate(token, now).await {
        Ok(Gate::Open | Gate::Session(_)) => None,
        Ok(Gate::NoSession) => Some(error(
            401,
            "no_session",
            "Tenés que ingresar (la sesión no existe o venció).",
        )),
        Err(_) => Some(error(
            503,
            "unavailable",
            "No se pudo verificar la sesión ahora. Probá en un rato.",
        )),
    }
}

/// Lo que mira [`respond_auth`] de un pedido.
#[derive(Debug, Clone, Copy, Default)]
pub struct AuthIn<'a> {
    pub method: &'a str,
    pub path: &'a str,
    /// El token anti-CSRF del pedido (`x-cfds-token` o el que pone el gateway, ver `ui`).
    pub token: Option<&'a str>,
    pub content_type: Option<&'a str>,
    pub body: &'a [u8],
    pub cookie: Option<&'a str>,
    pub origin: Option<&'a str>,
    pub forwarded_proto: Option<&'a str>,
}

impl AuthIn<'_> {
    fn https(&self) -> bool {
        self.origin.is_some_and(|o| o.starts_with("https://"))
            || self
                .forwarded_proto
                .is_some_and(|p| p.eq_ignore_ascii_case("https"))
    }

    fn http(&self) -> HttpIn<'_> {
        HttpIn {
            method: self.method,
            path: self.path,
            token: self.token,
            content_type: self.content_type,
            body: self.body,
        }
    }
}

/// La respuesta de una ruta del ingreso: más la cookie, y algo para el log (sin secretos).
#[derive(Debug, Clone)]
pub struct AuthReply {
    pub reply: Reply,
    pub set_cookie: Option<String>,
    pub log: Option<String>,
}

impl From<Reply> for AuthReply {
    fn from(reply: Reply) -> Self {
        Self {
            reply,
            set_cookie: None,
            log: None,
        }
    }
}

fn set_cookie(name: &str, value: &str, max_age: i64, secure: bool) -> String {
    format!(
        "{name}={value}; Path=/; Max-Age={max_age}; HttpOnly; SameSite=Strict{}",
        if secure { "; Secure" } else { "" }
    )
}

fn auth_error(e: AuthError) -> AuthReply {
    let (reply, log) = match e {
        AuthError::Invalid => (
            error(401, "invalid", "Email, contraseña o código incorrectos."),
            None,
        ),
        AuthError::Locked { until } => (
            json_reply(
                423,
                &json!({
                    "error": "locked",
                    "message": format!(
                        "Demasiados intentos fallidos. Probá de nuevo después de las {} UTC.",
                        until.format("%H:%M")
                    ),
                    "locked_until": utc(until),
                }),
            ),
            Some(format!("ingreso bloqueado hasta {}", utc(until))),
        ),
        AuthError::NotEnrolled => (
            error(
                409,
                "not_enrolled",
                "Todavía no hay cuenta: hacé el alta con el código de auth_enroll.",
            ),
            None,
        ),
        AuthError::AlreadyEnrolled => (
            error(
                409,
                "already_enrolled",
                "La cuenta ya existe. Para volver a darla de alta, auth_reset en el Mac mini.",
            ),
            None,
        ),
        AuthError::InvalidEnrollCode => (
            error(
                401,
                "invalid_enroll_code",
                "El código de alta no existe, venció o ya se usó.",
            ),
            None,
        ),
        AuthError::BadInput(m) => (error(400, "bad_input", &m), None),
        AuthError::Unavailable(why) => (
            error(
                503,
                "unavailable",
                "El ingreso no está disponible ahora (falta configurarlo o la base no responde).",
            ),
            Some(why),
        ),
    };
    AuthReply {
        reply,
        set_cookie: None,
        log,
    }
}

fn parse<'a, T: Deserialize<'a>>(body: &'a [u8]) -> Result<T, AuthReply> {
    serde_json::from_slice(body)
        .map_err(|_| error(400, "bad_input", "El pedido no tiene el formato esperado.").into())
}

/// `auth_status.v1`.
fn status_json(s: &Status, login_available: bool) -> serde_json::Value {
    json!({
        "enrolled": s.enrolled,
        "required": s.required,
        "signed_in": s.session_expires_at.is_some(),
        "session_expires_at": s.session_expires_at.map(utc),
        "login_available": login_available,
    })
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct LoginBody {
    email: String,
    password: String,
    code: Option<String>,
    recovery_code: Option<String>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct StartBody {
    code: String,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct FinishBody {
    code: String,
    email: String,
    password: String,
    totp: String,
}

/// Atiende `/api/v1/auth/*`. `server_token` es el token local esperado (`None`: escrituras
/// apagadas, y con ellas el ingreso).
pub async fn respond_auth<S: AuthStore>(
    auth: &Auth<S>,
    limiter: &RateLimiter,
    server_token: Option<&str>,
    req: AuthIn<'_>,
    now: DateTime<Utc>,
) -> AuthReply {
    let route = req.path.strip_prefix(AUTH_PREFIX).unwrap_or("");
    let cookie = session_cookie(req.cookie, &auth.cfg.cookie);
    let known = matches!(
        route,
        "status" | "login" | "enroll/start" | "enroll/finish" | "logout" | "logout_all"
    );
    if !known {
        return text_reply(404, "no encontrado").into();
    }
    let want = if route == "status" { "GET" } else { "POST" };
    if req.method != want {
        return text_reply(405, "método no permitido").into();
    }
    if route == "status" {
        return match auth.status(cookie, now).await {
            Ok(s) => json_reply(200, &status_json(&s, auth.key_problem().is_none())).into(),
            Err(e) => auth_error(e),
        };
    }
    // Escrituras: la guarda anti-CSRF de siempre. logout y logout_all no necesitan body.
    let refused = if matches!(route, "logout" | "logout_all") {
        token_guard(server_token, &req.http())
    } else {
        write_guard(server_token, &req.http(), MAX_BODY)
    };
    if let Some(r) = refused {
        return r.into();
    }
    let secure = req.https();
    let name = &auth.cfg.cookie;
    let clear = set_cookie(name, "", 0, secure);
    match route {
        "logout" => match auth.logout(cookie, now).await {
            Ok(()) => AuthReply {
                reply: json_reply(
                    200,
                    &json!({ "signed_in": false, "session_expires_at": null }),
                ),
                set_cookie: Some(clear),
                log: None,
            },
            Err(e) => auth_error(e),
        },
        "logout_all" => {
            match auth.session(cookie, now).await {
                Ok(Some(_)) => {}
                Ok(None) => {
                    return error(401, "no_session", "Tenés que ingresar (la sesión venció).")
                        .into();
                }
                Err(e) => return auth_error(e),
            }
            match auth.logout_all(now, "desde Ajustes").await {
                Ok(n) => AuthReply {
                    reply: json_reply(
                        200,
                        &json!({ "signed_in": false, "session_expires_at": null }),
                    ),
                    set_cookie: Some(clear),
                    log: Some(format!("cerradas todas las sesiones ({n})")),
                },
                Err(e) => auth_error(e),
            }
        }
        _ => {
            // Ingreso y alta: límite de pedidos por minuto, para todos juntos.
            if !limiter.allow(now) {
                return AuthReply {
                    reply: error(
                        429,
                        "rate_limited",
                        "Demasiados intentos seguidos. Esperá un minuto.",
                    ),
                    set_cookie: None,
                    log: Some("límite de pedidos de ingreso por minuto".into()),
                };
            }
            let max_age = auth.cfg.session.num_seconds();
            let with_session = |token: &str, body: serde_json::Value| AuthReply {
                reply: json_reply(200, &body),
                set_cookie: Some(set_cookie(name, token, max_age, secure)),
                log: None,
            };
            match route {
                "login" => {
                    let b: LoginBody = match parse(req.body) {
                        Ok(b) => b,
                        Err(r) => return r,
                    };
                    let r = LoginRequest {
                        email: &b.email,
                        password: &b.password,
                        code: b.code.as_deref(),
                        recovery_code: b.recovery_code.as_deref(),
                    };
                    match auth.login(&r, now).await {
                        Ok(s) => with_session(
                            &s.token,
                            json!({ "signed_in": true, "session_expires_at": utc(s.expires_at) }),
                        ),
                        Err(e) => auth_error(e),
                    }
                }
                "enroll/start" => {
                    let b: StartBody = match parse(req.body) {
                        Ok(b) => b,
                        Err(r) => return r,
                    };
                    match auth.enroll_start(&b.code, now).await {
                        Ok(s) => json_reply(
                            200,
                            &json!({
                                "otpauth_uri": s.otpauth_uri,
                                "secret": s.secret,
                                "issuer": s.issuer,
                                "account": s.account,
                            }),
                        )
                        .into(),
                        Err(e) => auth_error(e),
                    }
                }
                _ => {
                    let b: FinishBody = match parse(req.body) {
                        Ok(b) => b,
                        Err(r) => return r,
                    };
                    let f = EnrollFinish {
                        code: &b.code,
                        email: &b.email,
                        password: &b.password,
                        totp: &b.totp,
                    };
                    match auth.enroll_finish(&f, now).await {
                        Ok(d) => with_session(
                            &d.session.token,
                            json!({
                                "recovery_codes": d.recovery_codes,
                                "session_expires_at": utc(d.session.expires_at),
                            }),
                        ),
                        Err(e) => auth_error(e),
                    }
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_login_health_webhook_and_ui_are_exempt() {
        for p in [
            "/",
            "/index.html",
            "/assets/index-abc.js",
            "/manifest.webmanifest",
            "/api/v1/auth/status",
            "/api/v1/auth/login",
            "/api/v1/auth/enroll/start",
            "/api/v1/health",
            "/api/v1/tradingview/webhook",
        ] {
            assert!(is_exempt(p), "{p}");
        }
        for p in [
            "/api",
            "/api/",
            "/api/v1/liquidity",
            "/api/v1/tradingview/alerts",
            "/api/v1/tradingview/webhook/x",
            "/api/v1/paper/orders",
            "/api/v1/ibkr/live",
            "/api/v1/lab/jobs/1/events",
            "/api/v1/healthz",
            "/api/v1/authx",
        ] {
            assert!(!is_exempt(p), "{p}");
        }
    }

    #[test]
    fn reads_the_session_cookie() {
        let h = Some("cfds_ui=abc; cfds_session=tok123 ; otro=1");
        assert_eq!(session_cookie(h, "cfds_session"), Some("tok123"));
        assert_eq!(session_cookie(h, "nada"), None);
        assert_eq!(session_cookie(None, "cfds_session"), None);
    }

    #[test]
    fn the_cookie_is_httponly_strict_and_secure_over_https() {
        let c = set_cookie("cfds_session", "t", 604_800, true);
        assert_eq!(
            c,
            "cfds_session=t; Path=/; Max-Age=604800; HttpOnly; SameSite=Strict; Secure"
        );
        assert!(!set_cookie("cfds_session", "t", 1, false).contains("Secure"));
        let https = AuthIn {
            origin: Some("https://mac.tail1234.ts.net"),
            ..AuthIn::default()
        };
        assert!(https.https());
        let fwd = AuthIn {
            forwarded_proto: Some("HTTPS"),
            ..AuthIn::default()
        };
        assert!(fwd.https());
        assert!(
            !AuthIn {
                origin: Some("http://localhost:5173"),
                ..AuthIn::default()
            }
            .https()
        );
    }
}
