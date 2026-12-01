//! Puertos (`config/ports.toml`) y carriles marítimos (`config/sea_lanes.toml`) para el globo AIS
//! (#1033): reconocer el destino declarado, inferir el último puerto de un trayecto y estimar la
//! ruta hasta el destino. Funciones puras. La ruta es una **estimación**: se dice así en el
//! contrato y en la UI. No es una señal. Desde #1077 cada arista del grafo hecho a mano tiene su
//! trazado **por agua** (`sea_route`), calculado y validado al arrancar: ninguna ruta cruza tierra.
#![allow(
    clippy::float_arithmetic,
    reason = "geometría de navegación (km, millas, grados), no dinero"
)]

use std::collections::{BTreeMap, BinaryHeap, HashMap};

use serde::Deserialize;

use crate::sea_route::LandMask;

/// Máscara de tierra (Natural Earth 1:10m, `tools/land_mask.py`).
const LAND_MASK: &[u8] = include_bytes!("../../../../config/geo/land_mask.bin");

const EARTH_KM: f64 = 6371.0;
pub const KM_PER_NM: f64 = 1.852;

/// Distancia de gran círculo (haversine), en km.
pub fn distance_km(a: (f64, f64), b: (f64, f64)) -> f64 {
    let (p1, p2) = (a.0.to_radians(), b.0.to_radians());
    let dp = p2 - p1;
    let dl = (b.1 - a.1).to_radians();
    let h = (dp / 2.0).sin().powi(2) + p1.cos() * p2.cos() * (dl / 2.0).sin().powi(2);
    2.0 * EARTH_KM * h.sqrt().min(1.0).asin()
}

#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Port {
    pub id: String,
    pub name: String,
    pub locode: String,
    pub aliases: Vec<String>,
    pub lat: f64,
    pub lon: f64,
    pub kinds: Vec<String>,
    pub node: String,
    pub radius_km: f64,
    pub approx: bool,
    pub source: String,
}

/// El grafo de carriles y los puertos, validados al arrancar.
#[derive(Debug, Clone, PartialEq)]
pub struct Geo {
    pub ports: Vec<Port>,
    pub nodes: BTreeMap<String, (f64, f64)>,
    adj: HashMap<String, Vec<(String, f64)>>,
    /// Trazado por agua de cada arista, guardado como (a, b) con a < b.
    edges: HashMap<(String, String), Vec<(f64, f64)>>,
    /// Trazado por agua del nodo de cada puerto al puerto.
    port_legs: HashMap<String, Vec<(f64, f64)>>,
    mask: LandMask,
}

/// Hasta esta distancia al destino también se prueba el camino directo por agua.
const DIRECT_KM: f64 = 800.0;

const KINDS: [&str; 6] = ["crude", "product", "lng", "lpg", "container", "bulk"];

impl Geo {
    pub fn from_toml(ports: &str, lanes: &str) -> Result<Self, String> {
        #[derive(Deserialize)]
        #[serde(deny_unknown_fields)]
        struct RawPorts {
            port: Vec<Port>,
        }
        #[derive(Deserialize)]
        #[serde(deny_unknown_fields)]
        struct RawLanes {
            nodes: BTreeMap<String, [f64; 2]>,
            graph: RawGraph,
            #[serde(default)]
            canal: Vec<RawCanal>,
        }
        #[derive(Deserialize)]
        #[serde(deny_unknown_fields)]
        struct RawCanal {
            id: String,
            points: Vec<[f64; 2]>,
        }
        #[derive(Deserialize)]
        #[serde(deny_unknown_fields)]
        struct RawGraph {
            edges: Vec<[String; 2]>,
        }
        let ports = toml::from_str::<RawPorts>(ports)
            .map_err(|e| format!("config/ports.toml: {e}"))?
            .port;
        let raw =
            toml::from_str::<RawLanes>(lanes).map_err(|e| format!("config/sea_lanes.toml: {e}"))?;
        let ok =
            |lat: f64, lon: f64| (-90.0..=90.0).contains(&lat) && (-180.0..=180.0).contains(&lon);
        let mut nodes = BTreeMap::new();
        for (id, [lat, lon]) in raw.nodes {
            if !ok(lat, lon) {
                return Err(format!("sea_lanes: {id} fuera de rango"));
            }
            nodes.insert(id, (lat, lon));
        }
        let mut mask = LandMask::from_bytes(LAND_MASK)?;
        for c in &raw.canal {
            if c.points.len() < 2 || c.points.iter().any(|[la, lo]| !ok(*la, *lo)) {
                return Err(format!("sea_lanes: canal {} inválido", c.id));
            }
            let pts: Vec<(f64, f64)> = c.points.iter().map(|[a, b]| (*a, *b)).collect();
            mask.carve(&pts);
        }
        for (id, p) in &nodes {
            if mask.is_land(*p) {
                return Err(format!("sea_lanes: el nodo {id} cae en tierra"));
            }
        }
        let mut adj: HashMap<String, Vec<(String, f64)>> = HashMap::new();
        let mut edges = HashMap::new();
        for [a, b] in raw.graph.edges {
            let (Some(pa), Some(pb)) = (nodes.get(&a), nodes.get(&b)) else {
                return Err(format!("sea_lanes: arista con nodo desconocido {a}–{b}"));
            };
            let (a, b, pa, pb) = if a <= b {
                (a, b, pa, pb)
            } else {
                (b, a, pb, pa)
            };
            let path = mask
                .route(*pa, *pb)
                .ok_or_else(|| format!("sea_lanes: {a}–{b} sin camino por agua"))?;
            let d = length_nm(&path) * KM_PER_NM;
            adj.entry(a.clone()).or_default().push((b.clone(), d));
            adj.entry(b.clone()).or_default().push((a.clone(), d));
            edges.insert((a, b), path);
        }
        let mut seen = std::collections::HashSet::new();
        for p in &ports {
            if !seen.insert(p.id.clone()) {
                return Err(format!("ports: id repetido {}", p.id));
            }
            if !ok(p.lat, p.lon) || !nodes.contains_key(&p.node) {
                return Err(format!(
                    "ports: {} fuera de rango o con nodo desconocido",
                    p.id
                ));
            }
            if p.locode.len() != 5 || !p.locode.chars().all(|c| c.is_ascii_uppercase()) {
                return Err(format!("ports: {} locode inválido", p.id));
            }
            if !(1.0..=200.0).contains(&p.radius_km) || p.kinds.is_empty() {
                return Err(format!("ports: {} radio o tipos inválidos", p.id));
            }
            if p.kinds.iter().any(|k| !KINDS.contains(&k.as_str())) {
                return Err(format!("ports: {} tipo desconocido", p.id));
            }
        }
        let mut port_legs = HashMap::new();
        for p in &ports {
            let leg = mask
                .route(nodes[&p.node], (p.lat, p.lon))
                .ok_or_else(|| format!("ports: {} sin camino por agua a {}", p.id, p.node))?;
            port_legs.insert(p.id.clone(), leg);
        }
        Ok(Self {
            ports,
            nodes,
            adj,
            edges,
            port_legs,
            mask,
        })
    }

    /// La máscara de tierra con los canales abiertos (para validar rutas).
    pub fn mask(&self) -> &LandMask {
        &self.mask
    }

    /// Trazado por agua de la arista `a`–`b`, en el sentido pedido.
    fn edge_path(&self, a: &str, b: &str) -> Option<Vec<(f64, f64)>> {
        if a <= b {
            self.edges.get(&(a.to_owned(), b.to_owned())).cloned()
        } else {
            let mut p = self.edges.get(&(b.to_owned(), a.to_owned()))?.clone();
            p.reverse();
            Some(p)
        }
    }

    /// El puerto que nombra el destino declarado, y cómo se reconoció (`locode` o `nombre`).
    /// Si el destino tiene varios tramos ("SG SIN>CN SHA"), vale el último.
    pub fn match_destination(&self, declared: &str) -> Option<(&Port, &'static str)> {
        let last = declared
            .rsplit(['>', '/'])
            .find(|s| !s.trim().is_empty())
            .unwrap_or(declared);
        let words: String = last
            .to_ascii_uppercase()
            .chars()
            .map(|c| if c.is_ascii_alphanumeric() { c } else { ' ' })
            .collect();
        let words = words.split_whitespace().collect::<Vec<_>>().join(" ");
        if words.is_empty() {
            return None;
        }
        let compact = words.replace(' ', "");
        if let Some(p) = self.ports.iter().find(|p| compact == p.locode) {
            return Some((p, "locode"));
        }
        let padded = format!(" {words} ");
        self.ports
            .iter()
            .flat_map(|p| p.aliases.iter().map(move |a| (p, a)))
            .filter(|(_, a)| padded.contains(&format!(" {a} ")))
            .max_by_key(|(_, a)| a.len())
            .map(|(p, _)| (p, "nombre"))
    }

    /// El último puerto donde el trayecto estuvo quieto (sog ≤ `max_sog`) dentro de su radio:
    /// (puerto, hora del último punto ahí). Es una inferencia, no un dato del AIS.
    pub fn infer_origin<'a>(
        &'a self,
        track: &[(f64, f64, Option<f32>)],
        max_sog: f32,
    ) -> Option<(&'a Port, usize)> {
        track
            .iter()
            .enumerate()
            .rev()
            .find_map(|(i, &(lat, lon, sog))| {
                if sog.is_none_or(|s| s > max_sog) {
                    return None;
                }
                self.ports
                    .iter()
                    .find(|p| distance_km((lat, lon), (p.lat, p.lon)) <= p.radius_km)
                    .map(|p| (p, i))
            })
    }

    /// Los `k` nodos más cercanos (en línea recta).
    fn nearest_nodes(&self, at: (f64, f64), k: usize) -> Vec<&str> {
        let mut all: Vec<(&str, f64)> = self
            .nodes
            .iter()
            .map(|(id, p)| (id.as_str(), distance_km(at, *p)))
            .collect();
        all.sort_by(|a, b| a.1.total_cmp(&b.1));
        all.into_iter().take(k).map(|(id, _)| id).collect()
    }

    fn shortest(&self, from: &str, to: &str) -> Option<(f64, Vec<String>)> {
        #[derive(PartialEq)]
        struct Item(f64, String);
        impl Eq for Item {}
        impl PartialOrd for Item {
            fn partial_cmp(&self, o: &Self) -> Option<std::cmp::Ordering> {
                Some(self.cmp(o))
            }
        }
        impl Ord for Item {
            fn cmp(&self, o: &Self) -> std::cmp::Ordering {
                o.0.total_cmp(&self.0).then_with(|| o.1.cmp(&self.1))
            }
        }
        let mut dist: HashMap<String, f64> = HashMap::from([(from.to_owned(), 0.0)]);
        let mut prev: HashMap<String, String> = HashMap::new();
        let mut heap = BinaryHeap::from([Item(0.0, from.to_owned())]);
        while let Some(Item(d, n)) = heap.pop() {
            if n == to {
                let mut path = vec![n];
                while let Some(p) = prev.get(path.last()?) {
                    path.push(p.clone());
                }
                path.reverse();
                return Some((d, path));
            }
            if d > dist.get(&n).copied().unwrap_or(f64::INFINITY) {
                continue;
            }
            for (m, w) in self.adj.get(&n).into_iter().flatten() {
                let nd = d + w;
                if nd < dist.get(m).copied().unwrap_or(f64::INFINITY) {
                    dist.insert(m.clone(), nd);
                    prev.insert(m.clone(), n.clone());
                    heap.push(Item(nd, m.clone()));
                }
            }
        }
        None
    }

    /// Ruta estimada por agua desde `at` hasta el puerto: posición → uno de los nodos cercanos
    /// (el que deja el camino total más corto) → camino más corto por las aristas → nodo del
    /// puerto → puerto. Cada tramo va por agua. Puntos [lat, lon]; None sin camino.
    pub fn estimate_route(&self, at: (f64, f64), port: &Port) -> Option<Vec<(f64, f64)>> {
        let dest = (port.lat, port.lon);
        let near = self.nearest_nodes(at, 4);
        let first = *near.first()?;
        if distance_km(at, dest) <= distance_km(at, self.nodes[first])
            && let Some(direct) = self.mask.route(at, dest)
        {
            return Some(direct);
        }
        let tail = self.port_legs.get(&port.id)?;
        let tail_km = length_nm(tail) * KM_PER_NM;
        // (largo total km, tramo hasta el nodo, nodos)
        type Cand = (f64, Vec<(f64, f64)>, Vec<String>);
        let mut best: Option<Cand> = None;
        // Cerca del destino, también el camino directo por agua (sin pasar por los carriles).
        if distance_km(at, dest) < DIRECT_KM
            && let Some(direct) = self.mask.route(at, dest)
        {
            best = Some((length_nm(&direct) * KM_PER_NM, direct, Vec::new()));
        }
        for node in near {
            let Some(leg) = self.mask.route(at, self.nodes[node]) else {
                continue;
            };
            let Some((d, path)) = self.shortest(node, &port.node) else {
                continue;
            };
            let total = length_nm(&leg) * KM_PER_NM + d + tail_km;
            if best.as_ref().is_none_or(|b| total < b.0) {
                best = Some((total, leg, path));
            }
        }
        let (_, mut pts, path) = best?;
        if !path.is_empty() {
            for w in path.windows(2) {
                pts.extend(self.edge_path(&w[0], &w[1])?.into_iter().skip(1));
            }
            pts.extend(tail.iter().skip(1));
        }
        pts.dedup();
        // Sin zigzag en las uniones (nodo de paso, nodo del puerto): se tensa donde hay agua.
        let pts = self.mask.pull(&pts);
        Some(pts)
    }
}

/// Largo de una polilínea por gran círculo, en millas náuticas.
pub fn length_nm(pts: &[(f64, f64)]) -> f64 {
    pts.windows(2).map(|w| distance_km(w[0], w[1])).sum::<f64>() / KM_PER_NM
}

#[cfg(test)]
mod tests {
    use super::*;

    const PORTS: &str = include_str!("../../../../config/ports.toml");
    const LANES: &str = include_str!("../../../../config/sea_lanes.toml");

    fn geo() -> Geo {
        Geo::from_toml(PORTS, LANES).unwrap()
    }

    #[test]
    fn config_is_valid_and_every_port_reaches_rotterdam() {
        let g = geo();
        assert!(g.ports.len() >= 20);
        let rtm = g.ports.iter().find(|p| p.id == "rotterdam").unwrap();
        for p in g
            .ports
            .iter()
            .filter(|p| p.id != "balboa" && p.id != "houston")
        {
            assert!(
                g.shortest(&p.node, &rtm.node).is_some(),
                "{} no llega a Róterdam por los carriles",
                p.id
            );
        }
        assert!(g.shortest("us_gulf_tx", "panama_pac").is_some());
    }

    #[test]
    fn destination_by_locode_alias_and_last_leg() {
        let g = geo();
        let (p, how) = g.match_destination("SG SIN").unwrap();
        assert_eq!((p.id.as_str(), how), ("singapore", "locode"));
        let (p, how) = g.match_destination("SGSIN>CNSHA").unwrap();
        assert_eq!((p.id.as_str(), how), ("shanghai", "locode"));
        let (p, how) = g.match_destination("fujairah anch.").unwrap();
        assert_eq!((p.id.as_str(), how), ("fujairah", "nombre"));
        assert!(g.match_destination("FOR ORDERS").is_none());
        assert!(g.match_destination("  ").is_none());
    }

    #[test]
    fn origin_is_the_last_stop_inside_a_port_radius() {
        let g = geo();
        let track = [
            (26.70, 50.10, Some(0.2)), // quieto en Ras Tanura
            (26.90, 51.00, Some(12.0)),
            (25.20, 56.36, Some(9.0)), // pasa por Fujairah sin parar
        ];
        let (p, i) = g.infer_origin(&track, 1.0).unwrap();
        assert_eq!((p.id.as_str(), i), ("ras_tanura", 0));
        assert!(g.infer_origin(&track[1..], 1.0).is_none());
        assert!(g.infer_origin(&[(26.7, 50.1, None)], 1.0).is_none());
    }

    #[test]
    fn route_from_the_gulf_of_oman_to_rotterdam_goes_through_suez() {
        let g = geo();
        let rtm = g.ports.iter().find(|p| p.id == "rotterdam").unwrap();
        let pts = g.estimate_route((24.5, 58.8), rtm).unwrap();
        assert_eq!(pts[0], (24.5, 58.8));
        assert_eq!(*pts.last().unwrap(), (rtm.lat, rtm.lon));
        assert!(
            pts.iter()
                .any(|p| (29.8..31.4).contains(&p.0) && (32.2..32.7).contains(&p.1))
        );
        let nm = length_nm(&pts);
        assert!((5500.0..8000.0).contains(&nm), "{nm} mn");
    }

    /// Ningún tramo cruza tierra; solo las puntas que caen en tierra (muelle, río) se unen con un
    /// tramo corto a la celda de agua más cercana.
    fn assert_on_water(g: &Geo, pts: &[(f64, f64)]) {
        let m = g.mask();
        let n = pts.len();
        for (i, w) in pts.windows(2).enumerate() {
            let connector = (i == 0 && m.is_land(w[0])) || (i == n - 2 && m.is_land(w[1]));
            if connector {
                assert!(distance_km(w[0], w[1]) < 45.0, "conector largo {w:?}");
            } else {
                assert!(
                    m.segment_on_water(w[0], w[1]),
                    "{:?} → {:?} cruza tierra",
                    w[0],
                    w[1]
                );
            }
        }
    }

    #[test]
    fn sample_routes_never_cross_land() {
        let g = geo();
        let port = |id: &str| g.ports.iter().find(|p| p.id == id).unwrap();
        let ras = port("ras_tanura");
        let sin = port("singapore");
        for (from, to, via) in [
            ((26.5, 56.4), port("fujairah"), None),
            (
                (ras.lat, ras.lon),
                port("rotterdam"),
                Some(("Suez", (29.8, 31.4), (32.2, 32.7))),
            ),
            (
                (sin.lat, sin.lon),
                port("rotterdam"),
                Some(("Malaca", (1.0, 7.0), (95.0, 101.5))),
            ),
            ((25.6, 57.0), port("jebel_ali"), None),
        ] {
            let pts = g.estimate_route(from, to).unwrap();
            assert_eq!(pts[0], from);
            assert_eq!(*pts.last().unwrap(), (to.lat, to.lon));
            assert_on_water(&g, &pts);
            if let Some((v, (la0, la1), (lo0, lo1))) = via {
                assert!(
                    pts.iter()
                        .any(|p| (la0..la1).contains(&p.0) && (lo0..lo1).contains(&p.1)),
                    "{} no pasa por {v}: {pts:?}",
                    to.id
                );
                assert!(pts.iter().all(|p| p.0 > -10.0), "no va por el Cabo");
            }
        }
    }

    #[test]
    fn every_lane_and_port_leg_is_on_water() {
        let g = geo();
        for path in g.edges.values() {
            assert_on_water(&g, path);
        }
        for leg in g.port_legs.values() {
            assert_on_water(&g, leg);
        }
    }

    #[test]
    fn a_ship_next_to_its_port_goes_straight() {
        let g = geo();
        let sin = g.ports.iter().find(|p| p.id == "singapore").unwrap();
        let pts = g.estimate_route((1.26, 103.86), sin).unwrap();
        assert!(pts.len() <= 4, "{pts:?}");
        assert!(length_nm(&pts) < 10.0);
        assert_on_water(&g, &pts);
    }

    #[test]
    fn bad_config_is_rejected() {
        assert!(
            Geo::from_toml(
                PORTS,
                "[nodes]\na = [0.0, 0.0]\n[graph]\nedges = [[\"a\", \"b\"]]\n"
            )
            .is_err()
        );
        assert!(Geo::from_toml(&PORTS.replace("\"SARTA\"", "\"sarta\""), LANES).is_err());
        assert!(
            Geo::from_toml(
                &PORTS.replace("node = \"pg_mid\"", "node = \"nowhere\""),
                LANES
            )
            .is_err()
        );
    }
}
