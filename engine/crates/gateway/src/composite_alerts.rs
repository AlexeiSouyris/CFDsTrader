//! Alertas compuestas (#1121): reglas de `config/composite_alerts.toml` evaluadas por el motor.
//!
//! | Ruta | Contrato |
//! |---|---|
//! | `GET /api/v1/alerts/composite` | `gateway_composite_alerts.v1` |
//!
//! - [`run_once`] arma una foto de las series (ITC de `chokepoint_tension`, estado AIS de los
//!   pasos, movimiento en ATR del último día cerrado, último VIX publicado, sorpresas del
//!   calendario ya publicadas), evalúa las reglas con `cfds_analytics::composite_alerts` y guarda
//!   un aviso (`composite_alert_events`) por cada regla que se cumple fuera de su `cooldown_hours`.
//!   `main` la corre cada `every_minutes`.
//! - La ruta devuelve el estado actual de cada regla y los últimos avisos; no escribe nada.
//!
//! **Solo avisos**: este módulo no usa el broker, el runner, el riesgo ni las órdenes (test
//! `composite_alerts_never_reach_orders`).

use std::collections::{BTreeSet, HashMap};
use std::future::Future;
use std::sync::Mutex;

use cfds_analytics::composite_alerts::{
    AlertsConfig, Condition, DayBar, Observed, Rule, Series, TensionPart, atr_move, evaluate,
    should_fire,
};
use cfds_analytics::tension::TensionConfig;
use cfds_market_data::surprise::{SurpriseConfig, surprise};
use cfds_storage::{CompositeAlertEventRow, PgStore};
use chrono::{DateTime, TimeDelta, Utc};
use rust_decimal::Decimal;
use serde::Serialize;

use crate::chokepoint_tension::{TensionOut, compute};
use crate::chokepoints::Chokepoint;
use crate::{Reply, json, text, utc_secs};

pub const COMPOSITE: &str = "/api/v1/alerts/composite";
const NOTICE: &str =
    "Solo avisos: no crean, cambian ni frenan órdenes. No son una señal ni una recomendación.";
/// Segundos que la ruta guarda su respuesta.
const CACHE_SECS: i64 = 60;

/// Lo que hace falta para evaluar: config propia, del ITC, de los pasos y de la sorpresa.
#[derive(Debug, Clone)]
pub struct AlertsDeps {
    pub cfg: AlertsConfig,
    pub tension: TensionConfig,
    pub chokepoints: Vec<Chokepoint>,
    pub surprise: SurpriseConfig,
}

/// Una sorpresa publicada.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SurpriseObs {
    pub event: String,
    pub country: String,
    pub scheduled_at: DateTime<Utc>,
    pub value: Decimal,
}

/// La foto de las series a una hora.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Snapshot {
    pub tension: Vec<TensionOut>,
    /// Paso → estado según el AIS.
    pub states: HashMap<String, String>,
    /// Instrumento → movimiento del último día cerrado en ATR.
    pub atr_moves: HashMap<String, Decimal>,
    pub vix: Option<Decimal>,
    pub surprises: Vec<SurpriseObs>,
}

/// De dónde salen los datos y dónde se guardan los avisos. En producción, PostgreSQL.
pub trait AlertsSource: Sync {
    fn snapshot(
        &self,
        deps: &AlertsDeps,
        now: DateTime<Utc>,
    ) -> impl Future<Output = Result<Snapshot, String>> + Send;

    fn last_fired(
        &self,
        now: DateTime<Utc>,
    ) -> impl Future<Output = Result<Vec<(String, DateTime<Utc>)>, String>> + Send;

    fn insert_event(
        &self,
        rule: &Rule,
        at: DateTime<Utc>,
        conditions: &serde_json::Value,
    ) -> impl Future<Output = Result<bool, String>> + Send;

    fn events(
        &self,
        until: DateTime<Utc>,
        limit: i64,
    ) -> impl Future<Output = Result<Vec<CompositeAlertEventRow>, String>> + Send;
}

fn instruments(cfg: &AlertsConfig) -> BTreeSet<String> {
    cfg.rules
        .iter()
        .flat_map(|r| &r.conditions)
        .filter_map(|c| match &c.series {
            Series::AtrMove { instrument } => Some(instrument.clone()),
            _ => None,
        })
        .collect()
}

/// La ventana más larga de las condiciones de calendario, en horas.
fn surprise_hours(cfg: &AlertsConfig) -> Option<u32> {
    cfg.rules
        .iter()
        .flat_map(|r| &r.conditions)
        .filter_map(|c| match &c.series {
            Series::CalendarSurprise { within_hours, .. } => Some(*within_hours),
            _ => None,
        })
        .max()
}

impl AlertsSource for PgStore {
    async fn snapshot(&self, deps: &AlertsDeps, now: DateTime<Utc>) -> Result<Snapshot, String> {
        let e = |e: cfds_storage::StorageError| e.to_string();
        let cfg = &deps.cfg;
        let tension = compute(self, &deps.tension, &deps.chokepoints, now).await?;
        let states = self
            .chokepoint_ais_status_latest(now)
            .await
            .map_err(e)?
            .into_iter()
            .map(|r| (r.chokepoint_id, r.state))
            .collect();
        let max_age = TimeDelta::hours(i64::from(cfg.max_age_hours));
        let mut atr_moves = HashMap::new();
        for inst in instruments(cfg) {
            let from = now - TimeDelta::days(i64::from(cfg.load_days));
            let rows = self
                .futures_daily_bars(&cfg.atr_source, &inst, from, now)
                .await
                .map_err(e)?;
            // Solo días cerrados: la vela del día está disponible al terminar el día.
            let closed: Vec<_> = rows
                .into_iter()
                .filter(|r| r.0 + TimeDelta::days(1) <= now)
                .collect();
            let fresh = closed
                .last()
                .is_some_and(|r| now - (r.0 + TimeDelta::days(1)) <= max_age);
            let bars: Vec<DayBar> = closed
                .iter()
                .map(|(_, _, high, low, close)| DayBar {
                    high: *high,
                    low: *low,
                    close: *close,
                })
                .collect();
            if let (true, Some(m)) = (fresh, atr_move(&bars, cfg.atr_period)) {
                atr_moves.insert(inst, m);
            }
        }
        let vix = self
            .vix_published(now - max_age, now)
            .await
            .map_err(e)?
            .into_iter()
            .max_by_key(|(day, at, _)| (*at, *day))
            .map(|(_, _, v)| v);
        let mut surprises = vec![];
        if let Some(hours) = surprise_hours(cfg) {
            let from = now - TimeDelta::hours(i64::from(hours));
            let late = from - TimeDelta::days(7);
            let events = self.economic_events(from, now, now).await.map_err(e)?;
            let estimates = self
                .calendar_estimates_between(late, now, now)
                .await
                .map_err(e)?;
            let actuals = self
                .release_actuals_between(late - TimeDelta::days(75), now, now)
                .await
                .map_err(e)?;
            for ev in events {
                let country = ev.country.clone().unwrap_or_default();
                let Some(m) = deps.surprise.mapping(&ev.event, &country) else {
                    continue;
                };
                if let Ok(s) = surprise(m, ev.scheduled_at, &estimates, &actuals)
                    && s.released_at <= now
                {
                    surprises.push(SurpriseObs {
                        event: ev.event,
                        country,
                        scheduled_at: ev.scheduled_at,
                        value: s.surprise,
                    });
                }
            }
        }
        Ok(Snapshot {
            tension,
            states,
            atr_moves,
            vix,
            surprises,
        })
    }

    async fn last_fired(&self, now: DateTime<Utc>) -> Result<Vec<(String, DateTime<Utc>)>, String> {
        self.composite_alert_last_fired(now)
            .await
            .map_err(|e| e.to_string())
    }

    async fn insert_event(
        &self,
        rule: &Rule,
        at: DateTime<Utc>,
        conditions: &serde_json::Value,
    ) -> Result<bool, String> {
        self.insert_composite_alert_event(&rule.id, &rule.name, at, conditions)
            .await
            .map_err(|e| e.to_string())
    }

    async fn events(
        &self,
        until: DateTime<Utc>,
        limit: i64,
    ) -> Result<Vec<CompositeAlertEventRow>, String> {
        self.composite_alert_events(until, limit)
            .await
            .map_err(|e| e.to_string())
    }
}

fn dec_f64(x: f64) -> Option<Decimal> {
    Decimal::try_from(x).ok()
}

/// El valor de una condición en la foto; `None` si no hay dato.
pub fn observe(c: &Condition, snap: &Snapshot, now: DateTime<Utc>) -> Option<Observed> {
    let itc = |id: &str| snap.tension.iter().find(|t| t.chokepoint_id == id);
    match &c.series {
        Series::ItcScore { chokepoint } => {
            itc(chokepoint)?.score.and_then(dec_f64).map(Observed::Num)
        }
        Series::ItcZ {
            chokepoint,
            component,
        } => {
            let t = itc(chokepoint)?;
            let part = match component {
                TensionPart::Transits => &t.components.transits,
                TensionPart::Ais => &t.components.ais,
                TensionPart::Conflict => &t.components.conflict,
            };
            part.as_ref().and_then(|p| dec_f64(p.z)).map(Observed::Num)
        }
        Series::ChokepointState { chokepoint } => {
            snap.states.get(chokepoint).cloned().map(Observed::State)
        }
        Series::AtrMove { instrument } => {
            snap.atr_moves.get(instrument).copied().map(Observed::Num)
        }
        Series::VixLevel => snap.vix.map(Observed::Num),
        Series::CalendarSurprise {
            event,
            country,
            within_hours,
        } => snap
            .surprises
            .iter()
            .filter(|s| &s.event == event && &s.country == country)
            .filter(|s| {
                s.scheduled_at <= now
                    && now - s.scheduled_at <= TimeDelta::hours(i64::from(*within_hours))
            })
            .max_by_key(|s| s.scheduled_at)
            .map(|s| Observed::Num(s.value)),
    }
}

/// La condición en texto, con el nombre del paso si se conoce.
pub fn label(c: &Condition, chokepoints: &[Chokepoint]) -> String {
    let name = |id: &str| {
        chokepoints
            .iter()
            .find(|x| x.id == id)
            .map_or_else(|| id.to_owned(), |x| x.name.clone())
    };
    let what = match &c.series {
        Series::ItcScore { chokepoint } => format!("ITC de {}", name(chokepoint)),
        Series::ItcZ {
            chokepoint,
            component,
        } => {
            let part = match component {
                TensionPart::Transits => "tránsitos",
                TensionPart::Ais => "AIS",
                TensionPart::Conflict => "conflicto",
            };
            format!("z de {part} del ITC de {}", name(chokepoint))
        }
        Series::ChokepointState { chokepoint } => format!("estado AIS de {}", name(chokepoint)),
        Series::AtrMove { instrument } => {
            format!("movimiento de {instrument} en ATR (día cerrado)")
        }
        Series::VixLevel => "VIX".to_owned(),
        Series::CalendarSurprise {
            event,
            country,
            within_hours,
        } => format!("sorpresa de «{event}» ({country}, últimas {within_hours} h)"),
    };
    let mut s = format!("{what} {} {}", c.op.symbol(), c.value);
    s.truncate(200);
    s
}

#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct ConditionOut {
    pub label: String,
    pub observed: Option<String>,
    pub met: bool,
}

#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct RuleOut {
    pub id: String,
    pub name: String,
    pub met: bool,
    pub conditions: Vec<ConditionOut>,
}

/// Evalúa todas las reglas con una foto.
pub fn evaluate_all(deps: &AlertsDeps, snap: &Snapshot, now: DateTime<Utc>) -> Vec<RuleOut> {
    deps.cfg
        .rules
        .iter()
        .map(|r| {
            let observed: Vec<Option<Observed>> =
                r.conditions.iter().map(|c| observe(c, snap, now)).collect();
            let (met, results) = evaluate(r, &observed);
            RuleOut {
                id: r.id.clone(),
                name: r.name.clone(),
                met,
                conditions: r
                    .conditions
                    .iter()
                    .zip(results)
                    .map(|(c, res)| ConditionOut {
                        label: label(c, &deps.chokepoints),
                        observed: res.observed.map(|o| match o {
                            Observed::Num(x) => x.normalize().to_string(),
                            Observed::State(s) => s,
                        }),
                        met: res.met,
                    })
                    .collect(),
            }
        })
        .collect()
}

/// Una evaluación: foto, reglas y un aviso por cada regla que se cumple fuera de su enfriamiento.
/// Devuelve los ids de las reglas que avisaron.
pub async fn run_once<S: AlertsSource>(
    source: &S,
    deps: &AlertsDeps,
    now: DateTime<Utc>,
) -> Result<Vec<String>, String> {
    let snap = source.snapshot(deps, now).await?;
    let last: HashMap<String, DateTime<Utc>> = source.last_fired(now).await?.into_iter().collect();
    let mut fired = vec![];
    for (rule, out) in deps.cfg.rules.iter().zip(evaluate_all(deps, &snap, now)) {
        if !should_fire(
            out.met,
            last.get(&rule.id).copied(),
            now,
            deps.cfg.cooldown_hours,
        ) {
            continue;
        }
        let conditions = serde_json::to_value(&out.conditions).map_err(|e| e.to_string())?;
        if source.insert_event(rule, now, &conditions).await? {
            fired.push(rule.id.clone());
        }
    }
    Ok(fired)
}

/// La respuesta guardada en memoria.
#[derive(Debug, Default)]
pub struct AlertsCache(Mutex<Option<(DateTime<Utc>, Reply)>>);

/// `true` si la ruta es de este módulo.
pub fn is_composite_route(path: &str) -> bool {
    path == COMPOSITE
}

#[derive(Debug, Serialize)]
struct Body {
    as_of: String,
    notice: &'static str,
    rules: Vec<RuleOut>,
    events: Vec<EventOut>,
}

#[derive(Debug, Serialize)]
struct EventOut {
    seq: i64,
    rule_id: String,
    rule_name: String,
    fired_at: String,
    conditions: serde_json::Value,
}

/// Atiende `/api/v1/alerts/composite`. Solo `GET`, sin parámetros. No escribe nada.
pub async fn respond_composite<S: AlertsSource>(
    source: &S,
    deps: &AlertsDeps,
    cache: &AlertsCache,
    method: &str,
    path: &str,
    now: DateTime<Utc>,
) -> Reply {
    if !is_composite_route(path) {
        return text(404, "ruta desconocida");
    }
    if method != "GET" {
        return text(
            405,
            "solo GET: las alertas compuestas se leen, no se crean por la API",
        );
    }
    if let Ok(g) = cache.0.lock()
        && let Some((at, r)) = g.as_ref()
        && now >= *at
        && now - *at < TimeDelta::seconds(CACHE_SECS)
    {
        return r.clone();
    }
    let built = async {
        let snap = source.snapshot(deps, now).await?;
        let events = source.events(now, i64::from(deps.cfg.events_limit)).await?;
        Ok::<_, String>(Body {
            as_of: utc_secs(now),
            notice: NOTICE,
            rules: evaluate_all(deps, &snap, now),
            events: events
                .into_iter()
                .map(|e| EventOut {
                    seq: e.seq,
                    rule_id: e.rule_id,
                    rule_name: e.rule_name,
                    fired_at: utc_secs(e.fired_at),
                    conditions: e.conditions,
                })
                .collect(),
        })
    }
    .await;
    match built {
        Ok(body) => {
            let reply = json(&body, "alertas compuestas: no se pudo serializar");
            if reply.status == 200
                && let Ok(mut g) = cache.0.lock()
            {
                *g = Some((now, reply.clone()));
            }
            reply
        }
        Err(e) => {
            eprintln!("gateway: alertas compuestas: {e}");
            text(500, "error interno")
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::chokepoint_tension::{ComponentOut, ComponentsOut};
    use crate::chokepoints::ChokepointsConfig;
    use cfds_analytics::composite_alerts::Op;
    use chrono::TimeZone;
    use rust_decimal::dec;

    const CONFIG: &str = include_str!("../../../../config/composite_alerts.toml");
    const ANALYTICS: &str = include_str!("../../../../config/analytics.toml");
    const GATEWAY: &str = include_str!("../../../../config/gateway.toml");
    const LIST: &str = include_str!("../../../../config/chokepoints.toml");
    const SURPRISE: &str = include_str!("../../../../config/calendar_surprise.toml");
    const CONTRACT: &str =
        include_str!("../../../../contracts/gateway_composite_alerts.v1.schema.json");

    fn deps() -> AlertsDeps {
        AlertsDeps {
            cfg: AlertsConfig::from_toml(CONFIG).unwrap(),
            tension: TensionConfig::from_toml(ANALYTICS).unwrap(),
            chokepoints: ChokepointsConfig::from_toml(GATEWAY, LIST)
                .unwrap()
                .chokepoints,
            surprise: SurpriseConfig::from_toml(SURPRISE).unwrap(),
        }
    }

    fn now() -> DateTime<Utc> {
        Utc.with_ymd_and_hms(2026, 12, 1, 18, 0, 0).unwrap()
    }

    fn hormuz(z_transits: f64, score: f64) -> TensionOut {
        let comp = ComponentOut {
            value: 80.0,
            baseline_mean: 100.0,
            baseline_sd: 8.0,
            n_baseline: 56,
            z: z_transits,
            contribution: 0.8,
            observed_at: "2026-11-28T00:00:00Z".into(),
        };
        TensionOut {
            chokepoint_id: "chokepoint6".into(),
            name: "Estrecho de Ormuz".into(),
            lon: 56.4,
            lat: 26.6,
            score: Some(score),
            band: "alta".into(),
            change_24h: None,
            components: ComponentsOut {
                transits: Some(comp),
                ais: None,
                conflict: None,
            },
            history: vec![],
        }
    }

    /// Una base en memoria: guarda los avisos.
    struct Fake {
        snap: Snapshot,
        events: Mutex<Vec<CompositeAlertEventRow>>,
    }

    impl AlertsSource for Fake {
        async fn snapshot(&self, _d: &AlertsDeps, _n: DateTime<Utc>) -> Result<Snapshot, String> {
            Ok(self.snap.clone())
        }
        async fn last_fired(
            &self,
            now: DateTime<Utc>,
        ) -> Result<Vec<(String, DateTime<Utc>)>, String> {
            let ev = self.events.lock().unwrap();
            let mut m: HashMap<String, DateTime<Utc>> = HashMap::new();
            for e in ev.iter().filter(|e| e.fired_at <= now) {
                let t = m.entry(e.rule_id.clone()).or_insert(e.fired_at);
                *t = (*t).max(e.fired_at);
            }
            Ok(m.into_iter().collect())
        }
        async fn insert_event(
            &self,
            rule: &Rule,
            at: DateTime<Utc>,
            conditions: &serde_json::Value,
        ) -> Result<bool, String> {
            let mut ev = self.events.lock().unwrap();
            let seq = ev.len() as i64 + 1;
            ev.push(CompositeAlertEventRow {
                seq,
                rule_id: rule.id.clone(),
                rule_name: rule.name.clone(),
                fired_at: at,
                conditions: conditions.clone(),
            });
            Ok(true)
        }
        async fn events(
            &self,
            until: DateTime<Utc>,
            _limit: i64,
        ) -> Result<Vec<CompositeAlertEventRow>, String> {
            let mut ev: Vec<_> = self
                .events
                .lock()
                .unwrap()
                .iter()
                .filter(|e| e.fired_at <= until)
                .cloned()
                .collect();
            ev.reverse();
            Ok(ev)
        }
    }

    fn fake(z: f64, crude_atr: Decimal) -> Fake {
        Fake {
            snap: Snapshot {
                tension: vec![hormuz(z, 62.5)],
                states: HashMap::from([("chokepoint4".into(), "normal".into())]),
                atr_moves: HashMap::from([("CL".into(), crude_atr)]),
                vix: Some(dec!(18.2)),
                surprises: vec![],
            },
            events: Mutex::new(vec![]),
        }
    }

    #[tokio::test]
    async fn hormuz_transits_and_crude_atr_fire_once_per_cooldown() {
        let d = deps();
        let src = fake(-2.4, dec!(1.3));
        assert_eq!(
            run_once(&src, &d, now()).await.unwrap(),
            vec!["ormuz_transitos_crudo"]
        );
        // Sigue cumpliéndose: no repite dentro del enfriamiento.
        let later = now() + TimeDelta::hours(1);
        assert!(run_once(&src, &d, later).await.unwrap().is_empty());
        let after = now() + TimeDelta::hours(i64::from(d.cfg.cooldown_hours));
        assert_eq!(run_once(&src, &d, after).await.unwrap().len(), 1);
    }

    #[tokio::test]
    async fn one_condition_short_means_no_alert() {
        let d = deps();
        assert!(
            run_once(&fake(-1.5, dec!(1.3)), &d, now())
                .await
                .unwrap()
                .is_empty()
        );
        let mut no_atr = fake(-2.4, dec!(1.3));
        no_atr.snap.atr_moves.clear();
        assert!(run_once(&no_atr, &d, now()).await.unwrap().is_empty());
    }

    #[tokio::test]
    async fn route_shows_rules_and_events_and_validates() {
        let d = deps();
        let src = fake(-2.4, dec!(1.3));
        run_once(&src, &d, now()).await.unwrap();
        let r = respond_composite(&src, &d, &AlertsCache::default(), "GET", COMPOSITE, now()).await;
        assert_eq!(r.status, 200, "{}", r.body);
        let v: serde_json::Value = serde_json::from_str(&r.body).unwrap();
        let schema = jsonschema::validator_for(&serde_json::from_str(CONTRACT).unwrap()).unwrap();
        let errors: Vec<String> = schema.iter_errors(&v).map(|e| e.to_string()).collect();
        assert!(
            errors.is_empty(),
            "no valida contra el contrato: {errors:?}"
        );
        assert_eq!(v["rules"][0]["met"], true);
        assert_eq!(
            v["rules"][0]["conditions"][0]["label"],
            "z de tránsitos del ITC de Estrecho de Ormuz < -2"
        );
        assert_eq!(v["rules"][0]["conditions"][0]["observed"], "-2.4");
        assert_eq!(v["events"][0]["rule_id"], "ormuz_transitos_crudo");
        assert_eq!(v["notice"], NOTICE);
        let c = AlertsCache::default();
        assert_eq!(
            respond_composite(&src, &d, &c, "POST", COMPOSITE, now())
                .await
                .status,
            405
        );
        assert_eq!(
            respond_composite(&src, &d, &c, "GET", "/api/v1/x", now())
                .await
                .status,
            404
        );
    }

    #[test]
    fn calendar_surprise_counts_only_published_and_recent() {
        let c = Condition {
            series: Series::CalendarSurprise {
                event: "CPI m/m".into(),
                country: "US".into(),
                within_hours: 24,
            },
            op: Op::Gt,
            value: "0".into(),
        };
        let mut snap = Snapshot::default();
        snap.surprises.push(SurpriseObs {
            event: "CPI m/m".into(),
            country: "US".into(),
            scheduled_at: now() - TimeDelta::hours(30),
            value: dec!(0.2),
        });
        assert_eq!(observe(&c, &snap, now()), None);
        snap.surprises.push(SurpriseObs {
            event: "CPI m/m".into(),
            country: "US".into(),
            scheduled_at: now() - TimeDelta::hours(2),
            value: dec!(0.1),
        });
        assert_eq!(observe(&c, &snap, now()), Some(Observed::Num(dec!(0.1))));
    }
}
