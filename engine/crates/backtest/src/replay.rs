//! Backtest visual (#965): el recorrido de una estrategia como una línea de tiempo vela por vela,
//! para que la UI la reproduzca (`contracts/backtest_replay.v1.schema.json`). **No hay otro
//! backtest**: corre el de siempre y solo ordena lo que sale.
//!
//! ```text
//! velas guardadas (con calentamiento antes de `from`) → prepare_futures: validación (§7.8, §12),
//!   horario, vencimientos (#267), como `backtest_run --fuente futuros`
//! estrategia del motor (confluencia, spec §6) → run_checked (riesgo, costos, salidas)
//! estrategia del Laboratorio (strategy_spec.v1)  → plans_from_spec → run_plans
//! línea de tiempo, solo las velas de [from, to):
//!   velas · líneas de indicadores (cada valor con velas hasta esa) · bandas (tendencia de 1h)
//!   eventos: señal (cierre de t) · entrada, stop y objetivo (apertura de t+1) · cambios del stop
//!            (fijados al cierre de la vela anterior) · salidas (cierre de su vela)
//!   operaciones con sus costos (spread + slippage, comisión, financiación) · capital realizado
//! ```
//! Nada de esto mira el futuro: cada evento tiene su vela y su hora, y la hora nunca pasa el
//! cierre de esa vela. Cortar la serie no cambia lo que ya pasó (hay un test). Funciones puras,
//! sin base ni red.

use std::collections::BTreeMap;

use cfds_core::candle::utc_z;
use cfds_core::{Candle, InstrumentId, decimal_str};
use cfds_indicators::{Trend, ema, sma, wilder_atr};
use cfds_market_data::{
    CandleSources, ExchangeCalendar, Session, TradingWindowConfig, ValidationConfig, check_series,
    decision_flags, trading_window,
};
use cfds_risk::Rejection;
use cfds_strategy::{Analysis, Side, align_closed};
use chrono::{DateTime, Utc};
use rust_decimal::Decimal;
use serde::{Deserialize, Serialize};

use crate::analysis::option_vec;
use crate::lab::{Average, EntryCondition, LabSeries, ValidSpec, plans_from_spec, run_setup};
use crate::research::{StudyExit, StudyTrade, run_plans};
use crate::{
    CloseReason, ExitReason, RunError, Setup, Trade, TradeRecord, mark_rollovers, run_checked,
    simulate,
};

/// Una serie lista para recorrer: velas válidas y marcas alineadas con `m15`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Prepared {
    pub m15: Vec<Candle>,
    pub h1: Vec<Candle>,
    pub entries: Vec<bool>,
    pub force_close: Vec<bool>,
    pub data_errors: Vec<DateTime<Utc>>,
    /// Velas descartadas por sospechosas (§7.8).
    pub suspicious: usize,
    /// Cambios de contrato del futuro dentro de la serie.
    pub rolls: Vec<DateTime<Utc>>,
}

/// Prepara las velas de futuros de `id` como `backtest_run --fuente futuros`: descarta las
/// sospechosas, marca el horario de entrada y de cierre obligatorio, y en cada vencimiento cierra
/// antes y reinicia el calentamiento (#267). Sin filtro de spread: no hay spread medido del CFD
/// para esas fechas (los costos usan el de config).
pub fn prepare_futures(
    id: &InstrumentId,
    raw_m15: &[Candle],
    raw_h1: &[Candle],
    calendar: &ExchangeCalendar,
    validation: &ValidationConfig,
    window: &TradingWindowConfig,
    sources: &CandleSources,
) -> Result<Prepared, String> {
    let a = check_series(raw_m15, calendar, validation);
    let b = check_series(raw_h1, calendar, validation);
    let suspicious = a.issues.len() + b.issues.len();
    let decisions = decision_flags(&a.candles, &[&a, &b]);
    let mut data_errors = [a.data_errors, b.data_errors].concat();
    data_errors.sort();
    let (m15, h1) = (a.candles, b.candles);
    let session = calendar
        .session_for(id)
        .ok_or_else(|| format!("{id}: sin bolsa en el calendario"))?;
    let (mut entries, mut force_close) = trading_window::flags(session, &m15, window)
        .ok_or("fechas fuera del calendario de feriados (config/holidays)")?;
    for (e, d) in entries.iter_mut().zip(&decisions) {
        *e &= *d;
    }
    let rolls = sources.roll_instants(id, session, &m15)?;
    mark_rollovers(
        &m15,
        &rolls,
        &mut entries,
        &mut force_close,
        &mut data_errors,
    );
    Ok(Prepared {
        m15,
        h1,
        entries,
        force_close,
        data_errors,
        suspicious,
        rolls,
    })
}

/// Qué estrategia se reproduce.
#[derive(Debug, Clone, Copy)]
pub enum ReplayStrategy<'a> {
    /// La estrategia en uso del motor: la confluencia de `cfds_strategy` (spec §6), en 15m.
    Confluence,
    /// Una del Laboratorio, ya validada contra el catálogo y la separación de datos.
    Lab(&'a ValidSpec),
}

pub struct ReplayInputs<'a> {
    pub strategy: ReplayStrategy<'a>,
    pub prepared: &'a Prepared,
    pub session: &'a Session,
    pub setup: &'a Setup,
    /// Primera vela que se muestra (las anteriores son solo calentamiento: ahí no se opera).
    pub from: DateTime<Utc>,
    /// Fin del tramo (excluido).
    pub to: DateTime<Utc>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ReplayError {
    /// No hay velas de 15m en `[from, to)`.
    NoCandles,
    Run(RunError),
}

impl std::fmt::Display for ReplayError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            ReplayError::NoCandles => write!(f, "no hay velas guardadas en ese tramo"),
            ReplayError::Run(RunError::MissingFundingRate(t)) => {
                write!(f, "falta el tipo de referencia de la financiación en {t}")
            }
            ReplayError::Run(RunError::MissingFxRate(t)) => {
                write!(f, "falta el tipo de cambio en {t}")
            }
            ReplayError::Run(e) => write!(f, "el recorrido falló: {e:?}"),
        }
    }
}

impl std::error::Error for ReplayError {}

impl From<RunError> for ReplayError {
    fn from(e: RunError) -> Self {
        Self::Run(e)
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ReplayCandle {
    #[serde(with = "utc_z")]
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

/// Una línea de precio: un valor por vela (`None` en el calentamiento).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ReplayLine {
    pub id: String,
    pub label: String,
    #[serde(with = "option_vec")]
    pub values: Vec<Option<Decimal>>,
}

/// Un estado por vela (por ejemplo la tendencia de 1h): `up`, `down`, `neutral` o nada.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ReplayBand {
    pub id: String,
    pub label: String,
    pub values: Vec<Option<String>>,
}

/// El stop vigente desde la vela `index`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ReplayStop {
    pub index: usize,
    #[serde(with = "decimal_str")]
    pub price: Decimal,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ReplayExit {
    pub index: usize,
    /// Fin de la vela de salida.
    #[serde(with = "utc_z")]
    pub at: DateTime<Utc>,
    #[serde(with = "decimal_str")]
    pub mid: Decimal,
    #[serde(with = "decimal_str")]
    pub price: Decimal,
    #[serde(with = "decimal_str")]
    pub fraction: Decimal,
    pub reason: String,
}

/// Costos de una operación, en la moneda del instrumento.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ReplayCosts {
    /// Spread + slippage de todas las ejecuciones: P/L a precio medio − P/L ejecutado.
    #[serde(with = "decimal_str::signed")]
    pub spread_slippage: Decimal,
    #[serde(with = "decimal_str")]
    pub commission: Decimal,
    /// Financiación del CFD (swap) menos lo que la base del futuro ya descontó; puede ser un
    /// cobro (negativo).
    #[serde(with = "decimal_str::signed")]
    pub funding: Decimal,
    #[serde(with = "decimal_str::signed")]
    pub total: Decimal,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ReplayTrade {
    pub id: usize,
    pub side: String,
    pub signal_index: usize,
    /// Cierre de la vela de la señal (cuando se decidió).
    #[serde(with = "utc_z")]
    pub signal_at: DateTime<Utc>,
    pub entry_index: usize,
    /// Apertura de la vela de entrada.
    #[serde(with = "utc_z")]
    pub entry_at: DateTime<Utc>,
    /// Vela de la última salida.
    pub close_index: usize,
    #[serde(with = "utc_z")]
    pub closed_at: DateTime<Utc>,
    /// Los datos del tramo terminaron con la operación abierta: se cerró al último cierre.
    pub open_at_end: bool,
    /// Cierre de la vela de la señal: la entrada de referencia del riesgo.
    #[serde(with = "decimal_str")]
    pub reference: Decimal,
    #[serde(with = "decimal_str")]
    pub entry_mid: Decimal,
    #[serde(with = "decimal_str")]
    pub entry_price: Decimal,
    #[serde(with = "decimal_str")]
    pub size: Decimal,
    /// El stop y cada cambio (después de TP1 o del trailing), con la vela desde la que vale.
    pub stops: Vec<ReplayStop>,
    #[serde(with = "decimal_str::option")]
    pub target: Option<Decimal>,
    pub exits: Vec<ReplayExit>,
    pub costs: ReplayCosts,
    #[serde(with = "decimal_str::signed")]
    pub gross_pnl: Decimal,
    #[serde(with = "decimal_str::signed")]
    pub net_pnl: Decimal,
    /// El neto en la moneda de la cuenta, al tipo vigente al cerrar.
    #[serde(with = "decimal_str::signed")]
    pub net_pnl_account: Decimal,
    /// Neto en múltiplos del riesgo inicial (tamaño × distancia de la referencia al stop).
    #[serde(with = "decimal_str::signed_option")]
    pub r_multiple: Option<Decimal>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum EventKind {
    Signal,
    Entry,
    Stop,
    Target,
    Exit,
}

/// Lo que pasó en una vela. `at` nunca pasa el cierre de la vela `index`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ReplayEvent {
    pub index: usize,
    #[serde(with = "utc_z")]
    pub at: DateTime<Utc>,
    pub kind: EventKind,
    pub trade: usize,
    pub side: String,
    #[serde(with = "decimal_str")]
    pub price: Decimal,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reason: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Timeline {
    pub candles: Vec<ReplayCandle>,
    pub lines: Vec<ReplayLine>,
    pub bands: Vec<ReplayBand>,
    pub trades: Vec<ReplayTrade>,
    /// En orden de vela; en la misma vela, por operación (señal, entrada, stop, objetivo, salida).
    pub events: Vec<ReplayEvent>,
    /// Capital realizado al cierre de cada vela, en la moneda de la cuenta: el inicial más las
    /// operaciones ya cerradas.
    #[serde(with = "signed_vec")]
    pub equity: Vec<Decimal>,
    #[serde(with = "decimal_str::signed")]
    pub final_equity: Decimal,
    /// Señales que no se operaron, por motivo (riesgo, kill switch, gap del stop…).
    pub rejected: BTreeMap<String, usize>,
}

mod signed_vec {
    use cfds_core::decimal_str;
    use rust_decimal::Decimal;
    use serde::{Deserialize, Deserializer, Serialize, Serializer};

    #[derive(Serialize, Deserialize)]
    #[serde(transparent)]
    struct Item(#[serde(with = "decimal_str::signed")] Decimal);

    pub fn serialize<S: Serializer>(v: &[Decimal], s: S) -> Result<S::Ok, S::Error> {
        v.iter().map(|x| Item(*x)).collect::<Vec<_>>().serialize(s)
    }

    pub fn deserialize<'de, D: Deserializer<'de>>(d: D) -> Result<Vec<Decimal>, D::Error> {
        Ok(Vec::<Item>::deserialize(d)?
            .into_iter()
            .map(|i| i.0)
            .collect())
    }
}

fn side_name(s: Side) -> String {
    match s {
        Side::Long => "long",
        Side::Short => "short",
    }
    .into()
}

fn trend_name(t: Trend) -> String {
    match t {
        Trend::Up => "up",
        Trend::Down => "down",
        Trend::Neutral => "neutral",
    }
    .into()
}

/// Mismos nombres que `outcome.v1` y `chart_export.v1`.
fn reason_name(r: CloseReason) -> &'static str {
    match r {
        CloseReason::Exit(ExitReason::Stop) => "stop",
        CloseReason::Exit(ExitReason::Tp1) => "tp1",
        CloseReason::Exit(ExitReason::BreakEven) => "break_even",
        CloseReason::Exit(ExitReason::Trailing) => "trailing",
        CloseReason::Exit(ExitReason::Time) => "time",
        CloseReason::Exit(ExitReason::Forced) => "forced",
        CloseReason::EndOfData => "end_of_data",
    }
}

fn study_reason(e: StudyExit) -> &'static str {
    match e {
        StudyExit::Stop => "stop",
        StudyExit::StopGap => "stop_gap",
        StudyExit::ForceClose => "forced",
        StudyExit::Planned => "planned",
        StudyExit::Target => "target",
    }
}

fn rejection_name(r: &Rejection) -> String {
    match r {
        Rejection::InvalidInput(_) => "InvalidInput".to_owned(),
        other => format!("{other:?}"),
    }
}

/// Una operación en índices de la serie completa (antes de recortar al tramo).
struct Raw {
    side: Side,
    signal_index: usize,
    entry_index: usize,
    reference: Decimal,
    entry_mid: Decimal,
    entry_price: Decimal,
    size: Decimal,
    stops: Vec<(usize, Decimal)>,
    target: Option<Decimal>,
    exits: Vec<(usize, DateTime<Utc>, Decimal, Decimal, Decimal, String)>,
    open_at_end: bool,
    commission: Decimal,
    funding: Decimal,
    mid_pnl: Decimal,
    gross_pnl: Decimal,
    net_pnl: Decimal,
    closed_at: DateTime<Utc>,
    risk: Decimal,
}

/// Cambios del stop: el primero y cada vez que se mueve.
fn changes(from: usize, stops: &[Decimal]) -> Vec<(usize, Decimal)> {
    let mut out: Vec<(usize, Decimal)> = Vec::new();
    for (k, s) in stops.iter().enumerate() {
        if out.last().is_none_or(|(_, last)| last != s) {
            out.push((from + k, *s));
        }
    }
    out
}

fn from_record(t: &TradeRecord, m15: &[Candle], atr: &[Option<Decimal>], i: &ReplayInputs) -> Raw {
    // La misma simulación de las salidas (determinista), solo para ver el stop en cada vela y el
    // TP1 desde la entrada ejecutada.
    let trade = Trade {
        side: t.side,
        entry_index: t.entry_index,
        entry: t.entry_price,
        stop: t.stop,
    };
    let outcome = simulate(
        &trade,
        m15,
        atr,
        &i.prepared.force_close,
        &i.setup.backtest.exits,
    );
    let (stops, target) = match &outcome {
        Some(o) if !o.stops.is_empty() => (changes(t.entry_index, &o.stops), Some(o.tp1)),
        _ => (vec![(t.entry_index, t.stop)], None),
    };
    Raw {
        side: t.side,
        signal_index: t.signal_index,
        entry_index: t.entry_index,
        reference: t.reference,
        entry_mid: t.entry_mid,
        entry_price: t.entry_price,
        size: t.size,
        stops,
        target,
        exits: t
            .exits
            .iter()
            .map(|e| {
                let r = reason_name(e.reason).to_owned();
                (e.index, e.time, e.mid, e.price, e.fraction, r)
            })
            .collect(),
        open_at_end: t.exits.iter().any(|e| e.reason == CloseReason::EndOfData),
        commission: t.commission,
        funding: t.funding,
        mid_pnl: t.mid_pnl,
        gross_pnl: t.gross_pnl,
        net_pnl: t.net_pnl,
        closed_at: t.closed_at(),
        risk: t.size * (t.reference - t.stop).abs(),
    }
}

fn from_study(t: &StudyTrade) -> Raw {
    Raw {
        side: t.side,
        signal_index: t.signal_index,
        entry_index: t.entry_index,
        reference: t.reference,
        entry_mid: t.entry_mid,
        entry_price: t.entry_price,
        size: t.size,
        stops: vec![(t.entry_index, t.stop)],
        target: t.target,
        exits: vec![(
            t.exit_index,
            t.exit_time,
            t.exit_mid,
            t.exit_price,
            Decimal::ONE,
            study_reason(t.exit).to_owned(),
        )],
        open_at_end: false,
        commission: t.commission,
        funding: t.funding,
        mid_pnl: t.mid_pnl,
        gross_pnl: t.gross_pnl,
        net_pnl: t.net_pnl,
        closed_at: t.exit_time,
        risk: t.risk,
    }
}

/// Las medias de cada cruce de la spec, en el timeframe de la señal y llevadas a cada vela de
/// 15m con la última vela de la señal **cerrada** (con 1h, recién cuando cerró).
fn lab_lines(spec: &ValidSpec, m15: &[Candle], h1: &[Candle]) -> Vec<ReplayLine> {
    let h1_tf = spec.timeframe == cfds_core::Timeframe::H1;
    let (candles, tf) = if h1_tf { (h1, "1h") } else { (m15, "15m") };
    let map = align_closed(candles, m15);
    let mut out = Vec::new();
    for (k, c) in spec.entry.iter().enumerate() {
        let EntryCondition::MaCross {
            average,
            fast,
            slow,
        } = *c
        else {
            continue;
        };
        let (f, name) = match average {
            Average::Sma => (sma as fn(&[Candle], usize) -> Vec<Option<Decimal>>, "SMA"),
            Average::Ema => (ema as fn(&[Candle], usize) -> Vec<Option<Decimal>>, "EMA"),
        };
        for (which, period) in [("fast", fast), ("slow", slow)] {
            let values = f(candles, period);
            out.push(ReplayLine {
                id: format!("entry{k}_{which}"),
                label: format!("{name} {period} ({tf})"),
                values: map
                    .iter()
                    .map(|j| j.and_then(|j| values.get(j).copied().flatten()))
                    .collect(),
            });
        }
    }
    out
}

/// La línea de tiempo de `i` (ver el módulo).
pub fn timeline(i: &ReplayInputs) -> Result<Timeline, ReplayError> {
    let p = i.prepared;
    let m15 = &p.m15;
    let lo = m15.partition_point(|c| c.start < i.from);
    let hi = m15.partition_point(|c| c.start < i.to);
    if lo >= hi {
        return Err(ReplayError::NoCandles);
    }
    // Se decide desde el cierre de la primera vela del tramo: antes, solo calentamiento.
    let first_decision = m15[lo].end();
    let mut rejected = BTreeMap::new();
    let (raws, lines, bands, setup) = match i.strategy {
        ReplayStrategy::Confluence => {
            let entries: Vec<bool> = p
                .entries
                .iter()
                .enumerate()
                .map(|(k, e)| *e && k >= lo && k < hi)
                .collect();
            let report = run_checked(
                &m15[..hi],
                &p.h1,
                &entries[..hi],
                &p.force_close[..hi.min(p.force_close.len())],
                &p.data_errors,
                i.setup,
            )?;
            for (reason, n) in report.rejections_by_reason() {
                *rejected.entry(reason).or_insert(0) += n;
            }
            let atr = wilder_atr(&m15[..hi], i.setup.strategy.patterns.candles.atr_period);
            let raws: Vec<Raw> = report
                .trades
                .iter()
                .map(|t| from_record(t, &m15[..hi], &atr, i))
                .collect();
            let a = Analysis::new(&m15[..hi], &p.h1, i.setup.strategy);
            let n = i.setup.strategy.strategy.evidence.sma_period;
            let lines = vec![ReplayLine {
                id: "sma".into(),
                label: format!("SMA {n} (15m)"),
                values: a.sma().to_vec(),
            }];
            let bands = vec![ReplayBand {
                id: "trend_1h".into(),
                label: "Tendencia de 1h (última vela cerrada)".into(),
                values: a.trend_1h().iter().map(|t| t.map(trend_name)).collect(),
            }];
            (raws, lines, bands, i.setup.clone())
        }
        ReplayStrategy::Lab(spec) => {
            let setup = run_setup(i.setup, spec);
            let series = LabSeries {
                m15: &m15[..hi],
                h1: &p.h1,
                session: i.session,
                entries: &p.entries[..hi.min(p.entries.len())],
            };
            let plans = plans_from_spec(spec, &series);
            let run = run_plans(
                &plans,
                &m15[..hi],
                &p.force_close[..hi.min(p.force_close.len())],
                &setup,
                first_decision,
                i.to,
            )?;
            for r in &run.rejected {
                *rejected.entry(rejection_name(&r.reason)).or_insert(0) += 1;
            }
            if !run.through_stop.is_empty() {
                rejected.insert("OpenThroughStop".into(), run.through_stop.len());
            }
            if !run.through_cap.is_empty() {
                rejected.insert("OpenThroughTargetCap".into(), run.through_cap.len());
            }
            let raws = run.trades.iter().map(from_study).collect();
            (raws, lab_lines(spec, &m15[..hi], &p.h1), Vec::new(), setup)
        }
    };

    let rel = |k: usize| k - lo;
    let mut trades = Vec::with_capacity(raws.len());
    let mut events = Vec::new();
    for (id, r) in raws.iter().enumerate() {
        let side = side_name(r.side);
        let net_account = setup.to_account(r.net_pnl, r.closed_at)?;
        let close_index = r.exits.last().map_or(r.entry_index, |e| e.0);
        let event = |index: usize, at, kind, price, reason: Option<String>| ReplayEvent {
            index: rel(index),
            at,
            kind,
            trade: id,
            side: side.clone(),
            price,
            reason,
        };
        events.push(event(
            r.signal_index,
            m15[r.signal_index].end(),
            EventKind::Signal,
            r.reference,
            None,
        ));
        let entry_at = m15[r.entry_index].start;
        events.push(event(
            r.entry_index,
            entry_at,
            EventKind::Entry,
            r.entry_price,
            None,
        ));
        for (k, (index, price)) in r.stops.iter().enumerate() {
            // El primero se fija al entrar; cada cambio, al cierre de la vela anterior.
            let at = if k == 0 { entry_at } else { m15[*index].start };
            events.push(event(*index, at, EventKind::Stop, *price, None));
        }
        if let Some(t) = r.target {
            events.push(event(r.entry_index, entry_at, EventKind::Target, t, None));
        }
        for e in &r.exits {
            events.push(event(e.0, e.1, EventKind::Exit, e.3, Some(e.5.clone())));
        }
        trades.push(ReplayTrade {
            id,
            side: side.clone(),
            signal_index: rel(r.signal_index),
            signal_at: m15[r.signal_index].end(),
            entry_index: rel(r.entry_index),
            entry_at,
            close_index: rel(close_index),
            closed_at: r.closed_at,
            open_at_end: r.open_at_end,
            reference: r.reference,
            entry_mid: r.entry_mid,
            entry_price: r.entry_price,
            size: r.size,
            stops: r
                .stops
                .iter()
                .map(|(index, price)| ReplayStop {
                    index: rel(*index),
                    price: *price,
                })
                .collect(),
            target: r.target,
            exits: r
                .exits
                .iter()
                .map(|e| ReplayExit {
                    index: rel(e.0),
                    at: e.1,
                    mid: e.2,
                    price: e.3,
                    fraction: e.4,
                    reason: e.5.clone(),
                })
                .collect(),
            costs: ReplayCosts {
                spread_slippage: r.mid_pnl - r.gross_pnl,
                commission: r.commission,
                funding: r.funding,
                total: r.mid_pnl - r.net_pnl,
            },
            gross_pnl: r.gross_pnl,
            net_pnl: r.net_pnl,
            net_pnl_account: net_account,
            r_multiple: (r.risk > Decimal::ZERO).then(|| (r.net_pnl / r.risk).round_dp(4)),
        });
    }
    events.sort_by_key(|e| (e.index, e.trade, e.kind));

    let mut equity = Vec::with_capacity(hi - lo);
    let mut realized = setup.initial_equity;
    let mut closing: Vec<(usize, Decimal)> = trades
        .iter()
        .map(|t| (t.close_index, t.net_pnl_account))
        .collect();
    closing.sort_by_key(|c| c.0);
    let mut next = closing.iter().peekable();
    for k in 0..hi - lo {
        while let Some((_, pnl)) = next.next_if(|(c, _)| *c <= k) {
            realized += *pnl;
        }
        equity.push(realized);
    }
    let cut = |v: &[Option<Decimal>]| v.get(lo..hi).map(<[_]>::to_vec).unwrap_or_default();
    Ok(Timeline {
        candles: m15[lo..hi]
            .iter()
            .map(|c| ReplayCandle {
                start: c.start,
                open: c.open,
                high: c.high,
                low: c.low,
                close: c.close,
            })
            .collect(),
        lines: lines
            .into_iter()
            .map(|l| ReplayLine {
                values: cut(&l.values),
                ..l
            })
            .collect(),
        bands: bands
            .into_iter()
            .map(|b| ReplayBand {
                values: b.values.get(lo..hi).map(<[_]>::to_vec).unwrap_or_default(),
                ..b
            })
            .collect(),
        trades,
        events,
        final_equity: realized,
        equity,
        rejected,
    })
}
