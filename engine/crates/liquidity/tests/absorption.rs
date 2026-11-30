//! Absorción aproximada desde velas (#916), con series hechas a mano. Precios y volúmenes
//! inventados.

use cfds_core::{Candle, Timeframe};
use cfds_liquidity::{
    AbsorptionConfig, AbsorptionLevel, AbsorptionSide, Confirmation, LevelOrigin, LevelRole,
    PivotLevels, absorptions,
};
use cfds_patterns::PatternsConfig;
use chrono::{DateTime, TimeDelta, Utc};
use rust_decimal::{Decimal, dec};

fn cfg() -> AbsorptionConfig {
    AbsorptionConfig::from_toml(include_str!("../../../../config/liquidity.toml")).unwrap()
}

fn t0() -> DateTime<Utc> {
    "2026-11-16T14:00:00Z".parse().unwrap()
}

fn bar(start: DateTime<Utc>, o: Decimal, h: Decimal, l: Decimal, c: Decimal, v: u32) -> Candle {
    Candle {
        instrument_id: "US100.FUT".parse().unwrap(),
        timeframe: Timeframe::M15,
        start,
        open: o,
        high: h,
        low: l,
        close: c,
        volume: Some(Decimal::from(v)),
    }
}

/// `n` velas iguales (rango 2, ATR 2) de volumen 100, sin huecos.
fn flat(n: usize) -> Vec<Candle> {
    (0..n)
        .map(|i| {
            bar(
                t0() + TimeDelta::minutes(15) * i32::try_from(i).unwrap(),
                dec!(100),
                dec!(101),
                dec!(99),
                dec!(100),
                100,
            )
        })
        .collect()
}

fn next_start(s: &[Candle]) -> DateTime<Utc> {
    s.last().map_or(t0(), Candle::end)
}

/// Agrega la vela de absorción en soporte: rango 0,8 (~0,42 ATR), volumen 300 (3 veces la mediana),
/// mínimo 99,4.
fn push_absorption(s: &mut Vec<Candle>, v: u32) {
    let at = next_start(s);
    s.push(bar(at, dec!(99.6), dec!(100.2), dec!(99.4), dec!(100), v));
}

fn push(s: &mut Vec<Candle>, h: Decimal, l: Decimal, c: Decimal) {
    let at = next_start(s);
    s.push(bar(at, dec!(100), h, l, c, 100));
}

fn support(price: Decimal) -> AbsorptionLevel {
    AbsorptionLevel {
        origin: LevelOrigin::Liquidity,
        kind: "pdl".into(),
        role: LevelRole::Support,
        price,
        from: t0(),
        until: None,
    }
}

#[test]
fn detects_high_volume_small_range_at_a_support() {
    let mut s = flat(30);
    push_absorption(&mut s, 300);
    let got = absorptions(&s, &[support(dec!(99.4))], None, &cfg());
    assert_eq!(got.len(), 1, "{got:?}");
    let a = &got[0];
    assert_eq!(a.index, 30);
    assert_eq!(a.side, AbsorptionSide::Support);
    assert_eq!(a.relative_volume, dec!(3));
    // ATR de la vela: (2 × 13 + 0,8) ÷ 14 = 1,914…; 0,8 ÷ 1,914 = 0,42.
    assert_eq!(a.range_atr, dec!(0.42));
    assert_eq!(a.levels.len(), 1);
    assert_eq!(a.levels[0].price, dec!(99.4));
    // Sin velas después: el giro está pendiente.
    assert_eq!(a.confirmation, Confirmation::Pending);
    assert_eq!(a.resolved_at, None);
}

#[test]
fn each_condition_is_needed() {
    let lvl = [support(dec!(99.4))];
    // Volumen relativo justo en el umbral: alcanza (≥); apenas abajo, no.
    let mut s = flat(30);
    push_absorption(&mut s, 200);
    assert_eq!(absorptions(&s, &lvl, None, &cfg()).len(), 1);
    let mut s = flat(30);
    push_absorption(&mut s, 199);
    assert!(absorptions(&s, &lvl, None, &cfg()).is_empty());
    // Rango de 1,2 (0,6 ATR): demasiado avance.
    let mut s = flat(30);
    let at = next_start(&s);
    s.push(bar(at, dec!(99.6), dec!(100.6), dec!(99.4), dec!(100), 300));
    assert!(absorptions(&s, &lvl, None, &cfg()).is_empty());
    // Lejos de cualquier nivel.
    let mut s = flat(30);
    push_absorption(&mut s, 300);
    assert!(absorptions(&s, &[support(dec!(95))], None, &cfg()).is_empty());
    assert!(absorptions(&s, &[], None, &cfg()).is_empty());
}

#[test]
fn the_level_has_to_exist_when_the_candle_starts_and_still_be_active() {
    let mut s = flat(30);
    push_absorption(&mut s, 300);
    let start = s[30].start;
    // Nace al cierre de la vela misma: todavía no existía.
    let late = AbsorptionLevel {
        from: s[30].end(),
        ..support(dec!(99.4))
    };
    assert!(absorptions(&s, &[late], None, &cfg()).is_empty());
    // Se barrió antes de la vela: ya no está activo.
    let gone = AbsorptionLevel {
        until: Some(start),
        ..support(dec!(99.4))
    };
    assert!(absorptions(&s, &[gone], None, &cfg()).is_empty());
    // Lo barre esta misma vela (al cierre): estaba activo al empezar.
    let swept_now = AbsorptionLevel {
        until: Some(s[30].end()),
        ..support(dec!(99.4))
    };
    assert_eq!(absorptions(&s, &[swept_now], None, &cfg()).len(), 1);
}

#[test]
fn the_role_of_the_level_sets_the_side() {
    let mut s = flat(30);
    push_absorption(&mut s, 300);
    // Una resistencia en el mínimo no es soporte.
    let res = AbsorptionLevel {
        role: LevelRole::Resistance,
        ..support(dec!(99.4))
    };
    assert!(absorptions(&s, &[res], None, &cfg()).is_empty());
    // Espejo: resistencia en el máximo (100,2) con el cuerpo abajo.
    let mut s = flat(30);
    let at = next_start(&s);
    s.push(bar(at, dec!(100), dec!(100.2), dec!(99.4), dec!(99.6), 300));
    let res = AbsorptionLevel {
        role: LevelRole::Resistance,
        kind: "pdh".into(),
        ..support(dec!(100.2))
    };
    let got = absorptions(&s, &[res], None, &cfg());
    assert_eq!(got.len(), 1);
    assert_eq!(got[0].side, AbsorptionSide::Resistance);
    // Un nivel «ambos» (POC) en el mínimo cuenta como soporte.
    let poc = AbsorptionLevel {
        origin: LevelOrigin::Session,
        kind: "pd_poc".into(),
        role: LevelRole::Both,
        ..support(dec!(99.4))
    };
    let got = absorptions(&s, &[poc], None, &cfg());
    assert_eq!(got.len(), 1);
    assert_eq!(got[0].side, AbsorptionSide::Support);
}

#[test]
fn missing_volume_means_no_absorption() {
    let lvl = [support(dec!(99.4))];
    // La vela misma sin volumen (CFD de IG).
    let mut s = flat(30);
    push_absorption(&mut s, 300);
    s[30].volume = None;
    assert!(absorptions(&s, &lvl, None, &cfg()).is_empty());
    // Una de las 20 anteriores sin volumen: no se inventa la mediana.
    let mut s = flat(30);
    push_absorption(&mut s, 300);
    s[15].volume = None;
    assert!(absorptions(&s, &lvl, None, &cfg()).is_empty());
    // Todas sin volumen.
    let mut s = flat(30);
    push_absorption(&mut s, 300);
    for c in &mut s {
        c.volume = None;
    }
    assert!(absorptions(&s, &lvl, None, &cfg()).is_empty());
    // Mediana 0 (velas sin operaciones): no hay volumen relativo.
    let mut s = flat(30);
    for c in &mut s {
        c.volume = Some(Decimal::ZERO);
    }
    push_absorption(&mut s, 300);
    assert!(absorptions(&s, &lvl, None, &cfg()).is_empty());
}

#[test]
fn warm_up_needs_the_median_window_and_the_atr() {
    let lvl = [support(dec!(99.4))];
    // 19 velas antes: falta una para la mediana de 20.
    let mut s = flat(19);
    push_absorption(&mut s, 300);
    assert!(absorptions(&s, &lvl, None, &cfg()).is_empty());
    // 20 antes: sale.
    let mut s = flat(20);
    push_absorption(&mut s, 300);
    assert_eq!(absorptions(&s, &lvl, None, &cfg()).len(), 1);
    // Con la mediana de 5 velas, el ATR de 14 todavía no existe en la vela 6.
    let short = AbsorptionConfig {
        median_bars: 5.try_into().unwrap(),
        ..cfg()
    };
    let mut s = flat(5);
    push_absorption(&mut s, 300);
    assert!(absorptions(&s, &lvl, None, &short).is_empty());
    assert!(absorptions(&[], &lvl, None, &cfg()).is_empty());
}

#[test]
fn the_reversal_is_known_only_when_it_closes() {
    let lvl = [support(dec!(99.4))];
    let base = || {
        let mut s = flat(30);
        push_absorption(&mut s, 300);
        s
    };
    // Confirmada: la segunda vela cierra arriba del máximo (100,2).
    let mut s = base();
    push(&mut s, dec!(100.2), dec!(99.8), dec!(100));
    push(&mut s, dec!(101), dec!(99.9), dec!(100.8));
    let a = &absorptions(&s, &lvl, None, &cfg())[0];
    assert_eq!(a.confirmation, Confirmation::Confirmed);
    assert_eq!(a.resolved_at, Some(s[32].end()));
    // Fallida: cierra abajo del mínimo (99,4) antes.
    let mut s = base();
    push(&mut s, dec!(100), dec!(99), dec!(99.2));
    push(&mut s, dec!(101), dec!(99.9), dec!(100.8));
    let a = &absorptions(&s, &lvl, None, &cfg())[0];
    assert_eq!(a.confirmation, Confirmation::Failed);
    assert_eq!(a.resolved_at, Some(s[31].end()));
    // Vencida: 3 velas sin cerrar afuera.
    let mut s = base();
    for _ in 0..3 {
        push(&mut s, dec!(100.2), dec!(99.6), dec!(100));
    }
    push(&mut s, dec!(101), dec!(99.9), dec!(100.8));
    let a = &absorptions(&s, &lvl, None, &cfg())[0];
    assert_eq!(a.confirmation, Confirmation::Expired);
    assert_eq!(a.resolved_at, Some(s[33].end()));
    // Pendiente: 2 velas sin cerrar afuera, falta la tercera.
    let mut s = base();
    for _ in 0..2 {
        push(&mut s, dec!(100.2), dec!(99.6), dec!(100));
    }
    let a = &absorptions(&s, &lvl, None, &cfg())[0];
    assert_eq!(a.confirmation, Confirmation::Pending);
    assert_eq!(a.resolved_at, None);
}

#[test]
fn gaps_use_the_candles_of_the_series() {
    // Un fin de semana entre la vela 25 y la 26: la mediana usa las 20 velas anteriores de la
    // serie, y el giro las 3 siguientes aunque haya un hueco.
    let mut s = flat(30);
    for c in &mut s[26..] {
        c.start += TimeDelta::days(2);
    }
    push_absorption(&mut s, 300);
    let at = next_start(&s) + TimeDelta::hours(3);
    s.push(bar(at, dec!(100), dec!(101), dec!(99.9), dec!(100.8), 100));
    let got = absorptions(&s, &[support(dec!(99.4))], None, &cfg());
    assert_eq!(got.len(), 1);
    assert_eq!(got[0].confirmation, Confirmation::Confirmed);
    // Un salto de precio en el hueco sube el ATR (True Range con el cierre anterior): una vela
    // chica después de un gap grande sigue siendo chica en ATR.
    let mut s = flat(30);
    for c in &mut s[29..] {
        c.open += dec!(10);
        c.high += dec!(10);
        c.low += dec!(10);
        c.close += dec!(10);
    }
    let at = next_start(&s);
    s.push(bar(
        at,
        dec!(109.6),
        dec!(110.2),
        dec!(109.4),
        dec!(110),
        300,
    ));
    let got = absorptions(&s, &[support(dec!(109.4))], None, &cfg());
    assert_eq!(got.len(), 1);
}

#[test]
fn support_and_resistance_from_confirmed_pivots() {
    let patterns =
        PatternsConfig::from_toml(include_str!("../../../../config/patterns.toml")).unwrap();
    let pivots = PivotLevels {
        strength: patterns.pivots.strength,
        levels: patterns.levels,
    };
    // Tres mínimos de 98 (velas 5, 12 y 19), cada uno pivote con 3 velas de cada lado.
    let mut s = flat(30);
    for i in [5, 12, 19] {
        s[i].low = dec!(98);
    }
    let at = next_start(&s);
    s.push(bar(at, dec!(98.6), dec!(98.8), dec!(98), dec!(98.6), 300));
    let got = absorptions(&s, &[], Some(&pivots), &cfg());
    assert_eq!(got.len(), 1, "{got:?}");
    assert_eq!(got[0].levels[0].origin, LevelOrigin::Pivot);
    assert_eq!(got[0].levels[0].kind, "support");
    assert_eq!(got[0].levels[0].price, dec!(98));
    // Con solo dos mínimos no hay nivel (min_touches = 3).
    s[19].low = dec!(99);
    assert!(absorptions(&s, &[], Some(&pivots), &cfg()).is_empty());
}

#[test]
fn does_not_repaint() {
    // Una serie con varias absorciones y giros: lo calculado con las primeras m velas no cambia
    // con más velas (el giro pendiente puede resolverse después, nunca cambiar uno resuelto).
    let mut s = flat(22);
    let lvl = [
        support(dec!(99.4)),
        AbsorptionLevel {
            role: LevelRole::Resistance,
            kind: "pdh".into(),
            ..support(dec!(100.6))
        },
    ];
    for k in 0..12 {
        match k % 4 {
            0 => push_absorption(&mut s, 300 + k * 10),
            1 => {
                let at = next_start(&s);
                s.push(bar(
                    at,
                    dec!(100.4),
                    dec!(100.6),
                    dec!(99.8),
                    dec!(100),
                    400,
                ));
            }
            _ => push(
                &mut s,
                dec!(101),
                dec!(99),
                dec!(100) + Decimal::from(k % 2) / dec!(2),
            ),
        }
    }
    let full = absorptions(&s, &lvl, None, &cfg());
    assert!(full.len() >= 4, "{full:?}");
    for m in 1..=s.len() {
        let part = absorptions(&s[..m], &lvl, None, &cfg());
        let before: Vec<_> = full.iter().filter(|a| a.index < m).collect();
        assert_eq!(part.len(), before.len(), "m = {m}");
        for (p, f) in part.iter().zip(before) {
            assert_eq!(
                (p.index, p.side, p.relative_volume, p.range_atr, &p.levels),
                (f.index, f.side, f.relative_volume, f.range_atr, &f.levels),
            );
            if p.confirmation != Confirmation::Pending {
                assert_eq!(
                    (p.confirmation, p.resolved_at),
                    (f.confirmation, f.resolved_at)
                );
            }
        }
    }
}
