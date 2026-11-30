//! Backtest visual del gateway (#965): opciones y reproducción (la confluencia del motor y una
//! spec del Laboratorio) con contrato, el rechazo del fuera de muestra, el tope de días, el
//! timeframe de la estrategia del motor y los chequeos de escritura. Las velas son sintéticas,
//! dentro de la sesión de contado de XNYS (sin feriados); nunca la base real.

use std::path::PathBuf;

use cfds_backtest::BacktestConfig;
use cfds_core::{Candle, FxRate, InstrumentId, ReferenceRate, Timeframe};
use cfds_gateway::Reply;
use cfds_gateway::backtest_replay::{
    BacktestReplayDeps, OPTIONS, ROUTE, ReplayConfigTexts, ReplayStore, respond_backtest_replay,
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
    "https://github.com/AlexeiSouyris/CFDsTrader/contracts/backtest_replay.v1.schema.json";

fn contract() -> Value {
    serde_json::from_str(
        &std::fs::read_to_string(contracts().join("backtest_replay.v1.schema.json")).unwrap(),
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

struct Mem {
    m15: Vec<Candle>,
    h1: Vec<Candle>,
    last: DateTime<Utc>,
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

struct Req<'a> {
    method: &'a str,
    path: &'a str,
    token: Option<&'a str>,
    body: String,
}

async fn call(store: &Mem, r: Req<'_>) -> Reply {
    let req = HttpIn {
        method: r.method,
        path: r.path,
        token: r.token,
        content_type: Some("application/json"),
        body: r.body.as_bytes(),
    };
    respond_backtest_replay(store, &deps(), Some(TOKEN), req).await
}

fn post(body: &Value) -> Req<'static> {
    Req {
        method: "POST",
        path: ROUTE,
        token: Some(TOKEN),
        body: body.to_string(),
    }
}

fn body(r: &Reply) -> Value {
    serde_json::from_str(&r.body).unwrap_or_else(|_| panic!("no es JSON: {}", r.body))
}

fn engine_request(from: &str, to: &str) -> Value {
    json!({
        "strategy": { "kind": "engine", "id": "confluence" },
        "instrument_id": "US500",
        "timeframe": "15m",
        "from": from,
        "to": to,
        "initial_equity": "10000"
    })
}

fn lab_request() -> Value {
    json!({
        "strategy": { "kind": "lab", "spec": {
            "catalog_version": 1,
            "market": { "instrument_id": "US500", "source": "futures", "timeframe": "15m" },
            "direction": "both",
            "entry": [{ "type": "ma_cross", "params": { "average": "ema", "fast": 5, "slow": 20 } }],
            "filters": [],
            "stop": { "type": "atr", "params": { "period": 14, "k": "1.5" } },
            "exit": { "type": "time_target", "params": { "max_candles": 8, "target_r": "2" } },
            "risk_pct": "0.5",
            "cost_multiplier": "1.5",
            "period": { "from": "2020-01-01T00:00:00Z", "to": "2020-02-01T00:00:00Z" },
            "mode": "exploratory"
        } },
        "instrument_id": "US500",
        "timeframe": "15m",
        "from": "2024-01-22T00:00:00Z",
        "to": "2024-02-17T00:00:00Z",
        "initial_equity": "10000"
    })
}

/// Lo que vale para toda reproducción: contrato, eventos dentro de su vela y costos.
fn check(doc: &Value) {
    assert_valid(&contract(), doc);
    let candles = doc["candles"].as_array().unwrap();
    assert!(!candles.is_empty());
    assert_eq!(doc["equity"].as_array().unwrap().len(), candles.len());
    for e in doc["events"].as_array().unwrap() {
        let c = &candles[e["index"].as_u64().unwrap() as usize];
        let at = utc(e["at"].as_str().unwrap());
        let start = utc(c["start"].as_str().unwrap());
        assert!(at >= start && at <= start + TimeDelta::minutes(15), "{e}");
    }
    for t in doc["trades"].as_array().unwrap() {
        let total: Decimal = t["costs"]["total"].as_str().unwrap().parse().unwrap();
        assert!(total > Decimal::ZERO, "{t}");
    }
    // Nada del fuera de muestra.
    assert!(utc(doc["to"].as_str().unwrap()) <= utc(doc["holdout_start"].as_str().unwrap()));
}

#[tokio::test]
async fn options_list_the_instruments_with_their_research_period() {
    let r = call(
        &Mem::new(),
        Req {
            method: "GET",
            path: OPTIONS,
            token: None,
            body: String::new(),
        },
    )
    .await;
    assert_eq!(r.status, 200, "{}", r.body);
    let doc = body(&r);
    assert_valid(&json!({ "$ref": format!("{ID}#/$defs/options") }), &doc);
    let ids: Vec<&str> = doc["instruments"]
        .as_array()
        .unwrap()
        .iter()
        .map(|i| i["instrument_id"].as_str().unwrap())
        .collect();
    // Solo los que tienen velas guardadas.
    assert_eq!(ids, ["US500"]);
    assert_eq!(doc["strategies"][0]["id"], "confluence");
}

#[tokio::test]
async fn the_engine_strategy_replays_the_research_period() {
    let req = engine_request("2024-01-22T00:00:00Z", "2024-02-17T00:00:00Z");
    assert_valid(&json!({ "$ref": format!("{ID}#/$defs/request") }), &req);
    let r = call(&Mem::new(), post(&req)).await;
    assert_eq!(r.status, 200, "{}", r.body);
    let doc = body(&r);
    check(&doc);
    assert_eq!(doc["strategy"]["kind"], "engine");
    assert_eq!(doc["lines"][0]["id"], "sma");
    // La primera vela es la del tramo: el calentamiento no se muestra.
    assert_eq!(doc["candles"][0]["start"], "2024-01-22T14:30:00Z");
}

#[tokio::test]
async fn a_lab_spec_replays_with_its_period_replaced() {
    let req = lab_request();
    assert_valid(&json!({ "$ref": format!("{ID}#/$defs/request") }), &req);
    let r = call(&Mem::new(), post(&req)).await;
    assert_eq!(r.status, 200, "{}", r.body);
    let doc = body(&r);
    check(&doc);
    assert_eq!(doc["strategy"]["kind"], "lab");
    assert_eq!(doc["strategy"]["cost_multiplier"], "1.5");
    assert!(doc["strategy"]["spec_sha256"].as_str().unwrap().len() == 64);
    assert!(!doc["trades"].as_array().unwrap().is_empty());
    let notes = doc["notes"].to_string();
    assert!(notes.contains("× 1"), "{notes}");
}

#[tokio::test]
async fn a_range_that_reaches_the_out_of_sample_months_is_rejected() {
    let r = call(
        &Mem::new(),
        post(&engine_request(
            "2025-12-01T00:00:00Z",
            "2026-01-15T00:00:00Z",
        )),
    )
    .await;
    assert_eq!(r.status, 422, "{}", r.body);
    assert!(r.body.contains("fuera de muestra"), "{}", r.body);
    // Una spec también: el período se reemplaza por el tramo pedido.
    let mut lab = lab_request();
    lab["from"] = json!("2025-12-01T00:00:00Z");
    lab["to"] = json!("2026-01-15T00:00:00Z");
    let r = call(&Mem::new(), post(&lab)).await;
    assert_eq!(r.status, 422, "{}", r.body);
}

#[tokio::test]
async fn bad_requests_are_rejected_with_a_clear_message() {
    let store = Mem::new();
    // Más largo que [backtest_replay] max_days.
    let r = call(
        &store,
        post(&engine_request(
            "2020-01-01T00:00:00Z",
            "2021-01-01T00:00:00Z",
        )),
    )
    .await;
    assert_eq!(r.status, 422);
    assert!(r.body.contains("máximo"), "{}", r.body);
    // La del motor decide en 15m.
    let mut req = engine_request("2024-01-22T00:00:00Z", "2024-02-17T00:00:00Z");
    req["timeframe"] = json!("1h");
    assert_eq!(call(&store, post(&req)).await.status, 422);
    // Un instrumento sin velas de futuros en el catálogo.
    req["timeframe"] = json!("15m");
    req["instrument_id"] = json!("ZZZ");
    assert_eq!(call(&store, post(&req)).await.status, 404);
    // Sin token, ni se lee el pedido.
    let mut no_token = post(&engine_request(
        "2024-01-22T00:00:00Z",
        "2024-02-17T00:00:00Z",
    ));
    no_token.token = None;
    assert_eq!(call(&store, no_token).await.status, 403);
    // Fechas al revés y capital cero.
    let r = call(
        &store,
        post(&engine_request(
            "2024-02-17T00:00:00Z",
            "2024-01-22T00:00:00Z",
        )),
    )
    .await;
    assert_eq!(r.status, 400);
    let mut zero = engine_request("2024-01-22T00:00:00Z", "2024-02-17T00:00:00Z");
    zero["initial_equity"] = json!("0");
    assert_eq!(call(&store, post(&zero)).await.status, 400);
    // Método equivocado.
    let get = Req {
        method: "GET",
        path: ROUTE,
        token: None,
        body: String::new(),
    };
    assert_eq!(call(&store, get).await.status, 405);
}
