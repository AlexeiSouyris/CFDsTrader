//! Niveles de sesión y flujo estimado (#967): definiciones, datos faltantes, feriados, cambio de
//! horario y que nada se repinta. Velas sintéticas de 15 m con la sesión real de XNYS.

use std::collections::HashMap;
use std::path::Path;

use cfds_core::{Candle, Timeframe};
use cfds_liquidity::{
    Divergence, Exhaustion, SessionFlowConfig, SessionLevelKind as K, SessionLevels, session_flow,
    session_levels,
};
use cfds_market_data::{ExchangeCalendar, Session};
use chrono::{DateTime, NaiveDate, TimeDelta, Utc};
use rust_decimal::Decimal;
use rust_decimal::dec;

fn cfg() -> SessionFlowConfig {
    SessionFlowConfig::from_toml(include_str!("../../../../config/session_flow.toml")).unwrap()
}

fn nyse() -> Session {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../config");
    ExchangeCalendar::load(&dir, HashMap::new())
        .unwrap()
        .session("XNYS")
        .unwrap()
        .clone()
}

fn at(s: &str) -> DateTime<Utc> {
    s.parse().unwrap()
}

fn day(s: &str) -> NaiveDate {
    s.parse().unwrap()
}

fn bar(start: DateTime<Utc>, o: Decimal, h: Decimal, l: Decimal, c: Decimal, v: i64) -> Candle {
    Candle {
        instrument_id: "US500".parse().unwrap(),
        timeframe: Timeframe::M15,
        start,
        open: o,
        high: h,
        low: l,
        close: c,
        volume: Some(Decimal::from(v)),
    }
}

/// Velas de 15 m continuas en `[from, to)`, cada una con máximo `base + k % 7`, mínimo
/// `base − k % 5` y 1.000 contratos.
fn series(from: &str, to: &str, base: Decimal) -> Vec<Candle> {
    let (mut t, end) = (at(from), at(to));
    let mut out = Vec::new();
    let mut k = 0i64;
    while t < end {
        let h = base + Decimal::from(k % 7);
        let l = base - Decimal::from(k % 5);
        out.push(bar(t, base, h, l, base, 1000));
        t += TimeDelta::minutes(15);
        k += 1;
    }
    out
}

fn price(l: &SessionLevels, kind: K) -> Option<Decimal> {
    l.levels.iter().find(|x| x.kind == kind).map(|x| x.price)
}

fn exists(l: &SessionLevels, kind: K) -> Option<DateTime<Utc>> {
    l.levels
        .iter()
        .find(|x| x.kind == kind)
        .map(|x| x.exists_from)
}

/// Martes 2014-01-07 (invierno: la sesión es 14:30–21:00 UTC); el anterior es el lunes 6.
fn winter() -> Vec<Candle> {
    let mut c = series("2014-01-06T12:00:00Z", "2014-01-07T21:00:00Z", dec!(1800));
    // apertura del martes: las dos primeras velas marcan el ORB, las cuatro primeras el IB
    let open = at("2014-01-07T14:30:00Z");
    let i = c.iter().position(|x| x.start == open).unwrap();
    c[i] = bar(open, dec!(1800), dec!(1820), dec!(1795), dec!(1810), 3000);
    c[i + 1] = bar(
        c[i + 1].start,
        dec!(1810),
        dec!(1815),
        dec!(1790),
        dec!(1800),
        2000,
    );
    c[i + 2] = bar(
        c[i + 2].start,
        dec!(1800),
        dec!(1825),
        dec!(1799),
        dec!(1824),
        2000,
    );
    c[i + 3] = bar(
        c[i + 3].start,
        dec!(1824),
        dec!(1824),
        dec!(1785),
        dec!(1786),
        2000,
    );
    // la noche: un máximo de 1.830 a las 02:00 UTC
    let j = c
        .iter()
        .position(|x| x.start == at("2014-01-07T02:00:00Z"))
        .unwrap();
    c[j] = bar(
        c[j].start,
        dec!(1800),
        dec!(1830),
        dec!(1799),
        dec!(1801),
        500,
    );
    c
}

#[test]
fn the_levels_follow_their_definitions_in_utc() {
    let c = winter();
    let l = session_levels(&c, &nyse(), day("2014-01-07"), dec!(0.25), &cfg()).unwrap();
    assert_eq!(l.open, at("2014-01-07T14:30:00Z"));
    assert_eq!(l.close, at("2014-01-07T21:00:00Z"));
    assert_eq!(l.prior.map(|p| p.0), Some(day("2014-01-06")));
    // ORB: las 2 primeras velas (30 min); existe desde las 15:00
    assert_eq!(price(&l, K::OrHigh), Some(dec!(1820)));
    assert_eq!(price(&l, K::OrLow), Some(dec!(1790)));
    assert_eq!(exists(&l, K::OrHigh), Some(at("2014-01-07T15:00:00Z")));
    // IB: las 4 primeras (60 min); existe desde las 15:30
    assert_eq!(price(&l, K::IbHigh), Some(dec!(1825)));
    assert_eq!(price(&l, K::IbLow), Some(dec!(1785)));
    assert_eq!(exists(&l, K::IbLow), Some(at("2014-01-07T15:30:00Z")));
    // overnight: del cierre del lunes (21:00) a la apertura del martes
    assert_eq!(price(&l, K::OnHigh), Some(dec!(1830)));
    assert_eq!(exists(&l, K::OnHigh), Some(l.open));
    // día anterior: la sesión del lunes, 1.800 + 6 y 1.800 − 4
    assert_eq!(price(&l, K::PdHigh), Some(dec!(1806)));
    assert_eq!(price(&l, K::PdLow), Some(dec!(1796)));
    assert_eq!(exists(&l, K::PdHigh), Some(at("2014-01-06T21:00:00Z")));
    // área de valor del lunes: dentro de su rango, VAL ≤ POC < VAH
    let (vah, poc, val) = (
        price(&l, K::PdVah).unwrap(),
        price(&l, K::PdPoc).unwrap(),
        price(&l, K::PdVal).unwrap(),
    );
    assert!(
        dec!(1796) <= val && val <= poc && poc < vah && vah <= dec!(1807),
        "{val} {poc} {vah}"
    );
    // ordenados por cuándo existen
    assert!(
        l.levels
            .windows(2)
            .all(|w| w[0].exists_from <= w[1].exists_from)
    );
}

#[test]
fn daylight_saving_moves_the_session_in_utc() {
    // el 9-3-2014 empieza el horario de verano en EE. UU.: el lunes 10 abre 13:30 UTC
    let c = series("2014-03-07T12:00:00Z", "2014-03-10T20:00:00Z", dec!(1870));
    let l = session_levels(&c, &nyse(), day("2014-03-10"), dec!(0.25), &cfg()).unwrap();
    assert_eq!(l.open, at("2014-03-10T13:30:00Z"));
    assert_eq!(exists(&l, K::OrHigh), Some(at("2014-03-10T14:00:00Z")));
    // la sesión anterior es la del viernes (todavía de invierno: cierra 21:00 UTC)
    assert_eq!(l.prior.map(|p| p.0), Some(day("2014-03-07")));
    assert_eq!(exists(&l, K::PdHigh), Some(at("2014-03-07T21:00:00Z")));
    // el overnight cruza el fin de semana: del viernes 21:00 al lunes 13:30
    let on = l.levels.iter().find(|x| x.kind == K::OnHigh).unwrap();
    assert_eq!(on.window_start, at("2014-03-07T21:00:00Z"));
}

#[test]
fn a_holiday_is_skipped_for_the_prior_day() {
    // 1-1-2014 feriado en XNYS: la sesión anterior al jueves 2 es la del martes 31-12-2013
    let c = series("2013-12-31T12:00:00Z", "2014-01-02T21:00:00Z", dec!(1840));
    let l = session_levels(&c, &nyse(), day("2014-01-02"), dec!(0.25), &cfg()).unwrap();
    assert_eq!(l.prior.map(|p| p.0), Some(day("2013-12-31")));
    assert!(price(&l, K::PdHigh).is_some());
    // y un feriado no tiene sesión
    assert!(session_levels(&c, &nyse(), day("2014-01-01"), dec!(0.25), &cfg()).is_none());
}

#[test]
fn a_missing_candle_removes_the_level_instead_of_inventing_it() {
    let mut c = winter();
    // falta la segunda vela del martes: no hay ORB ni IB (los dos la necesitan)
    c.retain(|x| x.start != at("2014-01-07T14:45:00Z"));
    let l = session_levels(&c, &nyse(), day("2014-01-07"), dec!(0.25), &cfg()).unwrap();
    assert_eq!(price(&l, K::OrHigh), None);
    assert_eq!(price(&l, K::IbHigh), None);
    // falta una vela del lunes: no hay día anterior ni su área de valor
    let mut c = winter();
    c.retain(|x| x.start != at("2014-01-06T16:00:00Z"));
    let l = session_levels(&c, &nyse(), day("2014-01-07"), dec!(0.25), &cfg()).unwrap();
    assert_eq!(price(&l, K::PdHigh), None);
    assert_eq!(price(&l, K::PdPoc), None);
    // sin volumen (velas de IG): hay máximo y mínimo, pero no área de valor
    let mut c = winter();
    for x in &mut c {
        x.volume = None;
    }
    let l = session_levels(&c, &nyse(), day("2014-01-07"), dec!(0.25), &cfg()).unwrap();
    assert!(price(&l, K::PdHigh).is_some());
    assert_eq!(price(&l, K::PdVah), None);
}

#[test]
fn an_opening_gap_is_part_of_the_range() {
    let mut c = winter();
    let open = at("2014-01-07T14:30:00Z");
    let i = c.iter().position(|x| x.start == open).unwrap();
    // abre 40 puntos arriba del cierre anterior
    c[i] = bar(open, dec!(1840), dec!(1845), dec!(1838), dec!(1842), 3000);
    let l = session_levels(&c, &nyse(), day("2014-01-07"), dec!(0.25), &cfg()).unwrap();
    assert_eq!(price(&l, K::OrHigh), Some(dec!(1845)));
    assert_eq!(price(&l, K::OrLow), Some(dec!(1790)));
}

#[test]
fn nothing_repaints_with_more_candles() {
    let full = winter();
    let all = session_levels(&full, &nyse(), day("2014-01-07"), dec!(0.25), &cfg()).unwrap();
    for cut in [
        at("2014-01-07T14:30:00Z"),
        at("2014-01-07T15:00:00Z"),
        at("2014-01-07T16:00:00Z"),
    ] {
        let seen: Vec<Candle> = full.iter().filter(|c| c.end() <= cut).cloned().collect();
        let part = session_levels(&seen, &nyse(), day("2014-01-07"), dec!(0.25), &cfg()).unwrap();
        // lo que existe al corte es igual con todas las velas
        let known: Vec<_> = all.levels.iter().filter(|l| l.exists_from <= cut).collect();
        assert_eq!(part.levels.iter().collect::<Vec<_>>(), known, "corte {cut}");
    }
    let atr = vec![Some(dec!(5)); full.len()];
    let flow_all = session_flow(&full, &atr, &all, 3, &cfg());
    let n = full.len() - 10;
    let part_levels =
        session_levels(&full[..n], &nyse(), day("2014-01-07"), dec!(0.25), &cfg()).unwrap();
    let flow_part = session_flow(&full[..n], &atr[..n], &part_levels, 3, &cfg());
    assert_eq!(flow_part[..], flow_all[..n]);
}

/// Una sesión armada a mano para el flujo: baja hacia el mínimo del día anterior con ventas cada
/// vez más chicas (agotamiento) y después hace dos máximos con el delta acumulado bajando.
fn flow_day() -> (Vec<Candle>, SessionLevels) {
    let mut c = series("2014-01-06T14:30:00Z", "2014-01-06T21:00:00Z", dec!(1800));
    let open = at("2014-01-07T14:30:00Z");
    let s = |k: i64| open + TimeDelta::minutes(15 * k);
    // 0..3: baja con delta estimado −800, −500, −200 (cierra cerca del mínimo, cada vez menos)
    c.push(bar(
        s(0),
        dec!(1800),
        dec!(1800),
        dec!(1795),
        dec!(1795.5),
        1000,
    ));
    c.push(bar(
        s(1),
        dec!(1795),
        dec!(1797),
        dec!(1792),
        dec!(1793.25),
        1000,
    ));
    c.push(bar(
        s(2),
        dec!(1793),
        dec!(1799),
        dec!(1795),
        dec!(1796.6),
        1000,
    ));
    // 3: rebota fuerte
    c.push(bar(
        s(3),
        dec!(1792),
        dec!(1802),
        dec!(1792),
        dec!(1802),
        2000,
    ));
    // 4..: primer máximo en 6 con mucho delta, segundo más alto en 10 con delta acumulado menor
    let rest: [(i64, i64, i64, i64, i64); 10] = [
        (1802, 1804, 1801, 1803, 1000),
        (1803, 1806, 1802, 1805, 1000),
        (1805, 1810, 1804, 1809, 1500), // 6: máximo 1.810
        (1809, 1809, 1803, 1803, 1000),
        (1803, 1804, 1800, 1800, 1500),
        (1800, 1805, 1799, 1804, 400),
        (1804, 1812, 1803, 1803, 2000), // 10: máximo 1.812, cierra abajo (delta negativo)
        (1803, 1804, 1798, 1798, 800),
        (1798, 1800, 1795, 1796, 800),
        (1796, 1799, 1794, 1795, 800),
    ];
    for (k, (o, h, l, cl, v)) in rest.iter().enumerate() {
        let k = i64::try_from(k).unwrap() + 4;
        c.push(bar(
            s(k),
            Decimal::from(*o),
            Decimal::from(*h),
            Decimal::from(*l),
            Decimal::from(*cl),
            *v,
        ));
    }
    let l = session_levels(&c, &nyse(), day("2014-01-07"), dec!(0.25), &cfg()).unwrap();
    (c, l)
}

#[test]
fn the_flow_marks_exhaustion_at_a_level_and_a_bearish_divergence() {
    let (c, l) = flow_day();
    let pd_low = price(&l, K::PdLow).unwrap();
    assert_eq!(pd_low, dec!(1796));
    let atr = vec![Some(dec!(4)); c.len()];
    let f = session_flow(&c, &atr, &l, 3, &cfg());
    let first = c.iter().position(|x| x.start == l.open).unwrap();
    // fuera de la sesión no hay acumulado
    assert_eq!(f[first - 1].cum_delta, None);
    assert_eq!(f[first].est_delta, Some(dec!(-800)));
    assert_eq!(f[first].cum_delta, Some(dec!(-800)));
    // vela 2: tercera venta seguida, cada vez más chica, tocando el mínimo del día anterior
    assert_eq!(f[first + 1].est_delta, Some(dec!(-500)));
    assert_eq!(f[first + 2].est_delta, Some(dec!(-200)));
    assert!(f[first + 2].touched.contains(&K::PdLow));
    assert_eq!(f[first + 2].exhaustion, Some(Exhaustion::Sellers));
    // la vela 1 tiene solo dos deltas en la sesión: no alcanza
    assert_eq!(f[first + 1].exhaustion, None);
    // divergencia bajista: el pivote de la vela 10 (máximo 1.812 > 1.810) se confirma en la 13,
    // con el acumulado más bajo que en el de la vela 6
    let p2 = first + 10;
    assert!(f[p2].cum_delta < f[first + 6].cum_delta);
    assert_eq!(f[p2 + 3].divergence, Some(Divergence::Bearish));
    // y no antes de la confirmación
    assert!(f[..p2 + 3].iter().all(|b| b.divergence.is_none()));
}

#[test]
fn a_level_only_counts_as_touched_after_it_exists() {
    let (c, l) = flow_day();
    let atr = vec![Some(dec!(4)); c.len()];
    let f = session_flow(&c, &atr, &l, 3, &cfg());
    let first = c.iter().position(|x| x.start == l.open).unwrap();
    // las velas que forman el ORB no lo tocan (todavía no existe)
    assert!(
        f[first]
            .touched
            .iter()
            .all(|k| !matches!(k, K::OrHigh | K::OrLow))
    );
    assert!(
        f[first + 1]
            .touched
            .iter()
            .all(|k| !matches!(k, K::OrHigh | K::OrLow))
    );
    // sin ATR (calentamiento) no hay toques
    let none = vec![None; c.len()];
    assert!(
        session_flow(&c, &none, &l, 3, &cfg())
            .iter()
            .all(|b| b.touched.is_empty())
    );
}
