//! Barrido de variantes (#1028) sobre series sintéticas: la config, la grilla (la base primero,
//! tope parejo, determinista), las variantes de una spec y de la confluencia, cada corrida por el
//! backtest de siempre (riesgo y costos), sin look-ahead (cortar la serie no cambia la curva ya
//! dibujada), determinismo, bordes (gaps, sin datos, apalancamiento máximo, capital mínimo), el
//! resumen con su etiqueta de sesgo de selección y los contratos. Nunca la base real.

use std::path::PathBuf;

use cfds_backtest::lab::{LabConfig, StrategySpec, catalog};
use cfds_backtest::replay::Prepared;
use cfds_backtest::sweep::{
    MarketInputs, Outcome, SweepConfig, SweepContext, VariantPlan, confluence_variants,
    detail_curve, grid, lab_variants, project_trials, run_variant, summarize, summary,
};
use cfds_backtest::{BacktestConfig, Commission, FundingRates, InstrumentCosts, ParamFile, Setup};
use cfds_core::{Candle, InstrumentId, Timeframe};
use cfds_indicators::TrendConfig;
use cfds_liquidity::LiquidityConfig;
use cfds_market_data::{Catalog, DataSplit, ExchangeCalendar, Period, Session};
use cfds_patterns::PatternsConfig;
use cfds_risk::{InstrumentLimits, RiskConfig};
use cfds_strategy::{Configs, StrategyConfig};
use chrono::{DateTime, NaiveDate, NaiveTime, TimeDelta, Utc};
use rust_decimal::{Decimal, dec};
use serde_json::{Value, json};

macro_rules! cfg {
    ($f:literal) => {
        include_str!(concat!("../../../../config/", $f))
    };
}

fn us500() -> InstrumentId {
    "US500".parse().unwrap()
}

fn utc(s: &str) -> DateTime<Utc> {
    s.parse().unwrap()
}

fn session() -> Session {
    let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../../config");
    let catalog = Catalog::from_toml(cfg!("instruments.toml")).unwrap();
    let cal = ExchangeCalendar::load(&dir, catalog.exchange_map()).unwrap();
    cal.session_for(&us500()).unwrap().clone()
}

fn setup() -> Setup {
    Setup {
        instrument: us500(),
        strategy: Configs {
            patterns: PatternsConfig::from_toml(cfg!("patterns.toml")).unwrap(),
            liquidity: LiquidityConfig::from_toml(cfg!("liquidity.toml")).unwrap(),
            trend: TrendConfig::from_toml(cfg!("indicators.toml")).unwrap(),
            strategy: StrategyConfig::from_toml(cfg!("strategy.toml")).unwrap(),
        },
        risk: RiskConfig::from_toml(cfg!("risk.toml")).unwrap(),
        limits: InstrumentLimits {
            max_leverage: dec!(10),
            margin_pct: dec!(5),
            min_deal_size: Some(dec!(0.0001)),
        },
        costs: InstrumentCosts {
            spread: dec!(1),
            tick: dec!(0.1),
            commission: Commission::None,
            funding_admin_fee_pct: dec!(2.5),
            funding_day_count: dec!(360),
        },
        backtest: BacktestConfig::from_toml(cfg!("backtest.toml")).unwrap(),
        initial_equity: dec!(1000),
        account_to_instrument: cfds_backtest::AccountFx::Same,
        funding_rates: FundingRates::Constant(dec!(1.1)),
        funding_cutoff: NaiveTime::from_hms_opt(23, 0, 0).unwrap(),
        funding_tz: chrono_tz::Europe::Madrid,
        futures_basis: None,
        day_tz: chrono_tz::Europe::Madrid,
    }
}

/// Un paseo al azar con tendencias alternadas (el de `tests/replay.rs`).
fn random_walk(n: usize, seed: u64) -> Vec<Candle> {
    let mut state = seed;
    let mut next = move |m: i64| -> i64 {
        state = state
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1_442_695_040_888_963_407);
        ((state >> 33) % m as u64) as i64
    };
    let t0 = utc("2026-01-05T00:00:00Z");
    let mut close = dec!(1000);
    (0..n)
        .map(|i| {
            let drift = if (i / 150) % 2 == 0 { 1 } else { -1 };
            let open = close;
            close = open + Decimal::new(next(41) - 20 + drift * 2, 1);
            let (up, down) = (Decimal::new(next(25), 1), Decimal::new(next(25), 1));
            Candle {
                instrument_id: us500(),
                timeframe: Timeframe::M15,
                start: t0 + TimeDelta::minutes(15 * i as i64),
                open,
                high: open.max(close) + up,
                low: open.min(close) - down,
                close,
                volume: None,
            }
        })
        .collect()
}

fn prepared(m15: Vec<Candle>) -> Prepared {
    let n = m15.len();
    let h1 = m15
        .chunks_exact(4)
        .map(|g| Candle {
            instrument_id: us500(),
            timeframe: Timeframe::H1,
            start: g[0].start,
            open: g[0].open,
            high: g.iter().map(|c| c.high).max().unwrap(),
            low: g.iter().map(|c| c.low).min().unwrap(),
            close: g[3].close,
            volume: None,
        })
        .collect();
    Prepared {
        entries: vec![true; n],
        force_close: vec![false; n],
        data_errors: Vec::new(),
        suspicious: 0,
        rolls: Vec::new(),
        m15,
        h1,
    }
}

fn split() -> DataSplit {
    DataSplit {
        windows: Vec::new(),
        out_of_sample: Period {
            start: utc("2027-01-01T00:00:00Z"),
            end: utc("2028-01-01T00:00:00Z"),
        },
    }
}

fn lab_catalog() -> cfds_backtest::lab::StrategyCatalog {
    catalog(
        &LabConfig::from_toml(cfg!("lab.toml")).unwrap(),
        &RiskConfig::from_toml(cfg!("risk.toml")).unwrap(),
        [us500()],
    )
    .unwrap()
}

fn spec() -> StrategySpec {
    serde_json::from_value(json!({
        "catalog_version": 1,
        "market": { "instrument_id": "US500", "source": "futures", "timeframe": "15m" },
        "direction": "both",
        "entry": [{ "type": "ma_cross", "params": { "average": "ema", "fast": 5, "slow": 20 } }],
        "filters": [],
        "stop": { "type": "atr", "params": { "period": 14, "k": "1.5" } },
        "exit": { "type": "time_target", "params": { "max_candles": 8, "target_r": "2" } },
        "risk_pct": "0.5",
        "cost_multiplier": "1",
        "period": { "from": "2026-01-05T00:00:00Z", "to": "2026-03-01T00:00:00Z" },
        "mode": "exploratory"
    }))
    .unwrap()
}

fn sweep_cfg() -> SweepConfig {
    SweepConfig::from_toml(cfg!("backtest_sweep.toml")).unwrap()
}

const N: usize = 3000;
const FROM: usize = 400;

struct World {
    p: Prepared,
    session: Session,
    setup: Setup,
    split: DataSplit,
    catalog: cfds_backtest::lab::StrategyCatalog,
}

impl World {
    fn new(m15: Vec<Candle>, setup: Setup) -> Self {
        Self {
            p: prepared(m15),
            session: session(),
            setup,
            split: split(),
            catalog: lab_catalog(),
        }
    }
    fn market(&self, from: DateTime<Utc>, to: DateTime<Utc>) -> MarketInputs<'_> {
        MarketInputs {
            instrument_id: &self.setup.instrument,
            prepared: &self.p,
            session: &self.session,
            setup: &self.setup,
            from,
            to,
            split: &self.split,
        }
    }
    fn ctx(&self) -> SweepContext<'_> {
        SweepContext {
            catalog: &self.catalog,
            strategy_toml: cfg!("strategy.toml"),
            backtest_toml: cfg!("backtest.toml"),
            dsr_trials: 400,
        }
    }
}

fn walk() -> Vec<Candle> {
    random_walk(N, 7)
}

#[test]
fn config_is_valid_and_never_sweeps_risk() {
    let c = sweep_cfg();
    assert!(c.max_variants >= 2 && c.default_markets.len() <= c.max_markets);
    assert!(c.confluence.iter().all(|a| a.file != ParamFile::Risk));
    let text = cfg!("backtest_sweep.toml");
    let risky = format!(
        "{text}\n[[confluence]]\nfile = \"risk.toml\"\nkey = \"stop_distance.max_atr\"\nvalues = [\"3\"]\n"
    );
    assert!(
        SweepConfig::from_toml(&risky)
            .unwrap_err()
            .contains("riesgo")
    );
    assert!(
        SweepConfig::from_toml(&text.replace(
            &format!("max_variants = {}", c.max_variants),
            "max_variants = 1"
        ))
        .is_err()
    );
    assert!(SweepConfig::from_toml(&text.replace("period_days = 730", "period_days = 0")).is_err());
    assert!(SweepConfig::from_toml(&format!("{text}\nextra = 1\n")).is_err());
    assert!(project_trials(cfg!("research.toml")).unwrap() >= 344);
}

#[test]
fn grid_keeps_base_first_caps_evenly_and_is_deterministic() {
    let all = grid(&[3, 3, 3], 100);
    assert_eq!(all.len(), 27);
    assert_eq!(all[0], vec![0, 0, 0]);
    let capped = grid(&[3, 3, 3, 3, 3], 10);
    assert_eq!(capped.len(), 10);
    assert_eq!(capped[0], vec![0; 5]);
    let mut uniq = capped.clone();
    uniq.sort();
    uniq.dedup();
    assert_eq!(uniq.len(), 10, "sin repetidos");
    assert_eq!(capped, grid(&[3, 3, 3, 3, 3], 10));
    assert_eq!(grid(&[], 5), vec![Vec::<usize>::new()]);
}

#[test]
fn lab_variants_round_clamp_and_start_with_the_spec() {
    let (s, cfg, cat) = (spec(), sweep_cfg(), lab_catalog());
    let vs = lab_variants(&s, &cfg, &cat);
    assert!(vs.len() > 1 && vs.len() <= cfg.max_variants);
    assert!(vs[0].def.base);
    assert_eq!(vs[0].plan, VariantPlan::Lab(Box::new(s.clone())));
    for (k, v) in vs.iter().enumerate() {
        assert_eq!(v.def.id, k);
        assert_eq!(v.def.base, k == 0);
        let VariantPlan::Lab(x) = &v.plan else {
            panic!("no es del laboratorio")
        };
        // fast 5 × 0.8 = 4 y × 1.25 = 6.25 → 6: enteros redondeados
        let fast = &x.entry[0].params["fast"];
        assert!(
            [4, 5, 6]
                .map(cfds_backtest::lab::spec::ParamValue::Integer)
                .contains(fast)
        );
        // lo que no se barre queda igual
        assert_eq!(x.entry[0].params["average"], s.entry[0].params["average"]);
        assert_eq!(x.stop.params["period"], s.stop.params["period"]);
    }
    let keys: Vec<&str> = vs[0].def.params.iter().map(|p| p.key.as_str()).collect();
    assert!(keys.contains(&"ma_cross.fast") && keys.contains(&"atr.k"));
    assert!(!keys.contains(&"atr.period"));
}

#[test]
fn confluence_variants_start_with_config_values() {
    let cfg = sweep_cfg();
    let vs = confluence_variants(&cfg, cfg!("strategy.toml"), cfg!("backtest.toml")).unwrap();
    assert!(vs[0].def.base);
    assert_eq!(vs[0].plan, VariantPlan::Confluence(Vec::new()));
    assert!(vs.len() <= cfg.max_variants);
    let p = &vs[0].def.params;
    assert!(
        p.iter()
            .any(|x| x.key == "score.min_score" && x.base == "5")
    );
    assert!(confluence_variants(&cfg, "[score]\n", cfg!("backtest.toml")).is_err());
}

fn outcome(
    w: &World,
    v: &cfds_backtest::sweep::Variant,
) -> (
    Vec<cfds_backtest::sweep::CurvePoint>,
    cfds_backtest::sweep::VariantMetrics,
) {
    let m = w.market(w.p.m15[FROM].start, w.p.m15[N - 1].end());
    let run = run_variant(&m, v, &w.ctx()).unwrap();
    // capital realizado coherente y costos nunca en cero
    for t in &run.timeline.trades {
        assert!(t.costs.total > Decimal::ZERO);
        assert!(!t.stops.is_empty(), "stop obligatorio");
    }
    summarize(&run, dec!(1000), 400, 260)
}

#[test]
fn every_variant_runs_the_real_backtest_and_is_deterministic() {
    let w = World::new(walk(), setup());
    let cfg = sweep_cfg();
    let vs = lab_variants(&spec(), &cfg, &w.catalog);
    let mut traded = 0;
    for v in vs.iter().take(6) {
        let (curve, m) = outcome(&w, v);
        assert_eq!((curve.clone(), m.clone()), outcome(&w, v), "determinista");
        assert!(curve.len() >= 2 && curve.len() <= 260);
        assert!(curve.windows(2).all(|p| p[0].at < p[1].at));
        assert_eq!(curve.last().unwrap().equity, m.final_equity);
        assert!(m.max_drawdown >= Decimal::ZERO && m.max_drawdown < Decimal::ONE);
        traded += m.trades;
    }
    assert!(traded > 0, "las variantes operan");
    let conf = confluence_variants(&cfg, cfg!("strategy.toml"), cfg!("backtest.toml")).unwrap();
    let (_, base) = outcome(&w, &conf[0]);
    let (_, other) = outcome(&w, &conf[conf.len() - 1]);
    assert_eq!(base, outcome(&w, &conf[0]).1);
    // otra variante es otra corrida (al menos algo cambia, o las dos sin operaciones)
    assert!(base != other || base.trades == 0);
}

#[test]
fn cutting_the_series_never_changes_the_curve_already_drawn() {
    let full = walk();
    let v = &lab_variants(&spec(), &sweep_cfg(), &lab_catalog())[0];
    let a = World::new(full.clone(), setup());
    let b = World::new(full[..2000].to_vec(), setup());
    let from = full[FROM].start;
    let ra = run_variant(&a.market(from, full[N - 1].end()), v, &a.ctx()).unwrap();
    let rb = run_variant(&b.market(from, full[1999].end()), v, &b.ctx()).unwrap();
    // Hasta el último día completo del corte, el capital es el mismo vela por vela.
    let cut_day = full[1999].end().date_naive();
    for (k, at) in rb.ends.iter().enumerate() {
        if at.date_naive() < cut_day {
            assert_eq!(ra.timeline.equity[k], rb.timeline.equity[k], "vela {k}");
        }
    }
    let da = detail_curve(&ra, 10_000);
    let db = detail_curve(&rb, 10_000);
    for (x, y) in da.iter().zip(&db) {
        if y.at.date_naive() < cut_day {
            assert_eq!(x, y);
        }
    }
}

#[test]
fn gaps_and_missing_data_are_handled() {
    let mut m15 = walk();
    // un hueco de 200 velas (más de dos días) en el medio
    m15.drain(1200..1400);
    let w = World::new(m15, setup());
    let v = &lab_variants(&spec(), &sweep_cfg(), &w.catalog)[0];
    let n = w.p.m15.len();
    let run = run_variant(
        &w.market(w.p.m15[FROM].start, w.p.m15[n - 1].end()),
        v,
        &w.ctx(),
    );
    assert!(run.is_ok());
    // sin velas en el tramo: no se inventa nada
    let none = run_variant(
        &w.market(utc("2026-06-01T00:00:00Z"), utc("2026-07-01T00:00:00Z")),
        v,
        &w.ctx(),
    );
    assert!(none.is_err());
}

#[test]
fn risk_is_never_bypassed_max_leverage_and_tiny_capital() {
    let v = &lab_variants(&spec(), &sweep_cfg(), &lab_catalog())[0];
    // apalancamiento máximo casi cero: el riesgo rechaza o achica todo
    let mut s = setup();
    s.limits.max_leverage = dec!(0.001);
    s.limits.min_deal_size = Some(dec!(1));
    let w = World::new(walk(), s);
    let r = run_variant(
        &w.market(w.p.m15[FROM].start, w.p.m15[N - 1].end()),
        v,
        &w.ctx(),
    )
    .unwrap();
    let (_, m) = summarize(&r, dec!(1000), 400, 100);
    assert_eq!(m.trades, 0);
    assert!(m.rejected > 0, "las señales las rechaza el riesgo");
    assert_eq!(m.final_equity, dec!(1000));
    assert_eq!(m.win_rate, None);
    // capital mínimo (cerca de un margin call): tampoco opera por debajo del tamaño mínimo
    let mut s = setup();
    s.initial_equity = dec!(0.01);
    s.limits.min_deal_size = Some(dec!(1));
    let w = World::new(walk(), s);
    let r = run_variant(
        &w.market(w.p.m15[FROM].start, w.p.m15[N - 1].end()),
        v,
        &w.ctx(),
    )
    .unwrap();
    assert!(r.timeline.trades.is_empty());
}

fn metrics(ret: Decimal) -> cfds_backtest::sweep::VariantMetrics {
    cfds_backtest::sweep::VariantMetrics {
        trades: 3,
        final_equity: dec!(1000) * (Decimal::ONE + ret),
        total_return: ret,
        max_drawdown: dec!(0.1),
        win_rate: Some(dec!(0.5)),
        profit_factor: None,
        months: 12,
        sharpe_monthly: Some(0.1),
        dsr: Some(0.2),
        rejected: 0,
    }
}

#[test]
fn summary_ranks_labels_the_selection_bias_and_writes_a_descriptive_row() {
    let o = |id: &str, v, r| Outcome {
        instrument_id: id.parse().unwrap(),
        variant: v,
        metrics: metrics(r),
    };
    let outs = vec![
        o("US500", 0, dec!(0.02)),
        o("US100", 0, dec!(-0.05)),
        o("US500", 1, dec!(0.08)),
        o("US100", 1, dec!(0.02)),
    ];
    let d = |s: &str| s.parse::<NaiveDate>().unwrap();
    let s = summary(
        &outs,
        6,
        406,
        "Laboratorio: ma_cross",
        &["US500".parse().unwrap(), "US100".parse().unwrap()],
        d("2023-11-01"),
        d("2025-11-01"),
        d("2026-12-01"),
    );
    assert_eq!(s.n_tried, 4);
    let best = s.best.as_ref().unwrap();
    assert_eq!((best.instrument_id.as_str(), best.variant), ("US500", 1));
    assert!(best.label.contains("mejor de 4 variantes en muestra"));
    assert!(
        best.label
            .contains("sesgo de selección, no es una predicción")
    );
    let ranks: Vec<(String, usize)> = s
        .ranking
        .iter()
        .map(|r| (r.instrument_id.to_string(), r.variant))
        .collect();
    // empate en +2 %: primero US100 (orden del mercado)
    assert_eq!(
        ranks,
        [("US500", 1), ("US100", 1), ("US500", 0), ("US100", 0)].map(|(a, b)| (a.to_owned(), b))
    );
    let r = s.returns.as_ref().unwrap();
    assert_eq!(
        (r.min, r.median, r.max),
        (dec!(-0.05), dec!(0.02), dec!(0.08))
    );
    // la fila: 15 columnas del registro, descriptiva (no empieza con «programa»: no suma al N)
    let header = include_str!("../../../../docs/analysis/registro-de-resultados.csv")
        .lines()
        .next()
        .unwrap();
    let rd = csv_fields(&s.registry_row);
    assert_eq!(rd.len(), header.split(',').count());
    assert!(rd[2].starts_with("descriptivo"));
    assert!(rd[9].contains("sesgo de selección"));
    let empty = summary(
        &[],
        0,
        406,
        "x",
        &[],
        d("2024-01-01"),
        d("2025-01-01"),
        d("2026-12-01"),
    );
    assert!(empty.best.is_none() && empty.returns.is_none());
}

/// Campos de una línea CSV (comillas dobles con "" adentro).
fn csv_fields(line: &str) -> Vec<String> {
    let (mut out, mut cur, mut quoted, mut chars) =
        (Vec::new(), String::new(), false, line.chars().peekable());
    while let Some(c) = chars.next() {
        match (c, quoted) {
            ('"', true) if chars.peek() == Some(&'"') => {
                cur.push('"');
                chars.next();
            }
            ('"', _) => quoted = !quoted,
            (',', false) => out.push(std::mem::take(&mut cur)),
            _ => cur.push(c),
        }
    }
    out.push(cur);
    out
}

// --- contratos ---

fn contracts() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../../contracts")
}

struct Local;

impl jsonschema::Retrieve for Local {
    fn retrieve(
        &self,
        uri: &jsonschema::Uri<String>,
    ) -> Result<Value, Box<dyn std::error::Error + Send + Sync>> {
        let name = uri.as_str().rsplit('/').next().ok_or("uri sin archivo")?;
        let name = name.split('#').next().unwrap_or(name);
        Ok(serde_json::from_str(&std::fs::read_to_string(
            contracts().join(name),
        )?)?)
    }
}

const ID: &str =
    "https://github.com/AlexeiSouyris/CFDsTrader/contracts/backtest_sweep.v1.schema.json";

fn valid(def: &str, doc: &Value) -> bool {
    let schema = json!({ "$ref": format!("{ID}#/$defs/{def}") });
    let v = jsonschema::options()
        .with_retriever(Local)
        .build(&schema)
        .unwrap();
    let errors: Vec<String> = v.iter_errors(doc).map(|e| e.to_string()).collect();
    assert!(errors.is_empty(), "{def}: {errors:?}");
    true
}

#[test]
fn outputs_follow_the_contract() {
    let w = World::new(walk(), setup());
    let vs = lab_variants(&spec(), &sweep_cfg(), &w.catalog);
    let m = w.market(w.p.m15[FROM].start, w.p.m15[N - 1].end());
    let run = run_variant(&m, &vs[1], &w.ctx()).unwrap();
    let (curve, metrics) = summarize(&run, dec!(1000), 400, 260);
    assert!(valid(
        "variant_def",
        &serde_json::to_value(&vs[1].def).unwrap()
    ));
    assert!(valid("metrics", &serde_json::to_value(&metrics).unwrap()));
    for p in &curve {
        assert!(valid("curve_point", &serde_json::to_value(p).unwrap()));
    }
    let outs = vec![Outcome {
        instrument_id: us500(),
        variant: 1,
        metrics,
    }];
    let d = |s: &str| s.parse::<NaiveDate>().unwrap();
    let s = summary(
        &outs,
        1,
        401,
        "x",
        &[us500()],
        d("2024-01-01"),
        d("2025-01-01"),
        d("2026-12-01"),
    );
    assert!(valid("summary", &serde_json::to_value(&s).unwrap()));
    // el contrato rechaza una caída negativa
    let schema = json!({ "$ref": format!("{ID}#/$defs/metrics") });
    let v = jsonschema::options()
        .with_retriever(Local)
        .build(&schema)
        .unwrap();
    let mut m = serde_json::to_value(&outs[0].metrics).unwrap();
    m["max_drawdown"] = json!("-0.1");
    assert!(!v.is_valid(&m));
}
