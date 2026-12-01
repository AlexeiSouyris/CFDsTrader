//! Lecturas para el estudio de evento (#1038): primeros datos de la EIA, el calendario con su
//! consenso y su dato real, y la novedad del FOMC. Todo lo escribe Python; el motor solo lee, y
//! solo lo publicado **antes** de `until` (el inicio del fuera de muestra).

use cfds_core::{CalendarEstimate, ReleaseActual, StatUnit, Vintage};
use chrono::{DateTime, NaiveDate, Utc};
use rust_decimal::Decimal;

use crate::{PgStore, StorageError};

fn unit(s: &str) -> Result<StatUnit, StorageError> {
    Ok(match s {
        "percent" => StatUnit::Percent,
        "thousands" => StatUnit::Thousands,
        "millions" => StatUnit::Millions,
        "billions" => StatUnit::Billions,
        "trillions" => StatUnit::Trillions,
        "level" => StatUnit::Level,
        other => {
            return Err(StorageError::CorruptRow(format!(
                "unidad desconocida: {other}"
            )));
        }
    })
}

type EstimateRow = (
    String,
    String,
    String,
    DateTime<Utc>,
    Option<String>,
    Option<String>,
    Option<Decimal>,
    Option<Decimal>,
    Option<String>,
    DateTime<Utc>,
);

type ActualRow = (
    String,
    String,
    String,
    Decimal,
    String,
    String,
    DateTime<Utc>,
    DateTime<Utc>,
    String,
);

impl PgStore {
    /// Primeros datos (`vintage = 'first'`) de una serie de la EIA publicados antes de `until`:
    /// `(period_end, value, released_at)`, por semana.
    pub async fn eia_first_values(
        &self,
        series_id: &str,
        until: DateTime<Utc>,
    ) -> Result<Vec<(NaiveDate, Decimal, DateTime<Utc>)>, StorageError> {
        Ok(sqlx::query_as(
            "SELECT period_end, value, released_at FROM eia_weekly_values
             WHERE series_id = $1 AND vintage = 'first' AND released_at IS NOT NULL
               AND released_at < $2
             ORDER BY period_end",
        )
        .bind(series_id)
        .bind(until)
        .fetch_all(self.pool())
        .await?)
    }

    /// Instantáneas del calendario de eventos programados antes de `until`.
    pub async fn calendar_estimates_before(
        &self,
        until: DateTime<Utc>,
    ) -> Result<Vec<CalendarEstimate>, StorageError> {
        let rows: Vec<EstimateRow> = sqlx::query_as(
            "SELECT source, event, country, scheduled_at, forecast_raw, previous_raw,
                    forecast_value, previous_value, unit, seen_at
             FROM calendar_estimates WHERE scheduled_at < $1
             ORDER BY scheduled_at, seen_at",
        )
        .bind(until)
        .fetch_all(self.pool())
        .await?;
        rows.into_iter()
            .map(|r| {
                Ok(CalendarEstimate {
                    source: r.0,
                    event: r.1,
                    country: r.2,
                    scheduled_at: r.3,
                    forecast_raw: r.4,
                    previous_raw: r.5,
                    forecast_value: r.6,
                    previous_value: r.7,
                    unit: r.8.as_deref().map(unit).transpose()?,
                    seen_at: r.9,
                })
            })
            .collect()
    }

    /// Datos reales oficiales publicados antes de `until`.
    pub async fn release_actuals_before(
        &self,
        until: DateTime<Utc>,
    ) -> Result<Vec<ReleaseActual>, StorageError> {
        let rows: Vec<ActualRow> = sqlx::query_as(
            "SELECT source, series_id, reference_period, value, unit, vintage, released_at,
                    retrieved_at, source_url
             FROM release_actuals WHERE released_at < $1
             ORDER BY released_at, retrieved_at",
        )
        .bind(until)
        .fetch_all(self.pool())
        .await?;
        rows.into_iter()
            .map(|r| {
                Ok(ReleaseActual {
                    source: r.0,
                    series_id: r.1,
                    reference_period: r.2,
                    value: r.3,
                    unit: unit(&r.4)?,
                    vintage: match r.5.as_str() {
                        "first" => Vintage::First,
                        "revised" => Vintage::Revised,
                        o => {
                            return Err(StorageError::CorruptRow(format!("vintage: {o}")));
                        }
                    },
                    released_at: r.6,
                    retrieved_at: r.7,
                    source_url: r.8,
                })
            })
            .collect()
    }

    /// Novedad de los comunicados del FOMC de un método y versión, disponible antes de `until`:
    /// `(available_at, value)`, en orden.
    pub async fn fomc_novelty_before(
        &self,
        method: &str,
        method_version: &str,
        until: DateTime<Utc>,
    ) -> Result<Vec<(DateTime<Utc>, Decimal)>, StorageError> {
        Ok(sqlx::query_as(
            "SELECT available_at, value FROM fomc_statement_novelty
             WHERE method = $1 AND method_version = $2 AND available_at < $3
             ORDER BY available_at",
        )
        .bind(method)
        .bind(method_version)
        .bind(until)
        .fetch_all(self.pool())
        .await?)
    }
}
