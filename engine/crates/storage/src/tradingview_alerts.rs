//! `tradingview_alerts` (`tradingview_alert.v1`, migración 0059, #944): las alertas de
//! TradingView que recibió el webhook del gateway. **Solo informativas**: nada del motor las lee
//! para decidir (ni el runner ni el broker simulado ni el riesgo).
//!
//! - [`PgStore::insert_tradingview_alert`]: una alerta en una transacción que se declara de
//!   escritura (el gateway abre la sesión en solo lectura) y toca solo esta tabla.
//! - [`PgStore::latest_tradingview_alerts`]: las últimas `limit`, la más nueva primero.
//!
//! Solo agregar: un trigger impide modificar o borrar.

use chrono::{DateTime, SecondsFormat, Utc};
use rust_decimal::Decimal;
use serde::Serialize;

use crate::{PgStore, StorageError};

/// Una alerta ya validada, antes de guardarla.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NewTradingViewAlert {
    /// Cuándo la recibió el gateway (UTC).
    pub received_at: DateTime<Utc>,
    pub ticker: Option<String>,
    pub exchange: Option<String>,
    pub interval: Option<String>,
    pub price: Option<Decimal>,
    /// La hora que manda TradingView (`{{timenow}}`), si la manda.
    pub alert_time: Option<DateTime<Utc>>,
    pub message: String,
}

/// `tradingview_alert.v1`: una alerta guardada.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct TradingViewAlert {
    pub seq: i64,
    #[serde(serialize_with = "utc")]
    pub received_at: DateTime<Utc>,
    pub ticker: Option<String>,
    pub exchange: Option<String>,
    pub interval: Option<String>,
    #[serde(serialize_with = "decimal")]
    pub price: Option<Decimal>,
    #[serde(serialize_with = "utc_opt")]
    pub alert_time: Option<DateTime<Utc>>,
    pub message: String,
}

fn utc<S: serde::Serializer>(t: &DateTime<Utc>, s: S) -> Result<S::Ok, S::Error> {
    s.serialize_str(&t.to_rfc3339_opts(SecondsFormat::AutoSi, true))
}

fn utc_opt<S: serde::Serializer>(t: &Option<DateTime<Utc>>, s: S) -> Result<S::Ok, S::Error> {
    match t {
        Some(t) => utc(t, s),
        None => s.serialize_none(),
    }
}

fn decimal<S: serde::Serializer>(d: &Option<Decimal>, s: S) -> Result<S::Ok, S::Error> {
    match d {
        Some(d) => s.serialize_str(&d.normalize().to_string()),
        None => s.serialize_none(),
    }
}

type Row = (
    i64,
    DateTime<Utc>,
    Option<String>,
    Option<String>,
    Option<String>,
    Option<Decimal>,
    Option<DateTime<Utc>>,
    String,
);

fn from_row(r: Row) -> TradingViewAlert {
    let (seq, received_at, ticker, exchange, interval, price, alert_time, message) = r;
    TradingViewAlert {
        seq,
        received_at,
        ticker,
        exchange,
        interval,
        price,
        alert_time,
        message,
    }
}

impl PgStore {
    /// Guarda una alerta y la devuelve con su `seq`.
    pub async fn insert_tradingview_alert(
        &self,
        a: &NewTradingViewAlert,
    ) -> Result<TradingViewAlert, StorageError> {
        let mut tx = self.pool().begin().await?;
        // La sesión del gateway es de solo lectura: esta transacción se declara de escritura y
        // toca solo `tradingview_alerts`.
        sqlx::query("SET TRANSACTION READ WRITE")
            .execute(&mut *tx)
            .await?;
        let row: Row = sqlx::query_as(
            "INSERT INTO tradingview_alerts
               (received_at, ticker, exchange, interval, price, alert_time, message)
             VALUES ($1, $2, $3, $4, $5, $6, $7)
             RETURNING seq, received_at, ticker, exchange, interval, price, alert_time, message",
        )
        .bind(a.received_at)
        .bind(&a.ticker)
        .bind(&a.exchange)
        .bind(&a.interval)
        .bind(a.price)
        .bind(a.alert_time)
        .bind(&a.message)
        .fetch_one(&mut *tx)
        .await?;
        tx.commit().await?;
        Ok(from_row(row))
    }

    /// Las últimas `limit` alertas, la más nueva primero (a igual hora, la última guardada).
    pub async fn latest_tradingview_alerts(
        &self,
        limit: u32,
    ) -> Result<Vec<TradingViewAlert>, StorageError> {
        let rows: Vec<Row> = sqlx::query_as(
            "SELECT seq, received_at, ticker, exchange, interval, price, alert_time, message
             FROM tradingview_alerts ORDER BY received_at DESC, seq DESC LIMIT $1",
        )
        .bind(i64::from(limit))
        .fetch_all(self.pool())
        .await?;
        Ok(rows.into_iter().map(from_row).collect())
    }

    /// Las alertas recibidas en `[from, to]` y hasta `received_until`, en orden de llegada
    /// (#1034, la línea de tiempo del gráfico). Como mucho `limit`, las más viejas primero.
    pub async fn tradingview_alerts_between(
        &self,
        from: DateTime<Utc>,
        to: DateTime<Utc>,
        received_until: DateTime<Utc>,
        limit: u32,
    ) -> Result<Vec<TradingViewAlert>, StorageError> {
        let rows: Vec<Row> = sqlx::query_as(
            "SELECT seq, received_at, ticker, exchange, interval, price, alert_time, message
             FROM tradingview_alerts
             WHERE received_at >= $1 AND received_at <= $2 AND received_at <= $3
             ORDER BY received_at, seq LIMIT $4",
        )
        .bind(from)
        .bind(to)
        .bind(received_until)
        .bind(i64::from(limit))
        .fetch_all(self.pool())
        .await?;
        Ok(rows.into_iter().map(from_row).collect())
    }
}
