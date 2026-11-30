//! Sincronización de un solo sentido Mac mini → Supabase (ADR 0019 fase 3b, #962).
//!
//! ```text
//! set -a && . ../.env && set +a && cargo run -q -p cfds-cloud-sync --example cloud_sync [-- --full]
//! ```
//!
//! - Sin `SUPABASE_DB_URL`: dice «sincronización a la nube apagada» y sale con 0.
//! - Con ella, necesita `SUPABASE_OWNER_ID` y `DATABASE_URL` (la base local, que se abre en solo
//!   lectura). Sube lo de `config/cloud_sync.toml` desde el último checkpoint.
//! - `--full` ignora el checkpoint y vuelve a mandar todo (la nube no duplica nada).
//!
//! Nunca imprime las URLs ni las contraseñas.

use std::path::PathBuf;
use std::str::FromStr;
use std::time::Duration;

use cfds_cloud_sync::{CloudSyncConfig, SyncState, check_cloud_url, check_owner_id, run};
use sqlx::postgres::{PgConnectOptions, PgPoolOptions};

const CONFIG: &str = include_str!("../../../../config/cloud_sync.toml");
const REPO_ROOT: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../../..");

#[tokio::main(flavor = "current_thread")]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    let cloud_url = std::env::var("SUPABASE_DB_URL").unwrap_or_default();
    if cloud_url.trim().is_empty() {
        println!(
            "sincronización a la nube apagada: falta SUPABASE_DB_URL en .env \
             (docs/guides/supabase-sync.md)"
        );
        return Ok(());
    }
    let cfg = CloudSyncConfig::from_toml(CONFIG)?;
    let target = check_cloud_url(cloud_url.trim())?;
    let owner_id = std::env::var("SUPABASE_OWNER_ID").unwrap_or_default();
    check_owner_id(owner_id.trim())?;
    let local_url = std::env::var("DATABASE_URL").map_err(|_| "falta DATABASE_URL (base local)")?;
    let full = std::env::args().skip(1).any(|a| a == "--full");

    // La base local se abre en solo lectura: este job nunca escribe en ella.
    let local_opts = PgConnectOptions::from_str(&local_url)?
        .application_name("cfds-cloud-sync")
        .options([("default_transaction_read_only", "on")]);
    let local = PgPoolOptions::new()
        .max_connections(1)
        .connect_with(local_opts)
        .await?;
    let cloud_opts =
        PgConnectOptions::from_str(cloud_url.trim())?.application_name("cfds-cloud-sync");
    let cloud = PgPoolOptions::new()
        .max_connections(1)
        .acquire_timeout(Duration::from_secs(30))
        .connect_with(cloud_opts)
        .await
        .map_err(|e| format!("no se pudo conectar con la nube: {e}"))?;

    let state_path = PathBuf::from(REPO_ROOT).join(&cfg.sync.state_path);
    let mut state = if full {
        SyncState {
            target: target.clone(),
            ..SyncState::default()
        }
    } else {
        SyncState::load(&state_path, &target)
    };
    let report = run(
        &local,
        &cloud,
        &cfg,
        owner_id.trim(),
        &mut state,
        &state_path,
    )
    .await?;
    for t in &report.tables {
        println!(
            "nube: {} filas leídas y mandadas, {} borradas por la ventana — {}",
            t.rows_read, t.rows_pruned, t.table
        );
    }
    println!(
        "nube: corrida {} terminada, la base pesaba {} MB al empezar",
        report.run_id, report.cloud_mb
    );
    Ok(())
}
