//! Lectura de los grados-día de NOAA CPC (`degree_days`, `degree_day.v1`, migración 0070, ADR
//! 0027, #1130). La escribe Python (`cfds_intel.degree_days`); el motor solo lee, sin mirar el
//! futuro: de cada día, la última versión con `available_at <= at`.

use chrono::{DateTime, NaiveDate, Utc};
use rust_decimal::Decimal;

use crate::{PgStore, StorageError};

/// Un día de grados-día: la última versión disponible a la hora pedida.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DegreeDayRow {
    /// `hdd` o `cdd`.
    pub kind: String,
    pub date: NaiveDate,
    pub value: Decimal,
    pub normal: Decimal,
    pub normals_period: String,
    pub available_at: DateTime<Utc>,
}

impl PgStore {
    /// Los días de `region` en `[from, to]`, cada uno en su última versión con
    /// `available_at <= at`, ordenados por tipo y fecha.
    pub async fn degree_days_between(
        &self,
        region: &str,
        from: NaiveDate,
        to: NaiveDate,
        at: DateTime<Utc>,
    ) -> Result<Vec<DegreeDayRow>, StorageError> {
        let rows: Vec<(String, NaiveDate, Decimal, Decimal, String, DateTime<Utc>)> =
            sqlx::query_as(
                "SELECT DISTINCT ON (kind, date) kind, date, value, normal, normals_period,
                        available_at
                 FROM degree_days
                 WHERE region = $1 AND weights = 'population' AND date BETWEEN $2 AND $3
                   AND available_at <= $4
                 ORDER BY kind, date, available_at DESC",
            )
            .bind(region)
            .bind(from)
            .bind(to)
            .bind(at)
            .fetch_all(self.pool())
            .await?;
        Ok(rows
            .into_iter()
            .map(
                |(kind, date, value, normal, normals_period, available_at)| DegreeDayRow {
                    kind,
                    date,
                    value,
                    normal,
                    normals_period,
                    available_at,
                },
            )
            .collect())
    }
}
