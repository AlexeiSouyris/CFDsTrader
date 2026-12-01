//! Línea de tiempo de eventos sobre el gráfico (#1034, épica #1031), **solo lectura**:
//!
//! | Ruta | Contrato |
//! |---|---|
//! | `GET /api/v1/chart/events?instrument=<id>&timeframe=<15m\|1h\|1d>[&source=…][&from=…][&to=…]` | `gateway_chart_events.v1` |
//!
//! Junta en una lista los comunicados del FOMC, los datos del calendario económico (con su
//! sorpresa, [`cfds_market_data::surprise`]), las publicaciones de la EIA, los picos de GDELT,
//! las noticias de la Fed y del BCE y las alertas de TradingView. Cada evento va en su hora de
//! **publicación o disponibilidad** (`available_at`), nunca en la del hecho (CLAUDE.md §5b): un
//! anuncio programado, en su hora y nunca antes de que la fila estuviera publicada; una noticia,
//! en su `published_at`; un lote de GDELT, en su `available_at`; una alerta, al recibirla.
//!
//! El movimiento del precio se mide con velas **cerradas**: la referencia es la última que cerró a
//! más tardar en `available_at` y la N-ésima es la N-ésima que cierra después (la que contiene el
//! evento es la 1). Una vela que todavía no cerró no está. Todo se arma en [`assemble`], una
//! función pura; el gateway no escribe en la base ni envía órdenes.

use std::collections::BTreeMap;
use std::future::Future;

use cfds_core::{
    CalendarEstimate, EconomicEvent, Impact, InstrumentId, ReleaseActual, StatsTimeframe,
};
use cfds_market_data::surprise::{NoSurprise, SurpriseConfig, surprise};
use cfds_market_data::{CandleSource, CandleSources};
use cfds_storage::{
    CandleFeed, EiaReleaseRow, GdeltBatchCount, IbkrFeed, NewsItemRow, OfficialReleaseRow, PgStore,
    TradingViewAlert,
};
use chrono::{DateTime, NaiveDate, SecondsFormat, TimeDelta, Utc};
use rust_decimal::Decimal;
use serde::{Deserialize, Serialize};

use crate::Reply;

const ROUTE: &str = "/api/v1/chart/events";

/// `[chart_events]` de `config/gateway.toml` y los `[[surprise]]` de
/// `config/calendar_surprise.toml`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ChartEventsConfig {
    pub default_range: TimeDelta,
    pub max_range: TimeDelta,
    pub max_events: usize,
    pub macro_impacts: Vec<Impact>,
    /// Vacío = todos los países.
    pub macro_countries: Vec<String>,
    /// `(fuente, feed)` de `config/news.toml`.
    pub news_feeds: Vec<(String, String)>,
    pub gdelt_min_events: u32,
    pub move_bars: Vec<u32>,
    pub surprise: SurpriseConfig,
}

impl ChartEventsConfig {
    pub fn from_toml(gateway: &str, calendar_surprise: &str) -> Result<Self, String> {
        #[derive(Deserialize)]
        struct Raw {
            chart_events: RawEvents,
        }
        #[derive(Deserialize)]
        #[serde(deny_unknown_fields)]
        struct RawEvents {
            default_days: u32,
            max_days: u32,
            max_events: usize,
            macro_impacts: Vec<Impact>,
            macro_countries: Vec<String>,
            news_feeds: Vec<String>,
            gdelt_min_events: u32,
            move_bars: Vec<u32>,
        }
        let r = toml::from_str::<Raw>(gateway)
            .map_err(|e| format!("chart_events: {e}"))?
            .chart_events;
        if r.max_days == 0 || r.max_days > 400 {
            return Err("chart_events.max_days: entre 1 y 400".into());
        }
        if r.default_days == 0 || r.default_days > r.max_days {
            return Err("chart_events.default_days: entre 1 y max_days".into());
        }
        if r.max_events == 0 || r.max_events > 5000 {
            return Err("chart_events.max_events: entre 1 y 5000".into());
        }
        if r.macro_impacts.is_empty() {
            return Err("chart_events.macro_impacts: al menos un impacto".into());
        }
        if let Some(c) = r
            .macro_countries
            .iter()
            .find(|c| c.len() != 2 || !c.chars().all(|x| x.is_ascii_uppercase()))
        {
            return Err(format!(
                "chart_events.macro_countries: {c:?} no es ISO alfa-2"
            ));
        }
        let mut news_feeds = Vec::new();
        for f in &r.news_feeds {
            let Some((source, feed)) = f.split_once(':') else {
                return Err(format!(
                    "chart_events.news_feeds: {f:?} no es \"fuente:feed\""
                ));
            };
            if !valid_label(source) || !valid_label(feed) {
                return Err(format!("chart_events.news_feeds: {f:?} inválido"));
            }
            news_feeds.push((source.to_owned(), feed.to_owned()));
        }
        if r.gdelt_min_events == 0 {
            return Err("chart_events.gdelt_min_events: al menos 1".into());
        }
        if r.move_bars.is_empty()
            || r.move_bars.iter().any(|&b| b == 0 || b > 500)
            || r.move_bars.windows(2).any(|w| w[0] >= w[1])
        {
            return Err("chart_events.move_bars: entre 1 y 500, en orden y sin repetir".into());
        }
        let surprise = SurpriseConfig::from_toml(calendar_surprise).map_err(|e| e.to_string())?;
        let days = |d: u32| TimeDelta::days(i64::from(d));
        Ok(Self {
            default_range: days(r.default_days),
            max_range: days(r.max_days),
            max_events: r.max_events,
            macro_impacts: r.macro_impacts,
            macro_countries: r.macro_countries,
            news_feeds,
            gdelt_min_events: r.gdelt_min_events,
            move_bars: r.move_bars,
            surprise,
        })
    }
}

/// Como `news_item.v1`: `^[a-z][a-z0-9_]{0,31}$`.
fn valid_label(s: &str) -> bool {
    s.len() <= 32
        && s.starts_with(|c: char| c.is_ascii_lowercase())
        && s.chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_')
}

/// Una vela cerrada: su cierre en el tiempo y su precio de cierre.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ClosedBar {
    pub end: DateTime<Utc>,
    pub close: Decimal,
}

/// Todo lo leído para un rango, tal como vino de la base (cada lectura ya con su `until`).
#[derive(Debug, Clone, Default)]
pub struct Inputs {
    pub official: Vec<OfficialReleaseRow>,
    pub economic: Vec<EconomicEvent>,
    pub estimates: Vec<CalendarEstimate>,
    pub actuals: Vec<ReleaseActual>,
    pub eia: Vec<EiaReleaseRow>,
    pub gdelt: Vec<GdeltBatchCount>,
    pub news: Vec<NewsItemRow>,
    pub alerts: Vec<TradingViewAlert>,
    /// Velas cerradas del gráfico, en orden.
    pub bars: Vec<ClosedBar>,
}

/// De dónde salen los eventos. En producción, PostgreSQL ([`crate::PgSource`]).
pub trait ChartEventsSource: Sync {
    /// Lee todo lo del rango `[from, to]` conocido hasta `until`. `from`/`to` ya traen el margen
    /// que hace falta (filas vistas tarde, mes anterior del dato real, velas de referencia).
    #[allow(clippy::too_many_arguments)]
    fn inputs(
        &self,
        cfg: &ChartEventsConfig,
        instrument: &InstrumentId,
        source: CandleSource,
        tf: StatsTimeframe,
        from: DateTime<Utc>,
        to: DateTime<Utc>,
        until: DateTime<Utc>,
    ) -> impl Future<Output = Result<Inputs, String>> + Send;
}

/// Margen hacia atrás para filas vistas tarde (una fila del calendario publicada después de su
/// hora sale en su `published_at`).
const LATE_ROWS: TimeDelta = TimeDelta::days(7);
/// Margen hacia atrás del dato real: el mes anterior de `change` y `pct_change`.
const PREVIOUS_MONTH: TimeDelta = TimeDelta::days(75);

fn tf_duration(tf: StatsTimeframe) -> TimeDelta {
    match tf {
        StatsTimeframe::M15 => TimeDelta::minutes(15),
        StatsTimeframe::H1 => TimeDelta::hours(1),
        StatsTimeframe::D1 => TimeDelta::days(1),
    }
}

impl ChartEventsSource for crate::PgSource {
    async fn inputs(
        &self,
        cfg: &ChartEventsConfig,
        instrument: &InstrumentId,
        source: CandleSource,
        tf: StatsTimeframe,
        from: DateTime<Utc>,
        to: DateTime<Utc>,
        until: DateTime<Utc>,
    ) -> Result<Inputs, String> {
        let s = &self.store;
        let e = |e: cfds_storage::StorageError| e.to_string();
        let late = from - LATE_ROWS;
        let limit = u32::try_from(cfg.max_events + 1).unwrap_or(u32::MAX);
        // Velas: una ventana antes (la referencia) y después (las N velas de cada evento).
        let pad = tf_duration(tf) * 3 + TimeDelta::days(4);
        let after = tf_duration(tf) * (3 * cfg.move_bars.last().copied().unwrap_or(1) as i32);
        let bars = closed_bars(
            s,
            &self.sources,
            instrument,
            source,
            tf,
            from - pad,
            (to + after + TimeDelta::days(4)).min(until),
        )
        .await
        .map_err(e)?;
        Ok(Inputs {
            official: s
                .official_releases_between(late, to, until)
                .await
                .map_err(e)?,
            economic: s.economic_events(late, to, until).await.map_err(e)?,
            estimates: s
                .calendar_estimates_between(late, to, until)
                .await
                .map_err(e)?,
            actuals: s
                .release_actuals_between(late - PREVIOUS_MONTH, to, until)
                .await
                .map_err(e)?,
            eia: s.eia_releases_between(late, to, until).await.map_err(e)?,
            gdelt: s
                .gdelt_batch_counts(from, to, until, cfg.gdelt_min_events)
                .await
                .map_err(e)?,
            news: s
                .news_between(&cfg.news_feeds, from, to, until, limit)
                .await
                .map_err(e)?,
            alerts: s
                .tradingview_alerts_between(from, to, until, limit)
                .await
                .map_err(e)?,
            bars,
        })
    }
}

/// Las velas cerradas de la fuente del gráfico entre `from` y `to` (`to` ≤ ahora).
async fn closed_bars(
    store: &PgStore,
    sources: &CandleSources,
    base: &InstrumentId,
    source: CandleSource,
    tf: StatsTimeframe,
    from: DateTime<Utc>,
    to: DateTime<Utc>,
) -> Result<Vec<ClosedBar>, cfds_storage::StorageError> {
    let out = sources
        .instrument_for(source, base)
        .map_err(cfds_storage::StorageError::CorruptRow)?;
    let intraday = match tf {
        StatsTimeframe::M15 => Some(cfds_core::Timeframe::M15),
        StatsTimeframe::H1 => Some(cfds_core::Timeframe::H1),
        StatsTimeframe::D1 => None,
    };
    let Some(t) = intraday else {
        // Las diarias se guardan bajo el instrumento derivado (#865), como en la vista.
        let days = store
            .daily_candles(
                &out,
                from.date_naive(),
                to.date_naive() + TimeDelta::days(1),
            )
            .await?;
        return Ok(days
            .into_iter()
            .filter(|d| d.end <= to)
            .map(|d| ClosedBar {
                end: d.end,
                close: d.close,
            })
            .collect());
    };
    let feed = match source {
        CandleSource::Ig => CandleFeed::Ig,
        CandleSource::Futures => CandleFeed::Futures(&sources.futures_source),
        CandleSource::Ibkr => match sources.ibkr_instrument(base) {
            Some(instrument) => CandleFeed::Ibkr(IbkrFeed {
                source: &sources.ibkr.source,
                instrument,
                what_to_show: &sources.ibkr.what_to_show,
            }),
            None => return Ok(Vec::new()),
        },
    };
    let candles = store.candles_from(feed, base, &out, t, from, to).await?;
    Ok(candles
        .into_iter()
        .map(|c| ClosedBar {
            end: c.start + t.duration(),
            close: c.close,
        })
        .filter(|b| b.end <= to)
        .collect())
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum EventKind {
    FomcStatement,
    MacroRelease,
    EiaRelease,
    GdeltSpike,
    CentralBankNews,
    TradingviewAlert,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct SurpriseOut {
    pub series_id: String,
    pub reference_period: String,
    pub unit: cfds_core::StatUnit,
    pub actual: String,
    pub consensus: String,
    pub surprise: String,
    pub consensus_seen_at: String,
    pub released_at: String,
    pub retrieved_at: String,
    pub source_url: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct MacroOut {
    pub country: Option<String>,
    pub impact: Impact,
    pub forecast_raw: Option<String>,
    pub previous_raw: Option<String>,
    pub surprise: Option<SurpriseOut>,
    pub no_surprise_reason: Option<&'static str>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct MoveAfter {
    pub bars: u32,
    pub end: String,
    pub close: String,
    pub change: String,
    pub change_pct: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct MoveOut {
    pub reference_end: String,
    pub reference_close: String,
    pub after: Vec<MoveAfter>,
}

/// Un evento de `gateway_chart_events.v1`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ChartEvent {
    pub id: String,
    pub kind: EventKind,
    #[serde(serialize_with = "ser_utc")]
    pub available_at: DateTime<Utc>,
    pub title: String,
    pub detail: Option<String>,
    pub source: String,
    pub source_url: Option<String>,
    #[serde(rename = "macro")]
    pub macro_: Option<MacroOut>,
    #[serde(rename = "move")]
    pub move_: Option<MoveOut>,
}

/// `contracts/gateway_chart_events.v1`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ChartEventsReply {
    pub instrument_id: InstrumentId,
    pub timeframe: &'static str,
    pub source: &'static str,
    pub from: String,
    pub to: String,
    pub as_of: String,
    pub generated_at: String,
    pub move_bars: Vec<u32>,
    pub truncated: bool,
    pub events: Vec<ChartEvent>,
}

fn utc(t: DateTime<Utc>) -> String {
    t.to_rfc3339_opts(SecondsFormat::AutoSi, true)
}

fn ser_utc<S: serde::Serializer>(t: &DateTime<Utc>, s: S) -> Result<S::Ok, S::Error> {
    s.serialize_str(&utc(*t))
}

fn dec(d: Decimal) -> String {
    let d = d.normalize();
    if d.is_zero() {
        "0".into()
    } else {
        d.to_string()
    }
}

fn clip(s: &str, max: usize) -> String {
    if s.chars().count() <= max {
        s.to_owned()
    } else {
        let mut out: String = s.chars().take(max - 1).collect();
        out.push('…');
        out
    }
}

fn no_surprise_reason(n: &NoSurprise) -> &'static str {
    match n {
        NoSurprise::NoConsensus => "no_consensus",
        NoSurprise::NoForecastValue => "no_forecast_value",
        NoSurprise::NoActual => "no_actual",
        NoSurprise::AmbiguousActual => "ambiguous_actual",
        NoSurprise::NoPrevious => "no_previous",
        NoSurprise::ZeroPrevious => "zero_previous",
        NoSurprise::UnitMismatch { .. } => "unit_mismatch",
        NoSurprise::PreviousUnitMismatch => "previous_unit_mismatch",
    }
}

fn impact_es(i: Impact) -> &'static str {
    match i {
        Impact::Low => "bajo",
        Impact::Medium => "medio",
        Impact::High => "alto",
    }
}

/// El movimiento después de `at` con velas cerradas en orden. `None` sin vela de referencia.
pub fn price_move(bars: &[ClosedBar], at: DateTime<Utc>, move_bars: &[u32]) -> Option<MoveOut> {
    // primera vela que cierra después de `at`: la que contiene el evento (o la siguiente)
    let next = bars.partition_point(|b| b.end <= at);
    let reference = bars.get(next.checked_sub(1)?)?;
    if reference.close.is_zero() {
        return None;
    }
    let after = move_bars
        .iter()
        .filter_map(|&n| {
            let b = bars.get(next + n as usize - 1)?;
            let change = b.close - reference.close;
            let pct = (change / reference.close * Decimal::ONE_HUNDRED).round_dp(3);
            Some(MoveAfter {
                bars: n,
                end: utc(b.end),
                close: dec(b.close),
                change: dec(change),
                change_pct: dec(pct),
            })
        })
        .collect();
    Some(MoveOut {
        reference_end: utc(reference.end),
        reference_close: dec(reference.close),
        after,
    })
}

/// Un evento del calendario: fuente, nombre, país, instrumento y hora.
type EventKey<'a> = (
    &'a str,
    &'a str,
    Option<&'a str>,
    Option<&'a str>,
    DateTime<Utc>,
);

/// Arma la línea de tiempo de `[from, to]` conocida en `now`. Función pura: no mira nada
/// posterior a `now` aunque venga en `inputs` (cada fila se vuelve a filtrar acá).
pub fn assemble(
    cfg: &ChartEventsConfig,
    instrument: &InstrumentId,
    inputs: &Inputs,
    from: DateTime<Utc>,
    to: DateTime<Utc>,
    now: DateTime<Utc>,
) -> (Vec<ChartEvent>, bool) {
    let to = to.min(now);
    let in_range = |t: DateTime<Utc>| t >= from && t <= to;
    let mut out: Vec<ChartEvent> = Vec::new();

    // FOMC: por reunión, la última fila conocida (una reprogramación es una fila nueva).
    let mut fomc: BTreeMap<(&str, &str), &OfficialReleaseRow> = BTreeMap::new();
    for r in inputs.official.iter().filter(|r| {
        r.series == "fomc_statement" && r.published_at <= now && r.status != "cancelled"
    }) {
        let k = (r.source.as_str(), r.reference_period.as_str());
        if fomc
            .get(&k)
            .is_none_or(|old| r.published_at >= old.published_at)
        {
            fomc.insert(k, r);
        }
    }
    for r in fomc.into_values() {
        let Some(scheduled) = r.scheduled_at else {
            continue;
        };
        let at = scheduled.max(r.published_at);
        if !in_range(at) {
            continue;
        }
        let press = match r.with_press_conference {
            Some(true) => " · con conferencia de prensa",
            Some(false) => " · sin conferencia de prensa",
            None => "",
        };
        out.push(ChartEvent {
            id: format!("fomc_statement:{}", r.reference_period),
            kind: EventKind::FomcStatement,
            available_at: at,
            title: "Comunicado del FOMC".into(),
            detail: Some(format!(
                "Reunión que terminó el {}{press}",
                r.reference_period
            )),
            source: "Federal Reserve".into(),
            source_url: Some(r.source_url.clone()),
            macro_: None,
            move_: None,
        });
    }

    // Calendario: una vez por evento y hora (la primera vez que se vio).
    let mut seen: BTreeMap<EventKey, &EconomicEvent> = BTreeMap::new();
    for e in inputs.economic.iter().filter(|e| {
        e.published_at <= now
            && cfg.macro_impacts.contains(&e.impact)
            && match (&e.country, &e.instrument_id) {
                (Some(c), _) => cfg.macro_countries.is_empty() || cfg.macro_countries.contains(c),
                (None, Some(i)) => i == instrument,
                (None, None) => false,
            }
    }) {
        let k = (
            e.source.as_str(),
            e.event.as_str(),
            e.country.as_deref(),
            e.instrument_id.as_ref().map(InstrumentId::as_str),
            e.scheduled_at,
        );
        if seen
            .get(&k)
            .is_none_or(|old| e.published_at < old.published_at)
        {
            seen.insert(k, e);
        }
    }
    let estimates: Vec<CalendarEstimate> = inputs
        .estimates
        .iter()
        .filter(|e| e.seen_at <= now)
        .cloned()
        .collect();
    let actuals: Vec<ReleaseActual> = inputs
        .actuals
        .iter()
        .filter(|a| a.retrieved_at <= now)
        .cloned()
        .collect();
    for e in seen.into_values() {
        let at = e.scheduled_at.max(e.published_at);
        if !in_range(at) {
            continue;
        }
        let country = e.country.clone().unwrap_or_default();
        let consensus = cfds_market_data::surprise::consensus_before(
            &estimates,
            &e.event,
            &country,
            e.scheduled_at,
        );
        let (sur, reason) = match cfg.surprise.mapping(&e.event, &country) {
            None => (None, Some("unmapped")),
            Some(m) => match surprise(m, e.scheduled_at, &estimates, &actuals) {
                Ok(s) => (Some(s), None),
                Err(n) => (None, Some(no_surprise_reason(&n))),
            },
        };
        let url = sur.as_ref().and_then(|s| {
            actuals
                .iter()
                .find(|a| a.series_id == s.series_id && a.released_at == s.released_at)
                .map(|a| a.source_url.clone())
        });
        let source = if e.source == "forex_factory" {
            "Forex Factory".to_owned()
        } else {
            e.source.clone()
        };
        out.push(ChartEvent {
            id: format!(
                "macro_release:{}:{}:{}:{}",
                e.source,
                e.country
                    .as_deref()
                    .or(e.instrument_id.as_ref().map(InstrumentId::as_str))
                    .unwrap_or("-"),
                e.event,
                utc(e.scheduled_at)
            ),
            kind: EventKind::MacroRelease,
            available_at: at,
            title: clip(&e.event, 500),
            detail: Some(format!(
                "{} · impacto {}",
                e.country
                    .as_deref()
                    .or(e.instrument_id.as_ref().map(InstrumentId::as_str))
                    .unwrap_or("-"),
                impact_es(e.impact)
            )),
            source,
            source_url: url.clone(),
            macro_: Some(MacroOut {
                country: e.country.clone(),
                impact: e.impact,
                forecast_raw: consensus.and_then(|c| c.forecast_raw.clone()),
                previous_raw: consensus.and_then(|c| c.previous_raw.clone()),
                surprise: sur.zip(url).map(|(s, url)| SurpriseOut {
                    series_id: s.series_id,
                    reference_period: s.reference_period,
                    unit: s.unit,
                    actual: dec(s.actual),
                    consensus: dec(s.consensus),
                    surprise: dec(s.surprise),
                    consensus_seen_at: utc(s.consensus_seen_at),
                    released_at: utc(s.released_at),
                    retrieved_at: utc(s.retrieved_at),
                    source_url: url,
                }),
                no_surprise_reason: reason,
            }),
            move_: None,
        });
    }

    // EIA: por informe y semana, la última hora conocida; fuera de calendario va aparte.
    let mut eia: BTreeMap<(&str, NaiveDate, bool), &EiaReleaseRow> = BTreeMap::new();
    for r in inputs.eia.iter().filter(|r| r.published_at <= now) {
        let k = (r.report.as_str(), r.period_end, r.status == "out_of_cycle");
        if eia
            .get(&k)
            .is_none_or(|old| r.published_at >= old.published_at)
        {
            eia.insert(k, r);
        }
    }
    for ((report, period_end, out_of_cycle), r) in eia {
        let at = r.scheduled_at.max(r.published_at);
        if !in_range(at) {
            continue;
        }
        let name = match report {
            "wpsr" => "EIA · petróleo (WPSR)",
            "wngsr" => "EIA · gas natural (WNGSR)",
            other => other,
        };
        out.push(ChartEvent {
            id: format!(
                "eia_release:{report}:{period_end}{}",
                if out_of_cycle { ":out_of_cycle" } else { "" }
            ),
            kind: EventKind::EiaRelease,
            available_at: at,
            title: name.into(),
            detail: Some(format!(
                "Semana al {period_end}{}",
                if out_of_cycle {
                    " · fuera de calendario"
                } else {
                    ""
                }
            )),
            source: "U.S. EIA".into(),
            source_url: Some(r.source_url.clone()),
            macro_: None,
            move_: None,
        });
    }

    // GDELT: lotes con al menos `gdelt_min_events`, desde que el lote entero estuvo disponible.
    for g in inputs.gdelt.iter().filter(|g| {
        g.available_at <= now
            && in_range(g.available_at)
            && g.events >= i64::from(cfg.gdelt_min_events)
    }) {
        out.push(ChartEvent {
            id: format!("gdelt_spike:{}", utc(g.batch_at)),
            kind: EventKind::GdeltSpike,
            available_at: g.available_at,
            title: format!("Pico de GDELT: {} eventos", g.events),
            detail: Some(format!(
                "Lote de las {} UTC · {} de conflicto material · código CAMEO raíz más frecuente: {}",
                g.batch_at.format("%H:%M"),
                g.material_conflict,
                g.top_root_code
            )),
            source: "The GDELT Project".into(),
            source_url: Some("https://www.gdeltproject.org/".into()),
            macro_: None,
            move_: None,
        });
    }

    // Noticias de la Fed y del BCE, en su hora de publicación.
    for n in inputs.news.iter().filter(|n| {
        n.published_at <= now
            && in_range(n.published_at)
            && cfg
                .news_feeds
                .iter()
                .any(|(s, f)| *s == n.source && *f == n.feed)
    }) {
        out.push(ChartEvent {
            id: format!("central_bank_news:{}:{}", n.source, clip(&n.item_id, 500)),
            kind: EventKind::CentralBankNews,
            available_at: n.published_at,
            title: clip(&n.title, 500),
            detail: Some(format!("{} · {}", n.source.to_uppercase(), n.feed)),
            source: match n.source.as_str() {
                "fed" => "Federal Reserve".into(),
                "ecb" => "Banco Central Europeo".into(),
                other => other.into(),
            },
            source_url: Some(n.url.clone()),
            macro_: None,
            move_: None,
        });
    }

    // Alertas de TradingView, cuando llegaron.
    for a in inputs
        .alerts
        .iter()
        .filter(|a| a.received_at <= now && in_range(a.received_at))
    {
        let parts: Vec<String> = [a.ticker.clone(), a.interval.clone(), a.price.map(dec)]
            .into_iter()
            .flatten()
            .collect();
        out.push(ChartEvent {
            id: format!("tradingview_alert:{}", a.seq),
            kind: EventKind::TradingviewAlert,
            available_at: a.received_at,
            title: clip(a.message.trim(), 500)
                .chars()
                .filter(|c| !c.is_control())
                .collect::<String>(),
            detail: (!parts.is_empty()).then(|| clip(&parts.join(" · "), 500)),
            source: "TradingView".into(),
            source_url: None,
            macro_: None,
            move_: None,
        });
    }

    out.retain(|e| !e.title.trim().is_empty());
    out.sort_by(|a, b| (a.available_at, &a.id).cmp(&(b.available_at, &b.id)));
    out.dedup_by(|a, b| a.id == b.id);
    let truncated = out.len() > cfg.max_events;
    if truncated {
        out.drain(..out.len() - cfg.max_events);
    }
    let bars: Vec<ClosedBar> = inputs
        .bars
        .iter()
        .copied()
        .filter(|b| b.end <= now)
        .collect();
    for e in &mut out {
        e.move_ = price_move(&bars, e.available_at, &cfg.move_bars);
    }
    (out, truncated)
}

/// `true` si la ruta es de este módulo.
pub fn is_chart_events_route(path: &str) -> bool {
    path == ROUTE
}

fn text(status: u16, body: &str) -> Reply {
    Reply {
        status,
        content_type: "text/plain; charset=utf-8",
        body: body.to_owned(),
    }
}

fn time_param(query: Option<&str>, name: &str) -> Result<Option<DateTime<Utc>>, Reply> {
    match crate::param(query, name) {
        None => Ok(None),
        Some(s) => crate::parse_before(s)
            .map(Some)
            .ok_or_else(|| text(400, &format!("{name}: fecha RFC 3339 en UTC (…Z)"))),
    }
}

/// Atiende `GET /api/v1/chart/events`.
pub async fn respond_chart_events<S: ChartEventsSource>(
    store: &S,
    cfg: &ChartEventsConfig,
    catalog: &[cfds_core::Instrument],
    method: &str,
    path: &str,
    query: Option<&str>,
    now: DateTime<Utc>,
) -> Reply {
    if !is_chart_events_route(path) {
        return text(404, "ruta desconocida");
    }
    if method != "GET" {
        return text(405, "solo GET: la línea de tiempo es de solo lectura");
    }
    let Some(Ok(id)) = crate::param(query, "instrument").map(str::parse::<InstrumentId>) else {
        return text(400, "falta ?instrument=<id> válido");
    };
    let Some(tf) = crate::param(query, "timeframe").and_then(crate::parse_timeframe) else {
        return text(400, "timeframe: 15m, 1h o 1d");
    };
    let source = match crate::param(query, "source") {
        None => CandleSource::Ig,
        Some(s) => match CandleSource::parse(s) {
            Some(c) => c,
            None => return text(400, "source: ig, futures o ibkr"),
        },
    };
    let (from, to) = match (time_param(query, "from"), time_param(query, "to")) {
        (Err(r), _) | (_, Err(r)) => return r,
        (Ok(f), Ok(t)) => {
            let to = t.unwrap_or(now).min(now);
            (f.unwrap_or(to - cfg.default_range), to)
        }
    };
    if to < from {
        return text(400, "to tiene que ser posterior a from");
    }
    if to - from > cfg.max_range {
        return text(
            400,
            &format!(
                "el rango from..to es de {} días como máximo",
                cfg.max_range.num_days()
            ),
        );
    }
    if !catalog.iter().any(|i| i.id == id) {
        return text(404, "instrumento fuera del catálogo");
    }
    let inputs = match store.inputs(cfg, &id, source, tf, from, to, now).await {
        Ok(i) => i,
        Err(e) => {
            eprintln!("gateway: línea de tiempo de {id}: {e}");
            return text(500, "error interno");
        }
    };
    let (events, truncated) = assemble(cfg, &id, &inputs, from, to, now);
    let reply = ChartEventsReply {
        instrument_id: id,
        timeframe: crate::timeframe_name(tf),
        source: source.as_str(),
        from: utc(from),
        to: utc(to),
        as_of: utc(now),
        generated_at: utc(now),
        move_bars: cfg.move_bars.clone(),
        truncated,
        events,
    };
    match serde_json::to_string(&reply) {
        Ok(body) => Reply {
            status: 200,
            content_type: "application/json",
            body,
        },
        Err(e) => {
            eprintln!("gateway: no se pudo serializar la línea de tiempo: {e}");
            text(500, "error interno")
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const GATEWAY: &str = include_str!("../../../../config/gateway.toml");
    const SURPRISE: &str = include_str!("../../../../config/calendar_surprise.toml");

    fn t(s: &str) -> DateTime<Utc> {
        s.parse().unwrap()
    }

    #[test]
    fn reads_the_repo_config() {
        let c = ChartEventsConfig::from_toml(GATEWAY, SURPRISE).unwrap();
        assert!(c.default_range <= c.max_range);
        assert!(!c.move_bars.is_empty());
        assert!(!c.surprise.mappings.is_empty());
    }

    #[test]
    fn rejects_bad_config() {
        for (from, to) in [
            ("max_days = 120", "max_days = 0"),
            ("default_days = 14", "default_days = 500"),
            ("max_events = 1500", "max_events = 0"),
            ("macro_impacts = [\"high\"]", "macro_impacts = []"),
            ("macro_impacts = [\"high\"]", "macro_impacts = [\"huge\"]"),
            ("\"US\", \"EU\"", "\"usa\", \"EU\""),
            ("\"fed:press_monetary\"", "\"fed\""),
            ("gdelt_min_events = 40", "gdelt_min_events = 0"),
            ("move_bars = [1, 4]", "move_bars = [4, 1]"),
            ("move_bars = [1, 4]", "move_bars = [0]"),
            ("move_bars = [1, 4]", "move_bars = [1, 4]\nextra = 1"),
        ] {
            let bad = GATEWAY.replace(from, to);
            assert_ne!(bad, GATEWAY, "{from}");
            assert!(
                ChartEventsConfig::from_toml(&bad, SURPRISE).is_err(),
                "{to}"
            );
        }
    }

    fn bar(end: &str, close: &str) -> ClosedBar {
        ClosedBar {
            end: t(end),
            close: close.parse().unwrap(),
        }
    }

    #[test]
    fn move_uses_only_closed_bars_after_the_event() {
        let bars = [
            bar("2026-11-27T13:00:00Z", "100"),
            bar("2026-11-27T13:15:00Z", "101"),
            bar("2026-11-27T13:30:00Z", "102"),
            bar("2026-11-27T13:45:00Z", "99"),
        ];
        // a las 13:30 en punto: la referencia es la vela que cerró a las 13:30
        let m = price_move(&bars, t("2026-11-27T13:30:00Z"), &[1, 4]).unwrap();
        assert_eq!(m.reference_end, "2026-11-27T13:30:00Z");
        assert_eq!(m.reference_close, "102");
        assert_eq!(m.after.len(), 1, "la 4ª no cerró: no está");
        assert_eq!(m.after[0].end, "2026-11-27T13:45:00Z");
        assert_eq!(m.after[0].change, "-3");
        assert_eq!(m.after[0].change_pct, "-2.941");
        // a mitad de vela: la que lo contiene es la 1
        let m = price_move(&bars, t("2026-11-27T13:05:00Z"), &[1]).unwrap();
        assert_eq!(m.reference_close, "100");
        assert_eq!(m.after[0].end, "2026-11-27T13:15:00Z");
        // sin vela antes, no hay referencia
        assert!(price_move(&bars, t("2026-11-27T12:00:00Z"), &[1]).is_none());
    }
}
