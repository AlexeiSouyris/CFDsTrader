//! Exámenes de crisis (#1040): config, carga con la guardia del fuera de muestra, cursor sin
//! mirar el futuro, notas de calibración y contratos.

mod common;

use cfds_academy::crisis::{
    Bar, CrisisConfig, CrisisError, CrisisSession, CrisisStore, Forecast, ForecastRequest,
    InfoItem, InfoSource, Scoring, Series, SourceId, Tf, catalog, load_event, score, sources,
};
use cfds_market_data::SplitConfig;
use chrono::{DateTime, TimeZone, Utc};
use rust_decimal::dec;
use rust_decimal::{Decimal, MathematicalOps};

const REAL: &str = include_str!("../../../../config/crisis_exams.toml");
const SPLIT: &str = include_str!("../../../../config/data_split.toml");

fn t(s: &str) -> DateTime<Utc> {
    s.parse().unwrap()
}

const TEST_CFG: &str = r#"
version = 3
[scoring]
log_floor = "0.01"
[pass]
min_brier_skill = "0"
require_all_answered = true
provisional = true

[[events]]
id = "test-event"
title = "Evento de prueba"
summary = "Resumen"
show_from = "2019-09-10T00:00:00Z"
series = [{ instrument_id = "US500", timeframe = "1h" }, { instrument_id = "CL", timeframe = "1d" }]

[[events.briefings]]
at = "2019-09-12T12:00:00Z"
text = "Algo pasó."

[[events.briefings]]
at = "2019-09-13T12:00:00Z"
text = "Esto se sabe recién después del primer punto de control."

[[events.checkpoints]]
at = "2019-09-12T13:00:00Z"
questions = [
  { instrument_id = "US500", timeframe = "1h", horizon_bars = 2, edges = ["-1", "1"] },
  { instrument_id = "CL", timeframe = "1d", horizon_bars = 1, edges = ["0"] },
]

[[events.checkpoints]]
at = "2019-09-14T00:00:00Z"
questions = [
  { instrument_id = "US500", timeframe = "1h", horizon_bars = 1, edges = ["0"] },
]
"#;

/// Velas sintéticas: US500 1h desde 2015 a 2026 (solo se guardan las de septiembre de 2019 y
/// algunas de 2026), cierre = 100 + horas desde el inicio del evento; CL diario con +10 % por día.
struct Fake {
    first: DateTime<Utc>,
    last: DateTime<Utc>,
    missing_cl: bool,
    info: Vec<InfoItem>,
}

impl Fake {
    fn new() -> Self {
        Self {
            first: t("2015-01-01T00:00:00Z"),
            last: t("2026-11-20T00:00:00Z"),
            missing_cl: false,
            info: vec![
                InfoItem {
                    at: t("2019-09-11T13:30:00Z"),
                    source: InfoSource::Vix,
                    text: "VIX".into(),
                    value: Some(dec!(15)),
                },
                InfoItem {
                    at: t("2019-09-13T13:30:00Z"),
                    source: InfoSource::Vix,
                    text: "VIX".into(),
                    value: Some(dec!(20)),
                },
            ],
        }
    }
}

fn bar(start: DateTime<Utc>, tf: Tf, close: Decimal) -> Bar {
    Bar {
        start,
        end: start + tf.duration(),
        open: close,
        high: close,
        low: close,
        close,
    }
}

impl CrisisStore for Fake {
    async fn range(&self, s: &Series) -> Result<Option<(DateTime<Utc>, DateTime<Utc>)>, String> {
        if self.missing_cl && s.instrument_id == "CL" {
            return Ok(None);
        }
        Ok(Some((self.first, self.last)))
    }

    async fn bars(
        &self,
        s: &Series,
        from: DateTime<Utc>,
        to: DateTime<Utc>,
    ) -> Result<Vec<Bar>, String> {
        let mut out = Vec::new();
        let mut at = from;
        let mut close = dec!(100);
        while at < to {
            out.push(bar(at, s.timeframe, close));
            close = match s.timeframe {
                Tf::H1 => close + Decimal::ONE,
                Tf::D1 => close * dec!(1.1),
            };
            at += s.timeframe.duration();
        }
        Ok(out)
    }

    async fn info(&self, from: DateTime<Utc>, to: DateTime<Utc>) -> Result<Vec<InfoItem>, String> {
        Ok(self
            .info
            .iter()
            .filter(|i| i.at >= from && i.at <= to)
            .cloned()
            .collect())
    }
}

fn split() -> SplitConfig {
    SplitConfig::from_toml(SPLIT).unwrap()
}

#[test]
fn real_config_is_valid_and_pass_rule_is_confirmed() {
    let cfg = CrisisConfig::from_toml(REAL).unwrap();
    assert!(cfg.events.len() >= 5);
    assert!(!cfg.pass.provisional, "confirmada por el dueño (#1074)");
    for e in &cfg.events {
        assert!(e.checkpoints[0].at < t("2025-11-01T00:00:00Z"), "{}", e.id);
    }
}

#[test]
fn config_rejects_bad_events() {
    let cases = [
        TEST_CFG.replace("edges = [\"-1\", \"1\"]", "edges = [\"1\", \"-1\"]"),
        TEST_CFG.replace(
            "{ instrument_id = \"US500\", timeframe = \"1h\", horizon_bars = 1",
            "{ instrument_id = \"US100\", timeframe = \"1h\", horizon_bars = 1",
        ),
        TEST_CFG.replace(
            "at = \"2019-09-14T00:00:00Z\"",
            "at = \"2019-09-11T00:00:00Z\"",
        ),
        TEST_CFG.replace("horizon_bars = 2", "horizon_bars = 0"),
        TEST_CFG.replace("log_floor = \"0.01\"", "log_floor = \"0\""),
        TEST_CFG.replace("id = \"test-event\"", "id = \"Bad Id\""),
    ];
    for c in cases {
        assert!(
            matches!(CrisisConfig::from_toml(&c), Err(CrisisError::Config(_))),
            "{c}"
        );
    }
}

#[tokio::test]
async fn view_shows_only_closed_bars_and_published_info() {
    let cfg = CrisisConfig::from_toml(TEST_CFG).unwrap();
    let data = load_event(&Fake::new(), &split(), &cfg.events[0])
        .await
        .unwrap();
    let s = CrisisSession::new("cx-0000000000000001".into(), data);
    let v = s.view();
    let at = t("2019-09-12T13:00:00Z");
    assert_eq!(v.at, at);
    assert!(!v.finished);
    for series in &v.series {
        assert!(!series.bars.is_empty());
        assert!(
            series.bars.iter().all(|b| b.end <= at),
            "{}",
            series.instrument_id
        );
    }
    let us = &v.series[0];
    assert_eq!(us.bars.last().unwrap().end, at);
    // CL diario: la del 12-09 todavía no cerró.
    assert_eq!(
        v.series[1].bars.last().unwrap().end,
        t("2019-09-12T00:00:00Z")
    );
    let texts: Vec<_> = v.info.iter().map(|i| i.text.as_str()).collect();
    assert_eq!(texts, ["VIX", "Algo pasó."]);
    assert_eq!(v.questions.len(), 2);
    assert_eq!(v.questions[0].id, "test-event.1.1");
    assert_eq!(v.questions[0].buckets.len(), 3);
    // Base: cierre de la vela 12:00–13:00 = 100 + 60 horas.
    assert_eq!(v.questions[0].base_close, dec!(160));
}

#[tokio::test]
async fn forecast_advances_and_grades_calibration() {
    let cfg = CrisisConfig::from_toml(TEST_CFG).unwrap();
    let data = load_event(&Fake::new(), &split(), &cfg.events[0])
        .await
        .unwrap();
    let mut s = CrisisSession::new("cx-0000000000000002".into(), data);
    let bad = ForecastRequest {
        checkpoint_index: 0,
        forecasts: vec![Forecast {
            question_id: "test-event.1.1".into(),
            probabilities_pct: vec![50, 50, 10],
        }],
    };
    assert!(matches!(s.forecast(bad), Err(CrisisError::Bad(_))));
    let v = s
        .forecast(ForecastRequest {
            checkpoint_index: 0,
            forecasts: vec![
                Forecast {
                    question_id: "test-event.1.1".into(),
                    probabilities_pct: vec![0, 0, 100],
                },
                Forecast {
                    question_id: "test-event.1.2".into(),
                    probabilities_pct: vec![50, 50],
                },
            ],
        })
        .unwrap();
    assert_eq!(v.checkpoint_index, 1);
    assert!(v.info.iter().any(|i| i.text.starts_with("Esto se sabe")));
    let early = s.grade(
        &cfg.scoring,
        &cfg.pass,
        cfg.version,
        t("2026-12-01T00:00:00Z"),
    );
    assert_eq!(early.answered, 2);
    assert!(!early.passed, "falta un punto de control");

    let done = s
        .forecast(ForecastRequest {
            checkpoint_index: 1,
            forecasts: vec![Forecast {
                question_id: "test-event.2.1".into(),
                probabilities_pct: vec![100, 0],
            }],
        })
        .unwrap();
    assert!(done.finished && done.questions.is_empty());
    assert!(
        done.series
            .iter()
            .all(|x| x.bars.iter().all(|b| b.end <= done.at))
    );
    assert!(matches!(
        s.forecast(ForecastRequest {
            checkpoint_index: 2,
            forecasts: vec![]
        }),
        Err(CrisisError::Finished)
    ));

    let r = s.grade(
        &cfg.scoring,
        &cfg.pass,
        cfg.version,
        t("2026-12-01T00:00:00Z"),
    );
    assert_eq!(r.answered, 3);
    // 1.1: 160 → 162 (+1,25 %): tramo 2, acertado con 100 % → Brier 0, log 0.
    let q = &r.questions[0];
    assert_eq!(q.realized_bucket, 2);
    assert_eq!(q.move_pct, dec!(1.25));
    assert_eq!(q.brier, Some(Decimal::ZERO));
    assert_eq!(q.log_score, Some(Decimal::ZERO));
    // 1.2: CL +10 % → tramo 1; 50/50 → Brier 0,5.
    assert_eq!(r.questions[1].realized_bucket, 1);
    assert_eq!(r.questions[1].brier, Some(dec!(0.5)));
    // 2.1: sube → tramo 1, pero dio 100 % al 0 → Brier 2 y log en el piso.
    assert_eq!(r.questions[2].brier, Some(dec!(2)));
    assert_eq!(r.questions[2].log_score, Some(dec!(0.01).ln().round_dp(4)));
    // Brier medio 2,5/3 contra la uniforme (2/3 + 0,5 + 0,5)/3.
    assert_eq!(r.mean_brier, Some((dec!(2.5) / dec!(3)).round_dp(4)));
    assert!(!r.passed, "peor que repartir parejo");
    assert!(r.provisional);
    let json = serde_json::to_value(&r).unwrap();
    common::assert_valid("crisis_exam_result.v1.schema.json", &json);
}

#[test]
fn uniform_and_floor_scores() {
    let sc = Scoring {
        log_floor: dec!(0.01),
    };
    let u = score(&sc, 5, 0, Some(&[20, 20, 20, 20, 20]));
    assert_eq!(u.brier, Some(dec!(0.8)));
    assert_eq!(u.brier_uniform, dec!(0.8));
    let none = score(&sc, 2, 0, None);
    assert_eq!((none.brier, none.log), (None, None));
}

#[tokio::test]
async fn missing_history_and_out_of_sample_make_event_unavailable() {
    let cfg = CrisisConfig::from_toml(TEST_CFG).unwrap();
    let mut store = Fake::new();
    store.missing_cl = true;
    match load_event(&store, &split(), &cfg.events[0]).await {
        Err(CrisisError::Unavailable(m)) => assert!(m.contains("CL"), "{m}"),
        other => panic!("{other:?}"),
    }
    // Datos hasta 03-2020: el fuera de muestra empieza en 03-2019, antes del evento.
    let mut store = Fake::new();
    store.last = t("2020-03-10T00:00:00Z");
    match load_event(&store, &split(), &cfg.events[0]).await {
        Err(CrisisError::Unavailable(m)) => assert!(m.contains("fuera de muestra"), "{m}"),
        other => panic!("{other:?}"),
    }
    // Historia que empieza después del inicio del evento.
    let mut store = Fake::new();
    store.first = Utc.with_ymd_and_hms(2019, 9, 11, 0, 0, 0).unwrap();
    assert!(matches!(
        load_event(&store, &split(), &cfg.events[0]).await,
        Err(CrisisError::Unavailable(_))
    ));
}

#[tokio::test]
async fn catalog_and_view_match_contracts() {
    let cfg = CrisisConfig::from_toml(TEST_CFG).unwrap();
    let mut store = Fake::new();
    let src = sources(|id| (id == SourceId::Vix).then(|| t("2019-01-02T13:30:00Z")));
    let c = catalog(&store, &split(), &cfg, src.clone()).await.unwrap();
    assert!(c.events[0].available && c.events[0].reason.is_none());
    common::assert_valid(
        "crisis_exam_catalog.v1.schema.json",
        &serde_json::to_value(&c).unwrap(),
    );
    store.missing_cl = true;
    let c = catalog(&store, &split(), &cfg, src).await.unwrap();
    assert!(!c.events[0].available && c.events[0].reason.is_some());
    common::assert_valid(
        "crisis_exam_catalog.v1.schema.json",
        &serde_json::to_value(&c).unwrap(),
    );

    let data = load_event(&Fake::new(), &split(), &cfg.events[0])
        .await
        .unwrap();
    let s = CrisisSession::new("cx-00000000000000ff".into(), data);
    common::assert_valid(
        "crisis_exam_view.v1.schema.json",
        &serde_json::to_value(s.view()).unwrap(),
    );
    let req = serde_json::json!({"checkpoint_index": 0, "forecasts": [{"question_id": "x", "probabilities_pct": [100]}]});
    let v = common::def_validator("crisis_exam_view.v1.schema.json", "forecast_request");
    assert!(v.is_valid(&req));
    let _: ForecastRequest = serde_json::from_value(req).unwrap();
}
