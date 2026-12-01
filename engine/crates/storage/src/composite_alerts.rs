//! Avisos de las alertas compuestas (`composite_alert_events`, `composite_alert_event.v1`, #1121).
//! Solo avisos: nada del broker, el runner ni el riesgo lee esta tabla.

use chrono::{DateTime, Utc};

use crate::{PgStore, StorageError};

/// Un aviso guardado.
#[derive(Debug, Clone, PartialEq)]
pub struct CompositeAlertEventRow {
    pub seq: i64,
    pub rule_id: String,
    pub rule_name: String,
    pub fired_at: DateTime<Utc>,
    /// Arreglo JSON de `{label, observed, met}`.
    pub conditions: serde_json::Value,
}

type EventRow = (i64, String, String, DateTime<Utc>, serde_json::Value);

impl PgStore {
    /// Guarda un aviso en su propia transacción. Si ya hay uno de la regla a esa hora, no hace
    /// nada y devuelve `false`.
    pub async fn insert_composite_alert_event(
        &self,
        rule_id: &str,
        rule_name: &str,
        fired_at: DateTime<Utc>,
        conditions: &serde_json::Value,
    ) -> Result<bool, StorageError> {
        let done = sqlx::query(
            "INSERT INTO composite_alert_events (rule_id, rule_name, fired_at, conditions)
             VALUES ($1, $2, $3, $4)
             ON CONFLICT (rule_id, fired_at) DO NOTHING",
        )
        .bind(rule_id)
        .bind(rule_name)
        .bind(fired_at)
        .bind(conditions)
        .execute(self.pool())
        .await?;
        Ok(done.rows_affected() == 1)
    }

    /// Los últimos `limit` avisos con `fired_at ≤ until`, del más nuevo al más viejo.
    pub async fn composite_alert_events(
        &self,
        until: DateTime<Utc>,
        limit: i64,
    ) -> Result<Vec<CompositeAlertEventRow>, StorageError> {
        let rows: Vec<EventRow> = sqlx::query_as(
            "SELECT seq, rule_id, rule_name, fired_at, conditions FROM composite_alert_events
             WHERE fired_at <= $1 ORDER BY fired_at DESC, seq DESC LIMIT $2",
        )
        .bind(until)
        .bind(limit)
        .fetch_all(self.pool())
        .await?;
        Ok(rows
            .into_iter()
            .map(
                |(seq, rule_id, rule_name, fired_at, conditions)| CompositeAlertEventRow {
                    seq,
                    rule_id,
                    rule_name,
                    fired_at,
                    conditions,
                },
            )
            .collect())
    }

    /// El último aviso de cada regla hasta `until`: `(regla, hora)`.
    pub async fn composite_alert_last_fired(
        &self,
        until: DateTime<Utc>,
    ) -> Result<Vec<(String, DateTime<Utc>)>, StorageError> {
        Ok(sqlx::query_as(
            "SELECT rule_id, max(fired_at) FROM composite_alert_events
             WHERE fired_at <= $1 GROUP BY rule_id",
        )
        .bind(until)
        .fetch_all(self.pool())
        .await?)
    }
}
