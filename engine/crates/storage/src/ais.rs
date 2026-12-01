//! Lectura de los buques AIS (`ais_positions`, `ais_vessel_statics`, `chokepoint_ais_status`;
//! contratos `ais_position.v1`, `ais_vessel_static.v1` y `chokepoint_ais_status.v1`, #1032). Las
//! tablas las escribe Python (`cfds_intel.chokepoints ais --serve`). El motor solo lee, y nunca
//! algo recibido después de la hora del pedido.

use chrono::{DateTime, Utc};
use sqlx::Row;
use sqlx::postgres::PgRow;

use crate::{PgStore, StorageError};

/// Los datos estáticos vigentes de un buque (su última fila hasta la hora del pedido).
#[derive(Debug, Clone, PartialEq)]
pub struct AisStaticRow {
    pub imo: Option<i32>,
    pub name: Option<String>,
    pub length_m: Option<f32>,
    pub beam_m: Option<f32>,
    pub draught: Option<f32>,
    pub destination: Option<String>,
    pub eta: Option<DateTime<Utc>>,
    pub category: String,
    pub confidence: String,
    pub basis: String,
    pub available_at: DateTime<Utc>,
}

/// La última posición de un buque en la ventana, con sus datos estáticos vigentes.
#[derive(Debug, Clone, PartialEq)]
pub struct AisVesselRow {
    pub mmsi: String,
    pub ship_type: i16,
    pub zone_id: String,
    pub chokepoint_id: Option<String>,
    pub lat: f64,
    pub lon: f64,
    pub sog: Option<f32>,
    pub cog: Option<f32>,
    pub heading: Option<i16>,
    pub nav_status: Option<i16>,
    pub available_at: DateTime<Utc>,
    pub statics: Option<AisStaticRow>,
}

/// Un punto del trayecto guardado.
#[derive(Debug, Clone, PartialEq)]
pub struct AisTrackRow {
    pub lat: f64,
    pub lon: f64,
    pub sog: Option<f32>,
    pub nav_status: Option<i16>,
    pub available_at: DateTime<Utc>,
}

/// La última fila de estado de un paso.
#[derive(Debug, Clone, PartialEq)]
pub struct ChokepointAisStatusRow {
    pub chokepoint_id: String,
    pub computed_at: DateTime<Utc>,
    pub window_hours: i16,
    pub n_recent: i32,
    pub baseline_windows: i16,
    pub baseline_median: Option<f32>,
    pub baseline_min: Option<i32>,
    pub baseline_max: Option<i32>,
    pub share_as_low: Option<f32>,
    pub ratio: Option<f32>,
    pub coverage: f32,
    pub state: String,
    pub reason: Option<String>,
    pub feed_last_message_at: Option<DateTime<Utc>>,
    pub feed_down_since: Option<DateTime<Utc>>,
}

macro_rules! static_cols {
    () => {
        "s.imo, s.name, s.length_m, s.beam_m, s.draught, s.destination, s.eta, s.category,
         s.confidence, s.basis, s.available_at AS static_at"
    };
}

fn statics(r: &PgRow) -> Result<Option<AisStaticRow>, sqlx::Error> {
    let at: Option<DateTime<Utc>> = r.try_get("static_at")?;
    let Some(available_at) = at else {
        return Ok(None);
    };
    Ok(Some(AisStaticRow {
        imo: r.try_get("imo")?,
        name: r.try_get("name")?,
        length_m: r.try_get("length_m")?,
        beam_m: r.try_get("beam_m")?,
        draught: r.try_get("draught")?,
        destination: r.try_get("destination")?,
        eta: r.try_get("eta")?,
        category: r.try_get("category")?,
        confidence: r.try_get("confidence")?,
        basis: r.try_get("basis")?,
        available_at,
    }))
}

impl PgStore {
    /// La última posición de cada buque con `available_at` en `(since, until]`, con sus datos
    /// estáticos de hasta `until`. Orden: zona y MMSI.
    pub async fn ais_vessels_latest(
        &self,
        since: DateTime<Utc>,
        until: DateTime<Utc>,
    ) -> Result<Vec<AisVesselRow>, StorageError> {
        let rows = sqlx::query(concat!(
            "SELECT p.mmsi, p.ship_type, p.zone_id, p.chokepoint_id, p.lat, p.lon, p.sog, p.cog,
                    p.heading, p.nav_status, p.available_at, ",
            static_cols!(),
            " FROM (
                 SELECT DISTINCT ON (mmsi) *
                 FROM ais_positions
                 WHERE available_at > $1 AND available_at <= $2
                 ORDER BY mmsi, available_at DESC
             ) p
             LEFT JOIN LATERAL (
                 SELECT * FROM ais_vessel_statics v
                 WHERE v.mmsi = p.mmsi AND v.available_at <= $2
                 ORDER BY v.available_at DESC LIMIT 1
             ) s ON true
             ORDER BY p.zone_id, p.mmsi"
        ))
        .bind(since)
        .bind(until)
        .fetch_all(self.pool())
        .await?;
        rows.iter()
            .map(|r| {
                Ok(AisVesselRow {
                    mmsi: r.try_get("mmsi")?,
                    ship_type: r.try_get("ship_type")?,
                    zone_id: r.try_get("zone_id")?,
                    chokepoint_id: r.try_get("chokepoint_id")?,
                    lat: r.try_get("lat")?,
                    lon: r.try_get("lon")?,
                    sog: r.try_get("sog")?,
                    cog: r.try_get("cog")?,
                    heading: r.try_get("heading")?,
                    nav_status: r.try_get("nav_status")?,
                    available_at: r.try_get("available_at")?,
                    statics: statics(r)?,
                })
            })
            .collect::<Result<_, sqlx::Error>>()
            .map_err(Into::into)
    }

    /// Los datos estáticos vigentes de un buque a `until`.
    pub async fn ais_static(
        &self,
        mmsi: &str,
        until: DateTime<Utc>,
    ) -> Result<Option<AisStaticRow>, StorageError> {
        let row = sqlx::query(concat!(
            "SELECT ",
            static_cols!(),
            " FROM ais_vessel_statics s
             WHERE s.mmsi = $1 AND s.available_at <= $2
             ORDER BY s.available_at DESC LIMIT 1"
        ))
        .bind(mmsi)
        .bind(until)
        .fetch_optional(self.pool())
        .await?;
        match row {
            Some(r) => Ok(statics(&r)?),
            None => Ok(None),
        }
    }

    /// El trayecto guardado de un buque en `(since, until]`, del más viejo al más nuevo, como mucho
    /// los últimos `limit` puntos.
    pub async fn ais_track(
        &self,
        mmsi: &str,
        since: DateTime<Utc>,
        until: DateTime<Utc>,
        limit: i64,
    ) -> Result<Vec<AisTrackRow>, StorageError> {
        let rows = sqlx::query(
            "SELECT * FROM (
                 SELECT lat, lon, sog, nav_status, available_at FROM ais_positions
                 WHERE mmsi = $1 AND available_at > $2 AND available_at <= $3
                 ORDER BY available_at DESC LIMIT $4
             ) t ORDER BY available_at",
        )
        .bind(mmsi)
        .bind(since)
        .bind(until)
        .bind(limit)
        .fetch_all(self.pool())
        .await?;
        rows.iter()
            .map(|r| {
                Ok(AisTrackRow {
                    lat: r.try_get("lat")?,
                    lon: r.try_get("lon")?,
                    sog: r.try_get("sog")?,
                    nav_status: r.try_get("nav_status")?,
                    available_at: r.try_get("available_at")?,
                })
            })
            .collect::<Result<_, sqlx::Error>>()
            .map_err(Into::into)
    }

    /// La última fila de estado de cada paso calculada hasta `until`.
    pub async fn chokepoint_ais_status_latest(
        &self,
        until: DateTime<Utc>,
    ) -> Result<Vec<ChokepointAisStatusRow>, StorageError> {
        let rows = sqlx::query(
            "SELECT DISTINCT ON (chokepoint_id) *
             FROM chokepoint_ais_status
             WHERE computed_at <= $1 AND computed_at > $1 - interval '7 days'
             ORDER BY chokepoint_id, computed_at DESC",
        )
        .bind(until)
        .fetch_all(self.pool())
        .await?;
        rows.iter()
            .map(|r| {
                Ok(ChokepointAisStatusRow {
                    chokepoint_id: r.try_get("chokepoint_id")?,
                    computed_at: r.try_get("computed_at")?,
                    window_hours: r.try_get("window_hours")?,
                    n_recent: r.try_get("n_recent")?,
                    baseline_windows: r.try_get("baseline_windows")?,
                    baseline_median: r.try_get("baseline_median")?,
                    baseline_min: r.try_get("baseline_min")?,
                    baseline_max: r.try_get("baseline_max")?,
                    share_as_low: r.try_get("share_as_low")?,
                    ratio: r.try_get("ratio")?,
                    coverage: r.try_get("coverage")?,
                    state: r.try_get("state")?,
                    reason: r.try_get("reason")?,
                    feed_last_message_at: r.try_get("feed_last_message_at")?,
                    feed_down_since: r.try_get("feed_down_since")?,
                })
            })
            .collect::<Result<_, sqlx::Error>>()
            .map_err(Into::into)
    }

    /// Todas las posiciones en `(since, until]` de los buques de `categories` (por sus datos
    /// estáticos vigentes a `until`) que tuvieron al menos una posición dentro de alguna caja
    /// `[sur, oeste, norte, este]` de `boxes` en esa ventana (flota oscura, #1120). Orden: MMSI y
    /// hora.
    pub async fn ais_box_tracks(
        &self,
        boxes: &[[f64; 4]],
        categories: &[String],
        since: DateTime<Utc>,
        until: DateTime<Utc>,
    ) -> Result<Vec<AisBoxFixRow>, StorageError> {
        let col = |k: usize| boxes.iter().map(|b| b[k]).collect::<Vec<f64>>();
        let rows = sqlx::query(
            "WITH inbox AS (
                 SELECT DISTINCT p.mmsi
                 FROM ais_positions p,
                      unnest($1::float8[], $2::float8[], $3::float8[], $4::float8[]) AS b(s, w, n, e)
                 WHERE p.available_at > $5 AND p.available_at <= $6
                   AND p.lat BETWEEN b.s AND b.n AND p.lon BETWEEN b.w AND b.e
             ), st AS (
                 SELECT DISTINCT ON (v.mmsi) v.mmsi, v.category, v.name, v.imo
                 FROM ais_vessel_statics v JOIN inbox USING (mmsi)
                 WHERE v.available_at <= $6
                 ORDER BY v.mmsi, v.available_at DESC
             )
             SELECT p.mmsi, p.lat, p.lon, p.available_at, st.category, st.name, st.imo
             FROM ais_positions p JOIN st USING (mmsi)
             WHERE p.available_at > $5 AND p.available_at <= $6 AND st.category = ANY($7)
             ORDER BY p.mmsi, p.available_at",
        )
        .bind(col(0))
        .bind(col(1))
        .bind(col(2))
        .bind(col(3))
        .bind(since)
        .bind(until)
        .bind(categories)
        .fetch_all(self.pool())
        .await?;
        rows.iter()
            .map(|r| {
                Ok(AisBoxFixRow {
                    mmsi: r.try_get("mmsi")?,
                    lat: r.try_get("lat")?,
                    lon: r.try_get("lon")?,
                    available_at: r.try_get("available_at")?,
                    category: r.try_get("category")?,
                    name: r.try_get("name")?,
                    imo: r.try_get("imo")?,
                })
            })
            .collect::<Result<_, sqlx::Error>>()
            .map_err(Into::into)
    }

    /// Las horas (su inicio, UTC) de `(since, until]` con alguna posición de cualquier buque dentro
    /// de la caja `[sur, oeste, norte, este]`: si la fuente veía la caja (#1120).
    pub async fn ais_box_hours(
        &self,
        bounds: [f64; 4],
        since: DateTime<Utc>,
        until: DateTime<Utc>,
    ) -> Result<Vec<DateTime<Utc>>, StorageError> {
        let [s, w, n, e] = bounds;
        let rows: Vec<(DateTime<Utc>,)> = sqlx::query_as(
            "SELECT DISTINCT date_trunc('hour', available_at, 'UTC') AS h
             FROM ais_positions
             WHERE available_at > $1 AND available_at <= $2
               AND lat BETWEEN $3 AND $4 AND lon BETWEEN $5 AND $6
             ORDER BY h",
        )
        .bind(since)
        .bind(until)
        .bind(s)
        .bind(n)
        .bind(w)
        .bind(e)
        .fetch_all(self.pool())
        .await?;
        Ok(rows.into_iter().map(|(h,)| h).collect())
    }
}

/// Una posición de un buque que pasó por una caja de transbordo, con sus datos estáticos (#1120).
#[derive(Debug, Clone, PartialEq)]
pub struct AisBoxFixRow {
    pub mmsi: String,
    pub lat: f64,
    pub lon: f64,
    pub available_at: DateTime<Utc>,
    pub category: String,
    pub name: Option<String>,
    pub imo: Option<i32>,
}
