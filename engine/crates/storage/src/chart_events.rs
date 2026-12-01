//! Lecturas para la línea de tiempo de eventos del gráfico (#1034), **solo lectura**: los
//! pronósticos del calendario (`calendar_estimates`), los datos reales oficiales
//! (`release_actuals`), las publicaciones de la EIA (`eia_releases`) y los lotes de GDELT
//! (`gdelt_events`) agrupados.
//!
//! Todo lo escribe Python. Sin mirar el futuro: cada lectura recibe un `until` y nada visto,
//! leído o disponible después sale de acá (CLAUDE.md §5b).

use cfds_core::{CalendarEstimate, ReleaseActual};
use chrono::{DateTime, NaiveDate, SecondsFormat, Utc};
use rust_decimal::Decimal;

use crate::{PgStore, StorageError};

/// Una fila de `eia_release.v1`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EiaReleaseRow {
    pub report: String,
    pub period_end: NaiveDate,
    pub status: String,
    pub scheduled_at: DateTime<Utc>,
    pub published_at: DateTime<Utc>,
    pub time_rule: String,
    pub source_url: String,
}

/// Un lote de 15 minutos de GDELT con sus eventos guardados (#1034).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GdeltBatchCount {
    pub batch_at: DateTime<Utc>,
    /// El `available_at` más tardío del lote: desde ahí se conoce el lote entero.
    pub available_at: DateTime<Utc>,
    pub events: i64,
    /// Eventos de conflicto material (`quad_class` = 4).
    pub material_conflict: i64,
    /// El código CAMEO raíz más frecuente del lote.
    pub top_root_code: String,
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

type EiaRow = (
    String,
    NaiveDate,
    String,
    DateTime<Utc>,
    DateTime<Utc>,
    String,
    String,
);

type GdeltRow = (DateTime<Utc>, DateTime<Utc>, i64, i64, String);

fn utc(t: DateTime<Utc>) -> String {
    t.to_rfc3339_opts(SecondsFormat::AutoSi, true)
}

impl PgStore {
    /// Instantáneas del pronóstico de eventos con hora en `[from, to]`, vistas hasta
    /// `seen_until`, en orden. Cada fila se valida con `calendar_estimate.v1`.
    pub async fn calendar_estimates_between(
        &self,
        from: DateTime<Utc>,
        to: DateTime<Utc>,
        seen_until: DateTime<Utc>,
    ) -> Result<Vec<CalendarEstimate>, StorageError> {
        let rows: Vec<EstimateRow> = sqlx::query_as(
            "SELECT source, event, country, scheduled_at, forecast_raw, previous_raw,
                    forecast_value, previous_value, unit, seen_at
             FROM calendar_estimates
             WHERE scheduled_at >= $1 AND scheduled_at <= $2 AND seen_at <= $3
             ORDER BY scheduled_at, source, event, country, seen_at",
        )
        .bind(from)
        .bind(to)
        .bind(seen_until)
        .fetch_all(self.pool())
        .await?;
        rows.into_iter()
            .map(
                |(source, event, country, scheduled, f_raw, p_raw, f, p, unit, seen)| {
                    let doc = serde_json::json!({
                        "source": source,
                        "event": event,
                        "country": country,
                        "scheduled_at": utc(scheduled),
                        "forecast_raw": f_raw,
                        "previous_raw": p_raw,
                        "forecast_value": f.map(|d| d.normalize().to_string()),
                        "previous_value": p.map(|d| d.normalize().to_string()),
                        "unit": unit,
                        "seen_at": utc(seen),
                    });
                    serde_json::from_value(doc).map_err(StorageError::from)
                },
            )
            .collect()
    }

    /// Datos reales oficiales publicados en `[from, to]` y leídos hasta `retrieved_until`, en
    /// orden. Cada fila se valida con `release_actual.v1`.
    pub async fn release_actuals_between(
        &self,
        from: DateTime<Utc>,
        to: DateTime<Utc>,
        retrieved_until: DateTime<Utc>,
    ) -> Result<Vec<ReleaseActual>, StorageError> {
        let rows: Vec<ActualRow> = sqlx::query_as(
            "SELECT source, series_id, reference_period, value, unit, vintage, released_at,
                    retrieved_at, source_url
             FROM release_actuals
             WHERE released_at >= $1 AND released_at <= $2 AND retrieved_at <= $3
             ORDER BY series_id, reference_period, retrieved_at, vintage",
        )
        .bind(from)
        .bind(to)
        .bind(retrieved_until)
        .fetch_all(self.pool())
        .await?;
        rows.into_iter()
            .map(
                |(source, series, period, value, unit, vintage, released, retrieved, url)| {
                    let doc = serde_json::json!({
                        "source": source,
                        "series_id": series,
                        "reference_period": period,
                        "value": value.normalize().to_string(),
                        "unit": unit,
                        "vintage": vintage,
                        "released_at": utc(released),
                        "retrieved_at": utc(retrieved),
                        "source_url": url,
                    });
                    serde_json::from_value(doc).map_err(StorageError::from)
                },
            )
            .collect()
    }

    /// Filas de `eia_releases` con hora en `[from, to]` publicadas hasta `published_until`, en
    /// orden de hora.
    pub async fn eia_releases_between(
        &self,
        from: DateTime<Utc>,
        to: DateTime<Utc>,
        published_until: DateTime<Utc>,
    ) -> Result<Vec<EiaReleaseRow>, StorageError> {
        let rows: Vec<EiaRow> = sqlx::query_as(
            "SELECT report, period_end, status, scheduled_at, published_at, time_rule, source_url
             FROM eia_releases
             WHERE scheduled_at >= $1 AND scheduled_at <= $2 AND published_at <= $3
             ORDER BY scheduled_at, report, period_end, published_at",
        )
        .bind(from)
        .bind(to)
        .bind(published_until)
        .fetch_all(self.pool())
        .await?;
        Ok(rows
            .into_iter()
            .map(
                |(
                    report,
                    period_end,
                    status,
                    scheduled_at,
                    published_at,
                    time_rule,
                    source_url,
                )| {
                    EiaReleaseRow {
                        report,
                        period_end,
                        status,
                        scheduled_at,
                        published_at,
                        time_rule,
                        source_url,
                    }
                },
            )
            .collect())
    }

    /// Los lotes de GDELT con al menos `min_events` eventos, disponibles en `[from, to]` y hasta
    /// `available_until`, en orden. Un lote cuenta desde el `available_at` de su último evento.
    pub async fn gdelt_batch_counts(
        &self,
        from: DateTime<Utc>,
        to: DateTime<Utc>,
        available_until: DateTime<Utc>,
        min_events: u32,
    ) -> Result<Vec<GdeltBatchCount>, StorageError> {
        let rows: Vec<GdeltRow> = sqlx::query_as(
            "SELECT batch_at, max(available_at) AS available_at, count(*) AS events,
                    count(*) FILTER (WHERE quad_class = 4) AS material_conflict,
                    mode() WITHIN GROUP (ORDER BY event_root_code) AS top_root_code
             FROM gdelt_events
             WHERE available_at <= $3 AND available_at <= $2
               AND available_at >= $1 - interval '1 day'
             GROUP BY batch_at
             HAVING count(*) >= $4 AND max(available_at) >= $1
             ORDER BY available_at, batch_at",
        )
        .bind(from)
        .bind(to)
        .bind(available_until)
        .bind(i64::from(min_events))
        .fetch_all(self.pool())
        .await?;
        Ok(rows
            .into_iter()
            .map(
                |(batch_at, available_at, events, material_conflict, top_root_code)| {
                    GdeltBatchCount {
                        batch_at,
                        available_at,
                        events,
                        material_conflict,
                        top_root_code,
                    }
                },
            )
            .collect())
    }
}
