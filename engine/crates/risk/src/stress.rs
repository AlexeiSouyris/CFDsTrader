//! Prueba de estrés de las posiciones **paper** con un shock de ¿Y si…? (#1041). Función pura:
//! aplica a cada posición los percentiles de la reacción histórica de su instrumento
//! (`whatif_report.v1`, calculado en Python) y mide P/L, cruce del stop, margen y pérdida diaria
//! máxima contra `config/risk.toml`. No envía ni cambia órdenes; es una lectura de riesgo.
//!
//! - P/L por punto = `size` (moneda del instrumento por punto, `position.v1`).
//! - Precio con el shock = `last × (1 + move_pct / 100)`.
//! - Con el stop cruzado se dan dos números: el P/L al precio del shock (un gap puede saltar el
//!   stop) y el P/L si el stop se ejecutara justo en su precio.
//! - El margen escala con el precio (margen porcentual sobre el nominal).
//! - Los totales suman cada posición en el **mismo** percentil: no es la distribución conjunta de
//!   la cartera (los episodios no se mueven todos en su percentil a la vez).

use std::collections::BTreeMap;

use cfds_core::{OrderSide, Position};
use rust_decimal::Decimal;
use serde::Serialize;

use crate::RiskConfig;

const HUNDRED: Decimal = Decimal::ONE_HUNDRED;
/// Decimales de los montos y precios que se muestran.
const SCALE: u32 = 4;

/// La reacción histórica de un instrumento en un horizonte: percentiles en % y su n.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Reaction {
    pub n: u32,
    pub insufficient: bool,
    pub percentiles: Vec<(u32, Decimal)>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Scenario {
    pub p: u32,
    #[serde(with = "cfds_core::decimal_str::signed")]
    pub move_pct: Decimal,
    #[serde(with = "cfds_core::decimal_str::signed")]
    pub price: Decimal,
    #[serde(with = "cfds_core::decimal_str::signed")]
    pub pl_change: Decimal,
    pub stop_crossed: bool,
    /// P/L si el stop se ejecuta en su precio (solo con el stop cruzado).
    #[serde(with = "cfds_core::decimal_str::signed_option")]
    pub pl_change_at_stop: Option<Decimal>,
    #[serde(with = "cfds_core::decimal_str::signed")]
    pub margin: Decimal,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct PositionStress {
    pub position_id: String,
    pub instrument_id: String,
    pub side: OrderSide,
    #[serde(with = "cfds_core::decimal_str::signed")]
    pub size: Decimal,
    #[serde(with = "cfds_core::decimal_str::signed")]
    pub last: Decimal,
    #[serde(with = "cfds_core::decimal_str::signed")]
    pub stop: Decimal,
    /// Distancia al stop en % del último precio (positiva: el stop está del lado de la pérdida).
    #[serde(with = "cfds_core::decimal_str::signed")]
    pub stop_distance_pct: Decimal,
    /// Episodios con datos del instrumento; `None` si no tiene reacción calculada.
    pub n: Option<u32>,
    pub insufficient: bool,
    pub scenarios: Vec<Scenario>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Total {
    pub p: u32,
    #[serde(with = "cfds_core::decimal_str::signed")]
    pub pl_change: Decimal,
    #[serde(with = "cfds_core::decimal_str::signed")]
    pub pl_change_with_stops: Decimal,
    /// Pérdida del día usada después del shock, en % del capital (peor caso, sin stops).
    #[serde(with = "cfds_core::decimal_str::signed")]
    pub daily_loss_after_pct: Decimal,
    /// `daily_loss_after_pct` supera `max_daily_loss_pct`: el límite diario cortaría.
    pub breaches_daily_loss: bool,
    #[serde(with = "cfds_core::decimal_str::signed")]
    pub margin: Decimal,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Stress {
    #[serde(with = "cfds_core::decimal_str::signed")]
    pub equity: Decimal,
    #[serde(with = "cfds_core::decimal_str::signed")]
    pub max_daily_loss_pct: Decimal,
    #[serde(with = "cfds_core::decimal_str::signed")]
    pub daily_loss_used_pct: Decimal,
    pub positions: Vec<PositionStress>,
    pub totals: Vec<Total>,
}

fn sign(side: OrderSide) -> Decimal {
    match side {
        OrderSide::Long => Decimal::ONE,
        OrderSide::Short => Decimal::NEGATIVE_ONE,
    }
}

/// Estrés de `positions` con las reacciones por instrumento. `percentiles` fija las filas de los
/// totales; una posición sin reacción no suma (y lo dice con `n = None`).
pub fn stress(
    cfg: &RiskConfig,
    positions: &[Position],
    equity: Decimal,
    daily_loss_used_pct: Decimal,
    reactions: &BTreeMap<String, Reaction>,
    percentiles: &[u32],
) -> Stress {
    let mut out = Vec::new();
    let mut totals: BTreeMap<u32, (Decimal, Decimal, Decimal)> = percentiles
        .iter()
        .map(|p| (*p, (Decimal::ZERO, Decimal::ZERO, Decimal::ZERO)))
        .collect();
    for pos in positions {
        let s = sign(pos.side);
        let stop_distance_pct = if pos.last > Decimal::ZERO {
            (pos.last - pos.stop) * s / pos.last * HUNDRED
        } else {
            Decimal::ZERO
        };
        let reaction = reactions.get(pos.instrument_id.as_str());
        let mut scenarios = Vec::new();
        if let Some(r) = reaction {
            for (p, mv) in &r.percentiles {
                let price = pos.last * (Decimal::ONE + mv / HUNDRED);
                let pl_change = (price - pos.last) * pos.size * s;
                let crossed = match pos.side {
                    OrderSide::Long => price <= pos.stop,
                    OrderSide::Short => price >= pos.stop,
                };
                let at_stop = crossed.then(|| (pos.stop - pos.last) * pos.size * s);
                let margin = if pos.last > Decimal::ZERO {
                    pos.margin * price / pos.last
                } else {
                    pos.margin
                };
                if let Some(t) = totals.get_mut(p) {
                    t.0 += pl_change;
                    t.1 += at_stop.unwrap_or(pl_change);
                    t.2 += margin;
                }
                scenarios.push(Scenario {
                    p: *p,
                    move_pct: *mv,
                    price: price.round_dp(SCALE),
                    pl_change: pl_change.round_dp(SCALE),
                    stop_crossed: crossed,
                    pl_change_at_stop: at_stop.map(|v| v.round_dp(SCALE)),
                    margin: margin.round_dp(SCALE),
                });
            }
        }
        out.push(PositionStress {
            position_id: pos.position_id.to_string(),
            instrument_id: pos.instrument_id.to_string(),
            side: pos.side,
            size: pos.size,
            last: pos.last,
            stop: pos.stop,
            stop_distance_pct: stop_distance_pct.round_dp(SCALE),
            n: reaction.map(|r| r.n),
            insufficient: reaction.is_none_or(|r| r.insufficient),
            scenarios,
        });
    }
    let totals = totals
        .into_iter()
        .map(|(p, (pl, pl_stops, margin))| {
            let loss_pct = if equity > Decimal::ZERO && pl < Decimal::ZERO {
                -pl / equity * HUNDRED
            } else {
                Decimal::ZERO
            };
            let after = daily_loss_used_pct + loss_pct;
            Total {
                p,
                pl_change: pl.round_dp(SCALE),
                pl_change_with_stops: pl_stops.round_dp(SCALE),
                daily_loss_after_pct: after.round_dp(SCALE),
                breaches_daily_loss: after > cfg.max_daily_loss_pct,
                margin: margin.round_dp(SCALE),
            }
        })
        .collect();
    Stress {
        equity,
        max_daily_loss_pct: cfg.max_daily_loss_pct,
        daily_loss_used_pct,
        positions: out,
        totals,
    }
}
