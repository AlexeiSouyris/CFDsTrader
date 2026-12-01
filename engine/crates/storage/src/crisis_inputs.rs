//! Lecturas de los exámenes de crisis de la Academia (#1040): velas diarias de los futuros
//! (`futures_bars_1d`), cierres del VIX y rendimientos del Tesoro con su hora de publicación, y el
//! primer dato guardado de cada fuente. Solo lectura.

use chrono::{DateTime, NaiveDate, Utc};
use rust_decimal::Decimal;

use crate::{PgStore, StorageError};

/// Una vela diaria de un futuro: inicio del día UTC y OHLC.
pub type DailyBarRow = (DateTime<Utc>, Decimal, Decimal, Decimal, Decimal);

/// Un valor diario publicado: fecha de referencia, hora de publicación y valor.
pub type PublishedValue = (NaiveDate, DateTime<Utc>, Decimal);

/// Fuentes con hora de publicación cuyo primer dato se puede pedir a [`PgStore::first_published`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PublishedSource {
    OfficialReleases,
    Vix,
    Treasury10y,
    News,
    Gdelt,
    Chokepoints,
    Eia,
}

impl PgStore {
    /// Inicio de la primera y de la última vela diaria de `source` para `instrument`.
    pub async fn futures_daily_range(
        &self,
        source: &str,
        instrument: &str,
    ) -> Result<Option<(DateTime<Utc>, DateTime<Utc>)>, StorageError> {
        let row: (Option<DateTime<Utc>>, Option<DateTime<Utc>>) = sqlx::query_as(
            "SELECT min(start_at), max(start_at) FROM futures_bars_1d
             WHERE source = $1 AND instrument_id = $2",
        )
        .bind(source)
        .bind(instrument)
        .fetch_one(self.pool())
        .await?;
        Ok(row.0.zip(row.1))
    }

    /// Velas diarias con inicio en `[from, to)`, en orden. Si un día tiene dos filas (cambio de
    /// contrato de un continuo), queda la de mayor volumen.
    pub async fn futures_daily_bars(
        &self,
        source: &str,
        instrument: &str,
        from: DateTime<Utc>,
        to: DateTime<Utc>,
    ) -> Result<Vec<DailyBarRow>, StorageError> {
        Ok(sqlx::query_as(
            "SELECT DISTINCT ON (start_at) start_at, open, high, low, close
             FROM futures_bars_1d
             WHERE source = $1 AND instrument_id = $2 AND start_at >= $3 AND start_at < $4
             ORDER BY start_at, volume DESC",
        )
        .bind(source)
        .bind(instrument)
        .bind(from)
        .bind(to)
        .fetch_all(self.pool())
        .await?)
    }

    /// Cierres del VIX publicados en `[from, to]`, en orden de publicación.
    pub async fn vix_published(
        &self,
        from: DateTime<Utc>,
        to: DateTime<Utc>,
    ) -> Result<Vec<PublishedValue>, StorageError> {
        Ok(sqlx::query_as(
            "SELECT ref_date, published_at, close FROM vix_daily
             WHERE published_at >= $1 AND published_at <= $2 ORDER BY published_at, ref_date",
        )
        .bind(from)
        .bind(to)
        .fetch_all(self.pool())
        .await?)
    }

    /// Rendimientos del Tesoro de `tenor` (por ejemplo `10Y`) publicados en `[from, to]`.
    pub async fn treasury_published(
        &self,
        tenor: &str,
        from: DateTime<Utc>,
        to: DateTime<Utc>,
    ) -> Result<Vec<PublishedValue>, StorageError> {
        Ok(sqlx::query_as(
            "SELECT ref_date, published_at, yield_pct FROM treasury_yields
             WHERE tenor = $1 AND published_at >= $2 AND published_at <= $3
             ORDER BY published_at, ref_date",
        )
        .bind(tenor)
        .bind(from)
        .bind(to)
        .fetch_all(self.pool())
        .await?)
    }

    /// Hora de publicación del primer dato guardado de una fuente; `None` sin datos.
    pub async fn first_published(
        &self,
        source: PublishedSource,
    ) -> Result<Option<DateTime<Utc>>, StorageError> {
        let q = match source {
            PublishedSource::OfficialReleases => "SELECT min(published_at) FROM official_releases",
            PublishedSource::Vix => "SELECT min(published_at) FROM vix_daily",
            PublishedSource::Treasury10y => {
                "SELECT min(published_at) FROM treasury_yields WHERE tenor = '10Y'"
            }
            PublishedSource::News => "SELECT min(published_at) FROM news_items",
            PublishedSource::Gdelt => "SELECT min(available_at) FROM gdelt_events",
            PublishedSource::Chokepoints => "SELECT min(available_at) FROM chokepoint_transit_days",
            PublishedSource::Eia => "SELECT min(released_at) FROM eia_weekly_values",
        };
        Ok(sqlx::query_scalar(q).fetch_one(self.pool()).await?)
    }
}
