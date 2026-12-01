//! `auth_enroll` (#960): imprime un código de alta de un solo uso para la cuenta del dueño.
//! **Solo en el Mac mini**, con el `.env` cargado (o con `infra/scripts/auth.sh enroll`):
//!
//! ```text
//! cd engine && cargo run -q -p cfds-auth --bin auth_enroll
//! ```
//!
//! El código vence a los `[enroll] code_minutes` de `config/auth.toml` y anula cualquier código
//! anterior. Si ya hay una cuenta activa no imprime nada: para empezar de cero, `auth_reset`.
//! Guía: `docs/guides/login-2fa.md`.

use cfds_auth::pg::PgAuthStore;
use cfds_auth::{Auth, AuthConfig, AuthError, REPO_CONFIG};

#[tokio::main(flavor = "current_thread")]
async fn main() {
    if let Err(e) = run().await {
        eprintln!("❌ auth_enroll: {e}");
        std::process::exit(1);
    }
}

async fn run() -> Result<(), String> {
    let cfg = AuthConfig::from_toml(REPO_CONFIG)?;
    let url = std::env::var("DATABASE_URL").map_err(|_| "falta DATABASE_URL (cargá el .env)")?;
    let store = PgAuthStore::connect(&url).await?;
    let auth = Auth::new(store, cfg, None);
    match auth.issue_enroll_code(chrono::Utc::now()).await {
        Ok((code, expires)) => {
            println!("Código de alta (un solo uso): {code}");
            println!(
                "Vence: {} UTC. Abrí la app desde una compu de la tailnet y elegí \"Dar de alta\".",
                expires.format("%Y-%m-%d %H:%M")
            );
            Ok(())
        }
        Err(AuthError::AlreadyEnrolled) => {
            Err("ya hay una cuenta activa. Para volver a darla de alta, primero auth_reset".into())
        }
        Err(e) => Err(format!("{e:?}")),
    }
}
