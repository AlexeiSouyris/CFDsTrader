//! VWAP de sesión con bandas de desviación estándar (#1087). Parámetros en `config/vwap.toml`;
//! la sesión de cada instrumento es la de `config/sessions.toml` (la arma quien llama, en UTC).
//!
//! ```text
//! precio típico      P_i = (máximo_i + mínimo_i + cierre_i) / 3
//! VWAP_t             Σ V_i·P_i / Σ V_i            (i = velas de la sesión de t hasta t incluida)
//! varianza_t         Σ V_i·P_i² / Σ V_i − VWAP_t²  (ponderada por volumen; ≥ 0)
//! σ_t                √varianza_t
//! banda k            VWAP_t ± k·σ_t                (k de `bands`, por ejemplo 1, 2 y 3)
//! ```
//!
//! Reglas:
//! - **Solo velas cerradas**, una por índice: el valor de `t` usa las velas de su sesión hasta
//!   `t` incluida y ninguna posterior. Sin repintado: con más velas, lo ya calculado no cambia
//!   (hay test).
//! - **Ancla**: la apertura de la sesión. Una vela cuenta si cabe entera en `[apertura, cierre)`.
//!   La primera vela de la sesión en los datos tiene que empezar antes de `apertura + duración`
//!   (la primera vela entera): si falta, no se conoce el ancla y la sesión entera queda `None`.
//! - **Calentamiento**: `None` hasta tener `min_bars` velas de la sesión.
//! - **Sin volumen no hay VWAP**: una vela sin volumen (el CFD de IG no lo informa) o con volumen
//!   negativo deja el resto de su sesión en `None`. Nunca se inventa volumen. Una suma de volumen
//!   en 0 tampoco da valor.
//! - Velas fuera de toda sesión: `None`. Un hueco dentro de la sesión (una vela que falta) no
//!   corta: en velas armadas con operaciones, no hay vela si no hubo operaciones.

use std::str::FromStr;

use cfds_core::Candle;
use chrono::{DateTime, Utc};
use rust_decimal::{Decimal, MathematicalOps};
use serde::Deserialize;

/// `config/vwap.toml`, validado al cargar.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VwapConfig {
    /// Múltiplos de σ de las bandas, crecientes y mayores que 0.
    pub bands: Vec<Decimal>,
    /// Velas de la sesión antes del primer valor (≥ 1).
    pub min_bars: usize,
    /// Decimales de los valores que salen (redondeo bancario de `rust_decimal`).
    pub decimals: u32,
}

impl VwapConfig {
    pub fn from_toml(text: &str) -> Result<Self, String> {
        #[derive(Deserialize)]
        #[serde(deny_unknown_fields)]
        struct File {
            vwap: Raw,
        }
        #[derive(Deserialize)]
        #[serde(deny_unknown_fields)]
        struct Raw {
            bands: Vec<String>,
            min_bars: usize,
            decimals: u32,
        }
        let raw = toml::from_str::<File>(text)
            .map_err(|e| e.to_string())?
            .vwap;
        let mut bands = Vec::with_capacity(raw.bands.len());
        for s in &raw.bands {
            let k = Decimal::from_str(s).map_err(|e| format!("vwap.bands: {s:?}: {e}"))?;
            if k <= Decimal::ZERO || bands.last().is_some_and(|p| *p >= k) {
                return Err("vwap.bands: mayores que 0 y crecientes".into());
            }
            bands.push(k);
        }
        if bands.is_empty() {
            return Err("vwap.bands: al menos una banda".into());
        }
        if raw.min_bars == 0 {
            return Err("vwap.min_bars tiene que ser ≥ 1".into());
        }
        if raw.decimals > 12 {
            return Err("vwap.decimals: de 0 a 12".into());
        }
        Ok(Self {
            bands,
            min_bars: raw.min_bars,
            decimals: raw.decimals,
        })
    }
}

/// Una sesión: `[open, close)` en UTC.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SessionWindow {
    pub open: DateTime<Utc>,
    pub close: DateTime<Utc>,
}

/// El VWAP de una vela cerrada y sus bandas (`upper[k]` y `lower[k]` para `bands[k]`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VwapPoint {
    pub vwap: Decimal,
    pub sd: Decimal,
    pub upper: Vec<Decimal>,
    pub lower: Vec<Decimal>,
}

/// Lo acumulado de una sesión.
#[derive(Default)]
struct Acc {
    v: Decimal,
    pv: Decimal,
    p2v: Decimal,
    n: usize,
    /// Sin ancla, sin volumen o con una cuenta imposible: el resto de la sesión queda `None`.
    broken: bool,
}

impl Acc {
    fn add(&mut self, c: &Candle) -> Option<()> {
        let v = c.volume.filter(|v| *v >= Decimal::ZERO)?;
        let p = (c.high + c.low + c.close) / Decimal::from(3);
        let pv = p.checked_mul(v)?;
        self.v = self.v.checked_add(v)?;
        self.pv = self.pv.checked_add(pv)?;
        self.p2v = self.p2v.checked_add(pv.checked_mul(p)?)?;
        self.n += 1;
        Some(())
    }

    fn point(&self, cfg: &VwapConfig) -> Option<VwapPoint> {
        if self.n < cfg.min_bars || self.v <= Decimal::ZERO {
            return None;
        }
        let vwap = self.pv.checked_div(self.v)?;
        let var = (self.p2v.checked_div(self.v)? - vwap.checked_mul(vwap)?).max(Decimal::ZERO);
        let sd = var.sqrt()?;
        let r = |d: Decimal| d.round_dp(cfg.decimals).normalize();
        Some(VwapPoint {
            vwap: r(vwap),
            sd: r(sd),
            upper: cfg.bands.iter().map(|k| r(vwap + *k * sd)).collect(),
            lower: cfg.bands.iter().map(|k| r(vwap - *k * sd)).collect(),
        })
    }
}

/// VWAP de sesión de cada vela de `candles` (en orden y del mismo timeframe), alineado por
/// índice. `sessions` en orden y sin solaparse. Función pura (ver las reglas del módulo).
pub fn session_vwap(
    candles: &[Candle],
    sessions: &[SessionWindow],
    cfg: &VwapConfig,
) -> Vec<Option<VwapPoint>> {
    let mut out = Vec::with_capacity(candles.len());
    let mut s = 0;
    // Sesión en curso y lo acumulado en ella.
    let mut cur: Option<(usize, Acc)> = None;
    for c in candles {
        let (start, end) = (c.start, c.end());
        while s < sessions.len() && sessions[s].close < end {
            s += 1;
        }
        let inside = sessions
            .get(s)
            .is_some_and(|w| w.open <= start && end <= w.close);
        if !inside {
            out.push(None);
            continue;
        }
        if cur.as_ref().is_none_or(|(k, _)| *k != s) {
            let anchored = start < sessions[s].open + c.timeframe.duration();
            cur = Some((
                s,
                Acc {
                    broken: !anchored,
                    ..Acc::default()
                },
            ));
        }
        let Some((_, acc)) = cur.as_mut() else {
            out.push(None);
            continue;
        };
        if !acc.broken && acc.add(c).is_none() {
            acc.broken = true;
        }
        out.push(if acc.broken { None } else { acc.point(cfg) });
    }
    out
}

/// `true` si alguna vela trae volumen (el CFD de IG no lo informa: ahí no hay VWAP).
pub fn has_volume(candles: &[Candle]) -> bool {
    candles.iter().any(|c| c.volume.is_some())
}

#[cfg(test)]
mod tests {
    use super::*;
    use cfds_core::{InstrumentId, Timeframe};
    use rust_decimal::dec;

    const REAL: &str = include_str!("../../../../config/vwap.toml");

    fn at(s: &str) -> DateTime<Utc> {
        s.parse().unwrap()
    }

    fn cfg(min_bars: usize) -> VwapConfig {
        VwapConfig {
            bands: vec![dec!(1), dec!(2), dec!(3)],
            min_bars,
            decimals: 6,
        }
    }

    fn bar(start: &str, h: Decimal, l: Decimal, c: Decimal, v: Option<Decimal>) -> Candle {
        Candle {
            instrument_id: "US500".parse::<InstrumentId>().unwrap(),
            timeframe: Timeframe::M15,
            start: at(start),
            open: c,
            high: h,
            low: l,
            close: c,
            volume: v,
        }
    }

    fn day() -> SessionWindow {
        SessionWindow {
            open: at("2025-03-03T14:30:00Z"),
            close: at("2025-03-03T21:00:00Z"),
        }
    }

    #[test]
    fn the_repository_config_loads() {
        let c = VwapConfig::from_toml(REAL).unwrap();
        assert_eq!(c.bands, vec![dec!(1), dec!(2), dec!(3)]);
        assert!(c.min_bars >= 1);
    }

    #[test]
    fn rejects_invalid_values() {
        for bad in [
            REAL.replace(r#"["1", "2", "3"]"#, r#"["2", "1"]"#),
            REAL.replace(r#"["1", "2", "3"]"#, r#"["0"]"#),
            REAL.replace(r#"["1", "2", "3"]"#, "[]"),
            REAL.replace("min_bars = 2", "min_bars = 0"),
            REAL.replace("decimals = 6", "decimals = 40"),
            REAL.replace("[vwap]", "[vwa]"),
        ] {
            assert!(VwapConfig::from_toml(&bad).is_err(), "{bad}");
        }
    }

    #[test]
    fn hand_computed_vwap_and_bands() {
        // P = 10 con V = 1 y P = 20 con V = 3: VWAP = 70/4 = 17,5; E[P²] = 1300/4 = 325;
        // varianza = 325 − 306,25 = 18,75; σ = 4,330127…
        let c = [
            bar(
                "2025-03-03T14:30:00Z",
                dec!(10),
                dec!(10),
                dec!(10),
                Some(dec!(1)),
            ),
            bar(
                "2025-03-03T14:45:00Z",
                dec!(20),
                dec!(20),
                dec!(20),
                Some(dec!(3)),
            ),
        ];
        let out = session_vwap(&c, &[day()], &cfg(2));
        assert_eq!(out[0], None, "calentamiento");
        let p = out[1].clone().unwrap();
        assert_eq!(p.vwap, dec!(17.5));
        assert_eq!(p.sd, dec!(4.330127));
        assert_eq!(
            p.upper[1],
            (dec!(17.5) + dec!(2) * dec!(18.75).sqrt().unwrap()).round_dp(6)
        );
        assert_eq!(
            p.lower[2],
            (dec!(17.5) - dec!(3) * dec!(18.75).sqrt().unwrap()).round_dp(6)
        );
    }

    #[test]
    fn typical_price_is_hlc3() {
        let c = [bar(
            "2025-03-03T14:30:00Z",
            dec!(12),
            dec!(6),
            dec!(9),
            Some(dec!(5)),
        )];
        let p = session_vwap(&c, &[day()], &cfg(1))[0].clone().unwrap();
        assert_eq!(p.vwap, dec!(9));
        assert_eq!(p.sd, dec!(0));
    }

    #[test]
    fn no_volume_is_no_vwap() {
        let c = [
            bar("2025-03-03T14:30:00Z", dec!(10), dec!(10), dec!(10), None),
            bar(
                "2025-03-03T14:45:00Z",
                dec!(20),
                dec!(20),
                dec!(20),
                Some(dec!(3)),
            ),
        ];
        assert_eq!(session_vwap(&c, &[day()], &cfg(1)), vec![None, None]);
        assert!(has_volume(&c));
        assert!(!has_volume(&c[..1]));
        // Volumen en 0 todo el tiempo: tampoco.
        let z = [bar(
            "2025-03-03T14:30:00Z",
            dec!(10),
            dec!(10),
            dec!(10),
            Some(dec!(0)),
        )];
        assert_eq!(session_vwap(&z, &[day()], &cfg(1)), vec![None]);
    }

    #[test]
    fn missing_anchor_and_outside_session_are_none() {
        // La primera vela de los datos es de las 15:00: falta la apertura (14:30).
        let c = [
            bar(
                "2025-03-03T15:00:00Z",
                dec!(10),
                dec!(10),
                dec!(10),
                Some(dec!(1)),
            ),
            bar(
                "2025-03-03T21:00:00Z",
                dec!(10),
                dec!(10),
                dec!(10),
                Some(dec!(1)),
            ),
        ];
        assert_eq!(session_vwap(&c, &[day()], &cfg(1)), vec![None, None]);
    }

    #[test]
    fn each_session_starts_over() {
        let next = SessionWindow {
            open: at("2025-03-04T14:30:00Z"),
            close: at("2025-03-04T21:00:00Z"),
        };
        let c = [
            bar(
                "2025-03-03T14:30:00Z",
                dec!(10),
                dec!(10),
                dec!(10),
                Some(dec!(1)),
            ),
            bar(
                "2025-03-03T20:45:00Z",
                dec!(30),
                dec!(30),
                dec!(30),
                Some(dec!(1)),
            ),
            bar(
                "2025-03-04T14:30:00Z",
                dec!(50),
                dec!(50),
                dec!(50),
                Some(dec!(2)),
            ),
        ];
        let out = session_vwap(&c, &[day(), next], &cfg(1));
        assert_eq!(out[1].as_ref().unwrap().vwap, dec!(20));
        assert_eq!(out[2].as_ref().unwrap().vwap, dec!(50));
    }

    #[test]
    fn a_closed_candle_never_changes_with_new_candles() {
        let mut c = Vec::new();
        let t0 = at("2025-03-03T14:30:00Z");
        for i in 0..26 {
            let x = Decimal::from(100 + (i * 7) % 11);
            let mut b = bar("2025-03-03T14:30:00Z", x + dec!(2), x - dec!(1), x, None);
            b.start = t0 + Timeframe::M15.duration() * i;
            b.volume = Some(Decimal::from(10 + i));
            c.push(b);
        }
        let all = session_vwap(&c, &[day()], &cfg(2));
        for n in 1..c.len() {
            assert_eq!(session_vwap(&c[..n], &[day()], &cfg(2)), all[..n], "{n}");
        }
        assert!(all[25].is_some());
    }
}
