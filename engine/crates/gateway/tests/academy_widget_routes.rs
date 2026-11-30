//! Rutas de los interactivos de las lecciones (#925): contratos, anti-CSRF, códigos y que no
//! guardan nada. Las velas son sintéticas (de lunes a viernes, 2011–2016); la config es la del
//! repo.

use std::path::PathBuf;

use cfds_academy::AcademyConfig;
use cfds_academy::replay::{BarRange, BarStore};
use cfds_academy::widgets::{NewsRelease, ReleaseStore};
use cfds_backtest::BacktestConfig;
use cfds_core::{Candle, InstrumentId, Timeframe};
use cfds_gateway::Reply;
use cfds_gateway::academy::AcademyRoutes;
use cfds_gateway::academy_replay::ReplayDeps;
use cfds_gateway::academy_widgets::{WidgetRoute, is_widget_route, respond_widgets, route};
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

/// Velas sintéticas; `empty` = la base no tiene velas de nada.
struct Synthetic {
    empty: bool,
}

impl BarStore for Synthetic {
    async fn range(&self, _: &InstrumentId, _: Timeframe) -> Result<Option<BarRange>, String> {
        if self.empty {
            return Ok(None);
        }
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
                    low: open - Decimal::from(5),
                    close: open + Decimal::ONE,
                    volume: Some(Decimal::from(100 + t.timestamp() / 900 % 13)),
                });
            }
            t += tf.duration();
        }
        Ok(out)
    }
}

/// Un CPI y un FOMC dentro del período de investigación de las velas sintéticas.
struct Releases;

impl ReleaseStore for Releases {
    async fn releases(
        &self,
        from: DateTime<Utc>,
        to: DateTime<Utc>,
    ) -> Result<Vec<NewsRelease>, String> {
        Ok(["2013-05-15T12:30:00Z", "2014-09-17T18:00:00Z"]
            .into_iter()
            .map(|t| NewsRelease {
                series: "cpi".into(),
                published_at: t.parse().unwrap(),
            })
            .filter(|r| r.published_at >= from && r.published_at <= to)
            .collect())
    }
}

fn calendar() -> ExchangeCalendar {
    let catalog = Catalog::from_toml(CATALOG).unwrap();
    let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../../config");
    ExchangeCalendar::load(&dir, catalog.exchange_map()).unwrap()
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

async fn call(
    store: &Synthetic,
    method: &str,
    path: &str,
    token: Option<&str>,
    body: Value,
) -> Reply {
    let academy = AcademyConfig::from_toml(ACADEMY).unwrap();
    let deps = ReplayDeps::from_config(
        &academy,
        &Catalog::from_toml(CATALOG).unwrap(),
        &RiskConfig::from_toml(RISK).unwrap(),
        &BacktestConfig::from_toml(BACKTEST).unwrap(),
        SPLIT,
        PATTERNS,
    )
    .unwrap()
    .with_session_flow(&academy, SESSION_FLOW, &calendar())
    .unwrap();
    let routes = AcademyRoutes::from_toml(GATEWAY).unwrap();
    let body = serde_json::to_vec(&body).unwrap();
    let req = HttpIn {
        method,
        path,
        token,
        content_type: Some("application/json"),
        body: &body,
    };
    let now = "2026-11-30T12:00:00Z".parse().unwrap();
    respond_widgets(
        store,
        &Releases,
        &deps,
        &academy,
        &routes,
        Some(TOKEN),
        req,
        now,
    )
    .await
}

async fn post(path: &str, body: Value) -> Reply {
    call(&Synthetic { empty: false }, "POST", path, Some(TOKEN), body).await
}

fn ok(r: &Reply) -> Value {
    assert_eq!(r.status, 200, "{}", r.body);
    serde_json::from_str(&r.body).unwrap()
}

const PNL: &str = "/api/v1/academy/widgets/position_pnl";
const SPREAD: &str = "/api/v1/academy/widgets/candle_spread";
const NEWS: &str = "/api/v1/academy/widgets/news_fill";
const FLOW: &str = "/api/v1/academy/widgets/session_flow";

#[tokio::test]
async fn session_flow_answers_with_its_contract() {
    let doc = ok(&post(FLOW, json!({"seed": "11"})).await);
    assert_valid("academy_session_flow.v1.schema.json", &doc);
    assert_eq!(doc["instrument_id"], json!("US500"));
    let n = doc["candles"].as_array().unwrap().len();
    assert_eq!(doc["flow"].as_array().unwrap().len(), n);
    assert_eq!(doc["atr"].as_array().unwrap().len(), n);
    let kinds: Vec<&str> = doc["levels"]
        .as_array()
        .unwrap()
        .iter()
        .map(|l| l["kind"].as_str().unwrap())
        .collect();
    for k in [
        "or_high", "or_low", "ib_high", "pd_high", "pd_low", "pd_poc", "on_high",
    ] {
        assert!(kinds.contains(&k), "{k} en {kinds:?}");
    }
    // el día y su sesión anterior, antes del fuera de muestra (las velas son de 2011–2016)
    assert!(doc["close"].as_str().unwrap() < "2016");
    assert_eq!(
        ok(&post(FLOW, json!({"seed": "11"})).await),
        doc,
        "misma semilla, mismo día"
    );
    assert_eq!(
        post(FLOW, json!({"instrument_id": "DE40"})).await.status,
        400
    );
    let empty = call(
        &Synthetic { empty: true },
        "POST",
        FLOW,
        Some(TOKEN),
        json!({}),
    )
    .await;
    assert_eq!(empty.status, 503, "{}", empty.body);
    // sin el token anti-CSRF, no
    let no_token = call(&Synthetic { empty: false }, "POST", FLOW, None, json!({})).await;
    assert_ne!(no_token.status, 200);
}

#[tokio::test]
async fn news_fill_answers_with_its_contract() {
    let doc = ok(&post(NEWS, json!({"seed": "5"})).await);
    assert_valid("academy_news_fill.v1.schema.json", &doc);
    assert_eq!(doc["instrument_id"], json!("US500"));
    let n = doc["bars"].as_array().unwrap().len();
    assert_eq!(doc["executions"].as_array().unwrap().len(), n);
    assert_eq!(doc["executions"][n - 1], json!(null));
    assert_eq!(
        ok(&post(NEWS, json!({"seed": "5"})).await),
        doc,
        "misma semilla, mismo día"
    );
    let bad = post(NEWS, json!({"instrument_id": "DE40"})).await;
    assert_eq!(bad.status, 400, "{}", bad.body);
    let empty = call(
        &Synthetic { empty: true },
        "POST",
        NEWS,
        Some(TOKEN),
        json!({}),
    )
    .await;
    assert_eq!(empty.status, 503, "{}", empty.body);
}

/// #956: un solo despacho para todas las rutas de los interactivos, cada una a su submódulo.
#[test]
fn every_widget_route_has_one_dispatcher() {
    let cases = [
        (
            "/api/v1/academy/widgets/position_pnl",
            Some(WidgetRoute::Market),
        ),
        (
            "/api/v1/academy/widgets/news_fill",
            Some(WidgetRoute::Market),
        ),
        ("/api/v1/academy/tools/daily_vol", Some(WidgetRoute::Data)),
        (
            "/api/v1/academy/tools/alpha_budget",
            Some(WidgetRoute::Data),
        ),
        ("/api/v1/academy/tools/edge_filter", Some(WidgetRoute::Data)),
        ("/api/v1/academy/tools/atr", Some(WidgetRoute::Data)),
        ("/api/v1/academy/tools/trend_r016", Some(WidgetRoute::Data)),
        ("/api/v1/academy/tools/fvg_placebo", Some(WidgetRoute::Data)),
        ("/api/v1/academy/tools/r", Some(WidgetRoute::Tools)),
        ("/api/v1/academy/tools/streak", Some(WidgetRoute::Tools)),
        ("/api/v1/academy/tools/nada", Some(WidgetRoute::Tools)),
        ("/api/v1/academy/catalog", None),
        ("/api/v1/academy/replay", None),
    ];
    for (path, want) in cases {
        assert_eq!(route(path), want, "{path}");
    }
}

#[test]
fn only_widget_paths_are_widget_routes() {
    assert!(is_widget_route(PNL));
    assert!(!is_widget_route("/api/v1/academy/catalog"));
    assert!(!is_widget_route("/api/v1/academy/replay"));
}

#[tokio::test]
async fn position_pnl_answers_with_its_contract() {
    let doc = ok(&post(
        PNL,
        json!({"side": "short", "size": "1", "entry": "25000", "exit": "25040"}),
    )
    .await);
    assert_valid("academy_position_pnl.v1.schema.json", &doc);
    assert_eq!(
        (&doc["points"], &doc["result"]),
        (&json!("-40"), &json!("-40"))
    );
    let bad = post(
        PNL,
        json!({"side": "long", "size": "0", "entry": "1", "exit": "1"}),
    )
    .await;
    assert_eq!(bad.status, 400, "{}", bad.body);
}

#[tokio::test]
async fn candle_spread_answers_with_its_contract_and_the_catalog_spread() {
    let body = json!({"instrument_id": "US500", "seed": "42", "stop_points": "4"});
    let doc = ok(&post(SPREAD, body.clone()).await);
    assert_valid("academy_candle_spread.v1.schema.json", &doc);
    // spread típico de US500 en config/instruments.toml, rango sintético de 9 puntos
    let catalog = Catalog::from_toml(CATALOG).unwrap();
    let id = InstrumentId::try_from("US500".to_owned()).unwrap();
    let spread = cfds_backtest::market_terms_from_catalog(&catalog, &id)
        .unwrap()
        .costs
        .spread;
    assert_eq!(doc["spread_points"], json!(spread.to_string()));
    assert_eq!(doc["range_points"], json!("9"));
    assert_eq!(doc["seed"], json!("42"));
    // misma semilla, misma vela; sin semilla, el gateway la pone
    assert_eq!(ok(&post(SPREAD, body).await), doc);
    let fresh = ok(&post(SPREAD, json!({})).await);
    assert_eq!(
        fresh["instrument_id"],
        json!("US500"),
        "sin instrumento, el primero del replay"
    );
    assert!(fresh["seed"].as_str().unwrap().parse::<u64>().is_ok());
}

#[tokio::test]
async fn bad_requests_get_their_status() {
    let cases = [
        (json!({"instrument_id": "DE40"}), 400),
        (json!({"instrument_id": "US500", "seed": "-1"}), 400),
        (json!({"instrument_id": "US500", "stop_points": "0"}), 400),
        (json!({"instrument_id": "US500", "x": 1}), 400),
    ];
    for (body, status) in cases {
        let r = post(SPREAD, body.clone()).await;
        assert_eq!(r.status, status, "{body}: {}", r.body);
    }
    let empty = call(
        &Synthetic { empty: true },
        "POST",
        SPREAD,
        Some(TOKEN),
        json!({"instrument_id": "US500"}),
    )
    .await;
    assert_eq!(empty.status, 503, "{}", empty.body);
    let no_token = call(&Synthetic { empty: false }, "POST", PNL, None, json!({})).await;
    assert_eq!(no_token.status, 403, "{}", no_token.body);
    let get = call(
        &Synthetic { empty: false },
        "GET",
        SPREAD,
        None,
        json!(null),
    )
    .await;
    assert_eq!(get.status, 405);
    let unknown = post("/api/v1/academy/widgets/nada", json!({})).await;
    assert_eq!(unknown.status, 404);
}
