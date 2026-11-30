//! Ruta de la «Lente Bruni» (#968) con un store en memoria (velas sintéticas, nunca la base real).

use std::path::PathBuf;
use std::sync::Mutex;

use cfds_core::{Candle, FuturesBar, InstrumentId, Timeframe};
use cfds_gateway::bruni_lens::{LensConfig, LensSeries, LensStore, respond_bruni_lens};
use cfds_market_data::{CandleSource, Catalog, ExchangeCalendar};
use chrono::{DateTime, TimeDelta, Utc};
use rust_decimal::{Decimal, dec};
use serde_json::Value;

const GATEWAY: &str = include_str!("../../../../config/gateway.toml");
const RESEARCH: &str = include_str!("../../../../config/research.toml");
const CATALOG: &str = include_str!("../../../../config/instruments.toml");

fn config_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../../config")
}

fn calendar() -> ExchangeCalendar {
    let catalog = Catalog::from_toml(CATALOG).unwrap();
    ExchangeCalendar::load(&config_dir(), catalog.exchange_map()).unwrap()
}

fn validate(body: &str) -> Value {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../../contracts/bruni_lens.v1.schema.json");
    let schema: Value = serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap();
    let v = jsonschema::validator_for(&schema).unwrap();
    let doc: Value = serde_json::from_str(body).unwrap();
    let errors: Vec<String> = v.iter_errors(&doc).map(|e| e.to_string()).collect();
    assert!(errors.is_empty(), "bruni_lens.v1: {errors:?}");
    doc
}

fn us100() -> InstrumentId {
    "US100".parse().unwrap()
}

fn at(s: &str) -> DateTime<Utc> {
    s.parse().unwrap()
}

/// Una sesión del CME (EST) de barras de 1 minuto a `price`, y sus velas de 15 m.
fn session(d: &str, price: Decimal) -> (Vec<FuturesBar>, Vec<Candle>) {
    let start = at(&format!("{d}T23:00:00Z")) - TimeDelta::days(1);
    let bars: Vec<FuturesBar> = (0..23 * 60)
        .map(|k| FuturesBar {
            source: "test".into(),
            dataset: "GLBX.MDP3".into(),
            symbol: "NQ.c.0".into(),
            instrument_id: us100(),
            contract_id: 1,
            start: start + TimeDelta::minutes(k),
            open: price,
            high: price + dec!(1),
            low: price,
            close: price + dec!(1),
            volume: 10,
        })
        .collect();
    let m15 = bars
        .chunks(15)
        .map(|ch| Candle {
            instrument_id: us100(),
            timeframe: Timeframe::M15,
            start: ch[0].start,
            open: ch[0].open,
            high: ch.iter().map(|b| b.high).max().unwrap(),
            low: ch.iter().map(|b| b.low).min().unwrap(),
            close: ch[14].close,
            volume: Some(ch.iter().map(|b| Decimal::from(b.volume)).sum()),
        })
        .collect();
    (bars, m15)
}

struct Fake {
    asked: Mutex<Option<(CandleSource, DateTime<Utc>)>>,
}

impl LensStore for Fake {
    async fn series(
        &self,
        _id: &InstrumentId,
        source: CandleSource,
        when: DateTime<Utc>,
        _cfg: &LensConfig,
    ) -> Result<Option<LensSeries>, String> {
        *self.asked.lock().unwrap() = Some((source, when));
        let (mut bars, mut m15) = session("2024-01-09", dec!(100));
        let (b2, m2) = session("2024-01-10", dec!(110));
        bars.extend(b2);
        m15.extend(m2);
        if source == CandleSource::Ig {
            for c in &mut m15 {
                c.volume = None;
            }
        }
        Ok(Some(LensSeries {
            show_from: 50,
            bars: (source != CandleSource::Ig).then_some(bars),
            m15,
            // Un FOMC el 10-01 a las 19:00 UTC: excluye el día en las dos estrategias.
            releases_a: vec![at("2024-01-10T19:00:00Z")],
            releases_c: vec![at("2024-01-10T19:00:00Z")],
            rolls: Vec::new(),
        }))
    }
}

async fn get(q: &str) -> (u16, String) {
    let cfg = LensConfig::from_toml(GATEWAY, RESEARCH).unwrap();
    let fake = Fake {
        asked: Mutex::new(None),
    };
    let r = respond_bruni_lens(
        &fake,
        &cfg,
        &calendar(),
        "GET",
        Some(q),
        at("2024-01-11T00:00:00Z"),
    )
    .await;
    (r.status, r.body)
}

#[tokio::test]
async fn the_lens_of_the_futures_has_volume_and_profile() {
    let (status, body) = get("instrument=US100&source=futures").await;
    assert_eq!(status, 200, "{body}");
    let v = validate(&body);
    assert_eq!(v["source"], "futures");
    assert_eq!(v["volume"], true);
    assert_eq!(v["profile"], true);
    let candles = v["candles"].as_array().unwrap();
    assert_eq!(candles[0]["index"], 50, "show_from recorta la salida");
    assert_eq!(v["rules"]["body_points"], "15");
    assert_eq!(v["rules"]["trigger_margin_points"], "1.5");
    // El día del FOMC queda excluido: ninguna vela de ese día tiene el día sin dato fuerte.
    let fomc_day = candles
        .iter()
        .find(|c| c["start"] == "2024-01-10T15:00:00Z")
        .unwrap();
    assert_eq!(
        fomc_day["c"]["long"]["conditions"]["strong_data"],
        "not_met"
    );
    assert_eq!(fomc_day["c"]["long"]["conditions"]["window"], "met");
}

#[tokio::test]
async fn the_ig_cfd_has_no_volume_so_the_lens_says_no_data() {
    let (status, body) = get("instrument=US100&source=ig").await;
    assert_eq!(status, 200);
    let v = validate(&body);
    assert_eq!(v["volume"], false);
    for c in v["candles"].as_array().unwrap() {
        assert_eq!(c["c"]["long"]["conditions"]["volume"], "no_data");
        assert_eq!(c["c"]["short"]["conditions"]["displacement"], "no_data");
    }
}

#[tokio::test]
async fn only_get_on_us100_with_valid_params() {
    assert_eq!(get("instrument=US500").await.0, 404);
    assert_eq!(get("instrument=US100&source=cfd").await.0, 400);
    assert_eq!(get("source=futures").await.0, 400);
    assert_eq!(get("instrument=US100&before=ayer").await.0, 400);
    let cfg = LensConfig::from_toml(GATEWAY, RESEARCH).unwrap();
    let fake = Fake {
        asked: Mutex::new(None),
    };
    let r = respond_bruni_lens(&fake, &cfg, &calendar(), "POST", None, Utc::now()).await;
    assert_eq!(r.status, 405);
    // Sin `source`, los futuros; `before` nunca pasa de ahora.
    let now = at("2024-01-11T00:00:00Z");
    respond_bruni_lens(
        &fake,
        &cfg,
        &calendar(),
        "GET",
        Some("instrument=US100&before=2030-01-01T00:00:00Z"),
        now,
    )
    .await;
    assert_eq!(
        *fake.asked.lock().unwrap(),
        Some((CandleSource::Futures, now))
    );
}

#[test]
fn the_repo_config_loads_with_the_frozen_rules() {
    let cfg = LensConfig::from_toml(GATEWAY, RESEARCH).unwrap();
    assert_eq!(cfg.instruments, vec![us100()]);
    assert_eq!(cfg.cfg4.body_points, dec!(15));
    assert_eq!(cfg.cfg.trigger_margin, dec!(1.5));
    assert!(cfg.lookback > cfg.show);
}
