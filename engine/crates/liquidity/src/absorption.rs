//! Absorción **aproximada desde velas** (#916; lección 11.4 de la Academia). Solo informativa y
//! educativa: no es una señal, no suma al puntaje ni toca el riesgo, el paper o las órdenes. Los
//! umbrales de `[absorption]` (`config/liquidity.toml`) son **provisorios**: el dueño todavía no
//! los aprobó y nadie los probó como ventaja.
//!
//! La absorción "de verdad" necesita cada operación con su lado y el libro; con velas solo hay
//! volumen total. Esta es la versión «esfuerzo contra resultado»:
//!
//! ```text
//! vela cerrada t es absorción si se cumplen las tres:
//!   1. volumen relativo = V[t] ÷ mediana(V[t−N], …, V[t−1]) ≥ min_relative_volume
//!      (N = median_bars; la misma función que el volumen de la barrida, crate::sweep)
//!   2. rango H − L ≤ max_range_atr × ATR[t]        (ATR de Wilder de atr_period velas)
//!   3. toca un nivel que ya existía al empezar t, con tol = touch_tolerance_atr × ATR[t]:
//!      soporte     L − tol ≤ nivel ≤ mín(O, C) + tol   (el nivel queda en la mecha de abajo)
//!      resistencia máx(O, C) − tol ≤ nivel ≤ H + tol  (en la mecha de arriba)
//!      Un nivel «ambos» (POC, VAH y VAL del día anterior) cuenta como soporte o resistencia.
//!
//! giro (contexto, no condición), en las confirm_bars velas siguientes (K):
//!   en soporte: la primera que cierra > H[t] → confirmed; la primera que cierra < L[t] → failed
//!   (en resistencia, el espejo); ninguna de las K → expired; menos de K velas todavía → pending.
//!   Se conoce recién al cierre de esa vela (`resolved_at`), nunca en t.
//! ```
//!
//! Niveles: los pasa el que llama, cada uno con desde cuándo existe y hasta cuándo está activo
//! (el mapa de liquidez y los niveles de sesión), más los soportes y resistencias de pivotes
//! confirmados de `cfds_patterns::levels_at`, calculados acá con los vigentes al cierre de `t − 1`.
//!
//! Reglas:
//! - Solo velas cerradas. Función pura: lo de la vela `t` (sin el giro) solo usa velas hasta `t`
//!   y niveles que ya existían al empezar `t`; con más velas no cambia (no repinta; hay test).
//! - Sin volumen en la vela o en alguna de las N anteriores (CFD de IG), no hay absorción: no se
//!   inventa.
//! - Calentamiento: sin las N velas anteriores o sin ATR, no hay absorción.
//! - Velas faltantes (huecos, fines de semana): se usan las N anteriores de la serie y las K
//!   siguientes de la serie, como en el resto del crate.

use std::num::NonZeroUsize;
use std::str::FromStr;

use cfds_core::{Candle, decimal_str};
use cfds_indicators::wilder_atr;
use cfds_patterns::{LevelConfig, LevelKind, confirmed_pivots, levels_at};
use chrono::{DateTime, Utc};
use rust_decimal::Decimal;
use serde::{Deserialize, Serialize};

use crate::sweep::relative_volume;

/// Sección `[absorption]` de `config/liquidity.toml`, validada al cargar.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AbsorptionConfig {
    pub median_bars: NonZeroUsize,
    pub min_relative_volume: Decimal,
    pub max_range_atr: Decimal,
    pub atr_period: NonZeroUsize,
    pub touch_tolerance_atr: Decimal,
    pub confirm_bars: NonZeroUsize,
}

#[derive(Deserialize)]
struct RawFile {
    absorption: Raw,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Raw {
    median_bars: NonZeroUsize,
    min_relative_volume: String,
    max_range_atr: String,
    atr_period: NonZeroUsize,
    touch_tolerance_atr: String,
    confirm_bars: NonZeroUsize,
}

impl AbsorptionConfig {
    /// Lee y valida `[absorption]`; ignora las demás secciones de `liquidity.toml`.
    pub fn from_toml(text: &str) -> Result<Self, String> {
        let raw = toml::from_str::<RawFile>(text)
            .map_err(|e| format!("[absorption]: {e}"))?
            .absorption;
        let positive = |name: &str, s: &str| {
            let d = Decimal::from_str(s).map_err(|e| format!("absorption.{name}: {e}"))?;
            if d <= Decimal::ZERO {
                return Err(format!("absorption.{name} tiene que ser mayor que 0"));
            }
            Ok(d)
        };
        let min_relative_volume = positive("min_relative_volume", &raw.min_relative_volume)?;
        if min_relative_volume <= Decimal::ONE {
            return Err("absorption.min_relative_volume tiene que ser mayor que 1".into());
        }
        Ok(Self {
            median_bars: raw.median_bars,
            min_relative_volume,
            max_range_atr: positive("max_range_atr", &raw.max_range_atr)?,
            atr_period: raw.atr_period,
            touch_tolerance_atr: positive("touch_tolerance_atr", &raw.touch_tolerance_atr)?,
            confirm_bars: raw.confirm_bars,
        })
    }
}

/// De dónde sale un nivel.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LevelOrigin {
    /// Mapa de liquidez (`liquidity_levels`: PDH/PDL, semana, sesiones UTC, EQH/EQL, redondos).
    Liquidity,
    /// Niveles de sesión de `crate::session_flow` (ORB, IB, overnight, día anterior, área de valor).
    Session,
    /// Soportes y resistencias de pivotes confirmados (`cfds_patterns::levels_at`).
    Pivot,
}

/// Para qué lado sirve un nivel.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LevelRole {
    Support,
    Resistance,
    /// Sirve de soporte o de resistencia (POC, VAH, VAL).
    Both,
}

/// Un nivel con su vida: existe desde `from` (nunca antes) y deja de estar activo en `until`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AbsorptionLevel {
    pub origin: LevelOrigin,
    /// El tipo dentro de su origen (`pdh`, `or_high`, …), tal como lo nombra su contrato.
    pub kind: String,
    pub role: LevelRole,
    pub price: Decimal,
    pub from: DateTime<Utc>,
    /// `None` = sigue activo.
    pub until: Option<DateTime<Utc>>,
}

impl AbsorptionLevel {
    /// Ya existía al empezar la vela y seguía activo.
    fn active_at(&self, start: DateTime<Utc>) -> bool {
        self.from <= start && self.until.is_none_or(|u| start < u)
    }
}

/// Soportes y resistencias de pivotes (`config/patterns.toml`: `[pivots] strength` y `[levels]`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PivotLevels {
    pub strength: usize,
    pub levels: LevelConfig,
}

/// Lado de la absorción: en un soporte (se absorbieron ventas) o en una resistencia (compras).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AbsorptionSide {
    Support,
    Resistance,
}

/// El giro después de la absorción.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Confirmation {
    /// Cerró más allá del extremo opuesto de la vela antes que del propio.
    Confirmed,
    /// Cerró más allá del extremo propio (el nivel no aguantó).
    Failed,
    /// Pasaron las K velas sin ninguna de las dos.
    Expired,
    /// Todavía no hay K velas después y no pasó ninguna de las dos.
    Pending,
}

/// Un nivel tocado por la vela.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TouchedLevel {
    pub origin: LevelOrigin,
    pub kind: String,
    #[serde(with = "decimal_str")]
    pub price: Decimal,
}

/// Una absorción en la vela cerrada `index`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Absorption {
    /// Índice de la vela en la serie que se pasó.
    #[serde(skip)]
    pub index: usize,
    #[serde(with = "cfds_core::candle::utc_z")]
    pub start: DateTime<Utc>,
    pub side: AbsorptionSide,
    /// `V[t] ÷ mediana`, a 2 decimales (la comparación usa el valor exacto).
    #[serde(with = "decimal_str")]
    pub relative_volume: Decimal,
    /// `(H − L) ÷ ATR[t]`, a 2 decimales.
    #[serde(with = "decimal_str")]
    pub range_atr: Decimal,
    #[serde(with = "decimal_str")]
    pub high: Decimal,
    #[serde(with = "decimal_str")]
    pub low: Decimal,
    #[serde(with = "decimal_str")]
    pub close: Decimal,
    /// Los niveles tocados del lado, de menor a mayor precio.
    pub levels: Vec<TouchedLevel>,
    pub confirmation: Confirmation,
    /// Cierre de la vela que confirmó o falló (o la K-ésima si venció); `None` si está pendiente.
    #[serde(with = "optional_utc_z")]
    pub resolved_at: Option<DateTime<Utc>>,
}

mod optional_utc_z {
    use chrono::{DateTime, SecondsFormat, Utc};
    use serde::{Deserialize, Deserializer, Serializer, de::Error};

    pub fn serialize<S: Serializer>(t: &Option<DateTime<Utc>>, s: S) -> Result<S::Ok, S::Error> {
        match t {
            Some(t) => s.serialize_str(&t.to_rfc3339_opts(SecondsFormat::AutoSi, true)),
            None => s.serialize_none(),
        }
    }

    pub fn deserialize<'de, D: Deserializer<'de>>(d: D) -> Result<Option<DateTime<Utc>>, D::Error> {
        Option::<String>::deserialize(d)?
            .map(|s| {
                if !s.ends_with('Z') {
                    return Err(D::Error::custom(format!("timestamp sin 'Z' (UTC): {s:?}")));
                }
                s.parse::<DateTime<Utc>>().map_err(D::Error::custom)
            })
            .transpose()
    }
}

/// El giro de la absorción de `t` en las `k` velas siguientes de la serie.
fn confirmation(
    candles: &[Candle],
    t: usize,
    side: AbsorptionSide,
    k: usize,
) -> (Confirmation, Option<DateTime<Utc>>) {
    let c = &candles[t];
    let after = &candles[t + 1..candles.len().min(t + 1 + k)];
    for n in after {
        let (won, lost) = match side {
            AbsorptionSide::Support => (n.close > c.high, n.close < c.low),
            AbsorptionSide::Resistance => (n.close < c.low, n.close > c.high),
        };
        if won {
            return (Confirmation::Confirmed, Some(n.end()));
        }
        if lost {
            return (Confirmation::Failed, Some(n.end()));
        }
    }
    match after.last() {
        Some(last) if after.len() == k => (Confirmation::Expired, Some(last.end())),
        _ => (Confirmation::Pending, None),
    }
}

/// Las absorciones de `candles` (cerradas, un solo timeframe, en orden) en los `levels` dados y,
/// con `pivots`, en los soportes y resistencias de pivotes confirmados. Ordenadas por vela y lado.
pub fn absorptions(
    candles: &[Candle],
    levels: &[AbsorptionLevel],
    pivots: Option<&PivotLevels>,
    cfg: &AbsorptionConfig,
) -> Vec<Absorption> {
    let atr = wilder_atr(candles, cfg.atr_period.get());
    let pivot_list = pivots
        .map(|p| confirmed_pivots(candles, p.strength))
        .unwrap_or_default();
    let mut out = Vec::new();
    for (t, c) in candles.iter().enumerate() {
        let Some(a) = atr[t].filter(|a| *a > Decimal::ZERO) else {
            continue;
        };
        let range = c.high - c.low;
        if range > cfg.max_range_atr * a {
            continue;
        }
        let Some(rv) = relative_volume(candles, t, cfg.median_bars) else {
            continue;
        };
        if rv < cfg.min_relative_volume {
            continue;
        }
        let tol = cfg.touch_tolerance_atr * a;
        let body_low = c.open.min(c.close);
        let body_high = c.open.max(c.close);
        let at_support = |p: Decimal| c.low - tol <= p && p <= body_low + tol;
        let at_resistance = |p: Decimal| body_high - tol <= p && p <= c.high + tol;
        // Pivotes: los niveles vigentes al cierre de t − 1 (ya existían al empezar t).
        let from_pivots: Vec<AbsorptionLevel> = match (pivots, t.checked_sub(1)) {
            (Some(p), Some(prev)) => levels_at(prev, &pivot_list, &p.levels)
                .into_iter()
                .map(|l| AbsorptionLevel {
                    origin: LevelOrigin::Pivot,
                    kind: match l.kind {
                        LevelKind::Support => "support",
                        LevelKind::Resistance => "resistance",
                    }
                    .into(),
                    role: match l.kind {
                        LevelKind::Support => LevelRole::Support,
                        LevelKind::Resistance => LevelRole::Resistance,
                    },
                    price: l.price,
                    from: c.start,
                    until: None,
                })
                .collect(),
            _ => Vec::new(),
        };
        let active: Vec<&AbsorptionLevel> = levels
            .iter()
            .filter(|l| l.active_at(c.start))
            .chain(&from_pivots)
            .collect();
        for side in [AbsorptionSide::Support, AbsorptionSide::Resistance] {
            let mut touched: Vec<TouchedLevel> = active
                .iter()
                .filter(|l| match side {
                    AbsorptionSide::Support => {
                        l.role != LevelRole::Resistance && at_support(l.price)
                    }
                    AbsorptionSide::Resistance => {
                        l.role != LevelRole::Support && at_resistance(l.price)
                    }
                })
                .map(|l| TouchedLevel {
                    origin: l.origin,
                    kind: l.kind.clone(),
                    price: l.price,
                })
                .collect();
            if touched.is_empty() {
                continue;
            }
            touched.sort_by(|x, y| (x.price, x.origin, &x.kind).cmp(&(y.price, y.origin, &y.kind)));
            touched.dedup();
            let (confirmation, resolved_at) =
                confirmation(candles, t, side, cfg.confirm_bars.get());
            out.push(Absorption {
                index: t,
                start: c.start,
                side,
                relative_volume: rv.round_dp(2),
                range_atr: (range / a).round_dp(2),
                high: c.high,
                low: c.low,
                close: c.close,
                levels: touched,
                confirmation,
                resolved_at,
            });
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use rust_decimal::dec;

    const REAL: &str = include_str!("../../../../config/liquidity.toml");

    #[test]
    fn the_repository_config_has_the_provisional_values_of_the_issue() {
        let c = AbsorptionConfig::from_toml(REAL).unwrap();
        assert_eq!(c.median_bars.get(), 20);
        assert_eq!(c.min_relative_volume, dec!(2));
        assert_eq!(c.max_range_atr, dec!(0.5));
        assert_eq!(c.atr_period.get(), 14);
        assert_eq!(c.touch_tolerance_atr, dec!(0.1));
        assert_eq!(c.confirm_bars.get(), 3);
        // La misma ventana que el volumen de la barrida.
        let sweep = crate::sweep::SweepVolumeConfig::from_toml(REAL).unwrap();
        assert_eq!(c.median_bars, sweep.median_bars);
    }

    #[test]
    fn rejects_invalid_values() {
        for bad in [
            REAL.replace(
                r#"min_relative_volume = "2""#,
                r#"min_relative_volume = "1""#,
            ),
            REAL.replace(r#"max_range_atr = "0.5""#, r#"max_range_atr = "0""#),
            REAL.replace(
                r#"touch_tolerance_atr = "0.1""#,
                r#"touch_tolerance_atr = "-1""#,
            ),
            REAL.replace("confirm_bars = 3", "confirm_bars = 0"),
            REAL.replace("confirm_bars = 3", "confirm_bars = 3\nextra = 1"),
        ] {
            assert!(AbsorptionConfig::from_toml(&bad).is_err(), "{bad}");
            assert!(crate::LiquidityConfig::from_toml(&bad).is_err());
        }
    }
}
