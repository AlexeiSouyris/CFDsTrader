//! Flota oscura (#1120): huecos de AIS de buques tanque cerca de zonas de transbordo entre buques
//! (STS). Definición medible, con todo en `[dark_fleet]` de `config/analytics.toml`:
//!
//! Un **hueco** es un par de posiciones seguidas del mismo buque (categoría en `categories`) donde
//! 1. la primera está dentro de una caja de `[[dark_fleet.box]]`,
//! 2. la siguiente llega `min_gap_hours` o más después (el buque **reapareció**: un silencio en
//!    curso no cuenta), y
//! 3. durante el hueco la fuente sí veía esa caja: al menos `min_coverage` de las horas enteras del
//!    hueco tienen alguna posición de otro buque en la caja. Si no, es un corte de la fuente, no
//!    del buque.
//!
//! **Hueco de AIS ≠ apagado intencional**: la cobertura terrestre tiene zonas ciegas, hay
//! interferencia y el submuestreo guarda una posición por hora pasados unos días. Es contexto con
//! incertidumbre, no una acusación ni una señal.
//!
//! Funciones puras, decimales exactos. Solo usa posiciones hasta `now`: un hueco ya cerrado no
//! cambia con datos nuevos.

use std::collections::{BTreeMap, BTreeSet};

use chrono::{DateTime, Duration, DurationRound, Utc};
use rust_decimal::{Decimal, MathematicalOps};
use serde::Deserialize;

use crate::{ConfigError, section};

/// Una caja `[sur, oeste, norte, este]` en grados.
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct StsBox {
    pub id: String,
    pub name: String,
    pub bounds: [f64; 4],
}

impl StsBox {
    pub fn contains(&self, lat: f64, lon: f64) -> bool {
        let [s, w, n, e] = self.bounds;
        (s..=n).contains(&lat) && (w..=e).contains(&lon)
    }
}

/// `[dark_fleet]` de `config/analytics.toml`.
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DarkFleetConfig {
    /// Categorías de `ais_vessel_statics` que cuentan (buques tanque).
    pub categories: Vec<String>,
    pub min_gap_hours: u32,
    /// Días hacia atrás donde se buscan huecos (por la última posición vista).
    pub lookback_days: u32,
    /// Parte mínima de las horas del hueco con la fuente viendo la caja.
    pub min_coverage: Decimal,
    /// Como mucho tantos huecos en la respuesta (los más recientes).
    pub max_gaps: usize,
    /// Minutos que el gateway guarda la respuesta.
    pub cache_minutes: u32,
    #[serde(rename = "box")]
    pub boxes: Vec<StsBox>,
}

impl DarkFleetConfig {
    pub fn from_toml(text: &str) -> Result<Self, ConfigError> {
        let c: Self = section(text, "dark_fleet")?;
        let bad = |m: &str| Err(ConfigError(format!("[dark_fleet] {m}")));
        if c.categories.is_empty() || c.boxes.is_empty() {
            return bad("categories y box no pueden estar vacíos");
        }
        if c.min_gap_hours == 0 || c.lookback_days == 0 || c.lookback_days > 90 {
            return bad("min_gap_hours ≥ 1 y lookback_days en 1..=90");
        }
        if c.min_coverage < Decimal::ZERO || c.min_coverage > Decimal::ONE || c.max_gaps == 0 {
            return bad("min_coverage en [0, 1] y max_gaps ≥ 1");
        }
        for b in &c.boxes {
            let [s, w, n, e] = b.bounds;
            if !(-90.0..=90.0).contains(&s) || !(-90.0..=90.0).contains(&n) || s >= n {
                return bad("cada caja: -90 ≤ sur < norte ≤ 90");
            }
            if !(-180.0..=180.0).contains(&w) || !(-180.0..=180.0).contains(&e) || w >= e {
                return bad("cada caja: -180 ≤ oeste < este ≤ 180");
            }
        }
        let mut ids: Vec<&str> = c.boxes.iter().map(|b| b.id.as_str()).collect();
        ids.sort_unstable();
        ids.dedup();
        if ids.len() != c.boxes.len() {
            return bad("ids de caja repetidos");
        }
        Ok(c)
    }
}

/// Una posición guardada de un buque.
#[derive(Debug, Clone, PartialEq)]
pub struct Fix {
    pub mmsi: String,
    pub lat: f64,
    pub lon: f64,
    pub at: DateTime<Utc>,
}

/// Un hueco encontrado.
#[derive(Debug, Clone, PartialEq)]
pub struct Gap {
    pub mmsi: String,
    pub box_id: String,
    pub last_seen: Fix,
    pub reappeared: Fix,
    /// Horas del hueco, con un decimal.
    pub hours: Decimal,
    /// Distancia aproximada entre las dos posiciones, en km (equirrectangular), con un decimal.
    pub moved_km: Decimal,
    pub reappeared_inside: bool,
    /// Parte de las horas enteras del hueco con la fuente viendo la caja.
    pub coverage: Decimal,
}

fn dec(x: f64) -> Decimal {
    Decimal::try_from(x).unwrap_or_default()
}

/// Distancia aproximada en km (equirrectangular; sobra para decir «se movió X km»).
pub fn distance_km(a: &Fix, b: &Fix) -> Decimal {
    let rad = Decimal::PI / Decimal::from(180);
    let mid = (dec(a.lat) + dec(b.lat)) / Decimal::TWO * rad;
    let dx = (dec(b.lon) - dec(a.lon)) * rad * mid.cos();
    let dy = (dec(b.lat) - dec(a.lat)) * rad;
    let d = (dx * dx + dy * dy).sqrt().unwrap_or_default();
    (Decimal::from(6371) * d).round_dp(1)
}

/// Parte de las horas enteras entre `a` y `b` con algún dato en `hours` (inicios de hora).
pub fn coverage(a: DateTime<Utc>, b: DateTime<Utc>, hours: &BTreeSet<DateTime<Utc>>) -> Decimal {
    let Ok(start) = a.duration_trunc(Duration::hours(1)) else {
        return Decimal::ZERO;
    };
    let mut h = start + Duration::hours(1);
    let (mut total, mut seen) = (0_u32, 0_u32);
    while h + Duration::hours(1) <= b {
        total += 1;
        if hours.contains(&h) {
            seen += 1;
        }
        h += Duration::hours(1);
    }
    if total == 0 {
        return Decimal::ZERO;
    }
    Decimal::from(seen) / Decimal::from(total)
}

/// Los huecos de `fixes` (de cualquier orden) hasta `now`. `hours` da, por caja, las horas con
/// alguna posición de cualquier buque. Orden: del más reciente al más viejo.
pub fn find_gaps(
    fixes: &[Fix],
    hours: &BTreeMap<String, BTreeSet<DateTime<Utc>>>,
    now: DateTime<Utc>,
    cfg: &DarkFleetConfig,
) -> Vec<Gap> {
    let empty = BTreeSet::new();
    let since = now - Duration::days(i64::from(cfg.lookback_days));
    let min_gap = Duration::hours(i64::from(cfg.min_gap_hours));
    let mut by_ship: BTreeMap<&str, Vec<&Fix>> = BTreeMap::new();
    for f in fixes.iter().filter(|f| f.at <= now) {
        by_ship.entry(f.mmsi.as_str()).or_default().push(f);
    }
    let mut gaps = Vec::new();
    for list in by_ship.values_mut() {
        list.sort_by_key(|f| f.at);
        for w in list.windows(2) {
            let (a, b) = (w[0], w[1]);
            if a.at < since || b.at - a.at < min_gap {
                continue;
            }
            let Some(bx) = cfg.boxes.iter().find(|x| x.contains(a.lat, a.lon)) else {
                continue;
            };
            let cov = coverage(a.at, b.at, hours.get(&bx.id).unwrap_or(&empty));
            if cov < cfg.min_coverage {
                continue;
            }
            let minutes = Decimal::from((b.at - a.at).num_minutes());
            gaps.push(Gap {
                mmsi: a.mmsi.clone(),
                box_id: bx.id.clone(),
                last_seen: a.clone(),
                reappeared: b.clone(),
                hours: (minutes / Decimal::from(60)).round_dp(1),
                moved_km: distance_km(a, b),
                reappeared_inside: bx.contains(b.lat, b.lon),
                coverage: cov.round_dp(2),
            });
        }
    }
    gaps.sort_by(|x, y| {
        y.reappeared
            .at
            .cmp(&x.reappeared.at)
            .then(x.mmsi.cmp(&y.mmsi))
    });
    gaps.truncate(cfg.max_gaps);
    gaps
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::TimeZone;
    use rust_decimal::dec;

    const ANALYTICS: &str = include_str!("../../../../config/analytics.toml");

    fn cfg() -> DarkFleetConfig {
        DarkFleetConfig::from_toml(ANALYTICS).unwrap()
    }

    fn t(h: i64) -> DateTime<Utc> {
        Utc.with_ymd_and_hms(2026, 12, 1, 0, 0, 0).unwrap() + Duration::hours(h)
    }

    /// Un punto dentro de la primera caja de config (Fujairah / Khor Fakkan).
    fn inside() -> (f64, f64) {
        (25.25, 56.55)
    }

    fn fix(mmsi: &str, (lat, lon): (f64, f64), h: i64) -> Fix {
        Fix {
            mmsi: mmsi.into(),
            lat,
            lon,
            at: t(h),
        }
    }

    /// La fuente vio la caja todas las horas de 0 a 200.
    fn all_hours() -> BTreeMap<String, BTreeSet<DateTime<Utc>>> {
        let id = cfg().boxes[0].id.clone();
        BTreeMap::from([(id, (0..200).map(t).collect())])
    }

    #[test]
    fn config_is_valid() {
        let c = cfg();
        assert!(c.categories.iter().any(|x| x == "tanker_crude"));
        assert!(c.min_gap_hours >= 1);
        let broken = ANALYTICS.replace("min_coverage = \"0.5\"", "min_coverage = \"2\"");
        assert_ne!(broken, ANALYTICS);
        assert!(DarkFleetConfig::from_toml(&broken).is_err());
    }

    #[test]
    fn a_long_silence_inside_a_box_that_ends_is_a_gap() {
        let c = cfg();
        let g = i64::from(c.min_gap_hours);
        // 0,3° más al norte: unos 33 km, todavía en la caja.
        let far = (25.55, 56.55);
        let fixes = vec![
            fix("1", inside(), 10),
            fix("1", far, 10 + g + 2),
            // Otro buque con posiciones seguidas: nada.
            fix("2", inside(), 10),
            fix("2", inside(), 11),
        ];
        let gaps = find_gaps(&fixes, &all_hours(), t(100), &c);
        assert_eq!(gaps.len(), 1);
        let x = &gaps[0];
        assert_eq!(x.mmsi, "1");
        assert_eq!(x.box_id, c.boxes[0].id);
        assert_eq!(x.hours, Decimal::from(g + 2));
        assert!(
            x.moved_km > dec!(30) && x.moved_km < dec!(36),
            "{}",
            x.moved_km
        );
        assert_eq!(x.coverage, Decimal::ONE);
    }

    #[test]
    fn short_silences_ongoing_silences_and_outside_boxes_do_not_count() {
        let c = cfg();
        let g = i64::from(c.min_gap_hours);
        let fixes = vec![
            fix("1", inside(), 10),
            fix("1", inside(), 10 + g - 1),
            // En curso: no reapareció.
            fix("2", inside(), 10),
            // Fuera de toda caja.
            fix("3", (-60.0, -150.0), 10),
            fix("3", (-60.0, -150.0), 10 + g + 5),
        ];
        assert!(find_gaps(&fixes, &all_hours(), t(100), &c).is_empty());
    }

    #[test]
    fn a_feed_outage_is_not_a_vessel_gap() {
        let c = cfg();
        let g = i64::from(c.min_gap_hours);
        let fixes = vec![fix("1", inside(), 10), fix("1", inside(), 10 + g + 2)];
        let none = BTreeMap::new();
        assert!(find_gaps(&fixes, &none, t(100), &c).is_empty());
    }

    #[test]
    fn nothing_after_now_is_used_and_closed_gaps_do_not_change() {
        let c = cfg();
        let g = i64::from(c.min_gap_hours);
        let mut fixes = vec![fix("1", inside(), 10), fix("1", inside(), 10 + g + 2)];
        let now = t(10 + g + 3);
        let before = find_gaps(&fixes, &all_hours(), now, &c);
        assert_eq!(before.len(), 1);
        // Antes de reaparecer, a esa hora no había hueco.
        assert!(find_gaps(&fixes, &all_hours(), t(10 + g + 1), &c).is_empty());
        // Posiciones que llegan después no cambian lo calculado a `now`.
        fixes.push(fix("1", inside(), 10 + 3 * g));
        assert_eq!(find_gaps(&fixes, &all_hours(), now, &c), before);
    }

    #[test]
    fn coverage_counts_whole_hours() {
        let hours: BTreeSet<_> = [t(2), t(3)].into();
        // Horas enteras entre 0:30 y 4:30: 1, 2, 3 → 2 de 3.
        let a = t(0) + Duration::minutes(30);
        let b = t(4) + Duration::minutes(30);
        assert_eq!(coverage(a, b, &hours).round_dp(3), dec!(0.667));
    }
}
