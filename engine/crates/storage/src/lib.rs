//! Almacenamiento (Issue #6): histórico en PostgreSQL y velas cerradas en Redis Streams.
//!
//! - [`PgStore`]: escritura **idempotente** (recargar el mismo período no duplica nada) y que
//!   **no pisa datos**: si llega una vela con la misma clave pero otros precios, es un error.
//! - [`CandlePublisher`]: publica cada vela **cerrada** en `candles.v1.<instrumento>.<timeframe>`,
//!   con el JSON del contrato `candle.v1`.
//! - [`NewsInterpretationConsumer`]: lee las interpretaciones de noticias que publica Python en
//!   `news_interpretations.v1`, sin perder ni repetir entradas entre reinicios (#197).
//! - Calendario económico (`economic_event.v1`, #243): [`PgStore::economic_events`] y
//!   [`PgStore::economic_event_sightings`], solo lectura (lo escribe Python).
//! - Noticias para la UI (`news_item.v1` y sus interpretaciones, #600): [`PgStore::news_page`] y
//!   [`PgStore::news_interpretations_of`], solo lectura (lo escribe Python).
//! - Mapa de liquidez (`liquidity_level.v1`, #231): [`PgStore::insert_liquidity_levels`] y
//!   [`PgStore::liquidity_levels`], de solo agregar y sin repintado.
//! - Estadísticas de liquidez (#231): eventos de FVG, gaps de apertura, desequilibrio y
//!   agregados por corrida ([`PgStore::insert_fvg_events`] y siguientes), de solo agregar.
//!
//! - Línea de tiempo del gráfico (#1034): pronósticos, datos reales, publicaciones de la EIA y
//!   lotes de GDELT ([`PgStore::calendar_estimates_between`] y siguientes), solo lectura.
//!
//! Las migraciones viven en `infra/migrations/` y se aplican con [`PgStore::migrate`].

mod ais;
mod chart_events;
mod chokepoints;
mod composite_alerts;
mod crisis_inputs;
mod daily_briefs;
mod daily_series;
mod degree_days;
mod economic_events;
mod eia_values;
mod emotional_states;
mod event_inputs;
mod futures_bars;
mod futures_candles;
mod gex;
mod ibkr_bars;
mod lab_stream;
mod liquidity_levels;
mod liquidity_stats;
mod market_context;
mod news_items;
mod news_stream;
mod official_releases;
mod ops_events;
mod paper_checkpoints;
mod paper_kill_switch;
mod paper_orders;
mod paper_pending;
mod pg;
mod prediction_markets;
mod stream;
mod tankers;
pub mod test_db;
mod tradingview_alerts;
mod vessels;
mod whatif_reports;

pub use ais::{AisBoxFixRow, AisStaticRow, AisTrackRow, AisVesselRow, ChokepointAisStatusRow};
pub use chart_events::{EiaReleaseRow, GdeltBatchCount};
pub use chokepoints::{ConflictCountRow, HourlyValueRow, PresenceCellRow, TransitDayRow};
pub use composite_alerts::CompositeAlertEventRow;
pub use crisis_inputs::{DailyBarRow, PublishedSource, PublishedValue};
pub use degree_days::DegreeDayRow;
pub use eia_values::EiaValueRow;
pub use futures_candles::{CandleFeed, IbkrFeed};
pub use gex::GexRow;
pub use ibkr_bars::{IbkrBarCorrection, IbkrBarRow, IbkrSeries, IbkrSeriesKey};
pub use lab_stream::{LabStream, lab_stream_key};
pub use liquidity_levels::LevelsReport;
pub use liquidity_stats::{StatsReport, StatsRunReport};
pub use news_items::NewsItemRow;
pub use news_stream::{
    Delivery, NEWS_INTERPRETATIONS_STREAM, NewsBatch, NewsInterpretationConsumer, Rejected, StartAt,
};
pub use official_releases::OfficialReleaseRow;
pub use ops_events::OpsEventRecord;
pub use paper_checkpoints::CheckpointRow;
pub use paper_kill_switch::KillSwitchRow;
pub use pg::{AllowanceRecord, InsertReport, NULL_FILL_REASON, PgStore, migrator};
pub use prediction_markets::PredictionQuoteRow;
pub use stream::{CandlePublisher, Published, stream_id, stream_key};
pub use tankers::TankerRow;
pub use tradingview_alerts::{NewTradingViewAlert, TradingViewAlert};
pub use vessels::VesselRow;

use chrono::{DateTime, Utc};

#[derive(Debug, thiserror::Error)]
pub enum StorageError {
    #[error("PostgreSQL: {0}")]
    Db(#[from] sqlx::Error),
    #[error("migraciones: {0}")]
    Migrate(#[from] sqlx::migrate::MigrateError),
    #[error("Redis: {0}")]
    Redis(#[from] redis::RedisError),
    #[error("JSON: {0}")]
    Json(#[from] serde_json::Error),
    #[error(
        "ya existe la observación {feed}/{series} de {instrument} para {observed_for} \
         publicada {published_at} con otro valor: no se pisa (revisar la fuente)"
    )]
    SentimentConflict {
        feed: String,
        series: String,
        instrument: String,
        observed_for: chrono::DateTime<chrono::Utc>,
        published_at: chrono::DateTime<chrono::Utc>,
    },
    #[error(
        "ya existe la vela diaria {instrument} {day} con otros valores: no se pisa (revisar la fuente)"
    )]
    DailyConflict {
        instrument: String,
        day: chrono::NaiveDate,
    },
    #[error(
        "el indicador diario de {instrument} {day} ya está guardado con otro valor: sería repintado (revisar el cálculo o las velas)"
    )]
    DailyIndicatorConflict {
        instrument: String,
        day: chrono::NaiveDate,
    },
    #[error(
        "los estados emocionales de {instrument} {basis} de {as_of} ya están guardados con otros valores: sería repintado (revisar el cálculo o las velas)"
    )]
    EmotionalStateConflict {
        instrument: String,
        basis: String,
        as_of: DateTime<Utc>,
    },
    #[error(
        "ya existe {instrument} {timeframe} {start} con otros valores: no se pisa (revisar la fuente)"
    )]
    Conflict {
        instrument: String,
        timeframe: String,
        start: DateTime<Utc>,
    },
    #[error(
        "el nivel de liquidez {kind} de {instrument} que existe desde {exists_from} ya está guardado con otro estado: sería repintado (revisar el cálculo o las velas)"
    )]
    LiquidityLevelConflict {
        instrument: String,
        kind: String,
        exists_from: DateTime<Utc>,
    },
    #[error(
        "{what} de {instrument} ({at}) ya está guardado con otros valores o eventos: sería repintado (revisar el cálculo, la config o las velas)"
    )]
    LiquidityStatsConflict {
        what: String,
        instrument: String,
        at: DateTime<Utc>,
    },
    #[error(
        "la orden {order_id} del broker simulado ya está guardada con otro contenido o informe: no se pisa (sería repintado)"
    )]
    PaperOrderConflict { order_id: String },
    #[error("fila inválida en la base: {0}")]
    CorruptRow(String),
    #[error("la vela de {start} todavía no cerró a las {now}: no se publica")]
    NotClosed {
        start: DateTime<Utc>,
        now: DateTime<Utc>,
    },
    #[error("la vela de {start} llega después de una más nueva ya publicada en {stream}")]
    OutOfOrder {
        stream: String,
        start: DateTime<Utc>,
    },
}
