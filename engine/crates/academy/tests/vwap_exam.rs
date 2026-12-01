//! Examen de replay «fade de la desviación VWAP» (#1089, lección 11.8): sorteo solo del período de
//! investigación, nada posterior al cursor, el VWAP de una vela no cambia con las velas siguientes
//! y la nota contra los setups del propio motor con el umbral de la Academia.

mod common;

use std::collections::BTreeMap;
use std::path::PathBuf;

use cfds_academy::grade::{ExamResult, GradeConfig, ReplayCosts, Rule, grade};
use cfds_academy::replay::{
    BarStore, OrderRequest, OrderSide, ProcessRules, ReplayError, ReplayKind, ReplaySession,
};
use cfds_academy::session_flow::SessionFlowDeps;
use cfds_academy::vwap_exam::{FadeSide, VwapAnswerRequest, open_vwap_session};
use cfds_academy::{AcademyConfig, ExamKind};
use cfds_backtest::{BacktestConfig, Commission, InstrumentCosts};
use cfds_core::{Candle, InstrumentId, Timeframe};
use cfds_indicators::VwapConfig;
use cfds_liquidity::SessionFlowConfig;
use cfds_market_data::{Catalog, ExchangeCalendar, SplitConfig, plan};
use cfds_patterns::PatternsConfig;
use chrono::{DateTime, Datelike, NaiveTime, Utc, Weekday};
use common::{REAL, assert_valid};
use rust_decimal::{Decimal, dec};

const SPLIT: &str = include_str!("../../../../config/data_split.toml");
const PATTERNS: &str = include_str!("../../../../config/patterns.toml");
const BACKTEST: &str = include_str!("../../../../config/backtest.toml");
const CATALOG: &str = include_str!("../../../../config/instruments.toml");
const SESSION_FLOW: &str = include_str!("../../../../config/session_flow.toml");
const VWAP: &str = include_str!("../../../../config/vwap.toml");

/// Velas de 15 m de lunes a viernes (como un futuro), con volumen, de 2011 a 2016.
struct Synthetic {
    first: DateTime<Utc>,
    last: DateTime<Utc>,
}

impl Synthetic {
    fn new() -> Self {
        Self {
            first: "2011-01-03T00:00:00Z".parse().unwrap(),
            last: "2016-12-30T23:45:00Z".parse().unwrap(),
        }
    }
}

fn candle(id: &InstrumentId, tf: Timeframe, start: DateTime<Utc>) -> Candle {
    // un ruido fijo por vela (misma hora, misma vela), con mechas largas de vez en cuando
    let k = start.timestamp() / 900;
    let h = (k.wrapping_mul(2_654_435_761) % 1_000_003).unsigned_abs();
    let open = Decimal::from(4000 + h % 40);
    let close = open + Decimal::from(i64::try_from(h / 40 % 9).unwrap() - 4);
    let wick = if h.is_multiple_of(11) { 25 } else { h % 3 };
    Candle {
        instrument_id: id.clone(),
        timeframe: tf,
        start,
        open,
        high: open.max(close) + Decimal::from(wick),
        low: open.min(close) - Decimal::from(h / 7 % 4 + if h.is_multiple_of(13) { 25 } else { 0 }),
        close,
        volume: Some(Decimal::from(100 + h % 50)),
    }
}

impl BarStore for Synthetic {
    async fn range(
        &self,
        _: &InstrumentId,
        _: Timeframe,
    ) -> Result<Option<(DateTime<Utc>, DateTime<Utc>)>, String> {
        Ok(Some((self.first, self.last)))
    }

    async fn bars(
        &self,
        id: &InstrumentId,
        tf: Timeframe,
        from: DateTime<Utc>,
        to: DateTime<Utc>,
    ) -> Result<Vec<Candle>, String> {
        let mut out = Vec::new();
        let mut t = from.max(self.first);
        while t < to && t <= self.last {
            if !matches!(t.weekday(), Weekday::Sat | Weekday::Sun) {
                out.push(candle(id, tf, t));
            }
            t += tf.duration();
        }
        Ok(out)
    }
}

fn academy() -> AcademyConfig {
    AcademyConfig::from_toml(REAL).unwrap()
}

fn split() -> SplitConfig {
    SplitConfig::from_toml(SPLIT).unwrap()
}

fn deps() -> SessionFlowDeps {
    let catalog = Catalog::from_toml(CATALOG).unwrap();
    let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../../config");
    let calendar = ExchangeCalendar::load(&dir, catalog.exchange_map()).unwrap();
    let patterns = PatternsConfig::from_toml(PATTERNS).unwrap();
    let sessions: BTreeMap<_, _> = academy()
        .replay
        .instruments
        .iter()
        .map(|id| (id.clone(), calendar.session_for(id).unwrap().clone()))
        .collect();
    SessionFlowDeps {
        cfg: SessionFlowConfig::from_toml(SESSION_FLOW).unwrap(),
        sessions,
        pivot_strength: patterns.pivots.strength,
        atr_period: patterns.candles.atr_period,
    }
}

async fn open(seed: u64) -> ReplaySession {
    open_vwap_session(
        &Synthetic::new(),
        &academy().replay,
        &split(),
        &deps(),
        &VwapConfig::from_toml(VWAP).unwrap(),
        Some("11.8".into()),
        seed,
        7,
    )
    .await
    .unwrap()
}

fn rules() -> ProcessRules {
    ProcessRules {
        stop_min_atr: dec!(0.5),
        stop_max_atr: dec!(3),
        max_risk_pct: dec!(1),
        provisional: false,
    }
}

fn costs() -> ReplayCosts {
    ReplayCosts {
        costs: InstrumentCosts {
            spread: dec!(0.9),
            tick: dec!(0.1),
            commission: Commission::None,
            funding_admin_fee_pct: dec!(3),
            funding_day_count: dec!(360),
        },
        execution: BacktestConfig::from_toml(BACKTEST).unwrap().costs,
        funding_cutoff: NaiveTime::from_hms_opt(22, 0, 0).unwrap(),
        funding_tz: chrono_tz::UTC,
    }
}

fn run(s: &ReplaySession) -> ExamResult {
    let cfg = academy();
    let patterns = PatternsConfig::from_toml(PATTERNS).unwrap();
    let g = GradeConfig {
        replay: &cfg.replay,
        rules: rules(),
        patterns: &patterns,
        pass_pct: cfg.catalog.thresholds.quiz_pass_pct,
        catalog_version: &cfg.catalog.catalog_version,
    };
    let r = grade(s, g, &costs(), "2026-12-01T20:00:00Z".parse().unwrap()).unwrap();
    assert_valid(
        "exam_result.v1.schema.json",
        &serde_json::to_value(&r).unwrap(),
    );
    r
}

fn failed(r: &ExamResult) -> Vec<Rule> {
    r.rules
        .iter()
        .filter(|c| !c.passed)
        .map(|c| c.rule)
        .collect()
}

/// Los setups del motor de la sesión `seed` (vela, lado y VWAP), mirando todo el día.
async fn setups(seed: u64) -> Vec<(usize, FadeSide, Decimal)> {
    let mut s = open(seed).await;
    while s.cursor() < s.last_index() {
        s.step(100, 100).unwrap();
    }
    s.finish().unwrap();
    run(&s)
        .vwap
        .unwrap()
        .items
        .into_iter()
        .filter(|i| !i.setup.is_empty())
        .map(|i| (i.bar_index, i.setup[0], i.vwap.unwrap()))
        .collect()
}

/// Avanza vela a vela y marca con `answer(vela, vwap)`; devuelve la sesión terminada.
fn play(
    mut s: ReplaySession,
    answer: impl Fn(usize, Decimal) -> Option<VwapAnswerRequest>,
) -> ReplaySession {
    while s.cursor() < s.last_index() {
        let step = s.step(1, 100).unwrap();
        assert_valid(
            "replay_step.v1.schema.json",
            &serde_json::to_value(&step).unwrap(),
        );
        let v = step.vwap.expect("un paso del examen VWAP trae su VWAP");
        assert!(v.bars.iter().all(|b| b.index <= step.cursor));
        if let Some(vwap) = v.bars.last().and_then(|b| b.vwap)
            && let Some(req) = answer(step.cursor, vwap)
        {
            s.answer_vwap(req).unwrap();
        }
    }
    s.finish().unwrap();
    s
}

#[test]
fn lesson_11_8_has_the_graded_vwap_exam_with_approved_thresholds() {
    let cfg = academy();
    let exam = &cfg.lesson("11.8").unwrap().exam;
    assert_eq!(
        (exam.kind, exam.ready, exam.replay_kind),
        (ExamKind::Replay, true, Some(ReplayKind::Vwap))
    );
    assert!(exam.questions.is_empty());
    assert!(cfg.replay.vwap_setups_per_exam > 0);
    assert_eq!(cfg.replay.vwap_band_sigma, dec!(2));
    assert_eq!(cfg.replay.vwap_setups_per_exam, 2);
    assert_eq!(cfg.replay.vwap_target_tolerance_atr, dec!(0.25));
    // Aprobados por el dueño el 01-12-2026 (#1113): ya no son provisorios.
    assert!(!REAL.contains("A CONFIRMAR POR EL DUEÑO"));
}

#[tokio::test]
async fn the_same_seed_gives_the_same_day_and_never_the_out_of_sample() {
    let a = open(42).await;
    assert_eq!(a, open(42).await);
    assert_eq!(a.kind, ReplayKind::Vwap);
    let store = Synthetic::new();
    let oos = plan(store.first, store.last, &split())
        .unwrap()
        .out_of_sample
        .start;
    for seed in 1..6 {
        let mut s = open(seed).await;
        s.finish().unwrap();
        assert!(s.all_bars().unwrap().last().unwrap().end() <= oos, "{seed}");
    }
    // Al abrir: el calentamiento sin VWAP (se ancla en la apertura del día) y con su contrato.
    let view = a.view(&academy().replay, rules());
    assert_valid(
        "replay_session.v1.schema.json",
        &serde_json::to_value(&view).unwrap(),
    );
    let v = view.vwap.unwrap();
    assert_eq!(v.bars.len(), a.warmup_bars);
    assert!(v.bars.iter().all(|b| b.vwap.is_none()));
    assert_eq!(v.params.band_sigma, dec!(2));
    assert!(view.rules.vwap_setups_per_exam > 0);
}

#[tokio::test]
async fn marking_the_engine_setups_passes_and_the_vwap_does_not_repaint() {
    let found = setups(5).await;
    assert!(found.len() >= academy().replay.vwap_setups_per_exam);
    let s = play(open(5).await, |t, vwap| {
        let (_, side, v) = found.iter().find(|(i, _, _)| *i == t)?;
        // el VWAP que se vio en la vela es el mismo que usa la nota al final
        assert_eq!(*v, vwap, "vela {t}");
        Some(VwapAnswerRequest {
            side: *side,
            target: vwap,
        })
    });
    let r = run(&s);
    let g = r.vwap.as_ref().unwrap();
    assert_eq!((g.correct, g.false_marks), (found.len(), 0));
    assert_eq!(g.score_pct, Some(dec!(100)));
    assert_eq!(r.passed, Some(true), "{:?}", failed(&r));
}

#[tokio::test]
async fn wrong_side_far_target_or_marking_everything_does_not_pass() {
    let found = setups(5).await;
    let flip = |s: FadeSide| match s {
        FadeSide::Short => FadeSide::Long,
        FadeSide::Long => FadeSide::Short,
    };
    let wrong_side = play(open(5).await, |t, vwap| {
        let (_, side, _) = found.iter().find(|(i, _, _)| *i == t)?;
        Some(VwapAnswerRequest {
            side: flip(*side),
            target: vwap,
        })
    });
    assert!(failed(&run(&wrong_side)).contains(&Rule::VwapScore));
    let far = play(open(5).await, |t, vwap| {
        let (_, side, _) = found.iter().find(|(i, _, _)| *i == t)?;
        Some(VwapAnswerRequest {
            side: *side,
            target: vwap + dec!(500),
        })
    });
    assert!(failed(&run(&far)).contains(&Rule::VwapScore));
    let everything = play(open(5).await, |t, vwap| {
        let side = found
            .iter()
            .find(|(i, _, _)| *i == t)
            .map_or(FadeSide::Short, |f| f.1);
        Some(VwapAnswerRequest { side, target: vwap })
    });
    let r = run(&everything);
    assert!(r.vwap.as_ref().unwrap().false_marks > 0);
    assert!(failed(&r).contains(&Rule::VwapScore));
}

#[tokio::test]
async fn finishing_early_or_without_marks_does_not_pass() {
    let mut early = open(5).await;
    early.step(1, 100).unwrap();
    early.finish().unwrap();
    let r = run(&early);
    assert!(failed(&r).contains(&Rule::EnoughSetups), "{:?}", failed(&r));
    let none = play(open(5).await, |_, _| None);
    assert!(failed(&run(&none)).contains(&Rule::VwapScore));
}

#[tokio::test]
async fn marks_only_on_exam_candles_once_and_no_orders() {
    let mut s = open(5).await;
    let req = VwapAnswerRequest {
        side: FadeSide::Long,
        target: dec!(4000),
    };
    // el cursor arranca en la última vela del calentamiento
    assert!(matches!(s.answer_vwap(req), Err(ReplayError::Bad(_))));
    s.step(1, 100).unwrap();
    s.answer_vwap(req).unwrap();
    assert!(matches!(s.answer_vwap(req), Err(ReplayError::Bad(_))));
    let bad = VwapAnswerRequest {
        target: dec!(0),
        ..req
    };
    s.step(1, 100).unwrap();
    assert!(matches!(s.answer_vwap(bad), Err(ReplayError::Bad(_))));
    let order = OrderRequest {
        side: OrderSide::Long,
        stop: None,
        target: None,
        risk_pct: dec!(0.5),
        plan: "x".into(),
    };
    assert!(s.order(order).is_err());
    let json = serde_json::to_value(s.vwap_answers[0]).unwrap();
    assert_valid("replay_vwap_answer.v1.schema.json", &json);
}
