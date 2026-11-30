//! Capas del gráfico de la Academia (#921): el sub-bloque `layers` del bloque `analysis` de
//! `chart_export.v1`. Solo **junta** lo que calculan `cfds_indicators` y `cfds_patterns` con los
//! mismos parámetros que la estrategia (`config/patterns.toml`); no entra al puntaje ni al riesgo.
//!
//! - **ATR**: el de Wilder de `[candles] atr_period`, un valor por vela (`None` en el
//!   calentamiento). Cada valor usa solo velas hasta esa.
//! - **Pivotes**: los confirmados de `[pivots] strength`. Un pivote existe desde
//!   `confirmed_index` (la vela que lo confirma), nunca antes.
//! - **Soportes y resistencias** (`[levels]`): los niveles vigentes en cada vela
//!   (`levels_at`), como una lista de cambios: cada conjunto vale desde `from_index` hasta el
//!   siguiente.
//! - **Doble techo y doble suelo** (`[double]`): cada gatillo (`double_at`), en su vela.
//! - **Sweep** (`cfds_liquidity::sweeps_at`): la vela de 15m que pincha el último pivote de 1h
//!   confirmado y vuelve a cerrar adentro. Las velas de 1h se arman con las de 15m
//!   (`aggregate_h1`: solo horas con sus cuatro velas) y un pivote de 1h cuenta recién cuando cerró
//!   su vela de confirmación.
//! - **BOS y CHoCH** (`cfds_liquidity::structure_breaks`): el cierre que rompe el último pivote de
//!   15m confirmado, según la tendencia de la última vela de 1h **cerrada** (`config/indicators.toml`
//!   `[trend]`).
//! - **Tendencia de 1h** (#925, lección 4.3): esa misma tendencia, una por vela de 15m (`up`,
//!   `down` o `neutral`; `None` sin una vela de 1h cerrada o en su calentamiento).
//!
//! Todo es causal: el valor de una vela cerrada no cambia al llegar velas nuevas (hay tests que lo
//! verifican), y [`ExportLayers::since`] recorta una vista calculada con calentamiento.

use cfds_core::{Candle, decimal_str};
use cfds_indicators::{Trend, TrendConfig, trend, wilder_atr};
use cfds_liquidity::{BreakKind, Side, structure_breaks, sweeps_at};
use cfds_market_data::aggregate_h1;
use cfds_patterns::{
    DoubleKind, LevelKind, PatternsConfig, PivotKind, confirmed_pivots, double_at, levels_at,
};
use rust_decimal::Decimal;
use serde::{Deserialize, Serialize};

use cfds_strategy::align_closed;

use crate::analysis::option_vec;

/// Lo que usan las capas: `config/patterns.toml` y `[trend]` de `config/indicators.toml`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LayersConfig {
    pub patterns: PatternsConfig,
    pub trend: TrendConfig,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ExportLayers {
    pub atr_period: usize,
    /// Un valor por vela (alineado con `candles`): ATR de Wilder; `None` en el calentamiento.
    #[serde(with = "option_vec")]
    pub atr: Vec<Option<Decimal>>,
    pub pivot_strength: usize,
    /// Pivotes confirmados, en orden de vela.
    pub pivots: Vec<ExportPivot>,
    /// Soportes y resistencias vigentes: cada conjunto vale desde su `from_index` hasta el
    /// siguiente (un conjunto vacío = ninguno vigente).
    pub levels: Vec<ExportLevelSet>,
    /// Gatillos de doble techo y doble suelo, en orden.
    pub doubles: Vec<ExportDouble>,
    /// Sweeps de los pivotes de 1h, en orden.
    pub sweeps: Vec<ExportSweep>,
    /// Rupturas de estructura (BOS y CHoCH), en orden.
    pub structure: Vec<ExportBreak>,
    /// Una por vela (alineada con `candles`): la tendencia de la última vela de 1h cerrada.
    pub trend_1h: Vec<Option<String>>,
}

fn side(s: Side) -> String {
    match s {
        Side::Long => "long",
        Side::Short => "short",
    }
    .into()
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ExportSweep {
    /// Vela de 15m del sweep (la señal es su cierre).
    pub index: usize,
    /// `long`: barrió un pivote bajo y cerró arriba; `short`: el espejo.
    pub side: String,
    /// Precio del pivote de 1h barrido.
    #[serde(with = "decimal_str")]
    pub level: Decimal,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ExportBreak {
    /// Vela que cierra del otro lado del pivote.
    pub index: usize,
    pub side: String,
    pub kind: String,
    #[serde(with = "decimal_str")]
    pub level: Decimal,
    /// Vela del pivote roto.
    pub pivot_index: usize,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ExportLevelSet {
    pub from_index: usize,
    pub levels: Vec<ExportLevel>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ExportLevel {
    pub kind: String,
    #[serde(with = "decimal_str")]
    pub price: Decimal,
    pub touches: usize,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ExportDouble {
    pub kind: String,
    /// Vela del gatillo: el cierre cruza el neckline.
    pub index: usize,
    pub first_index: usize,
    #[serde(with = "decimal_str")]
    pub first_price: Decimal,
    pub second_index: usize,
    #[serde(with = "decimal_str")]
    pub second_price: Decimal,
    #[serde(with = "decimal_str")]
    pub neckline: Decimal,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ExportPivot {
    pub kind: String,
    /// Vela del máximo o mínimo.
    pub index: usize,
    /// Vela desde la que el pivote existe (la que lo confirma).
    pub confirmed_index: usize,
    #[serde(with = "decimal_str")]
    pub price: Decimal,
}

/// Las capas sobre todas las velas de `m15` (en orden).
pub fn chart_layers(m15: &[Candle], lc: &LayersConfig) -> ExportLayers {
    let cfg = &lc.patterns;
    let strength = cfg.pivots.strength;
    let found = confirmed_pivots(m15, strength);
    let atr = wilder_atr(m15, cfg.candles.atr_period);
    let mut levels: Vec<ExportLevelSet> = Vec::new();
    let mut doubles = Vec::new();
    for t in 0..m15.len() {
        let now: Vec<ExportLevel> = levels_at(t, &found, &cfg.levels)
            .into_iter()
            .map(|l| ExportLevel {
                kind: match l.kind {
                    LevelKind::Support => "support",
                    LevelKind::Resistance => "resistance",
                }
                .into(),
                price: l.price.normalize(),
                touches: l.touches,
            })
            .collect();
        let changed = levels.last().map_or(!now.is_empty(), |s| s.levels != now);
        if changed {
            levels.push(ExportLevelSet {
                from_index: t,
                levels: now,
            });
        }
        for d in double_at(m15, t, &found, &atr, &cfg.double) {
            doubles.push(ExportDouble {
                kind: match d.kind {
                    DoubleKind::Top => "top",
                    DoubleKind::Bottom => "bottom",
                }
                .into(),
                index: t,
                first_index: d.first.index,
                first_price: d.first.price,
                second_index: d.second.index,
                second_price: d.second.price,
                neckline: d.neckline,
            });
        }
    }
    // 1h armadas con las de 15m; la tendencia en cada vela de 15m es la de la última de 1h cerrada
    let h1 = aggregate_h1(m15).unwrap_or_default();
    let h1_trend = trend(&h1, &lc.trend);
    let aligned: Vec<_> = align_closed(&h1, m15)
        .iter()
        .map(|j| j.and_then(|j| h1_trend[j]))
        .collect();
    let structure = structure_breaks(m15, &found, &aligned)
        .into_iter()
        .map(|b| ExportBreak {
            index: b.index,
            side: side(b.side),
            kind: match b.kind {
                BreakKind::Bos => "bos",
                BreakKind::Choch => "choch",
            }
            .into(),
            level: b.level,
            pivot_index: b.pivot_index,
        })
        .collect();
    let trend_1h = aligned
        .iter()
        .map(|t| {
            t.map(|t| {
                match t {
                    Trend::Up => "up",
                    Trend::Down => "down",
                    Trend::Neutral => "neutral",
                }
                .to_owned()
            })
        })
        .collect();
    let h1_pivots = confirmed_pivots(&h1, strength);
    let sweeps = m15
        .iter()
        .enumerate()
        .flat_map(|(t, c)| {
            sweeps_at(c, &h1, &h1_pivots)
                .into_iter()
                .map(move |s| ExportSweep {
                    index: t,
                    side: side(s.side),
                    level: s.level,
                })
        })
        .collect();
    let pivots = found
        .into_iter()
        .map(|p| ExportPivot {
            kind: match p.kind {
                PivotKind::High => "high",
                PivotKind::Low => "low",
            }
            .into(),
            index: p.index,
            confirmed_index: p.confirmed_at,
            price: p.price,
        })
        .collect();
    ExportLayers {
        atr_period: cfg.candles.atr_period,
        atr,
        pivot_strength: strength,
        pivots,
        levels,
        doubles,
        sweeps,
        structure,
        trend_1h,
    }
}

/// Las capas de una **vista**: calculadas sobre `m15` entero (calentamiento + vista) y recortadas
/// desde `first_visible` (ver [`ExportLayers::since`]).
pub fn chart_layers_view(m15: &[Candle], first_visible: usize, cfg: &LayersConfig) -> ExportLayers {
    chart_layers(m15, cfg).since(first_visible)
}

impl ExportLayers {
    /// Lo de las velas desde `offset`, con los índices corridos. Un pivote, un doble o una
    /// ruptura cuya primera vela (la del pivote) es anterior a la vista no se puede expresar con índices de la vista y se
    /// descarta; el conjunto de niveles vigente en la primera vela de la vista arranca en 0.
    #[must_use]
    pub fn since(mut self, offset: usize) -> Self {
        if offset == 0 {
            return self;
        }
        self.atr.drain(..offset.min(self.atr.len()));
        self.trend_1h.drain(..offset.min(self.trend_1h.len()));
        self.pivots.retain(|p| p.index >= offset);
        for p in &mut self.pivots {
            p.index -= offset;
            p.confirmed_index -= offset;
        }
        let sets = std::mem::take(&mut self.levels);
        let active = sets.iter().rposition(|s| s.from_index <= offset);
        self.levels = sets
            .into_iter()
            .enumerate()
            .filter(|(k, s)| s.from_index > offset || Some(*k) == active)
            .map(|(_, mut s)| {
                s.from_index = s.from_index.saturating_sub(offset);
                s
            })
            .collect();
        self.sweeps.retain(|w| w.index >= offset);
        for w in &mut self.sweeps {
            w.index -= offset;
        }
        self.structure.retain(|b| b.pivot_index >= offset);
        for b in &mut self.structure {
            b.index -= offset;
            b.pivot_index -= offset;
        }
        self.doubles.retain(|d| d.first_index >= offset);
        for d in &mut self.doubles {
            d.index -= offset;
            d.first_index -= offset;
            d.second_index -= offset;
        }
        self
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use cfds_core::Timeframe;
    use chrono::{DateTime, TimeDelta, Utc};
    use rust_decimal::dec;

    fn cfg() -> LayersConfig {
        LayersConfig {
            patterns: PatternsConfig::from_toml(include_str!("../../../../config/patterns.toml"))
                .unwrap(),
            trend: TrendConfig::from_toml(include_str!("../../../../config/indicators.toml"))
                .unwrap(),
        }
    }

    fn bar(i: usize, o: Decimal, h: Decimal, l: Decimal, c: Decimal) -> Candle {
        let t0: DateTime<Utc> = "2026-11-19T14:30:00Z".parse().unwrap();
        Candle {
            instrument_id: "US100".parse().unwrap(),
            timeframe: Timeframe::M15,
            start: t0 + TimeDelta::minutes(15 * i as i64),
            open: o,
            high: h,
            low: l,
            close: c,
            volume: None,
        }
    }

    /// Una serie en zigzag con máximos y mínimos locales claros; con `drift`, cada ciclo sube 1.
    fn wave(n: usize, drift: bool) -> Vec<Candle> {
        (0..n)
            .map(|i| {
                let w = [0, 2, 4, 6, 8, 6, 4, 2, 0, 3, 7, 10, 7, 3][i % 14];
                let up = if drift { i / 14 } else { 0 };
                let mid = dec!(100) + Decimal::from(w) + Decimal::from(up);
                bar(i, mid, mid + dec!(1), mid - dec!(1), mid + dec!(0.5))
            })
            .collect()
    }

    fn series(n: usize) -> Vec<Candle> {
        wave(n, true)
    }

    /// Doble suelo (el de `cfds_patterns/tests/chart_patterns.rs`): suelos en 5 y 20, neckline 100
    /// en la vela 12, el cierre la cruza en la 25.
    fn double_bottom() -> Vec<Candle> {
        (0..40)
            .map(|i| match i {
                5 => bar(i, dec!(96), dec!(97), dec!(90), dec!(96)),
                20 => bar(i, dec!(96), dec!(97), dec!(90.2), dec!(96)),
                12 => bar(i, dec!(96), dec!(100), dec!(95), dec!(96)),
                24 => bar(i, dec!(96), dec!(99.5), dec!(95), dec!(99)),
                25 => bar(i, dec!(99), dec!(102), dec!(98), dec!(101)),
                _ => bar(i, dec!(96), dec!(97), dec!(95), dec!(96)),
            })
            .collect()
    }

    #[test]
    fn levels_are_the_engine_levels_as_changes() {
        let c = wave(140, false);
        let l = chart_layers(&c, &cfg());
        assert!(
            !l.levels.is_empty(),
            "el zigzag plano repite máximos y mínimos"
        );
        let pivots = confirmed_pivots(&c, 3);
        // cada conjunto es lo que dice levels_at en su vela y en las siguientes hasta el próximo
        for (k, set) in l.levels.iter().enumerate() {
            let to = l.levels.get(k + 1).map_or(c.len(), |n| n.from_index);
            for t in set.from_index..to {
                let engine: Vec<(Decimal, usize)> = levels_at(t, &pivots, &cfg().patterns.levels)
                    .iter()
                    .map(|x| (x.price, x.touches))
                    .collect();
                let ours: Vec<(Decimal, usize)> =
                    set.levels.iter().map(|x| (x.price, x.touches)).collect();
                assert_eq!(ours, engine, "vela {t}");
            }
        }
        assert!(
            l.levels
                .iter()
                .flat_map(|s| &s.levels)
                .any(|x| x.kind == "support")
        );
        assert!(
            l.levels
                .iter()
                .flat_map(|s| &s.levels)
                .any(|x| x.kind == "resistance")
        );
        assert!(
            l.levels
                .iter()
                .flat_map(|s| &s.levels)
                .all(|x| x.touches >= 3)
        );
    }

    #[test]
    fn a_double_bottom_is_marked_on_its_trigger() {
        let l = chart_layers(&double_bottom(), &cfg());
        assert_eq!(l.doubles.len(), 1);
        let d = &l.doubles[0];
        assert_eq!(d.kind, "bottom");
        assert_eq!((d.index, d.first_index, d.second_index), (25, 5, 20));
        assert_eq!(
            (d.first_price, d.second_price, d.neckline),
            (dec!(90), dec!(90.2), dec!(100))
        );
        // antes del gatillo no hay doble: con la serie cortada en la vela 24, nada
        assert!(
            chart_layers(&double_bottom()[..25], &cfg())
                .doubles
                .is_empty()
        );
    }

    #[test]
    fn atr_and_pivots_come_from_the_engine_functions() {
        let c = series(80);
        let l = chart_layers(&c, &cfg());
        assert_eq!(l.atr_period, 14);
        assert_eq!(l.atr, wilder_atr(&c, 14));
        assert!(l.atr[..13].iter().all(Option::is_none), "calentamiento");
        assert!(l.atr[13].is_some());
        assert_eq!(l.pivot_strength, 3);
        let engine = confirmed_pivots(&c, 3);
        assert_eq!(l.pivots.len(), engine.len());
        assert!(!l.pivots.is_empty());
        for (p, e) in l.pivots.iter().zip(&engine) {
            assert_eq!(
                (p.index, p.confirmed_index, p.price),
                (e.index, e.confirmed_at, e.price)
            );
            assert_eq!(p.confirmed_index, p.index + 3, "confirmado N velas después");
        }
    }

    /// Sin repintado: lo de una vela cerrada no cambia al sumar velas nuevas.
    #[test]
    fn a_closed_candle_never_changes() {
        let c = series(120);
        let full = chart_layers(&c, &cfg());
        for n in [20, 47, 90, 119] {
            let part = chart_layers(&c[..n], &cfg());
            assert_eq!(part.atr, full.atr[..n], "ATR con {n}");
            let known: Vec<_> = full
                .pivots
                .iter()
                .filter(|p| p.confirmed_index < n)
                .cloned()
                .collect();
            assert_eq!(part.pivots, known, "pivotes con {n}");
        }
        let c = wave(140, false);
        let full = chart_layers(&c, &cfg());
        for n in [30, 77, 139] {
            let part = chart_layers(&c[..n], &cfg());
            let known: Vec<_> = full
                .levels
                .iter()
                .filter(|s| s.from_index < n)
                .cloned()
                .collect();
            assert_eq!(part.levels, known, "niveles con {n}");
        }
        let c = double_bottom();
        let full = chart_layers(&c, &cfg());
        for n in [26, 33] {
            assert_eq!(
                chart_layers(&c[..n], &cfg()).doubles,
                full.doubles,
                "dobles con {n}"
            );
        }
    }

    /// La vista con calentamiento da lo mismo que la serie entera, con los índices corridos.
    #[test]
    fn a_view_keeps_what_the_full_series_says() {
        let c = series(120);
        let full = chart_layers(&c, &cfg());
        let v = chart_layers_view(&c, 50, &cfg());
        assert_eq!(v.atr, full.atr[50..]);
        let expected: Vec<_> = full
            .pivots
            .iter()
            .filter(|p| p.index >= 50)
            .map(|p| ExportPivot {
                index: p.index - 50,
                confirmed_index: p.confirmed_index - 50,
                ..p.clone()
            })
            .collect();
        assert_eq!(v.pivots, expected);

        let c = wave(140, false);
        let full = chart_layers(&c, &cfg());
        let v = chart_layers_view(&c, 60, &cfg());
        assert_eq!(
            v.levels[0].from_index, 0,
            "el vigente arranca en la primera vela"
        );
        for (k, set) in v.levels.iter().enumerate() {
            let at = set.from_index + 60;
            let src = full.levels.iter().rfind(|s| s.from_index <= at).unwrap();
            assert_eq!(set.levels, src.levels);
            if k > 0 {
                assert_eq!(src.from_index, at);
            }
        }
        // un doble cuyo primer suelo es anterior a la vista se descarta
        let c = double_bottom();
        assert!(chart_layers_view(&c, 6, &cfg()).doubles.is_empty());
        let d = &chart_layers_view(&c, 5, &cfg()).doubles[0];
        assert_eq!((d.index, d.first_index, d.second_index), (20, 0, 15));
    }

    /// 640 velas desde una hora en punto: zigzag que sube (tendencia de 1h alcista) con una mecha
    /// larga hacia abajo cada 23 velas (para que haya sweeps de los pivotes de 1h).
    fn trending() -> Vec<Candle> {
        let t0: DateTime<Utc> = "2026-11-16T00:00:00Z".parse().unwrap();
        (0..640)
            .map(|i| {
                let w = [0, 3, 6, 9, 12, 9, 6, 3, 0, 4, 8, 13, 8, 4][i % 14];
                let mid = dec!(100) + Decimal::from(w) + Decimal::from(i / 7);
                let wick = if i % 23 == 0 { dec!(15) } else { dec!(1) };
                Candle {
                    start: t0 + TimeDelta::minutes(15 * i as i64),
                    ..bar(i, mid, mid + dec!(1), mid - wick, mid + dec!(0.5))
                }
            })
            .collect()
    }

    #[test]
    fn sweeps_and_breaks_follow_their_definitions() {
        let c = trending();
        let l = chart_layers(&c, &cfg());
        assert!(!l.structure.is_empty(), "rompe pivotes");
        assert!(l.structure.iter().any(|b| b.kind == "bos"));
        assert!(!l.sweeps.is_empty(), "las mechas barren pivotes de 1h");
        for b in &l.structure {
            let (prev, now) = (c[b.index - 1].close, c[b.index].close);
            let p = l.pivots.iter().find(|p| p.index == b.pivot_index).unwrap();
            assert_eq!(p.price, b.level);
            assert!(
                p.confirmed_index <= b.index,
                "pivote confirmado antes de romperse"
            );
            match b.side.as_str() {
                "long" => assert!(now > b.level && prev <= b.level),
                _ => assert!(now < b.level && prev >= b.level),
            }
        }
        for w in &l.sweeps {
            let k = &c[w.index];
            match w.side.as_str() {
                "long" => assert!(k.low < w.level && k.close > w.level),
                _ => assert!(k.high > w.level && k.close < w.level),
            }
        }
        // sin repintado: cortar la serie no cambia lo que ya pasó
        for n in [250, 401, 639] {
            let part = chart_layers(&c[..n], &cfg());
            let s: Vec<_> = l.sweeps.iter().filter(|w| w.index < n).cloned().collect();
            assert_eq!(part.sweeps, s, "sweeps con {n}");
            let b: Vec<_> = l
                .structure
                .iter()
                .filter(|b| b.index < n)
                .cloned()
                .collect();
            assert_eq!(part.structure, b, "rupturas con {n}");
        }
        // vista: índices corridos; una ruptura de un pivote anterior a la vista se descarta
        let v = chart_layers_view(&c, 300, &cfg());
        let b: Vec<_> = l
            .structure
            .iter()
            .filter(|b| b.pivot_index >= 300)
            .map(|b| ExportBreak {
                index: b.index - 300,
                pivot_index: b.pivot_index - 300,
                ..b.clone()
            })
            .collect();
        assert_eq!(v.structure, b);
        let s: Vec<_> = l
            .sweeps
            .iter()
            .filter(|w| w.index >= 300)
            .map(|w| ExportSweep {
                index: w.index - 300,
                ..w.clone()
            })
            .collect();
        assert_eq!(v.sweeps, s);
    }

    /// La tendencia de 1h es la de la última vela de 1h cerrada, una por vela, sin repintado.
    #[test]
    fn trend_1h_is_the_last_closed_hour_trend() {
        let c = trending();
        let l = chart_layers(&c, &cfg());
        assert_eq!(l.trend_1h.len(), c.len());
        let h1 = aggregate_h1(&c).unwrap();
        let engine = trend(&h1, &cfg().trend);
        let expected: Vec<Option<String>> = align_closed(&h1, &c)
            .iter()
            .map(|j| {
                j.and_then(|j| engine[j]).map(|t| {
                    match t {
                        Trend::Up => "up",
                        Trend::Down => "down",
                        Trend::Neutral => "neutral",
                    }
                    .to_owned()
                })
            })
            .collect();
        assert_eq!(l.trend_1h, expected);
        assert!(l.trend_1h[0].is_none(), "sin vela de 1h cerrada todavía");
        assert!(l.trend_1h.iter().any(|t| t.as_deref() == Some("up")));
        for n in [100, 250, c.len() - 1] {
            assert_eq!(
                chart_layers(&c[..n], &cfg()).trend_1h,
                l.trend_1h[..n],
                "con {n}"
            );
        }
        assert_eq!(chart_layers_view(&c, 40, &cfg()).trend_1h, l.trend_1h[40..]);
    }

    /// Sin tendencia de 1h (menos velas que su calentamiento) no hay BOS ni CHoCH.
    #[test]
    fn no_break_without_a_closed_1h_trend() {
        let l = chart_layers(&trending()[..200], &cfg());
        assert!(l.structure.is_empty());
    }

    #[test]
    fn empty_and_short_series() {
        let l = chart_layers(&[], &cfg());
        assert!(l.atr.is_empty() && l.pivots.is_empty());
        assert!(l.levels.is_empty() && l.doubles.is_empty());
        assert!(l.sweeps.is_empty() && l.structure.is_empty());
        let c = series(5);
        let l = chart_layers(&c, &cfg());
        assert_eq!(l.atr.len(), 5);
        assert!(l.atr.iter().all(Option::is_none));
        assert!(chart_layers(&c, &cfg()).since(9).atr.is_empty());
    }
}
