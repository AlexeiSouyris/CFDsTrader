//! `auth_reset` (#960): borra la contraseña, el TOTP y los códigos de recuperación de la cuenta
//! del dueño, cierra todas sus sesiones (queda en el registro de auditoría) e imprime un código de
//! alta nuevo. **Solo en el Mac mini**, con el `.env` cargado (o con `infra/scripts/auth.sh
//! reset`). Pide confirmar escribiendo `RESET`, salvo con `--yes`:
//!
//! ```text
//! cd engine && cargo run -q -p cfds-auth --bin auth_reset
//! ```
//!
//! La API sigue pidiendo sesión después del reseteo: nadie entra hasta el alta nueva.
//! Guía: `docs/guides/login-2fa.md`.

use std::io::BufRead;

use cfds_auth::pg::PgAuthStore;
use cfds_auth::{Auth, AuthConfig, AuthError, REPO_CONFIG};

#[tokio::main(flavor = "current_thread")]
async fn main() {
    if let Err(e) = run().await {
        eprintln!("❌ auth_reset: {e}");
        std::process::exit(1);
    }
}

async fn run() -> Result<(), String> {
    let cfg = AuthConfig::from_toml(REPO_CONFIG)?;
    let yes = std::env::args().skip(1).any(|a| a == "--yes");
    if !yes {
        eprintln!(
            "Esto borra la contraseña, el TOTP y los códigos de recuperación, y cierra todas las \
             sesiones. Escribí RESET para seguir:"
        );
        let mut line = String::new();
        std::io::stdin()
            .lock()
            .read_line(&mut line)
            .map_err(|e| e.to_string())?;
        if line.trim() != "RESET" {
            return Err("cancelado: no se cambió nada".into());
        }
    }
    let url = std::env::var("DATABASE_URL").map_err(|_| "falta DATABASE_URL (cargá el .env)")?;
    let store = PgAuthStore::connect(&url).await?;
    let auth = Auth::new(store, cfg, None);
    match auth.reset(chrono::Utc::now()).await {
        Ok((code, expires)) => {
            println!("Cuenta reseteada y sesiones cerradas.");
            println!("Código de alta nuevo (un solo uso): {code}");
            println!("Vence: {} UTC.", expires.format("%Y-%m-%d %H:%M"));
            Ok(())
        }
        Err(AuthError::NotEnrolled) => {
            Err("no hay ninguna cuenta: para el alta, usá auth_enroll".into())
        }
        Err(e) => Err(format!("{e:?}")),
    }
}
