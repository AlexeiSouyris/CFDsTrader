//! Comparación contra una exportación de TradingView (#945) con un fixture **sintético**:
//! `fixtures/tv_export_synthetic.csv` imita el CSV de «Exportar datos del gráfico» con velas
//! inventadas y SMA, EMA y ATR de las fórmulas de Pine (`tools/verify/make_tv_export_fixture.py`).

use cfds_core::{Candle, Timeframe};
use cfds_indicators::{IndicatorKind, TvCompareConfig, TvExport, compare, parse_tv_csv};
use chrono::TimeDelta;
use rust_decimal::{Decimal, dec};

const FIXTURE: &str = include_str!("fixtures/tv_export_synthetic.csv");

fn cfg(warmup_bars: usize) -> TvCompareConfig {
    let mut c =
        TvCompareConfig::from_toml(include_str!("../../../../config/tv_compare.toml")).unwrap();
    // El fixture tiene 60 velas: el calentamiento real (400) no deja nada para comparar.
    c.warmup_bars = warmup_bars;
    c
}

/// Nuestras velas: el OHLC de la exportación corrido `shift` puntos, sin la vela `missing`.
fn ours(export: &TvExport, shift: Decimal, missing: Option<usize>) -> Vec<Candle> {
    export
        .bars
        .iter()
        .enumerate()
        .filter(|(i, _)| Some(*i) != missing)
        .map(|(_, b)| Candle {
            instrument_id: "US500".parse().unwrap(),
            timeframe: Timeframe::H1,
            start: b.time,
            open: b.open + shift,
            high: b.high + shift,
            low: b.low + shift,
            close: b.close + shift,
            volume: None,
        })
        .collect()
}

#[test]
fn reads_the_export_columns() {
    let e = parse_tv_csv(FIXTURE, &cfg(0)).unwrap();
    assert_eq!(e.bars.len(), 60);
    let kinds: Vec<_> = e.indicators.iter().map(|c| c.kind).collect();
    assert_eq!(
        kinds,
        vec![
            IndicatorKind::Sma(5),
            IndicatorKind::Ema(8),
            IndicatorKind::Atr(6)
        ]
    );
    assert_eq!(e.ignored, vec!["Volume".to_owned(), "rsi14".to_owned()]);
    assert_eq!(e.bars[0].time.to_rfc3339(), "2026-11-03T14:00:00+00:00");
    assert_eq!(e.bars[1].time - e.bars[0].time, TimeDelta::hours(1));
}

#[test]
fn formulas_match_pine_from_the_first_value() {
    let e = parse_tv_csv(FIXTURE, &cfg(0)).unwrap();
    let r = compare(&e, None, &cfg(0));
    assert!(r.formulas_match(), "{}", r.to_markdown("fixture"));
    let sma = &r.indicators[0].formula;
    assert_eq!((sma.compared, sma.skipped_warmup), (56, 4));
    let atr = &r.indicators[2].formula;
    assert_eq!((atr.compared, atr.skipped_warmup), (55, 5));
    assert!(r.feed.is_none() && r.indicators[0].total.is_none());
    assert!(
        r.to_markdown("fixture")
            .contains("Veredicto de fórmulas: **coinciden**")
    );
}

#[test]
fn warmup_skips_ema_and_atr_but_not_sma() {
    let c = cfg(20);
    let r = compare(&parse_tv_csv(FIXTURE, &c).unwrap(), None, &c);
    assert_eq!(r.indicators[0].formula.skipped_warmup, 4);
    assert_eq!(r.indicators[1].formula.skipped_warmup, 20);
    assert_eq!(r.indicators[2].formula.skipped_warmup, 20);
    assert!(r.formulas_match());
}

#[test]
fn a_wrong_value_is_reported_with_its_first_bar() {
    // La vela 40 (2026-11-05T06:00Z) con otra EMA(8).
    let line = FIXTURE.lines().nth(3 + 40).unwrap();
    let f: Vec<&str> = line.split(',').collect();
    let wrong = format!("{}", f[7].parse::<Decimal>().unwrap() + dec!(1));
    let broken_line = line.replacen(f[7], &wrong, 1);
    let broken = FIXTURE.replacen(line, &broken_line, 1);
    let c = cfg(10);
    let r = compare(&parse_tv_csv(&broken, &c).unwrap(), None, &c);
    assert!(!r.formulas_match());
    let ema = &r.indicators[1].formula;
    assert_eq!(ema.mismatches, 1);
    let m = ema.first_mismatch.as_ref().unwrap();
    assert_eq!(m.time.to_rfc3339(), "2026-11-05T06:00:00+00:00");
    // El fixture redondea a 8 decimales: la diferencia es 1 salvo ese redondeo.
    assert!((m.reference - m.engine - dec!(1)).abs() < dec!(0.00000001));
    assert!(r.indicators[0].formula.passes() && r.indicators[2].formula.passes());
    assert!(r.to_markdown("x").contains("**difiere**"));
}

#[test]
fn separates_price_feed_from_formula() {
    let c = cfg(10);
    let e = parse_tv_csv(FIXTURE, &c).unwrap();
    // Nuestro feed: medio punto más abajo y sin la vela 30.
    let mine = ours(&e, dec!(-0.5), Some(30));
    let r = compare(&e, Some(&mine), &c);

    // La fórmula sigue coincidiendo: usa el OHLC de TradingView.
    assert!(r.formulas_match());

    let feed = r.feed.as_ref().unwrap();
    assert_eq!((feed.matched, feed.only_tv, feed.only_ours), (59, 1, 0));
    for f in &feed.fields {
        assert_eq!(f.identical, 0);
        assert_eq!(f.max_abs, dec!(0.5));
        assert_eq!(f.mean_signed, dec!(0.5));
    }

    // El desvío del feed mueve la SMA pero no la fórmula.
    let sma = &r.indicators[0];
    let effect = sma.feed_effect.as_ref().unwrap();
    assert!(effect.mismatches > 0 && effect.max_abs >= dec!(0.5));
    assert!(!sma.total.as_ref().unwrap().passes());
    let md = r.to_markdown("fixture");
    assert!(md.contains("Solo en TradingView: 1"));
}

#[test]
fn the_same_feed_matches_everywhere() {
    let c = cfg(10);
    let e = parse_tv_csv(FIXTURE, &c).unwrap();
    let mine = ours(&e, Decimal::ZERO, None);
    let r = compare(&e, Some(&mine), &c);
    for ind in &r.indicators {
        assert!(ind.formula.passes());
        assert!(ind.feed_effect.as_ref().unwrap().passes());
        assert!(ind.total.as_ref().unwrap().passes());
        assert_eq!(ind.feed_effect.as_ref().unwrap().max_abs, Decimal::ZERO);
    }
    assert_eq!(r.feed.as_ref().unwrap().fields[3].identical, 60);
}

#[test]
fn our_own_warmup_is_skipped_when_our_candles_start_later() {
    let c = cfg(0);
    let e = parse_tv_csv(FIXTURE, &c).unwrap();
    // Nuestra historia empieza en la vela 10 de la exportación.
    let mine: Vec<Candle> = ours(&e, Decimal::ZERO, None).split_off(10);
    let r = compare(&e, Some(&mine), &c);
    let sma = r.indicators[0].total.as_ref().unwrap();
    // De las 50 velas que tenemos, las 4 primeras son el calentamiento de nuestra SMA(5).
    assert_eq!((sma.compared, sma.skipped_warmup), (46, 4));
    assert!(sma.passes());
    let feed = r.feed.as_ref().unwrap();
    assert_eq!((feed.matched, feed.only_tv), (50, 10));
}
