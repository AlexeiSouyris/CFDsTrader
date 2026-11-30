//! Ruta de la absorción aproximada (#916) con un store en memoria (velas sintéticas, nunca la
//! base real).

use std::path::PathBuf;
use std::sync::Mutex;

use cfds_core::{
    Candle, InstrumentId, LiquidityLevel, LiquidityLevelKind, LiquidityLevelState, Timeframe,
};
use cfds_gateway::absorption::{
    AbsorptionSeries, AbsorptionStore, AbsorptionViewConfig, liquidity_level, respond_absorption,
    session_level_list,
};
use cfds_liquidity::{LevelOrigin, LevelRole};
use cfds_market_data::{CandleSource, Catalog, ExchangeCalendar};
use chrono::{DateTime, TimeDelta, Utc};
use rust_decimal::{Decimal, dec};
use serde_json::Value;

const GATEWAY: &str = include_str!("../../../../config/gateway.toml");
const LIQUIDITY: &str = include_str!("../../../../config/liquidity.toml");
const PATTERNS: &str = include_str!("../../../../config/patterns.toml");
const SESSION_FLOW: &str = include_str!("../../../../config/session_flow.toml");
const CATALOG: &str = include_str!("../../../../config/instruments.toml");

fn config_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../../config")
}

fn calendar() -> ExchangeCalendar {
    let catalog = Catalog::from_toml(CATALOG).unwrap();
    ExchangeCalendar::load(&config_dir(), catalog.exchange_map()).unwrap()
}

fn cfg() -> AbsorptionViewConfig {
    AbsorptionViewConfig::from_toml(GATEWAY, LIQUIDITY, PATTERNS, SESSION_FLOW).unwrap()
}

fn validate(body: &str) -> Value {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../../contracts/absorption.v1.schema.json");
    let schema: Value = serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap();
    let v = jsonschema::validator_for(&schema).unwrap();
    let doc: Value = serde_json::from_str(body).unwrap();
    let errors: Vec<String> = v.iter_errors(&doc).map(|e| e.to_string()).collect();
    assert!(errors.is_empty(), "absorption.v1: {errors:?}");
    doc
}

fn at(s: &str) -> DateTime<Utc> {
    s.parse().unwrap()
}

fn us100() -> InstrumentId {
    "US100".parse().unwrap()
}

/// Velas de 15 m del 2024-01-08 al 2024-01-10 a 100 (rango 2, volumen 100) y, a las 15:00 UTC del
/// 10, la vela de absorción: mínimo 99,4, rango 0,8 y volumen 300.
fn m15() -> Vec<Candle> {
    let start = at("2024-01-08T00:00:00Z");
    let absorption = at("2024-01-10T15:00:00Z");
    (0..3 * 96)
        .map(|k| {
            let s = start + TimeDelta::minutes(15) * k;
            let (o, h, l, c, v) = if s == absorption {
                (dec!(99.6), dec!(100.2), dec!(99.4), dec!(100), 300)
            } else {
                (dec!(100), dec!(101), dec!(99), dec!(100), 100)
            };
            Candle {
                instrument_id: "US100.FUT".parse().unwrap(),
                timeframe: Timeframe::M15,
                start: s,
                open: o,
                high: h,
                low: l,
                close: c,
                volume: Some(Decimal::from(v)),
            }
        })
        .collect()
}

fn pdl(price: Decimal) -> LiquidityLevel {
    LiquidityLevel {
        instrument_id: "US100.FUT".parse().unwrap(),
        kind: LiquidityLevelKind::Pdl,
        session: None,
        price,
        exists_from: at("2024-01-09T00:00:00Z"),
        state: LiquidityLevelState::Intact,
        state_changed_at: None,
        expired_at: None,
    }
}

struct Fake {
    asked: Mutex<Option<CandleSource>>,
}

impl AbsorptionStore for Fake {
    async fn series(
        &self,
        _id: &InstrumentId,
        source: CandleSource,
        _at: DateTime<Utc>,
        _cfg: &AbsorptionViewConfig,
    ) -> Result<Option<AbsorptionSeries>, String> {
        *self.asked.lock().unwrap() = Some(source);
        Ok(Some(AbsorptionSeries {
            m15: m15(),
            levels: vec![pdl(dec!(99.4))],
            show_from: 96,
        }))
    }
}

async fn get(q: &str) -> (u16, String, Option<CandleSource>) {
    let fake = Fake {
        asked: Mutex::new(None),
    };
    let r = respond_absorption(
        &fake,
        &cfg(),
        &calendar(),
        "GET",
        Some(q),
        at("2024-01-11T00:00:00Z"),
    )
    .await;
    let asked = *fake.asked.lock().unwrap();
    (r.status, r.body, asked)
}

#[tokio::test]
async fn the_futures_mark_the_absorption_at_the_level() {
    let (status, body, asked) = get("instrument=US100&source=futures").await;
    assert_eq!(status, 200, "{body}");
    assert_eq!(asked, Some(CandleSource::Futures));
    let v = validate(&body);
    assert_eq!(v["volume"], true);
    assert_eq!(v["provisional"], true);
    assert_eq!(v["as_of"], "2024-01-11T00:00:00Z");
    assert_eq!(v["params"]["min_relative_volume"], "2");
    assert_eq!(v["params"]["max_range_atr"], "0.5");
    let events = v["events"].as_array().unwrap();
    let support: Vec<&Value> = events.iter().filter(|e| e["side"] == "support").collect();
    assert_eq!(support.len(), 1, "{events:?}");
    let e = support[0];
    assert_eq!(e["start"], "2024-01-10T15:00:00Z");
    assert_eq!(e["relative_volume"], "3");
    assert_eq!(e["confirmation"], "expired");
    assert!(
        e["levels"]
            .as_array()
            .unwrap()
            .iter()
            .any(|l| l["origin"] == "liquidity" && l["kind"] == "pdl" && l["price"] == "99.4"),
        "{e}"
    );
}

#[tokio::test]
async fn the_cfd_has_no_volume_so_there_is_no_data() {
    let (status, body, asked) = get("instrument=US100&source=ig").await;
    assert_eq!(status, 200, "{body}");
    assert_eq!(asked, None, "con IG no se lee nada");
    let v = validate(&body);
    assert_eq!(v["volume"], false);
    assert_eq!(v["as_of"], Value::Null);
    assert!(v["events"].as_array().unwrap().is_empty());
}

#[tokio::test]
async fn bad_requests() {
    assert_eq!(get("source=futures").await.0, 400);
    assert_eq!(get("instrument=US100&source=nyse").await.0, 400);
    assert_eq!(get("instrument=US100&before=2024-01-10").await.0, 400);
    let fake = Fake {
        asked: Mutex::new(None),
    };
    let r = respond_absorption(
        &fake,
        &cfg(),
        &calendar(),
        "POST",
        Some("instrument=US100"),
        at("2024-01-11T00:00:00Z"),
    )
    .await;
    assert_eq!(r.status, 405);
}

#[test]
fn liquidity_levels_live_until_swept_broken_or_expired() {
    let mut l = pdl(dec!(99.4));
    let a = liquidity_level(&l);
    assert_eq!((a.role, a.until), (LevelRole::Support, None));
    l.state = LiquidityLevelState::Swept;
    l.state_changed_at = Some(at("2024-01-10T10:00:00Z"));
    assert_eq!(liquidity_level(&l).until, l.state_changed_at);
    let mut h = pdl(dec!(101));
    h.kind = LiquidityLevelKind::SessionHigh;
    h.session = Some(cfds_core::LiquiditySession::Ny);
    h.expired_at = Some(at("2024-01-12T00:00:00Z"));
    let b = liquidity_level(&h);
    assert_eq!(b.role, LevelRole::Resistance);
    assert_eq!(b.kind, "session_high_ny");
    assert_eq!(b.until, h.expired_at);
}

#[test]
fn session_levels_exist_from_their_window_until_the_close() {
    let c = cfg();
    let cal = calendar();
    let session = cal.session_for(&us100()).unwrap();
    let levels = session_level_list(&m15(), session, &us100(), &c.session);
    assert!(!levels.is_empty());
    assert!(levels.iter().all(|l| l.origin == LevelOrigin::Session));
    assert!(levels.iter().all(|l| l.until.is_some_and(|u| l.from < u)));
    let roles = |k: &str| {
        levels
            .iter()
            .filter(|l| l.kind == k)
            .map(|l| l.role)
            .collect::<Vec<_>>()
    };
    assert!(roles("pd_high").iter().all(|r| *r == LevelRole::Resistance));
    assert!(roles("or_low").iter().all(|r| *r == LevelRole::Support));
    assert!(!roles("pd_poc").is_empty());
    assert!(roles("pd_poc").iter().all(|r| *r == LevelRole::Both));
    // Sin tick del instrumento (no está en [session_levels] ticks), ninguno.
    let none = session_level_list(&m15(), session, &"XAUUSD".parse().unwrap(), &c.session);
    assert!(none.is_empty());
}
