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
//!
//! Todo es causal: el valor de una vela cerrada no cambia al llegar velas nuevas (hay tests que lo
//! verifican), y [`ExportLayers::since`] recorta una vista calculada con calentamiento.

use cfds_core::{Candle, decimal_str};
use cfds_indicators::wilder_atr;
use cfds_patterns::{
    DoubleKind, LevelKind, PatternsConfig, PivotKind, confirmed_pivots, double_at, levels_at,
};
use rust_decimal::Decimal;
use serde::{Deserialize, Serialize};

use crate::analysis::option_vec;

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
pub fn chart_layers(m15: &[Candle], cfg: &PatternsConfig) -> ExportLayers {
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
    }
}

/// Las capas de una **vista**: calculadas sobre `m15` entero (calentamiento + vista) y recortadas
/// desde `first_visible` (ver [`ExportLayers::since`]).
pub fn chart_layers_view(
    m15: &[Candle],
    first_visible: usize,
    cfg: &PatternsConfig,
) -> ExportLayers {
    chart_layers(m15, cfg).since(first_visible)
}

impl ExportLayers {
    /// Lo de las velas desde `offset`, con los índices corridos. Un pivote o un doble cuya
    /// primera vela es anterior a la vista no se puede expresar con índices de la vista y se
    /// descarta; el conjunto de niveles vigente en la primera vela de la vista arranca en 0.
    #[must_use]
    pub fn since(mut self, offset: usize) -> Self {
        if offset == 0 {
            return self;
        }
        self.atr.drain(..offset.min(self.atr.len()));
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

    fn cfg() -> PatternsConfig {
        PatternsConfig::from_toml(include_str!("../../../../config/patterns.toml")).unwrap()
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
                let engine: Vec<(Decimal, usize)> = levels_at(t, &pivots, &cfg().levels)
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

    #[test]
    fn empty_and_short_series() {
        let l = chart_layers(&[], &cfg());
        assert!(l.atr.is_empty() && l.pivots.is_empty());
        assert!(l.levels.is_empty() && l.doubles.is_empty());
        let c = series(5);
        let l = chart_layers(&c, &cfg());
        assert_eq!(l.atr.len(), 5);
        assert!(l.atr.iter().all(Option::is_none));
        assert!(chart_layers(&c, &cfg()).since(9).atr.is_empty());
    }
}
