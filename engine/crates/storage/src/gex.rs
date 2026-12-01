//! Lectura de la foto de GEX más nueva (`gex_snapshots`, `gex_snapshot.v1`, migración 0067,
//! #1086). La escribe Python (`cfds_intel.gex snapshot`, ADR 0026). El motor solo lee, sin mirar
//! el futuro: la foto más nueva con `retrieved_at` en `(since, until]`.

use chrono::{DateTime, Utc};
use rust_decimal::Decimal;
use serde_json::Value;
use sqlx::Row;

use crate::{PgStore, StorageError};

/// Una foto de GEX. `strikes`, `top_levels` y `basis` son los arreglos JSON del contrato.
#[derive(Debug, Clone, PartialEq)]
pub struct GexRow {
    pub source: String,
    pub underlying: String,
    pub retrieved_at: DateTime<Utc>,
    pub spot: Decimal,
    pub spot_at: DateTime<Utc>,
    pub contracts_used: i32,
    pub gamma_source: String,
    pub total_gex: Decimal,
    pub regime: String,
    pub zero_gamma: Option<Decimal>,
    pub call_wall: Option<Decimal>,
    pub put_wall: Option<Decimal>,
    pub strikes: Value,
    pub top_levels: Value,
    pub basis: Value,
}

impl PgStore {
    /// La foto más nueva de `underlying` con `retrieved_at` en `(since, until]`.
    pub async fn gex_latest(
        &self,
        underlying: &str,
        since: DateTime<Utc>,
        until: DateTime<Utc>,
    ) -> Result<Option<GexRow>, StorageError> {
        let row = sqlx::query(
            "SELECT source, underlying, retrieved_at, spot, spot_at, contracts_used, gamma_source,
                    total_gex, regime, zero_gamma, call_wall, put_wall, strikes, top_levels, basis
             FROM gex_snapshots
             WHERE underlying = $1 AND retrieved_at > $2 AND retrieved_at <= $3
             ORDER BY retrieved_at DESC, source
             LIMIT 1",
        )
        .bind(underlying)
        .bind(since)
        .bind(until)
        .fetch_optional(self.pool())
        .await?;
        let Some(r) = row else { return Ok(None) };
        Ok(Some(GexRow {
            source: r.try_get("source")?,
            underlying: r.try_get("underlying")?,
            retrieved_at: r.try_get("retrieved_at")?,
            spot: r.try_get("spot")?,
            spot_at: r.try_get("spot_at")?,
            contracts_used: r.try_get("contracts_used")?,
            gamma_source: r.try_get("gamma_source")?,
            total_gex: r.try_get("total_gex")?,
            regime: r.try_get("regime")?,
            zero_gamma: r.try_get("zero_gamma")?,
            call_wall: r.try_get("call_wall")?,
            put_wall: r.try_get("put_wall")?,
            strikes: r.try_get("strikes")?,
            top_levels: r.try_get("top_levels")?,
            basis: r.try_get("basis")?,
        }))
    }
}
