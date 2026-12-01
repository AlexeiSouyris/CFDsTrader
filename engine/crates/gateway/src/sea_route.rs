//! Rutas por agua para la ruta **estimada** del globo AIS (#1077). La tierra es una grilla
//! conservadora de Natural Earth 1:10m (`config/geo/land_mask.bin`, la genera
//! `tools/land_mask.py`): una celda es tierra si toca tierra. Los canales y ríos navegables que
//! Natural Earth tiene como tierra (Suez, Panamá, Bósforo…) se abren con `[[canal]]` de
//! `config/sea_lanes.toml`. Entre dos puntos: A* por celdas de agua (sin cortar esquinas, con
//! costo extra cerca de la costa) y después se tensa la línea solo donde el tramo de gran círculo
//! sigue por agua. Funciones puras; no es una señal.
#![allow(
    clippy::float_arithmetic,
    reason = "geometría de navegación (km, grados), no dinero"
)]

use std::cmp::Reverse;
use std::collections::BinaryHeap;

use crate::ais_routes::distance_km;

/// Hasta cuántas celdas se busca agua para un punto que cae en tierra (un muelle, un río).
const SNAP_CELLS: i64 = 30;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LandMask {
    w: usize,
    h: usize,
    cpd: usize,
    bits: Vec<u64>,
}

type Cell = (usize, usize);

impl LandMask {
    /// Lee el formato de `tools/land_mask.py`.
    pub fn from_bytes(b: &[u8]) -> Result<Self, String> {
        let bad = || "config/geo/land_mask.bin: formato inválido".to_owned();
        if b.get(..8) != Some(b"CFDLAND1".as_slice()) {
            return Err(bad());
        }
        let mut o = 8;
        let u16_at = |o: &mut usize| -> Result<usize, String> {
            let v = b.get(*o..*o + 2).ok_or_else(bad)?;
            *o += 2;
            Ok(usize::from(u16::from_le_bytes([v[0], v[1]])))
        };
        let (w, h, cpd) = (u16_at(&mut o)?, u16_at(&mut o)?, u16_at(&mut o)?);
        if cpd == 0 || w != 360 * cpd || h != 180 * cpd {
            return Err(bad());
        }
        let mut m = Self {
            w,
            h,
            cpd,
            bits: vec![0; (w * h).div_ceil(64)],
        };
        for y in 0..h {
            let n = u16_at(&mut o)?;
            let (mut x, mut land) = (0, false);
            for _ in 0..n {
                let run = u16_at(&mut o)?;
                if land {
                    for xx in x..(x + run).min(w) {
                        let i = y * w + xx;
                        m.bits[i / 64] |= 1 << (i % 64);
                    }
                }
                x += run;
                land = !land;
            }
            if x != w {
                return Err(bad());
            }
        }
        Ok(m)
    }

    fn land_cell(&self, (x, y): Cell) -> bool {
        let i = y * self.w + x;
        self.bits[i / 64] >> (i % 64) & 1 == 1
    }

    fn set_water(&mut self, (x, y): Cell) {
        let i = y * self.w + x;
        self.bits[i / 64] &= !(1 << (i % 64));
    }

    fn cell(&self, (lat, lon): (f64, f64)) -> Cell {
        let k = self.cpd as f64;
        let x = (((lon + 180.0) * k).floor().max(0.0) as usize).min(self.w - 1);
        let y = (((90.0 - lat) * k).floor().max(0.0) as usize).min(self.h - 1);
        (x, y)
    }

    fn center(&self, (x, y): Cell) -> (f64, f64) {
        let k = self.cpd as f64;
        (90.0 - (y as f64 + 0.5) / k, (x as f64 + 0.5) / k - 180.0)
    }

    /// ¿El punto [lat, lon] cae en una celda de tierra?
    pub fn is_land(&self, at: (f64, f64)) -> bool {
        self.land_cell(self.cell(at))
    }

    /// Tamaño de celda en grados.
    pub fn cell_deg(&self) -> f64 {
        1.0 / self.cpd as f64
    }

    fn near_land(&self, (x, y): Cell, r: usize) -> bool {
        let (y0, y1) = (y.saturating_sub(r), (y + r).min(self.h - 1));
        let (x0, x1) = (x.saturating_sub(r), (x + r).min(self.w - 1));
        (y0..=y1).any(|yy| (x0..=x1).any(|xx| self.land_cell((xx, yy))))
    }

    /// Abre como agua las celdas por las que pasa la polilínea (canales y ríos navegables), en
    /// pasos de un cuarto de celda y sin saltos en diagonal.
    pub fn carve(&mut self, pts: &[(f64, f64)]) {
        let step = self.cell_deg() / 4.0;
        let mut prev: Option<Cell> = None;
        for w in pts.windows(2) {
            let ((la, lo), (lb, lob)) = (w[0], w[1]);
            let n = (((lb - la).abs().max((lob - lo).abs()) / step).ceil() as usize).max(1);
            for s in 0..=n {
                let t = s as f64 / n as f64;
                let c = self.cell((la + (lb - la) * t, lo + (lob - lo) * t));
                if let Some(p) = prev
                    && p.0 != c.0
                    && p.1 != c.1
                {
                    self.set_water((c.0, p.1));
                }
                self.set_water(c);
                prev = Some(c);
            }
        }
    }

    /// Puntos sobre el gran círculo de `a` a `b`, cada un cuarto de celda o menos.
    fn samples(&self, a: (f64, f64), b: (f64, f64)) -> impl Iterator<Item = (f64, (f64, f64))> {
        let (va, vb) = (unit(a), unit(b));
        let ang = dot(va, vb).clamp(-1.0, 1.0).acos();
        let n = ((ang.to_degrees() * self.cpd as f64 * 4.0).ceil() as usize).max(1);
        (0..=n).map(move |s| {
            let t = s as f64 / n as f64;
            (t, latlon(slerp(va, vb, ang, t)))
        })
    }

    /// ¿Todo el tramo de gran círculo de `a` a `b` va por celdas de agua?
    pub fn segment_on_water(&self, a: (f64, f64), b: (f64, f64)) -> bool {
        self.samples(a, b).all(|(_, p)| !self.is_land(p))
    }

    /// Tramo tenso válido: todo por agua y, lejos de las puntas, sin celdas vecinas de tierra
    /// (así no roza la costa por atajar un cabo).
    fn line_of_sight(&self, a: (f64, f64), b: (f64, f64)) -> bool {
        let len = distance_km(a, b);
        let cell_km = 111.2 * self.cell_deg();
        self.samples(a, b).all(|(t, p)| {
            let c = self.cell(p);
            if self.land_cell(c) {
                return false;
            }
            let edge = (t.min(1.0 - t) * len) / cell_km;
            edge <= 2.0 || !self.near_land(c, 1)
        })
    }

    /// Celdas de agua cercanas, de la más cercana a la más lejana (la propia primero si es agua).
    /// Son varias porque la más cercana puede ser un charco aislado (una bahía cerrada en la
    /// grilla).
    fn snap(&self, at: (f64, f64)) -> Vec<Cell> {
        let c = self.cell(at);
        let (cx, cy) = (c.0 as i64, c.1 as i64);
        let mut found: Vec<(f64, Cell)> = Vec::new();
        let mut stop = SNAP_CELLS;
        for r in 0..=SNAP_CELLS {
            if r > stop {
                break;
            }
            for dy in -r..=r {
                for dx in -r..=r {
                    if dx.abs() != r && dy.abs() != r {
                        continue;
                    }
                    let (x, y) = (cx + dx, cy + dy);
                    if x < 0 || y < 0 || x >= self.w as i64 || y >= self.h as i64 {
                        continue;
                    }
                    let cand = (x as usize, y as usize);
                    if !self.land_cell(cand) {
                        found.push((distance_km(at, self.center(cand)), cand));
                    }
                }
            }
            if !found.is_empty() && stop == SNAP_CELLS {
                stop = r + 3;
            }
        }
        found.sort_by(|a, b| a.0.total_cmp(&b.0));
        if !self.land_cell(c) {
            found.retain(|f| f.1 != c);
            found.insert(0, (0.0, c));
        }
        found.into_iter().take(6).map(|f| f.1).collect()
    }

    /// Ruta por agua de `a` a `b` ([lat, lon]); empieza en `a` y termina en `b`. Si una punta cae
    /// en tierra (muelle, río), se une con un tramo recto corto a la celda de agua más cercana.
    /// None si no hay camino por agua.
    pub fn route(&self, a: (f64, f64), b: (f64, f64)) -> Option<Vec<(f64, f64)>> {
        let (land_a, land_b) = (self.is_land(a), self.is_land(b));
        if !land_a && !land_b && self.line_of_sight(a, b) {
            return Some(vec![a, b]);
        }
        let (ca, cb) = (self.snap(a), self.snap(b));
        let cells = ca
            .iter()
            .flat_map(|sa| cb.iter().map(move |sb| (*sa, *sb)))
            .find_map(|(sa, sb)| self.astar(sa, sb))?;
        let mut inner: Vec<(f64, f64)> = cells.iter().map(|c| self.center(*c)).collect();
        if !land_a {
            if inner.len() > 1 && self.segment_on_water(a, inner[1]) {
                inner[0] = a;
            } else {
                inner.insert(0, a);
            }
        }
        if !land_b {
            let n = inner.len();
            if n > 1 && self.segment_on_water(inner[n - 2], b) {
                inner[n - 1] = b;
            } else {
                inner.push(b);
            }
        }
        let mut out = Vec::new();
        if land_a {
            out.push(a);
        }
        out.extend(self.pull(&inner));
        if land_b {
            out.push(b);
        }
        out.dedup();
        Some(out)
    }

    /// Tensa la línea: desde cada punto, el más lejano visible en orden. Un tramo que no se
    /// puede tensar queda como estaba.
    pub fn pull(&self, pts: &[(f64, f64)]) -> Vec<(f64, f64)> {
        let Some(&first) = pts.first() else {
            return Vec::new();
        };
        let mut out = vec![first];
        let mut i = 0;
        while i + 1 < pts.len() {
            let mut j = i + 1;
            while j + 1 < pts.len() && self.line_of_sight(pts[i], pts[j + 1]) {
                j += 1;
            }
            out.push(pts[j]);
            i = j;
        }
        out
    }

    fn astar(&self, from: Cell, to: Cell) -> Option<Vec<Cell>> {
        if from == to {
            return Some(vec![from]);
        }
        let span = from.0.abs_diff(to.0).max(from.1.abs_diff(to.1));
        for margin in [span / 2 + 40, span * 2 + 200] {
            if let Some(p) = self.astar_window(from, to, margin) {
                return Some(p);
            }
        }
        None
    }

    fn astar_window(&self, from: Cell, to: Cell, margin: usize) -> Option<Vec<Cell>> {
        let x0 = from.0.min(to.0).saturating_sub(margin);
        let x1 = (from.0.max(to.0) + margin).min(self.w - 1);
        let y0 = from.1.min(to.1).saturating_sub(margin);
        let y1 = (from.1.max(to.1) + margin).min(self.h - 1);
        let (ww, wh) = (x1 - x0 + 1, y1 - y0 + 1);
        let idx = |(x, y): Cell| (y - y0) * ww + (x - x0);
        let mut g = vec![f64::INFINITY; ww * wh];
        let mut parent = vec![u32::MAX; ww * wh];
        let mut pen = vec![u8::MAX; ww * wh];
        let goal = self.center(to);
        let mut heap = BinaryHeap::new();
        g[idx(from)] = 0.0;
        heap.push(Reverse((
            distance_km(self.center(from), goal).to_bits(),
            idx(from),
        )));
        let at = |i: usize| (x0 + i % ww, y0 + i / ww);
        while let Some(Reverse((fbits, i))) = heap.pop() {
            let c = at(i);
            if c == to {
                let mut path = vec![c];
                let mut k = i;
                while parent[k] != u32::MAX {
                    k = parent[k] as usize;
                    path.push(at(k));
                }
                path.reverse();
                return Some(path);
            }
            let gi = g[i];
            if f64::from_bits(fbits) > gi + distance_km(self.center(c), goal) + 1e-6 {
                continue;
            }
            for (dx, dy) in [
                (-1i64, 0i64),
                (1, 0),
                (0, -1),
                (0, 1),
                (-1, -1),
                (1, -1),
                (-1, 1),
                (1, 1),
            ] {
                let (nx, ny) = (c.0 as i64 + dx, c.1 as i64 + dy);
                if nx < x0 as i64 || ny < y0 as i64 || nx > x1 as i64 || ny > y1 as i64 {
                    continue;
                }
                let n = (nx as usize, ny as usize);
                if self.land_cell(n) {
                    continue;
                }
                // Sin cortar esquinas: en diagonal, las dos celdas de al lado tienen que ser agua.
                if dx != 0 && dy != 0 && (self.land_cell((n.0, c.1)) || self.land_cell((c.0, n.1)))
                {
                    continue;
                }
                let ni = idx(n);
                if pen[ni] == u8::MAX {
                    pen[ni] = if self.near_land(n, 1) {
                        2
                    } else {
                        u8::from(self.near_land(n, 2))
                    };
                }
                let k = match pen[ni] {
                    2 => 2.0,
                    1 => 1.35,
                    _ => 1.0,
                };
                let ng = gi + distance_km(self.center(c), self.center(n)) * k;
                if ng < g[ni] {
                    g[ni] = ng;
                    parent[ni] = i as u32;
                    let f = ng + distance_km(self.center(n), goal);
                    heap.push(Reverse((f.to_bits(), ni)));
                }
            }
        }
        None
    }
}

type V3 = [f64; 3];

fn unit((lat, lon): (f64, f64)) -> V3 {
    let (p, l) = (lat.to_radians(), lon.to_radians());
    [p.cos() * l.cos(), p.cos() * l.sin(), p.sin()]
}

fn latlon(v: V3) -> (f64, f64) {
    (
        v[2].clamp(-1.0, 1.0).asin().to_degrees(),
        v[1].atan2(v[0]).to_degrees(),
    )
}

fn dot(a: V3, b: V3) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

fn slerp(a: V3, b: V3, ang: f64, t: f64) -> V3 {
    if ang < 1e-12 {
        return a;
    }
    let s = ang.sin();
    let (ka, kb) = (((1.0 - t) * ang).sin() / s, (t * ang).sin() / s);
    [
        a[0] * ka + b[0] * kb,
        a[1] * ka + b[1] * kb,
        a[2] * ka + b[2] * kb,
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    const MASK: &[u8] = include_bytes!("../../../../config/geo/land_mask.bin");

    #[test]
    fn mask_knows_land_and_sea() {
        let m = LandMask::from_bytes(MASK).unwrap();
        assert!(m.is_land((24.0, 45.0)), "Riad es tierra");
        assert!(m.is_land((48.85, 2.35)), "París es tierra");
        assert!(!m.is_land((26.5, 56.4)), "Ormuz es agua");
        assert!(!m.is_land((0.0, -30.0)), "Atlántico es agua");
        assert!(m.is_land((25.9, 57.4)), "costa de Irán (el fixture viejo)");
        assert!(LandMask::from_bytes(b"CFDLAND1").is_err());
        assert!(LandMask::from_bytes(b"nada").is_err());
    }

    #[test]
    fn route_goes_around_a_peninsula_and_stays_on_water() {
        let m = LandMask::from_bytes(MASK).unwrap();
        // Del golfo Pérsico al golfo de Omán: hay que rodear Musandam.
        let r = m.route((26.2, 55.6), (25.3, 56.6)).unwrap();
        assert!(r.len() > 2);
        for w in r.windows(2) {
            assert!(
                m.segment_on_water(w[0], w[1]),
                "{:?} → {:?} toca tierra",
                w[0],
                w[1]
            );
        }
    }
}
