//! `cfds-auth`: el ingreso del dueño con contraseña y verificación en dos pasos (#960, ADR 0014
//! §1, aprobado por el dueño el 30-11-2026). Guía: `docs/guides/login-2fa.md`.
//!
//! - **Contraseña** con Argon2id ([`password`]).
//! - **TOTP obligatorio** (RFC 6238, [`totp`]): 6 dígitos, 30 s, ±1 paso; un código ya aceptado
//!   no vale de nuevo. El secreto se guarda cifrado (XChaCha20-Poly1305) con la clave de `.env`.
//! - **10 códigos de recuperación** de un solo uso, guardados como SHA-256.
//! - **Bloqueo** tras 5 fallos seguidos (`config/auth.toml`).
//! - **Sesiones** de 7 días: token opaco al azar en una cookie `HttpOnly` + `SameSite=Strict`,
//!   guardado como SHA-256; cerrar sesión y cerrar todas.
//! - **Alta** con un código de un solo uso que imprime `auth_enroll` en el Mac mini, y
//!   **reseteo** con `auth_reset` (también solo en el Mac mini).
//! - **Registro de auditoría** de solo agregar (`member_auth_events`, `auth_event.v1`).
//!
//! Una sola cuenta (la del dueño). Las cuentas de los demás miembros, las votaciones y el push del
//! ADR 0014 no están aprobados y no se construyen acá.

pub mod config;
pub mod password;
pub mod pg;
pub mod secret;
pub mod service;
pub mod store;
pub mod totp;

pub use config::{AuthConfig, BeforeEnrollment};
pub use service::{
    Auth, AuthError, EnrollDone, EnrollFinish, EnrollStart, Gate, LoginRequest, NewSession, Status,
};
pub use store::{AuthStore, MemStore};

/// `config/auth.toml` del repo, compilado adentro (como el resto de la config del gateway).
pub const REPO_CONFIG: &str = include_str!("../../../../config/auth.toml");
