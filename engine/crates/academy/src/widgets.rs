//! Cálculos de los interactivos de las lecciones (#925). Son ejemplos para aprender: no abren
//! nada, no guardan nada y no tocan el riesgo, el paper ni las órdenes. La UI muestra lo que
//! sale de acá y no hace la cuenta (CLAUDE.md §1).
//!
//! - [`position_pnl`]: lección 1.2, `academy_position_pnl.v1`.
//! - [`candle_spread`]: lección 2.1, `academy_candle_spread.v1`: una vela real de 15 minutos
//!   sorteada con una semilla **solo dentro del período de investigación** (la misma guardia que
//!   el replay), con el spread típico del catálogo al lado.
//! - [`news_fill`]: lección 2.3, `academy_news_fill.v1`: las velas de 15 minutos alrededor de una
//!   publicación oficial (FOMC, CPI o empleo) del período de investigación, y para cada vela `t`
//!   lo que pasa si la orden se decide al cierre de `t`: se ejecuta en la apertura de `t+1`, con
//!   medio spread y slippage (`fill_price` del backtest).

use std::future::Future;

use cfds_backtest::research::program4::SplitMix64;
use cfds_backtest::{Execution, fill_price, research_period};
use cfds_core::{Candle, InstrumentId, Timeframe, decimal_str};
use cfds_market_data::{Period, SplitConfig, plan};
use cfds_strategy::Side;
use chrono::{DateTime, TimeDelta, Utc};
use rust_decimal::{Decimal, RoundingStrategy};
use serde::{Deserialize, Serialize};

use crate::grade::ReplayCosts;
use crate::replay::{BarStore, OrderSide};

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum WidgetError {
    #[error("pedido inválido: {0}")]
    Invalid(&'static str),
    #[error("no hay velas de {0} en el período de investigación")]
    NoData(String),
    #[error("ningún día sorteado tuvo velas ({0} intentos)")]
    NoCandle(usize),
    #[error("no hay publicaciones oficiales en el período de investigación de {0}")]
    NoRelease(String),
    #[error("no se pudieron leer las velas o las publicaciones: {0}")]
    Store(String),
}

/// `academy_position_pnl.v1#/$defs/request`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PositionPnlRequest {
    pub side: OrderSide,
    #[serde(with = "decimal_str")]
    pub size: Decimal,
    #[serde(with = "decimal_str")]
    pub entry: Decimal,
    #[serde(with = "decimal_str")]
    pub exit: Decimal,
}

/// `academy_position_pnl.v1`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PositionPnl {
    pub side: OrderSide,
    #[serde(with = "decimal_str")]
    pub size: Decimal,
    #[serde(with = "decimal_str")]
    pub entry: Decimal,
    #[serde(with = "decimal_str")]
    pub exit: Decimal,
    /// Puntos a favor de la posición (negativo: en contra).
    #[serde(with = "decimal_str::signed")]
    pub points: Decimal,
    /// `points × size`, antes de costos.
    #[serde(with = "decimal_str::signed")]
    pub result: Decimal,
}

/// Lección 1.2: el resultado de una posición de ejemplo cerrada a `exit`, antes de costos.
/// Largo = (salida − entrada) × tamaño; corto = (entrada − salida) × tamaño.
pub fn position_pnl(req: &PositionPnlRequest) -> Result<PositionPnl, WidgetError> {
    if req.size <= Decimal::ZERO {
        return Err(WidgetError::Invalid("size tiene que ser mayor que cero"));
    }
    if req.entry <= Decimal::ZERO {
        return Err(WidgetError::Invalid("entry tiene que ser mayor que cero"));
    }
    if req.exit < Decimal::ZERO {
        return Err(WidgetError::Invalid("exit no puede ser negativo"));
    }
    let points = match req.side {
        OrderSide::Long => req.exit - req.entry,
        OrderSide::Short => req.entry - req.exit,
    };
    let result = points
        .checked_mul(req.size)
        .ok_or(WidgetError::Invalid("el resultado no entra en un decimal"))?;
    Ok(PositionPnl {
        side: req.side,
        size: req.size,
        entry: req.entry,
        exit: req.exit,
        points: points.normalize(),
        result: result.normalize(),
    })
}

/// `academy_candle_spread.v1#/$defs/request`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CandleSpreadRequest {
    /// Sin instrumento, el primero del replay de la Academia.
    #[serde(default)]
    pub instrument_id: Option<InstrumentId>,
    /// Semilla del sorteo (u64 como texto); sin semilla, la pone el gateway.
    #[serde(default)]
    pub seed: Option<String>,
    /// Distancia del stop en puntos, para medir el spread en R.
    #[serde(default, with = "decimal_str::option")]
    pub stop_points: Option<Decimal>,
}

/// La vela sorteada (OHLC del futuro, en UTC).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SpreadCandle {
    pub start: DateTime<Utc>,
    #[serde(with = "decimal_str")]
    pub open: Decimal,
    #[serde(with = "decimal_str")]
    pub high: Decimal,
    #[serde(with = "decimal_str")]
    pub low: Decimal,
    #[serde(with = "decimal_str")]
    pub close: Decimal,
}

/// `academy_candle_spread.v1`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CandleSpread {
    pub instrument_id: InstrumentId,
    /// Los instrumentos que se pueden pedir (los del replay de la Academia).
    pub instruments: Vec<InstrumentId>,
    pub seed: String,
    pub timeframe: Timeframe,
    pub candle: SpreadCandle,
    /// Spread típico del catálogo, en puntos.
    #[serde(with = "decimal_str")]
    pub spread_points: Decimal,
    /// Máximo − mínimo de la vela.
    #[serde(with = "decimal_str")]
    pub range_points: Decimal,
    /// spread ÷ rango × 100, a 2 decimales; `None` si la vela no se movió.
    #[serde(with = "decimal_str::option")]
    pub spread_pct_of_range: Option<Decimal>,
    #[serde(with = "decimal_str::option")]
    pub stop_points: Option<Decimal>,
    /// spread ÷ stop, a 2 decimales (cuánto del riesgo es costo); `None` sin stop.
    #[serde(with = "decimal_str::option")]
    pub spread_r: Option<Decimal>,
}

const TWO_DP: RoundingStrategy = RoundingStrategy::MidpointAwayFromZero;

/// Lección 2.1: sortea con `seed` un día del período de investigación de `instrument_id` y una
/// vela cerrada de 15 minutos de ese día, y le pone al lado el spread típico `spread_points` del
/// catálogo. Nunca toca el fuera de muestra (`config/data_split.toml`). Hasta `max_draws` días.
pub async fn candle_spread<S: BarStore>(
    store: &S,
    split: &SplitConfig,
    instruments: &[InstrumentId],
    spread_points: Decimal,
    req: &CandleSpreadRequest,
    seed: u64,
    max_draws: usize,
) -> Result<CandleSpread, WidgetError> {
    if spread_points <= Decimal::ZERO {
        return Err(WidgetError::Invalid(
            "el spread del catálogo tiene que ser mayor que cero",
        ));
    }
    if req.stop_points.is_some_and(|s| s <= Decimal::ZERO) {
        return Err(WidgetError::Invalid(
            "stop_points tiene que ser mayor que cero",
        ));
    }
    let Some(id) = req.instrument_id.as_ref().or(instruments.first()) else {
        return Err(WidgetError::Invalid(
            "no hay instrumentos en el replay de la Academia",
        ));
    };
    if !instruments.contains(id) {
        return Err(WidgetError::Invalid(
            "ese instrumento no está en el replay de la Academia",
        ));
    }
    let tf = Timeframe::M15;
    let no_data = || WidgetError::NoData(id.to_string());
    let (first, last) = store
        .range(id, tf)
        .await
        .map_err(WidgetError::Store)?
        .ok_or_else(no_data)?;
    let split_plan = plan(first, last, split).map_err(|_| no_data())?;
    let research_end = split_plan.out_of_sample.start;
    let days = (research_end - first).num_days() - 1;
    if days <= 0 {
        return Err(no_data());
    }
    let mut rng = SplitMix64::new(seed);
    for _ in 0..max_draws {
        let day =
            i64::try_from(rng.below(usize::try_from(days).unwrap_or(usize::MAX))).unwrap_or(0);
        let from = first + TimeDelta::days(day);
        let to = from + TimeDelta::days(1);
        // solo velas que cerraron antes del fuera de muestra
        let bars: Vec<_> = store
            .bars(id, tf, from, to)
            .await
            .map_err(WidgetError::Store)?
            .into_iter()
            .filter(|c| c.start >= from && c.start + tf.duration() <= research_end.min(to))
            .collect();
        if bars.is_empty() {
            continue;
        }
        let c = &bars[rng.below(bars.len())];
        let window = Period {
            start: c.start,
            end: c.start + tf.duration(),
        };
        if research_period(window, &split_plan).is_err() {
            continue;
        }
        let range = c.high - c.low;
        let ratio = |num: Decimal, den: Decimal| {
            (den > Decimal::ZERO)
                .then(|| num.checked_div(den))
                .flatten()
                .map(|v| v.round_dp_with_strategy(2, TWO_DP).normalize())
        };
        return Ok(CandleSpread {
            instrument_id: id.clone(),
            instruments: instruments.to_vec(),
            seed: seed.to_string(),
            timeframe: tf,
            candle: SpreadCandle {
                start: c.start,
                open: c.open,
                high: c.high,
                low: c.low,
                close: c.close,
            },
            spread_points,
            range_points: range,
            spread_pct_of_range: ratio(spread_points * Decimal::ONE_HUNDRED, range),
            stop_points: req.stop_points,
            spread_r: req.stop_points.and_then(|s| ratio(spread_points, s)),
        });
    }
    Err(WidgetError::NoCandle(max_draws))
}

/// Una publicación oficial (`official_release.v1`): qué serie y cuándo estuvo disponible.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct NewsRelease {
    pub series: String,
    pub published_at: DateTime<Utc>,
}

/// Las publicaciones oficiales guardadas. En producción, `official_releases` (el gateway).
pub trait ReleaseStore: Sync {
    /// Las no canceladas con hora en `[from, to]` y publicadas hasta `to`, en orden.
    fn releases(
        &self,
        from: DateTime<Utc>,
        to: DateTime<Utc>,
    ) -> impl Future<Output = Result<Vec<NewsRelease>, String>> + Send;
}

/// `academy_news_fill.v1#/$defs/request`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct NewsFillRequest {
    #[serde(default)]
    pub instrument_id: Option<InstrumentId>,
    #[serde(default)]
    pub seed: Option<String>,
}

/// Qué pasa si la orden se decide al cierre de una vela.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct NewsExecution {
    /// Cierre de `t`: el precio que se ve al decidir.
    #[serde(with = "decimal_str")]
    pub decision_close: Decimal,
    /// Apertura de `t+1`: el precio medio al que se ejecuta.
    #[serde(with = "decimal_str")]
    pub next_open: Decimal,
    /// apertura de `t+1` − cierre de `t` (con signo).
    #[serde(with = "decimal_str::signed")]
    pub moved_points: Decimal,
    /// Precio de una compra: apertura de `t+1` + medio spread + slippage.
    #[serde(with = "decimal_str")]
    pub fill_long: Decimal,
    /// Precio de una venta: apertura de `t+1` − medio spread − slippage.
    #[serde(with = "decimal_str")]
    pub fill_short: Decimal,
}

/// `academy_news_fill.v1`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct NewsFill {
    pub instrument_id: InstrumentId,
    pub instruments: Vec<InstrumentId>,
    pub seed: String,
    pub timeframe: Timeframe,
    pub release: NewsRelease,
    /// La vela en la que salió la publicación.
    pub release_index: usize,
    pub bars: Vec<SpreadCandle>,
    /// Una por vela (mismo orden); la última es `None`: no hay vela siguiente a la vista.
    pub executions: Vec<Option<NewsExecution>>,
    #[serde(with = "decimal_str")]
    pub spread_points: Decimal,
    /// Lo que se paga en contra en cada ejecución: medio spread + slippage.
    #[serde(with = "decimal_str")]
    pub adverse_points: Decimal,
}

/// Velas a la vista antes y después de la de la publicación (15 m: 2 h antes, 3 h después). Es
/// el tamaño de la ventana que se muestra, no un parámetro de trading.
const NEWS_BEFORE: i32 = 8;
const NEWS_AFTER: i32 = 12;

fn spread_candle(c: &Candle) -> SpreadCandle {
    SpreadCandle {
        start: c.start,
        open: c.open,
        high: c.high,
        low: c.low,
        close: c.close,
    }
}

/// Lección 2.3: sortea con `seed` una publicación oficial del período de investigación del
/// instrumento y devuelve las velas de 15 m de alrededor, con la ejecución de cada vela `t` en la
/// apertura de `t+1` (medio spread y slippage de `fill_price`, los costos del CFD del catálogo).
/// Nunca toca el fuera de muestra. Hasta `max_draws` publicaciones.
#[allow(clippy::too_many_arguments)]
pub async fn news_fill<S: BarStore, R: ReleaseStore>(
    store: &S,
    releases: &R,
    split: &SplitConfig,
    instruments: &[InstrumentId],
    costs: &ReplayCosts,
    req: &NewsFillRequest,
    seed: u64,
    max_draws: usize,
) -> Result<NewsFill, WidgetError> {
    let Some(id) = req.instrument_id.as_ref().or(instruments.first()) else {
        return Err(WidgetError::Invalid(
            "no hay instrumentos en el replay de la Academia",
        ));
    };
    if !instruments.contains(id) {
        return Err(WidgetError::Invalid(
            "ese instrumento no está en el replay de la Academia",
        ));
    }
    let tf = Timeframe::M15;
    let no_data = || WidgetError::NoData(id.to_string());
    let (first, last) = store
        .range(id, tf)
        .await
        .map_err(WidgetError::Store)?
        .ok_or_else(no_data)?;
    let split_plan = plan(first, last, split).map_err(|_| no_data())?;
    let research_end = split_plan.out_of_sample.start;
    let found = releases
        .releases(first, research_end)
        .await
        .map_err(WidgetError::Store)?;
    if found.is_empty() {
        return Err(WidgetError::NoRelease(id.to_string()));
    }
    let step = tf.duration();
    let side_fill =
        |side, mid| fill_price(side, Execution::Entry, mid, &costs.costs, &costs.execution);
    let adverse = side_fill(Side::Long, Decimal::ZERO);
    let mut rng = SplitMix64::new(seed);
    for _ in 0..max_draws {
        let release = &found[rng.below(found.len())];
        let at = release.published_at;
        // inicio de la vela de 15 m en la que salió
        let start = at - TimeDelta::seconds(at.timestamp().rem_euclid(step.num_seconds()));
        let from = start - step * NEWS_BEFORE;
        let to = start + step * (NEWS_AFTER + 1);
        if from < first || to > research_end {
            continue;
        }
        if research_period(
            Period {
                start: from,
                end: to,
            },
            &split_plan,
        )
        .is_err()
        {
            continue;
        }
        let bars: Vec<Candle> = store
            .bars(id, tf, from, to)
            .await
            .map_err(WidgetError::Store)?
            .into_iter()
            .filter(|c| c.start >= from && c.start + step <= to)
            .collect();
        let Some(release_index) = bars.iter().position(|c| c.start == start) else {
            continue;
        };
        // hace falta ver algo antes y después de la publicación
        if release_index < 2 || bars.len() - release_index < 3 {
            continue;
        }
        let executions = bars
            .iter()
            .enumerate()
            .map(|(k, c)| {
                bars.get(k + 1).map(|next| NewsExecution {
                    decision_close: c.close,
                    next_open: next.open,
                    moved_points: next.open - c.close,
                    fill_long: side_fill(Side::Long, next.open),
                    fill_short: side_fill(Side::Short, next.open),
                })
            })
            .collect();
        return Ok(NewsFill {
            instrument_id: id.clone(),
            instruments: instruments.to_vec(),
            seed: seed.to_string(),
            timeframe: tf,
            release: release.clone(),
            release_index,
            bars: bars.iter().map(spread_candle).collect(),
            executions,
            spread_points: costs.costs.spread,
            adverse_points: adverse,
        });
    }
    Err(WidgetError::NoCandle(max_draws))
}
