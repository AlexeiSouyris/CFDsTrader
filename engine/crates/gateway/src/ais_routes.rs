//! Puertos (`config/ports.toml`) y carriles marítimos (`config/sea_lanes.toml`) para el globo AIS
//! (#1033): reconocer el destino declarado, inferir el último puerto de un trayecto y estimar la
//! ruta hasta el destino. Funciones puras. La ruta es una **estimación** sobre un grafo hecho a
//! mano: se dice así en el contrato y en la UI. No es una señal.
#![allow(
    clippy::float_arithmetic,
    reason = "geometría de navegación (km, millas, grados), no dinero"
)]

use std::collections::{BTreeMap, BinaryHeap, HashMap};

use serde::Deserialize;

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
}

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
        let mut adj: HashMap<String, Vec<(String, f64)>> = HashMap::new();
        for [a, b] in raw.graph.edges {
            let (Some(pa), Some(pb)) = (nodes.get(&a), nodes.get(&b)) else {
                return Err(format!("sea_lanes: arista con nodo desconocido {a}–{b}"));
            };
            let d = distance_km(*pa, *pb);
            adj.entry(a.clone()).or_default().push((b.clone(), d));
            adj.entry(b).or_default().push((a, d));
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
        Ok(Self { ports, nodes, adj })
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

    fn nearest_node(&self, at: (f64, f64)) -> Option<&str> {
        self.nodes
            .iter()
            .map(|(id, p)| (id.as_str(), distance_km(at, *p)))
            .min_by(|a, b| a.1.total_cmp(&b.1))
            .map(|(id, _)| id)
    }

    fn shortest(&self, from: &str, to: &str) -> Option<Vec<String>> {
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
                return Some(path);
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

    /// Ruta estimada desde `at` hasta el puerto: posición → nodo más cercano → camino más corto
    /// por los carriles → nodo del puerto → puerto. Puntos [lat, lon]; None sin camino.
    pub fn estimate_route(&self, at: (f64, f64), port: &Port) -> Option<Vec<(f64, f64)>> {
        let dest = (port.lat, port.lon);
        let start = self.nearest_node(at)?;
        if distance_km(at, dest) <= distance_km(at, self.nodes[start]) {
            return Some(vec![at, dest]);
        }
        let mut path = self.shortest(start, &port.node)?;
        // Si el segundo nodo queda más cerca del buque que el primero, el primero es para atrás.
        if path.len() >= 2
            && distance_km(at, self.nodes[&path[1]])
                < distance_km(self.nodes[&path[0]], self.nodes[&path[1]])
        {
            path.remove(0);
        }
        let mut pts = vec![at];
        pts.extend(path.iter().map(|n| self.nodes[n]));
        pts.push(dest);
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
        assert!(pts.contains(&g.nodes["suez"]));
        let nm = length_nm(&pts);
        assert!((5500.0..8000.0).contains(&nm), "{nm} mn");
    }

    #[test]
    fn a_ship_next_to_its_port_goes_straight() {
        let g = geo();
        let sin = g.ports.iter().find(|p| p.id == "singapore").unwrap();
        let pts = g.estimate_route((1.26, 103.86), sin).unwrap();
        assert_eq!(pts.len(), 2);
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
