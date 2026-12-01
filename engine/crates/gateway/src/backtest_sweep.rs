//! Barrido de variantes (#1028): la misma estrategia con pequeños ajustes, en varios mercados a
//! la vez, sobre las velas de futuros guardadas del período de investigación. Todo el cálculo es
//! de `cfds_backtest::sweep` (que corre cada variante por `replay::timeline`); acá se lee la base,
//! se reparten las corridas en `[sweep] workers` hilos y se manda cada resultado apenas sale.
//!
//! | Ruta | Contrato |
//! |---|---|
//! | `GET /api/v1/backtest/sweep/options` | `backtest_sweep.v1#/$defs/options` |
//! | `POST /api/v1/backtest/sweep` | `$defs/request` → SSE, cada `data:` un `backtest_sweep.v1` |
//! | `POST /api/v1/backtest/sweep/variant` | `$defs/detail_request` → `$defs/detail` |
//!
//! Los `POST` no escriben nada, pero llevan los chequeos de escritura (token anti-CSRF, JSON y
//! tope del body) porque mandan una spec y hacen trabajo pesado. Cada tramo termina donde empieza
//! el fuera de muestra del mercado: nunca se lee después. Exploratorio: no se guarda ni vota.

use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

use cfds_backtest::Setup;
use cfds_backtest::lab::StrategySpec;
use cfds_backtest::replay::{Prepared, prepare_futures};
use cfds_backtest::sweep::{
    CurvePoint, MarketInputs, Outcome, Summary, SweepConfig, SweepContext, Variant, VariantDef,
    VariantMetrics, confluence_variants, detail_curve, lab_variants, project_trials, run_variant,
    summarize, summary,
};
use cfds_core::candle::utc_z;
use cfds_core::{InstrumentId, Timeframe, decimal_str};
use cfds_market_data::{DataSplit, Session};
use chrono::{DateTime, TimeDelta, Utc};
use hyper::body::Bytes;
use rust_decimal::Decimal;
use serde::{Deserialize, Serialize};
use tokio::sync::mpsc;
use tokio::task::JoinSet;

use crate::backtest_replay::{
    BacktestReplayDeps, CONFLUENCE_LABEL, EngineStrategy, ReplayStore, StrategyChoice, runnable,
    setup_for, split_of,
};
use crate::ibkr_live::SseBody;
use crate::lab::{internal, json};
use crate::paper::{HttpIn, write_guard};
use crate::{Reply, text};

pub const ROUTE: &str = "/api/v1/backtest/sweep";
pub const OPTIONS: &str = "/api/v1/backtest/sweep/options";
pub const DETAIL: &str = "/api/v1/backtest/sweep/variant";

pub fn is_backtest_sweep_route(path: &str) -> bool {
    path == ROUTE || path == OPTIONS || path == DETAIL
}

/// Config del barrido, los textos que se barren y los barridos corriendo.
#[derive(Debug)]
pub struct SweepDeps {
    pub cfg: SweepConfig,
    pub strategy_toml: String,
    pub backtest_toml: String,
    /// N del proyecto (`config/research.toml`).
    pub project_trials: u32,
    running: AtomicUsize,
}

impl SweepDeps {
    pub fn from_config(
        sweep: &str,
        strategy: &str,
        backtest: &str,
        research: &str,
    ) -> Result<Self, String> {
        let cfg = SweepConfig::from_toml(sweep)?;
        // la grilla de la confluencia tiene que armarse con la config de hoy
        confluence_variants(&cfg, strategy, backtest)?;
        Ok(Self {
            cfg,
            strategy_toml: strategy.to_owned(),
            backtest_toml: backtest.to_owned(),
            project_trials: project_trials(research)?,
            running: AtomicUsize::new(0),
        })
    }
}

/// Respuesta: texto/JSON, o el stream.
pub enum SweepReply {
    Reply(Reply),
    Stream(SseBody),
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct SweepRequest {
    strategy: StrategyChoice,
    #[serde(default)]
    markets: Option<Vec<InstrumentId>>,
    #[serde(with = "decimal_str")]
    initial_equity: Decimal,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct DetailRequest {
    strategy: StrategyChoice,
    #[serde(default)]
    markets: Option<Vec<InstrumentId>>,
    #[serde(with = "decimal_str")]
    initial_equity: Decimal,
    instrument_id: InstrumentId,
    variant: usize,
}

#[derive(Debug, Clone, Serialize)]
struct StrategyMeta {
    kind: &'static str,
    label: String,
}

/// Lo que se va a correr.
struct Plan {
    strategy: StrategyMeta,
    variants: Vec<Variant>,
    markets: Vec<InstrumentId>,
    initial_equity: Decimal,
    dsr_trials: u32,
}

fn plan(
    replay: &BacktestReplayDeps,
    deps: &SweepDeps,
    strategy: StrategyChoice,
    markets: Option<Vec<InstrumentId>>,
    initial_equity: Decimal,
) -> Result<Plan, Reply> {
    if initial_equity <= Decimal::ZERO {
        return Err(text(400, "initial_equity tiene que ser mayor que 0"));
    }
    let markets = markets.unwrap_or_else(|| deps.cfg.default_markets.clone());
    let mut seen = markets.clone();
    seen.sort();
    seen.dedup();
    if markets.is_empty() || seen.len() != markets.len() || markets.len() > deps.cfg.max_markets {
        return Err(text(
            422,
            &format!("entre 1 y {} mercados, sin repetir", deps.cfg.max_markets),
        ));
    }
    for id in &markets {
        let known = replay
            .lab_catalog
            .markets
            .iter()
            .any(|m| &m.instrument_id == id);
        if !known || !runnable(replay, id) {
            return Err(text(
                404,
                &format!("{id} no tiene velas de futuros que se puedan correr"),
            ));
        }
    }
    let (strategy, variants) = match strategy {
        StrategyChoice::Engine {
            id: EngineStrategy::Confluence,
        } => (
            StrategyMeta {
                kind: "engine",
                label: CONFLUENCE_LABEL.to_owned(),
            },
            confluence_variants(&deps.cfg, &deps.strategy_toml, &deps.backtest_toml)
                .map_err(internal)?,
        ),
        StrategyChoice::Lab { spec } => {
            let spec: StrategySpec = *spec;
            let blocks: Vec<&str> = spec.entry.iter().map(|b| b.kind.as_str()).collect();
            (
                StrategyMeta {
                    kind: "lab",
                    label: format!("Laboratorio: {}", blocks.join(" + ")),
                },
                lab_variants(&spec, &deps.cfg, &replay.lab_catalog),
            )
        }
    };
    let planned = u32::try_from(variants.len() * markets.len()).unwrap_or(u32::MAX);
    Ok(Plan {
        strategy,
        variants,
        markets,
        initial_equity,
        dsr_trials: deps.project_trials.saturating_add(planned),
    })
}

/// Un mercado cargado y preparado.
struct Loaded {
    id: InstrumentId,
    prepared: Prepared,
    setup: Setup,
    session: Session,
    split: DataSplit,
    from: DateTime<Utc>,
    to: DateTime<Utc>,
}

impl Loaded {
    fn inputs(&self) -> MarketInputs<'_> {
        MarketInputs {
            instrument_id: &self.id,
            prepared: &self.prepared,
            session: &self.session,
            setup: &self.setup,
            from: self.from,
            to: self.to,
            split: &self.split,
        }
    }
}

/// Velas del período de investigación (`period_days` hasta el fuera de muestra, más el
/// calentamiento), preparadas, y el `Setup` con sus tasas guardadas. `Err` con el motivo.
async fn load<S: ReplayStore>(
    store: &S,
    replay: &BacktestReplayDeps,
    cfg: &SweepConfig,
    id: &InstrumentId,
    equity: Decimal,
) -> Result<Loaded, String> {
    let (_, split) = split_of(store, replay, id).await.map_err(|r| r.body)?;
    let to = split.out_of_sample.start;
    let from = to - TimeDelta::days(i64::from(cfg.period_days));
    let warmup = from - TimeDelta::days(i64::from(cfg.warmup_days));
    let m15 = store.candles(id, Timeframe::M15, warmup, to).await?;
    let h1 = store.candles(id, Timeframe::H1, warmup, to).await?;
    let prepared = prepare_futures(
        id,
        &m15,
        &h1,
        &replay.calendar,
        &replay.validation,
        &replay.window,
        &replay.sources,
    )?;
    let (setup, _) = setup_for(store, replay, id, equity, to, &prepared.rolls)
        .await
        .map_err(|r| r.body)?;
    let session = replay
        .calendar
        .session_for(id)
        .ok_or_else(|| format!("{id}: sin bolsa en el calendario"))?
        .clone();
    Ok(Loaded {
        id: id.clone(),
        prepared,
        setup,
        session,
        split,
        from,
        to,
    })
}

/// Un mensaje del stream (`backtest_sweep.v1`).
#[derive(Serialize)]
#[serde(tag = "type", rename_all = "snake_case")]
enum Event<'a> {
    Start {
        strategy: &'a StrategyMeta,
        account_currency: String,
        #[serde(with = "decimal_str")]
        initial_equity: Decimal,
        markets: &'a [InstrumentId],
        variants: Vec<&'a VariantDef>,
        n_planned: usize,
        dsr_trials: u32,
        notes: Vec<String>,
    },
    Market {
        instrument_id: &'a InstrumentId,
        #[serde(with = "utc_z")]
        from: DateTime<Utc>,
        #[serde(with = "utc_z")]
        to: DateTime<Utc>,
        #[serde(with = "utc_z")]
        holdout_start: DateTime<Utc>,
        suspicious_candles: usize,
        rolls: usize,
    },
    MarketError {
        instrument_id: &'a InstrumentId,
        message: String,
    },
    Curve {
        instrument_id: &'a InstrumentId,
        variant: usize,
        points: &'a [CurvePoint],
    },
    Variant {
        instrument_id: &'a InstrumentId,
        variant: usize,
        metrics: &'a VariantMetrics,
    },
    VariantSkipped {
        instrument_id: &'a InstrumentId,
        variant: usize,
        reason: String,
    },
    Done {
        summary: &'a Summary,
    },
}

fn sse(e: &Event) -> Bytes {
    let data = serde_json::to_string(e).unwrap_or_else(|_| "{}".into());
    Bytes::from(format!("data: {data}\n\n"))
}

fn notes(replay: &BacktestReplayDeps, cfg: &SweepConfig) -> Vec<String> {
    vec![
        format!(
            "Velas guardadas de {}, los {} días antes del fuera de muestra de cada mercado. Los \
             costos usan el spread de config, no uno medido.",
            replay.sources.futures_label, cfg.period_days
        ),
        "Cada variante pasa por el módulo de riesgo (stop obligatorio) y paga spread, slippage, \
         comisión y financiación (swap), menos lo que la base del futuro ya descontó."
            .into(),
        "Sin filtro de spread ni de noticias: no hay spread medido ni noticias guardadas para \
         estas fechas."
            .into(),
        "Exploratorio: no elige ni cambia parámetros, no vota y no gasta el presupuesto global. \
         La mejor curva es la mejor de muchas en muestra (sesgo de selección): no anticipa \
         resultados."
            .into(),
    ]
}

struct Guard(Arc<SweepDeps>);

impl Drop for Guard {
    fn drop(&mut self) {
        self.0.running.fetch_sub(1, Ordering::SeqCst);
    }
}

/// Atiende las tres rutas.
pub async fn respond_backtest_sweep<S>(
    store: &S,
    replay: &Arc<BacktestReplayDeps>,
    deps: &Arc<SweepDeps>,
    token: Option<&str>,
    req: HttpIn<'_>,
) -> SweepReply
where
    S: ReplayStore + Clone + Send + Sync + 'static,
{
    match (req.method, req.path) {
        ("GET", OPTIONS) => SweepReply::Reply(options(store, replay, deps).await),
        ("POST", ROUTE) => start(store, replay, deps, token, &req),
        ("POST", DETAIL) => SweepReply::Reply(detail(store, replay, deps, token, &req).await),
        (_, OPTIONS) => SweepReply::Reply(text(405, "solo GET")),
        (_, ROUTE | DETAIL) => SweepReply::Reply(text(405, "solo POST")),
        _ => SweepReply::Reply(text(404, "ruta desconocida")),
    }
}

#[derive(Serialize)]
struct OptionInstrument {
    instrument_id: InstrumentId,
    #[serde(with = "utc_z")]
    first_candle: DateTime<Utc>,
    #[serde(with = "utc_z")]
    holdout_start: DateTime<Utc>,
}

#[derive(Serialize)]
struct Options {
    period_days: u32,
    max_markets: usize,
    default_markets: Vec<InstrumentId>,
    max_variants: usize,
    source_label: String,
    instruments: Vec<OptionInstrument>,
}

async fn options<S: ReplayStore>(
    store: &S,
    replay: &BacktestReplayDeps,
    deps: &SweepDeps,
) -> Reply {
    let mut instruments = Vec::new();
    for m in replay
        .lab_catalog
        .markets
        .iter()
        .filter(|m| runnable(replay, &m.instrument_id))
    {
        match split_of(store, replay, &m.instrument_id).await {
            Ok((first, split)) => instruments.push(OptionInstrument {
                instrument_id: m.instrument_id.clone(),
                first_candle: first,
                holdout_start: split.out_of_sample.start,
            }),
            Err(r) if r.status == 409 => {}
            Err(r) => return r,
        }
    }
    json(&Options {
        period_days: deps.cfg.period_days,
        max_markets: deps.cfg.max_markets,
        default_markets: deps.cfg.default_markets.clone(),
        max_variants: deps.cfg.max_variants,
        source_label: replay.sources.futures_label.clone(),
        instruments,
    })
}

fn parse<T: for<'de> Deserialize<'de>>(
    token: Option<&str>,
    req: &HttpIn,
    max: usize,
) -> Result<T, Reply> {
    if let Some(refused) = write_guard(token, req, max) {
        return Err(refused);
    }
    serde_json::from_slice(req.body).map_err(|e| text(400, &format!("no es un pedido válido: {e}")))
}

fn start<S>(
    store: &S,
    replay: &Arc<BacktestReplayDeps>,
    deps: &Arc<SweepDeps>,
    token: Option<&str>,
    req: &HttpIn,
) -> SweepReply
where
    S: ReplayStore + Clone + Send + Sync + 'static,
{
    let r: SweepRequest = match parse(token, req, deps.cfg.max_body_bytes) {
        Ok(r) => r,
        Err(reply) => return SweepReply::Reply(reply),
    };
    let p = match plan(replay, deps, r.strategy, r.markets, r.initial_equity) {
        Ok(p) => p,
        Err(reply) => return SweepReply::Reply(reply),
    };
    if deps.running.fetch_add(1, Ordering::SeqCst) >= deps.cfg.max_running {
        deps.running.fetch_sub(1, Ordering::SeqCst);
        return SweepReply::Reply(text(
            503,
            "ya hay un barrido corriendo: esperá a que termine",
        ));
    }
    let guard = Guard(deps.clone());
    let (tx, rx) = mpsc::channel(64);
    tokio::spawn(run(
        store.clone(),
        replay.clone(),
        deps.clone(),
        p,
        tx,
        guard,
    ));
    SweepReply::Stream(SseBody::new(rx))
}

/// El barrido: carga los mercados, corre las variantes intercalando mercados con `workers` hilos
/// y manda cada resultado apenas sale. Si el cliente se va, deja de lanzar corridas.
async fn run<S: ReplayStore>(
    store: S,
    replay: Arc<BacktestReplayDeps>,
    deps: Arc<SweepDeps>,
    p: Plan,
    tx: mpsc::Sender<Bytes>,
    _guard: Guard,
) {
    let send = |e: Event| {
        let tx = tx.clone();
        let b = sse(&e);
        async move { tx.send(b).await.is_ok() }
    };
    let start = Event::Start {
        strategy: &p.strategy,
        account_currency: replay
            .instruments
            .account_currency
            .value()
            .map(ToString::to_string)
            .unwrap_or_default(),
        initial_equity: p.initial_equity,
        markets: &p.markets,
        variants: p.variants.iter().map(|v| &v.def).collect(),
        n_planned: p.variants.len() * p.markets.len(),
        dsr_trials: p.dsr_trials,
        notes: notes(&replay, &deps.cfg),
    };
    if !send(start).await {
        return;
    }
    let mut loaded = Vec::new();
    for id in &p.markets {
        let event = match load(&store, &replay, &deps.cfg, id, p.initial_equity).await {
            Ok(m) => {
                let e = sse(&Event::Market {
                    instrument_id: id,
                    from: m.from,
                    to: m.to,
                    holdout_start: m.split.out_of_sample.start,
                    suspicious_candles: m.prepared.suspicious,
                    rolls: m.prepared.rolls.len(),
                });
                loaded.push(m);
                e
            }
            Err(message) => sse(&Event::MarketError {
                instrument_id: id,
                message,
            }),
        };
        if tx.send(event).await.is_err() {
            return;
        }
    }
    let loaded = Arc::new(loaded);
    let variants = Arc::new(p.variants);
    let jobs: Vec<(usize, usize)> = (0..variants.len())
        .flat_map(|v| (0..loaded.len()).map(move |m| (m, v)))
        .collect();
    let mut pending = jobs.into_iter();
    let mut set = JoinSet::new();
    let mut outcomes = Vec::new();
    let launch = |set: &mut JoinSet<_>, (m, v): (usize, usize)| {
        let (loaded, variants, replay, deps) = (
            loaded.clone(),
            variants.clone(),
            replay.clone(),
            deps.clone(),
        );
        let (equity, trials) = (p.initial_equity, p.dsr_trials);
        set.spawn_blocking(move || {
            let ctx = SweepContext {
                catalog: &replay.lab_catalog,
                strategy_toml: &deps.strategy_toml,
                backtest_toml: &deps.backtest_toml,
                dsr_trials: trials,
            };
            let r = run_variant(&loaded[m].inputs(), &variants[v], &ctx)
                .map(|run| summarize(&run, equity, trials, deps.cfg.curve_points));
            (m, v, r)
        });
    };
    for job in pending.by_ref().take(deps.cfg.workers) {
        launch(&mut set, job);
    }
    while let Some(done) = set.join_next().await {
        let Ok((m, v, result)) = done else {
            continue;
        };
        let id = &loaded[m].id;
        let mut msgs = Vec::new();
        match result {
            Ok((curve, metrics)) => {
                for chunk in curve.chunks(deps.cfg.chunk_points) {
                    msgs.push(sse(&Event::Curve {
                        instrument_id: id,
                        variant: v,
                        points: chunk,
                    }));
                }
                msgs.push(sse(&Event::Variant {
                    instrument_id: id,
                    variant: v,
                    metrics: &metrics,
                }));
                outcomes.push(Outcome {
                    instrument_id: id.clone(),
                    variant: v,
                    metrics,
                });
            }
            Err(reason) => msgs.push(sse(&Event::VariantSkipped {
                instrument_id: id,
                variant: v,
                reason,
            })),
        }
        for b in msgs {
            if tx.send(b).await.is_err() {
                return;
            }
        }
        if let Some(job) = pending.next() {
            launch(&mut set, job);
        }
    }
    let (from, to) = (
        loaded.iter().map(|m| m.from).min(),
        loaded.iter().map(|m| m.to).max(),
    );
    let ids: Vec<InstrumentId> = loaded.iter().map(|m| m.id.clone()).collect();
    let now = Utc::now().date_naive();
    let s = summary(
        &outcomes,
        variants.len() * p.markets.len(),
        p.dsr_trials,
        &p.strategy.label,
        &ids,
        from.map_or(now, |d| d.date_naive()),
        to.map_or(now, |d| d.date_naive()),
        now,
    );
    let _ = tx.send(sse(&Event::Done { summary: &s })).await;
}

#[derive(Serialize)]
struct Costs {
    #[serde(with = "decimal_str::signed")]
    spread_slippage: Decimal,
    #[serde(with = "decimal_str")]
    commission: Decimal,
    #[serde(with = "decimal_str::signed")]
    funding: Decimal,
    #[serde(with = "decimal_str::signed")]
    total: Decimal,
}

#[derive(Serialize)]
struct DetailTrade {
    id: usize,
    side: String,
    #[serde(with = "utc_z")]
    entry_at: DateTime<Utc>,
    #[serde(with = "utc_z")]
    closed_at: DateTime<Utc>,
    #[serde(with = "decimal_str")]
    entry_price: Decimal,
    exit_reason: String,
    #[serde(with = "decimal_str::signed")]
    net_pnl_account: Decimal,
    #[serde(with = "decimal_str::signed_option")]
    r_multiple: Option<Decimal>,
    costs: Costs,
}

#[derive(Serialize)]
struct Detail {
    instrument_id: InstrumentId,
    variant: VariantDef,
    #[serde(with = "utc_z")]
    from: DateTime<Utc>,
    #[serde(with = "utc_z")]
    to: DateTime<Utc>,
    #[serde(with = "utc_z")]
    holdout_start: DateTime<Utc>,
    account_currency: String,
    #[serde(with = "decimal_str")]
    initial_equity: Decimal,
    dsr_trials: u32,
    metrics: VariantMetrics,
    equity: Vec<cfds_backtest::sweep::DetailPoint>,
    trades: Vec<DetailTrade>,
    costs: Costs,
    rejected: std::collections::BTreeMap<String, usize>,
    selection_bias_label: String,
    notes: Vec<String>,
}

async fn detail<S>(
    store: &S,
    replay: &Arc<BacktestReplayDeps>,
    deps: &Arc<SweepDeps>,
    token: Option<&str>,
    req: &HttpIn<'_>,
) -> Reply
where
    S: ReplayStore + Clone + Send + Sync + 'static,
{
    let r: DetailRequest = match parse(token, req, deps.cfg.max_body_bytes) {
        Ok(r) => r,
        Err(reply) => return reply,
    };
    let p = match plan(replay, deps, r.strategy, r.markets, r.initial_equity) {
        Ok(p) => p,
        Err(reply) => return reply,
    };
    if !p.markets.contains(&r.instrument_id) {
        return text(422, "ese mercado no es del barrido");
    }
    let Some(variant) = p.variants.get(r.variant).cloned() else {
        return text(404, "no existe esa variante");
    };
    let m = match load(store, replay, &deps.cfg, &r.instrument_id, p.initial_equity).await {
        Ok(m) => m,
        Err(e) => return text(409, &e),
    };
    let (replay2, deps2, trials, equity) =
        (replay.clone(), deps.clone(), p.dsr_trials, p.initial_equity);
    let def = variant.def.clone();
    let joined = tokio::task::spawn_blocking(move || {
        let ctx = SweepContext {
            catalog: &replay2.lab_catalog,
            strategy_toml: &deps2.strategy_toml,
            backtest_toml: &deps2.backtest_toml,
            dsr_trials: trials,
        };
        let run = run_variant(&m.inputs(), &variant, &ctx)?;
        let (_, metrics) = summarize(&run, equity, trials, 2);
        let curve = detail_curve(&run, deps2.cfg.detail_points);
        Ok::<_, String>((m, run, metrics, curve))
    })
    .await;
    let (m, run, metrics, equity_curve) = match joined {
        Ok(Ok(x)) => x,
        Ok(Err(e)) => return text(409, &e),
        Err(e) => return internal(e.to_string()),
    };
    let t = &run.timeline;
    let mut total = Costs {
        spread_slippage: Decimal::ZERO,
        commission: Decimal::ZERO,
        funding: Decimal::ZERO,
        total: Decimal::ZERO,
    };
    let trades = t
        .trades
        .iter()
        .map(|x| {
            total.spread_slippage += x.costs.spread_slippage;
            total.commission += x.costs.commission;
            total.funding += x.costs.funding;
            total.total += x.costs.total;
            DetailTrade {
                id: x.id,
                side: x.side.clone(),
                entry_at: x.entry_at,
                closed_at: x.closed_at,
                entry_price: x.entry_price,
                exit_reason: x
                    .exits
                    .last()
                    .map_or("end_of_data".into(), |e| e.reason.clone()),
                net_pnl_account: x.net_pnl_account.round_dp(2),
                r_multiple: x.r_multiple.map(|r| r.round_dp(3)),
                costs: Costs {
                    spread_slippage: x.costs.spread_slippage.round_dp(2),
                    commission: x.costs.commission.round_dp(2),
                    funding: x.costs.funding.round_dp(2),
                    total: x.costs.total.round_dp(2),
                },
            }
        })
        .collect();
    let round = |c: Costs| Costs {
        spread_slippage: c.spread_slippage.round_dp(2),
        commission: c.commission.round_dp(2),
        funding: c.funding.round_dp(2),
        total: c.total.round_dp(2),
    };
    let n = p.variants.len() * p.markets.len();
    json(&Detail {
        instrument_id: m.id.clone(),
        variant: def,
        from: m.from,
        to: m.to,
        holdout_start: m.split.out_of_sample.start,
        account_currency: replay
            .instruments
            .account_currency
            .value()
            .map(ToString::to_string)
            .unwrap_or_default(),
        initial_equity: p.initial_equity,
        dsr_trials: p.dsr_trials,
        metrics,
        equity: equity_curve,
        trades,
        costs: round(total),
        rejected: t.rejected.clone(),
        selection_bias_label: cfds_backtest::sweep::selection_bias_label(n),
        notes: notes(replay, &deps.cfg),
    })
}
