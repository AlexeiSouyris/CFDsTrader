//! Probabilidades implícitas de mercados de predicción (#1130, ADR 0028), **solo lectura** e
//! informativas:
//!
//! | Ruta | Contrato |
//! |---|---|
//! | `GET /api/v1/prediction-markets` | `gateway_prediction_markets.v1` |
//!
//! Lee la foto más nueva de cada plataforma y etiqueta de `prediction_market_quotes` (la escribe
//! Python, `cfds_intel.prediction_markets`) leída en las últimas `max_age_hours` y hasta la hora
//! del pedido (§5b). Probabilidad implícita = punto medio de compra y venta del Sí si el
//! diferencial es ≤ `max_spread`; si no, el último precio; si tampoco hay, ninguna. Para la Fed
//! (serie de Kalshi «Above X%» sobre el límite superior de la tasa objetivo), la próxima reunión:
//! P(límite superior > X) por strike y, si es monótona, la probabilidad de cada rango. Al lado, los
//! rendimientos del Tesoro publicados hasta la hora del pedido. Todo con `rust_decimal`. No es
//! asesoramiento ni una señal.

use std::collections::BTreeMap;
use std::future::Future;
use std::str::FromStr;

use cfds_storage::{PgStore, PredictionQuoteRow};
use chrono::{DateTime, NaiveDate, TimeDelta, Utc};
use rust_decimal::Decimal;
use serde::{Deserialize, Serialize};

use crate::{Reply, json, text, utc_secs};

const ROUTE: &str = "/api/v1/prediction-markets";
const DISCLAIMER: &str = "Informativo, no es asesoramiento. Precios de mercados de predicción \
(Kalshi, Polymarket) leídos de sus APIs públicas: llevan comisiones, prima de riesgo y poca \
liquidez, así que no son probabilidades «reales». Las reglas de resolución cambian entre \
plataformas. No es una señal.";
const TENORS: [&str; 14] = [
    "1M", "1_5M", "2M", "3M", "4M", "6M", "1Y", "2Y", "3Y", "5Y", "7Y", "10Y", "20Y", "30Y",
];

/// Una plataforma y etiqueta de `config/prediction_markets.toml` que se muestra como eventos.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct EventFeed {
    pub venue: String,
    pub tag: String,
}

/// `[prediction_markets]` de `config/gateway.toml`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PredictionMarketsConfig {
    pub max_age_hours: u32,
    pub max_spread: Decimal,
    pub fed: EventFeed,
    pub treasury_tenors: Vec<String>,
    pub max_events: usize,
    pub events: Vec<EventFeed>,
}

fn valid_feed(f: &EventFeed) -> bool {
    matches!(f.venue.as_str(), "kalshi" | "polymarket")
        && (1..=60).contains(&f.tag.len())
        && f.tag
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
}

impl PredictionMarketsConfig {
    pub fn from_toml(gateway: &str) -> Result<Self, String> {
        #[derive(Deserialize)]
        struct Raw {
            prediction_markets: RawSection,
        }
        #[derive(Deserialize)]
        #[serde(deny_unknown_fields)]
        struct RawSection {
            max_age_hours: u32,
            max_spread: String,
            fed_venue: String,
            fed_tag: String,
            treasury_tenors: Vec<String>,
            max_events: usize,
            events: Vec<EventFeed>,
        }
        let r = toml::from_str::<Raw>(gateway)
            .map_err(|e| e.to_string())?
            .prediction_markets;
        if !(1..=24 * 14).contains(&r.max_age_hours) {
            return Err("prediction_markets.max_age_hours entre 1 y 336".into());
        }
        let max_spread = Decimal::from_str(&r.max_spread)
            .ok()
            .filter(|s| *s >= Decimal::ZERO && *s <= Decimal::ONE)
            .ok_or("prediction_markets.max_spread: decimal entre 0 y 1")?;
        let fed = EventFeed {
            venue: r.fed_venue,
            tag: r.fed_tag,
        };
        if fed.venue != "kalshi" || !valid_feed(&fed) {
            return Err(
                "prediction_markets.fed_venue tiene que ser \"kalshi\" (serie «Above X%»)".into(),
            );
        }
        if r.events.iter().any(|f| !valid_feed(f)) {
            return Err(
                "prediction_markets.events: venue kalshi o polymarket, tag [A-Za-z0-9_-]".into(),
            );
        }
        if r.treasury_tenors
            .iter()
            .any(|t| !TENORS.contains(&t.as_str()))
        {
            return Err("prediction_markets.treasury_tenors: plazo desconocido".into());
        }
        if !(1..=100).contains(&r.max_events) {
            return Err("prediction_markets.max_events entre 1 y 100".into());
        }
        Ok(Self {
            max_age_hours: r.max_age_hours,
            max_spread,
            fed,
            treasury_tenors: r.treasury_tenors,
            max_events: r.max_events,
            events: r.events,
        })
    }
}

/// `(día, publicado, rendimiento en %)`.
pub type YieldPoint = (NaiveDate, DateTime<Utc>, Decimal);

/// De dónde salen las fotos y la curva. En producción, PostgreSQL.
pub trait PredictionSource: Sync {
    fn snapshot(
        &self,
        venue: &str,
        tag: &str,
        since: DateTime<Utc>,
        until: DateTime<Utc>,
    ) -> impl Future<Output = Result<Vec<PredictionQuoteRow>, String>> + Send;

    fn treasury(
        &self,
        tenor: &str,
        from: NaiveDate,
    ) -> impl Future<Output = Result<Vec<YieldPoint>, String>> + Send;
}

impl PredictionSource for PgStore {
    async fn snapshot(
        &self,
        venue: &str,
        tag: &str,
        since: DateTime<Utc>,
        until: DateTime<Utc>,
    ) -> Result<Vec<PredictionQuoteRow>, String> {
        self.prediction_latest_snapshot(venue, tag, since, until)
            .await
            .map_err(|e| e.to_string())
    }

    async fn treasury(&self, tenor: &str, from: NaiveDate) -> Result<Vec<YieldPoint>, String> {
        self.treasury_yield_points(tenor, from)
            .await
            .map_err(|e| e.to_string())
    }
}

/// `true` si la ruta es de este módulo.
pub fn is_prediction_markets_route(path: &str) -> bool {
    path == ROUTE
}

/// Probabilidad implícita del Sí y cómo se obtuvo (`mid`, `last` o `none`).
fn implied(r: &PredictionQuoteRow, max_spread: Decimal) -> (Option<Decimal>, &'static str) {
    if let (Some(b), Some(a)) = (r.yes_bid, r.yes_ask)
        && a >= b
        && a - b <= max_spread
    {
        return (Some((a + b) / Decimal::TWO), "mid");
    }
    match r.last_price {
        Some(l) => (Some(l), "last"),
        None => (None, "none"),
    }
}

fn dec(d: Decimal) -> String {
    d.round_dp(6).normalize().to_string()
}

#[derive(Debug, Serialize)]
struct StrikeOut {
    market_id: String,
    floor_strike: String,
    yes_bid: Option<String>,
    yes_ask: Option<String>,
    last_price: Option<String>,
    probability_above: Option<String>,
    method: &'static str,
}

#[derive(Debug, Serialize)]
struct BucketOut {
    low: Option<String>,
    high: Option<String>,
    probability: String,
}

#[derive(Debug, Serialize)]
struct FedOut {
    venue: String,
    tag: String,
    event_id: String,
    event_title: String,
    close_time: String,
    retrieved_at: String,
    strikes: Vec<StrikeOut>,
    monotone: bool,
    buckets: Vec<BucketOut>,
}

#[derive(Debug, Serialize)]
struct YieldOut {
    tenor: String,
    ref_date: String,
    yield_pct: String,
    published_at: String,
}

#[derive(Debug, Serialize)]
struct MarketOut {
    market_id: String,
    question: String,
    label: Option<String>,
    probability: Option<String>,
    method: &'static str,
    close_time: Option<String>,
    volume: Option<String>,
}

#[derive(Debug, Serialize)]
struct EventOut {
    venue: String,
    tag: String,
    event_id: String,
    event_title: String,
    retrieved_at: String,
    markets: Vec<MarketOut>,
}

#[derive(Debug, Serialize)]
struct Body {
    as_of: String,
    disclaimer: &'static str,
    max_age_hours: u32,
    max_spread: String,
    fed: Option<FedOut>,
    treasury: Vec<YieldOut>,
    events: Vec<EventOut>,
}

/// La próxima reunión (el evento «Above X%» que cierra primero después de `now`).
fn fed(
    rows: &[PredictionQuoteRow],
    cfg: &PredictionMarketsConfig,
    now: DateTime<Utc>,
) -> Option<FedOut> {
    let next = rows
        .iter()
        .filter(|r| r.strike_type.as_deref() == Some("greater") && r.floor_strike.is_some())
        .filter_map(|r| r.close_time.filter(|c| *c > now).map(|c| (c, r)))
        .min_by_key(|(c, _)| *c)?;
    let (close, event) = (next.0, next.1.event_id.clone());
    let mut strikes: Vec<&PredictionQuoteRow> = rows
        .iter()
        .filter(|r| r.event_id == event && r.strike_type.as_deref() == Some("greater"))
        .filter(|r| r.floor_strike.is_some())
        .collect();
    strikes.sort_by_key(|r| r.floor_strike);
    let probs: Vec<(Decimal, Option<Decimal>, &'static str)> = strikes
        .iter()
        .map(|r| {
            let (p, m) = implied(r, cfg.max_spread);
            (r.floor_strike.unwrap_or_default(), p, m)
        })
        .collect();
    let all: Option<Vec<(Decimal, Decimal)>> =
        probs.iter().map(|(k, p, _)| p.map(|p| (*k, p))).collect();
    let monotone = all
        .as_ref()
        .is_some_and(|v| !v.is_empty() && v.windows(2).all(|w| w[1].1 <= w[0].1));
    let buckets = match (monotone, all) {
        (true, Some(v)) => {
            let mut out = vec![BucketOut {
                low: None,
                high: Some(dec(v[0].0)),
                probability: dec(Decimal::ONE - v[0].1),
            }];
            out.extend(v.windows(2).map(|w| BucketOut {
                low: Some(dec(w[0].0)),
                high: Some(dec(w[1].0)),
                probability: dec(w[0].1 - w[1].1),
            }));
            let last = v[v.len() - 1];
            out.push(BucketOut {
                low: Some(dec(last.0)),
                high: None,
                probability: dec(last.1),
            });
            out
        }
        _ => Vec::new(),
    };
    let first = strikes.first()?;
    Some(FedOut {
        venue: cfg.fed.venue.clone(),
        tag: cfg.fed.tag.clone(),
        event_id: event,
        event_title: first.event_title.clone(),
        close_time: utc_secs(close),
        retrieved_at: utc_secs(first.retrieved_at),
        strikes: strikes
            .iter()
            .zip(&probs)
            .map(|(r, (k, p, m))| StrikeOut {
                market_id: r.market_id.clone(),
                floor_strike: dec(*k),
                yes_bid: r.yes_bid.map(dec),
                yes_ask: r.yes_ask.map(dec),
                last_price: r.last_price.map(dec),
                probability_above: p.map(dec),
                method: m,
            })
            .collect(),
        monotone,
        buckets,
    })
}

fn events(
    rows: Vec<PredictionQuoteRow>,
    feed: &EventFeed,
    cfg: &PredictionMarketsConfig,
) -> Vec<(Decimal, EventOut)> {
    let mut by: BTreeMap<String, Vec<PredictionQuoteRow>> = BTreeMap::new();
    for r in rows {
        by.entry(r.event_id.clone()).or_default().push(r);
    }
    by.into_iter()
        .map(|(event_id, ms)| {
            let vol: Decimal = ms.iter().filter_map(|m| m.volume).sum();
            let out = EventOut {
                venue: feed.venue.clone(),
                tag: feed.tag.clone(),
                event_id,
                event_title: ms[0].event_title.clone(),
                retrieved_at: utc_secs(ms[0].retrieved_at),
                markets: ms
                    .iter()
                    .map(|m| {
                        let (p, method) = implied(m, cfg.max_spread);
                        MarketOut {
                            market_id: m.market_id.clone(),
                            question: m.question.clone(),
                            label: m.label.clone(),
                            probability: p.map(dec),
                            method,
                            close_time: m.close_time.map(utc_secs),
                            volume: m.volume.map(dec),
                        }
                    })
                    .collect(),
            };
            (vol, out)
        })
        .collect()
}

/// Atiende `/api/v1/prediction-markets`. Solo `GET`, sin parámetros.
pub async fn respond_prediction_markets<S: PredictionSource>(
    source: &S,
    cfg: &PredictionMarketsConfig,
    method: &str,
    path: &str,
    now: DateTime<Utc>,
) -> Reply {
    if !is_prediction_markets_route(path) {
        return text(404, "ruta desconocida");
    }
    if method != "GET" {
        return text(
            405,
            "solo GET: los mercados de predicción son de solo lectura",
        );
    }
    let since = now - TimeDelta::hours(i64::from(cfg.max_age_hours));
    // Defensa extra: nunca una foto leída después de la hora del pedido.
    let fresh = |v: Vec<PredictionQuoteRow>| -> Vec<PredictionQuoteRow> {
        v.into_iter()
            .filter(|r| r.retrieved_at > since && r.retrieved_at <= now)
            .collect()
    };
    let fed_rows = match source
        .snapshot(&cfg.fed.venue, &cfg.fed.tag, since, now)
        .await
    {
        Ok(v) => fresh(v),
        Err(e) => {
            eprintln!("gateway: prediction-markets: {e}");
            return text(500, "error interno");
        }
    };
    let mut evs: Vec<(Decimal, EventOut)> = Vec::new();
    for f in &cfg.events {
        match source.snapshot(&f.venue, &f.tag, since, now).await {
            Ok(v) => evs.extend(events(fresh(v), f, cfg)),
            Err(e) => {
                eprintln!("gateway: prediction-markets: {e}");
                return text(500, "error interno");
            }
        }
    }
    // El mismo evento en dos etiquetas: una sola vez (la primera de config).
    let mut seen = std::collections::BTreeSet::new();
    evs.retain(|(_, e)| seen.insert((e.venue.clone(), e.event_id.clone())));
    evs.sort_by_key(|e| std::cmp::Reverse(e.0));
    evs.truncate(cfg.max_events);
    let mut treasury = Vec::new();
    for tenor in &cfg.treasury_tenors {
        let points = match source
            .treasury(tenor, now.date_naive() - TimeDelta::days(30))
            .await
        {
            Ok(p) => p,
            Err(e) => {
                eprintln!("gateway: prediction-markets: tesoro: {e}");
                return text(500, "error interno");
            }
        };
        if let Some((d, at, y)) = points
            .into_iter()
            .filter(|p| p.1 <= now)
            .max_by_key(|p| (p.0, p.1))
        {
            treasury.push(YieldOut {
                tenor: tenor.clone(),
                ref_date: d.to_string(),
                yield_pct: dec(y),
                published_at: utc_secs(at),
            });
        }
    }
    let body = Body {
        as_of: utc_secs(now),
        disclaimer: DISCLAIMER,
        max_age_hours: cfg.max_age_hours,
        max_spread: dec(cfg.max_spread),
        fed: fed(&fed_rows, cfg, now),
        treasury,
        events: evs.into_iter().map(|(_, e)| e).collect(),
    };
    json(&body, "prediction-markets")
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::TimeZone;

    const GATEWAY: &str = include_str!("../../../../config/gateway.toml");
    const CONTRACT: &str =
        include_str!("../../../../contracts/gateway_prediction_markets.v1.schema.json");

    struct Fake {
        rows: Vec<PredictionQuoteRow>,
        yields: Vec<YieldPoint>,
        fail: bool,
    }

    impl PredictionSource for Fake {
        async fn snapshot(
            &self,
            venue: &str,
            tag: &str,
            _s: DateTime<Utc>,
            _u: DateTime<Utc>,
        ) -> Result<Vec<PredictionQuoteRow>, String> {
            if self.fail {
                return Err("sin base".into());
            }
            Ok(self
                .rows
                .iter()
                .filter(|r| r.venue == venue && r.tag == tag)
                .cloned()
                .collect())
        }

        async fn treasury(&self, _t: &str, _f: NaiveDate) -> Result<Vec<YieldPoint>, String> {
            Ok(self.yields.clone())
        }
    }

    fn d(s: &str) -> Decimal {
        Decimal::from_str(s).unwrap()
    }

    fn kalshi(
        event: &str,
        strike: &str,
        bid: &str,
        ask: &str,
        close: DateTime<Utc>,
        at: DateTime<Utc>,
    ) -> PredictionQuoteRow {
        PredictionQuoteRow {
            venue: "kalshi".into(),
            market_id: format!("{event}-T{strike}"),
            event_id: event.into(),
            event_title: "Fed funds rate after Dec 2026 meeting?".into(),
            question: format!("Above {strike}%"),
            label: Some(format!("Above {strike}%")),
            tag: "KXFED".into(),
            strike_type: Some("greater".into()),
            floor_strike: Some(d(strike)),
            cap_strike: None,
            close_time: Some(close),
            yes_bid: Some(d(bid)),
            yes_ask: Some(d(ask)),
            last_price: Some(d("0.5")),
            volume: Some(d("100")),
            retrieved_at: at,
        }
    }

    fn poly(
        id: &str,
        tag: &str,
        event: &str,
        bid: Option<&str>,
        last: &str,
        vol: &str,
        at: DateTime<Utc>,
    ) -> PredictionQuoteRow {
        PredictionQuoteRow {
            venue: "polymarket".into(),
            market_id: id.into(),
            event_id: event.into(),
            event_title: format!("Evento {event}"),
            question: format!("¿Pasa {id}?"),
            label: None,
            tag: tag.into(),
            strike_type: None,
            floor_strike: None,
            cap_strike: None,
            close_time: None,
            yes_bid: bid.map(d),
            yes_ask: bid.map(|b| d(b) + d("0.02")),
            last_price: Some(d(last)),
            volume: Some(d(vol)),
            retrieved_at: at,
        }
    }

    #[test]
    fn config_reads_section_and_rejects_bad() {
        let c = PredictionMarketsConfig::from_toml(GATEWAY).unwrap();
        assert_eq!(c.fed.tag, "KXFED");
        assert_eq!(c.max_spread, d("0.10"));
        let bad = GATEWAY.replace("max_spread = \"0.10\"", "max_spread = \"2\"");
        assert!(PredictionMarketsConfig::from_toml(&bad).is_err());
        let bad = GATEWAY.replace("fed_venue = \"kalshi\"", "fed_venue = \"polymarket\"");
        assert!(PredictionMarketsConfig::from_toml(&bad).is_err());
        let bad = GATEWAY.replace("\"1M\", \"3M\"", "\"1M\", \"9M\"");
        assert!(PredictionMarketsConfig::from_toml(&bad).is_err());
    }

    #[tokio::test]
    async fn next_fed_meeting_buckets_events_and_contract() {
        let now = Utc.with_ymd_and_hms(2026, 12, 1, 18, 0, 0).unwrap();
        let at = now - TimeDelta::minutes(20);
        let dec9 = Utc.with_ymd_and_hms(2026, 12, 9, 18, 55, 0).unwrap();
        let jan = Utc.with_ymd_and_hms(2027, 1, 27, 18, 55, 0).unwrap();
        let rows = vec![
            kalshi("KXFED-26DEC", "4.25", "0.90", "0.92", dec9, at),
            kalshi("KXFED-26DEC", "4.00", "0.97", "0.99", dec9, at),
            kalshi("KXFED-26DEC", "4.50", "0.01", "0.03", dec9, at),
            // Otra reunión (enero): no es la próxima.
            kalshi("KXFED-27JAN", "4.25", "0.70", "0.72", jan, at),
            poly("1", "geopolitics", "e-a", Some("0.30"), "0.31", "50", at),
            poly("2", "geopolitics", "e-b", None, "0.80", "900", at),
            poly("1", "fed-rates", "e-a", Some("0.30"), "0.31", "50", at),
            // Foto del futuro: no cuenta.
            poly(
                "3",
                "geopolitics",
                "e-c",
                None,
                "0.5",
                "99999",
                now + TimeDelta::minutes(1),
            ),
        ];
        let yields = vec![
            (
                NaiveDate::from_ymd_opt(2026, 11, 27).unwrap(),
                at - TimeDelta::days(4),
                d("4.31"),
            ),
            (
                NaiveDate::from_ymd_opt(2026, 11, 30).unwrap(),
                at - TimeDelta::hours(20),
                d("4.30"),
            ),
            (
                NaiveDate::from_ymd_opt(2026, 12, 1).unwrap(),
                now + TimeDelta::hours(3),
                d("9.99"),
            ),
        ];
        let cfg = PredictionMarketsConfig::from_toml(GATEWAY).unwrap();
        let src = Fake {
            rows,
            yields,
            fail: false,
        };
        let r = respond_prediction_markets(&src, &cfg, "GET", ROUTE, now).await;
        assert_eq!(r.status, 200);
        let v: serde_json::Value = serde_json::from_str(&r.body).unwrap();
        let schema = jsonschema::validator_for(&serde_json::from_str(CONTRACT).unwrap()).unwrap();
        let errors: Vec<String> = schema.iter_errors(&v).map(|e| e.to_string()).collect();
        assert!(
            errors.is_empty(),
            "no valida contra gateway_prediction_markets.v1: {errors:?}"
        );
        let fed = &v["fed"];
        assert_eq!(fed["event_id"], "KXFED-26DEC");
        let strikes = fed["strikes"].as_array().unwrap();
        assert_eq!(strikes.len(), 3);
        assert_eq!(strikes[0]["floor_strike"], "4");
        assert_eq!(strikes[0]["probability_above"], "0.98");
        assert_eq!(strikes[1]["probability_above"], "0.91");
        assert_eq!(strikes[2]["method"], "mid");
        assert_eq!(strikes[2]["probability_above"], "0.02");
        assert_eq!(fed["monotone"], true);
        let b = fed["buckets"].as_array().unwrap();
        assert_eq!(b.len(), 4);
        assert_eq!(b[0]["probability"], "0.02");
        assert!(b[0]["low"].is_null());
        assert_eq!(b[1]["probability"], "0.07");
        assert_eq!(b[2]["probability"], "0.89");
        assert_eq!(b[3]["probability"], "0.02");
        assert!(b[3]["high"].is_null());
        // El Tesoro: el último publicado hasta ahora, no el del futuro.
        assert_eq!(v["treasury"][0]["yield_pct"], "4.3");
        // Eventos: por volumen, sin repetir, sin la foto del futuro.
        let evs = v["events"].as_array().unwrap();
        assert_eq!(evs.len(), 2);
        assert_eq!(evs[0]["event_id"], "e-b");
        assert_eq!(evs[0]["markets"][0]["method"], "last");
        assert_eq!(evs[1]["markets"][0]["probability"], "0.31");
    }

    #[tokio::test]
    async fn not_monotone_has_no_buckets_and_routes_are_strict() {
        let now = Utc::now();
        let at = now - TimeDelta::minutes(5);
        let close = now + TimeDelta::days(3);
        let cfg = PredictionMarketsConfig::from_toml(GATEWAY).unwrap();
        let rows = vec![
            kalshi("E", "4.00", "0.40", "0.42", close, at),
            kalshi("E", "4.25", "0.60", "0.62", close, at),
        ];
        let src = Fake {
            rows,
            yields: vec![],
            fail: false,
        };
        let r = respond_prediction_markets(&src, &cfg, "GET", ROUTE, now).await;
        let v: serde_json::Value = serde_json::from_str(&r.body).unwrap();
        assert_eq!(v["fed"]["monotone"], false);
        assert!(v["fed"]["buckets"].as_array().unwrap().is_empty());
        let empty = Fake {
            rows: vec![],
            yields: vec![],
            fail: false,
        };
        let r = respond_prediction_markets(&empty, &cfg, "GET", ROUTE, now).await;
        let v: serde_json::Value = serde_json::from_str(&r.body).unwrap();
        assert!(v["fed"].is_null());
        let fail = Fake {
            rows: vec![],
            yields: vec![],
            fail: true,
        };
        assert_eq!(
            respond_prediction_markets(&fail, &cfg, "GET", ROUTE, now)
                .await
                .status,
            500
        );
        assert_eq!(
            respond_prediction_markets(&empty, &cfg, "POST", ROUTE, now)
                .await
                .status,
            405
        );
        assert_eq!(
            respond_prediction_markets(&empty, &cfg, "GET", "/api/v1/x", now)
                .await
                .status,
            404
        );
    }
}
