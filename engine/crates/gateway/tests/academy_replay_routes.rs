//! Rutas del replay de la Academia (#723): contratos, cursor, anti-CSRF y códigos. Las velas son
//! sintéticas (de lunes a viernes, 2011–2016); la config es la del repo. El intento de una lección
//! (#759) va a una lista en memoria; la tabla se prueba en `cfds-academy` (`tests/pg.rs`).

use std::path::PathBuf;
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering};

use cfds_academy::replay::{BarRange, BarStore};
use cfds_academy::{AcademyConfig, AcademyEvent, EventBody};
use cfds_backtest::BacktestConfig;
use cfds_core::{Candle, InstrumentId, Timeframe};
use cfds_gateway::Reply;
use cfds_gateway::academy::{AcademyRoutes, AcademyStore};
use cfds_gateway::academy_replay::{ReplayDeps, ReplaySessions, respond_replay};
use cfds_gateway::paper::HttpIn;
use cfds_market_data::{Catalog, ExchangeCalendar};
use cfds_risk::RiskConfig;
use chrono::{DateTime, Datelike, Utc, Weekday};
use rust_decimal::Decimal;
use serde_json::{Value, json};

const GATEWAY: &str = include_str!("../../../../config/gateway.toml");
const ACADEMY: &str = include_str!("../../../../config/academy.toml");
const CATALOG: &str = include_str!("../../../../config/instruments.toml");
const RISK: &str = include_str!("../../../../config/risk.toml");
const BACKTEST: &str = include_str!("../../../../config/backtest.toml");
const SPLIT: &str = include_str!("../../../../config/data_split.toml");
const PATTERNS: &str = include_str!("../../../../config/patterns.toml");
const SESSION_FLOW: &str = include_str!("../../../../config/session_flow.toml");
const TOKEN: &str = "token-local-de-prueba-123";

struct Synthetic;

impl BarStore for Synthetic {
    async fn range(&self, _: &InstrumentId, _: Timeframe) -> Result<Option<BarRange>, String> {
        Ok(Some((
            "2011-01-03T00:00:00Z".parse().unwrap(),
            "2016-12-30T23:00:00Z".parse().unwrap(),
        )))
    }

    async fn bars(
        &self,
        id: &InstrumentId,
        tf: Timeframe,
        from: DateTime<Utc>,
        to: DateTime<Utc>,
    ) -> Result<Vec<Candle>, String> {
        let mut out = Vec::new();
        let mut t = from;
        while t < to {
            if !matches!(t.weekday(), Weekday::Sat | Weekday::Sun) {
                let open = Decimal::from(4000 + t.timestamp() / 900 % 37);
                out.push(Candle {
                    instrument_id: id.clone(),
                    timeframe: tf,
                    start: t,
                    open,
                    high: open + Decimal::from(4),
                    low: open - Decimal::from(3),
                    close: open + Decimal::ONE,
                    volume: None,
                });
            }
            t += tf.duration();
        }
        Ok(out)
    }
}

/// Los eventos guardados, en memoria; `broken` simula la base caída.
#[derive(Default)]
struct MemStore {
    events: Mutex<Vec<AcademyEvent>>,
    broken: AtomicBool,
}

impl AcademyStore for MemStore {
    async fn append(
        &self,
        member_id: &str,
        body: EventBody,
        catalog_version: &str,
        at: DateTime<Utc>,
    ) -> Result<AcademyEvent, String> {
        if self.broken.load(Ordering::SeqCst) {
            return Err("sin base".into());
        }
        let mut events = self.events.lock().unwrap();
        let e = AcademyEvent {
            seq: i64::try_from(events.len()).unwrap() + 1,
            member_id: member_id.into(),
            body,
            catalog_version: catalog_version.into(),
            recorded_at: at,
        };
        events.push(e.clone());
        Ok(e)
    }

    async fn events(&self, _: &str) -> Result<Vec<AcademyEvent>, String> {
        Ok(self.events.lock().unwrap().clone())
    }
}

/// La config real sin preguntas, con la lección 1.1 como examen de replay de niveles (#759).
fn with_replay_exam() -> AcademyConfig {
    let mut text = String::new();
    let mut skipping = false;
    for line in ACADEMY.lines() {
        if line == "[[lessons.questions]]" {
            skipping = true;
        } else if line.starts_with('[') {
            skipping = false;
        }
        if !skipping {
            text.push_str(line);
            text.push('\n');
        }
    }
    let from = "exam = \"quiz\"\nunlocks = [\"tool.source_selector\"]";
    assert!(text.contains(from), "la config real cambió");
    let text = text.replace(
        from,
        "exam = \"replay\"\nreplay_kind = \"levels\"\nunlocks = [\"tool.source_selector\"]",
    );
    AcademyConfig::from_toml(&text).unwrap()
}

fn deps(academy: &AcademyConfig) -> ReplayDeps {
    ReplayDeps::from_config(
        academy,
        &Catalog::from_toml(CATALOG).unwrap(),
        &RiskConfig::from_toml(RISK).unwrap(),
        &BacktestConfig::from_toml(BACKTEST).unwrap(),
        SPLIT,
        PATTERNS,
    )
    .unwrap()
}

struct World {
    academy: AcademyConfig,
    deps: ReplayDeps,
    sessions: ReplaySessions,
    store: MemStore,
}

impl World {
    fn new() -> Self {
        Self::with(AcademyConfig::from_toml(ACADEMY).unwrap())
    }

    /// Con `config/session_flow.toml` y el calendario, como arranca el gateway (#981).
    fn with_flow() -> Self {
        let mut w = Self::new();
        let catalog = Catalog::from_toml(CATALOG).unwrap();
        let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../../config");
        let calendar = ExchangeCalendar::load(&dir, catalog.exchange_map()).unwrap();
        w.deps = deps(&w.academy)
            .with_session_flow(&w.academy, SESSION_FLOW, &calendar)
            .unwrap();
        w
    }

    fn with(academy: AcademyConfig) -> Self {
        Self {
            deps: deps(&academy),
            academy,
            sessions: ReplaySessions::default(),
            store: MemStore::default(),
        }
    }

    async fn call(
        &self,
        method: &str,
        path: &str,
        token: Option<&str>,
        body: Value,
        now: &str,
    ) -> Reply {
        let routes = AcademyRoutes::from_toml(GATEWAY).unwrap();
        let body = serde_json::to_vec(&body).unwrap();
        let req = HttpIn {
            method,
            path,
            token,
            content_type: Some("application/json"),
            body: &body,
        };
        let now = now.parse().unwrap();
        respond_replay(
            &Synthetic,
            &self.store,
            &self.sessions,
            &self.deps,
            &self.academy,
            &routes,
            Some(TOKEN),
            req,
            now,
        )
        .await
    }

    async fn post(&self, path: &str, body: Value) -> (u16, Value) {
        let r = self
            .call("POST", path, Some(TOKEN), body, "2026-11-26T23:00:00Z")
            .await;
        (
            r.status,
            serde_json::from_str(&r.body).unwrap_or(Value::String(r.body)),
        )
    }
}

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
        Ok(serde_json::from_str(&std::fs::read_to_string(
            contracts().join(name),
        )?)?)
    }
}

fn assert_valid(schema_file: &str, doc: &Value) {
    let text = std::fs::read_to_string(contracts().join(schema_file)).unwrap();
    let schema: Value = serde_json::from_str(&text).unwrap();
    let v = jsonschema::options()
        .with_retriever(Local)
        .build(&schema)
        .unwrap();
    let errors: Vec<String> = v.iter_errors(doc).map(|e| e.to_string()).collect();
    assert!(errors.is_empty(), "{schema_file} rechazó {doc}: {errors:?}");
}

#[test]
fn the_repo_config_builds_the_replay() {
    let academy = AcademyConfig::from_toml(ACADEMY).unwrap();
    let d = deps(&academy);
    // US500, US100 y US30 (DE40 queda afuera hasta tener período de investigación, #900).
    assert_eq!(d.costs.len(), 3);
    assert_eq!(d.rules.max_risk_pct.to_string(), "1");
    // Un instrumento que no está en el catálogo no arranca.
    let mut bad = academy.clone();
    bad.replay.instruments.push("NOPE".parse().unwrap());
    let r = ReplayDeps::from_config(
        &bad,
        &Catalog::from_toml(CATALOG).unwrap(),
        &RiskConfig::from_toml(RISK).unwrap(),
        &BacktestConfig::from_toml(BACKTEST).unwrap(),
        SPLIT,
        PATTERNS,
    );
    assert!(r.is_err());
}

#[tokio::test]
async fn a_whole_session_follows_the_contracts_and_never_shows_the_future() {
    let w = World::new();
    let (status, session) = w
        .post(
            "/api/v1/academy/replay",
            json!({"kind": "trades", "seed": "42"}),
        )
        .await;
    assert_eq!(status, 200, "{session}");
    assert_valid("replay_session.v1.schema.json", &session);
    let text = session.to_string();
    for year in 2011..=2016 {
        assert!(
            !text.contains(&format!("{year}-")),
            "la fecha real no viaja"
        );
    }
    let id = session["session_id"].as_str().unwrap().to_owned();
    let cursor = session["cursor"].as_u64().unwrap();
    assert_eq!(session["bars"].as_array().unwrap().len() as u64, cursor + 1);
    let base = format!("/api/v1/academy/replay/{id}");
    let (status, step) = w.post(&format!("{base}/step"), json!({"bars": 4})).await;
    assert_eq!(status, 200, "{step}");
    assert_valid("replay_step.v1.schema.json", &step);
    assert_eq!(step["bars"][0]["index"].as_u64(), Some(cursor + 1));
    assert_eq!(step["cursor"].as_u64(), Some(cursor + 4));
    let (_, mark) = w
        .post(
            &format!("{base}/marks"),
            json!({"kind": "level", "price": "4010"}),
        )
        .await;
    assert_valid("replay_mark.v1.schema.json", &mark);
    let (status, _) = w
        .post(
            &format!("{base}/marks"),
            json!({"kind": "pivot_low", "price": "4000", "bar_index": cursor + 5}),
        )
        .await;
    assert_eq!(status, 400, "pivote en una vela que todavía no se ve");
    let order =
        json!({"side": "long", "stop": "3990", "risk_pct": "1", "plan": "Compro el rebote"});
    let (status, o) = w.post(&format!("{base}/orders"), order).await;
    assert_eq!(status, 200, "{o}");
    assert_valid("replay_order.v1.schema.json", &o);
    let (status, result) = w.post(&format!("{base}/finish"), json!({})).await;
    assert_eq!(status, 200, "{result}");
    assert_valid("exam_result.v1.schema.json", &result);
    assert_eq!(
        result["passed"],
        json!(false),
        "una sola operación de las 10 del examen"
    );
    assert!(
        result["revealed"]["first_bar_at"]
            .as_str()
            .unwrap()
            .starts_with("201")
    );
    // Terminada, la sesión se cierra. Sin lección, no se guarda ningún intento.
    let (status, _) = w.post(&format!("{base}/step"), json!({"bars": 1})).await;
    assert_eq!(status, 404);
    assert!(w.store.events.lock().unwrap().is_empty());
}

#[tokio::test]
async fn a_lesson_exam_is_saved_before_its_grade_and_only_with_its_kind() {
    let w = World::with(with_replay_exam());
    // Solo el tipo de sesión del examen de la lección.
    let (status, _) = w
        .post(
            "/api/v1/academy/replay",
            json!({"kind": "trades", "lesson_id": "1.1"}),
        )
        .await;
    assert_eq!(status, 400);
    let (status, s) = w
        .post(
            "/api/v1/academy/replay",
            json!({"kind": "levels", "lesson_id": "1.1", "seed": "5"}),
        )
        .await;
    assert_eq!(status, 200, "{s}");
    assert_eq!(s["lesson_id"], json!("1.1"));
    let base = format!(
        "/api/v1/academy/replay/{}",
        s["session_id"].as_str().unwrap()
    );
    w.post(
        &format!("{base}/marks"),
        json!({"kind": "level", "price": "4010"}),
    )
    .await;
    // Sin base no hay nota, y la sesión sigue abierta (sin terminar) para volver a intentarlo.
    w.store.broken.store(true, Ordering::SeqCst);
    let r = w
        .call(
            "POST",
            &format!("{base}/finish"),
            Some(TOKEN),
            json!({}),
            "2026-11-26T23:00:00Z",
        )
        .await;
    assert_eq!(r.status, 500);
    assert!(!r.body.contains("passed") && !r.body.contains("revealed"));
    let (status, _) = w.post(&format!("{base}/step"), json!({"bars": 1})).await;
    assert_eq!(status, 200, "la sesión sigue abierta");
    w.store.broken.store(false, Ordering::SeqCst);
    let (status, result) = w.post(&format!("{base}/finish"), json!({})).await;
    assert_eq!(status, 200, "{result}");
    assert_valid("exam_result.v1.schema.json", &result);
    let events = w.store.events.lock().unwrap().clone();
    assert_eq!(events.len(), 1, "un solo intento guardado");
    let saved = serde_json::to_value(&events[0]).unwrap();
    assert_valid("academy_event.v1.schema.json", &saved);
    assert_eq!(saved["kind"], json!("exam_attempt"));
    assert_eq!(saved["lesson_id"], json!("1.1"));
    assert_eq!(saved["replay"], result);
    // Terminada y guardada, la sesión se cierra: no hay un segundo intento con la misma.
    let (status, _) = w.post(&format!("{base}/finish"), json!({})).await;
    assert_eq!(status, 404);
    assert_eq!(w.store.events.lock().unwrap().len(), 1);
}

#[tokio::test]
async fn the_same_seed_gives_the_same_bars() {
    let w = World::new();
    let (_, a) = w
        .post(
            "/api/v1/academy/replay",
            json!({"kind": "practice", "seed": "7"}),
        )
        .await;
    let w2 = World::new();
    let (_, b) = w2
        .post(
            "/api/v1/academy/replay",
            json!({"kind": "practice", "seed": "7"}),
        )
        .await;
    assert_eq!(a["bars"], b["bars"]);
    assert_eq!(a["instrument_id"], b["instrument_id"]);
}

#[tokio::test]
async fn bad_requests_get_their_status() {
    let w = World::new();
    let (_, s) = w
        .post("/api/v1/academy/replay", json!({"kind": "levels"}))
        .await;
    let id = s["session_id"].as_str().unwrap().to_owned();
    let base = format!("/api/v1/academy/replay/{id}");
    let cases: Vec<(&str, String, Option<&str>, Value, u16)> = vec![
        (
            "GET",
            "/api/v1/academy/replay".into(),
            Some(TOKEN),
            json!({}),
            405,
        ),
        (
            "POST",
            "/api/v1/academy/replay".into(),
            None,
            json!({"kind": "practice"}),
            403,
        ),
        (
            "POST",
            "/api/v1/academy/replay".into(),
            Some(TOKEN),
            json!({"kind": "exam"}),
            400,
        ),
        (
            "POST",
            "/api/v1/academy/replay".into(),
            Some(TOKEN),
            json!({"kind": "practice", "seed": "01"}),
            400,
        ),
        (
            "POST",
            "/api/v1/academy/replay".into(),
            Some(TOKEN),
            json!({"kind": "trades", "lesson_id": "0.1"}),
            400,
        ),
        ("POST", format!("{base}/nada"), Some(TOKEN), json!({}), 404),
        (
            "POST",
            "/api/v1/academy/replay/rp-0000000000000000/step".into(),
            Some(TOKEN),
            json!({"bars": 1}),
            404,
        ),
        (
            "POST",
            format!("{base}/step"),
            Some(TOKEN),
            json!({"bars": 0}),
            400,
        ),
        (
            "POST",
            format!("{base}/step"),
            Some(TOKEN),
            json!({"bars": 1, "date": true}),
            400,
        ),
        (
            "POST",
            format!("{base}/orders"),
            Some(TOKEN),
            json!({"side": "long", "risk_pct": "0", "plan": "x"}),
            400,
        ),
        (
            "POST",
            "/api/v1/academy/replay/x".into(),
            Some(TOKEN),
            json!({}),
            404,
        ),
    ];
    for (method, path, token, body, status) in cases {
        let r = w
            .call(method, &path, token, body.clone(), "2026-11-26T23:00:00Z")
            .await;
        assert_eq!(r.status, status, "{method} {path} {body}: {}", r.body);
    }
    // Sin vela siguiente no se puede entrar.
    let (_, _) = w.post(&format!("{base}/step"), json!({"bars": 1000})).await;
    for _ in 0..10 {
        w.post(&format!("{base}/step"), json!({"bars": 1000})).await;
    }
    let (status, _) = w
        .post(
            &format!("{base}/orders"),
            json!({"side": "short", "risk_pct": "1", "plan": "x"}),
        )
        .await;
    assert_eq!(status, 400);
}

#[tokio::test]
async fn the_oldest_session_is_closed_when_the_memory_is_full() {
    let w = World::new();
    let max = w.academy.replay.max_sessions;
    let mut ids = Vec::new();
    for i in 0..=max {
        let now = format!("2026-11-26T23:00:{:02}Z", i);
        let r = w
            .call(
                "POST",
                "/api/v1/academy/replay",
                Some(TOKEN),
                json!({"kind": "practice"}),
                &now,
            )
            .await;
        let v: Value = serde_json::from_str(&r.body).unwrap();
        ids.push(v["session_id"].as_str().unwrap().to_owned());
    }
    let (first, _) = w
        .post(
            &format!("/api/v1/academy/replay/{}/step", ids[0]),
            json!({"bars": 1}),
        )
        .await;
    let (last, _) = w
        .post(
            &format!("/api/v1/academy/replay/{}/step", ids[max]),
            json!({"bars": 1}),
        )
        .await;
    assert_eq!((first, last), (404, 200));
}

// ── práctica de las reglas de Bruni (#968) ──────────────────────────────────────────────────

const RESEARCH: &str = include_str!("../../../../config/research.toml");
const SOURCES: &str = include_str!("../../../../config/candle_sources.toml");

fn bruni_world() -> World {
    let mut w = World::new();
    let calendar = cfds_market_data::ExchangeCalendar::load(
        &PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../../config"),
        Catalog::from_toml(CATALOG).unwrap().exchange_map(),
    )
    .unwrap();
    w.deps = deps(&w.academy)
        .with_bruni(
            &w.academy,
            RESEARCH,
            &cfds_market_data::CandleSources::from_toml(SOURCES).unwrap(),
            &calendar,
        )
        .unwrap();
    w
}

#[tokio::test]
async fn a_bruni_practice_shows_the_lens_up_to_the_cursor_and_grades_the_judgements() {
    let w = bruni_world();
    let (status, session) = w
        .post(
            "/api/v1/academy/replay",
            json!({"kind": "bruni", "seed": "7"}),
        )
        .await;
    assert_eq!(status, 200, "{session}");
    assert_valid("replay_session.v1.schema.json", &session);
    assert_eq!(session["instrument_id"], "US100");
    assert_eq!(session["timeframe"], "15m");
    let id = session["session_id"].as_str().unwrap().to_owned();
    let cursor = session["cursor"].as_u64().unwrap();
    let base = format!("/api/v1/academy/replay/{id}");
    // La lente: una fila por vela visible, sin fechas (velas sintéticas sin volumen ni barras de
    // 1 minuto: el volumen sale «sin datos»).
    let (status, lens) = w.post(&format!("{base}/lens"), json!({})).await;
    assert_eq!(status, 200, "{lens}");
    assert_valid("bruni_lens.v1.schema.json", &lens);
    let rows = lens["candles"].as_array().unwrap();
    assert_eq!(rows.len() as u64, cursor + 1);
    assert!(rows.iter().all(|r| r.get("start").is_none()));
    assert_eq!(lens["source"], "replay");
    assert_eq!(
        rows.last().unwrap()["c"]["long"]["conditions"]["volume"],
        "no_data"
    );
    // Un juicio en la vela del cursor; otro en la misma vela y lado no.
    let j = json!({"side": "long", "answers": {"structure": true, "setup": false}});
    let (status, judged) = w.post(&format!("{base}/judgements"), j.clone()).await;
    assert_eq!(status, 200, "{judged}");
    assert_valid("replay_judgement.v1.schema.json", &judged);
    assert_eq!(judged["cursor"].as_u64(), Some(cursor));
    let (status, _) = w.post(&format!("{base}/judgements"), j).await;
    assert_eq!(status, 400);
    let (status, _) = w
        .post(
            &format!("{base}/judgements"),
            json!({"side": "long", "answers": {"rsi": true}}),
        )
        .await;
    assert_eq!(status, 400, "solo las condiciones del contrato");
    let (status, result) = w.post(&format!("{base}/finish"), json!({})).await;
    assert_eq!(status, 200, "{result}");
    assert_valid("exam_result.v1.schema.json", &result);
    let g = &result["bruni"];
    assert_eq!(g["judged"], 1);
    // La lente del final dice lo mismo de la vela juzgada que la del cursor (no repinta).
    let seen = &rows.last().unwrap()["c"]["long"];
    let setup_answer = g["judgements"][0]["answers"]
        .as_array()
        .unwrap()
        .iter()
        .find(|a| a["key"] == "setup")
        .unwrap()
        .clone();
    let engine = if seen["setup"] == json!(true) {
        "met"
    } else {
        "not_met"
    };
    assert_eq!(setup_answer["engine"], engine);
    // Una sola vela juzgada de las 8 del examen: reprueba.
    assert_eq!(result["passed"], json!(false));
}

#[tokio::test]
async fn without_the_lens_config_its_routes_say_so() {
    let w = World::new();
    let (_, session) = w
        .post(
            "/api/v1/academy/replay",
            json!({"kind": "bruni", "seed": "7"}),
        )
        .await;
    let id = session["session_id"].as_str().unwrap().to_owned();
    let (status, _) = w
        .post(&format!("/api/v1/academy/replay/{id}/lens"), json!({}))
        .await;
    assert_eq!(status, 503);
}

/// #981: el examen de flujo de la lección 11.7 por las rutas, con sus contratos: el cursor se para
/// en cada toque, no avanza sin respuesta, y el intento queda guardado con su nota.
#[tokio::test]
async fn the_flow_exam_of_lesson_11_7_runs_and_is_saved() {
    // Sin config/session_flow.toml, el examen de flujo no se puede armar.
    let (status, _) = World::new()
        .post(
            "/api/v1/academy/replay",
            json!({"kind": "flow", "lesson_id": "11.7"}),
        )
        .await;
    assert_eq!(status, 503);
    let w = World::with_flow();
    // 11.7 solo tiene examen de flujo.
    let (status, _) = w
        .post(
            "/api/v1/academy/replay",
            json!({"kind": "levels", "lesson_id": "11.7"}),
        )
        .await;
    assert_eq!(status, 400);
    let (status, s) = w
        .post(
            "/api/v1/academy/replay",
            json!({"kind": "flow", "lesson_id": "11.7", "seed": "3"}),
        )
        .await;
    assert_eq!(status, 200, "{s}");
    assert_valid("replay_session.v1.schema.json", &s);
    assert_eq!(
        (s["kind"].clone(), s["timeframe"].clone()),
        (json!("flow"), json!("15m"))
    );
    // la fecha real no viaja (ningún «AAAA-MM-DD»; estas velas no tienen volumen ni deltas)
    let text = s.to_string();
    assert!(!text.contains("-0") && !text.contains("-1"), "{text}");
    let base = format!(
        "/api/v1/academy/replay/{}",
        s["session_id"].as_str().unwrap()
    );
    let mut cursor = s["cursor"].as_u64().unwrap();
    assert!(s["flow"]["levels"].is_array());
    let mut answered = 0;
    loop {
        let (status, st) = w.post(&format!("{base}/step"), json!({"bars": 100})).await;
        assert_eq!(status, 200, "{st}");
        assert_valid("replay_step.v1.schema.json", &st);
        let next = st["cursor"].as_u64().unwrap();
        assert!(next > cursor);
        assert!(
            st["bars"]
                .as_array()
                .unwrap()
                .iter()
                .all(|b| b["index"].as_u64().unwrap() <= next)
        );
        cursor = next;
        let levels = st["flow"]["levels"].clone();
        if st["flow"]["pending_touch"] == json!(cursor) {
            // sin contestar no se avanza
            let (status, _) = w.post(&format!("{base}/step"), json!({"bars": 1})).await;
            assert_eq!(status, 400);
            let level = levels
                .as_array()
                .unwrap()
                .iter()
                .find(|l| l["from_index"].as_u64().unwrap() <= cursor)
                .unwrap()["kind"]
                .clone();
            let (status, a) = w
                .post(
                    &format!("{base}/flow"),
                    json!({"level": level, "exhaustion": "none", "divergence": "none"}),
                )
                .await;
            assert_eq!(status, 200, "{a}");
            assert_valid("replay_flow_answer.v1.schema.json", &a);
            assert_eq!(a["bar_index"], json!(cursor));
            answered += 1;
            let (status, _) = w
                .post(
                    &format!("{base}/flow"),
                    json!({"level": level, "exhaustion": "none", "divergence": "none"}),
                )
                .await;
            assert_eq!(status, 400, "una sola respuesta por toque");
        }
        if st["done"] == json!(true) {
            break;
        }
    }
    assert!(answered >= w.academy.replay.flow_touches_per_exam);
    let (status, _) = w
        .post(
            &format!("{base}/flow"),
            json!({"level": "pd_high", "exhaustion": "x"}),
        )
        .await;
    assert_eq!(status, 400);
    let (status, result) = w.post(&format!("{base}/finish"), json!({})).await;
    assert_eq!(status, 200, "{result}");
    assert_valid("exam_result.v1.schema.json", &result);
    assert_eq!(result["flow"]["touches"], json!(answered));
    assert_eq!(result["flow"]["answered"], json!(answered));
    assert!(result["passed"].is_boolean());
    let events = w.store.events.lock().unwrap().clone();
    assert_eq!(events.len(), 1);
    let saved = serde_json::to_value(&events[0]).unwrap();
    assert_valid("academy_event.v1.schema.json", &saved);
    assert_eq!(saved["lesson_id"], json!("11.7"));
    assert_eq!(saved["replay"], result);
    // En otra sesión no se contesta flujo.
    let (_, other) = w
        .post(
            "/api/v1/academy/replay",
            json!({"kind": "practice", "seed": "1"}),
        )
        .await;
    let id = other["session_id"].as_str().unwrap();
    let (status, _) = w
        .post(
            &format!("/api/v1/academy/replay/{id}/flow"),
            json!({"level": "pd_high", "exhaustion": "none", "divergence": "none"}),
        )
        .await;
    assert_eq!(status, 400);
}

/// #1089: el examen VWAP de la lección 11.8 necesita `config/vwap.toml` y velas con volumen; con
/// las velas sin volumen de prueba no hay setups y no se arma (nunca se inventa volumen). La
/// sesión completa con volumen se prueba en `cfds-academy` (tests/vwap_exam.rs).
#[tokio::test]
async fn the_vwap_exam_of_lesson_11_8_needs_its_config_and_volume() {
    let req = json!({"kind": "vwap", "lesson_id": "11.8", "seed": "3"});
    let (status, _) = World::with_flow()
        .post("/api/v1/academy/replay", req.clone())
        .await;
    assert_eq!(status, 503, "sin config/vwap.toml");
    let mut w = World::with_flow();
    w.deps = std::mem::replace(&mut w.deps, deps(&w.academy))
        .with_vwap(include_str!("../../../../config/vwap.toml"))
        .unwrap();
    let (status, _) = w
        .post(
            "/api/v1/academy/replay",
            json!({"kind": "flow", "lesson_id": "11.8"}),
        )
        .await;
    assert_eq!(status, 400, "11.8 solo tiene examen VWAP");
    let (status, body) = w.post("/api/v1/academy/replay", req).await;
    assert_ne!(status, 200, "sin volumen no hay setups: {body}");
}
