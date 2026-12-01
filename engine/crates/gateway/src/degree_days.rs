//! Grados-día de NOAA CPC contra su normal para el panel de Energía (#1130, ADR 0027), **solo
//! lectura**:
//!
//! | Ruta | Contrato |
//! |---|---|
//! | `GET /api/v1/degree-days` | `gateway_degree_days.v1` |
//!
//! Lee `degree_days` (la escribe Python, `cfds_intel.degree_days`): de cada día, la última versión
//! con `available_at ≤` hora del pedido (§5b). Suma por semana de **sábado a viernes**, la misma
//! semana que los inventarios de la EIA, y resta la normal de los mismos días: cálculo nuestro, no
//! dato de NOAA. Una semana con días faltantes sale con `complete: false`. No es una señal.

use std::collections::BTreeMap;
use std::future::Future;

use cfds_storage::{DegreeDayRow, PgStore};
use chrono::{DateTime, Datelike, NaiveDate, TimeDelta, Utc, Weekday};
use rust_decimal::Decimal;
use serde::{Deserialize, Serialize};

use crate::{Reply, json, text, utc_secs};

const ROUTE: &str = "/api/v1/degree-days";
const SOURCE: &str = "NOAA Climate Prediction Center (datos diarios preliminares)";
const NOTE: &str = "Grados-día ponderados por población (°F·día). La diferencia contra la normal \
es cálculo nuestro, sumando los mismos días. Normales de un período fijo, que no reflejan el \
calentamiento más reciente. Contexto, no una señal.";

/// `[degree_days]` de `config/gateway.toml`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DegreeDaysConfig {
    pub region: String,
    pub weeks: u32,
    pub days: u32,
}

impl DegreeDaysConfig {
    pub fn from_toml(gateway: &str) -> Result<Self, String> {
        #[derive(Deserialize)]
        struct Raw {
            degree_days: RawSection,
        }
        #[derive(Deserialize)]
        #[serde(deny_unknown_fields)]
        struct RawSection {
            region: String,
            weeks: u32,
            days: u32,
        }
        let r = toml::from_str::<Raw>(gateway)
            .map_err(|e| e.to_string())?
            .degree_days;
        let ok_region = r.region == "CONUS"
            || matches!(
                r.region.as_str(),
                "1" | "2" | "3" | "4" | "5" | "6" | "7" | "8" | "9"
            );
        if !ok_region {
            return Err("degree_days.region: CONUS o 1 a 9".into());
        }
        if !(1..=104).contains(&r.weeks) || !(1..=366).contains(&r.days) {
            return Err("degree_days: weeks entre 1 y 104, days entre 1 y 366".into());
        }
        Ok(Self {
            region: r.region,
            weeks: r.weeks,
            days: r.days,
        })
    }
}

/// De dónde salen los días. En producción, PostgreSQL.
pub trait DegreeDaysSource: Sync {
    fn between(
        &self,
        region: &str,
        from: NaiveDate,
        to: NaiveDate,
        at: DateTime<Utc>,
    ) -> impl Future<Output = Result<Vec<DegreeDayRow>, String>> + Send;
}

impl DegreeDaysSource for PgStore {
    async fn between(
        &self,
        region: &str,
        from: NaiveDate,
        to: NaiveDate,
        at: DateTime<Utc>,
    ) -> Result<Vec<DegreeDayRow>, String> {
        self.degree_days_between(region, from, to, at)
            .await
            .map_err(|e| e.to_string())
    }
}

/// `true` si la ruta es de este módulo.
pub fn is_degree_days_route(path: &str) -> bool {
    path == ROUTE
}

#[derive(Debug, Default, Clone, Copy)]
struct Pair {
    value: Decimal,
    normal: Decimal,
}

#[derive(Debug, Serialize)]
struct DayOut {
    date: String,
    hdd: Option<String>,
    hdd_normal: Option<String>,
    cdd: Option<String>,
    cdd_normal: Option<String>,
}

#[derive(Debug, Serialize)]
struct WeekOut {
    week_end: String,
    days_hdd: u32,
    days_cdd: u32,
    complete: bool,
    hdd: String,
    hdd_normal: String,
    hdd_vs_normal: String,
    cdd: String,
    cdd_normal: String,
    cdd_vs_normal: String,
}

#[derive(Debug, Serialize)]
struct Body {
    as_of: String,
    region: String,
    normals_period: Option<String>,
    source: &'static str,
    note: &'static str,
    last_available_at: Option<String>,
    weeks: Vec<WeekOut>,
    days: Vec<DayOut>,
}

fn dec(d: Decimal) -> String {
    d.normalize().to_string()
}

/// El viernes que cierra la semana (sábado a viernes) de `d`.
fn week_end(d: NaiveDate) -> NaiveDate {
    let back = (d.weekday().num_days_from_monday() + 7 - Weekday::Sat.num_days_from_monday()) % 7;
    d - TimeDelta::days(i64::from(back)) + TimeDelta::days(6)
}

fn build(
    rows: &[DegreeDayRow],
    cfg: &DegreeDaysConfig,
    today: NaiveDate,
) -> (Vec<WeekOut>, Vec<DayOut>) {
    let mut by_day: BTreeMap<NaiveDate, (Option<Pair>, Option<Pair>)> = BTreeMap::new();
    for r in rows {
        let e = by_day.entry(r.date).or_default();
        let p = Some(Pair {
            value: r.value,
            normal: r.normal,
        });
        match r.kind.as_str() {
            "hdd" => e.0 = p,
            "cdd" => e.1 = p,
            _ => {}
        }
    }
    let last_end = week_end(today);
    let first_end = last_end - TimeDelta::weeks(i64::from(cfg.weeks) - 1);
    let mut weeks = Vec::new();
    let mut end = first_end;
    while end <= last_end {
        let start = end - TimeDelta::days(6);
        let (mut h, mut c, mut nh, mut nc) = (Pair::default(), Pair::default(), 0u32, 0u32);
        for (_, (hd, cd)) in by_day.range(start..=end) {
            if let Some(p) = hd {
                h.value += p.value;
                h.normal += p.normal;
                nh += 1;
            }
            if let Some(p) = cd {
                c.value += p.value;
                c.normal += p.normal;
                nc += 1;
            }
        }
        weeks.push(WeekOut {
            week_end: end.to_string(),
            days_hdd: nh,
            days_cdd: nc,
            complete: nh == 7 && nc == 7,
            hdd: dec(h.value),
            hdd_normal: dec(h.normal),
            hdd_vs_normal: dec(h.value - h.normal),
            cdd: dec(c.value),
            cdd_normal: dec(c.normal),
            cdd_vs_normal: dec(c.value - c.normal),
        });
        end += TimeDelta::weeks(1);
    }
    let since = today - TimeDelta::days(i64::from(cfg.days));
    let days = by_day
        .range(since..)
        .map(|(d, (h, c))| DayOut {
            date: d.to_string(),
            hdd: h.map(|p| dec(p.value)),
            hdd_normal: h.map(|p| dec(p.normal)),
            cdd: c.map(|p| dec(p.value)),
            cdd_normal: c.map(|p| dec(p.normal)),
        })
        .collect();
    (weeks, days)
}

/// Atiende `/api/v1/degree-days`. Solo `GET`, sin parámetros.
pub async fn respond_degree_days<S: DegreeDaysSource>(
    source: &S,
    cfg: &DegreeDaysConfig,
    method: &str,
    path: &str,
    now: DateTime<Utc>,
) -> Reply {
    if !is_degree_days_route(path) {
        return text(404, "ruta desconocida");
    }
    if method != "GET" {
        return text(405, "solo GET: los grados-día son de solo lectura");
    }
    let today = now.date_naive();
    let from = (week_end(today) - TimeDelta::weeks(i64::from(cfg.weeks)))
        .min(today - TimeDelta::days(i64::from(cfg.days)));
    let rows = match source.between(&cfg.region, from, today, now).await {
        // Defensa extra: nunca un valor leído después de la hora del pedido.
        Ok(r) => r
            .into_iter()
            .filter(|r| r.available_at <= now)
            .collect::<Vec<_>>(),
        Err(e) => {
            eprintln!("gateway: degree-days: {e}");
            return text(500, "error interno");
        }
    };
    let (weeks, days) = build(&rows, cfg, today);
    let body = Body {
        as_of: utc_secs(now),
        region: cfg.region.clone(),
        normals_period: rows.first().map(|r| r.normals_period.clone()),
        source: SOURCE,
        note: NOTE,
        last_available_at: rows.iter().map(|r| r.available_at).max().map(utc_secs),
        weeks,
        days,
    };
    json(&body, "degree-days")
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::TimeZone;

    const GATEWAY: &str = include_str!("../../../../config/gateway.toml");
    const CONTRACT: &str = include_str!("../../../../contracts/gateway_degree_days.v1.schema.json");

    struct Fake(Vec<DegreeDayRow>, bool);

    impl DegreeDaysSource for Fake {
        async fn between(
            &self,
            _r: &str,
            _f: NaiveDate,
            _t: NaiveDate,
            _at: DateTime<Utc>,
        ) -> Result<Vec<DegreeDayRow>, String> {
            if self.1 {
                return Err("sin base".into());
            }
            Ok(self.0.clone())
        }
    }

    fn row(kind: &str, d: NaiveDate, v: i64, n: i64, at: DateTime<Utc>) -> DegreeDayRow {
        DegreeDayRow {
            kind: kind.into(),
            date: d,
            value: Decimal::new(v, 0),
            normal: Decimal::new(n, 0),
            normals_period: "1981-2010".into(),
            available_at: at,
        }
    }

    #[test]
    fn config_and_week_end() {
        let c = DegreeDaysConfig::from_toml(GATEWAY).unwrap();
        assert_eq!(c.region, "CONUS");
        assert!(
            DegreeDaysConfig::from_toml("[degree_days]\nregion = \"X\"\nweeks = 4\ndays = 7\n")
                .is_err()
        );
        assert!(
            DegreeDaysConfig::from_toml("[degree_days]\nregion = \"1\"\nweeks = 0\ndays = 7\n")
                .is_err()
        );
        // Viernes 27-11-2026 cierra la semana del sábado 21 al viernes 27.
        let fri = NaiveDate::from_ymd_opt(2026, 11, 27).unwrap();
        for d in 21..=27 {
            assert_eq!(week_end(NaiveDate::from_ymd_opt(2026, 11, d).unwrap()), fri);
        }
        assert_eq!(
            week_end(NaiveDate::from_ymd_opt(2026, 11, 28).unwrap()),
            NaiveDate::from_ymd_opt(2026, 12, 4).unwrap()
        );
    }

    #[tokio::test]
    async fn sums_weeks_against_normal_and_matches_contract() {
        let now = Utc.with_ymd_and_hms(2026, 12, 1, 12, 0, 0).unwrap();
        let read = now - TimeDelta::hours(3);
        let cfg = DegreeDaysConfig::from_toml(GATEWAY).unwrap();
        let mut rows = Vec::new();
        // Semana completa del 21 al 27-11 (HDD 30 contra normal 25, CDD 0 contra 1).
        for d in 21..=27 {
            let day = NaiveDate::from_ymd_opt(2026, 11, d).unwrap();
            rows.push(row("hdd", day, 30, 25, read));
            rows.push(row("cdd", day, 0, 1, read));
        }
        // Semana en curso: solo el 28 y el 29.
        for d in 28..=29 {
            let day = NaiveDate::from_ymd_opt(2026, 11, d).unwrap();
            rows.push(row("hdd", day, 20, 26, read));
        }
        // Un valor leído después de la hora del pedido no cuenta (§5b).
        rows.push(row(
            "cdd",
            NaiveDate::from_ymd_opt(2026, 11, 29).unwrap(),
            9,
            0,
            now + TimeDelta::minutes(1),
        ));
        let r = respond_degree_days(&Fake(rows, false), &cfg, "GET", ROUTE, now).await;
        assert_eq!(r.status, 200);
        let v: serde_json::Value = serde_json::from_str(&r.body).unwrap();
        let schema = jsonschema::validator_for(&serde_json::from_str(CONTRACT).unwrap()).unwrap();
        let errors: Vec<String> = schema.iter_errors(&v).map(|e| e.to_string()).collect();
        assert!(
            errors.is_empty(),
            "no valida contra gateway_degree_days.v1: {errors:?}"
        );
        let weeks = v["weeks"].as_array().unwrap();
        assert_eq!(weeks.len(), cfg.weeks as usize);
        let full = &weeks[weeks.len() - 2];
        assert_eq!(full["week_end"], "2026-11-27");
        assert_eq!(full["complete"], true);
        assert_eq!(full["hdd"], "210");
        assert_eq!(full["hdd_vs_normal"], "35");
        assert_eq!(full["cdd_vs_normal"], "-7");
        let cur = &weeks[weeks.len() - 1];
        assert_eq!(cur["week_end"], "2026-12-04");
        assert_eq!(cur["complete"], false);
        assert_eq!(cur["days_hdd"], 2);
        assert_eq!(cur["days_cdd"], 0);
        assert_eq!(cur["hdd_vs_normal"], "-12");
        let last = v["days"].as_array().unwrap().last().unwrap().clone();
        assert_eq!(last["date"], "2026-11-29");
        assert!(last["cdd"].is_null());
        assert_eq!(v["normals_period"], "1981-2010");
    }

    #[tokio::test]
    async fn empty_errors_and_routes() {
        let now = Utc::now();
        let cfg = DegreeDaysConfig::from_toml(GATEWAY).unwrap();
        let r = respond_degree_days(&Fake(vec![], false), &cfg, "GET", ROUTE, now).await;
        let v: serde_json::Value = serde_json::from_str(&r.body).unwrap();
        assert!(v["normals_period"].is_null() && v["days"].as_array().unwrap().is_empty());
        assert_eq!(
            respond_degree_days(&Fake(vec![], true), &cfg, "GET", ROUTE, now)
                .await
                .status,
            500
        );
        assert_eq!(
            respond_degree_days(&Fake(vec![], false), &cfg, "POST", ROUTE, now)
                .await
                .status,
            405
        );
        assert_eq!(
            respond_degree_days(&Fake(vec![], false), &cfg, "GET", "/api/v1/x", now)
                .await
                .status,
            404
        );
    }
}
