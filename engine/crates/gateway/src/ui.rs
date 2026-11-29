//! La UI compilada servida por el gateway (#878, ADR 0019 §2.2, fase 1): el "servidor de
//! producción" que reemplaza al servidor de desarrollo de Vite.
//!
//! - Sirve los archivos de `ui/dist` (`[ui] dist` de `config/gateway.toml`), leídos **una vez al
//!   arrancar** y guardados en memoria. Solo se sirve un archivo que estaba en esa carpeta: no hay
//!   lectura del disco por pedido, así que un `..` o un enlace simbólico no pueden sacar nada de
//!   afuera (además se rechazan de entrada).
//! - Lo que no es `/api` y no es un archivo devuelve `index.html` (la UI navega con `#hash`). Un
//!   pedido con extensión que no existe (`/assets/x.js`) da 404, no la página.
//! - **Token anti-CSRF (#292) sin pasar por el JavaScript:** al servir `index.html`, el gateway
//!   pone una cookie de sesión `cfds_ui` (`HttpOnly`, `SameSite=Strict`), con un valor al azar que
//!   cambia en cada arranque. En una escritura (`POST`, `PUT`, `PATCH`, `DELETE`) sin la cabecera
//!   `x-cfds-token`, el gateway usa su propio token **solo si** la cookie coincide, el `Host` está
//!   permitido y el `Origin` es ese mismo `Host` (más `Sec-Fetch-Site: same-origin` si viene). Es
//!   lo mismo que hace hoy el proxy de Vite (`ui/src/lib/gateway-token.ts`), del lado del servidor.
//!   Ver [`request_token`].

use std::collections::HashMap;
use std::io::Read;
use std::net::IpAddr;
use std::path::{Path, PathBuf};

use hyper::body::Bytes;
use serde::Deserialize;

use crate::paper::same_token;

/// Nombre de la cookie de sesión de la UI.
pub const COOKIE: &str = "cfds_ui";

/// `[ui]` de `config/gateway.toml`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UiConfig {
    /// `false`: el gateway no sirve la UI (solo `/api`, como en el modo dev con Vite).
    pub serve: bool,
    /// Carpeta de la UI compilada; relativa a la raíz del repo, o absoluta.
    pub dist: PathBuf,
    /// Tope del total de archivos que se cargan en memoria.
    pub max_bytes: u64,
    /// Hosts además de `localhost` y las IP literales (siempre permitidos). Un valor que empieza
    /// con `.` permite ese dominio y sus subdominios (`.ts.net`), como `allowedHosts` de Vite.
    pub allowed_hosts: Vec<String>,
}

impl UiConfig {
    /// Lee y valida `[ui]`.
    pub fn from_toml(text: &str) -> Result<Self, String> {
        #[derive(Deserialize)]
        struct Raw {
            ui: RawUi,
        }
        #[derive(Deserialize)]
        #[serde(deny_unknown_fields)]
        struct RawUi {
            serve: bool,
            dist: String,
            max_mb: u32,
            allowed_hosts: Vec<String>,
        }
        let raw: Raw = toml::from_str(text).map_err(|e| e.to_string())?;
        let RawUi {
            serve,
            dist,
            max_mb,
            allowed_hosts,
        } = raw.ui;
        if dist.trim().is_empty() {
            return Err("ui.dist: vacío".into());
        }
        if Path::new(&dist)
            .components()
            .any(|c| matches!(c, std::path::Component::ParentDir))
        {
            return Err("ui.dist: sin `..`".into());
        }
        if !(1..=512).contains(&max_mb) {
            return Err("ui.max_mb: de 1 a 512".into());
        }
        for h in &allowed_hosts {
            let name = h.strip_prefix('.').unwrap_or(h);
            let ok = !name.is_empty()
                && name.contains('.')
                && name
                    .chars()
                    .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '.');
            if !ok {
                return Err(format!(
                    "ui.allowed_hosts: {h:?} no es un dominio (ej. \".ts.net\")"
                ));
            }
        }
        Ok(Self {
            serve,
            dist: PathBuf::from(dist),
            max_bytes: u64::from(max_mb) * 1024 * 1024,
            allowed_hosts: allowed_hosts
                .into_iter()
                .map(|h| h.to_ascii_lowercase())
                .collect(),
        })
    }

    /// La carpeta de la UI: `dist` si es absoluta, si no relativa a `root`.
    pub fn dist_dir(&self, root: &Path) -> PathBuf {
        if self.dist.is_absolute() {
            self.dist.clone()
        } else {
            root.join(&self.dist)
        }
    }

    /// `true` si el `Host` del pedido (con o sin puerto) está permitido. Siempre: `localhost` y
    /// las IP literales (una IP no se puede usar para un ataque de DNS rebinding). Además, los de
    /// `allowed_hosts`. Cualquier otro nombre se rechaza: una web que hace apuntar su dominio a
    /// esta máquina no recibe la cookie ni puede escribir.
    pub fn host_allowed(&self, host: &str) -> bool {
        let Some(name) = host_name(host) else {
            return false;
        };
        if name == "localhost" || name.parse::<IpAddr>().is_ok() {
            return true;
        }
        self.allowed_hosts
            .iter()
            .any(|h| match h.strip_prefix('.') {
                Some(domain) => {
                    name == domain
                        || name
                            .strip_suffix(domain)
                            .is_some_and(|rest| rest.ends_with('.'))
                }
                None => name == *h,
            })
    }
}

/// Texto de la respuesta 403 de [`host_rejected`].
pub const HOST_REJECTED: &str = "host no permitido";

/// `true` si el pedido se rechaza por su cabecera `Host` (anti DNS rebinding, #883): falta, está
/// mal formada, o no es `localhost`, una IP literal ni un dominio de `allowed_hosts`
/// ([`UiConfig::host_allowed`]). Vale para **todo** pedido, `/api/*` incluidas las lecturas `GET`
/// y los SSE, se sirva o no la UI: un sitio que hace apuntar su dominio a 127.0.0.1 tiene un
/// `Host` con su propio nombre y no puede leer nada. Los clientes legítimos mandan un `Host`
/// permitido: los scripts y crons `127.0.0.1:8787`, el proxy de Vite el original
/// (`localhost:5173` o `*.ts.net`) y `tailnet_forward.py` `100.x.y.z:5173`.
pub fn host_rejected(cfg: &UiConfig, host: Option<&str>) -> bool {
    !host.is_some_and(|h| cfg.host_allowed(h))
}

/// El nombre del `Host` sin el puerto, en minúsculas (`[::1]:8787` → `::1`). `None` si está mal.
fn host_name(host: &str) -> Option<String> {
    let host = host.trim();
    if host.is_empty() {
        return None;
    }
    let name = if let Some(rest) = host.strip_prefix('[') {
        let (ip, after) = rest.split_once(']')?;
        if !(after.is_empty() || after.strip_prefix(':').is_some_and(is_port)) {
            return None;
        }
        ip
    } else {
        match host.rsplit_once(':') {
            Some((n, p)) if !n.contains(':') => {
                if !is_port(p) {
                    return None;
                }
                n
            }
            Some(_) => return None,
            None => host,
        }
    };
    let ok = !name.is_empty()
        && name
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '.' | ':'));
    ok.then(|| name.to_ascii_lowercase())
}

fn is_port(p: &str) -> bool {
    !p.is_empty() && p.len() <= 5 && p.chars().all(|c| c.is_ascii_digit())
}

/// La sesión de la UI: el valor de la cookie `cfds_ui`, al azar en cada arranque. No es el token
/// del gateway: el token no sale nunca del proceso.
pub struct UiSession {
    secret: String,
}

impl UiSession {
    /// 32 bytes al azar del sistema (`/dev/urandom`; macOS y Linux).
    pub fn random() -> Result<Self, String> {
        let mut buf = [0u8; 32];
        std::fs::File::open("/dev/urandom")
            .and_then(|mut f| f.read_exact(&mut buf))
            .map_err(|e| format!("ui: no se pudo leer /dev/urandom: {e}"))?;
        Ok(Self {
            secret: buf.iter().map(|b| format!("{b:02x}")).collect(),
        })
    }

    /// Para tests: una sesión con un valor fijo.
    pub fn from_secret(secret: &str) -> Self {
        Self {
            secret: secret.to_owned(),
        }
    }

    /// La cabecera `Set-Cookie`: sin `Max-Age` (dura lo que el navegador), `HttpOnly` (el
    /// JavaScript no la lee) y `SameSite=Strict` (el navegador no la manda desde otra web).
    pub fn set_cookie(&self) -> String {
        format!(
            "{COOKIE}={}; Path=/; HttpOnly; SameSite=Strict",
            self.secret
        )
    }

    /// `true` si alguna cookie `cfds_ui` de la cabecera `Cookie` coincide.
    fn matches(&self, cookie_header: &str) -> bool {
        cookie_header
            .split(';')
            .filter_map(|kv| kv.trim().split_once('='))
            .filter(|(k, _)| *k == COOKIE)
            .any(|(_, v)| same_token(v.trim(), &self.secret))
    }
}

/// Lo que mira [`request_token`] de un pedido.
#[derive(Debug, Clone, Copy, Default)]
pub struct RequestMeta<'a> {
    pub method: &'a str,
    pub host: Option<&'a str>,
    pub origin: Option<&'a str>,
    pub sec_fetch_site: Option<&'a str>,
    pub cookie: Option<&'a str>,
    /// La cabecera `x-cfds-token` que mandó el cliente, si la mandó.
    pub header_token: Option<&'a str>,
}

/// El token con el que se evalúa el pedido en las guardas de escritura (`paper::write_guard`).
///
/// - Si el cliente mandó `x-cfds-token` (el proxy de Vite, un script local), es ese, como siempre.
/// - Si no, y la UI se sirve desde el gateway (`ui` es `Some`), el gateway pone **su propio**
///   token cuando el pedido viene de la propia UI: método de escritura, `Host` permitido, `Origin`
///   igual a `http(s)://<Host>`, `Sec-Fetch-Site` ausente o `same-origin`, y la cookie de sesión
///   correcta. Si falta cualquiera, `None` y la escritura se rechaza (403).
pub fn request_token(
    meta: &RequestMeta<'_>,
    ui: Option<(&UiConfig, &UiSession)>,
    server_token: Option<&str>,
) -> Option<String> {
    if let Some(t) = meta.header_token {
        return Some(t.to_owned());
    }
    let (cfg, session) = ui?;
    let server_token = server_token?;
    if !matches!(meta.method, "POST" | "PUT" | "PATCH" | "DELETE") {
        return None;
    }
    let host = meta.host?;
    if !cfg.host_allowed(host) {
        return None;
    }
    let origin = meta.origin?;
    let same_origin = ["http://", "https://"].iter().any(|scheme| {
        origin
            .strip_prefix(scheme)
            .is_some_and(|o| o.eq_ignore_ascii_case(host))
    });
    if !same_origin {
        return None;
    }
    if meta.sec_fetch_site.is_some_and(|s| s != "same-origin") {
        return None;
    }
    if !meta.cookie.is_some_and(|c| session.matches(c)) {
        return None;
    }
    Some(server_token.to_owned())
}

/// `true` si la ruta es de la UI (todo lo que no es `/api`).
pub fn is_ui_path(path: &str) -> bool {
    !(path == "/api" || path.starts_with("/api/"))
}

/// Un archivo de la UI en memoria.
#[derive(Debug, Clone)]
struct UiFile {
    body: Bytes,
    content_type: &'static str,
}

/// Los archivos de `ui/dist`, leídos al arrancar. La clave es la ruta relativa con `/`.
#[derive(Debug, Clone)]
pub struct UiFiles {
    files: HashMap<String, UiFile>,
    total: u64,
}

impl UiFiles {
    /// Lee la carpeta entera. Falla si no hay `index.html`, si pasa `max_bytes`, o si no se
    /// puede leer. Saltea enlaces simbólicos y archivos ocultos (`.algo`).
    pub fn load(dir: &Path, max_bytes: u64) -> Result<Self, String> {
        let mut out = Self {
            files: HashMap::new(),
            total: 0,
        };
        out.walk(dir, "", max_bytes)?;
        if !out.files.contains_key("index.html") {
            return Err(format!("{}: falta index.html", dir.display()));
        }
        Ok(out)
    }

    fn walk(&mut self, dir: &Path, prefix: &str, max_bytes: u64) -> Result<(), String> {
        let entries = std::fs::read_dir(dir).map_err(|e| format!("{}: {e}", dir.display()))?;
        for entry in entries {
            let entry = entry.map_err(|e| format!("{}: {e}", dir.display()))?;
            let Some(name) = entry.file_name().to_str().map(str::to_owned) else {
                continue;
            };
            if name.starts_with('.') {
                continue;
            }
            let path = entry.path();
            let meta =
                std::fs::symlink_metadata(&path).map_err(|e| format!("{}: {e}", path.display()))?;
            let key = format!("{prefix}{name}");
            if meta.is_dir() {
                self.walk(&path, &format!("{key}/"), max_bytes)?;
            } else if meta.is_file() {
                self.total += meta.len();
                if self.total > max_bytes {
                    return Err(format!(
                        "{}: la UI pasa ui.max_mb ({} bytes)",
                        dir.display(),
                        max_bytes
                    ));
                }
                let body = std::fs::read(&path).map_err(|e| format!("{}: {e}", path.display()))?;
                let content_type = content_type(&name);
                self.files.insert(
                    key,
                    UiFile {
                        body: Bytes::from(body),
                        content_type,
                    },
                );
            }
        }
        Ok(())
    }

    /// Cantidad de archivos.
    pub fn len(&self) -> usize {
        self.files.len()
    }

    /// `true` si no hay archivos (no pasa: `load` exige `index.html`).
    pub fn is_empty(&self) -> bool {
        self.files.is_empty()
    }

    /// Bytes en memoria.
    pub fn total_bytes(&self) -> u64 {
        self.total
    }
}

/// Tipo de contenido por extensión.
fn content_type(name: &str) -> &'static str {
    let ext = name
        .rsplit_once('.')
        .map(|(_, e)| e.to_ascii_lowercase())
        .unwrap_or_default();
    match ext.as_str() {
        "html" => "text/html; charset=utf-8",
        "js" | "mjs" => "text/javascript; charset=utf-8",
        "css" => "text/css; charset=utf-8",
        "json" | "map" => "application/json",
        "webmanifest" => "application/manifest+json",
        "svg" => "image/svg+xml",
        "png" => "image/png",
        "jpg" | "jpeg" => "image/jpeg",
        "webp" => "image/webp",
        "ico" => "image/x-icon",
        "woff2" => "font/woff2",
        "woff" => "font/woff",
        "ttf" => "font/ttf",
        "txt" | "md" => "text/plain; charset=utf-8",
        _ => "application/octet-stream",
    }
}

/// La respuesta de una ruta de la UI.
#[derive(Debug, Clone)]
pub struct UiReply {
    pub status: u16,
    pub content_type: &'static str,
    pub body: Bytes,
    pub cache_control: &'static str,
    /// `true`: lleva la cookie de sesión (solo `index.html`).
    pub set_cookie: bool,
}

fn ui_text(status: u16, body: &'static str) -> UiReply {
    UiReply {
        status,
        content_type: "text/plain; charset=utf-8",
        body: Bytes::from_static(body.as_bytes()),
        cache_control: "no-store",
        set_cookie: false,
    }
}

/// Atiende una ruta de la UI (`is_ui_path`). `host` es la cabecera `Host`.
pub fn respond_ui(
    files: &UiFiles,
    cfg: &UiConfig,
    method: &str,
    path: &str,
    host: Option<&str>,
) -> UiReply {
    if host_rejected(cfg, host) {
        return ui_text(403, HOST_REJECTED);
    }
    let head = method == "HEAD";
    if method != "GET" && !head {
        return ui_text(405, "solo GET");
    }
    let Some(rel) = path.strip_prefix('/') else {
        return ui_text(400, "ruta inválida");
    };
    // Path traversal y rarezas: se rechazan de entrada (igual nada fuera de la carpeta está en
    // memoria). `%` también: los archivos del build no lo usan y así `%2e%2e` no confunde a nadie.
    let bad = rel.split('/').enumerate().any(|(i, seg)| {
        seg == ".."
            || seg == "."
            || (seg.is_empty() && i + 1 < rel.split('/').count())
            || seg.contains(['\\', '\0', '%'])
            || seg.starts_with('.')
    });
    if bad {
        return ui_text(404, "no existe");
    }
    let (key, file) = match files.files.get_key_value(rel) {
        Some((k, f)) => (k.as_str(), f),
        None => {
            // Con extensión: es un archivo que no existe (un asset viejo), no una página.
            let last = rel.rsplit('/').next().unwrap_or("");
            if last.contains('.') {
                return ui_text(404, "no existe");
            }
            // Si no, la página (`/`, `/liquidez`, ...): la UI navega con `#hash`.
            match files.files.get_key_value("index.html") {
                Some((k, f)) => (k.as_str(), f),
                None => return ui_text(404, "no existe"),
            }
        }
    };
    let index = key == "index.html";
    UiReply {
        status: 200,
        content_type: file.content_type,
        body: if head {
            Bytes::new()
        } else {
            file.body.clone()
        },
        // Los assets llevan un hash en el nombre: no cambian nunca. El resto se revalida.
        cache_control: if key.starts_with("assets/") {
            "public, max-age=31536000, immutable"
        } else {
            "no-cache"
        },
        set_cookie: index,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::paper::{HttpIn, token_guard};

    fn cfg() -> UiConfig {
        UiConfig::from_toml(
            r#"
[ui]
serve = true
dist = "ui/dist"
max_mb = 8
allowed_hosts = [".ts.net"]
"#,
        )
        .unwrap()
    }

    fn files() -> UiFiles {
        let mut f = HashMap::new();
        for (k, body) in [
            ("index.html", "<html>ui</html>"),
            ("assets/index-abc.js", "console.log(1)"),
            ("manifest.webmanifest", "{}"),
        ] {
            f.insert(
                k.to_owned(),
                UiFile {
                    body: Bytes::from_static(body.as_bytes()),
                    content_type: content_type(k),
                },
            );
        }
        UiFiles { files: f, total: 0 }
    }

    const SECRET: &str = "s3cr3t";
    const TOKEN: &str = "server-token";

    fn ui_write<'a>() -> RequestMeta<'a> {
        RequestMeta {
            method: "POST",
            host: Some("127.0.0.1:8787"),
            origin: Some("http://127.0.0.1:8787"),
            sec_fetch_site: Some("same-origin"),
            cookie: Some("otra=1; cfds_ui=s3cr3t"),
            header_token: None,
        }
    }

    fn token_for(meta: &RequestMeta<'_>) -> Option<String> {
        let c = cfg();
        let s = UiSession::from_secret(SECRET);
        request_token(meta, Some((&c, &s)), Some(TOKEN))
    }

    /// El rechazo real de una escritura con ese token (`paper::token_guard`).
    fn guard(token: Option<&str>) -> Option<u16> {
        let req = HttpIn {
            method: "POST",
            path: "/api/v1/paper/orders",
            token,
            content_type: Some("application/json"),
            body: b"{}",
        };
        token_guard(Some(TOKEN), &req).map(|r| r.status)
    }

    #[test]
    fn config_del_repo_valida() {
        let c = UiConfig::from_toml(include_str!("../../../../config/gateway.toml")).unwrap();
        assert!(c.host_allowed("127.0.0.1:8787"));
        assert!(!c.host_allowed("evil.com"));
    }

    #[test]
    fn config_valida() {
        let c = cfg();
        assert!(c.serve);
        assert_eq!(c.max_bytes, 8 * 1024 * 1024);
        assert_eq!(
            c.dist_dir(Path::new("/repo")),
            PathBuf::from("/repo/ui/dist")
        );
        let bad = |dist: &str, hosts: &str| {
            UiConfig::from_toml(&format!(
                "[ui]\nserve = true\ndist = \"{dist}\"\nmax_mb = 8\nallowed_hosts = [{hosts}]\n"
            ))
            .is_err()
        };
        assert!(bad("../fuera", "\".ts.net\""));
        assert!(bad("", "\".ts.net\""));
        assert!(bad("ui/dist", "\"*\""));
        assert!(bad("ui/dist", "\".\""));
        assert!(bad("ui/dist", "\"net\""));
        assert!(
            UiConfig::from_toml(
                "[ui]\nserve = true\ndist = \"ui/dist\"\nmax_mb = 8\nallowed_hosts = []\nextra = 1\n"
            )
            .is_err()
        );
    }

    #[test]
    fn hosts_permitidos() {
        let c = cfg();
        for h in [
            "127.0.0.1:8787",
            "localhost:8787",
            "localhost",
            "[::1]:8787",
            "100.101.102.103:5173",
            "mac-mini.tail1234.ts.net",
            "MAC-MINI.tail1234.TS.NET:443",
            "ts.net",
        ] {
            assert!(c.host_allowed(h), "{h}");
        }
        for h in [
            "evil.com",
            "evil.com:8787",
            "ts.net.evil.com",
            "evilts.net",
            "",
            "127.0.0.1:abc",
            "[::1",
            "a b",
        ] {
            assert!(!c.host_allowed(h), "{h}");
        }
    }

    /// #883: el `Host` se mira en todo pedido. Los clientes de verdad pasan; un dominio ajeno
    /// (DNS rebinding) o un pedido sin `Host` se rechazan.
    #[test]
    fn host_rechazado_en_todo_pedido() {
        let c = cfg();
        for h in [
            "127.0.0.1:8787",      // scripts y crons
            "localhost:5173",      // proxy de Vite (dev), conserva el Host
            "mac.tail1234.ts.net", // Vite o el gateway por `tailscale serve`
            "100.90.72.110:5173",  // tailnet_forward.py
            "[::1]:8787",
        ] {
            assert!(!host_rejected(&c, Some(h)), "{h}");
        }
        for h in [
            Some("evil.com"),
            Some("evil.com:8787"),
            Some("127.0.0.1.evil.com"),
            Some("localhost.evil.com"),
            Some(""),
            None,
        ] {
            assert!(host_rejected(&c, h), "{h:?}");
        }
        // Con la UI apagada el chequeo es el mismo: depende solo de `allowed_hosts`.
        let off = UiConfig {
            serve: false,
            ..cfg()
        };
        assert!(host_rejected(&off, Some("evil.com")));
        assert!(!host_rejected(&off, Some("127.0.0.1:8787")));
        // Sin dominios extra, `.ts.net` deja de pasar pero localhost y las IP no.
        let bare = UiConfig {
            allowed_hosts: vec![],
            ..cfg()
        };
        assert!(host_rejected(&bare, Some("mac.tail1234.ts.net")));
        assert!(!host_rejected(&bare, Some("100.90.72.110:5173")));
    }

    #[test]
    fn sirve_archivos_con_su_tipo_y_cache() {
        let (f, c) = (files(), cfg());
        let r = respond_ui(
            &f,
            &c,
            "GET",
            "/assets/index-abc.js",
            Some("localhost:8787"),
        );
        assert_eq!(r.status, 200);
        assert_eq!(r.content_type, "text/javascript; charset=utf-8");
        assert_eq!(&r.body[..], b"console.log(1)");
        assert_eq!(r.cache_control, "public, max-age=31536000, immutable");
        assert!(!r.set_cookie);
        let r = respond_ui(&f, &c, "GET", "/manifest.webmanifest", Some("localhost"));
        assert_eq!(r.content_type, "application/manifest+json");
        assert_eq!(r.cache_control, "no-cache");
        let r = respond_ui(&f, &c, "HEAD", "/index.html", Some("localhost"));
        assert_eq!(r.status, 200);
        assert!(r.body.is_empty());
        assert_eq!(
            respond_ui(&f, &c, "POST", "/", Some("localhost")).status,
            405
        );
    }

    #[test]
    fn fallback_a_index_para_las_paginas() {
        let (f, c) = (files(), cfg());
        for p in ["/", "/liquidez", "/terminal/x"] {
            let r = respond_ui(&f, &c, "GET", p, Some("127.0.0.1:8787"));
            assert_eq!(r.status, 200, "{p}");
            assert_eq!(&r.body[..], b"<html>ui</html>", "{p}");
            assert!(r.set_cookie, "{p}");
            assert_eq!(r.cache_control, "no-cache");
        }
        // Un archivo que no existe no es la página.
        let r = respond_ui(&f, &c, "GET", "/assets/viejo-123.js", Some("localhost"));
        assert_eq!(r.status, 404);
    }

    #[test]
    fn bloquea_path_traversal() {
        let (f, c) = (files(), cfg());
        for p in [
            "/../config/gateway.toml",
            "/assets/../../.env",
            "/..",
            "/./index.html",
            "/%2e%2e/%2e%2e/.env",
            "/..%2f..%2f.env",
            "/assets/..\\..\\.env",
            "/.env",
            "/assets//index-abc.js",
            "//etc/passwd",
        ] {
            let r = respond_ui(&f, &c, "GET", p, Some("localhost"));
            assert_eq!(r.status, 404, "{p}");
            assert_ne!(&r.body[..], b"<html>ui</html>", "{p}");
        }
    }

    #[test]
    fn host_no_permitido_no_recibe_la_ui_ni_la_cookie() {
        let (f, c) = (files(), cfg());
        let r = respond_ui(&f, &c, "GET", "/", Some("evil.com:8787"));
        assert_eq!(r.status, 403);
        assert!(!r.set_cookie);
        assert_eq!(respond_ui(&f, &c, "GET", "/", None).status, 403);
    }

    #[test]
    fn cookie_httponly_y_samesite_strict() {
        let c = UiSession::from_secret(SECRET).set_cookie();
        assert_eq!(c, "cfds_ui=s3cr3t; Path=/; HttpOnly; SameSite=Strict");
        let a = UiSession::random().unwrap();
        let b = UiSession::random().unwrap();
        assert_eq!(a.secret.len(), 64);
        assert_ne!(a.secret, b.secret);
        assert_ne!(a.secret, TOKEN);
    }

    #[test]
    fn token_inyectado_para_la_propia_ui() {
        let t = token_for(&ui_write());
        assert_eq!(t.as_deref(), Some(TOKEN));
        assert_eq!(guard(t.as_deref()), None);
        // DELETE (cancelar un trabajo del laboratorio) y por la tailnet con HTTPS.
        let m = RequestMeta {
            method: "DELETE",
            host: Some("mac-mini.tail1234.ts.net"),
            origin: Some("https://mac-mini.tail1234.ts.net"),
            sec_fetch_site: None,
            ..ui_write()
        };
        assert_eq!(token_for(&m).as_deref(), Some(TOKEN));
    }

    #[test]
    fn escritura_rechazada_sin_cookie_o_desde_otra_web() {
        let base = ui_write();
        let cases = [
            RequestMeta {
                cookie: None,
                ..base
            },
            RequestMeta {
                cookie: Some("cfds_ui=otro"),
                ..base
            },
            RequestMeta {
                cookie: Some("cfds_ui="),
                ..base
            },
            RequestMeta {
                origin: Some("http://evil.com"),
                ..base
            },
            RequestMeta {
                origin: None,
                ..base
            },
            RequestMeta {
                origin: Some("null"),
                ..base
            },
            RequestMeta {
                origin: Some("http://127.0.0.1:8787.evil.com"),
                ..base
            },
            RequestMeta {
                sec_fetch_site: Some("cross-site"),
                ..base
            },
            RequestMeta {
                sec_fetch_site: Some("same-site"),
                ..base
            },
            // DNS rebinding: Host y Origin coinciden, pero el nombre no está permitido.
            RequestMeta {
                host: Some("evil.com:8787"),
                origin: Some("http://evil.com:8787"),
                ..base
            },
            RequestMeta { host: None, ..base },
            // Un GET no lleva el token.
            RequestMeta {
                method: "GET",
                ..base
            },
        ];
        for m in cases {
            let t = token_for(&m);
            assert_eq!(t, None, "{m:?}");
            assert_eq!(guard(t.as_deref()), Some(403), "{m:?}");
        }
    }

    #[test]
    fn sin_ui_o_sin_token_del_servidor_no_se_inyecta_nada() {
        let c = cfg();
        let s = UiSession::from_secret(SECRET);
        assert_eq!(request_token(&ui_write(), None, Some(TOKEN)), None);
        assert_eq!(request_token(&ui_write(), Some((&c, &s)), None), None);
    }

    #[test]
    fn la_cabecera_del_cliente_se_usa_como_siempre() {
        // El proxy de Vite y los scripts locales mandan la cabecera: se evalúa tal cual.
        let m = RequestMeta {
            header_token: Some("lo-que-mando"),
            cookie: None,
            origin: None,
            ..ui_write()
        };
        let t = request_token(&m, None, Some(TOKEN));
        assert_eq!(t.as_deref(), Some("lo-que-mando"));
        assert_eq!(guard(t.as_deref()), Some(403));
    }

    #[test]
    fn carga_la_carpeta_y_saltea_lo_oculto() {
        let dir =
            std::env::temp_dir().join(format!("cfds-ui-test-{}-{}", std::process::id(), line!()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("assets")).unwrap();
        std::fs::write(dir.join("index.html"), "<html>x</html>").unwrap();
        std::fs::write(dir.join("assets/a-1.css"), "body{}").unwrap();
        std::fs::write(dir.join(".env"), "SECRETO=1").unwrap();
        #[cfg(unix)]
        std::os::unix::fs::symlink("/etc/hosts", dir.join("hosts")).unwrap();
        let f = UiFiles::load(&dir, 1024 * 1024).unwrap();
        assert_eq!(f.len(), 2);
        let c = cfg();
        assert_eq!(
            respond_ui(&f, &c, "GET", "/assets/a-1.css", Some("localhost")).content_type,
            "text/css; charset=utf-8"
        );
        assert_eq!(
            respond_ui(&f, &c, "GET", "/hosts", Some("localhost")).body,
            Bytes::from_static(b"<html>x</html>")
        );
        assert!(UiFiles::load(&dir, 3).is_err());
        std::fs::remove_file(dir.join("index.html")).unwrap();
        assert!(UiFiles::load(&dir, 1024 * 1024).is_err());
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
