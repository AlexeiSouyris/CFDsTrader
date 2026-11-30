//! Cálculos de los interactivos de las lecciones (#925). Son ejemplos para aprender: no abren
//! nada, no guardan nada y no tocan el riesgo, el paper ni las órdenes. La UI muestra lo que
//! sale de acá y no hace la cuenta (CLAUDE.md §1).
//!
//! - [`position_pnl`]: lección 1.2, `academy_position_pnl.v1`.

use cfds_core::decimal_str;
use rust_decimal::Decimal;
use serde::{Deserialize, Serialize};

use crate::replay::OrderSide;

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum WidgetError {
    #[error("pedido inválido: {0}")]
    Invalid(&'static str),
}

/// `academy_position_pnl.v1#/$defs/request`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PositionPnlRequest {
    pub side: OrderSide,
    #[serde(with = "decimal_str")]
    pub size: Decimal,
    #[serde(with = "decimal_str")]
    pub entry: Decimal,
    #[serde(with = "decimal_str")]
    pub exit: Decimal,
}

/// `academy_position_pnl.v1`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PositionPnl {
    pub side: OrderSide,
    #[serde(with = "decimal_str")]
    pub size: Decimal,
    #[serde(with = "decimal_str")]
    pub entry: Decimal,
    #[serde(with = "decimal_str")]
    pub exit: Decimal,
    /// Puntos a favor de la posición (negativo: en contra).
    #[serde(with = "decimal_str::signed")]
    pub points: Decimal,
    /// `points × size`, antes de costos.
    #[serde(with = "decimal_str::signed")]
    pub result: Decimal,
}

/// Lección 1.2: el resultado de una posición de ejemplo cerrada a `exit`, antes de costos.
/// Largo = (salida − entrada) × tamaño; corto = (entrada − salida) × tamaño.
pub fn position_pnl(req: &PositionPnlRequest) -> Result<PositionPnl, WidgetError> {
    if req.size <= Decimal::ZERO {
        return Err(WidgetError::Invalid("size tiene que ser mayor que cero"));
    }
    if req.entry <= Decimal::ZERO {
        return Err(WidgetError::Invalid("entry tiene que ser mayor que cero"));
    }
    if req.exit < Decimal::ZERO {
        return Err(WidgetError::Invalid("exit no puede ser negativo"));
    }
    let points = match req.side {
        OrderSide::Long => req.exit - req.entry,
        OrderSide::Short => req.entry - req.exit,
    };
    let result = points
        .checked_mul(req.size)
        .ok_or(WidgetError::Invalid("el resultado no entra en un decimal"))?;
    Ok(PositionPnl {
        side: req.side,
        size: req.size,
        entry: req.entry,
        exit: req.exit,
        points: points.normalize(),
        result: result.normalize(),
    })
}
