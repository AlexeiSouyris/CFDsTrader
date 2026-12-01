//! Lectura del brief diario (`daily_briefs`, `daily_brief.v1`, migración 0072, #1122/#1123). Lo
//! escribe Python (`cfds_intel.brief`); acá solo se lee. La versión vigente de un día es la de
//! `generated_at` más nuevo, nunca una armada después de `now`.

use chrono::{DateTime, NaiveDate, Utc};
use serde_json::Value;

use crate::{PgStore, StorageError};

impl PgStore {
    /// El documento del brief de `day` (o del último día, sin `day`) armado a más tardar en
    /// `now`; `None` si no hay ninguno.
    pub async fn daily_brief(
        &self,
        day: Option<NaiveDate>,
        now: DateTime<Utc>,
    ) -> Result<Option<Value>, StorageError> {
        Ok(sqlx::query_scalar(
            "SELECT document FROM daily_briefs
             WHERE generated_at <= $2 AND ($1::date IS NULL OR brief_date = $1)
             ORDER BY brief_date DESC, generated_at DESC LIMIT 1",
        )
        .bind(day)
        .bind(now)
        .fetch_optional(self.pool())
        .await?)
    }
}
