//! Correr una variante en un mercado y resumir: curva diaria del capital realizado, métricas,
//! ranking y la fila del registro de resultados.

use std::collections::BTreeMap;

use cfds_core::candle::utc_z;
use cfds_core::{InstrumentId, decimal_str};
use cfds_market_data::{DataSplit, Session};
use cfds_strategy::StrategyConfig;
use chrono::{DateTime, Datelike, NaiveDate, TimeDelta, Utc};
use rust_decimal::Decimal;
use rust_decimal::prelude::ToPrimitive;
use serde::Serialize;

use super::{Variant, VariantPlan, selection_bias_label};
use crate::lab::StrategyCatalog;
use crate::lab::downsample;
use crate::lab::sections::sharpe_sortino;
use crate::lab::validate_spec;
use crate::replay::{Prepared, ReplayInputs, ReplayStrategy, Timeline, timeline};
use crate::research::stats;
use crate::{BacktestConfig, ParamFile, Setup, override_toml};

/// Un mercado listo: velas preparadas, el `Setup` base con sus tasas y el tramo.
pub struct MarketInputs<'a> {
    pub instrument_id: &'a InstrumentId,
    pub prepared: &'a Prepared,
    pub session: &'a Session,
    pub setup: &'a Setup,
    pub from: DateTime<Utc>,
    pub to: DateTime<Utc>,
    /// La separación de datos del mercado (valida la spec contra el fuera de muestra).
    pub split: &'a DataSplit,
}

/// Lo común a todas las corridas del barrido.
pub struct SweepContext<'a> {
    pub catalog: &'a StrategyCatalog,
    pub strategy_toml: &'a str,
    pub backtest_toml: &'a str,
    /// N del Sharpe deflactado: el del proyecto más las variantes planeadas del barrido.
    pub dsr_trials: u32,
}

/// El `Setup` con los valores de la variante. Se pisan sobre el texto de config uno tras otro, así
/// que dos claves del mismo archivo se mantienen las dos.
fn confluence_setup(
    base: &Setup,
    ctx: &SweepContext,
    overrides: &[(ParamFile, String, toml::Value)],
) -> Result<Setup, String> {
    let (mut st, mut bt) = (ctx.strategy_toml.to_owned(), ctx.backtest_toml.to_owned());
    for (file, key, value) in overrides {
        match file {
            ParamFile::Strategy => {
                st = override_toml(&st, key, value).map_err(|e| format!("{e:?}"))?
            }
            ParamFile::Backtest => {
                bt = override_toml(&bt, key, value).map_err(|e| format!("{e:?}"))?
            }
            ParamFile::Risk => return Err("el riesgo no se barre".into()),
        }
    }
    let mut s = base.clone();
    if overrides.iter().any(|o| o.0 == ParamFile::Strategy) {
        s.strategy.strategy = StrategyConfig::from_toml(&st).map_err(|e| e.to_string())?;
    }
    if overrides.iter().any(|o| o.0 == ParamFile::Backtest) {
        let mut b = BacktestConfig::from_toml(&bt).map_err(|e| e.to_string())?;
        b.kill_switch_reset_days = base.backtest.kill_switch_reset_days;
        s.backtest = b;
    }
    Ok(s)
}

/// Lo que sale de una corrida.
pub struct VariantRun {
    pub timeline: Timeline,
    /// Fin de cada vela de la línea de tiempo (15m).
    pub ends: Vec<DateTime<Utc>>,
}

/// Corre la variante `v` en el mercado `m` con el backtest de siempre. `Err` con el motivo si la
/// variante no se puede correr ahí (la spec no valida, faltan velas o un tipo).
pub fn run_variant(
    m: &MarketInputs,
    v: &Variant,
    ctx: &SweepContext,
) -> Result<VariantRun, String> {
    let (valid, setup);
    let strategy = match &v.plan {
        VariantPlan::Lab(spec) => {
            let mut s = (**spec).clone();
            s.market.instrument_id = m.instrument_id.clone();
            s.period.from = m.from;
            s.period.to = m.to;
            valid = validate_spec(&s, ctx.catalog, m.split).map_err(|errors| {
                let msg: Vec<String> = errors.iter().map(|e| e.message.clone()).collect();
                format!("la spec no es válida: {}", msg.join("; "))
            })?;
            setup = m.setup.clone();
            ReplayStrategy::Lab(&valid)
        }
        VariantPlan::Confluence(overrides) => {
            setup = confluence_setup(m.setup, ctx, overrides)?;
            ReplayStrategy::Confluence
        }
    };
    let t = timeline(&ReplayInputs {
        strategy,
        prepared: m.prepared,
        session: m.session,
        setup: &setup,
        from: m.from,
        to: m.to,
    })
    .map_err(|e| e.to_string())?;
    let ends = t
        .candles
        .iter()
        .map(|c| c.start + TimeDelta::minutes(15))
        .collect();
    Ok(VariantRun { timeline: t, ends })
}

/// Un punto de la curva: capital realizado al cierre del último día (moneda de la cuenta).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct CurvePoint {
    #[serde(with = "utc_z")]
    pub at: DateTime<Utc>,
    #[serde(with = "decimal_str::signed")]
    pub equity: Decimal,
}

/// Un punto del detalle: además, la caída desde el máximo anterior (fracción, ≥ 0).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct DetailPoint {
    #[serde(with = "utc_z")]
    pub at: DateTime<Utc>,
    #[serde(with = "decimal_str::signed")]
    pub equity: Decimal,
    #[serde(with = "decimal_str")]
    pub drawdown: Decimal,
}

/// `metrics` del contrato. El dinero en decimales; el Sharpe y el DSR son estadísticos (f64).
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct VariantMetrics {
    pub trades: usize,
    #[serde(with = "decimal_str::signed")]
    pub final_equity: Decimal,
    #[serde(with = "decimal_str::signed")]
    pub total_return: Decimal,
    #[serde(with = "decimal_str")]
    pub max_drawdown: Decimal,
    #[serde(with = "decimal_str::option")]
    pub win_rate: Option<Decimal>,
    #[serde(with = "decimal_str::option")]
    pub profit_factor: Option<Decimal>,
    pub months: usize,
    pub sharpe_monthly: Option<f64>,
    pub dsr: Option<f64>,
    pub rejected: usize,
}

/// (índice, capital) del último cierre de cada día UTC.
fn daily(ends: &[DateTime<Utc>], equity: &[Decimal]) -> Vec<usize> {
    let mut out: Vec<usize> = Vec::new();
    for (k, at) in ends.iter().enumerate().take(equity.len()) {
        let day = at.date_naive();
        match out.last() {
            Some(&j) if ends[j].date_naive() == day => *out.last_mut().unwrap_or(&mut 0) = k,
            _ => out.push(k),
        }
    }
    out
}

fn drawdowns(equity: &[Decimal]) -> Vec<Decimal> {
    let mut peak = Decimal::MIN;
    equity
        .iter()
        .map(|e| {
            peak = peak.max(*e);
            if peak > Decimal::ZERO {
                ((peak - e) / peak).round_dp(6)
            } else {
                Decimal::ZERO
            }
        })
        .collect()
}

/// Retornos mensuales (mes UTC del cierre) del capital realizado, desde `initial`.
fn monthly(ends: &[DateTime<Utc>], equity: &[Decimal], initial: Decimal) -> Vec<f64> {
    let mut last: BTreeMap<(i32, u32), Decimal> = BTreeMap::new();
    for (at, e) in ends.iter().zip(equity) {
        last.insert((at.year(), at.month()), *e);
    }
    let mut prev = initial;
    let mut out = Vec::with_capacity(last.len());
    for e in last.values() {
        if prev <= Decimal::ZERO {
            break;
        }
        out.push(((*e - prev) / prev).to_f64().unwrap_or(0.0));
        prev = *e;
    }
    out
}

/// Curva (como mucho `points` puntos diarios) y métricas de una corrida.
pub fn summarize(
    run: &VariantRun,
    initial: Decimal,
    dsr_trials: u32,
    points: usize,
) -> (Vec<CurvePoint>, VariantMetrics) {
    let t = &run.timeline;
    let days = daily(&run.ends, &t.equity);
    let curve: Vec<CurvePoint> = downsample(&days, points)
        .into_iter()
        .map(|k| CurvePoint {
            at: run.ends[k],
            equity: t.equity[k].round_dp(2),
        })
        .collect();
    let net: Vec<Decimal> = t.trades.iter().map(|x| x.net_pnl_account).collect();
    let n = Decimal::from(net.len());
    let wins: Decimal = net.iter().filter(|x| **x > Decimal::ZERO).sum();
    let losses: Decimal = -net.iter().filter(|x| **x < Decimal::ZERO).sum::<Decimal>();
    let won = Decimal::from(net.iter().filter(|x| **x > Decimal::ZERO).count());
    let months = monthly(&run.ends, &t.equity, initial);
    // Sharpe mensual sin anualizar, como el informe del Laboratorio.
    let sharpe = (months.len() >= 3)
        .then(|| sharpe_sortino(&months).0)
        .flatten();
    let dsr = (months.len() >= 3)
        .then(|| stats::deflated_sharpe(&months, dsr_trials).map(|d| d.dsr))
        .flatten();
    let metrics = VariantMetrics {
        trades: net.len(),
        final_equity: t.final_equity.round_dp(2),
        total_return: if initial > Decimal::ZERO {
            ((t.final_equity - initial) / initial).round_dp(6)
        } else {
            Decimal::ZERO
        },
        max_drawdown: drawdowns(&t.equity).into_iter().max().unwrap_or_default(),
        win_rate: (n > Decimal::ZERO).then(|| (won / n).round_dp(4)),
        profit_factor: (losses > Decimal::ZERO).then(|| (wins / losses).round_dp(4)),
        months: months.len(),
        sharpe_monthly: sharpe.filter(|x| x.is_finite()),
        dsr: dsr.filter(|x| x.is_finite()),
        rejected: t.rejected.values().sum(),
    };
    (curve, metrics)
}

/// La curva del detalle: capital y caída al cierre de cada día, como mucho `points` puntos. La
/// caída sale de todas las velas (no solo de los puntos mostrados).
pub fn detail_curve(run: &VariantRun, points: usize) -> Vec<DetailPoint> {
    let eq = &run.timeline.equity;
    let dd = drawdowns(eq);
    downsample(&daily(&run.ends, eq), points)
        .into_iter()
        .map(|k| DetailPoint {
            at: run.ends[k],
            equity: eq[k].round_dp(2),
            drawdown: dd[k],
        })
        .collect()
}

/// Una corrida terminada, para el resumen.
#[derive(Debug, Clone, PartialEq)]
pub struct Outcome {
    pub instrument_id: InstrumentId,
    pub variant: usize,
    pub metrics: VariantMetrics,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Best {
    pub instrument_id: InstrumentId,
    pub variant: usize,
    #[serde(with = "decimal_str::signed")]
    pub total_return: Decimal,
    pub dsr: Option<f64>,
    pub label: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Ranked {
    pub instrument_id: InstrumentId,
    pub variant: usize,
    pub rank: usize,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ReturnSpread {
    #[serde(with = "decimal_str::signed")]
    pub min: Decimal,
    #[serde(with = "decimal_str::signed")]
    pub median: Decimal,
    #[serde(with = "decimal_str::signed")]
    pub max: Decimal,
}

/// `summary` del contrato.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Summary {
    pub n_planned: usize,
    pub n_tried: usize,
    pub dsr_trials: u32,
    pub best: Option<Best>,
    pub ranking: Vec<Ranked>,
    pub returns: Option<ReturnSpread>,
    pub selection_bias_label: String,
    pub registry_row: String,
}

fn csv_field(s: &str) -> String {
    if s.contains([',', '"', '\n']) {
        format!("\"{}\"", s.replace('"', "\"\""))
    } else {
        s.to_owned()
    }
}

fn pct(d: Decimal) -> String {
    let p = (d * Decimal::ONE_HUNDRED).round_dp(2);
    if p >= Decimal::ZERO {
        format!("+{p} %")
    } else {
        format!("{p} %")
    }
}

/// Ranking por retorno total (mayor primero; empate: mercado y variante), la mejor con su
/// etiqueta de sesgo de selección, el rango de retornos y la fila para
/// `docs/analysis/registro-de-resultados.csv` (descriptiva: no vota ni suma al N).
#[allow(
    clippy::too_many_arguments,
    reason = "los datos de la fila del registro"
)]
pub fn summary(
    outcomes: &[Outcome],
    n_planned: usize,
    dsr_trials: u32,
    strategy_label: &str,
    markets: &[InstrumentId],
    from: NaiveDate,
    to: NaiveDate,
    date: NaiveDate,
) -> Summary {
    let mut order: Vec<&Outcome> = outcomes.iter().collect();
    order.sort_by(|a, b| {
        b.metrics
            .total_return
            .cmp(&a.metrics.total_return)
            .then_with(|| a.instrument_id.cmp(&b.instrument_id))
            .then_with(|| a.variant.cmp(&b.variant))
    });
    let n = outcomes.len();
    let label = selection_bias_label(n);
    let best = order.first().map(|o| Best {
        instrument_id: o.instrument_id.clone(),
        variant: o.variant,
        total_return: o.metrics.total_return,
        dsr: o.metrics.dsr,
        label: label.clone(),
    });
    let mut rets: Vec<Decimal> = outcomes.iter().map(|o| o.metrics.total_return).collect();
    rets.sort();
    let returns = (!rets.is_empty()).then(|| {
        let mid = rets.len() / 2;
        let median = if rets.len() % 2 == 1 {
            rets[mid]
        } else {
            ((rets[mid - 1] + rets[mid]) / Decimal::TWO).round_dp(6)
        };
        ReturnSpread {
            min: rets[0],
            median,
            max: rets[rets.len() - 1],
        }
    });
    let ids: Vec<String> = markets.iter().map(ToString::to_string).collect();
    let value = match (&returns, &best) {
        (Some(r), Some(b)) => format!(
            "mediana {}; rango {} a {}; mejor {} ({} variante {}; DSR {})",
            pct(r.median),
            pct(r.min),
            pct(r.max),
            pct(b.total_return),
            b.instrument_id,
            b.variant,
            b.dsr.map_or("—".into(), |d| format!("{d:.3}"))
        ),
        _ => "sin corridas".into(),
    };
    let row = [
        "R???".to_owned(),
        date.to_string(),
        "descriptivo (barrido de variantes)".into(),
        format!(
            "Barrido de variantes (exploratorio; no vota ni suma al N): {strategy_label}; {n} \
             corridas de {n_planned} planeadas"
        ),
        format!("{} (futuros)", ids.join(" ")),
        format!("{} a {}", from.format("%Y-%m"), to.format("%Y-%m")),
        format!(
            "retorno total en muestra (capital realizado); Sharpe deflactado con N {dsr_trials}"
        ),
        String::new(),
        value,
        format!("descriptivo: {label}"),
        String::new(),
        String::new(),
        String::new(),
        "—".into(),
        "#1028".into(),
    ];
    let registry_row = row
        .iter()
        .map(|f| csv_field(f))
        .collect::<Vec<_>>()
        .join(",");
    Summary {
        n_planned,
        n_tried: n,
        dsr_trials,
        best,
        ranking: order
            .iter()
            .enumerate()
            .map(|(k, o)| Ranked {
                instrument_id: o.instrument_id.clone(),
                variant: o.variant,
                rank: k + 1,
            })
            .collect(),
        returns,
        selection_bias_label: label,
        registry_row,
    }
}
