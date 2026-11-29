//! Lectura de los valores semanales de la EIA (`eia_weekly_values`, `eia_weekly_value.v1`,
//! ADR 0021, #882). La tabla la escribe Python (`cfds_intel.energy`). El motor solo la lee, sin
//! mirar el futuro: nada leído después de `retrieved_until` sale de acá.

use chrono::{DateTime, NaiveDate, Utc};
use rust_decimal::Decimal;

use crate::{PgStore, StorageError};

/// La última lectura de una semana de una serie.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EiaValueRow {
    pub series_id: String,
    pub period_end: NaiveDate,
    pub value: Decimal,
    pub vintage: String,
    pub released_at: Option<DateTime<Utc>>,
    pub retrieved_at: DateTime<Utc>,
}

type Row = (
    String,
    NaiveDate,
    Decimal,
    String,
    Option<DateTime<Utc>>,
    DateTime<Utc>,
);

impl PgStore {
    /// Las últimas `weeks` semanas de cada serie de `series_ids`, con la última lectura de cada
    /// semana hecha hasta `retrieved_until`. Orden: serie y semana, de la más vieja a la más
    /// nueva.
    pub async fn eia_latest_weeks(
        &self,
        series_ids: &[String],
        retrieved_until: DateTime<Utc>,
        weeks: u32,
    ) -> Result<Vec<EiaValueRow>, StorageError> {
        let rows: Vec<Row> = sqlx::query_as(
            "SELECT series_id, period_end, value, vintage, released_at, retrieved_at FROM (
                 SELECT *, row_number() OVER (PARTITION BY series_id ORDER BY period_end DESC) AS n
                 FROM (
                     SELECT DISTINCT ON (series_id, period_end)
                            series_id, period_end, value, vintage, released_at, retrieved_at
                     FROM eia_weekly_values
                     WHERE series_id = ANY($1) AND retrieved_at <= $2
                     ORDER BY series_id, period_end, retrieved_at DESC, inserted_at DESC
                 ) last_read
             ) ranked
             WHERE n <= $3
             ORDER BY series_id, period_end",
        )
        .bind(series_ids)
        .bind(retrieved_until)
        .bind(i64::from(weeks))
        .fetch_all(self.pool())
        .await?;
        Ok(rows
            .into_iter()
            .map(
                |(series_id, period_end, value, vintage, released_at, retrieved_at)| EiaValueRow {
                    series_id,
                    period_end,
                    value,
                    vintage,
                    released_at,
                    retrieved_at,
                },
            )
            .collect())
    }
}
