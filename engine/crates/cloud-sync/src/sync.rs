//! La corrida: lee de la base local y sube a la nube, idempotente e incremental.
//!
//! - **Solo de salida:** lee la base local (en modo solo lectura) e inserta en la nube. Nunca
//!   baja nada ni actualiza filas.
//! - **Idempotente:** `INSERT … ON CONFLICT DO NOTHING` por la clave de cada tabla; repetir una
//!   corrida o perder el checkpoint no duplica nada.
//! - **Incremental:** por cursor de tiempo y clave (keyset), volviendo `overlap_minutes` atrás en
//!   cada corrida para no perder filas que confirmaron tarde.
//! - **Sin floats:** las filas viajan como texto JSON armado por PostgreSQL (`to_jsonb`) y la
//!   nube las lee con `jsonb_populate_recordset`: los `NUMERIC` no pasan nunca por `f64`.

use std::path::Path;

use chrono::{DateTime, TimeDelta, Utc};
use sqlx::{AssertSqlSafe, PgPool};

use crate::config::{CloudSyncConfig, TableSpec};
use crate::state::{Checkpoint, SyncState};

#[derive(Debug, thiserror::Error)]
pub enum SyncError {
    #[error("base de datos: {0}")]
    Db(#[from] sqlx::Error),
    #[error("checkpoint local: {0}")]
    State(#[from] std::io::Error),
    #[error(
        "la base de la nube pesa {used_mb} MB y el tope es {max_mb} MB (config/cloud_sync.toml \
         max_cloud_mb; el plan gratis tiene 500 MB): no se sube nada"
    )]
    CloudTooBig { used_mb: i64, max_mb: u32 },
}

/// Lo que hizo una corrida con una tabla.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TableReport {
    pub table: String,
    /// Filas leídas de la base local y mandadas (las repetidas no se duplican en la nube).
    pub rows_read: u64,
    /// Filas borradas de la nube por quedar fuera de la ventana.
    pub rows_pruned: u64,
}

#[derive(Debug, Clone)]
pub struct RunReport {
    pub run_id: String,
    pub cloud_mb: i64,
    pub tables: Vec<TableReport>,
}

/// La expresión de la clave como texto, para el keyset: `concat_ws('|', k1::text, …)`.
fn key_expr(t: &TableSpec) -> String {
    let parts: Vec<String> = t.key.iter().map(|k| format!("{k}::text")).collect();
    format!("concat_ws('|', {})", parts.join(", "))
}

/// El `SELECT` local de un lote: `doc` (la fila como texto JSON), `_cur` y `_key`.
pub(crate) fn select_sql(t: &TableSpec, batch_rows: u32) -> String {
    let mut cols: Vec<String> = t.columns.clone();
    cols.extend(t.derived().iter().map(|(n, e)| format!("{e} AS {n}")));
    let key = key_expr(t);
    let window = t
        .window()
        .map(|(c, _)| format!(" AND {c} >= now() - make_interval(days => $3)"))
        .unwrap_or_default();
    format!(
        "SELECT (to_jsonb(p) - '_cur' - '_key')::text AS doc, p._cur, p._key FROM ( \
           SELECT {cols}, {cur} AS _cur, {key} AS _key FROM public.{name} \
           WHERE ($1::timestamptz IS NULL OR ({cur}, {key}) > ($1, $2::text)){window} \
           ORDER BY {cur}, {key} LIMIT {batch_rows} \
         ) p ORDER BY p._cur, p._key",
        cols = cols.join(", "),
        cur = t.cursor,
        name = t.name,
    )
}

/// El `INSERT` en la nube de un lote (JSON de filas en `$2`, dueño en `$1`).
pub(crate) fn insert_sql(t: &TableSpec) -> String {
    let mut cols: Vec<&str> = t.columns.iter().map(String::as_str).collect();
    cols.extend(t.derived().iter().map(|(n, _)| *n));
    let cols = cols.join(", ");
    format!(
        "INSERT INTO public.{name} (owner_id, {cols}) \
         SELECT $1::uuid, {cols} FROM jsonb_populate_recordset(NULL::public.{name}, $2::jsonb) \
         ON CONFLICT DO NOTHING",
        name = t.name,
    )
}

/// Borra de la nube lo que quedó fuera de la ventana de la tabla. 0 si no tiene ventana.
async fn prune(cloud: &PgPool, t: &TableSpec) -> Result<u64, sqlx::Error> {
    let Some((column, days)) = t.window() else {
        return Ok(0);
    };
    let sql = format!(
        "DELETE FROM public.{} WHERE {column} < now() - make_interval(days => $1)",
        t.name
    );
    let days = i32::try_from(days).unwrap_or(i32::MAX);
    Ok(sqlx::query(AssertSqlSafe(sql))
        .bind(days)
        .execute(cloud)
        .await?
        .rows_affected())
}

/// Sube una tabla, lote por lote, y guarda el checkpoint después de cada lote.
async fn sync_table(
    local: &PgPool,
    cloud: &PgPool,
    cfg: &CloudSyncConfig,
    t: &TableSpec,
    owner_id: &str,
    state: &mut SyncState,
    state_path: &Path,
) -> Result<u64, SyncError> {
    let overlap = TimeDelta::minutes(i64::from(cfg.sync.overlap_minutes));
    let previous = state.tables.get(&t.name).cloned();
    let mut after: Option<(DateTime<Utc>, String)> = previous
        .as_ref()
        .map(|c| (c.cursor - overlap, String::new()));
    let select = select_sql(t, cfg.sync.batch_rows);
    let insert = insert_sql(t);
    let window_days = t
        .window()
        .map(|(_, d)| i32::try_from(d).unwrap_or(i32::MAX));
    let mut rows_read = 0_u64;
    loop {
        let mut q =
            sqlx::query_as::<_, (String, DateTime<Utc>, String)>(AssertSqlSafe(select.as_str()))
                .bind(after.as_ref().map(|(c, _)| *c))
                .bind(after.as_ref().map(|(_, k)| k.clone()).unwrap_or_default());
        if let Some(d) = window_days {
            q = q.bind(d);
        }
        let rows = q.fetch_all(local).await?;
        let Some((_, last_cur, last_key)) = rows.last().cloned() else {
            break;
        };
        let docs: Vec<&str> = rows.iter().map(|(d, _, _)| d.as_str()).collect();
        let batch = format!("[{}]", docs.join(","));
        sqlx::query(AssertSqlSafe(insert.as_str()))
            .bind(owner_id)
            .bind(batch)
            .execute(cloud)
            .await?;
        rows_read += rows.len() as u64;
        // El checkpoint nunca retrocede (la vuelta atrás del solapamiento no lo baja).
        let advanced = match &previous {
            Some(p) if (p.cursor, p.key.as_str()) > (last_cur, last_key.as_str()) => p.clone(),
            _ => Checkpoint {
                cursor: last_cur,
                key: last_key.clone(),
            },
        };
        state.tables.insert(t.name.clone(), advanced);
        state.save(state_path)?;
        let full = rows.len() >= cfg.sync.batch_rows as usize;
        after = Some((last_cur, last_key));
        if !full {
            break;
        }
    }
    Ok(rows_read)
}

/// Una corrida entera: poda las ventanas, revisa el tope de tamaño, sube cada tabla y deja una
/// fila de auditoría por tabla en `cloud_sync_log` (contrato `cloud_sync_run.v1`).
pub async fn run(
    local: &PgPool,
    cloud: &PgPool,
    cfg: &CloudSyncConfig,
    owner_id: &str,
    state: &mut SyncState,
    state_path: &Path,
) -> Result<RunReport, SyncError> {
    let (run_id,): (String,) = sqlx::query_as("SELECT gen_random_uuid()::text")
        .fetch_one(cloud)
        .await?;
    let mut pruned = Vec::with_capacity(cfg.tables.len());
    for t in &cfg.tables {
        pruned.push(prune(cloud, t).await?);
    }
    let (bytes,): (i64,) = sqlx::query_as("SELECT pg_database_size(current_database())")
        .fetch_one(cloud)
        .await?;
    let used_mb = bytes / (1024 * 1024);
    if used_mb > i64::from(cfg.sync.max_cloud_mb) {
        return Err(SyncError::CloudTooBig {
            used_mb,
            max_mb: cfg.sync.max_cloud_mb,
        });
    }
    let mut tables = Vec::with_capacity(cfg.tables.len());
    for (t, rows_pruned) in cfg.tables.iter().zip(pruned) {
        let started_at = Utc::now();
        let rows_read = sync_table(local, cloud, cfg, t, owner_id, state, state_path).await?;
        sqlx::query(
            "INSERT INTO public.cloud_sync_log \
             (owner_id, run_id, table_name, rows_read, rows_pruned, started_at, finished_at, origin) \
             VALUES ($1::uuid, $2::uuid, $3, $4, $5, $6, $7, 'mac-mini')",
        )
        .bind(owner_id)
        .bind(&run_id)
        .bind(&t.name)
        .bind(i32::try_from(rows_read).unwrap_or(i32::MAX))
        .bind(i32::try_from(rows_pruned).unwrap_or(i32::MAX))
        .bind(started_at)
        .bind(Utc::now())
        .execute(cloud)
        .await?;
        tables.push(TableReport {
            table: t.name.clone(),
            rows_read,
            rows_pruned,
        });
    }
    Ok(RunReport {
        run_id,
        cloud_mb: used_mb,
        tables,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sql_uses_only_configured_columns_and_the_derived_one() {
        let cfg =
            CloudSyncConfig::from_toml(include_str!("../../../../config/cloud_sync.toml")).unwrap();
        let academy = cfg
            .tables
            .iter()
            .find(|t| t.name == "academy_events")
            .unwrap();
        let sel = select_sql(academy, 10);
        assert!(sel.contains("(replay ->> 'passed')::boolean AS replay_passed"));
        assert!(!sel.contains("replay,") && !sel.contains(", replay "));
        assert!(insert_sql(academy).contains("replay_passed"));
        let gdelt = cfg
            .tables
            .iter()
            .find(|t| t.name == "gdelt_events")
            .unwrap();
        assert!(
            select_sql(gdelt, 10).contains("available_at >= now() - make_interval(days => $3)")
        );
        let news = cfg.tables.iter().find(|t| t.name == "news_items").unwrap();
        assert!(!select_sql(news, 10).contains("$3"));
    }
}
