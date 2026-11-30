//! Examen de replay de nivel + flujo (#981, lección 11.7): sorteo solo del período de
//! investigación, el cursor se para en cada toque del motor y espera la respuesta, nada posterior
//! al cursor, y la nota contra las marcas del propio motor con el umbral de la Academia.

mod common;

use std::collections::BTreeMap;
use std::path::PathBuf;

use cfds_academy::flow_exam::{
    DivergenceRead, ExhaustionRead, FlowAnswerRequest, open_flow_session,
};
use cfds_academy::grade::{ExamResult, GradeConfig, ReplayCosts, Rule, grade};
use cfds_academy::replay::{
    BarStore, MarkKind, MarkRequest, OrderRequest, OrderSide, ProcessRules, ReplayError,
    ReplayKind, ReplaySession,
};
use cfds_academy::session_flow::SessionFlowDeps;
use cfds_academy::{AcademyConfig, ExamKind};
use cfds_backtest::{BacktestConfig, Commission, InstrumentCosts};
use cfds_core::{Candle, InstrumentId, Timeframe};
use cfds_indicators::wilder_atr;
use cfds_liquidity::{
    FlowBar, SessionFlowConfig, SessionLevelKind, prior_session, session_flow, session_levels,
};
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
    // un ruido fijo por vela: misma hora, misma vela
    let k = start.timestamp() / 900;
    let h = (k.wrapping_mul(2_654_435_761) % 1_000_003).unsigned_abs();
    let open = Decimal::from(4000 + h % 40);
    let close = open + Decimal::from(i64::try_from(h / 40 % 9).unwrap() - 4);
    Candle {
        instrument_id: id.clone(),
        timeframe: tf,
        start,
        open,
        high: open.max(close) + Decimal::from(h % 3),
        low: open.min(close) - Decimal::from(h / 7 % 4),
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
    let cfg = SessionFlowConfig::from_toml(SESSION_FLOW).unwrap();
    let sessions: BTreeMap<_, _> = academy()
        .replay
        .instruments
        .iter()
        .map(|id| (id.clone(), calendar.session_for(id).unwrap().clone()))
        .collect();
    SessionFlowDeps {
        cfg,
        sessions,
        pivot_strength: patterns.pivots.strength,
        atr_period: patterns.candles.atr_period,
    }
}

async fn open(seed: u64) -> ReplaySession {
    open_flow_session(
        &Synthetic::new(),
        &academy().replay,
        &split(),
        &deps(),
        Some("11.7".into()),
        seed,
        7,
    )
    .await
    .unwrap()
}

/// Lo que el motor marca en la vela del cursor, calculado acá **solo** con las velas visibles.
fn engine_at_cursor(s: &ReplaySession) -> FlowBar {
    engine_at(s, s.cursor())
}

/// Lo que el motor marca en la vela `i`, con las velas `0..=i` (ya visibles).
fn engine_at(s: &ReplaySession, i: usize) -> FlowBar {
    let d = deps();
    let bars = s.bars_until(i).unwrap();
    let id = &s.draw.instrument_id;
    let session = &d.sessions[id];
    let day = day_of(s);
    let levels = session_levels(bars, session, day, d.cfg.ticks[id], &d.cfg).unwrap();
    let atr = wilder_atr(bars, d.atr_period);
    session_flow(bars, &atr, &levels, d.pivot_strength, &d.cfg)
        .pop()
        .unwrap()
}

/// El día del examen: el de la primera vela después del calentamiento (la apertura).
fn day_of(s: &ReplaySession) -> chrono::NaiveDate {
    let d = deps();
    let session = &d.sessions[&s.draw.instrument_id];
    // la vela del cursor al abrir es la última antes de la apertura: el día es el próximo con sesión
    let mut day = s.visible()[s.warmup_bars - 1].start.date_naive();
    loop {
        if let Some(Some((open, _))) = session.hours(day)
            && open > s.visible()[s.warmup_bars - 1].start
            && prior_session(session, day).is_some()
        {
            return day;
        }
        day = day.succ_opt().unwrap();
    }
}

/// La respuesta del motor en la vela del cursor.
fn right(bar: &FlowBar) -> FlowAnswerRequest {
    FlowAnswerRequest {
        level: bar.touched[0],
        exhaustion: bar.exhaustion.into(),
        divergence: bar.divergence.into(),
    }
}

/// Una respuesta equivocada en el agotamiento.
fn wrong(bar: &FlowBar) -> FlowAnswerRequest {
    let exhaustion = match ExhaustionRead::from(bar.exhaustion) {
        ExhaustionRead::None => ExhaustionRead::Sellers,
        _ => ExhaustionRead::None,
    };
    FlowAnswerRequest {
        exhaustion,
        ..right(bar)
    }
}

/// Avanza hasta el próximo toque (o el final) y devuelve si quedó en un toque.
fn to_next_touch(s: &mut ReplaySession) -> bool {
    if s.cursor() == s.last_index() {
        return false;
    }
    let step = s.step(1000, 100).unwrap();
    let json = serde_json::to_value(&step).unwrap();
    assert_valid("replay_step.v1.schema.json", &json);
    let flow = step
        .flow
        .expect("un paso del examen de flujo trae su flujo");
    assert!(step.bars.iter().all(|b| b.index <= step.cursor));
    assert!(flow.bars.iter().all(|b| b.index <= step.cursor));
    flow.pending_touch == Some(step.cursor)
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
        rules: ProcessRules {
            stop_min_atr: dec!(0.5),
            stop_max_atr: dec!(3),
            max_risk_pct: dec!(1),
            provisional: false,
        },
        patterns: &patterns,
        pass_pct: cfg.catalog.thresholds.quiz_pass_pct,
        catalog_version: &cfg.catalog.catalog_version,
    };
    let r = grade(s, g, &costs(), "2026-11-30T20:00:00Z".parse().unwrap()).unwrap();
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

/// Contesta todos los toques con `answer` hasta el final y califica.
fn play(
    seed_session: ReplaySession,
    answer: impl Fn(usize, &FlowBar) -> FlowAnswerRequest,
) -> ExamResult {
    let mut s = seed_session;
    let mut n = 0;
    while to_next_touch(&mut s) {
        let bar = engine_at_cursor(&s);
        assert!(!bar.touched.is_empty(), "el cursor se paró sin toque");
        s.answer_flow(answer(n, &bar)).unwrap();
        n += 1;
    }
    s.finish().unwrap();
    run(&s)
}

#[test]
fn lesson_11_7_has_the_graded_flow_exam() {
    let cfg = academy();
    let exam = &cfg.lesson("11.7").unwrap().exam;
    assert_eq!(
        (exam.kind, exam.ready, exam.replay_kind),
        (ExamKind::Replay, true, Some(ReplayKind::Flow))
    );
    assert!(exam.questions.is_empty());
    assert!(cfg.replay.flow_touches_per_exam > 0);
    assert_eq!(cfg.catalog.thresholds.quiz_pass_pct, dec!(90));
}

#[tokio::test]
async fn the_same_seed_gives_the_same_day_and_never_the_out_of_sample() {
    let a = open(42).await;
    assert_eq!(a, open(42).await);
    assert_eq!(a.kind, ReplayKind::Flow);
    assert_eq!(a.draw.timeframe, Timeframe::M15);
    let store = Synthetic::new();
    let oos = plan(store.first, store.last, &split())
        .unwrap()
        .out_of_sample
        .start;
    for seed in 1..12 {
        let mut s = open(seed).await;
        assert_eq!(s.draw.research.end, oos);
        s.finish().unwrap();
        let bars = s.all_bars().unwrap();
        assert!(bars.last().unwrap().end() <= oos, "semilla {seed}");
        assert!(bars[0].start >= store.first);
    }
    // La vista al abrir: el calentamiento (sesión anterior y noche), sin toque pendiente y con su
    // contrato.
    let view = a.view(&academy().replay, rules());
    let json = serde_json::to_value(&view).unwrap();
    assert_valid("replay_session.v1.schema.json", &json);
    let flow = view.flow.unwrap();
    assert_eq!(flow.pending_touch, None);
    assert_eq!(flow.bars.len(), a.warmup_bars);
    assert!(flow.levels.iter().all(|l| l.from_index <= a.cursor() + 1));
    let kinds: Vec<_> = flow.levels.iter().map(|l| l.kind).collect();
    assert!(kinds.contains(&SessionLevelKind::PdHigh), "{kinds:?}");
    assert!(
        !kinds.contains(&SessionLevelKind::OrHigh),
        "el ORB todavía no existe"
    );
    assert!(view.rules.flow_touches_per_exam > 0);
}

#[tokio::test]
async fn a_store_without_a_research_period_gives_no_session() {
    let store = Synthetic {
        first: "2016-10-03T00:00:00Z".parse().unwrap(),
        last: "2016-12-30T23:45:00Z".parse().unwrap(),
    };
    let r = open_flow_session(&store, &academy().replay, &split(), &deps(), None, 1, 7).await;
    assert!(matches!(r, Err(ReplayError::NoData(_))), "{r:?}");
}

fn rules() -> ProcessRules {
    ProcessRules {
        stop_min_atr: dec!(0.5),
        stop_max_atr: dec!(3),
        max_risk_pct: dec!(1),
        provisional: false,
    }
}

#[tokio::test]
async fn the_cursor_stops_at_each_touch_and_waits_for_the_answer() {
    let mut s = open(5).await;
    let before = s.cursor();
    assert!(to_next_touch(&mut s));
    let at = s.cursor();
    // ninguna vela entre el cursor anterior y este fue un toque (con lo visible de cada una)
    for i in before + 1..at {
        assert!(
            engine_at(&s, i).touched.is_empty(),
            "la vela {i} era un toque"
        );
    }
    // nada posterior al cursor
    assert!(matches!(
        s.bars_until(at + 1),
        Err(ReplayError::AfterCursor { .. })
    ));
    let bar = engine_at_cursor(&s);
    assert!(!bar.touched.is_empty());
    // sin contestar no se avanza, y no se puede operar
    assert!(matches!(s.step(1, 100), Err(ReplayError::Bad(_))));
    let order = OrderRequest {
        side: OrderSide::Long,
        stop: Some(dec!(1)),
        target: None,
        risk_pct: dec!(1),
        plan: "plan".into(),
    };
    assert!(matches!(s.order(order), Err(ReplayError::Bad(_))));
    // un nivel que todavía no existía al empezar la vela no se puede elegir
    let view = s.view(&academy().replay, rules()).flow.unwrap();
    let existing: Vec<_> = view
        .levels
        .iter()
        .filter(|l| l.from_index <= at)
        .map(|l| l.kind)
        .collect();
    let all = [
        SessionLevelKind::OrHigh,
        SessionLevelKind::OrLow,
        SessionLevelKind::IbHigh,
        SessionLevelKind::IbLow,
        SessionLevelKind::OnHigh,
        SessionLevelKind::OnLow,
        SessionLevelKind::PdHigh,
        SessionLevelKind::PdLow,
        SessionLevelKind::PdVah,
        SessionLevelKind::PdPoc,
        SessionLevelKind::PdVal,
    ];
    if let Some(missing) = all.iter().find(|k| !existing.contains(k)) {
        let bad = FlowAnswerRequest {
            level: *missing,
            ..right(&bar)
        };
        assert!(matches!(s.answer_flow(bad), Err(ReplayError::Bad(_))));
    }
    let a = s.answer_flow(right(&bar)).unwrap();
    assert_eq!((a.answer_id, a.bar_index), (1, at));
    assert_valid(
        "replay_flow_answer.v1.schema.json",
        &serde_json::to_value(a).unwrap(),
    );
    // una sola respuesta por toque; después se puede avanzar
    assert!(matches!(
        s.answer_flow(right(&bar)),
        Err(ReplayError::Bad(_))
    ));
    assert_eq!(
        s.view(&academy().replay, rules())
            .flow
            .unwrap()
            .pending_touch,
        None
    );
    assert!(s.step(1, 100).is_ok());
    // las marcas siguen valiendo (no deciden nada)
    let mark = MarkRequest {
        kind: MarkKind::Level,
        price: dec!(4010),
        bar_index: None,
    };
    assert!(s.mark(mark).is_ok());
    s.finish().unwrap();
    assert!(matches!(
        s.answer_flow(right(&bar)),
        Err(ReplayError::Finished)
    ));
}

#[tokio::test]
async fn the_engine_marks_at_a_touch_do_not_change_with_later_candles() {
    // Lo que el motor marcaba en cada toque con lo visible es lo mismo que califica al final con
    // todas las velas del examen: no hay repintado ni nada que mire el futuro.
    let mut s = open(9).await;
    let mut seen = Vec::new();
    while to_next_touch(&mut s) {
        let bar = engine_at_cursor(&s);
        seen.push((s.cursor(), bar.clone()));
        s.answer_flow(right(&bar)).unwrap();
    }
    s.finish().unwrap();
    let r = run(&s);
    let g = r.flow.unwrap();
    assert_eq!(g.touches, seen.len());
    for ((i, bar), item) in seen.iter().zip(&g.items) {
        assert_eq!(item.bar_index, *i);
        assert_eq!(item.touched, bar.touched);
        assert_eq!(item.exhaustion, ExhaustionRead::from(bar.exhaustion));
        assert_eq!(item.divergence, DivergenceRead::from(bar.divergence));
    }
}

#[tokio::test]
async fn all_right_passes_and_the_academy_threshold_decides() {
    let r = play(open(3).await, |_, bar| right(bar));
    let g = r.flow.as_ref().unwrap();
    assert!(g.touches >= academy().replay.flow_touches_per_exam);
    assert_eq!((g.correct, g.answered), (g.touches, g.touches));
    assert_eq!(g.score_pct, Some(dec!(100)));
    assert_eq!(r.passed, Some(true), "{:?}", r.rules);
    assert!(r.revealed.first_bar_at < r.revealed.last_bar_at);

    // Con `k` mal: aprueba solo si la nota sigue >= 90 % (el umbral de la Academia).
    let touches = g.touches;
    for k in [1, touches / 10 + 1] {
        let r = play(
            open(3).await,
            |n, bar| if n < k { wrong(bar) } else { right(bar) },
        );
        let g = r.flow.as_ref().unwrap();
        assert_eq!(g.correct, touches - k);
        let item = &g.items[0];
        assert!(item.level_ok && !item.exhaustion_ok && item.divergence_ok);
        let pass = Decimal::from((touches - k) * 100) >= dec!(90) * Decimal::from(touches);
        assert_eq!(r.passed, Some(pass), "{k} mal de {touches}");
        if !pass {
            assert_eq!(failed(&r), [Rule::FlowScore]);
        }
    }

    // Cualquiera de los niveles que tocó la vela vale.
    let r = play(open(3).await, |_, bar| FlowAnswerRequest {
        level: *bar.touched.last().unwrap(),
        ..right(bar)
    });
    assert_eq!(r.passed, Some(true));
}

#[tokio::test]
async fn exhaustion_and_divergence_count_only_as_the_engine_marks_them() {
    // Semillas de las velas sintéticas con agotamiento (42) y con divergencia (12) en algún toque.
    for (seed, exhaustion) in [(42, true), (12, false)] {
        let r = play(open(seed).await, |_, bar| FlowAnswerRequest {
            exhaustion: ExhaustionRead::None,
            divergence: DivergenceRead::None,
            ..right(bar)
        });
        let g = r.flow.as_ref().unwrap();
        let marked: Vec<_> = g
            .items
            .iter()
            .filter(|i| {
                if exhaustion {
                    i.exhaustion != ExhaustionRead::None
                } else {
                    i.divergence != DivergenceRead::None
                }
            })
            .collect();
        assert!(!marked.is_empty(), "semilla {seed}");
        for i in &marked {
            assert!(i.level_ok);
            assert_eq!(i.exhaustion_ok, !exhaustion);
            assert_eq!(i.divergence_ok, exhaustion);
        }
        assert_eq!(g.correct, g.touches - marked.len());
    }
}

#[tokio::test]
async fn finishing_early_or_without_answering_does_not_pass() {
    // Termina en el primer toque sin contestar: el toque cuenta y no acierta, y faltan toques.
    let mut s = open(3).await;
    assert!(to_next_touch(&mut s));
    s.finish().unwrap();
    let r = run(&s);
    let g = r.flow.as_ref().unwrap();
    assert_eq!((g.touches, g.answered, g.correct), (1, 0, 0));
    assert_eq!(g.score_pct, Some(dec!(0)));
    assert!(g.items[0].answer.is_none());
    let mut want = vec![Rule::FlowScore];
    if academy().replay.flow_touches_per_exam > 1 {
        want.insert(0, Rule::EnoughTouches);
    }
    assert_eq!(failed(&r), want);
    assert_eq!(r.passed, Some(false));

    // Sin avanzar: ningún toque, sin nota.
    let mut s = open(3).await;
    s.finish().unwrap();
    let r = run(&s);
    let g = r.flow.as_ref().unwrap();
    assert_eq!((g.touches, g.score_pct), (0, None));
    assert_eq!(r.passed, Some(false));
}

#[tokio::test]
async fn other_sessions_do_not_answer_flow_and_carry_no_flow_grade() {
    let s = open(3).await;
    let draw = s.draw.clone();
    let candles = s.visible().to_vec();
    let mut other = ReplaySession::new(
        "rp-0000000000000002".into(),
        ReplayKind::Levels,
        None,
        1,
        draw,
        candles,
        10,
    )
    .unwrap();
    let req = FlowAnswerRequest {
        level: SessionLevelKind::PdHigh,
        exhaustion: ExhaustionRead::None,
        divergence: DivergenceRead::None,
    };
    assert!(matches!(other.answer_flow(req), Err(ReplayError::Bad(_))));
    assert!(other.step(1, 100).unwrap().flow.is_none());
    assert!(other.view(&academy().replay, rules()).flow.is_none());
    other.finish().unwrap();
    let r = run(&other);
    assert!(r.flow.is_none());
    let json = serde_json::to_value(&r).unwrap();
    assert!(json.get("flow").is_none());
}

#[test]
fn the_answer_request_follows_its_contract() {
    let v = common::def_validator("replay_flow_answer.v1.schema.json", "request");
    let ok = serde_json::json!({"level": "pd_low", "exhaustion": "sellers", "divergence": "none"});
    assert!(v.is_valid(&ok));
    assert!(serde_json::from_value::<FlowAnswerRequest>(ok).is_ok());
    for bad in [
        serde_json::json!({"level": "pd_low", "exhaustion": "sellers"}),
        serde_json::json!({"level": "vwap", "exhaustion": "none", "divergence": "none"}),
        serde_json::json!({"level": "pd_low", "exhaustion": "both", "divergence": "none"}),
        serde_json::json!({"level": "pd_low", "exhaustion": "none", "divergence": "none", "x": 1}),
    ] {
        assert!(!v.is_valid(&bad), "{bad}");
        assert!(serde_json::from_value::<FlowAnswerRequest>(bad).is_err());
    }
}
