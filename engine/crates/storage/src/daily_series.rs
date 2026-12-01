//! Series diarias para la correlación móvil (#1039): cierres diarios de futuros
//! (`futures_bars_1d`), del VIX (`vix_daily`) y rendimientos del Tesoro (`treasury_yields`). Las
//! escribe Python; el motor solo las lee. Cada fila trae cuándo estuvo disponible, para no mirar
//! el futuro.

use chrono::{DateTime, NaiveDate, TimeDelta, Utc};
use rust_decimal::Decimal;

use crate::{PgStore, StorageError};

/// `(día, disponible desde, valor)`.
pub type DailyPoint = (NaiveDate, DateTime<Utc>, Decimal);

impl PgStore {
    /// Cierres diarios de futuros de `instrument` desde el día `from`. La vela diaria de la fuente
    /// empieza a las 00:00 UTC de su día; se toma como disponible al terminar ese día (`+1 día`).
    pub async fn futures_daily_closes(
        &self,
        instrument: &str,
        from: NaiveDate,
    ) -> Result<Vec<DailyPoint>, StorageError> {
        let start = from.and_hms_opt(0, 0, 0).unwrap_or_default().and_utc();
        let rows: Vec<(DateTime<Utc>, Decimal)> = sqlx::query_as(
            "SELECT start_at, close FROM futures_bars_1d
             WHERE instrument_id = $1 AND start_at >= $2
             ORDER BY start_at",
        )
        .bind(instrument)
        .bind(start)
        .fetch_all(self.pool())
        .await?;
        Ok(rows
            .into_iter()
            .map(|(s, c)| (s.date_naive(), s + TimeDelta::days(1), c))
            .collect())
    }

    /// Cierres del VIX por día de referencia desde `from`, con su hora de publicación. Una
    /// corrección de Cboe es otra fila (cuenta la más nueva ya publicada).
    pub async fn vix_daily_points(&self, from: NaiveDate) -> Result<Vec<DailyPoint>, StorageError> {
        Ok(sqlx::query_as(
            "SELECT ref_date, published_at, close FROM vix_daily
             WHERE ref_date >= $1 ORDER BY ref_date, published_at",
        )
        .bind(from)
        .fetch_all(self.pool())
        .await?)
    }

    /// Rendimientos del Tesoro (en %) de un plazo por día de referencia desde `from`, con su hora
    /// de publicación.
    pub async fn treasury_yield_points(
        &self,
        tenor: &str,
        from: NaiveDate,
    ) -> Result<Vec<DailyPoint>, StorageError> {
        Ok(sqlx::query_as(
            "SELECT ref_date, published_at, yield_pct FROM treasury_yields
             WHERE tenor = $1 AND ref_date >= $2 ORDER BY ref_date, published_at",
        )
        .bind(tenor)
        .bind(from)
        .fetch_all(self.pool())
        .await?)
    }
}
