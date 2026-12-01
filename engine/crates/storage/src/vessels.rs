//! Lectura de los buques tanque cerca de los pasos estrechos para `gateway_vessels.v1` (ADR 0022
//! fase 2, #1016). Desde #1032 sale de `ais_positions` (solo tipos 80 a 89 dentro del radio de un
//! paso) y de los datos estáticos de `ais_vessel_statics`; `vessel_positions` quedó congelada.
//! Las tablas las escribe Python (`cfds_intel.chokepoints ais --serve`). El motor solo lee, sin
//! mirar el futuro.

use chrono::{DateTime, Utc};

use crate::{PgStore, StorageError};

/// La última posición de un buque en la ventana.
#[derive(Debug, Clone, PartialEq)]
pub struct VesselRow {
    pub mmsi: String,
    pub name: Option<String>,
    pub ship_type: i16,
    pub chokepoint_id: String,
    pub lat: f64,
    pub lon: f64,
    pub sog: Option<f32>,
    pub cog: Option<f32>,
    pub destination: Option<String>,
    pub available_at: DateTime<Utc>,
}

type Row = (
    String,
    Option<String>,
    i16,
    String,
    f64,
    f64,
    Option<f32>,
    Option<f32>,
    Option<String>,
    DateTime<Utc>,
);

impl PgStore {
    /// La última posición de cada buque con `available_at` en `(since, until]`. Orden: paso y MMSI.
    pub async fn vessels_latest(
        &self,
        since: DateTime<Utc>,
        until: DateTime<Utc>,
    ) -> Result<Vec<VesselRow>, StorageError> {
        let rows: Vec<Row> = sqlx::query_as(
            "SELECT p.mmsi, s.name, p.ship_type, p.chokepoint_id, p.lat, p.lon, p.sog, p.cog,
                    s.destination, p.available_at
             FROM (
                 SELECT DISTINCT ON (mmsi) *
                 FROM ais_positions
                 WHERE available_at > $1 AND available_at <= $2
                 ORDER BY mmsi, available_at DESC
             ) p
             LEFT JOIN LATERAL (
                 SELECT name, destination FROM ais_vessel_statics v
                 WHERE v.mmsi = p.mmsi AND v.available_at <= $2
                 ORDER BY v.available_at DESC LIMIT 1
             ) s ON true
             WHERE p.chokepoint_id IS NOT NULL AND p.ship_type BETWEEN 80 AND 89
             ORDER BY p.chokepoint_id, p.mmsi",
        )
        .bind(since)
        .bind(until)
        .fetch_all(self.pool())
        .await?;
        Ok(rows
            .into_iter()
            .map(
                |(
                    mmsi,
                    name,
                    ship_type,
                    chokepoint_id,
                    lat,
                    lon,
                    sog,
                    cog,
                    destination,
                    available_at,
                )| {
                    VesselRow {
                        mmsi,
                        name,
                        ship_type,
                        chokepoint_id,
                        lat,
                        lon,
                        sog,
                        cog,
                        destination,
                        available_at,
                    }
                },
            )
            .collect())
    }
}
