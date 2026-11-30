//! Capas del gráfico de la Academia (#921): el sub-bloque `layers` del bloque `analysis` de
//! `chart_export.v1`. Solo **junta** lo que calculan `cfds_indicators` y `cfds_patterns` con los
//! mismos parámetros que la estrategia (`config/patterns.toml`); no entra al puntaje ni al riesgo.
//!
//! - **ATR**: el de Wilder de `[candles] atr_period`, un valor por vela (`None` en el
//!   calentamiento). Cada valor usa solo velas hasta esa.
//! - **Pivotes**: los confirmados de `[pivots] strength`. Un pivote existe desde
//!   `confirmed_index` (la vela que lo confirma), nunca antes.
//!
//! Todo es causal: el valor de una vela cerrada no cambia al llegar velas nuevas (hay tests que lo
//! verifican), y [`ExportLayers::since`] recorta una vista calculada con calentamiento.

use cfds_core::{Candle, decimal_str};
use cfds_indicators::wilder_atr;
use cfds_patterns::{PatternsConfig, PivotKind, confirmed_pivots};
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
    let pivots = confirmed_pivots(m15, strength)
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
        atr: wilder_atr(m15, cfg.candles.atr_period),
        pivot_strength: strength,
        pivots,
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
    /// Lo de las velas desde `offset`, con los índices corridos. Un pivote cuya vela es anterior
    /// a la vista no se puede expresar con índices de la vista y se descarta.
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

    /// Una serie en zigzag con máximos y mínimos locales claros.
    fn series(n: usize) -> Vec<Candle> {
        let t0: DateTime<Utc> = "2026-11-19T14:30:00Z".parse().unwrap();
        (0..n)
            .map(|i| {
                let wave = [0, 2, 4, 6, 8, 6, 4, 2, 0, 3, 7, 10, 7, 3][i % 14];
                let mid = dec!(100) + Decimal::from(wave) + Decimal::from(i / 14);
                Candle {
                    instrument_id: "US100".parse().unwrap(),
                    timeframe: Timeframe::M15,
                    start: t0 + TimeDelta::minutes(15 * i as i64),
                    open: mid,
                    high: mid + dec!(1),
                    low: mid - dec!(1),
                    close: mid + dec!(0.5),
                    volume: None,
                }
            })
            .collect()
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
    }

    #[test]
    fn empty_and_short_series() {
        let l = chart_layers(&[], &cfg());
        assert!(l.atr.is_empty() && l.pivots.is_empty());
        let c = series(5);
        let l = chart_layers(&c, &cfg());
        assert_eq!(l.atr.len(), 5);
        assert!(l.atr.iter().all(Option::is_none));
        assert!(chart_layers(&c, &cfg()).since(9).atr.is_empty());
    }
}
