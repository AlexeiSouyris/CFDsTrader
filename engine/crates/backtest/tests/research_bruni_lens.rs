//! «Lente Bruni» (#968): la vista educativa de las reglas congeladas del programa 4. Series
//! sintéticas sobre el calendario real de XNYS; nunca la base real.

use std::collections::BTreeSet;
use std::path::PathBuf;

use cfds_backtest::research::bruni_lens::{LensInputs, LensRules, LensView, Status, bruni_lens};
use cfds_backtest::research::program4::{BodyThreshold, impulse_plans, segment_atr, structure};
use cfds_backtest::research::{ChampionshipConfig, Program4Config, ResearchConfig};
use cfds_core::{Candle, FuturesBar, InstrumentId, Timeframe};
use cfds_market_data::{Catalog, ExchangeCalendar, Session};
use chrono::{DateTime, TimeDelta, Utc};
use rust_decimal::{Decimal, dec};
use serde_json::Value;

macro_rules! cfg {
    ($f:literal) => {
        include_str!(concat!("../../../../config/", $f))
    };
}

fn at(s: &str) -> DateTime<Utc> {
    s.parse().unwrap()
}

fn us100() -> InstrumentId {
    "US100".parse().unwrap()
}

fn configs() -> (Program4Config, ChampionshipConfig) {
    let r = ResearchConfig::from_toml(cfg!("research.toml")).unwrap();
    (r.program4, r.program4_c)
}

fn session() -> Session {
    let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../../config");
    let catalog = Catalog::from_toml(cfg!("instruments.toml")).unwrap();
    let cal = ExchangeCalendar::load(&dir, catalog.exchange_map()).unwrap();
    cal.session_for(&us100()).unwrap().clone()
}

fn contracts() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../../contracts")
}

fn validate(doc: &Value) {
    let schema: Value = serde_json::from_str(
        &std::fs::read_to_string(contracts().join("bruni_lens.v1.schema.json")).unwrap(),
    )
    .unwrap();
    let v = jsonschema::validator_for(&schema).unwrap();
    let errors: Vec<String> = v.iter_errors(doc).map(|e| e.to_string()).collect();
    assert!(errors.is_empty(), "bruni_lens.v1: {errors:?}");
}

fn candle(start: DateTime<Utc>, o: Decimal, h: Decimal, l: Decimal, c: Decimal) -> Candle {
    Candle {
        instrument_id: us100(),
        timeframe: Timeframe::M15,
        start,
        open: o,
        high: h,
        low: l,
        close: c,
        volume: None,
    }
}

fn flat(p: Decimal) -> (Decimal, Decimal, Decimal, Decimal) {
    (p, p + dec!(0.25), p - dec!(0.25), p)
}

/// El mismo día del test de H4.1 (`research_program4.rs`): dos rupturas alcistas y el impulso
/// alcista en las velas 16 y 17 (15:30 y 15:45 UTC del 10-01-2024), sin volumen.
fn day_with_impulse() -> Vec<Candle> {
    let bear = (dec!(1000), dec!(1000.5), dec!(994.5), dec!(995));
    let bear2 = (dec!(1003), dec!(1003.2), dec!(998.8), dec!(999));
    let mut v = vec![flat(dec!(1000)); 6];
    v.push((dec!(1000), dec!(1002), dec!(998), dec!(1000)));
    v.extend([bear, bear, bear]);
    v.push((dec!(995), dec!(1003.5), dec!(994.8), dec!(1003)));
    v.extend([bear2, bear2, bear2]);
    v.push((dec!(999), dec!(1004.2), dec!(998.9), dec!(1004)));
    v.push(flat(dec!(1004)));
    v.push((dec!(1004), dec!(1020.5), dec!(1003.5), dec!(1020)));
    v.push((dec!(1020), dec!(1036.5), dec!(1019.5), dec!(1036)));
    while v.len() < 40 {
        v.push(flat(dec!(1036)));
    }
    v.iter()
        .enumerate()
        .map(|(k, &(o, h, l, c))| {
            candle(
                at("2024-01-10T11:30:00Z") + TimeDelta::minutes(15 * k as i64),
                o,
                h,
                l,
                c,
            )
        })
        .collect()
}

fn lens(m15: &[Candle], bars: Option<&[FuturesBar]>, show_from: usize) -> LensView {
    let (cfg4, cfg) = configs();
    let s = session();
    let none = BTreeSet::new();
    let i = LensInputs {
        m15,
        bars,
        rolls: &[],
        session: &s,
        excluded_a: &none,
        excluded_c: &none,
        show_from,
        hide_dates: false,
    };
    LensView::new(
        "US100".into(),
        if bars.is_some() { "futures" } else { "ig" }.into(),
        m15.last().map(Candle::end),
        LensRules::new(&cfg4, &cfg),
        bruni_lens(&i, &cfg4, &cfg),
    )
}

#[test]
fn the_strategy_a_setups_are_exactly_the_frozen_h41_signals() {
    let m15 = day_with_impulse();
    let view = lens(&m15, None, 0);
    let setups: Vec<usize> = view
        .candles
        .iter()
        .filter(|c| c.a.setup)
        .map(|c| c.index)
        .collect();
    let (cfg4, _) = configs();
    let atr = segment_atr(&m15, &[], cfg4.atr_period);
    let (_, states) = structure(&m15, &[], cfg4.min_valid_in_zone);
    let plans = impulse_plans(
        &m15,
        &session(),
        &vec![true; m15.len()],
        &atr,
        &states,
        &BTreeSet::new(),
        BodyThreshold::Points(cfg4.body_points),
        &cfg4,
    );
    let signals: Vec<usize> = plans.iter().map(|p| p.signal_index).collect();
    assert_eq!(setups, signals);
    assert_eq!(setups, vec![17]);
    let a = &view.candles[17].a;
    assert_eq!(a.side, Some("long"));
    assert_eq!(a.stop.as_deref(), Some("1003.5"));
    assert_eq!(a.conditions.body, Status::Met);
    assert_eq!(a.conditions.structure, Status::Met);
    // La vela 16 (t − 1 del impulso) no arma: su anterior es plana y no tiene color de impulso.
    assert!(!view.candles[16].a.setup);
}

#[test]
fn an_ig_cfd_has_no_volume_nor_profile_and_the_lens_says_so() {
    let m15 = day_with_impulse();
    let view = lens(&m15, None, 0);
    assert!(!view.volume && !view.profile);
    for c in &view.candles {
        assert!(c.profile.is_none());
        for s in [&c.c.long, &c.c.short] {
            assert_eq!(s.conditions.volume, Status::NoData);
            assert_eq!(s.conditions.displacement, Status::NoData);
            assert_eq!(s.conditions.close_beyond_value_area, Status::NoData);
            assert!(!s.setup);
        }
    }
    validate(&serde_json::to_value(&view).unwrap());
}

/// Barras de 1 minuto de la sesión del CME del día `d` (EST: de las 23:00 UTC del día anterior
/// a las 22:00 UTC), todas a `price` con 10 contratos.
fn session_bars(d: &str, price: Decimal) -> Vec<FuturesBar> {
    let start = at(&format!("{d}T23:00:00Z")) - TimeDelta::days(1);
    (0..23 * 60)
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
        .collect()
}

/// Velas de 15 m armadas con las barras (sumando el volumen).
fn candles_of(bars: &[FuturesBar]) -> Vec<Candle> {
    bars.chunks(15)
        .map(|ch| Candle {
            instrument_id: us100(),
            timeframe: Timeframe::M15,
            start: ch[0].start,
            open: ch[0].open,
            high: ch.iter().map(|b| b.high).max().unwrap(),
            low: ch.iter().map(|b| b.low).min().unwrap(),
            close: ch[ch.len() - 1].close,
            volume: Some(ch.iter().map(|b| Decimal::from(b.volume)).sum()),
        })
        .collect()
}

#[test]
fn with_futures_bars_the_profile_exists_and_nothing_repaints() {
    let mut bars = session_bars("2024-01-09", dec!(100));
    bars.extend(session_bars("2024-01-10", dec!(110)));
    let m15 = candles_of(&bars);
    let full = lens(&m15, Some(&bars), 0);
    assert!(full.volume && full.profile);
    // En la segunda sesión hay perfil anterior y en desarrollo, y el desplazamiento se ve.
    let second = m15
        .iter()
        .position(|c| c.start >= at("2024-01-09T23:00:00Z"))
        .unwrap();
    let row = &full.candles[second + 4];
    let p = row.profile.as_ref().expect("perfil");
    assert_eq!(p.previous.poc, "100.25");
    assert_eq!(p.developing.poc, "110.25");
    assert_eq!(row.c.long.conditions.displacement, Status::Met);
    assert_eq!(row.c.short.conditions.displacement, Status::NotMet);
    // La media de 20 velas necesita 21 seguidas: cruzando la pausa diaria no se puede saber.
    assert_eq!(row.c.long.conditions.volume, Status::NoData);
    assert_ne!(
        full.candles[second + 30].c.long.conditions.volume,
        Status::NoData
    );
    validate(&serde_json::to_value(&full).unwrap());
    // Sin repintado: con las velas y barras conocidas hasta el cierre de una vela, la lente dice
    // lo mismo de todas las velas hasta esa.
    let full_json = serde_json::to_value(&full.candles).unwrap();
    for cut in [second - 1, second, second + 4, second + 30, m15.len() - 1] {
        let end = m15[cut].end();
        let known: Vec<FuturesBar> = bars.iter().filter(|b| b.start < end).cloned().collect();
        let part = lens(&m15[..=cut], Some(&known), 0);
        let part_json = serde_json::to_value(&part.candles).unwrap();
        assert_eq!(
            part_json.as_array().unwrap()[..],
            full_json.as_array().unwrap()[..=cut],
            "corte {cut}"
        );
    }
    // `show_from` solo recorta la salida: el calentamiento cuenta igual.
    let shown = lens(&m15, Some(&bars), second);
    assert_eq!(shown.candles.len(), m15.len() - second);
    assert_eq!(shown.candles[0], full.candles[second]);
}
