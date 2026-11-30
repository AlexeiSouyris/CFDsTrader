//! Interactivo de las lecciones 11.5 a 11.7 (#967), `academy_session_flow.v1`: un día real de
//! sesión de los futuros, sorteado con una semilla **solo dentro del período de investigación**
//! (la misma guardia que el replay), con sus niveles de sesión y el flujo estimado de cada vela.
//! Todo lo calcula `cfds_liquidity::session_flow`; acá solo se sortea el día y se arma la
//! respuesta. No guarda nada ni toca el riesgo, el paper o las órdenes.

use std::collections::BTreeMap;

use cfds_backtest::research::program4::SplitMix64;
use cfds_backtest::research_period;
use cfds_core::{Candle, InstrumentId, Timeframe, decimal_str};
use cfds_indicators::wilder_atr;
use cfds_liquidity::{
    FlowBar, SessionFlowConfig, SessionLevel, SessionLevelKind, SessionLevels, prior_session,
    session_flow, session_levels,
};
use cfds_market_data::{Period, Session, SplitConfig, plan};
use chrono::{DateTime, NaiveDate, TimeDelta, Utc};
use rust_decimal::Decimal;
use serde::{Deserialize, Serialize};

use crate::replay::BarStore;
use crate::widgets::WidgetError;

/// Días antes de la sesión anterior que se cargan para el calentamiento del ATR.
const WARMUP_DAYS: i64 = 3;

/// `academy_session_flow.v1#/$defs/request`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SessionFlowRequest {
    #[serde(default)]
    pub instrument_id: Option<InstrumentId>,
    #[serde(default)]
    pub seed: Option<String>,
}

/// Lo que el interactivo necesita de la config, armado al arrancar.
#[derive(Debug, Clone)]
pub struct SessionFlowDeps {
    pub cfg: SessionFlowConfig,
    /// La sesión de cada instrumento del replay (`config/sessions.toml`).
    pub sessions: BTreeMap<InstrumentId, Session>,
    /// `config/patterns.toml`: `pivots.strength` y `candles.atr_period`.
    pub pivot_strength: usize,
    pub atr_period: usize,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FlowParams {
    pub opening_range_minutes: u32,
    pub initial_balance_minutes: u32,
    #[serde(with = "decimal_str")]
    pub value_area: Decimal,
    #[serde(with = "decimal_str")]
    pub touch_tolerance_atr: Decimal,
    pub exhaustion_bars: usize,
    pub pivot_strength: usize,
    pub atr_period: usize,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FlowCandle {
    pub start: DateTime<Utc>,
    #[serde(with = "decimal_str")]
    pub open: Decimal,
    #[serde(with = "decimal_str")]
    pub high: Decimal,
    #[serde(with = "decimal_str")]
    pub low: Decimal,
    #[serde(with = "decimal_str")]
    pub close: Decimal,
    #[serde(with = "decimal_str::option")]
    pub volume: Option<Decimal>,
}

/// Un valor del ATR (`null` en el calentamiento).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AtrValue(#[serde(with = "decimal_str::option")] pub Option<Decimal>);

/// `academy_session_flow.v1`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SessionFlowDay {
    pub instrument_id: InstrumentId,
    pub instruments: Vec<InstrumentId>,
    pub seed: String,
    pub timeframe: Timeframe,
    pub day: NaiveDate,
    pub open: DateTime<Utc>,
    pub close: DateTime<Utc>,
    pub prior_day: Option<NaiveDate>,
    pub params: FlowParams,
    pub candles: Vec<FlowCandle>,
    pub atr: Vec<AtrValue>,
    pub levels: Vec<SessionLevel>,
    pub flow: Vec<FlowBar>,
}

/// Sortea con `seed` un día con sesión del período de investigación de `instrument_id` y
/// devuelve sus niveles y su flujo estimado. Un día sirve si tiene el rango de apertura y el día
/// anterior completos, y todas sus velas cerraron antes del fuera de muestra. Hasta `max_draws`
/// días.
#[allow(clippy::too_many_arguments)]
pub async fn session_flow_day<S: BarStore>(
    store: &S,
    split: &SplitConfig,
    instruments: &[InstrumentId],
    deps: &SessionFlowDeps,
    req: &SessionFlowRequest,
    seed: u64,
    max_draws: usize,
) -> Result<SessionFlowDay, WidgetError> {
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
    if !deps.sessions.contains_key(id) || !deps.cfg.ticks.contains_key(id) {
        return Err(WidgetError::Invalid(
            "ese instrumento no tiene sesión o tick en config/session_flow.toml",
        ));
    }
    let mut rng = SplitMix64::new(seed);
    let accept = |_: &[Candle], _: &SessionLevels| true;
    let drawn = match draw_day(store, split, id, deps, &mut rng, max_draws, accept).await {
        Ok(Some(d)) => d,
        Ok(None) => return Err(WidgetError::NoCandle(max_draws)),
        Err(DrawFail::NoData) => return Err(WidgetError::NoData(id.to_string())),
        Err(DrawFail::Store(e)) => return Err(WidgetError::Store(e)),
    };
    let DrawnDay {
        day,
        p_open,
        levels,
        bars,
        ..
    } = drawn;
    let tf = Timeframe::M15;
    let atr = wilder_atr(&bars, deps.atr_period);
    let flow = session_flow(&bars, &atr, &levels, deps.pivot_strength, &deps.cfg);
    let skip = bars.partition_point(|c| c.start < p_open);
    Ok(SessionFlowDay {
        instrument_id: id.clone(),
        instruments: instruments.to_vec(),
        seed: seed.to_string(),
        timeframe: tf,
        day,
        open: levels.open,
        close: levels.close,
        prior_day: levels.prior.map(|p| p.0),
        params: FlowParams {
            opening_range_minutes: deps.cfg.opening_range_minutes,
            initial_balance_minutes: deps.cfg.initial_balance_minutes,
            value_area: deps.cfg.value_area,
            touch_tolerance_atr: deps.cfg.touch_tolerance_atr,
            exhaustion_bars: deps.cfg.exhaustion_bars,
            pivot_strength: deps.pivot_strength,
            atr_period: deps.atr_period,
        },
        candles: bars[skip..]
            .iter()
            .map(|c| FlowCandle {
                start: c.start,
                open: c.open,
                high: c.high,
                low: c.low,
                close: c.close,
                volume: c.volume,
            })
            .collect(),
        atr: atr[skip..]
            .iter()
            .map(|a| AtrValue(a.map(|v| v.round_dp(4).normalize())))
            .collect(),
        levels: levels.levels,
        flow: flow[skip..].to_vec(),
    })
}

/// Un día sorteado con su sesión anterior: las velas cerradas desde el calentamiento hasta el
/// cierre del día y sus niveles de sesión.
#[derive(Debug, Clone)]
pub(crate) struct DrawnDay {
    pub day: NaiveDate,
    /// Apertura de la sesión anterior (desde acá se muestra el día).
    pub p_open: DateTime<Utc>,
    pub levels: SessionLevels,
    pub bars: Vec<Candle>,
    /// El período de investigación del instrumento (hasta el inicio del fuera de muestra).
    pub research: Period,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum DrawFail {
    NoData,
    Store(String),
}

/// Sortea con `rng` un día con sesión del período de investigación de `id` (velas de 15 m). Un día
/// sirve si tiene el rango de apertura y el día anterior completos, todas sus velas cerraron antes
/// del fuera de muestra y `accept` lo acepta. `Ok(None)` si en `max_draws` sorteos no apareció.
/// Lo usan el interactivo de las lecciones 11.5 a 11.7 y el examen de flujo (#981).
pub(crate) async fn draw_day<S: BarStore>(
    store: &S,
    split: &SplitConfig,
    id: &InstrumentId,
    deps: &SessionFlowDeps,
    rng: &mut SplitMix64,
    max_draws: usize,
    accept: impl Fn(&[Candle], &SessionLevels) -> bool,
) -> Result<Option<DrawnDay>, DrawFail> {
    let (Some(session), Some(tick)) = (deps.sessions.get(id), deps.cfg.ticks.get(id)) else {
        return Err(DrawFail::NoData);
    };
    let tf = Timeframe::M15;
    let (first, last) = store
        .range(id, tf)
        .await
        .map_err(DrawFail::Store)?
        .ok_or(DrawFail::NoData)?;
    let split_plan = plan(first, last, split).map_err(|_| DrawFail::NoData)?;
    let research_end = split_plan.out_of_sample.start;
    // el primer día sorteable deja lugar a la sesión anterior y al calentamiento
    let earliest = first + TimeDelta::days(WARMUP_DAYS + 7);
    let days = (research_end - earliest).num_days() - 1;
    if days <= 0 {
        return Err(DrawFail::NoData);
    }
    for _ in 0..max_draws {
        let offset =
            i64::try_from(rng.below(usize::try_from(days).unwrap_or(usize::MAX))).unwrap_or(0);
        let day = (earliest + TimeDelta::days(offset)).date_naive();
        let Some(Some((_, close))) = session.hours(day) else {
            continue;
        };
        let Some((_, p_open, _)) = prior_session(session, day) else {
            continue;
        };
        let window = Period {
            start: p_open,
            end: close,
        };
        if close > research_end || research_period(window, &split_plan).is_err() {
            continue;
        }
        let from = p_open - TimeDelta::days(WARMUP_DAYS);
        let bars: Vec<Candle> = store
            .bars(id, tf, from, close)
            .await
            .map_err(DrawFail::Store)?
            .into_iter()
            .filter(|c| c.end() <= close)
            .collect();
        let Some(levels) = session_levels(&bars, session, day, *tick, &deps.cfg) else {
            continue;
        };
        let has = |k: SessionLevelKind| levels.levels.iter().any(|l| l.kind == k);
        if !has(SessionLevelKind::OrHigh)
            || !has(SessionLevelKind::PdHigh)
            || !accept(&bars, &levels)
        {
            continue;
        }
        return Ok(Some(DrawnDay {
            day,
            p_open,
            levels,
            bars,
            research: Period {
                start: first,
                end: research_end,
            },
        }));
    }
    Ok(None)
}
