//! Rutas de ¿Y si…? (#1041).
//!
//! | Ruta | Contrato |
//! |---|---|
//! | `GET /api/v1/whatif` | el último `whatif_report.v1` (episodios de los shocks, calculados en Python) |
//! | `POST /api/v1/whatif/impact` | `whatif_impact.v1#/$defs/request` → `whatif_impact.v1` |
//!
//! El efecto en las posiciones **paper** lo calcula el riesgo (`cfds_risk::stress`) con
//! `config/risk.toml`; acá solo se arma la entrada. No envía ni cambia órdenes: el `POST` lleva el
//! token anti-CSRF como el resto de la API porque recibe un cuerpo, pero no escribe nada.

use std::collections::BTreeMap;

use cfds_core::candle::utc_z;
use cfds_core::{PaperAccount, Position};
use cfds_risk::RiskConfig;
use cfds_risk::stress::{PositionStress, Reaction, Total, stress};
use cfds_storage::PgStore;
use chrono::{DateTime, Utc};
use rust_decimal::Decimal;
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::paper::{HttpIn, PaperService, write_guard};
use crate::{Reply, json, text};

const REPORT: &str = "/api/v1/whatif";
const IMPACT: &str = "/api/v1/whatif/impact";

pub fn is_whatif_route(path: &str) -> bool {
    path == REPORT || path == IMPACT
}

/// Lo que se usa de `whatif_report.v1` (el resto del documento se ignora acá).
#[derive(Debug, Deserialize)]
struct Report {
    #[serde(with = "utc_z")]
    computed_at: DateTime<Utc>,
    horizons: Vec<u32>,
    percentiles: Vec<u32>,
    shocks: Vec<ShockDoc>,
}

#[derive(Debug, Deserialize)]
struct ShockDoc {
    id: String,
    label: String,
    targets: Vec<TargetDoc>,
}

#[derive(Debug, Deserialize)]
struct TargetDoc {
    instrument_id: String,
    horizons: Vec<HorizonDoc>,
}

#[derive(Debug, Deserialize)]
struct HorizonDoc {
    horizon: u32,
    n: u32,
    insufficient: bool,
    percentiles: Vec<PctDoc>,
}

#[derive(Debug, Deserialize)]
struct PctDoc {
    p: u32,
    move_pct: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ImpactRequest {
    pub shock_id: String,
    pub horizon: u32,
}

/// `whatif_impact.v1`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Impact {
    pub shock_id: String,
    pub label: String,
    pub horizon: u32,
    #[serde(with = "utc_z")]
    pub report_computed_at: DateTime<Utc>,
    #[serde(with = "utc_z")]
    pub as_of: DateTime<Utc>,
    #[serde(with = "cfds_core::decimal_str::signed")]
    pub equity: Decimal,
    #[serde(with = "cfds_core::decimal_str::signed")]
    pub max_daily_loss_pct: Decimal,
    #[serde(with = "cfds_core::decimal_str::signed")]
    pub daily_loss_used_pct: Decimal,
    pub positions: Vec<PositionStress>,
    pub totals: Vec<Total>,
}

/// Arma el impacto con el informe guardado, las posiciones y la cuenta paper. `Err` con un texto
/// para el 400 (shock u horizonte que no están en el informe, o un informe que no cumple el
/// contrato).
pub fn impact(
    report: &Value,
    req: &ImpactRequest,
    positions: &[Position],
    account: &PaperAccount,
    risk: &RiskConfig,
) -> Result<Impact, String> {
    let report: Report = serde_json::from_value(report.clone())
        .map_err(|e| format!("el informe guardado no es un whatif_report.v1: {e}"))?;
    let shock = report
        .shocks
        .iter()
        .find(|s| s.id == req.shock_id)
        .ok_or_else(|| format!("el informe no tiene el shock {:?}", req.shock_id))?;
    if !report.horizons.contains(&req.horizon) {
        return Err(format!("el informe no tiene el horizonte {}", req.horizon));
    }
    let mut reactions = BTreeMap::new();
    for t in &shock.targets {
        let Some(h) = t.horizons.iter().find(|h| h.horizon == req.horizon) else {
            continue;
        };
        let mut pcts = Vec::new();
        for p in &h.percentiles {
            let v: Decimal = p
                .move_pct
                .parse()
                .map_err(|e| format!("percentil inválido en el informe: {e}"))?;
            pcts.push((p.p, v));
        }
        reactions.insert(
            t.instrument_id.clone(),
            Reaction {
                n: h.n,
                insufficient: h.insufficient,
                percentiles: pcts,
            },
        );
    }
    let s = stress(
        risk,
        positions,
        account.equity,
        account.daily_loss_used_pct,
        &reactions,
        &report.percentiles,
    );
    Ok(Impact {
        shock_id: shock.id.clone(),
        label: shock.label.clone(),
        horizon: req.horizon,
        report_computed_at: report.computed_at,
        as_of: account.as_of,
        equity: s.equity,
        max_daily_loss_pct: s.max_daily_loss_pct,
        daily_loss_used_pct: s.daily_loss_used_pct,
        positions: s.positions,
        totals: s.totals,
    })
}

const NO_REPORT: &str = "todavía no hay un informe de ¿Y si…? guardado: correr `python -m cfds_intel.analogs.whatif --guardar`";

/// Atiende las rutas de ¿Y si…?.
pub async fn respond_whatif<P: PaperService>(
    store: &PgStore,
    paper: Option<&P>,
    risk: &RiskConfig,
    token: Option<&str>,
    max_body: usize,
    req: HttpIn<'_>,
    now: DateTime<Utc>,
) -> Reply {
    let report = |r: Result<Option<Value>, cfds_storage::StorageError>| match r {
        Ok(Some(v)) => Ok(v),
        Ok(None) => Err(text(503, NO_REPORT)),
        Err(e) => {
            eprintln!("gateway: whatif: {e}");
            Err(text(500, "error interno"))
        }
    };
    if req.path == REPORT {
        if req.method != "GET" {
            return text(405, "solo GET");
        }
        return match report(store.latest_whatif_report().await) {
            Ok(v) => json(&v, "whatif"),
            Err(reply) => reply,
        };
    }
    if req.method != "POST" {
        return text(405, "solo POST");
    }
    if let Some(refused) = write_guard(token, &req, max_body) {
        return refused;
    }
    let r: ImpactRequest = match serde_json::from_slice(req.body) {
        Ok(r) => r,
        Err(e) => return text(400, &format!("no es un pedido de impacto válido: {e}")),
    };
    let Some(paper) = paper else {
        return text(503, "el broker simulado no está disponible");
    };
    let doc = match report(store.latest_whatif_report().await) {
        Ok(v) => v,
        Err(reply) => return reply,
    };
    let (positions, account) = match (paper.positions(now).await, paper.account(now).await) {
        (Ok(p), Ok(a)) => (p, a),
        (Err(e), _) | (_, Err(e)) => {
            eprintln!("gateway: whatif: {e}");
            return text(500, "error interno");
        }
    };
    match impact(&doc, &r, &positions, &account, risk) {
        Ok(i) => json(&i, "whatif"),
        Err(m) => text(400, &m),
    }
}
