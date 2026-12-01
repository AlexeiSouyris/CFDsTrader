//! Ruta del copiloto local (#1125, épica #1031).
//!
//! `POST /api/v1/copilot/chat` (`copilot_request.v1`) → `application/x-ndjson`, una línea
//! `copilot_event.v1` por evento, en streaming. El gateway no habla con el modelo: reenvía el
//! pedido tal cual al servicio Python del copiloto (`[copilot] upstream`, solo 127.0.0.1, #1124) y
//! pasa su respuesta línea por línea.
//!
//! - Sesión: la guarda de siempre (`auth::gate`) antes de llegar acá. La cookie de la persona se
//!   reenvía en `X-Cfds-Cookie` para que las herramientas del copiloto lean con sus permisos.
//! - Anti-CSRF y cuerpo: `write_guard` (token local, JSON, tope de bytes), como cualquier `POST`.
//! - Límite: `[copilot] rate_per_minute` pedidos por minuto para todo el gateway.
//! - Si el servicio no está o tarda más de `timeout_secs`, sale un evento `error`.
//!
//! No escribe nada ni envía órdenes.

use std::net::SocketAddr;
use std::time::Duration;

use chrono::{DateTime, Utc};
use http_body_util::{BodyExt, Full};
use hyper::Request;
use hyper::body::Bytes;
use hyper_util::rt::TokioIo;
use serde::Deserialize;
use serde_json::json;
use tokio::net::TcpStream;
use tokio::sync::mpsc;

use crate::ibkr_live::SseBody;
use crate::paper::{HttpIn, write_guard};
use crate::tradingview::RateLimiter;
use crate::{Reply, text};

pub const CHAT: &str = "/api/v1/copilot/chat";

pub fn is_copilot_route(path: &str) -> bool {
    path == CHAT
}

/// `[copilot]` de `config/gateway.toml`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CopilotConfig {
    pub upstream: SocketAddr,
    pub rate_per_minute: usize,
    pub max_body_bytes: usize,
    pub timeout: Duration,
}

impl CopilotConfig {
    pub fn from_toml(gateway: &str) -> Result<Self, String> {
        #[derive(Deserialize)]
        struct Raw {
            copilot: RawSection,
        }
        #[derive(Deserialize)]
        #[serde(deny_unknown_fields)]
        struct RawSection {
            upstream: String,
            rate_per_minute: usize,
            max_body_bytes: usize,
            timeout_secs: u64,
        }
        let raw = toml::from_str::<Raw>(gateway)
            .map_err(|e| e.to_string())?
            .copilot;
        let upstream: SocketAddr = raw
            .upstream
            .parse()
            .map_err(|_| format!("copilot.upstream inválido: {}", raw.upstream))?;
        if !upstream.ip().is_loopback() {
            return Err("copilot.upstream tiene que ser 127.0.0.1".into());
        }
        if !(1..=120).contains(&raw.rate_per_minute) {
            return Err("copilot.rate_per_minute tiene que estar entre 1 y 120".into());
        }
        if !(1024..=1_000_000).contains(&raw.max_body_bytes) {
            return Err("copilot.max_body_bytes tiene que estar entre 1024 y 1000000".into());
        }
        if !(1..=1800).contains(&raw.timeout_secs) {
            return Err("copilot.timeout_secs tiene que estar entre 1 y 1800".into());
        }
        Ok(Self {
            upstream,
            rate_per_minute: raw.rate_per_minute,
            max_body_bytes: raw.max_body_bytes,
            timeout: Duration::from_secs(raw.timeout_secs),
        })
    }
}

pub enum CopilotReply {
    Reply(Reply),
    Stream(SseBody),
}

fn error_line(message: &str) -> Bytes {
    let mut line = json!({ "type": "error", "message": message }).to_string();
    line.push('\n');
    Bytes::from(line)
}

/// Atiende `POST /api/v1/copilot/chat`.
pub fn respond_copilot(
    cfg: &CopilotConfig,
    limiter: &RateLimiter,
    token: Option<&str>,
    cookie: Option<&str>,
    req: HttpIn<'_>,
    now: DateTime<Utc>,
) -> CopilotReply {
    if req.method != "POST" {
        return CopilotReply::Reply(text(405, "solo POST"));
    }
    if let Some(refused) = write_guard(token, &req, cfg.max_body_bytes) {
        return CopilotReply::Reply(refused);
    }
    // El servicio valida el pedido entero (`copilot_request.v1`); acá solo que sea un objeto con
    // una pregunta, para no gastar el límite en basura.
    let ok = serde_json::from_slice::<serde_json::Value>(req.body)
        .ok()
        .is_some_and(|v| v.get("question").is_some_and(|q| q.is_string()));
    if !ok {
        return CopilotReply::Reply(text(400, "no es un pedido del copiloto válido"));
    }
    if !limiter.allow(now) {
        return CopilotReply::Reply(text(429, "demasiadas preguntas: esperá un minuto"));
    }
    let (tx, rx) = mpsc::channel(64);
    let body = Bytes::copy_from_slice(req.body);
    let cookie = cookie.map(str::to_owned);
    let (upstream, timeout) = (cfg.upstream, cfg.timeout);
    tokio::spawn(async move {
        let run = forward(upstream, body, cookie, tx.clone());
        match tokio::time::timeout(timeout, run).await {
            Ok(Ok(())) => {}
            Ok(Err(m)) => {
                eprintln!("gateway: copilot: {m}");
                let _ = tx.send(error_line("el copiloto local no respondió")).await;
            }
            Err(_) => {
                let _ = tx.send(error_line("el copiloto tardó demasiado")).await;
            }
        }
    });
    CopilotReply::Stream(SseBody::new(rx))
}

/// Manda el pedido al servicio y pasa cada pedazo de la respuesta a `tx`.
async fn forward(
    upstream: SocketAddr,
    body: Bytes,
    cookie: Option<String>,
    tx: mpsc::Sender<Bytes>,
) -> Result<(), String> {
    let stream = TcpStream::connect(upstream)
        .await
        .map_err(|e| format!("conectar: {e}"))?;
    let (mut sender, conn) = hyper::client::conn::http1::handshake(TokioIo::new(stream))
        .await
        .map_err(|e| format!("handshake: {e}"))?;
    tokio::spawn(async move {
        let _ = conn.await;
    });
    let mut builder = Request::post("/chat")
        .header("host", upstream.to_string())
        .header("content-type", "application/json");
    if let Some(c) = cookie {
        builder = builder.header("x-cfds-cookie", c);
    }
    let req = builder
        .body(Full::new(body))
        .map_err(|e| format!("pedido: {e}"))?;
    let mut res = sender
        .send_request(req)
        .await
        .map_err(|e| format!("enviar: {e}"))?;
    if res.status() != hyper::StatusCode::OK {
        let msg = if res.status() == hyper::StatusCode::TOO_MANY_REQUESTS {
            "el copiloto está respondiendo otra pregunta: probá en un momento"
        } else {
            "el copiloto rechazó la pregunta"
        };
        let _ = tx.send(error_line(msg)).await;
        return Ok(());
    }
    while let Some(frame) = res.body_mut().frame().await {
        let frame = frame.map_err(|e| format!("leer: {e}"))?;
        if let Ok(data) = frame.into_data()
            && tx.send(data).await.is_err()
        {
            // La UI cerró la conexión: no hace falta seguir leyendo.
            return Ok(());
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    use tokio::net::TcpListener;

    const TOML: &str = "[copilot]\nupstream = \"127.0.0.1:8791\"\nrate_per_minute = 2\nmax_body_bytes = 16384\ntimeout_secs = 5\n";

    fn http<'a>(body: &'a [u8], token: Option<&'a str>) -> HttpIn<'a> {
        HttpIn {
            method: "POST",
            path: CHAT,
            token,
            content_type: Some("application/json"),
            body,
        }
    }

    fn now() -> DateTime<Utc> {
        "2026-12-01T07:00:00Z".parse().unwrap()
    }

    async fn collect(body: SseBody) -> String {
        let bytes = body.collect().await.unwrap().to_bytes();
        String::from_utf8(bytes.to_vec()).unwrap()
    }

    #[test]
    fn config_only_loopback() {
        assert!(CopilotConfig::from_toml(TOML).is_ok());
        let bad = TOML.replace("127.0.0.1:8791", "10.0.0.5:8791");
        assert!(CopilotConfig::from_toml(&bad).is_err());
        let real = include_str!("../../../../config/gateway.toml");
        assert!(
            CopilotConfig::from_toml(real)
                .unwrap()
                .upstream
                .ip()
                .is_loopback()
        );
    }

    #[tokio::test]
    async fn refuses_before_forwarding() {
        let cfg = CopilotConfig::from_toml(TOML).unwrap();
        let lim = RateLimiter::new(2);
        let q = br#"{"question":"hola","screen":{"view":"brief"}}"#;
        let get = HttpIn {
            method: "GET",
            ..http(q, Some("t"))
        };
        let status = |r: CopilotReply| match r {
            CopilotReply::Reply(r) => r.status,
            CopilotReply::Stream(_) => 200,
        };
        assert_eq!(
            status(respond_copilot(&cfg, &lim, Some("t"), None, get, now())),
            405
        );
        // sin token anti-CSRF
        assert_eq!(
            status(respond_copilot(
                &cfg,
                &lim,
                Some("t"),
                None,
                http(q, None),
                now()
            )),
            403
        );
        let bad = br#"{"q":1}"#;
        assert_eq!(
            status(respond_copilot(
                &cfg,
                &lim,
                Some("t"),
                None,
                http(bad, Some("t")),
                now()
            )),
            400
        );
    }

    #[tokio::test]
    async fn forwards_and_streams_then_rate_limits() {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        let server = tokio::spawn(async move {
            let (mut s, _) = listener.accept().await.unwrap();
            let mut buf = vec![0u8; 4096];
            let mut got = Vec::new();
            loop {
                let n = s.read(&mut buf).await.unwrap();
                got.extend_from_slice(&buf[..n]);
                let t = String::from_utf8_lossy(&got);
                if t.contains("\r\n\r\n") && t.ends_with('}') {
                    break;
                }
            }
            s.write_all(
                b"HTTP/1.1 200 OK\r\nContent-Type: application/x-ndjson\r\nConnection: close\r\n\r\n\
                  {\"type\":\"text\",\"text\":\"Hola [pantalla].\",\"sources\":[\"pantalla\"],\"cited\":true}\n\
                  {\"type\":\"done\",\"sources\":[]}\n",
            )
            .await
            .unwrap();
            String::from_utf8(got).unwrap()
        });
        let cfg = CopilotConfig {
            upstream: addr,
            ..CopilotConfig::from_toml(TOML).unwrap()
        };
        let lim = RateLimiter::new(1);
        let q = br#"{"question":"hola","screen":{"view":"brief"}}"#;
        let CopilotReply::Stream(body) = respond_copilot(
            &cfg,
            &lim,
            Some("t"),
            Some("cfds_session=abc"),
            http(q, Some("t")),
            now(),
        ) else {
            panic!("tenía que abrir el stream");
        };
        let out = collect(body).await;
        assert!(
            out.contains("\"type\":\"text\"")
                && out.ends_with("{\"type\":\"done\",\"sources\":[]}\n")
        );
        let req = server.await.unwrap();
        assert!(req.starts_with("POST /chat HTTP/1.1"));
        assert!(
            req.to_lowercase()
                .contains("x-cfds-cookie: cfds_session=abc")
        );
        assert!(req.ends_with(std::str::from_utf8(q).unwrap()));
        // segundo pedido en el mismo minuto: 429
        match respond_copilot(&cfg, &lim, Some("t"), None, http(q, Some("t")), now()) {
            CopilotReply::Reply(r) => assert_eq!(r.status, 429),
            CopilotReply::Stream(_) => panic!("tenía que limitar"),
        }
    }

    #[tokio::test]
    async fn service_down_is_an_error_event() {
        // Un puerto sin nadie escuchando.
        let l = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = l.local_addr().unwrap();
        drop(l);
        let cfg = CopilotConfig {
            upstream: addr,
            ..CopilotConfig::from_toml(TOML).unwrap()
        };
        let lim = RateLimiter::new(5);
        let q = br#"{"question":"hola","screen":{"view":"brief"}}"#;
        let CopilotReply::Stream(body) =
            respond_copilot(&cfg, &lim, Some("t"), None, http(q, Some("t")), now())
        else {
            panic!("tenía que abrir el stream");
        };
        let out = collect(body).await;
        let ev: serde_json::Value = serde_json::from_str(out.trim()).unwrap();
        assert_eq!(ev["type"], "error");
        assert_eq!(ev["message"], "el copiloto local no respondió");
    }
}
