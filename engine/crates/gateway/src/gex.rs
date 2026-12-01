//! Niveles de GEX del SPX para el panel GEX y las líneas de US500/ES (#1086), **solo lectura**:
//!
//! | Ruta | Contrato |
//! |---|---|
//! | `GET /api/v1/gex` | `gateway_gex.v1` |
//!
//! Lee la foto más nueva de `gex_snapshots` (la escribe Python, `cfds_intel.gex snapshot`, #1085,
//! ADR 0026, opción B: archivo manual) con `retrieved_at` en los últimas `[gex] max_age_hours`, hasta la hora
//! del pedido: un nivel vale solo desde que se leyó la cadena (§5b). Suma la base estimada a cada
//! nivel (la UI no calcula nada). Es una estimación, no una señal.

use std::future::Future;

use cfds_storage::{GexRow, PgStore};
use chrono::{DateTime, TimeDelta, Utc};
use rust_decimal::Decimal;
use serde::{Deserialize, Serialize};

use crate::{Reply, json, text, utc_secs};

const GEX: &str = "/api/v1/gex";
const ASSUMPTION: &str = "Estimación. Supone que los dealers están comprados en calls y vendidos \
en puts; el interés abierto no dice quién está de cada lado, así que el signo puede estar al \
revés. Datos diferidos de una sola foto antes de la apertura. Los niveles en US500/ES usan una \
base medida al cierre anterior, que cambia durante el día. No es una señal.";

/// `[gex]` de `config/gateway.toml`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GexConfig {
    pub underlying: String,
    pub max_age_hours: u32,
    /// Qué gráfico (instrumento y fuente de velas) usa cada base de la foto.
    pub targets: Vec<GexTarget>,
}

/// `[[gex.targets]]`: la base `label` de la foto va en el gráfico de `instrument_id` con velas
/// de `source` (`ig` o `futures`, las fuentes de `config/candle_sources.toml`).
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct GexTarget {
    pub label: String,
    pub instrument_id: String,
    pub source: String,
}

impl GexConfig {
    pub fn from_toml(gateway: &str) -> Result<Self, String> {
        #[derive(Deserialize)]
        struct Raw {
            gex: RawSection,
        }
        #[derive(Deserialize)]
        #[serde(deny_unknown_fields)]
        struct RawSection {
            underlying: String,
            max_age_hours: u32,
            targets: Vec<GexTarget>,
        }
        let raw = toml::from_str::<Raw>(gateway)
            .map_err(|e| e.to_string())?
            .gex;
        if !(1..=24 * 14).contains(&raw.max_age_hours) {
            return Err("gex.max_age_hours tiene que estar entre 1 y 336".into());
        }
        if raw.underlying.is_empty() {
            return Err("gex.underlying vacío".into());
        }
        if raw
            .targets
            .iter()
            .any(|t| !matches!(t.source.as_str(), "ig" | "futures") || t.label.is_empty())
        {
            return Err("gex.targets: source tiene que ser \"ig\" o \"futures\"".into());
        }
        Ok(Self {
            underlying: raw.underlying,
            max_age_hours: raw.max_age_hours,
            targets: raw.targets,
        })
    }
}

/// De dónde sale la foto. En producción, PostgreSQL.
pub trait GexSource: Sync {
    fn latest(
        &self,
        underlying: &str,
        since: DateTime<Utc>,
        until: DateTime<Utc>,
    ) -> impl Future<Output = Result<Option<GexRow>, String>> + Send;
}

impl GexSource for PgStore {
    async fn latest(
        &self,
        underlying: &str,
        since: DateTime<Utc>,
        until: DateTime<Utc>,
    ) -> Result<Option<GexRow>, String> {
        self.gex_latest(underlying, since, until)
            .await
            .map_err(|e| e.to_string())
    }
}

/// `true` si la ruta es de este módulo.
pub fn is_gex_route(path: &str) -> bool {
    path == GEX
}

#[derive(Debug, Serialize, Deserialize)]
struct StrikeOut {
    strike: String,
    call_gex: String,
    put_gex: String,
    net_gex: String,
}

#[derive(Debug, Deserialize)]
struct BasisIn {
    target: String,
    basis: Decimal,
    candle_end: String,
}

#[derive(Debug, Serialize)]
struct Snapshot {
    source: String,
    underlying: String,
    retrieved_at: String,
    spot: String,
    spot_at: String,
    contracts_used: i32,
    gamma_source: String,
    total_gex: String,
    regime: String,
    zero_gamma: Option<String>,
    call_wall: Option<String>,
    put_wall: Option<String>,
    strikes: Vec<StrikeOut>,
    top_levels: Vec<String>,
}

#[derive(Debug, Serialize)]
struct Mapped {
    target: String,
    instrument_id: String,
    candle_source: String,
    basis: String,
    candle_end: String,
    zero_gamma: Option<String>,
    call_wall: Option<String>,
    put_wall: Option<String>,
    top_levels: Vec<String>,
}

#[derive(Debug, Serialize)]
struct Body {
    as_of: String,
    max_age_hours: u32,
    assumption: &'static str,
    snapshot: Option<Snapshot>,
    mapped: Vec<Mapped>,
}

fn dec(d: Decimal) -> String {
    d.normalize().to_string()
}

/// La foto y sus niveles llevados a cada instrumento. Error si los JSON no cumplen el contrato.
fn build(r: GexRow, targets: &[GexTarget]) -> Result<(Snapshot, Vec<Mapped>), String> {
    let strikes: Vec<StrikeOut> = serde_json::from_value(r.strikes).map_err(|e| e.to_string())?;
    let top: Vec<Decimal> = serde_json::from_value(r.top_levels).map_err(|e| e.to_string())?;
    let bases: Vec<BasisIn> = serde_json::from_value(r.basis).map_err(|e| e.to_string())?;
    let shift = |b: Decimal| move |x: Decimal| dec(x + b);
    let mapped = bases
        .into_iter()
        .filter_map(|b| {
            let t = targets.iter().find(|t| t.label == b.target)?;
            Some((b, t))
        })
        .map(|(b, t)| Mapped {
            target: b.target,
            instrument_id: t.instrument_id.clone(),
            candle_source: t.source.clone(),
            basis: dec(b.basis),
            candle_end: b.candle_end,
            zero_gamma: r.zero_gamma.map(shift(b.basis)),
            call_wall: r.call_wall.map(shift(b.basis)),
            put_wall: r.put_wall.map(shift(b.basis)),
            top_levels: top.iter().copied().map(shift(b.basis)).collect(),
        })
        .collect();
    let snap = Snapshot {
        source: r.source,
        underlying: r.underlying,
        retrieved_at: utc_secs(r.retrieved_at),
        spot: dec(r.spot),
        spot_at: utc_secs(r.spot_at),
        contracts_used: r.contracts_used,
        gamma_source: r.gamma_source,
        total_gex: dec(r.total_gex),
        regime: r.regime,
        zero_gamma: r.zero_gamma.map(dec),
        call_wall: r.call_wall.map(dec),
        put_wall: r.put_wall.map(dec),
        strikes,
        top_levels: top.into_iter().map(dec).collect(),
    };
    Ok((snap, mapped))
}

/// Atiende `/api/v1/gex`. Solo `GET`, sin parámetros.
pub async fn respond_gex<S: GexSource>(
    source: &S,
    cfg: &GexConfig,
    method: &str,
    path: &str,
    now: DateTime<Utc>,
) -> Reply {
    if !is_gex_route(path) {
        return text(404, "ruta desconocida");
    }
    if method != "GET" {
        return text(405, "solo GET: el GEX es de solo lectura");
    }
    let since = now - TimeDelta::hours(i64::from(cfg.max_age_hours));
    let row = match source.latest(&cfg.underlying, since, now).await {
        // Defensa extra: nunca una foto leída después de la hora del pedido.
        Ok(r) => r.filter(|r| r.retrieved_at > since && r.retrieved_at <= now),
        Err(e) => {
            eprintln!("gateway: gex: {e}");
            return text(500, "error interno");
        }
    };
    let (snapshot, mapped) = match row.map(|r| build(r, &cfg.targets)).transpose() {
        Ok(Some((s, m))) => (Some(s), m),
        Ok(None) => (None, Vec::new()),
        Err(e) => {
            eprintln!("gateway: gex: foto que no cumple gex_snapshot.v1: {e}");
            return text(500, "error interno");
        }
    };
    let body = Body {
        as_of: utc_secs(now),
        max_age_hours: cfg.max_age_hours,
        assumption: ASSUMPTION,
        snapshot,
        mapped,
    };
    json(&body, "gex")
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::TimeZone;
    use serde_json::json as j;

    const GATEWAY: &str = include_str!("../../../../config/gateway.toml");
    const CONTRACT: &str = include_str!("../../../../contracts/gateway_gex.v1.schema.json");

    struct Fake(Option<GexRow>, bool);

    impl GexSource for Fake {
        async fn latest(
            &self,
            _u: &str,
            _since: DateTime<Utc>,
            _until: DateTime<Utc>,
        ) -> Result<Option<GexRow>, String> {
            if self.1 {
                return Err("sin base".into());
            }
            Ok(self.0.clone())
        }
    }

    fn row(at: DateTime<Utc>) -> GexRow {
        GexRow {
            source: "cboe_delayed".into(),
            underlying: "SPX".into(),
            retrieved_at: at,
            spot: Decimal::new(6000, 0),
            spot_at: at - TimeDelta::hours(16),
            contracts_used: 12,
            gamma_source: "mixed".into(),
            total_gex: Decimal::new(-1_500_000, 0),
            regime: "negative".into(),
            zero_gamma: Some(Decimal::new(60255, 1)),
            call_wall: Some(Decimal::new(6100, 0)),
            put_wall: Some(Decimal::new(5900, 0)),
            strikes: j!([
                {"strike": "5900", "call_gex": "0", "put_gex": "-2000000", "net_gex": "-2000000"},
                {"strike": "6100", "call_gex": "500000", "put_gex": "0", "net_gex": "500000"}
            ]),
            top_levels: j!(["5900", "6100"]),
            basis: j!([{"target": "ES", "basis": "31.25", "close": "6031.25",
                        "candle_end": "2026-11-30T21:00:00Z"}]),
        }
    }

    #[test]
    fn config_reads_section() {
        let c = GexConfig::from_toml(GATEWAY).unwrap();
        assert_eq!(c.underlying, "SPX");
        assert_eq!(c.targets.len(), 2);
        let t = "\ntargets = []\n";
        assert!(
            GexConfig::from_toml(&format!(
                "[gex]\nunderlying = \"SPX\"\nmax_age_hours = 0{t}"
            ))
            .is_err()
        );
        assert!(
            GexConfig::from_toml(&format!("[gex]\nunderlying = \"\"\nmax_age_hours = 5{t}"))
                .is_err()
        );
        let bad = "[gex]\nunderlying = \"SPX\"\nmax_age_hours = 5\n[[gex.targets]]\nlabel = \"ES\"\ninstrument_id = \"US500\"\nsource = \"x\"\n";
        assert!(GexConfig::from_toml(bad).is_err());
    }

    #[tokio::test]
    async fn maps_levels_with_basis_and_matches_contract() {
        let now = Utc.with_ymd_and_hms(2026, 12, 1, 14, 0, 0).unwrap();
        let cfg = GexConfig::from_toml(GATEWAY).unwrap();
        let at = now - TimeDelta::hours(1);
        let r = respond_gex(&Fake(Some(row(at)), false), &cfg, "GET", GEX, now).await;
        assert_eq!(r.status, 200);
        let v: serde_json::Value = serde_json::from_str(&r.body).unwrap();
        let schema = jsonschema::validator_for(&serde_json::from_str(CONTRACT).unwrap()).unwrap();
        let errors: Vec<String> = schema.iter_errors(&v).map(|e| e.to_string()).collect();
        assert!(
            errors.is_empty(),
            "no valida contra gateway_gex.v1: {errors:?}"
        );
        assert_eq!(v["snapshot"]["zero_gamma"], "6025.5");
        assert_eq!(v["mapped"][0]["target"], "ES");
        assert_eq!(v["mapped"][0]["instrument_id"], "US500");
        assert_eq!(v["mapped"][0]["candle_source"], "futures");
        assert_eq!(v["mapped"][0]["zero_gamma"], "6056.75");
        assert_eq!(v["mapped"][0]["call_wall"], "6131.25");
        assert_eq!(v["mapped"][0]["put_wall"], "5931.25");
        assert_eq!(v["mapped"][0]["top_levels"], j!(["5931.25", "6131.25"]));

        // Una foto leída después de la hora del pedido no se muestra (§5b).
        let future = respond_gex(
            &Fake(Some(row(now + TimeDelta::minutes(1))), false),
            &cfg,
            "GET",
            GEX,
            now,
        )
        .await;
        let v: serde_json::Value = serde_json::from_str(&future.body).unwrap();
        assert!(v["snapshot"].is_null());
        assert!(schema.is_valid(&v));
    }

    #[tokio::test]
    async fn bad_json_is_500_and_routes_are_strict() {
        let now = Utc::now();
        let cfg = GexConfig::from_toml(GATEWAY).unwrap();
        let mut bad = row(now - TimeDelta::hours(1));
        bad.basis = j!([{"target": "ES"}]);
        assert_eq!(
            respond_gex(&Fake(Some(bad), false), &cfg, "GET", GEX, now)
                .await
                .status,
            500
        );
        assert_eq!(
            respond_gex(&Fake(None, true), &cfg, "GET", GEX, now)
                .await
                .status,
            500
        );
        assert_eq!(
            respond_gex(&Fake(None, false), &cfg, "POST", GEX, now)
                .await
                .status,
            405
        );
        assert_eq!(
            respond_gex(&Fake(None, false), &cfg, "GET", "/api/v1/x", now)
                .await
                .status,
            404
        );
    }
}
