//! Barrido de variantes del gateway (#1028): opciones, el SSE del barrido (contrato de cada
//! mensaje, orden, un mercado sin velas, el resumen con su etiqueta de sesgo de selección), el
//! detalle de una variante (el mismo resultado que en el stream: determinista), un barrido a la
//! vez y los chequeos de escritura. Velas sintéticas de `tests/backtest_replay_routes.rs`; nunca
//! la base real.
use std::path::PathBuf;

use cfds_backtest::BacktestConfig;
use cfds_core::{Candle, FxRate, InstrumentId, ReferenceRate, Timeframe};
use cfds_gateway::Reply;
use cfds_gateway::backtest_replay::{BacktestReplayDeps, ReplayConfigTexts, ReplayStore};
use cfds_gateway::backtest_sweep::{
    DETAIL, OPTIONS, ROUTE, SweepDeps, SweepReply, respond_backtest_sweep,
};
use cfds_gateway::lab::LabDeps;
use cfds_gateway::paper::HttpIn;
use cfds_market_data::{CandleSources, Catalog};
use cfds_risk::RiskConfig;
use chrono::{DateTime, Datelike, NaiveDate, TimeDelta, Timelike, Utc, Weekday};
use rust_decimal::Decimal;
use serde_json::{Value, json};

macro_rules! cfg {
    ($f:literal) => {
        include_str!(concat!("../../../../config/", $f))
    };
}

const TOKEN: &str = "token-local-de-prueba-123";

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

/// Valida `doc` contra `schema` (que puede ser un `$ref` a una parte del contrato).
fn assert_valid(schema: &Value, doc: &Value) {
    let v = jsonschema::options()
        .with_retriever(Local)
        .build(schema)
        .unwrap();
    let errors: Vec<String> = v.iter_errors(doc).map(|e| e.to_string()).collect();
    assert!(errors.is_empty(), "{errors:?}");
}

const ID: &str =
    "https://github.com/AlexeiSouyris/CFDsTrader/contracts/backtest_sweep.v1.schema.json";

fn contract() -> Value {
    serde_json::from_str(
        &std::fs::read_to_string(contracts().join("backtest_sweep.v1.schema.json")).unwrap(),
    )
    .unwrap()
}

fn deps() -> BacktestReplayDeps {
    let risk = RiskConfig::from_toml(cfg!("risk.toml")).unwrap();
    let sources = CandleSources::from_toml(cfg!("candle_sources.toml")).unwrap();
    let catalog = Catalog::from_toml(cfg!("instruments.toml")).unwrap();
    let backtest = BacktestConfig::from_toml(cfg!("backtest.toml")).unwrap();
    let lab = LabDeps::from_config(
        cfg!("gateway.toml"),
        cfg!("lab.toml"),
        &risk,
        &sources,
        cfg!("data_split.toml"),
        None,
        &catalog,
        backtest.costs,
        cfg!("propsim.toml"),
    )
    .unwrap();
    BacktestReplayDeps::from_config(
        &ReplayConfigTexts {
            gateway: cfg!("gateway.toml"),
            data_validation: cfg!("data_validation.toml"),
            trading_window: cfg!("trading_window.toml"),
            patterns: cfg!("patterns.toml"),
            liquidity: cfg!("liquidity.toml"),
            indicators: cfg!("indicators.toml"),
            strategy: cfg!("strategy.toml"),
        },
        &PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../../config"),
        &catalog,
        &sources,
        &risk,
        &backtest,
        &lab.catalog,
        &lab.split_cfg,
        lab.load_from,
    )
    .unwrap()
}

fn utc(s: &str) -> DateTime<Utc> {
    s.parse().unwrap()
}

/// Feriados de XNYS dentro de las velas sintéticas.
const HOLIDAYS: [&str; 3] = ["2023-12-25", "2024-01-01", "2024-01-15"];

/// Velas de 15m de la sesión de contado de XNYS en invierno (14:30–21:00 UTC), de lunes a
/// viernes sin feriados, con un paseo al azar con tendencias alternadas.
fn session_m15(from: NaiveDate, to: NaiveDate) -> Vec<Candle> {
    let mut state = 17u64;
    let mut next = move |m: i64| -> i64 {
        state = state
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1_442_695_040_888_963_407);
        ((state >> 33) % m as u64) as i64
    };
    let mut out = Vec::new();
    let mut close = Decimal::from(4800);
    let mut d = from;
    let mut k = 0i64;
    while d < to {
        let off = matches!(d.weekday(), Weekday::Sat | Weekday::Sun)
            || HOLIDAYS.contains(&d.to_string().as_str());
        if !off {
            let open_at = d.and_hms_opt(14, 30, 0).unwrap().and_utc();
            for i in 0..26 {
                k += 1;
                let drift = if (k / 120) % 2 == 0 { 1 } else { -1 };
                let open = close;
                close = open + Decimal::new(next(41) - 20 + drift * 3, 1);
                out.push(Candle {
                    instrument_id: "US500".parse().unwrap(),
                    timeframe: Timeframe::M15,
                    start: open_at + TimeDelta::minutes(15 * i),
                    open,
                    high: open.max(close) + Decimal::new(next(20), 1),
                    low: open.min(close) - Decimal::new(next(20), 1),
                    close,
                    volume: None,
                });
            }
        }
        d = d.succ_opt().unwrap();
    }
    out
}

/// Las de 1h que caben enteras en la sesión (15:00 a 20:00 UTC), armadas con las de 15m.
fn session_h1(m15: &[Candle]) -> Vec<Candle> {
    m15.iter()
        .enumerate()
        .filter(|(_, c)| c.start.minute() == 0 && (15..=20).contains(&c.start.hour()))
        .filter_map(|(i, c)| {
            let g = m15.get(i..i + 4)?;
            Some(Candle {
                instrument_id: c.instrument_id.clone(),
                timeframe: Timeframe::H1,
                start: c.start,
                open: g[0].open,
                high: g.iter().map(|x| x.high).max()?,
                low: g.iter().map(|x| x.low).min()?,
                close: g[3].close,
                volume: None,
            })
        })
        .collect()
}

#[derive(Clone)]
struct Mem {
    m15: Vec<Candle>,
    h1: Vec<Candle>,
    last: DateTime<Utc>,
    /// Demora de cada lectura de velas (para ver un barrido todavía corriendo).
    delay_ms: u64,
}

impl Mem {
    fn new() -> Self {
        let m15 = session_m15(
            NaiveDate::from_ymd_opt(2023, 12, 18).unwrap(),
            NaiveDate::from_ymd_opt(2024, 2, 17).unwrap(),
        );
        let h1 = session_h1(&m15);
        Self {
            m15,
            h1,
            last: utc("2026-11-20T21:45:00Z"),
            delay_ms: 0,
        }
    }
}

impl ReplayStore for Mem {
    async fn range(
        &self,
        id: &InstrumentId,
    ) -> Result<Option<(DateTime<Utc>, DateTime<Utc>)>, String> {
        Ok((id.as_str() == "US500").then(|| (self.m15[0].start, self.last)))
    }

    async fn candles(
        &self,
        _id: &InstrumentId,
        timeframe: Timeframe,
        from: DateTime<Utc>,
        to: DateTime<Utc>,
    ) -> Result<Vec<Candle>, String> {
        tokio::time::sleep(std::time::Duration::from_millis(self.delay_ms)).await;
        let all = if timeframe == Timeframe::M15 {
            &self.m15
        } else {
            &self.h1
        };
        Ok(all
            .iter()
            .filter(|c| c.start >= from && c.start < to)
            .cloned()
            .collect())
    }

    async fn reference_rates(
        &self,
        series: &str,
        until: DateTime<Utc>,
    ) -> Result<Vec<ReferenceRate>, String> {
        let mut d = NaiveDate::from_ymd_opt(2023, 11, 1).unwrap();
        let mut out = Vec::new();
        while d < NaiveDate::from_ymd_opt(2024, 3, 1).unwrap() {
            let published_at = d
                .succ_opt()
                .unwrap()
                .and_hms_opt(13, 0, 0)
                .unwrap()
                .and_utc();
            if published_at <= until {
                out.push(ReferenceRate {
                    series: series.to_owned(),
                    ref_date: d,
                    published_at,
                    rate_pct: Decimal::new(53, 1),
                });
            }
            d = d.succ_opt().unwrap();
        }
        Ok(out)
    }

    async fn fx_rates(&self, _pair: &str, _until: DateTime<Utc>) -> Result<Vec<FxRate>, String> {
        Ok(Vec::new())
    }
}

use std::sync::Arc;

use http_body_util::BodyExt;

/// Config chica para que el test sea rápido.
fn sweep_deps() -> Arc<SweepDeps> {
    // Cada línea `max_variants = …` del archivo real (su valor lo fija el dueño) pasa a 3.
    let text = cfg!("backtest_sweep.toml")
        .lines()
        .map(|l| {
            if l.starts_with("max_variants =") {
                "max_variants = 3"
            } else {
                l
            }
        })
        .collect::<Vec<_>>()
        .join("\n")
        .replace("workers = 3", "workers = 2");
    assert!(text.contains("max_variants = 3\n"));
    Arc::new(
        SweepDeps::from_config(
            &text,
            cfg!("strategy.toml"),
            cfg!("backtest.toml"),
            cfg!("research.toml"),
        )
        .unwrap(),
    )
}

fn lab_strategy() -> Value {
    json!({ "kind": "lab", "spec": {
        "catalog_version": 1,
        "market": { "instrument_id": "US500", "source": "futures", "timeframe": "15m" },
        "direction": "both",
        "entry": [{ "type": "ma_cross", "params": { "average": "ema", "fast": 5, "slow": 20 } }],
        "filters": [],
        "stop": { "type": "atr", "params": { "period": 14, "k": "1.5" } },
        "exit": { "type": "time_target", "params": { "max_candles": 8, "target_r": "2" } },
        "risk_pct": "0.5",
        "cost_multiplier": "1",
        "period": { "from": "2020-01-01T00:00:00Z", "to": "2020-02-01T00:00:00Z" },
        "mode": "exploratory"
    } })
}

async fn call(
    store: &Mem,
    sweep: &Arc<SweepDeps>,
    method: &str,
    path: &str,
    token: Option<&str>,
    body: &Value,
) -> SweepReply {
    let text = body.to_string();
    let req = HttpIn {
        method,
        path,
        token,
        content_type: Some("application/json"),
        body: text.as_bytes(),
    };
    respond_backtest_sweep(store, &Arc::new(deps()), sweep, Some(TOKEN), req).await
}

fn reply(r: SweepReply) -> Reply {
    match r {
        SweepReply::Reply(r) => r,
        SweepReply::Stream(_) => panic!("esperaba una respuesta, no un stream"),
    }
}

/// Todos los mensajes del stream, en orden.
async fn messages(r: SweepReply) -> Vec<Value> {
    let SweepReply::Stream(body) = r else {
        panic!("esperaba un stream")
    };
    let bytes = body.collect().await.unwrap().to_bytes();
    String::from_utf8(bytes.to_vec())
        .unwrap()
        .split("\n\n")
        .filter_map(|block| block.strip_prefix("data: "))
        .map(|d| serde_json::from_str(d).unwrap())
        .collect()
}

#[tokio::test]
async fn options_follow_the_contract() {
    let r = reply(call(&Mem::new(), &sweep_deps(), "GET", OPTIONS, None, &json!({})).await);
    assert_eq!(r.status, 200, "{}", r.body);
    let doc: Value = serde_json::from_str(&r.body).unwrap();
    assert_valid(&json!({ "$ref": format!("{ID}#/$defs/options") }), &doc);
    assert_eq!(doc["instruments"][0]["instrument_id"], "US500");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_sweep_streams_every_run_and_ends_with_an_honest_summary() {
    let (store, sweep) = (Mem::new(), sweep_deps());
    let req = json!({
        "strategy": lab_strategy(),
        "markets": ["US500", "US100"],
        "initial_equity": "10000"
    });
    let msgs = messages(call(&store, &sweep, "POST", ROUTE, Some(TOKEN), &req).await).await;
    for m in &msgs {
        assert_valid(&contract(), m);
    }
    let kinds: Vec<&str> = msgs.iter().map(|m| m["type"].as_str().unwrap()).collect();
    assert_eq!(kinds[0], "start");
    assert_eq!(*kinds.last().unwrap(), "done");
    let start = &msgs[0];
    let variants = start["variants"].as_array().unwrap().len();
    assert_eq!(variants, 3);
    assert_eq!(start["n_planned"], 6);
    assert!(start["variants"][0]["base"].as_bool().unwrap());
    // US500 tiene velas; US100 no: se avisa y se sigue
    assert!(
        msgs.iter()
            .any(|m| m["type"] == "market" && m["instrument_id"] == "US500")
    );
    assert!(
        msgs.iter()
            .any(|m| m["type"] == "market_error" && m["instrument_id"] == "US100")
    );
    // el tramo termina donde empieza el fuera de muestra
    let market = msgs.iter().find(|m| m["type"] == "market").unwrap();
    assert_eq!(market["to"], market["holdout_start"]);
    let done: Vec<&Value> = msgs.iter().filter(|m| m["type"] == "variant").collect();
    let skipped = msgs
        .iter()
        .filter(|m| m["type"] == "variant_skipped")
        .count();
    assert_eq!(done.len() + skipped, variants);
    // cada variante manda su curva antes que sus métricas
    for d in &done {
        let v = &d["variant"];
        let first_curve = msgs
            .iter()
            .position(|m| m["type"] == "curve" && &m["variant"] == v);
        let metrics = msgs
            .iter()
            .position(|m| m["type"] == "variant" && &m["variant"] == v);
        assert!(first_curve.unwrap() < metrics.unwrap());
    }
    let s = &msgs.last().unwrap()["summary"];
    assert_eq!(s["n_tried"].as_u64().unwrap() as usize, done.len());
    assert!(
        s["selection_bias_label"]
            .as_str()
            .unwrap()
            .contains("sesgo de selección")
    );
    assert!(
        s["registry_row"]
            .as_str()
            .unwrap()
            .contains("descriptivo (barrido de variantes)")
    );
    assert!(s["dsr_trials"].as_u64().unwrap() >= 344 + 6);

    // el detalle de la mejor da las mismas métricas que el stream (determinista)
    let best = &s["best"];
    let detail = reply(
        call(
            &store,
            &sweep,
            "POST",
            DETAIL,
            Some(TOKEN),
            &json!({
                "strategy": lab_strategy(),
                "markets": ["US500", "US100"],
                "initial_equity": "10000",
                "instrument_id": best["instrument_id"],
                "variant": best["variant"]
            }),
        )
        .await,
    );
    assert_eq!(detail.status, 200, "{}", detail.body);
    let doc: Value = serde_json::from_str(&detail.body).unwrap();
    assert_valid(&json!({ "$ref": format!("{ID}#/$defs/detail") }), &doc);
    let streamed = done
        .iter()
        .find(|d| d["variant"] == best["variant"])
        .unwrap();
    assert_eq!(doc["metrics"], streamed["metrics"]);
    assert!(
        doc["selection_bias_label"]
            .as_str()
            .unwrap()
            .contains("mejor de 6")
    );
    for t in doc["trades"].as_array().unwrap() {
        assert_ne!(t["costs"]["total"], "0", "costos nunca en cero");
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn one_sweep_at_a_time_and_writes_are_checked() {
    let (mut store, sweep) = (Mem::new(), sweep_deps());
    store.delay_ms = 300;
    let req = json!({ "strategy": { "kind": "engine", "id": "confluence" }, "markets": ["US500"], "initial_equity": "10000" });
    let first = call(&store, &sweep, "POST", ROUTE, Some(TOKEN), &req).await;
    let second = reply(call(&store, &sweep, "POST", ROUTE, Some(TOKEN), &req).await);
    assert_eq!(second.status, 503);
    // termina el primero y se libera
    let msgs = messages(first).await;
    assert_eq!(msgs.last().unwrap()["type"], "done");
    let again = call(&store, &sweep, "POST", ROUTE, Some(TOKEN), &req).await;
    assert_eq!(messages(again).await.last().unwrap()["type"], "done");
    // sin token, sin capital, demasiados mercados, mercado desconocido, variante que no existe
    let r = reply(call(&store, &sweep, "POST", ROUTE, Some("otro"), &req).await);
    assert_eq!(r.status, 403);
    let mut bad = req.clone();
    bad["initial_equity"] = json!("0");
    assert_eq!(
        reply(call(&store, &sweep, "POST", ROUTE, Some(TOKEN), &bad).await).status,
        400
    );
    bad = req.clone();
    bad["markets"] = json!(["US500", "US100", "US30", "DE40", "UK100"]);
    assert_eq!(
        reply(call(&store, &sweep, "POST", ROUTE, Some(TOKEN), &bad).await).status,
        422
    );
    bad = req.clone();
    bad["markets"] = json!(["NOPE"]);
    assert_eq!(
        reply(call(&store, &sweep, "POST", ROUTE, Some(TOKEN), &bad).await).status,
        404
    );
    let mut d = req.clone();
    d["instrument_id"] = json!("US500");
    d["variant"] = json!(999);
    assert_eq!(
        reply(call(&store, &sweep, "POST", DETAIL, Some(TOKEN), &d).await).status,
        404
    );
    assert_eq!(
        reply(call(&store, &sweep, "GET", ROUTE, None, &req).await).status,
        405
    );
}
