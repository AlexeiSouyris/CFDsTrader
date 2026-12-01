//! Lectura de los pasos estrechos de energía (ADR 0022, #998): tránsitos de IMF PortWatch
//! (`chokepoint_transit_days`, `chokepoint_transit_day.v1`) y conteos de conflicto de GDELT
//! (`chokepoint_conflict_counts`, `chokepoint_conflict_count.v1`). Las tablas las escribe Python
//! (`cfds_intel.chokepoints`). El motor solo lee, sin mirar el futuro: nada disponible después de
//! `until` sale de acá.

use chrono::{DateTime, NaiveDate, Utc};
use rust_decimal::Decimal;

use crate::{PgStore, StorageError};

/// La última versión de un día de un paso.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TransitDayRow {
    pub chokepoint_id: String,
    pub date: NaiveDate,
    pub n_tanker: i32,
    pub n_total: i32,
    pub capacity_tanker: i64,
    pub available_at: DateTime<Utc>,
}

/// El último conteo de conflicto de un paso.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ConflictCountRow {
    pub chokepoint_id: String,
    pub computed_at: DateTime<Utc>,
    pub window_days: i32,
    pub n_events: i32,
}

type DayRow = (String, NaiveDate, i32, i32, i64, DateTime<Utc>);

impl PgStore {
    /// Los últimos `days` días de cada paso de `ids`, con la última versión de cada día
    /// disponible hasta `until`. Orden: paso y día, del más viejo al más nuevo.
    pub async fn chokepoint_latest_days(
        &self,
        ids: &[String],
        until: DateTime<Utc>,
        days: u32,
    ) -> Result<Vec<TransitDayRow>, StorageError> {
        let rows: Vec<DayRow> = sqlx::query_as(
            "SELECT chokepoint_id, date, n_tanker, n_total, capacity_tanker, available_at FROM (
                 SELECT *, row_number() OVER (PARTITION BY chokepoint_id ORDER BY date DESC) AS n
                 FROM (
                     SELECT DISTINCT ON (chokepoint_id, date)
                            chokepoint_id, date, n_tanker, n_total, capacity_tanker, available_at
                     FROM chokepoint_transit_days
                     WHERE chokepoint_id = ANY($1) AND available_at <= $2
                     ORDER BY chokepoint_id, date, available_at DESC, inserted_at DESC
                 ) last_version
             ) ranked
             WHERE n <= $3
             ORDER BY chokepoint_id, date",
        )
        .bind(ids)
        .bind(until)
        .bind(i64::from(days))
        .fetch_all(self.pool())
        .await?;
        Ok(rows
            .into_iter()
            .map(
                |(chokepoint_id, date, n_tanker, n_total, capacity_tanker, available_at)| {
                    TransitDayRow {
                        chokepoint_id,
                        date,
                        n_tanker,
                        n_total,
                        capacity_tanker,
                        available_at,
                    }
                },
            )
            .collect())
    }

    /// El último conteo de conflicto de cada paso de `ids` calculado hasta `until`.
    pub async fn chokepoint_latest_conflict(
        &self,
        ids: &[String],
        until: DateTime<Utc>,
    ) -> Result<Vec<ConflictCountRow>, StorageError> {
        let rows: Vec<(String, DateTime<Utc>, i32, i32)> = sqlx::query_as(
            "SELECT DISTINCT ON (chokepoint_id) chokepoint_id, computed_at, window_days, n_events
             FROM chokepoint_conflict_counts
             WHERE chokepoint_id = ANY($1) AND computed_at <= $2
             ORDER BY chokepoint_id, computed_at DESC, inserted_at DESC",
        )
        .bind(ids)
        .bind(until)
        .fetch_all(self.pool())
        .await?;
        Ok(rows
            .into_iter()
            .map(
                |(chokepoint_id, computed_at, window_days, n_events)| ConflictCountRow {
                    chokepoint_id,
                    computed_at,
                    window_days,
                    n_events,
                },
            )
            .collect())
    }

    /// Las celdas de presencia de Global Fishing Watch del último día con datos de cada zona de
    /// `ids`, en la última versión disponible hasta `until` (ADR 0025 §1, #1107). Orden: zona,
    /// latitud, longitud.
    pub async fn chokepoint_presence_latest(
        &self,
        ids: &[String],
        until: DateTime<Utc>,
    ) -> Result<Vec<PresenceCellRow>, StorageError> {
        let rows: Vec<PresenceRow> = sqlx::query_as(
            "WITH last_day AS (
                 SELECT DISTINCT ON (zone_id) zone_id, date
                 FROM chokepoint_presence_days
                 WHERE zone_id = ANY($1) AND available_at <= $2
                 ORDER BY zone_id, date DESC
             ), last_version AS (
                 SELECT p.zone_id, p.date, max(p.available_at) AS at
                 FROM chokepoint_presence_days p
                 JOIN last_day d ON d.zone_id = p.zone_id AND d.date = p.date
                 WHERE p.available_at <= $2
                 GROUP BY p.zone_id, p.date
             )
             SELECT p.zone_id, p.date, p.lat, p.lon, p.hours, p.vessels, p.dataset, p.available_at
             FROM chokepoint_presence_days p
             JOIN last_version v
               ON v.zone_id = p.zone_id AND v.date = p.date AND v.at = p.available_at
             ORDER BY p.zone_id, p.lat, p.lon",
        )
        .bind(ids)
        .bind(until)
        .fetch_all(self.pool())
        .await?;
        Ok(rows
            .into_iter()
            .map(
                |(zone_id, date, lat, lon, hours, vessels, dataset, available_at)| {
                    PresenceCellRow {
                        zone_id,
                        date,
                        lat,
                        lon,
                        hours,
                        vessels,
                        dataset,
                        available_at,
                    }
                },
            )
            .collect())
    }
}

/// Un valor con hora de un paso: el último de cada hora (conflicto de GDELT o cociente del AIS).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HourlyValueRow {
    pub chokepoint_id: String,
    pub at: DateTime<Utc>,
    pub value: Decimal,
}

type HourlyRow = (String, DateTime<Utc>, Decimal);

impl PgStore {
    /// Todas las versiones de los días de PortWatch de `ids` con fecha ≥ `since` disponibles hasta
    /// `until` (#1119: el ITC elige a cada hora la versión que se veía entonces). Orden: paso, día y
    /// `available_at`.
    pub async fn chokepoint_transit_versions(
        &self,
        ids: &[String],
        since: NaiveDate,
        until: DateTime<Utc>,
    ) -> Result<Vec<TransitDayRow>, StorageError> {
        let rows: Vec<DayRow> = sqlx::query_as(
            "SELECT chokepoint_id, date, n_tanker, n_total, capacity_tanker, available_at
             FROM chokepoint_transit_days
             WHERE chokepoint_id = ANY($1) AND date >= $2 AND available_at <= $3
             ORDER BY chokepoint_id, date, available_at",
        )
        .bind(ids)
        .bind(since)
        .bind(until)
        .fetch_all(self.pool())
        .await?;
        Ok(rows
            .into_iter()
            .map(
                |(chokepoint_id, date, n_tanker, n_total, capacity_tanker, available_at)| {
                    TransitDayRow {
                        chokepoint_id,
                        date,
                        n_tanker,
                        n_total,
                        capacity_tanker,
                        available_at,
                    }
                },
            )
            .collect())
    }

    /// El último conteo de conflicto de cada hora, con `computed_at` en `(since, until]` (#1119).
    pub async fn chokepoint_conflict_hourly(
        &self,
        ids: &[String],
        since: DateTime<Utc>,
        until: DateTime<Utc>,
    ) -> Result<Vec<HourlyValueRow>, StorageError> {
        let rows: Vec<HourlyRow> = sqlx::query_as(
            "SELECT DISTINCT ON (chokepoint_id, date_trunc('hour', computed_at))
                    chokepoint_id, computed_at, n_events::numeric
             FROM chokepoint_conflict_counts
             WHERE chokepoint_id = ANY($1) AND computed_at > $2 AND computed_at <= $3
             ORDER BY chokepoint_id, date_trunc('hour', computed_at), computed_at DESC,
                      inserted_at DESC",
        )
        .bind(ids)
        .bind(since)
        .bind(until)
        .fetch_all(self.pool())
        .await?;
        Ok(hourly(rows))
    }

    /// El último cociente del AIS con dato (estado distinto de `sin_datos`) de cada hora, con
    /// `computed_at` en `(since, until]` (#1119).
    pub async fn chokepoint_ais_ratio_hourly(
        &self,
        ids: &[String],
        since: DateTime<Utc>,
        until: DateTime<Utc>,
    ) -> Result<Vec<HourlyValueRow>, StorageError> {
        let rows: Vec<HourlyRow> = sqlx::query_as(
            "SELECT DISTINCT ON (chokepoint_id, date_trunc('hour', computed_at))
                    chokepoint_id, computed_at, ratio::numeric
             FROM chokepoint_ais_status
             WHERE chokepoint_id = ANY($1) AND computed_at > $2 AND computed_at <= $3
               AND ratio IS NOT NULL AND state <> 'sin_datos'
             ORDER BY chokepoint_id, date_trunc('hour', computed_at), computed_at DESC",
        )
        .bind(ids)
        .bind(since)
        .bind(until)
        .fetch_all(self.pool())
        .await?;
        Ok(hourly(rows))
    }
}

fn hourly(rows: Vec<HourlyRow>) -> Vec<HourlyValueRow> {
    rows.into_iter()
        .map(|(chokepoint_id, at, value)| HourlyValueRow {
            chokepoint_id,
            at,
            value,
        })
        .collect()
}

/// Una celda de presencia de Global Fishing Watch (`chokepoint_presence_days`,
/// `chokepoint_presence_day.v1`).
#[derive(Debug, Clone, PartialEq)]
pub struct PresenceCellRow {
    pub zone_id: String,
    pub date: NaiveDate,
    pub lat: f64,
    pub lon: f64,
    pub hours: f32,
    pub vessels: i32,
    pub dataset: String,
    pub available_at: DateTime<Utc>,
}

type PresenceRow = (String, NaiveDate, f64, f64, f32, i32, String, DateTime<Utc>);
