//! VWAP de sesión de la vista (#1087) con velas sintéticas (nunca la base real): el bloque sigue
//! `session_vwap.v1`, sin volumen dice `no_volume` y el valor de una vela cerrada no depende de
//! dónde empiece la vista (calentamiento desde la apertura de su sesión).

use std::path::PathBuf;

use cfds_core::{Candle, InstrumentId, Timeframe};
use cfds_gateway::vwap::{ViewVwap, session_windows};
use cfds_indicators::VwapConfig;
use cfds_market_data::{Catalog, ExchangeCalendar};
use chrono::{DateTime, TimeDelta, Utc};
use rust_decimal::Decimal;
use serde_json::Value;

fn config_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../../config")
}

fn vv() -> ViewVwap {
    let catalog = Catalog::from_toml(include_str!("../../../../config/instruments.toml")).unwrap();
    ViewVwap {
        config: VwapConfig::from_toml(include_str!("../../../../config/vwap.toml")).unwrap(),
        calendar: ExchangeCalendar::load(&config_dir(), catalog.exchange_map()).unwrap(),
    }
}

fn validate(doc: &Value) {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../../contracts/session_vwap.v1.schema.json");
    let schema: Value = serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap();
    let v = jsonschema::validator_for(&schema).unwrap();
    let errors: Vec<String> = v.iter_errors(doc).map(|e| e.to_string()).collect();
    assert!(errors.is_empty(), "session_vwap.v1: {errors:?}");
}

fn at(s: &str) -> DateTime<Utc> {
    s.parse().unwrap()
}

fn us500() -> InstrumentId {
    "US500".parse().unwrap()
}

/// Velas de 15 m de lunes 2024-03-04 a miércoles 2024-03-06, las 24 horas (como el futuro), con
/// volumen salvo `volume = false`.
fn m15(volume: bool) -> Vec<Candle> {
    let t0 = at("2024-03-04T00:00:00Z");
    (0..(3 * 96))
        .map(|k: i64| {
            let x = Decimal::from(5000 + (k * 7) % 23);
            Candle {
                instrument_id: us500(),
                timeframe: Timeframe::M15,
                start: t0 + TimeDelta::minutes(15 * k),
                open: x,
                high: x + Decimal::from(3),
                low: x - Decimal::from(2),
                close: x + Decimal::ONE,
                volume: volume.then(|| Decimal::from(100 + k % 50)),
            }
        })
        .collect()
}

#[test]
fn the_block_follows_the_contract_and_only_has_values_in_the_session() {
    let bars = m15(true);
    let block = vv().block(&us500(), &[], &bars);
    assert_eq!(block.status, "ok");
    assert_eq!(block.exchange.as_deref(), Some("XNYS"));
    assert_eq!(block.points.len(), bars.len());
    // XNYS 09:30–16:00 de Nueva York = 14:30–21:00 UTC en marzo antes del cambio de horario.
    let open = bars
        .iter()
        .position(|c| c.start == at("2024-03-04T14:30:00Z"))
        .unwrap();
    assert!(block.points[open].is_none(), "calentamiento: min_bars = 2");
    assert!(block.points[open + 1].is_some());
    let close = bars
        .iter()
        .position(|c| c.start == at("2024-03-04T21:00:00Z"))
        .unwrap();
    assert!(block.points[close - 1].is_some() && block.points[close].is_none());
    let doc = serde_json::to_value(&block).unwrap();
    validate(&doc);
    assert_eq!(doc["bands"], serde_json::json!(["1", "2", "3"]));
}

#[test]
fn without_volume_there_is_no_vwap() {
    let block = vv().block(&us500(), &[], &m15(false));
    assert_eq!(block.status, "no_volume");
    assert!(block.points.is_empty());
    validate(&serde_json::to_value(&block).unwrap());
    let unknown: InstrumentId = "NOPE".parse().unwrap();
    let block = vv().block(&unknown, &[], &m15(true));
    assert_eq!(block.status, "no_session");
    validate(&serde_json::to_value(&block).unwrap());
}

#[test]
fn a_closed_candle_does_not_depend_on_where_the_view_starts() {
    let v = vv();
    let bars = m15(true);
    let full = v.block(&us500(), &[], &bars);
    // La vista empieza a mitad de la sesión del 05 (17:00 UTC): con el calentamiento desde la
    // apertura, cada vela da lo mismo que con todas las velas.
    let cut = bars
        .iter()
        .position(|c| c.start == at("2024-03-05T17:00:00Z"))
        .unwrap();
    let open = v.anchor_open(&us500(), &bars[cut]).unwrap();
    assert_eq!(open, at("2024-03-05T14:30:00Z"));
    let warm: Vec<Candle> = bars[..cut]
        .iter()
        .filter(|c| c.start >= open)
        .cloned()
        .collect();
    let view = v.block(&us500(), &warm, &bars[cut..]);
    assert_eq!(view.points, full.points[cut..]);
    // Sin el calentamiento no se conoce el ancla: esa sesión queda sin valores, no inventados.
    let bare = v.block(&us500(), &[], &bars[cut..]);
    assert!(bare.points[..4].iter().all(Option::is_none));
    // Fuera de la sesión no hay ancla que buscar.
    let night = bars
        .iter()
        .position(|c| c.start == at("2024-03-05T02:00:00Z"))
        .unwrap();
    assert_eq!(v.anchor_open(&us500(), &bars[night]), None);
}

#[test]
fn session_windows_skip_weekends() {
    let v = vv();
    let s = v.calendar.session_for(&us500()).unwrap();
    let w = session_windows(s, at("2024-03-08T00:00:00Z"), at("2024-03-11T23:00:00Z"));
    let opens: Vec<_> = w.iter().map(|w| w.open).collect();
    // Viernes 08 y lunes 11 (ya con horario de verano en Nueva York: 13:30 UTC).
    assert_eq!(
        opens,
        vec![at("2024-03-08T14:30:00Z"), at("2024-03-11T13:30:00Z")]
    );
}
