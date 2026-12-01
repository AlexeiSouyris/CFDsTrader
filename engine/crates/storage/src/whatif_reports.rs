//! Lectura del último informe de ¿Y si…? (`whatif_reports`, `whatif_report.v1`, migración 0066,
//! #1041). Lo escribe Python (`cfds_intel.analogs.whatif`); acá solo se lee.

use serde_json::Value;

use crate::{PgStore, StorageError};

impl PgStore {
    /// El documento del último informe guardado, o `None` si todavía no hay ninguno.
    pub async fn latest_whatif_report(&self) -> Result<Option<Value>, StorageError> {
        Ok(
            sqlx::query_scalar("SELECT document FROM whatif_reports ORDER BY id DESC LIMIT 1")
                .fetch_optional(self.pool())
                .await?,
        )
    }
}
