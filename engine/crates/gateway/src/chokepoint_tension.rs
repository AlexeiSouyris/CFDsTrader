//! Índice de Tensión de Chokepoints (ITC, #1119), **solo lectura**:
//!
//! | Ruta | Contrato |
//! |---|---|
//! | `GET /api/v1/chokepoints/tension` | `gateway_chokepoint_tension.v1` |
//!
//! El cálculo vive en `cfds_analytics::tension` (funciones puras); acá solo se leen de PostgreSQL
//! las versiones de PortWatch, el último conteo de GDELT de cada hora y el último cociente del
//! AIS de cada hora, todo disponible hasta la hora del pedido. La respuesta se guarda
//! `cache_minutes` en memoria. Es descriptivo, no una señal.

use std::collections::HashMap;
use std::future::Future;
use std::sync::Mutex;

use cfds_analytics::tension::{
    Component, Inputs, PointObs, Reading, TensionConfig, TransitField, TransitObs, change_24h,
    history_times, reading,
};
use cfds_storage::{HourlyValueRow, PgStore, TransitDayRow};
use chrono::{DateTime, NaiveDate, SecondsFormat, TimeDelta, Utc};
use rust_decimal::Decimal;
use rust_decimal::prelude::ToPrimitive;
use serde::Serialize;

use crate::Reply;
use crate::chokepoints::Chokepoint;

pub const TENSION: &str = "/api/v1/chokepoints/tension";
const TRANSITS: &str = "International Monetary Fund, PortWatch, Daily Chokepoint Transit Calls and Trade Volume Estimates";
const CONFLICT: &str = "The GDELT Project";
const AIS: &str = "AIS en vivo propio (chokepoint_ais_status)";
const UNCERTAINTY: &str = "Índice descriptivo con incertidumbre: compara cada paso con su propio pasado. El AIS tiene huecos, PortWatch llega con atraso y GDELT cuenta noticias por país, no hechos confirmados. No es una señal ni un pronóstico.";

/// De dónde salen los datos. En producción, PostgreSQL.
pub trait TensionSource: Sync {
    fn transit_versions(
        &self,
        ids: &[String],
        since: NaiveDate,
        until: DateTime<Utc>,
    ) -> impl Future<Output = Result<Vec<TransitDayRow>, String>> + Send;

    fn conflict_hourly(
        &self,
        ids: &[String],
        since: DateTime<Utc>,
        until: DateTime<Utc>,
    ) -> impl Future<Output = Result<Vec<HourlyValueRow>, String>> + Send;

    fn ais_hourly(
        &self,
        ids: &[String],
        since: DateTime<Utc>,
        until: DateTime<Utc>,
    ) -> impl Future<Output = Result<Vec<HourlyValueRow>, String>> + Send;
}

impl TensionSource for PgStore {
    async fn transit_versions(
        &self,
        ids: &[String],
        since: NaiveDate,
        until: DateTime<Utc>,
    ) -> Result<Vec<TransitDayRow>, String> {
        self.chokepoint_transit_versions(ids, since, until)
            .await
            .map_err(|e| e.to_string())
    }

    async fn conflict_hourly(
        &self,
        ids: &[String],
        since: DateTime<Utc>,
        until: DateTime<Utc>,
    ) -> Result<Vec<HourlyValueRow>, String> {
        self.chokepoint_conflict_hourly(ids, since, until)
            .await
            .map_err(|e| e.to_string())
    }

    async fn ais_hourly(
        &self,
        ids: &[String],
        since: DateTime<Utc>,
        until: DateTime<Utc>,
    ) -> Result<Vec<HourlyValueRow>, String> {
        self.chokepoint_ais_ratio_hourly(ids, since, until)
            .await
            .map_err(|e| e.to_string())
    }
}

/// La respuesta guardada en memoria.
#[derive(Debug, Default)]
pub struct TensionCache(Mutex<Option<(DateTime<Utc>, Reply)>>);

/// `true` si la ruta es de este módulo.
pub fn is_tension_route(path: &str) -> bool {
    path == TENSION
}

/// El índice de un paso, listo para la respuesta (y para las alertas compuestas).
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct TensionOut {
    pub chokepoint_id: String,
    pub name: String,
    pub lon: f64,
    pub lat: f64,
    pub score: Option<f64>,
    pub band: String,
    pub change_24h: Option<f64>,
    pub components: ComponentsOut,
    pub history: Vec<HistoryOut>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct ComponentsOut {
    pub transits: Option<ComponentOut>,
    pub ais: Option<ComponentOut>,
    pub conflict: Option<ComponentOut>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct ComponentOut {
    pub value: f64,
    pub baseline_mean: f64,
    pub baseline_sd: f64,
    pub n_baseline: usize,
    pub z: f64,
    pub contribution: f64,
    pub observed_at: String,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct HistoryOut {
    pub at: String,
    pub score: Option<f64>,
}

#[derive(Debug, Serialize)]
struct Body<'a> {
    as_of: String,
    uncertainty: &'static str,
    sources: Sources,
    method: Method<'a>,
    chokepoints: Vec<TensionOut>,
}

#[derive(Debug, Serialize)]
struct Sources {
    transits: &'static str,
    ais: &'static str,
    conflict: &'static str,
}

#[derive(Debug, Serialize)]
struct Method<'a> {
    weights: Weights,
    z_full: f64,
    bands: Vec<BandOut<'a>>,
}

#[derive(Debug, Serialize)]
struct Weights {
    transits: f64,
    ais: f64,
    conflict: f64,
}

#[derive(Debug, Serialize)]
struct BandOut<'a> {
    name: &'a str,
    from: f64,
}

fn utc(t: DateTime<Utc>) -> String {
    t.to_rfc3339_opts(SecondsFormat::Secs, true)
}

fn text(status: u16, body: &str) -> Reply {
    Reply {
        status,
        content_type: "text/plain; charset=utf-8",
        body: body.to_owned(),
    }
}

/// Decimal a número de JSON, redondeado a `dp` decimales.
fn num(d: Decimal, dp: u32) -> f64 {
    d.round_dp(dp).to_f64().unwrap_or_default()
}

fn component(c: &Option<Component>) -> Option<ComponentOut> {
    c.as_ref().map(|c| ComponentOut {
        value: num(c.value, 3),
        baseline_mean: num(c.baseline_mean, 3),
        baseline_sd: num(c.baseline_sd, 3),
        n_baseline: c.n_baseline,
        z: num(c.z, 2),
        contribution: num(c.contribution, 3),
        observed_at: utc(c.observed_at),
    })
}

fn points(rows: &[HourlyValueRow], id: &str) -> Vec<PointObs> {
    rows.iter()
        .filter(|r| r.chokepoint_id == id)
        .map(|r| PointObs {
            at: r.at,
            value: r.value,
        })
        .collect()
}

/// Calcula el ITC de cada paso de `cfg` a `now`. Los pasos sin entrada en `chokepoints` se saltean.
pub async fn compute<S: TensionSource>(
    source: &S,
    cfg: &TensionConfig,
    chokepoints: &[Chokepoint],
    now: DateTime<Utc>,
) -> Result<Vec<TensionOut>, String> {
    let ids = cfg.chokepoints.clone();
    let since = now - TimeDelta::days(i64::from(cfg.load_days()));
    let (transits, conflict, ais) = (
        source
            .transit_versions(&ids, since.date_naive(), now)
            .await?,
        source.conflict_hourly(&ids, since, now).await?,
        source.ais_hourly(&ids, since, now).await?,
    );
    let geo: HashMap<&str, &Chokepoint> = chokepoints.iter().map(|c| (c.id.as_str(), c)).collect();
    let times = history_times(now, cfg);
    Ok(ids
        .iter()
        .filter_map(|id| {
            let place = geo.get(id.as_str())?;
            let inputs = Inputs {
                transits: transits
                    .iter()
                    .filter(|r| &r.chokepoint_id == id && r.available_at <= now)
                    .map(|r| TransitObs {
                        date: r.date,
                        value: Decimal::from(match cfg.transit_field {
                            TransitField::NTotal => r.n_total,
                            TransitField::NTanker => r.n_tanker,
                        }),
                        available_at: r.available_at,
                    })
                    .collect(),
                ais: points(&ais, id),
                conflict: points(&conflict, id),
            };
            let Reading {
                score,
                transits,
                ais,
                conflict,
                ..
            } = reading(&inputs, now, cfg);
            Some(TensionOut {
                chokepoint_id: id.clone(),
                name: place.name.clone(),
                lon: place.lon,
                lat: place.lat,
                score: score.map(|s| num(s, cfg.decimals)),
                band: score.map_or_else(|| "sin_datos".to_owned(), |s| cfg.band(s).to_owned()),
                change_24h: change_24h(&inputs, now, cfg).map(|s| num(s, cfg.decimals)),
                components: ComponentsOut {
                    transits: component(&transits),
                    ais: component(&ais),
                    conflict: component(&conflict),
                },
                history: times
                    .iter()
                    .map(|t| HistoryOut {
                        at: utc(*t),
                        score: reading(&inputs, *t, cfg)
                            .score
                            .map(|s| num(s, cfg.decimals)),
                    })
                    .collect(),
            })
        })
        .collect())
}

/// Atiende `/api/v1/chokepoints/tension`. Solo `GET`, sin parámetros.
pub async fn respond_tension<S: TensionSource>(
    source: &S,
    cfg: &TensionConfig,
    chokepoints: &[Chokepoint],
    cache: &TensionCache,
    method: &str,
    path: &str,
    now: DateTime<Utc>,
) -> Reply {
    if !is_tension_route(path) {
        return text(404, "ruta desconocida");
    }
    if method != "GET" {
        return text(405, "solo GET: el índice de tensión es de solo lectura");
    }
    let ttl = TimeDelta::minutes(i64::from(cfg.cache_minutes));
    if let Ok(g) = cache.0.lock()
        && let Some((at, r)) = g.as_ref()
        && now >= *at
        && now - *at < ttl
    {
        return r.clone();
    }
    let list = match compute(source, cfg, chokepoints, now).await {
        Ok(l) => l,
        Err(e) => {
            eprintln!("gateway: índice de tensión: {e}");
            return text(500, "error interno");
        }
    };
    let body = Body {
        as_of: utc(now),
        uncertainty: UNCERTAINTY,
        sources: Sources {
            transits: TRANSITS,
            ais: AIS,
            conflict: CONFLICT,
        },
        method: Method {
            weights: Weights {
                transits: num(cfg.weights.transits, 4),
                ais: num(cfg.weights.ais, 4),
                conflict: num(cfg.weights.conflict, 4),
            },
            z_full: num(cfg.z_full, 4),
            bands: cfg
                .bands
                .iter()
                .map(|b| BandOut {
                    name: &b.name,
                    from: num(b.from, 4),
                })
                .collect(),
        },
        chokepoints: list,
    };
    let reply = match serde_json::to_string(&body) {
        Ok(body) => Reply {
            status: 200,
            content_type: "application/json",
            body,
        },
        Err(e) => {
            eprintln!("gateway: índice de tensión: no se pudo serializar: {e}");
            return text(500, "error interno");
        }
    };
    if let Ok(mut g) = cache.0.lock() {
        *g = Some((now, reply.clone()));
    }
    reply
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::chokepoints::ChokepointsConfig;
    use chrono::TimeZone;

    const ANALYTICS: &str = include_str!("../../../../config/analytics.toml");
    const GATEWAY: &str = include_str!("../../../../config/gateway.toml");
    const LIST: &str = include_str!("../../../../config/chokepoints.toml");
    const CONTRACT: &str =
        include_str!("../../../../contracts/gateway_chokepoint_tension.v1.schema.json");

    struct Fake {
        transits: Vec<TransitDayRow>,
        conflict: Vec<HourlyValueRow>,
        ais: Vec<HourlyValueRow>,
        fail: bool,
    }

    impl TensionSource for Fake {
        async fn transit_versions(
            &self,
            ids: &[String],
            _since: NaiveDate,
            _until: DateTime<Utc>,
        ) -> Result<Vec<TransitDayRow>, String> {
            if self.fail {
                return Err("sin base".into());
            }
            // Devuelve todo, incluido lo del futuro: la ruta lo tiene que filtrar igual.
            Ok(self
                .transits
                .iter()
                .filter(|r| ids.contains(&r.chokepoint_id))
                .cloned()
                .collect())
        }

        async fn conflict_hourly(
            &self,
            _ids: &[String],
            _since: DateTime<Utc>,
            until: DateTime<Utc>,
        ) -> Result<Vec<HourlyValueRow>, String> {
            Ok(self
                .conflict
                .iter()
                .filter(|r| r.at <= until)
                .cloned()
                .collect())
        }

        async fn ais_hourly(
            &self,
            _ids: &[String],
            _since: DateTime<Utc>,
            until: DateTime<Utc>,
        ) -> Result<Vec<HourlyValueRow>, String> {
            Ok(self.ais.iter().filter(|r| r.at <= until).cloned().collect())
        }
    }

    fn tcfg() -> TensionConfig {
        TensionConfig::from_toml(ANALYTICS).unwrap()
    }

    fn places() -> Vec<Chokepoint> {
        ChokepointsConfig::from_toml(GATEWAY, LIST)
            .unwrap()
            .chokepoints
    }

    fn now() -> DateTime<Utc> {
        Utc.with_ymd_and_hms(2026, 12, 1, 15, 0, 0).unwrap()
    }

    /// Ormuz con 80 días de datos tranquilos y conflicto en alza el último día.
    fn fake() -> Fake {
        let n = now();
        let id = "chokepoint6".to_string();
        let wiggle = |k: i64| Decimal::from(k % 5) - Decimal::TWO;
        let transits = (3..83)
            .map(|k| TransitDayRow {
                chokepoint_id: id.clone(),
                date: (n - TimeDelta::days(k)).date_naive(),
                n_tanker: 40,
                n_total: 100 + (k % 5) as i32 - 2,
                capacity_tanker: 1,
                available_at: n - TimeDelta::days(k - 3),
            })
            .collect();
        let conflict = (0..60)
            .map(|k| HourlyValueRow {
                chokepoint_id: id.clone(),
                at: n - TimeDelta::days(k) - TimeDelta::hours(1),
                value: if k == 0 {
                    Decimal::from(60)
                } else {
                    Decimal::TEN + wiggle(k)
                },
            })
            .collect();
        let ais = (0..60)
            .map(|k| HourlyValueRow {
                chokepoint_id: id.clone(),
                at: n - TimeDelta::days(k) - TimeDelta::hours(2),
                value: Decimal::ONE + wiggle(k) / Decimal::from(20),
            })
            .collect();
        Fake {
            transits,
            conflict,
            ais,
            fail: false,
        }
    }

    async fn get(src: &Fake) -> serde_json::Value {
        let r = respond_tension(
            src,
            &tcfg(),
            &places(),
            &TensionCache::default(),
            "GET",
            TENSION,
            now(),
        )
        .await;
        assert_eq!(r.status, 200, "{}", r.body);
        let v: serde_json::Value = serde_json::from_str(&r.body).unwrap();
        let schema = jsonschema::validator_for(&serde_json::from_str(CONTRACT).unwrap()).unwrap();
        let errors: Vec<String> = schema.iter_errors(&v).map(|e| e.to_string()).collect();
        assert!(
            errors.is_empty(),
            "no valida contra el contrato: {errors:?}"
        );
        v
    }

    #[tokio::test]
    async fn every_configured_chokepoint_with_components_and_history() {
        let v = get(&fake()).await;
        assert_eq!(v["as_of"], "2026-12-01T15:00:00Z");
        let list = v["chokepoints"].as_array().unwrap();
        assert_eq!(list.len(), tcfg().chokepoints.len());
        let hormuz = &list[0];
        assert_eq!(hormuz["name"], "Estrecho de Ormuz");
        assert!(hormuz["components"]["conflict"]["z"].as_f64().unwrap() > 3.0);
        assert!(hormuz["score"].as_f64().unwrap() > 0.0);
        assert!(hormuz["change_24h"].as_f64().unwrap() > 0.0);
        assert_eq!(
            hormuz["history"].as_array().unwrap().len(),
            tcfg().history_days as usize
        );
        assert_eq!(list[1]["score"], serde_json::Value::Null);
        assert_eq!(list[1]["band"], "sin_datos");
    }

    #[tokio::test]
    async fn data_from_after_now_does_not_change_the_answer() {
        let base = get(&fake()).await;
        let mut more = fake();
        more.transits.push(TransitDayRow {
            chokepoint_id: "chokepoint6".into(),
            date: now().date_naive(),
            n_tanker: 0,
            n_total: 0,
            capacity_tanker: 0,
            available_at: now() + TimeDelta::minutes(1),
        });
        assert_eq!(get(&more).await, base);
    }

    #[tokio::test]
    async fn get_only_404_elsewhere_500_on_db_error_and_cache() {
        let (c, p) = (tcfg(), places());
        let cache = TensionCache::default();
        let ok = fake();
        assert_eq!(
            respond_tension(&ok, &c, &p, &cache, "POST", TENSION, now())
                .await
                .status,
            405
        );
        assert_eq!(
            respond_tension(&ok, &c, &p, &cache, "GET", "/api/v1/x", now())
                .await
                .status,
            404
        );
        let bad = Fake {
            fail: true,
            ..fake()
        };
        assert_eq!(
            respond_tension(&bad, &c, &p, &cache, "GET", TENSION, now())
                .await
                .status,
            500
        );
        let first = respond_tension(&ok, &c, &p, &cache, "GET", TENSION, now()).await;
        // Dentro de cache_minutes sale lo guardado aunque la base falle.
        let again = respond_tension(
            &bad,
            &c,
            &p,
            &cache,
            "GET",
            TENSION,
            now() + TimeDelta::minutes(1),
        )
        .await;
        assert_eq!(first, again);
        assert!(is_tension_route(TENSION));
    }
}
