//! Herramientas de las lecciones con datos o config (#925): rutas, el libro del presupuesto
//! global y los contratos. Store en memoria con valores sintéticos (no son datos de mercado).

use std::path::PathBuf;
use std::sync::Mutex;

use cfds_core::{Candle, DailyIndicator, DailyVolTercile, InstrumentId, Timeframe, VolTercile};
use cfds_gateway::academy_tools_data::{
    ATR_SHOW, AcademyDataDeps, DailyStore, M15Store, parse_ledger, respond_academy_data,
};
use cfds_indicators::DailyConfig;
use chrono::DateTime;
use chrono::{Datelike, Duration, NaiveDate, TimeZone, Utc};
use rust_decimal::dec;
use serde_json::Value;

const RESEARCH: &str = include_str!("../../../../config/research.toml");
const INDICATORS: &str = include_str!("../../../../config/indicators.toml");
const REGISTRO: &str = include_str!("../../../../docs/analysis/registro-de-resultados.md");
const RONDA2: &str = include_str!("../../../../docs/analysis/2026-11-ronda2-retornos-eur.csv");
const P5: &str = include_str!("../../../../docs/analysis/2026-11-programa-5-h51-serie-mensual.csv");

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

fn validate(contract: &str, body: &str) -> Value {
    let schema: Value =
        serde_json::from_str(&std::fs::read_to_string(contracts().join(contract)).unwrap())
            .unwrap();
    let v = jsonschema::options()
        .with_retriever(Local)
        .build(&schema)
        .unwrap();
    let doc: Value = serde_json::from_str(body).unwrap();
    let errors: Vec<String> = v.iter_errors(&doc).map(|e| e.to_string()).collect();
    assert!(errors.is_empty(), "{contract}: {errors:?}");
    doc
}

/// `n` días seguidos desde el 2026-11-02, con el rango que pidió la ruta.
struct Fake {
    n: usize,
    asked: Mutex<Option<(NaiveDate, NaiveDate)>>,
}

impl DailyStore for Fake {
    async fn daily(
        &self,
        instrument: &InstrumentId,
        cfg: &DailyConfig,
        from: NaiveDate,
        to: NaiveDate,
    ) -> Result<(Vec<DailyIndicator>, Vec<DailyVolTercile>), String> {
        *self.asked.lock().unwrap() = Some((from, to));
        let start = NaiveDate::from_ymd_opt(2026, 11, 2).unwrap();
        let days = (0..self.n).map(|i| start + Duration::days(i as i64));
        let published = |d: NaiveDate| {
            Utc.from_utc_datetime(&(d + Duration::days(1)).and_hms_opt(0, 0, 0).unwrap())
        };
        let ind = days
            .clone()
            .map(|day| DailyIndicator {
                instrument_id: instrument.clone(),
                day,
                published_at: published(day),
                atr_period: cfg.atr_period as u32,
                atr: Some(dec!(61.5)),
                realized_vol_window: cfg.realized_vol_window as u32,
                realized_vol: (day.day() % 2 == 0).then_some(dec!(0.0123)),
            })
            .collect();
        let ter = days
            .map(|day| DailyVolTercile {
                instrument_id: instrument.clone(),
                day,
                published_at: published(day),
                realized_vol_window: cfg.realized_vol_window as u32,
                history_years: cfg.vol_tercile_years,
                tercile: Some(VolTercile::Mid),
            })
            .collect();
        Ok((ind, ter))
    }
}

fn deps() -> AcademyDataDeps {
    AcademyDataDeps::from_config(RESEARCH, INDICATORS, REGISTRO, RONDA2, P5).unwrap()
}

fn today() -> NaiveDate {
    NaiveDate::from_ymd_opt(2026, 11, 30).unwrap()
}

/// 2026-11-30 10:07 UTC: la vela de las 09:45 ya cerró; la de las 10:00 no.
fn now() -> DateTime<Utc> {
    Utc.with_ymd_and_hms(2026, 11, 30, 10, 7, 0).unwrap()
}

impl M15Store for Fake {
    async fn m15(
        &self,
        instrument: &InstrumentId,
        from: DateTime<Utc>,
        to: DateTime<Utc>,
    ) -> Result<Vec<Candle>, String> {
        // 700 velas seguidas hasta la de las 10:00 (en curso); se filtran por el rango pedido
        let last = Utc.with_ymd_and_hms(2026, 11, 30, 10, 0, 0).unwrap();
        Ok((0..700)
            .rev()
            .map(|i| last - Duration::minutes(15 * i))
            .filter(|s| *s >= from && *s < to)
            .map(|start| {
                let k = rust_decimal::Decimal::from(start.timestamp() / 900 % 7);
                Candle {
                    instrument_id: instrument.clone(),
                    timeframe: Timeframe::M15,
                    start,
                    open: dec!(100) + k,
                    high: dec!(104) + k,
                    low: dec!(98) + k,
                    close: dec!(101) + k,
                    volume: None,
                }
            })
            .collect())
    }
}

async fn get(store: &Fake, path: &str, q: Option<&str>) -> cfds_gateway::Reply {
    respond_academy_data(store, &deps(), "GET", path, q, now()).await
}

fn fake(n: usize) -> Fake {
    Fake {
        n,
        asked: Mutex::new(None),
    }
}

#[test]
fn ledger_is_read_from_the_registro() {
    let rows = parse_ledger(REGISTRO).unwrap();
    assert!(rows[0].hypothesis.starts_with("W(0)"));
    assert_eq!(rows[0].wealth_after, "4,7500 %");
    assert!(parse_ledger("sin libro").is_err());
    assert_eq!(deps().ledger.unwrap().1, dec!(0.0475));
    // un libro ilegible no frena el arranque: solo la ruta falla
    assert!(
        AcademyDataDeps::from_config(RESEARCH, INDICATORS, "x", RONDA2, P5)
            .unwrap()
            .ledger
            .is_err()
    );
}

#[tokio::test]
async fn daily_vol_returns_the_last_days_and_matches_contract() {
    let store = fake(30);
    let r = get(
        &store,
        "/api/v1/academy/tools/daily_vol",
        Some("instrument=US500&days=5"),
    )
    .await;
    assert_eq!(r.status, 200, "{}", r.body);
    let v = validate("academy_tool_daily_vol.v1.schema.json", &r.body);
    assert_eq!(v["indicators"].as_array().unwrap().len(), 5);
    assert_eq!(v["terciles"].as_array().unwrap().len(), 5);
    assert_eq!(v["indicators"][4]["day"], "2026-12-01");
    let (from, to) = store.asked.lock().unwrap().unwrap();
    assert_eq!(to, today() + Duration::days(1));
    assert!(from < today() - Duration::days(5));
    // sin datos: listas vacías
    let r = get(
        &fake(0),
        "/api/v1/academy/tools/daily_vol",
        Some("instrument=US500"),
    )
    .await;
    validate("academy_tool_daily_vol.v1.schema.json", &r.body);
    for q in [
        "",
        "instrument=US500&days=0",
        "instrument=US500&days=121",
        "instrument=us 500",
    ] {
        let r = get(&fake(1), "/api/v1/academy/tools/daily_vol", Some(q)).await;
        assert_eq!(r.status, 400, "{q}");
    }
}

#[tokio::test]
async fn alpha_budget_matches_contract_and_rule() {
    let r = get(&fake(0), "/api/v1/academy/tools/alpha_budget", None).await;
    assert_eq!(r.status, 200, "{}", r.body);
    let v = validate("academy_tool_alpha_budget.v1.schema.json", &r.body);
    assert_eq!(v["wealth"], "0.0475");
    assert_eq!(v["next_bet"], "0.0125");
    assert_eq!(v["next_cost"], "0.012658");
    assert_eq!(v["wealth_after_next"], "0.034842");
}

#[tokio::test]
async fn edge_filter_matches_contract() {
    let r = get(
        &fake(0),
        "/api/v1/academy/tools/edge_filter",
        Some("sigma=40&cost=2.12"),
    )
    .await;
    let v = validate("academy_tool_edge_filter.v1.schema.json", &r.body);
    assert_eq!(
        (v["gross_edge"].as_str(), v["threshold"].as_str()),
        (Some("2"), Some("4.24"))
    );
    assert_eq!(
        (v["passes"].as_bool(), v["ic_is_default"].as_bool()),
        (Some(false), Some(true))
    );
    let r = get(
        &fake(0),
        "/api/v1/academy/tools/edge_filter",
        Some("sigma=25&cost=1.1&ic=0.088"),
    )
    .await;
    let v = validate("academy_tool_edge_filter.v1.schema.json", &r.body);
    assert_eq!(v["passes"], true);
    for q in [
        "sigma=40",
        "sigma=-1&cost=2",
        "sigma=1&cost=2&ic=x",
        "sigma=0&cost=2",
    ] {
        let r = get(&fake(0), "/api/v1/academy/tools/edge_filter", Some(q)).await;
        assert_eq!(r.status, 400, "{q}");
    }
}

#[tokio::test]
async fn unknown_route_and_method() {
    assert_eq!(
        get(&fake(0), "/api/v1/academy/tools/nada", None)
            .await
            .status,
        404
    );
    let r = respond_academy_data(
        &fake(0),
        &deps(),
        "POST",
        "/api/v1/academy/tools/alpha_budget",
        None,
        now(),
    )
    .await;
    assert_eq!(r.status, 405);
}

#[tokio::test]
async fn atr_uses_only_closed_candles_and_the_chosen_period() {
    let r = get(
        &fake(0),
        "/api/v1/academy/tools/atr",
        Some("instrument=US500&period=14"),
    )
    .await;
    assert_eq!(r.status, 200, "{}", r.body);
    let v = validate("academy_tool_atr.v1.schema.json", &r.body);
    let candles = v["candles"].as_array().unwrap();
    assert_eq!(candles.len(), ATR_SHOW);
    assert_eq!(v["atr"].as_array().unwrap().len(), ATR_SHOW);
    // la vela de las 10:00 está en curso: la última es la de las 09:45
    assert_eq!(candles.last().unwrap()["start"], "2026-11-30T09:45:00Z");
    assert!(v["atr"].as_array().unwrap().iter().all(Value::is_string));
    let r5 = get(
        &fake(0),
        "/api/v1/academy/tools/atr",
        Some("instrument=US500&period=5"),
    )
    .await;
    let v5: Value = serde_json::from_str(&r5.body).unwrap();
    assert_eq!(v5["period"], 5);
    assert_ne!(v5["atr"], v["atr"]);
    for q in [
        "instrument=US500",
        "instrument=US500&period=1",
        "instrument=US500&period=101",
        "period=14",
    ] {
        let r = get(&fake(0), "/api/v1/academy/tools/atr", Some(q)).await;
        assert_eq!(r.status, 400, "{q}");
    }
}

#[tokio::test]
async fn trend_r016_matches_contract() {
    let r = get(&fake(0), "/api/v1/academy/tools/trend_r016", None).await;
    assert_eq!(r.status, 200, "{}", r.body);
    let v = validate("academy_tool_trend.v1.schema.json", &r.body);
    assert_eq!(v["result_id"], "R016");
    assert_eq!(v["series"][0]["id"], "cartera");
    assert_eq!(v["series"][0]["months"].as_array().unwrap().len(), 153);
    // un CSV ilegible no frena el arranque: solo la ruta falla
    let d = AcademyDataDeps::from_config(RESEARCH, INDICATORS, REGISTRO, "x", P5).unwrap();
    let r = respond_academy_data(
        &fake(0),
        &d,
        "GET",
        "/api/v1/academy/tools/trend_r016",
        None,
        now(),
    )
    .await;
    assert_eq!(r.status, 500);
}

#[tokio::test]
async fn fvg_placebo_reproduces_r035_and_matches_contract() {
    let r = get(&fake(0), "/api/v1/academy/tools/fvg_placebo", None).await;
    assert_eq!(r.status, 200, "{}", r.body);
    let v = validate("academy_tool_fvg_placebo.v1.schema.json", &r.body);
    let s = &v["series"][0];
    assert_eq!(
        (s["timeframe"].as_str(), s["votes"].as_bool()),
        (Some("15m"), Some(true))
    );
    assert_eq!(s["months"].as_array().unwrap().len(), 153);
    // R035: −0,0233 ATR por mes; R036 (1 h): −0,063
    let mean = |x: &Value| {
        x["mean"]
            .as_str()
            .unwrap()
            .parse::<rust_decimal::Decimal>()
            .unwrap()
            .round_dp(4)
    };
    assert_eq!(mean(s), dec!(-0.0233));
    assert_eq!(mean(&v["series"][1]), dec!(-0.0629));
    assert_eq!(s["years"].as_array().unwrap().len(), 13);
}
