//! Perfil de volumen (POC y área de valor) armado desde barras con volumen (#561, movido acá en
//! #967 para que lo usen la investigación y los niveles de sesión sin duplicarlo).
//!
//! ```text
//! casillero  w = tick × máx(1, redondeo(fracción × apertura / tick))
//! volumen    el de cada barra, repartido en partes iguales a lo largo de [mínimo, máximo]
//! POC        el casillero con más volumen (empate: el más cercano al medio del rango; después,
//!            el más bajo)
//! área       desde el POC se suma el vecino con más volumen hasta llegar a `va` del total
//! ```
//! Es una aproximación: de una barra se sabe el volumen total, no a qué precio se operó cada
//! contrato.

use std::collections::BTreeMap;

use rust_decimal::prelude::ToPrimitive;
use rust_decimal::{Decimal, RoundingStrategy};

/// POC, borde de arriba (VAH) y de abajo (VAL) del área de valor.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Profile {
    pub poc: Decimal,
    pub vah: Decimal,
    pub val: Decimal,
}

/// Ancho del casillero de un perfil que abre en `open`: `tick × máx(1, redondeo(fraction × open /
/// tick))`.
pub fn bin_width(open: Decimal, fraction: Decimal, tick: Decimal) -> Decimal {
    let ticks = (fraction * open / tick)
        .round_dp_with_strategy(0, RoundingStrategy::MidpointAwayFromZero)
        .max(Decimal::ONE);
    tick * ticks
}

/// Perfil de volumen que se arma barra a barra (casilleros en múltiplos de `w`).
#[derive(Debug, Clone)]
pub struct ProfileBuilder {
    w: Decimal,
    bins: BTreeMap<i64, Decimal>,
    high: Option<Decimal>,
    low: Option<Decimal>,
}

fn bin_of(price: Decimal, w: Decimal) -> i64 {
    (price / w).floor().to_i64().unwrap_or(0)
}

impl ProfileBuilder {
    pub fn new(w: Decimal) -> Self {
        Self {
            w,
            bins: BTreeMap::new(),
            high: None,
            low: None,
        }
    }

    /// Reparte el volumen de una barra en partes iguales a lo largo de [mínimo, máximo].
    pub fn add(&mut self, high: Decimal, low: Decimal, volume: Decimal) {
        self.high = Some(self.high.map_or(high, |h| h.max(high)));
        self.low = Some(self.low.map_or(low, |l| l.min(low)));
        if volume <= Decimal::ZERO {
            return;
        }
        if high <= low {
            *self.bins.entry(bin_of(low, self.w)).or_default() += volume;
            return;
        }
        let range = high - low;
        for k in bin_of(low, self.w)..=bin_of(high, self.w) {
            let bottom = Decimal::from(k) * self.w;
            let overlap = high.min(bottom + self.w) - low.max(bottom);
            if overlap > Decimal::ZERO {
                *self.bins.entry(k).or_default() += volume * overlap / range;
            }
        }
    }

    /// POC y área de valor (`va` del volumen), o `None` sin volumen.
    pub fn profile(&self, va: Decimal) -> Option<Profile> {
        let total: Decimal = self.bins.values().copied().sum();
        if total <= Decimal::ZERO {
            return None;
        }
        let (lo_k, hi_k) = (*self.bins.keys().next()?, *self.bins.keys().next_back()?);
        let vol = |k: i64| self.bins.get(&k).copied().unwrap_or_default();
        let mid = (self.high? + self.low?) / Decimal::TWO;
        let center = |k: i64| Decimal::from(k) * self.w + self.w / Decimal::TWO;
        let max = self.bins.values().copied().max()?;
        // Empate: el más cercano al punto medio del rango; después, el más bajo.
        let poc = self
            .bins
            .iter()
            .filter(|(_, v)| **v == max)
            .map(|(k, _)| *k)
            .min_by_key(|k| ((center(*k) - mid).abs(), *k))?;
        let (mut up, mut down) = (poc, poc);
        let mut acc = vol(poc);
        while acc < va * total {
            let (has_up, has_down) = (up < hi_k, down > lo_k);
            match (has_up, has_down) {
                (false, false) => break,
                (true, false) => {
                    up += 1;
                    acc += vol(up);
                }
                (false, true) => {
                    down -= 1;
                    acc += vol(down);
                }
                (true, true) => {
                    let (a, b) = (vol(up + 1), vol(down - 1));
                    if a >= b {
                        up += 1;
                        acc += a;
                    }
                    if b >= a {
                        down -= 1;
                        acc += b;
                    }
                }
            }
        }
        Some(Profile {
            poc: Decimal::from(poc) * self.w,
            vah: Decimal::from(up + 1) * self.w,
            val: Decimal::from(down) * self.w,
        })
    }
}
