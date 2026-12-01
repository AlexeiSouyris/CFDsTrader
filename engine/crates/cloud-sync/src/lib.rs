//! Sincronización de un solo sentido Mac mini → Supabase (ADR 0019 fase 3b, #962).
//!
//! Sube a la nube solo lo propio y lo público que eligió el dueño (Academia, diario, resultados
//! de backtest, noticias y energía), según `config/cloud_sync.toml`. **Apagada** mientras no
//! exista `SUPABASE_DB_URL`. Nunca sube datos de mercado licenciados, credenciales, órdenes,
//! broker ni riesgo (lista negra en [`config::is_denied`]). El esquema de la nube está en
//! `infra/supabase/schema.sql` y la guía del dueño en `docs/guides/supabase-sync.md`.

pub mod config;
pub mod state;
pub mod sync;

pub use config::{CloudSyncConfig, ConfigError};
pub use state::{Checkpoint, SyncState};
pub use sync::{RunReport, SyncError, TableReport, run};

/// Modos de SSL aceptados para la nube: la conexión siempre va cifrada.
const SSL_MODES: &[&str] = &["require", "verify-ca", "verify-full"];

/// Revisa la URL de la nube (`SUPABASE_DB_URL`) sin conectarse y devuelve `servidor/base/usuario`
/// (sin contraseña) para el checkpoint. El error nunca incluye la URL.
///
/// - `sslmode` tiene que ser `require`, `verify-ca` o `verify-full` (se recomienda
///   `verify-full` con `sslrootcert`, ver la guía).
/// - El usuario no puede ser `postgres` (el administrador): se usa el rol `cfds_sync`, que solo
///   puede leer e insertar en las tablas sincronizadas.
pub fn check_cloud_url(url: &str) -> Result<String, String> {
    let rest = url
        .strip_prefix("postgresql://")
        .or_else(|| url.strip_prefix("postgres://"))
        .ok_or("SUPABASE_DB_URL tiene que empezar con postgresql://")?;
    let (userinfo, hostpart) = rest
        .rsplit_once('@')
        .ok_or("SUPABASE_DB_URL sin usuario (falta usuario@servidor)")?;
    let user = userinfo.split(':').next().unwrap_or_default();
    if user.is_empty() {
        return Err("SUPABASE_DB_URL sin usuario".into());
    }
    if user == "postgres" || user.starts_with("postgres.") {
        return Err(
            "SUPABASE_DB_URL usa el usuario postgres (administrador): usá el rol cfds_sync \
             (cfds_sync.<ref-del-proyecto> en el pooler), ver docs/guides/supabase-sync.md"
                .into(),
        );
    }
    let (hostdb, query) = hostpart.split_once('?').unwrap_or((hostpart, ""));
    let (host, db) = hostdb
        .split_once('/')
        .ok_or("SUPABASE_DB_URL sin nombre de base (…/postgres)")?;
    if host.is_empty() || db.is_empty() {
        return Err("SUPABASE_DB_URL sin servidor o sin base".into());
    }
    let sslmode = query
        .split('&')
        .find_map(|p| p.strip_prefix("sslmode="))
        .unwrap_or_default();
    if !SSL_MODES.contains(&sslmode) {
        return Err(
            "SUPABASE_DB_URL sin SSL obligatorio: agregá ?sslmode=verify-full&sslrootcert=<ruta \
             del certificado> (o al menos sslmode=require)"
                .into(),
        );
    }
    Ok(format!("{host}/{db}/{user}"))
}

/// Revisa `SUPABASE_OWNER_ID`: el UUID del usuario de Supabase Auth del dueño, en minúsculas.
pub fn check_owner_id(id: &str) -> Result<(), String> {
    let ok = id.len() == 36
        && id.char_indices().all(|(i, c)| match i {
            8 | 13 | 18 | 23 => c == '-',
            _ => c.is_ascii_digit() || ('a'..='f').contains(&c),
        });
    if ok {
        Ok(())
    } else {
        Err(
            "SUPABASE_OWNER_ID tiene que ser el UUID (en minúsculas) de tu usuario de Supabase \
             Auth, ver docs/guides/supabase-sync.md"
                .into(),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const GOOD: &str = "postgresql://cfds_sync.abcdefghijklmnop:falsa-123@aws-0-eu-west-1.pooler.supabase.com:5432/postgres?sslmode=verify-full&sslrootcert=/x/ca.crt";

    #[test]
    fn good_url_gives_target_without_password() {
        let target = check_cloud_url(GOOD).unwrap();
        assert_eq!(
            target,
            "aws-0-eu-west-1.pooler.supabase.com:5432/postgres/cfds_sync.abcdefghijklmnop"
        );
        assert!(!target.contains("falsa"));
    }

    #[test]
    fn url_without_ssl_or_with_admin_user_is_refused() {
        let no_ssl = GOOD.split('?').next().unwrap();
        assert!(check_cloud_url(no_ssl).unwrap_err().contains("SSL"));
        let disabled = GOOD.replace("verify-full", "disable");
        assert!(check_cloud_url(&disabled).unwrap_err().contains("SSL"));
        let prefer = GOOD.replace("verify-full", "prefer");
        assert!(check_cloud_url(&prefer).is_err());
        let admin = GOOD.replace("cfds_sync.", "postgres.");
        assert!(check_cloud_url(&admin).unwrap_err().contains("postgres"));
        let direct = "postgresql://postgres:x@db.abc.supabase.co:5432/postgres?sslmode=require";
        assert!(check_cloud_url(direct).is_err());
        assert!(check_cloud_url("mysql://a@b/c?sslmode=require").is_err());
    }

    #[test]
    fn errors_never_echo_the_url() {
        let bad = "postgresql://cfds_sync:secreto-unico@host/postgres?sslmode=disable";
        assert!(!check_cloud_url(bad).unwrap_err().contains("secreto-unico"));
    }

    #[test]
    fn owner_id_must_be_a_lowercase_uuid() {
        assert!(check_owner_id("123e4567-e89b-12d3-a456-426614174000").is_ok());
        assert!(check_owner_id("123E4567-E89B-12D3-A456-426614174000").is_err());
        assert!(check_owner_id("no-es-un-uuid").is_err());
    }
}
