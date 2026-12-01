//! Lectura de la última foto de buques tanque (`tanker_estimates`, `tanker_estimate.v1`, #1048).
//! La tabla la escribe Python (`cfds_intel.tankers snapshot`). El motor solo lee, sin mirar el
//! futuro: la foto más nueva con `computed_at` en `(since, until]`.

use chrono::{DateTime, Utc};
use sqlx::Row;

use crate::{PgStore, StorageError};

/// Un buque de la foto. La carga es una estimación por calado, no una medición.
#[derive(Debug, Clone, PartialEq)]
pub struct TankerRow {
    pub mmsi: String,
    pub computed_at: DateTime<Utc>,
    pub imo: Option<i32>,
    pub name: Option<String>,
    pub category: String,
    pub lat: f64,
    pub lon: f64,
    pub zone_id: String,
    pub position_at: DateTime<Utc>,
    pub load_state: String,
    pub reason: Option<String>,
    pub warning: Option<String>,
    pub size_class: Option<String>,
    pub load_fraction: Option<f32>,
    pub cargo_t: Option<f32>,
    pub barrels_low: Option<f32>,
    pub barrels_high: Option<f32>,
    pub basis: Option<String>,
    pub stationary_since: Option<DateTime<Utc>>,
    pub floating_storage: bool,
    pub sanction_list_at: Option<DateTime<Utc>>,
    pub sanction_name: Option<String>,
    pub sanction_programs: Option<String>,
}

impl PgStore {
    /// Las filas de la foto más nueva con `computed_at` en `(since, until]`. Orden: MMSI.
    pub async fn tankers_latest(
        &self,
        since: DateTime<Utc>,
        until: DateTime<Utc>,
    ) -> Result<Vec<TankerRow>, StorageError> {
        let rows = sqlx::query(
            "SELECT mmsi, computed_at, imo, name, category, lat, lon, zone_id, position_at,
                    load_state, reason, warning, size_class, load_fraction, cargo_t, barrels_low,
                    barrels_high, basis, stationary_since, floating_storage, sanction_list_at,
                    sanction_name, sanction_programs
             FROM tanker_estimates
             WHERE computed_at = (
                 SELECT max(computed_at) FROM tanker_estimates
                 WHERE computed_at > $1 AND computed_at <= $2
             )
             ORDER BY mmsi",
        )
        .bind(since)
        .bind(until)
        .fetch_all(self.pool())
        .await?;
        let out = rows
            .into_iter()
            .map(|r| {
                Ok(TankerRow {
                    mmsi: r.try_get("mmsi")?,
                    computed_at: r.try_get("computed_at")?,
                    imo: r.try_get("imo")?,
                    name: r.try_get("name")?,
                    category: r.try_get("category")?,
                    lat: r.try_get("lat")?,
                    lon: r.try_get("lon")?,
                    zone_id: r.try_get("zone_id")?,
                    position_at: r.try_get("position_at")?,
                    load_state: r.try_get("load_state")?,
                    reason: r.try_get("reason")?,
                    warning: r.try_get("warning")?,
                    size_class: r.try_get("size_class")?,
                    load_fraction: r.try_get("load_fraction")?,
                    cargo_t: r.try_get("cargo_t")?,
                    barrels_low: r.try_get("barrels_low")?,
                    barrels_high: r.try_get("barrels_high")?,
                    basis: r.try_get("basis")?,
                    stationary_since: r.try_get("stationary_since")?,
                    floating_storage: r.try_get("floating_storage")?,
                    sanction_list_at: r.try_get("sanction_list_at")?,
                    sanction_name: r.try_get("sanction_name")?,
                    sanction_programs: r.try_get("sanction_programs")?,
                })
            })
            .collect::<Result<Vec<_>, sqlx::Error>>()?;
        Ok(out)
    }
}
