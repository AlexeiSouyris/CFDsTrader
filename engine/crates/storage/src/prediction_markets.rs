//! Lectura de las fotos de mercados de predicción (`prediction_market_quotes`,
//! `prediction_market_quote.v1`, migración 0071, ADR 0028, #1130). Las escribe Python
//! (`cfds_intel.prediction_markets`); el motor solo lee, sin mirar el futuro: la foto más nueva de
//! una plataforma y etiqueta con `retrieved_at` en `(since, until]`.

use chrono::{DateTime, Utc};
use rust_decimal::Decimal;
use sqlx::Row;

use crate::{PgStore, StorageError};

/// Un mercado binario de una foto.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PredictionQuoteRow {
    pub venue: String,
    pub market_id: String,
    pub event_id: String,
    pub event_title: String,
    pub question: String,
    pub label: Option<String>,
    pub tag: String,
    pub strike_type: Option<String>,
    pub floor_strike: Option<Decimal>,
    pub cap_strike: Option<Decimal>,
    pub close_time: Option<DateTime<Utc>>,
    pub yes_bid: Option<Decimal>,
    pub yes_ask: Option<Decimal>,
    pub last_price: Option<Decimal>,
    pub volume: Option<Decimal>,
    pub retrieved_at: DateTime<Utc>,
}

impl PgStore {
    /// Todos los mercados de la foto más nueva de `venue`/`tag` con `retrieved_at` en
    /// `(since, until]`. Vacío si no hay foto en esa ventana.
    pub async fn prediction_latest_snapshot(
        &self,
        venue: &str,
        tag: &str,
        since: DateTime<Utc>,
        until: DateTime<Utc>,
    ) -> Result<Vec<PredictionQuoteRow>, StorageError> {
        let rows = sqlx::query(
            "SELECT venue, market_id, event_id, event_title, question, label, tag, strike_type,
                    floor_strike, cap_strike, close_time, yes_bid, yes_ask, last_price, volume,
                    retrieved_at
             FROM prediction_market_quotes
             WHERE venue = $1 AND tag = $2 AND retrieved_at = (
                 SELECT max(retrieved_at) FROM prediction_market_quotes
                 WHERE venue = $1 AND tag = $2 AND retrieved_at > $3 AND retrieved_at <= $4
             )
             ORDER BY event_id, floor_strike NULLS LAST, market_id",
        )
        .bind(venue)
        .bind(tag)
        .bind(since)
        .bind(until)
        .fetch_all(self.pool())
        .await?;
        rows.into_iter()
            .map(|r| {
                Ok(PredictionQuoteRow {
                    venue: r.try_get("venue")?,
                    market_id: r.try_get("market_id")?,
                    event_id: r.try_get("event_id")?,
                    event_title: r.try_get("event_title")?,
                    question: r.try_get("question")?,
                    label: r.try_get("label")?,
                    tag: r.try_get("tag")?,
                    strike_type: r.try_get("strike_type")?,
                    floor_strike: r.try_get("floor_strike")?,
                    cap_strike: r.try_get("cap_strike")?,
                    close_time: r.try_get("close_time")?,
                    yes_bid: r.try_get("yes_bid")?,
                    yes_ask: r.try_get("yes_ask")?,
                    last_price: r.try_get("last_price")?,
                    volume: r.try_get("volume")?,
                    retrieved_at: r.try_get("retrieved_at")?,
                })
            })
            .collect::<Result<_, sqlx::Error>>()
            .map_err(StorageError::from)
    }
}
