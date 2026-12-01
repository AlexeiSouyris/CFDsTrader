//! Estudios descriptivos de la vista Estudios (#1031), **solo lectura**:
//!
//! | Ruta | Contrato |
//! |---|---|
//! | `GET /api/v1/analytics/seasonality` | `gateway_seasonality.v1` (#1037) |
//! | `GET /api/v1/analytics/event-study` | `gateway_event_study.v1` (#1038) |
//! | `GET /api/v1/analytics/correlation` | `gateway_correlation.v1` (#1039) |
//!
//! El cálculo vive en `cfds_analytics` (funciones puras); acá solo se lee de PostgreSQL y se
//! serializa. Sin mirar el futuro: de la EIA sale lo leído hasta la hora del pedido
//! (`retrieved_at ≤ ahora`) y de las velas diarias, solo las cerradas (`end ≤ ahora`). Es
//! descriptivo, no es un pronóstico ni una señal. El estudio de evento solo lee lo publicado y
//! las velas cerradas **antes del inicio del fuera de muestra** (`[event_study] oos_from`), y se
//! guarda `cache_minutes` en memoria.

use std::future::Future;
use std::str::FromStr;

use cfds_analytics::correlation::{
    self, CorrelationConfig, Obs, PairStudy, SeriesSource, SeriesSpec,
};
use cfds_analytics::event_study::{
    self, Aggregate, Bar, EiaFirst, Event, EventStudyConfig, FomcNovelty, Side,
};
use cfds_analytics::seasonality::{
    self, DailyClose, EiaBand, MonthReturn, MonthStat, SeasonalityConfig, WeekValue,
};
use cfds_core::{CalendarEstimate, InstrumentId, ReleaseActual, Timeframe};
use cfds_market_data::surprise::{SurpriseConfig, surprise};
use cfds_storage::{EiaValueRow, PgStore};
use chrono::{DateTime, Datelike, NaiveDate, TimeDelta, Utc};
use rust_decimal::Decimal;
use serde::{Deserialize, Serialize};
use tokio::sync::Mutex;

use crate::energy::EiaSeries;
use crate::{Reply, json, text, utc_secs as utc};

const PREFIX: &str = "/api/v1/analytics/";
const SEASONALITY: &str = "/api/v1/analytics/seasonality";
const EIA_SOURCE: &str = "U.S. Energy Information Administration";
const LABEL: &str = "descriptivo, no es un pronóstico";
const EVENT_STUDY: &str = "/api/v1/analytics/event-study";
const EVENT_LABEL: &str = "descriptivo, no es una prueba de hipótesis";
const CORRELATION: &str = "/api/v1/analytics/correlation";
const CORRELATION_LABEL: &str = "descriptivo, no es una señal";

/// `config/analytics.toml` y las series de `config/eia.toml`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AnalyticsConfig {
    pub seasonality: SeasonalityConfig,
    pub event_study: EventStudyConfig,
    pub correlation: CorrelationConfig,
    /// `[[surprise]]` de `config/calendar_surprise.toml`: qué eventos del calendario tienen sorpresa.
    pub surprise: SurpriseConfig,
    pub eia_series: Vec<EiaSeries>,
}

impl AnalyticsConfig {
    pub fn from_toml(analytics: &str, eia: &str, calendar_surprise: &str) -> Result<Self, String> {
        #[derive(Deserialize)]
        struct RawEia {
            series: Vec<EiaSeries>,
        }
        let eia_series = toml::from_str::<RawEia>(eia)
            .map_err(|e| format!("config/eia.toml: {e}"))?
            .series;
        Ok(Self {
            seasonality: SeasonalityConfig::from_toml(analytics).map_err(|e| e.to_string())?,
            event_study: EventStudyConfig::from_toml(analytics).map_err(|e| e.to_string())?,
            correlation: CorrelationConfig::from_toml(analytics).map_err(|e| e.to_string())?,
            surprise: SurpriseConfig::from_toml(calendar_surprise).map_err(|e| e.to_string())?,
            eia_series,
        })
    }
}

/// De dónde salen los datos. En producción, PostgreSQL.
pub trait AnalyticsSource: Sync {
    /// Las últimas `weeks` semanas de cada serie, con la última lectura hecha hasta `at`.
    fn eia_weeks(
        &self,
        series_ids: &[String],
        at: DateTime<Utc>,
        weeks: u32,
    ) -> impl Future<Output = Result<Vec<EiaValueRow>, String>> + Send;

    /// Cierres diarios de un instrumento con día en `[from, to)`.
    fn daily_closes(
        &self,
        instrument: &InstrumentId,
        from: NaiveDate,
        to: NaiveDate,
    ) -> impl Future<Output = Result<Vec<DailyClose>, String>> + Send;

    /// Primeros datos de una serie de la EIA publicados antes de `until`.
    fn eia_first(
        &self,
        series_id: &str,
        until: DateTime<Utc>,
    ) -> impl Future<Output = Result<Vec<(NaiveDate, Decimal, DateTime<Utc>)>, String>> + Send;

    /// Instantáneas del calendario y datos reales oficiales anteriores a `until`.
    fn calendar(
        &self,
        until: DateTime<Utc>,
    ) -> impl Future<Output = Result<(Vec<CalendarEstimate>, Vec<ReleaseActual>), String>> + Send;

    /// Novedad del FOMC (`available_at`, valor) de un método, disponible antes de `until`.
    fn fomc(
        &self,
        method: &str,
        version: &str,
        until: DateTime<Utc>,
    ) -> impl Future<Output = Result<Vec<(DateTime<Utc>, Decimal)>, String>> + Send;

    /// Velas de 1h de `source` para el CFD `instrument`, con inicio en `[from, to)`.
    fn hourly_bars(
        &self,
        source: &str,
        instrument: &InstrumentId,
        from: DateTime<Utc>,
        to: DateTime<Utc>,
    ) -> impl Future<Output = Result<Vec<Bar>, String>> + Send;

    /// Observaciones diarias de una serie de `[[correlation.series]]` desde el día `from`.
    fn daily_series(
        &self,
        spec: &SeriesSpec,
        from: NaiveDate,
    ) -> impl Future<Output = Result<Vec<Obs>, String>> + Send;
}

impl AnalyticsSource for PgStore {
    async fn eia_weeks(
        &self,
        series_ids: &[String],
        at: DateTime<Utc>,
        weeks: u32,
    ) -> Result<Vec<EiaValueRow>, String> {
        self.eia_latest_weeks(series_ids, at, weeks)
            .await
            .map_err(|e| e.to_string())
    }

    async fn daily_closes(
        &self,
        instrument: &InstrumentId,
        from: NaiveDate,
        to: NaiveDate,
    ) -> Result<Vec<DailyClose>, String> {
        Ok(self
            .daily_candles(instrument, from, to)
            .await
            .map_err(|e| e.to_string())?
            .into_iter()
            .map(|c| DailyClose {
                day: c.day,
                end: c.end,
                close: c.close,
            })
            .collect())
    }

    async fn eia_first(
        &self,
        series_id: &str,
        until: DateTime<Utc>,
    ) -> Result<Vec<(NaiveDate, Decimal, DateTime<Utc>)>, String> {
        self.eia_first_values(series_id, until)
            .await
            .map_err(|e| e.to_string())
    }

    async fn calendar(
        &self,
        until: DateTime<Utc>,
    ) -> Result<(Vec<CalendarEstimate>, Vec<ReleaseActual>), String> {
        let e = self.calendar_estimates_before(until).await;
        let a = self.release_actuals_before(until).await;
        Ok((e.map_err(|e| e.to_string())?, a.map_err(|e| e.to_string())?))
    }

    async fn fomc(
        &self,
        method: &str,
        version: &str,
        until: DateTime<Utc>,
    ) -> Result<Vec<(DateTime<Utc>, Decimal)>, String> {
        self.fomc_novelty_before(method, version, until)
            .await
            .map_err(|e| e.to_string())
    }

    async fn hourly_bars(
        &self,
        source: &str,
        instrument: &InstrumentId,
        from: DateTime<Utc>,
        to: DateTime<Utc>,
    ) -> Result<Vec<Bar>, String> {
        Ok(self
            .futures_candles(source, instrument, Timeframe::H1, from, to)
            .await
            .map_err(|e| e.to_string())?
            .into_iter()
            .map(|c| Bar {
                end: c.end(),
                close: c.close,
            })
            .collect())
    }

    async fn daily_series(&self, spec: &SeriesSpec, from: NaiveDate) -> Result<Vec<Obs>, String> {
        let e = |e: cfds_storage::StorageError| e.to_string();
        let points = match spec.source {
            SeriesSource::DailyCandles => {
                let inst = InstrumentId::from_str(&spec.key).map_err(|x| x.to_string())?;
                // Hasta el final: lo no cerrado lo filtra `daily_changes` (`end ≤ as_of`).
                let to = NaiveDate::from_ymd_opt(9999, 12, 31).unwrap_or(NaiveDate::MAX);
                return Ok(self
                    .daily_candles(&inst, from, to)
                    .await
                    .map_err(e)?
                    .into_iter()
                    .map(|c| Obs {
                        date: c.day,
                        available_at: c.end,
                        value: c.close,
                    })
                    .collect());
            }
            SeriesSource::FuturesDaily => self.futures_daily_closes(&spec.key, from).await,
            SeriesSource::VixDaily => self.vix_daily_points(from).await,
            SeriesSource::TreasuryYields => self.treasury_yield_points(&spec.key, from).await,
        };
        Ok(points
            .map_err(e)?
            .into_iter()
            .map(|(date, available_at, value)| Obs {
                date,
                available_at,
                value,
            })
            .collect())
    }
}

/// Respuestas guardadas en memoria (`cache_minutes` de cada estudio).
#[derive(Debug, Default)]
pub struct AnalyticsCache {
    event_study: Mutex<Option<(DateTime<Utc>, Reply)>>,
    correlation: Mutex<Option<(DateTime<Utc>, Reply)>>,
}

/// `true` si la ruta es de este módulo.
pub fn is_analytics_route(path: &str) -> bool {
    path.starts_with(PREFIX)
}

fn dec(d: Decimal) -> String {
    d.normalize().to_string()
}

#[derive(Debug, Serialize)]
struct Seasonality {
    as_of: String,
    label: &'static str,
    eia: EiaOut,
    monthly: MonthlyOut,
}

#[derive(Debug, Serialize)]
struct EiaOut {
    source: &'static str,
    band_years: u32,
    series: Vec<EiaSeriesOut>,
}

#[derive(Debug, Serialize)]
struct EiaSeriesOut {
    series_id: String,
    title: String,
    unit: String,
    year: Option<i32>,
    band_from: Option<i32>,
    band_to: Option<i32>,
    weeks: Vec<WeekOut>,
}

#[derive(Debug, Serialize)]
struct WeekOut {
    week: u32,
    period_end: Option<String>,
    value: Option<String>,
    min: Option<String>,
    max: Option<String>,
    avg: Option<String>,
    years: u32,
}

#[derive(Debug, Serialize)]
struct MonthlyOut {
    years: u32,
    instruments: Vec<InstrumentOut>,
}

#[derive(Debug, Serialize)]
struct InstrumentOut {
    instrument_id: String,
    rows: Vec<YearRow>,
    stats: Vec<StatOut>,
}

#[derive(Debug, Serialize)]
struct YearRow {
    year: i32,
    /// Enero a diciembre: retorno en % o `null`.
    months: Vec<Option<String>>,
}

#[derive(Debug, Serialize)]
struct StatOut {
    month: u32,
    n: u32,
    mean: Option<String>,
    positive: u32,
}

fn eia_out(s: &EiaSeries, band: Option<EiaBand>) -> EiaSeriesOut {
    let (year, band_from, band_to, weeks) = match band {
        None => (None, None, None, vec![]),
        Some(b) => (
            Some(b.year),
            Some(b.band_from),
            Some(b.band_to),
            b.weeks
                .into_iter()
                .map(|w| WeekOut {
                    week: w.week,
                    period_end: w.current.as_ref().map(|c| c.period_end.to_string()),
                    value: w.current.map(|c| dec(c.value)),
                    min: w.min.map(dec),
                    max: w.max.map(dec),
                    avg: w.avg.map(dec),
                    years: w.years,
                })
                .collect(),
        ),
    };
    EiaSeriesOut {
        series_id: s.id.clone(),
        title: s.title.clone(),
        unit: s.unit.clone(),
        year,
        band_from,
        band_to,
        weeks,
    }
}

fn instrument_out(id: &str, returns: &[MonthReturn], stats: Vec<MonthStat>) -> InstrumentOut {
    let mut years: Vec<i32> = returns.iter().map(|r| r.year).collect();
    years.dedup();
    InstrumentOut {
        instrument_id: id.to_owned(),
        rows: years
            .into_iter()
            .rev()
            .map(|year| YearRow {
                year,
                months: (1..=12)
                    .map(|m| {
                        returns
                            .iter()
                            .find(|r| r.year == year && r.month == m)
                            .map(|r| dec(r.pct))
                    })
                    .collect(),
            })
            .collect(),
        stats: stats
            .into_iter()
            .map(|s| StatOut {
                month: s.month,
                n: s.n,
                mean: s.mean.map(dec),
                positive: s.positive,
            })
            .collect(),
    }
}

async fn seasonality_reply<S: AnalyticsSource>(
    source: &S,
    cfg: &AnalyticsConfig,
    now: DateTime<Utc>,
) -> Result<Seasonality, String> {
    let sc = &cfg.seasonality;
    let ids: Vec<String> = cfg.eia_series.iter().map(|s| s.id.clone()).collect();
    // El año en curso y los de la banda, con un año de margen por las semanas 53.
    let weeks = (sc.band_years + 2) * 53;
    let rows = source.eia_weeks(&ids, now, weeks).await?;
    let series = cfg
        .eia_series
        .iter()
        .map(|s| {
            let values: Vec<WeekValue> = rows
                .iter()
                .filter(|r| r.series_id == s.id && r.retrieved_at <= now)
                .map(|r| WeekValue {
                    period_end: r.period_end,
                    value: r.value,
                })
                .collect();
            eia_out(
                s,
                seasonality::eia_band(&values, sc.band_years, sc.avg_decimals),
            )
        })
        .collect();

    // Un mes antes del primer año, para el retorno de su enero.
    let first_year = now.year() - sc.monthly_years as i32;
    let from = NaiveDate::from_ymd_opt(first_year, 12, 1).unwrap_or_default();
    let to = now.date_naive().succ_opt().unwrap_or(now.date_naive());
    let mut instruments = Vec::with_capacity(sc.monthly_instruments.len());
    for id in &sc.monthly_instruments {
        let inst = InstrumentId::from_str(id).map_err(|e| format!("{id}: {e}"))?;
        let closes = source.daily_closes(&inst, from, to).await?;
        let mut returns = seasonality::monthly_returns(&closes, now, sc.return_decimals);
        // Solo los últimos `monthly_years` años con algún mes terminado.
        if let Some(last) = returns.last().map(|r| r.year) {
            returns.retain(|r| r.year > last - sc.monthly_years as i32);
        }
        let stats = seasonality::month_stats(&returns, sc.return_decimals);
        instruments.push(instrument_out(id, &returns, stats));
    }
    Ok(Seasonality {
        as_of: utc(now),
        label: LABEL,
        eia: EiaOut {
            source: EIA_SOURCE,
            band_years: sc.band_years,
            series,
        },
        monthly: MonthlyOut {
            years: sc.monthly_years,
            instruments,
        },
    })
}

// ---- event study (#1038) ----

#[derive(Debug, Serialize)]
struct EventStudy {
    as_of: String,
    label: &'static str,
    oos_from: String,
    hours: u32,
    band_low_pct: u32,
    band_high_pct: u32,
    min_events: u32,
    studies: Vec<StudyOut>,
}

#[derive(Debug, Serialize)]
struct StudyOut {
    id: String,
    kind: &'static str,
    title: String,
    positive_label: &'static str,
    negative_label: &'static str,
    results: Vec<ResultOut>,
}

#[derive(Debug, Serialize)]
struct ResultOut {
    instrument_id: String,
    positive: AggOut,
    negative: AggOut,
}

#[derive(Debug, Serialize)]
struct AggOut {
    n: u32,
    mean: Vec<String>,
    low: Vec<String>,
    high: Vec<String>,
}

fn agg_out(a: Aggregate) -> AggOut {
    let s = |v: Vec<Decimal>| v.into_iter().map(dec).collect();
    AggOut {
        n: a.n,
        mean: s(a.mean),
        low: s(a.low),
        high: s(a.high),
    }
}

/// Un tipo de evento con sus eventos ya armados.
struct EventSet {
    id: String,
    kind: &'static str,
    title: String,
    positive_label: &'static str,
    negative_label: &'static str,
    events: Vec<Event>,
}

async fn event_sets<S: AnalyticsSource>(
    source: &S,
    cfg: &AnalyticsConfig,
) -> Result<Vec<EventSet>, String> {
    let ec = &cfg.event_study;
    let until = ec.oos_from;
    let mut sets = Vec::new();

    let eia: Vec<EiaFirst> = source
        .eia_first(&ec.eia_series, until)
        .await?
        .into_iter()
        .map(|(period_end, value, released_at)| EiaFirst {
            period_end,
            value,
            released_at,
        })
        .collect();
    let eia_title = cfg
        .eia_series
        .iter()
        .find(|s| s.id == ec.eia_series)
        .map_or(ec.eia_series.clone(), |s| s.title.clone());
    sets.push(EventSet {
        id: ec.eia_series.clone(),
        kind: "eia",
        title: format!("EIA: {eia_title}"),
        positive_label: "subió más que su estacionalidad",
        negative_label: "subió menos que su estacionalidad",
        events: event_study::eia_events(&eia, ec.eia_norm_years),
    });

    let (estimates, actuals) = source.calendar(until).await?;
    for m in &cfg.surprise.mappings {
        let mut times: Vec<DateTime<Utc>> = estimates
            .iter()
            .filter(|e| e.event == m.event && e.country == m.country)
            .map(|e| e.scheduled_at)
            .collect();
        times.sort();
        times.dedup();
        let signed: Vec<(DateTime<Utc>, Decimal)> = times
            .into_iter()
            .filter_map(|t| surprise(m, t, &estimates, &actuals).ok())
            .map(|s| (s.released_at, s.surprise))
            .collect();
        sets.push(EventSet {
            id: format!("{}:{}", m.country, m.event),
            kind: "calendar",
            title: format!("{} ({})", m.event, m.country),
            positive_label: "dato mayor que el consenso",
            negative_label: "dato menor que el consenso",
            events: event_study::signed_events(&signed),
        });
    }

    let fomc: Vec<FomcNovelty> = source
        .fomc(&ec.fomc_method, &ec.fomc_method_version, until)
        .await?
        .into_iter()
        .map(|(available_at, value)| FomcNovelty {
            available_at,
            value,
        })
        .collect();
    sets.push(EventSet {
        id: "fomc_statement".into(),
        kind: "fomc",
        title: "Comunicado del FOMC (novedad del texto)".into(),
        positive_label: "alta novedad",
        negative_label: "baja novedad",
        events: event_study::fomc_events(&fomc, ec.fomc_novelty_threshold),
    });
    Ok(sets)
}

async fn event_study_reply<S: AnalyticsSource>(
    source: &S,
    cfg: &AnalyticsConfig,
    now: DateTime<Utc>,
) -> Result<EventStudy, String> {
    let ec = &cfg.event_study;
    let sets = event_sets(source, cfg).await?;
    let first_at = sets
        .iter()
        .flat_map(|s| s.events.iter().map(|e| e.at))
        .min()
        .unwrap_or(ec.oos_from);
    let from = first_at - TimeDelta::days(7);
    let mut bars = Vec::with_capacity(ec.instruments.len());
    for id in &ec.instruments {
        let inst = InstrumentId::from_str(id).map_err(|e| format!("{id}: {e}"))?;
        // Nunca después del inicio del fuera de muestra (ni de ahora).
        let to = ec.oos_from.min(now);
        bars.push((
            id,
            source
                .hourly_bars(&ec.candle_source, &inst, from, to)
                .await?,
        ));
    }
    let studies = sets
        .into_iter()
        .map(|s| StudyOut {
            results: bars
                .iter()
                .map(|(id, b)| ResultOut {
                    instrument_id: (*id).to_owned(),
                    positive: agg_out(event_study::study(&s.events, Side::Positive, b, ec)),
                    negative: agg_out(event_study::study(&s.events, Side::Negative, b, ec)),
                })
                .collect(),
            id: s.id,
            kind: s.kind,
            title: s.title,
            positive_label: s.positive_label,
            negative_label: s.negative_label,
        })
        .collect();
    Ok(EventStudy {
        as_of: utc(now),
        label: EVENT_LABEL,
        oos_from: utc(ec.oos_from),
        hours: ec.hours,
        band_low_pct: ec.band_low_pct,
        band_high_pct: ec.band_high_pct,
        min_events: ec.min_events,
        studies,
    })
}

// ---- correlación móvil (#1039) ----

#[derive(Debug, Serialize)]
struct Correlation {
    as_of: String,
    label: &'static str,
    windows: Vec<u32>,
    break_threshold: String,
    break_lookback: u32,
    series: Vec<CorrSeriesOut>,
    pairs: Vec<PairOut>,
}

#[derive(Debug, Serialize)]
struct CorrSeriesOut {
    id: String,
    label: String,
    /// Último día con cambio diario (`null`: sin datos).
    last_date: Option<String>,
}

#[derive(Debug, Serialize)]
struct PairOut {
    a: String,
    b: String,
    date: Option<String>,
    values: Vec<Option<String>>,
    in_break: bool,
    breaks: Vec<String>,
}

async fn correlation_reply<S: AnalyticsSource>(
    source: &S,
    cfg: &AnalyticsConfig,
    now: DateTime<Utc>,
) -> Result<Correlation, String> {
    let cc = &cfg.correlation;
    let from = now.date_naive() - TimeDelta::days(i64::from(cc.load_days));
    let mut changes = Vec::with_capacity(cc.series.len());
    for spec in &cc.series {
        let obs = source.daily_series(spec, from).await?;
        changes.push(correlation::daily_changes(&obs, spec.kind, now));
    }
    let pairs = correlation::study(&changes, cc);
    let id = |i: usize| cc.series[i].id.clone();
    Ok(Correlation {
        as_of: utc(now),
        label: CORRELATION_LABEL,
        windows: cc.windows.clone(),
        break_threshold: dec(cc.break_threshold),
        break_lookback: cc.break_lookback,
        series: cc
            .series
            .iter()
            .zip(&changes)
            .map(|(s, c)| CorrSeriesOut {
                id: s.id.clone(),
                label: s.label.clone(),
                last_date: c.keys().next_back().map(|d| d.to_string()),
            })
            .collect(),
        pairs: pairs
            .into_iter()
            .map(|p: PairStudy| PairOut {
                a: id(p.a),
                b: id(p.b),
                date: p.date.map(|d| d.to_string()),
                values: p.values.into_iter().map(|v| v.map(dec)).collect(),
                in_break: p.in_break,
                breaks: p.breaks.into_iter().map(|d| d.to_string()).collect(),
            })
            .collect(),
    })
}

/// Una respuesta guardada `ttl`, o una nueva.
async fn cached<F: Future<Output = Reply>>(
    slot: &Mutex<Option<(DateTime<Utc>, Reply)>>,
    ttl: TimeDelta,
    now: DateTime<Utc>,
    fresh: F,
) -> Reply {
    let mut saved = slot.lock().await;
    if let Some((at, reply)) = saved.as_ref()
        && now >= *at
        && now - *at < ttl
    {
        return reply.clone();
    }
    let reply = fresh.await;
    if reply.status == 200 {
        *saved = Some((now, reply.clone()));
    }
    reply
}

/// Atiende `/api/v1/analytics/*`. Solo `GET`, sin parámetros.
pub async fn respond_analytics<S: AnalyticsSource>(
    source: &S,
    cfg: &AnalyticsConfig,
    cache: &AnalyticsCache,
    method: &str,
    path: &str,
    now: DateTime<Utc>,
) -> Reply {
    if ![SEASONALITY, EVENT_STUDY, CORRELATION].contains(&path) {
        return text(404, "ruta desconocida");
    }
    if method != "GET" {
        return text(405, "solo GET: los estudios son de solo lectura");
    }
    let fail = |e: String| {
        eprintln!("gateway: estudios: {e}");
        text(500, "error interno")
    };
    if path == SEASONALITY {
        return match seasonality_reply(source, cfg, now).await {
            Ok(body) => json(&body, "estudios: no se pudo serializar"),
            Err(e) => fail(e),
        };
    }
    let minutes = |m: u32| TimeDelta::minutes(i64::from(m));
    if path == CORRELATION {
        let ttl = minutes(cfg.correlation.cache_minutes);
        return cached(&cache.correlation, ttl, now, async {
            match correlation_reply(source, cfg, now).await {
                Ok(body) => json(&body, "estudios: no se pudo serializar"),
                Err(e) => fail(e),
            }
        })
        .await;
    }
    let ttl = minutes(cfg.event_study.cache_minutes);
    cached(&cache.event_study, ttl, now, async {
        match event_study_reply(source, cfg, now).await {
            Ok(body) => json(&body, "estudios: no se pudo serializar"),
            Err(e) => fail(e),
        }
    })
    .await
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::{TimeDelta, TimeZone};
    use rust_decimal::dec;

    const ANALYTICS: &str = include_str!("../../../../config/analytics.toml");
    const EIA: &str = include_str!("../../../../config/eia.toml");
    const SURPRISE: &str = include_str!("../../../../config/calendar_surprise.toml");
    const EVENT_CONTRACT: &str =
        include_str!("../../../../contracts/gateway_event_study.v1.schema.json");
    const CORR_CONTRACT: &str =
        include_str!("../../../../contracts/gateway_correlation.v1.schema.json");
    const CONTRACT: &str = include_str!("../../../../contracts/gateway_seasonality.v1.schema.json");

    #[derive(Default)]
    struct Fake {
        eia: Vec<EiaValueRow>,
        daily: Vec<(String, DailyClose)>,
        first: Vec<(NaiveDate, Decimal, DateTime<Utc>)>,
        fomc: Vec<(DateTime<Utc>, Decimal)>,
        bars: Vec<Bar>,
        /// Hasta dónde se pidieron velas de 1h (nunca después del fuera de muestra).
        asked_to: std::sync::Mutex<Vec<DateTime<Utc>>>,
        series: Vec<(String, Obs)>,
    }

    impl AnalyticsSource for Fake {
        async fn eia_weeks(
            &self,
            ids: &[String],
            at: DateTime<Utc>,
            _weeks: u32,
        ) -> Result<Vec<EiaValueRow>, String> {
            Ok(self
                .eia
                .iter()
                .filter(|r| ids.contains(&r.series_id) && r.retrieved_at <= at)
                .cloned()
                .collect())
        }

        async fn daily_closes(
            &self,
            instrument: &InstrumentId,
            from: NaiveDate,
            to: NaiveDate,
        ) -> Result<Vec<DailyClose>, String> {
            Ok(self
                .daily
                .iter()
                .filter(|(id, c)| id == instrument.as_str() && c.day >= from && c.day < to)
                .map(|(_, c)| c.clone())
                .collect())
        }

        async fn eia_first(
            &self,
            _id: &str,
            until: DateTime<Utc>,
        ) -> Result<Vec<(NaiveDate, Decimal, DateTime<Utc>)>, String> {
            Ok(self.first.iter().filter(|r| r.2 < until).cloned().collect())
        }

        async fn calendar(
            &self,
            _until: DateTime<Utc>,
        ) -> Result<(Vec<CalendarEstimate>, Vec<ReleaseActual>), String> {
            Ok((vec![], vec![]))
        }

        async fn fomc(
            &self,
            _m: &str,
            _v: &str,
            until: DateTime<Utc>,
        ) -> Result<Vec<(DateTime<Utc>, Decimal)>, String> {
            Ok(self.fomc.iter().filter(|r| r.0 < until).cloned().collect())
        }

        async fn hourly_bars(
            &self,
            _source: &str,
            _instrument: &InstrumentId,
            from: DateTime<Utc>,
            to: DateTime<Utc>,
        ) -> Result<Vec<Bar>, String> {
            self.asked_to.lock().unwrap().push(to);
            Ok(self
                .bars
                .iter()
                .filter(|b| b.end - TimeDelta::hours(1) >= from && b.end - TimeDelta::hours(1) < to)
                .copied()
                .collect())
        }

        async fn daily_series(
            &self,
            spec: &SeriesSpec,
            from: NaiveDate,
        ) -> Result<Vec<Obs>, String> {
            Ok(self
                .series
                .iter()
                .filter(|(id, o)| *id == spec.id && o.date >= from)
                .map(|(_, o)| o.clone())
                .collect())
        }
    }

    fn cfg() -> AnalyticsConfig {
        AnalyticsConfig::from_toml(ANALYTICS, EIA, SURPRISE).unwrap()
    }

    fn day(y: i32, m: u32, d: u32) -> NaiveDate {
        NaiveDate::from_ymd_opt(y, m, d).unwrap()
    }

    fn eia(week: NaiveDate, v: Decimal, read: DateTime<Utc>) -> EiaValueRow {
        EiaValueRow {
            series_id: "PET.WCESTUS1.W".into(),
            period_end: week,
            value: v,
            vintage: "first".into(),
            released_at: Some(read),
            retrieved_at: read,
        }
    }

    fn close(d: NaiveDate, c: Decimal) -> (String, DailyClose) {
        (
            "US500.FUT".into(),
            DailyClose {
                day: d,
                end: d
                    .succ_opt()
                    .unwrap()
                    .and_hms_opt(5, 0, 0)
                    .unwrap()
                    .and_utc(),
                close: c,
            },
        )
    }

    async fn get(src: &Fake, now: DateTime<Utc>) -> serde_json::Value {
        let r = respond_analytics(
            src,
            &cfg(),
            &AnalyticsCache::default(),
            "GET",
            SEASONALITY,
            now,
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
    async fn seasonality_shows_the_band_and_closed_months_only() {
        let now = Utc.with_ymd_and_hms(2026, 3, 10, 12, 0, 0).unwrap();
        let mut rows = Vec::new();
        for (y, v) in [(2021, 10), (2022, 20), (2023, 30), (2024, 40), (2025, 50)] {
            // La semana ISO 2 de cada año (un viernes).
            let fri = NaiveDate::from_isoywd_opt(y, 2, chrono::Weekday::Fri).unwrap();
            rows.push(eia(fri, Decimal::from(v), now - TimeDelta::days(400)));
        }
        let w2 = NaiveDate::from_isoywd_opt(2026, 2, chrono::Weekday::Fri).unwrap();
        rows.push(eia(w2, dec!(99), now - TimeDelta::days(50)));
        // Leído después del pedido: no existe.
        let w3 = NaiveDate::from_isoywd_opt(2026, 3, chrono::Weekday::Fri).unwrap();
        rows.push(eia(w3, dec!(1), now + TimeDelta::hours(1)));
        let src = Fake {
            eia: rows,
            daily: vec![
                close(day(2025, 12, 31), dec!(100)),
                close(day(2026, 1, 30), dec!(105)),
                close(day(2026, 2, 27), dec!(105)),
                close(day(2026, 3, 9), dec!(200)),
            ],
            ..Fake::default()
        };
        let v = get(&src, now).await;
        assert_eq!(v["label"], LABEL);
        let crude = &v["eia"]["series"][0];
        assert_eq!(crude["year"], 2026);
        assert_eq!(
            (crude["band_from"].clone(), crude["band_to"].clone()),
            (2021.into(), 2025.into())
        );
        let wk2 = &crude["weeks"][1];
        assert_eq!(wk2["value"], "99");
        assert_eq!(
            (wk2["min"].clone(), wk2["max"].clone(), wk2["avg"].clone()),
            ("10".into(), "50".into(), "30".into())
        );
        assert_eq!(crude["weeks"][2]["value"], serde_json::Value::Null);
        // Series sin datos: vacías, en el orden de config/eia.toml.
        assert_eq!(v["eia"]["series"][7]["weeks"], serde_json::json!([]));
        let spx = &v["monthly"]["instruments"][0];
        assert_eq!(spx["instrument_id"], "US500.FUT");
        assert_eq!(spx["rows"][0]["year"], 2026);
        let months = spx["rows"][0]["months"].as_array().unwrap();
        assert_eq!(months[0], "5");
        assert_eq!(months[1], "0");
        // Marzo sigue abierto.
        assert_eq!(months[2], serde_json::Value::Null);
        assert_eq!(spx["stats"][0]["n"], 1);
        assert_eq!(spx["stats"][1]["positive"], 0);
    }

    #[tokio::test]
    async fn only_get_on_known_routes() {
        let now = Utc::now();
        let src = Fake::default();
        assert_eq!(
            respond_analytics(
                &src,
                &cfg(),
                &AnalyticsCache::default(),
                "POST",
                SEASONALITY,
                now
            )
            .await
            .status,
            405
        );
        assert_eq!(
            respond_analytics(
                &src,
                &cfg(),
                &AnalyticsCache::default(),
                "GET",
                "/api/v1/analytics/x",
                now
            )
            .await
            .status,
            404
        );
        assert!(is_analytics_route(SEASONALITY));
        assert!(!is_analytics_route("/api/v1/energy"));
        let v = get(&src, now).await;
        assert_eq!(v["eia"]["series"][0]["year"], serde_json::Value::Null);
    }

    #[tokio::test]
    async fn event_study_only_uses_data_before_the_out_of_sample() {
        let c = cfg();
        let oos = c.event_study.oos_from;
        // Velas planas de 1h los días hábiles de 2024 y, después del corte, velas que no pueden
        // aparecer (cierre 999).
        let start = Utc.with_ymd_and_hms(2024, 1, 1, 0, 0, 0).unwrap();
        let mut bars: Vec<Bar> = (1..24 * 400)
            .map(|k| Bar {
                end: start + TimeDelta::hours(k),
                close: dec!(100),
            })
            .collect();
        bars.extend((1..100).map(|k| Bar {
            end: oos + TimeDelta::hours(k),
            close: dec!(999),
        }));
        // FOMC: 12 comunicados con alta novedad a las 18:30 de días hábiles de 2024 y uno
        // después del corte.
        let mut fomc: Vec<(DateTime<Utc>, Decimal)> = (0..12)
            .map(|k| {
                let d =
                    Utc.with_ymd_and_hms(2024, 3, 6, 18, 30, 0).unwrap() + TimeDelta::days(14 * k);
                (d, dec!(0.5))
            })
            .collect();
        fomc.push((oos + TimeDelta::days(3), dec!(0.5)));
        let src = Fake {
            bars,
            fomc,
            ..Fake::default()
        };
        let cache = AnalyticsCache::default();
        let now = Utc::now();
        let r = respond_analytics(&src, &c, &cache, "GET", EVENT_STUDY, now).await;
        assert_eq!(r.status, 200, "{}", r.body);
        let v: serde_json::Value = serde_json::from_str(&r.body).unwrap();
        let schema =
            jsonschema::validator_for(&serde_json::from_str(EVENT_CONTRACT).unwrap()).unwrap();
        let errors: Vec<String> = schema.iter_errors(&v).map(|e| e.to_string()).collect();
        assert!(
            errors.is_empty(),
            "no valida contra el contrato: {errors:?}"
        );
        assert_eq!(v["label"], EVENT_LABEL);
        assert_eq!(v["oos_from"], "2025-11-01T00:00:00Z");
        let fomc = v["studies"]
            .as_array()
            .unwrap()
            .iter()
            .find(|s| s["kind"] == "fomc")
            .unwrap();
        let spx = &fomc["results"][0];
        assert_eq!(spx["positive"]["n"], 12);
        assert_eq!(spx["negative"]["n"], 0);
        // Ninguna vela posterior al corte: el camino es plano.
        let mean = spx["positive"]["mean"].as_array().unwrap();
        assert_eq!(mean.len(), c.event_study.hours as usize);
        assert!(mean.iter().all(|m| m == "0"));
        assert!(src.asked_to.lock().unwrap().iter().all(|t| *t <= oos));
        // Calendario sin datos reales todavía: n = 0, sin camino.
        let cal = v["studies"]
            .as_array()
            .unwrap()
            .iter()
            .find(|s| s["kind"] == "calendar")
            .unwrap();
        assert_eq!(cal["results"][0]["positive"]["n"], 0);
        assert_eq!(cal["results"][0]["positive"]["mean"], serde_json::json!([]));
        // La segunda vez sale de la memoria (no vuelve a pedir velas).
        let asked = src.asked_to.lock().unwrap().len();
        let again = respond_analytics(&src, &c, &cache, "GET", EVENT_STUDY, now).await;
        assert_eq!(again, r);
        assert_eq!(src.asked_to.lock().unwrap().len(), asked);
    }

    #[tokio::test]
    async fn correlation_marks_missing_series_and_uses_only_closed_days() {
        let c = cfg();
        let now = Utc.with_ymd_and_hms(2026, 11, 30, 12, 0, 0).unwrap();
        let start = now.date_naive() - TimeDelta::days(400);
        let obs = |k: i64, v: Decimal| Obs {
            date: start + TimeDelta::days(k),
            available_at: (start + TimeDelta::days(k + 1))
                .and_hms_opt(5, 0, 0)
                .unwrap()
                .and_utc(),
            value: v,
        };
        let mut series = Vec::new();
        for k in 0..400 {
            let x = Decimal::from(100 + (k * 7) % 13);
            series.push(("US500".to_string(), obs(k, x)));
            series.push(("US100".to_string(), obs(k, x * dec!(2))));
        }
        // Una vela que todavía no cerró: no entra.
        series.push(("US500".to_string(), obs(400, dec!(5000))));
        let src = Fake {
            series,
            ..Fake::default()
        };
        let r = respond_analytics(
            &src,
            &c,
            &AnalyticsCache::default(),
            "GET",
            CORRELATION,
            now,
        )
        .await;
        assert_eq!(r.status, 200, "{}", r.body);
        let v: serde_json::Value = serde_json::from_str(&r.body).unwrap();
        let schema =
            jsonschema::validator_for(&serde_json::from_str(CORR_CONTRACT).unwrap()).unwrap();
        let errors: Vec<String> = schema.iter_errors(&v).map(|e| e.to_string()).collect();
        assert!(
            errors.is_empty(),
            "no valida contra el contrato: {errors:?}"
        );
        assert_eq!(v["label"], CORRELATION_LABEL);
        assert_eq!(v["windows"], serde_json::json!([20, 60, 250]));
        let last = (start + TimeDelta::days(399)).to_string();
        assert_eq!(v["series"][0]["last_date"], last.as_str());
        // Las series sin datos se marcan con null.
        assert_eq!(v["series"][3]["last_date"], serde_json::Value::Null);
        let p = &v["pairs"][0];
        assert_eq!(
            (p["a"].clone(), p["b"].clone()),
            ("US500".into(), "US100".into())
        );
        assert_eq!(p["values"], serde_json::json!(["1", "1", "1"]));
        assert_eq!(p["in_break"], false);
        // Un par con una serie sin datos: sin valores.
        assert_eq!(
            v["pairs"][2]["values"],
            serde_json::json!([null, null, null])
        );
    }
}
