//! `GET /api/v1/pine` (#944): la vista de liquidez escrita como script de Pine. Sin base de datos:
//! una fuente falsa con velas en zigzag y las capas que arma el motor con la config del repo.

use std::collections::BTreeSet;
use std::path::PathBuf;

use cfds_core::{
    AssetClass, Candle, Currency, Instrument, InstrumentId, LiquidityLevel,
    LiquidityLevelKind as K, LiquidityLevelState as S, StatsTimeframe, Timeframe,
};
use cfds_gateway::pine::{PineConfig, pine_export};
use cfds_gateway::{
    Bars, GatewayConfig, LiquiditySource, LiquidityView, Reply, ViewAnalysis, ViewSource, respond,
};
use cfds_market_data::{CandleSource, CandleSources};
use cfds_storage::StorageError;
use chrono::{DateTime, TimeDelta, Utc};
use rust_decimal::Decimal;
use rust_decimal::dec;
use serde_json::Value;

const CONFIG: &str = include_str!("../../../../config/gateway.toml");

fn contracts() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../../contracts")
}

fn assert_valid(doc: &Value) {
    let text = std::fs::read_to_string(contracts().join("pine_export.v1.schema.json")).unwrap();
    let schema: Value = serde_json::from_str(&text).unwrap();
    let v = jsonschema::validator_for(&schema).unwrap();
    let errors: Vec<String> = v.iter_errors(doc).map(|e| e.to_string()).collect();
    assert!(
        errors.is_empty(),
        "no valida contra pine_export.v1: {errors:?}"
    );
}

fn at(s: &str) -> DateTime<Utc> {
    s.parse().unwrap()
}

fn now() -> DateTime<Utc> {
    at("2026-11-30T12:00:00Z")
}

fn sources() -> CandleSources {
    CandleSources::from_toml(include_str!("../../../../config/candle_sources.toml")).unwrap()
}

fn id() -> InstrumentId {
    "US100".parse().unwrap()
}

fn catalog() -> Vec<Instrument> {
    vec![Instrument {
        id: id(),
        name: "Test".into(),
        asset_class: AssetClass::Index,
        currency: Currency::EUR,
        exchange_timezone: "America/New_York".into(),
    }]
}

/// Velas de 15m en zigzag (ondas de 8 velas), terminando antes de `now`.
fn candles(n: usize) -> Vec<Candle> {
    let first = now() - TimeDelta::minutes(15 * n as i64 + 15);
    (0..n)
        .map(|i| {
            let phase = (i % 16) as i64;
            let up = if phase < 8 { phase } else { 16 - phase };
            let base = Decimal::from(20_000 + 10 * up + (i as i64 / 16) * 3);
            Candle {
                instrument_id: id(),
                timeframe: Timeframe::M15,
                start: first + TimeDelta::minutes(15 * i as i64),
                open: base,
                high: base + dec!(4.25),
                low: base - dec!(3.5),
                close: base + dec!(1),
                volume: None,
            }
        })
        .collect()
}

fn analysis() -> ViewAnalysis {
    ViewAnalysis::from_toml(
        include_str!("../../../../config/analysis.toml"),
        include_str!("../../../../config/patterns.toml"),
        include_str!("../../../../config/indicators.toml"),
    )
    .unwrap()
}

fn level(kind: K, price: Decimal, state: S, expired: Option<&str>) -> LiquidityLevel {
    LiquidityLevel {
        instrument_id: id(),
        kind,
        session: None,
        price,
        exists_from: at("2026-11-28T10:00:00Z"),
        state,
        state_changed_at: (state != S::Intact).then(|| at("2026-11-29T10:00:00Z")),
        expired_at: expired.map(at),
    }
}

fn view() -> LiquidityView {
    let m15 = candles(400);
    let as_of = m15.last().unwrap().end();
    let block = analysis().block(&m15, &[], &[]);
    let mut v = LiquidityView::empty(
        id(),
        ViewSource::new(CandleSource::Ig, &sources()),
        StatsTimeframe::M15,
        now(),
    );
    v.as_of = Some(as_of.to_rfc3339_opts(chrono::SecondsFormat::AutoSi, true));
    v.candles = Bars::Intraday(m15);
    v.levels = vec![
        level(K::Pdh, dec!(20123.5), S::Intact, None),
        level(K::Pdl, dec!(19950.25), S::Intact, None),
        level(K::Eqh, dec!(20999), S::Swept, None),
        level(K::Pwh, dec!(21111), S::Intact, Some("2026-11-29T00:00:00Z")),
    ];
    v.analysis = Some(block);
    v
}

struct Fake;

impl LiquiditySource for Fake {
    async fn view(
        &self,
        _id: &InstrumentId,
        _source: CandleSource,
        _tf: StatsTimeframe,
        _now: DateTime<Utc>,
    ) -> Result<LiquidityView, StorageError> {
        Ok(view())
    }
}

async fn get(method: &str, q: Option<&str>) -> Reply {
    let cfg = GatewayConfig::from_toml(CONFIG).unwrap();
    respond(
        &Fake,
        &cfg,
        &sources(),
        &catalog(),
        method,
        "/api/v1/pine",
        q,
        now(),
    )
    .await
}

fn cfg(max_lines: usize, max_labels: usize) -> PineConfig {
    PineConfig {
        max_lines,
        max_labels,
    }
}

#[tokio::test]
async fn the_route_answers_the_contract_with_the_date_in_the_header() {
    let r = get("GET", Some("instrument=US100&timeframe=15m")).await;
    assert_eq!(r.status, 200, "{}", r.body);
    let doc: Value = serde_json::from_str(&r.body).unwrap();
    assert_valid(&doc);
    assert_eq!(doc["generated_at"], "2026-11-30T12:00:00Z");
    let script = doc["script"].as_str().unwrap();
    assert!(script.starts_with("//@version=6\n"));
    assert!(script.contains("// Generado (UTC): 2026-11-30T12:00:00Z\n"));
    assert!(script.contains("SOLO INFORMATIVO"));
    assert!(
        script
            .contains("indicator(\"CFDsTrader US100 15m (2026-11-30T12:00:00Z)\", overlay = true")
    );
    assert!(script.contains("\nif barstate.islastconfirmedhistory\n"));
    assert!(doc["counts"]["pivots"].as_u64().unwrap() > 0, "{doc}");
}

#[tokio::test]
async fn only_get_and_the_same_params_as_the_view() {
    assert_eq!(get("POST", Some("instrument=US100")).await.status, 405);
    assert_eq!(get("GET", None).await.status, 400);
    assert_eq!(
        get("GET", Some("instrument=US100&timeframe=5m"))
            .await
            .status,
        400
    );
    assert_eq!(get("GET", Some("instrument=DE40")).await.status, 404);
}

#[test]
fn only_levels_still_active_at_the_close_become_lines() {
    let e = pine_export(&view(), &cfg(500, 499));
    assert_eq!(e.counts.liquidity_levels, 2);
    assert!(e.script.contains("20123.5"));
    assert!(e.script.contains("19950.25"));
    // barrido y vencido: afuera
    assert!(!e.script.contains("20999"));
    assert!(!e.script.contains("21111"));
}

#[test]
fn labels_go_on_the_engine_candle_open_time_with_the_engine_price() {
    let v = view();
    let e = pine_export(&v, &cfg(500, 499));
    let Bars::Intraday(m15) = &v.candles else {
        unreachable!()
    };
    let layers = v.analysis.as_ref().unwrap().layers.as_ref().unwrap();
    let p = layers.pivots.last().unwrap();
    let x = m15[p.index].start.timestamp_millis();
    let needle = format!("label.new({x}, {}, ", p.price.normalize());
    assert!(e.script.contains(&needle), "falta {needle}");
    let labels = e.script.matches("label.new(").count();
    // las señales y pivotes, más la etiqueta de la foto
    assert_eq!(labels, e.counts.pivots + e.counts.signals + 1);
    assert_eq!(e.counts.pivots, layers.pivots.len());
}

#[test]
fn caps_keep_the_newest_and_say_truncated() {
    let e = pine_export(&view(), &cfg(1, 3));
    assert!(e.truncated);
    assert_eq!(e.counts.liquidity_levels + e.counts.support_resistance, 1);
    assert_eq!(e.counts.pivots + e.counts.signals, 3);
    assert!(
        e.script
            .contains("max_lines_count = 1, max_labels_count = 4)")
    );
    assert!(e.script.contains("(recortado por [pine]"));
}

#[test]
fn an_empty_view_still_compiles_to_one_label() {
    let v = LiquidityView::empty(
        id(),
        ViewSource::new(CandleSource::Ig, &sources()),
        StatsTimeframe::D1,
        now(),
    );
    let e = pine_export(&v, &cfg(80, 200));
    assert_eq!(e.as_of, None);
    assert_eq!(e.script.matches("label.new(").count(), 1);
    assert!(!e.truncated);
    assert_valid(&serde_json::to_value(&e).unwrap());
}

/// Solo funciones y constantes de Pine verificadas en la documentación oficial (ver `pine.rs`).
#[test]
fn the_script_uses_only_documented_pine_names() {
    let allowed: BTreeSet<&str> = [
        "barstate.islastconfirmedhistory",
        "line.new",
        "label.new",
        "xloc.bar_time",
        "extend.both",
        "line.style_dashed",
        "line.style_dotted",
        "label.style_label_up",
        "label.style_label_down",
        "size.tiny",
        "size.small",
        "color.new",
        "color.white",
        "color.gray",
        "color.red",
        "color.green",
        "color.teal",
        "color.orange",
        "color.blue",
    ]
    .into();
    let e = pine_export(&view(), &cfg(500, 499));
    for line in e
        .script
        .lines()
        .filter(|l| !l.trim_start().starts_with("//"))
    {
        // fuera de los textos entre comillas
        let code: String = line
            .split(" // ")
            .next()
            .unwrap()
            .split('"')
            .enumerate()
            .filter(|(i, _)| i % 2 == 0)
            .map(|(_, s)| s)
            .collect();
        let bytes = code.as_bytes();
        let mut i = 0;
        while i < bytes.len() {
            if bytes[i].is_ascii_alphabetic() && (i == 0 || !bytes[i - 1].is_ascii_alphanumeric()) {
                let start = i;
                while i < bytes.len()
                    && (bytes[i].is_ascii_alphanumeric() || b"._".contains(&bytes[i]))
                {
                    i += 1;
                }
                let word = &code[start..i];
                if word.contains('.') {
                    assert!(
                        allowed.contains(word),
                        "nombre de Pine sin verificar: {word}"
                    );
                }
            } else {
                i += 1;
            }
        }
        // todo lo que no es el encabezado va dentro del `if`, con 4 espacios
        if !(line.starts_with("indicator(") || line.starts_with("if ")) {
            assert!(
                line.starts_with("    line.new(") || line.starts_with("    label.new("),
                "{line}"
            );
        }
    }
}

#[test]
fn quotes_in_texts_are_escaped() {
    let mut v = view();
    v.fallback = Some(cfds_gateway::Fallback {
        from: "ig",
        note: "un \"motivo\"\ncon salto".into(),
    });
    let e = pine_export(&v, &cfg(80, 200));
    assert!(
        e.script
            .contains("// Fuente automática: un \"motivo\" con salto\n")
    );
}

#[test]
fn the_pine_section_is_validated() {
    let bad = |a: &str, b: &str| {
        CONFIG
            .replace("max_lines = 80", &format!("max_lines = {a}"))
            .replace("max_labels = 200", &format!("max_labels = {b}"))
    };
    assert!(GatewayConfig::from_toml(&bad("0", "200")).is_err());
    assert!(GatewayConfig::from_toml(&bad("501", "200")).is_err());
    assert!(GatewayConfig::from_toml(&bad("80", "500")).is_err());
    let c = GatewayConfig::from_toml(CONFIG).unwrap();
    assert_eq!(c.pine, cfg(80, 200));
}
