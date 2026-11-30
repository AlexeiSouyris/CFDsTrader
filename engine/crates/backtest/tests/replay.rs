//! Backtest visual (#965): la línea de tiempo de la confluencia y de una spec del Laboratorio
//! sobre series sintéticas. Sin look-ahead (cada evento cae a más tardar al cierre de su vela, y
//! cortar la serie no cambia lo que ya pasó), costos nunca en cero, capital realizado coherente
//! con las operaciones, y el stop que se mueve después de TP1. Nunca la base real.

use std::path::PathBuf;

use cfds_backtest::lab::{LabConfig, StrategySpec, ValidSpec, catalog, validate_spec};
use cfds_backtest::replay::{
    EventKind, Prepared, ReplayInputs, ReplayStrategy, Timeline, timeline,
};
use cfds_backtest::{
    BacktestConfig, Commission, ExitConfig, FundingRates, InstrumentCosts, Setup, Trade, simulate,
};
use cfds_core::{Candle, InstrumentId, Timeframe};
use cfds_indicators::TrendConfig;
use cfds_liquidity::LiquidityConfig;
use cfds_market_data::{Catalog, DataSplit, ExchangeCalendar, Period, Session};
use cfds_patterns::PatternsConfig;
use cfds_risk::{InstrumentLimits, RiskConfig};
use cfds_strategy::{Configs, Side, StrategyConfig};
use chrono::{DateTime, NaiveTime, TimeDelta, Utc};
use rust_decimal::{Decimal, dec};
use serde_json::json;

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

fn bar(t0: DateTime<Utc>, i: usize, o: Decimal, h: Decimal, l: Decimal, c: Decimal) -> Candle {
    Candle {
        instrument_id: us500(),
        timeframe: Timeframe::M15,
        start: t0 + TimeDelta::minutes(15 * i as i64),
        open: o,
        high: h,
        low: l,
        close: c,
        volume: None,
    }
}

/// Un paseo al azar con tendencias alternadas (el mismo de `tests/runner.rs`).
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
            let up = Decimal::new(next(25), 1);
            let down = Decimal::new(next(25), 1);
            bar(
                t0,
                i,
                open,
                open.max(close) + up,
                open.min(close) - down,
                close,
            )
        })
        .collect()
}

fn resample_h1(m15: &[Candle]) -> Vec<Candle> {
    m15.chunks_exact(4)
        .map(|g| Candle {
            instrument_id: g[0].instrument_id.clone(),
            timeframe: Timeframe::H1,
            start: g[0].start,
            open: g[0].open,
            high: g.iter().map(|c| c.high).max().unwrap(),
            low: g.iter().map(|c| c.low).min().unwrap(),
            close: g[3].close,
            volume: None,
        })
        .collect()
}

/// La serie preparada, cortada en `n` velas de 15m (las de 1h, solo las que ya cerraron).
fn prepared(m15: &[Candle], n: usize) -> Prepared {
    let m15 = m15[..n].to_vec();
    let end = m15.last().unwrap().end();
    let h1 = resample_h1(&m15)
        .into_iter()
        .filter(|c| c.end() <= end)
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

fn lab_spec(timeframe: &str) -> ValidSpec {
    let doc = json!({
        "catalog_version": 1,
        "market": { "instrument_id": "US500", "source": "futures", "timeframe": timeframe },
        "direction": "both",
        "entry": [{ "type": "ma_cross", "params": { "average": "ema", "fast": 5, "slow": 20 } }],
        "filters": [],
        "stop": { "type": "atr", "params": { "period": 14, "k": "1.5" } },
        "exit": { "type": "time_target", "params": { "max_candles": 8, "target_r": "2" } },
        "risk_pct": "0.5",
        "cost_multiplier": "1",
        "period": { "from": "2026-01-05T00:00:00Z", "to": "2026-03-01T00:00:00Z" },
        "mode": "exploratory"
    });
    let c = catalog(
        &LabConfig::from_toml(cfg!("lab.toml")).unwrap(),
        &RiskConfig::from_toml(cfg!("risk.toml")).unwrap(),
        [us500()],
    )
    .unwrap();
    let split = DataSplit {
        windows: Vec::new(),
        out_of_sample: Period {
            start: utc("2027-01-01T00:00:00Z"),
            end: utc("2028-01-01T00:00:00Z"),
        },
    };
    let spec: StrategySpec = serde_json::from_value(doc).unwrap();
    validate_spec(&spec, &c, &split).unwrap()
}

const N: usize = 3000;
/// Primera vela que se muestra: antes, calentamiento.
const FROM: usize = 400;

fn run(strategy: ReplayStrategy, m15: &[Candle], n: usize) -> Timeline {
    let p = prepared(m15, n);
    let s = setup();
    let session = session();
    timeline(&ReplayInputs {
        strategy,
        prepared: &p,
        session: &session,
        setup: &s,
        from: m15[FROM].start,
        to: m15[n - 1].end(),
    })
    .unwrap()
}

/// Lo que vale para toda línea de tiempo.
fn invariants(t: &Timeline) {
    let n = t.candles.len();
    assert_eq!(n, N - FROM);
    assert_eq!(t.equity.len(), n);
    for l in &t.lines {
        assert_eq!(l.values.len(), n, "{}", l.id);
    }
    for b in &t.bands {
        assert_eq!(b.values.len(), n, "{}", b.id);
    }
    // Ningún evento se conoce después del cierre de su vela.
    for e in &t.events {
        let c = &t.candles[e.index];
        assert!(
            e.at <= c.start + TimeDelta::minutes(15),
            "{:?} en {} después del cierre de su vela",
            e.kind,
            e.at
        );
        assert!(e.at >= c.start, "{:?} antes de su vela", e.kind);
    }
    let mut equity = dec!(1000);
    for (k, tr) in t.trades.iter().enumerate() {
        assert_eq!(tr.id, k);
        // Decisión al cierre de t, entrada en t + 1, stop obligatorio.
        assert_eq!(tr.entry_index, tr.signal_index + 1);
        assert!(tr.close_index >= tr.entry_index);
        assert!(!tr.stops.is_empty());
        assert_eq!(tr.stops[0].index, tr.entry_index);
        // Los costos nunca son cero.
        assert!(tr.costs.total > Decimal::ZERO, "operación {k} sin costos");
        assert!(tr.costs.spread_slippage > Decimal::ZERO);
        assert_eq!(
            tr.costs.total.round_dp(12),
            (tr.costs.spread_slippage + tr.costs.commission + tr.costs.funding).round_dp(12)
        );
        assert_eq!(
            tr.exits.iter().map(|e| e.fraction).sum::<Decimal>(),
            dec!(1)
        );
        let kinds: Vec<EventKind> = t
            .events
            .iter()
            .filter(|e| e.trade == k)
            .map(|e| e.kind)
            .collect();
        assert_eq!(kinds.first(), Some(&EventKind::Signal));
        assert_eq!(kinds.last(), Some(&EventKind::Exit));
        equity += tr.net_pnl_account;
    }
    assert_eq!(t.final_equity, equity);
    assert_eq!(t.equity.last(), Some(&t.final_equity));
    // El capital realizado cambia solo en las velas donde cierra una operación.
    for k in 1..n {
        if t.equity[k] != t.equity[k - 1] {
            assert!(t.trades.iter().any(|tr| tr.close_index == k));
        }
    }
}

/// Cortar la serie en `cut` velas no cambia nada de lo anterior: velas, líneas, bandas, las
/// operaciones ya cerradas y el capital hasta la vela anterior al corte.
fn same_past(full: &Timeline, cut: &Timeline) {
    let k = cut.candles.len();
    assert_eq!(cut.candles[..], full.candles[..k]);
    for (a, b) in cut.lines.iter().zip(&full.lines) {
        assert_eq!(a.values[..], b.values[..k], "{}", a.id);
    }
    for (a, b) in cut.bands.iter().zip(&full.bands) {
        assert_eq!(a.values[..], b.values[..k], "{}", a.id);
    }
    let closed_before = |tr: &&cfds_backtest::replay::ReplayTrade| tr.close_index + 1 < k;
    let full_closed: Vec<_> = full.trades.iter().filter(closed_before).collect();
    let cut_closed: Vec<_> = cut.trades.iter().filter(closed_before).collect();
    assert_eq!(cut_closed, full_closed);
    // Lo que el corte dejó abierto se cerró al final de los datos, nunca antes.
    for tr in cut.trades.iter().filter(|t| t.open_at_end) {
        assert_eq!(tr.close_index, k - 1);
    }
    assert_eq!(cut.equity[..k - 1], full.equity[..k - 1]);
}

#[test]
fn the_engine_strategy_replays_without_looking_ahead() {
    let m15 = random_walk(N, 11);
    let full = run(ReplayStrategy::Confluence, &m15, N);
    assert!(
        full.trades.len() > 3,
        "solo {} operaciones",
        full.trades.len()
    );
    invariants(&full);
    assert_eq!(full.lines[0].id, "sma");
    assert_eq!(full.bands[0].id, "trend_1h");
    // Nada se decide en el calentamiento: la primera señal es en el tramo.
    assert!(
        full.trades
            .iter()
            .all(|t| t.signal_index < full.candles.len())
    );
    for cut in [FROM + 500, FROM + 1300, N - 200] {
        let c = run(ReplayStrategy::Confluence, &m15, cut);
        same_past(&full, &c);
    }
}

#[test]
fn a_lab_spec_replays_without_looking_ahead_in_15m_and_1h() {
    let m15 = random_walk(N, 7);
    for tf in ["15m", "1h"] {
        let spec = lab_spec(tf);
        let full = run(ReplayStrategy::Lab(&spec), &m15, N);
        assert!(full.trades.len() > 3, "{tf}: solo {}", full.trades.len());
        invariants(&full);
        // Las dos medias del cruce, con calentamiento al principio.
        assert_eq!(full.lines.len(), 2);
        assert!(full.lines[1].label.starts_with("EMA 20"));
        assert!(full.bands.is_empty());
        // Objetivo en R desde la entrada: un largo lo tiene arriba, un corto abajo.
        for tr in &full.trades {
            let target = tr.target.unwrap();
            match tr.side.as_str() {
                "long" => assert!(target > tr.entry_mid && tr.stops[0].price < tr.entry_mid),
                _ => assert!(target < tr.entry_mid && tr.stops[0].price > tr.entry_mid),
            }
        }
        for cut in [FROM + 700, N - 300] {
            let c = run(ReplayStrategy::Lab(&spec), &m15, cut);
            same_past(&full, &c);
        }
    }
}

#[test]
fn a_range_without_candles_is_an_error() {
    let m15 = random_walk(500, 3);
    let p = prepared(&m15, 500);
    let s = setup();
    let session = session();
    let out = timeline(&ReplayInputs {
        strategy: ReplayStrategy::Confluence,
        prepared: &p,
        session: &session,
        setup: &s,
        from: utc("2030-01-01T00:00:00Z"),
        to: utc("2030-02-01T00:00:00Z"),
    });
    assert_eq!(out, Err(cfds_backtest::replay::ReplayError::NoCandles));
}

#[test]
fn the_stop_path_shows_the_move_to_the_entry_after_tp1() {
    // Largo a 100 con stop 98 (R = 2, TP1 = 104): la vela 1 toca 104 y cierra arriba; desde la
    // vela 2, el stop está en la entrada.
    let t0 = utc("2026-01-05T15:00:00Z");
    let candles = vec![
        bar(t0, 0, dec!(100), dec!(100.5), dec!(99.5), dec!(100)),
        bar(t0, 1, dec!(100), dec!(105), dec!(100.5), dec!(104.5)),
        bar(t0, 2, dec!(104.5), dec!(105), dec!(103), dec!(104)),
    ];
    let trade = Trade {
        side: Side::Long,
        entry_index: 1,
        entry: dec!(100),
        stop: dec!(98),
    };
    let cfg: ExitConfig = BacktestConfig::from_toml(cfg!("backtest.toml"))
        .unwrap()
        .exits;
    let out = simulate(&trade, &candles, &[None, None, None], &[], &cfg).unwrap();
    assert_eq!(out.tp1, dec!(104));
    assert_eq!(out.stops, vec![dec!(98), dec!(100)]);
}
