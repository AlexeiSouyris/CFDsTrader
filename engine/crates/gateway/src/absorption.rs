//! Absorción aproximada desde velas (#916, lección 11.4), **solo lectura**:
//!
//! | Ruta | Contrato |
//! |---|---|
//! | `GET /api/v1/absorption?instrument=<id>[&source=futures\|ibkr\|ig][&before=<UTC>]` | `absorption.v1` |
//!
//! Las velas cerradas de 15 m de la fuente, los niveles del mapa de liquidez tal como se conocían
//! en `as_of` (guardados bajo el instrumento derivado de la fuente), los niveles de sesión de
//! `cfds_liquidity::session_flow` y los soportes y resistencias de pivotes confirmados. Todo lo
//! calcula `cfds_liquidity::absorption` con `[absorption]` de `config/liquidity.toml`.
//!
//! Solo con volumen real (futuros de Databento o IBKR). Con `source=ig` (el CFD no trae volumen)
//! responde `volume = false` y sin eventos, sin leer nada: «sin datos», no se inventa.
//!
//! Sin repintado al avanzar la ventana: se calcula con `[absorption] warmup_days` de velas antes
//! de las que se muestran (más que las 200 de los niveles de pivotes y suficientes para que el
//! arranque del ATR de Wilder no cambie nada).
//!
//! Provisoria y educativa: no es una señal, no guarda nada ni toca el riesgo, el paper o las
//! órdenes.

use std::future::Future;

use cfds_core::{Candle, InstrumentId, LiquidityLevel, Timeframe};
use cfds_liquidity::session_flow::SessionLevelKind;
use cfds_liquidity::{
    Absorption, AbsorptionConfig, AbsorptionLevel, LevelOrigin, LevelRole, PivotLevels,
    SessionFlowConfig, absorptions, session_levels,
};
use cfds_market_data::{CandleSource, CandleSources, Session};
use cfds_storage::{CandleFeed, IbkrFeed, PgStore};
use chrono::{DateTime, Days, NaiveDate, SecondsFormat, TimeDelta, Utc};
use serde::{Deserialize, Serialize};

use crate::{Reply, param, parse_before};

pub const PATH: &str = "/api/v1/absorption";

pub fn is_absorption_route(path: &str) -> bool {
    path == PATH
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Raw {
    show_days: u32,
    warmup_days: u32,
    levels_days: u32,
}

#[derive(Deserialize)]
struct File {
    absorption: Raw,
}

/// `[absorption]` de `config/gateway.toml` (la ventana) más las reglas del motor.
#[derive(Debug, Clone)]
pub struct AbsorptionViewConfig {
    /// Velas que se muestran.
    pub show: TimeDelta,
    /// Velas de calentamiento antes de las que se muestran.
    pub warmup: TimeDelta,
    /// Hasta dónde atrás de la primera vela se leen los niveles del mapa de liquidez.
    pub levels: TimeDelta,
    pub rules: AbsorptionConfig,
    pub pivots: PivotLevels,
    pub session: SessionFlowConfig,
}

impl AbsorptionViewConfig {
    pub fn from_toml(
        gateway: &str,
        liquidity: &str,
        patterns: &str,
        session_flow: &str,
    ) -> Result<Self, String> {
        let raw = toml::from_str::<File>(gateway)
            .map_err(|e| format!("config/gateway.toml [absorption]: {e}"))?
            .absorption;
        if raw.show_days == 0 || raw.warmup_days == 0 || raw.levels_days == 0 {
            return Err("[absorption]: show_days, warmup_days y levels_days > 0".into());
        }
        let patterns = cfds_patterns::PatternsConfig::from_toml(patterns)
            .map_err(|e| format!("patterns: {e}"))?;
        Ok(Self {
            show: TimeDelta::days(i64::from(raw.show_days)),
            warmup: TimeDelta::days(i64::from(raw.warmup_days)),
            levels: TimeDelta::days(i64::from(raw.levels_days)),
            rules: AbsorptionConfig::from_toml(liquidity)?,
            pivots: PivotLevels {
                strength: patterns.pivots.strength,
                levels: patterns.levels,
            },
            session: SessionFlowConfig::from_toml(session_flow)
                .map_err(|e| format!("session_flow: {e}"))?,
        })
    }
}

/// Lo que se lee: las velas cerradas de 15 m (calentamiento incluido) y los niveles del mapa de
/// liquidez tal como se conocían al cierre de la última.
#[derive(Debug, Clone, Default)]
pub struct AbsorptionSeries {
    pub m15: Vec<Candle>,
    pub levels: Vec<LiquidityLevel>,
    /// Primera vela que se muestra (antes: calentamiento).
    pub show_from: usize,
}

/// De dónde salen las velas. En producción, PostgreSQL ([`PgAbsorption`]).
pub trait AbsorptionStore: Sync {
    /// Las velas cerradas hasta `at`, o `None` si la fuente no tiene velas.
    fn series(
        &self,
        id: &InstrumentId,
        source: CandleSource,
        at: DateTime<Utc>,
        cfg: &AbsorptionViewConfig,
    ) -> impl Future<Output = Result<Option<AbsorptionSeries>, String>> + Send;
}

#[derive(Serialize)]
struct Params {
    median_bars: usize,
    min_relative_volume: String,
    max_range_atr: String,
    atr_period: usize,
    touch_tolerance_atr: String,
    confirm_bars: usize,
}

/// `contracts/absorption.v1`.
#[derive(Serialize)]
struct View<'a> {
    instrument_id: String,
    source: &'static str,
    timeframe: &'static str,
    as_of: Option<String>,
    volume: bool,
    provisional: bool,
    params: Params,
    events: &'a [Absorption],
}

fn text(status: u16, body: &str) -> Reply {
    Reply {
        status,
        content_type: "text/plain; charset=utf-8",
        body: body.to_owned(),
    }
}

/// El nombre de un tipo en su contrato (`snake_case` de serde).
fn name<T: Serialize>(v: &T) -> String {
    serde_json::to_value(v)
        .ok()
        .and_then(|v| v.as_str().map(str::to_owned))
        .unwrap_or_default()
}

/// Un nivel del mapa de liquidez, activo desde que existe hasta que se barrió, rompió o venció.
pub fn liquidity_level(l: &LiquidityLevel) -> AbsorptionLevel {
    let kind = match l.session {
        Some(s) => format!("{}_{}", name(&l.kind), name(&s)),
        None => name(&l.kind),
    };
    let until = match (l.state_changed_at, l.expired_at) {
        (Some(a), Some(b)) => Some(a.min(b)),
        (a, b) => a.or(b),
    };
    AbsorptionLevel {
        origin: LevelOrigin::Liquidity,
        kind,
        role: if l.kind.is_high() {
            LevelRole::Resistance
        } else {
            LevelRole::Support
        },
        price: l.price,
        from: l.exists_from,
        until,
    }
}

/// Los niveles de sesión (#967) de cada día de bolsa de las velas, activos desde que existen
/// hasta el cierre de esa sesión. Sin tick del instrumento, ninguno.
pub fn session_level_list(
    m15: &[Candle],
    session: &Session,
    base: &InstrumentId,
    cfg: &SessionFlowConfig,
) -> Vec<AbsorptionLevel> {
    use SessionLevelKind as K;
    let (Some(first), Some(last), Some(tick)) = (m15.first(), m15.last(), cfg.ticks.get(base))
    else {
        return Vec::new();
    };
    let mut out = Vec::new();
    // Un día de margen a cada lado: la sesión de un día local puede empezar el día UTC anterior.
    let mut day: NaiveDate = first.start.date_naive() - Days::new(1);
    let end = last.start.date_naive() + Days::new(1);
    while day <= end {
        if let Some(levels) = session_levels(m15, session, day, *tick, cfg) {
            for l in levels.levels {
                let role = match l.kind {
                    K::OrHigh | K::IbHigh | K::OnHigh | K::PdHigh => LevelRole::Resistance,
                    K::OrLow | K::IbLow | K::OnLow | K::PdLow => LevelRole::Support,
                    K::PdVah | K::PdPoc | K::PdVal => LevelRole::Both,
                };
                out.push(AbsorptionLevel {
                    origin: LevelOrigin::Session,
                    kind: name(&l.kind),
                    role,
                    price: l.price,
                    from: l.exists_from,
                    until: Some(levels.close),
                });
            }
        }
        let Some(next) = day.succ_opt() else { break };
        day = next;
    }
    out
}

/// Responde la ruta de la absorción.
pub async fn respond_absorption<S: AbsorptionStore>(
    store: &S,
    cfg: &AbsorptionViewConfig,
    calendar: &cfds_market_data::ExchangeCalendar,
    method: &str,
    query: Option<&str>,
    now: DateTime<Utc>,
) -> Reply {
    if method != "GET" {
        return text(405, "solo GET");
    }
    let Some(Ok(id)) = param(query, "instrument").map(str::parse::<InstrumentId>) else {
        return text(400, "falta ?instrument=<id> válido");
    };
    let source = match param(query, "source") {
        None => CandleSource::Futures,
        Some(s) => match CandleSource::parse(s) {
            Some(c) => c,
            None => return text(400, "source: futures, ibkr o ig"),
        },
    };
    let at = match param(query, "before") {
        None => now,
        Some(s) => match parse_before(s) {
            Some(t) => t.min(now),
            None => return text(400, "before: fecha RFC 3339 en UTC (…Z)"),
        },
    };
    let Some(session) = calendar.session_for(&id) else {
        return text(404, "instrumento sin bolsa");
    };
    // El CFD de IG no trae volumen: «sin datos», sin leer nada.
    let series = if source == CandleSource::Ig {
        AbsorptionSeries::default()
    } else {
        match store.series(&id, source, at, cfg).await {
            Ok(s) => s.unwrap_or_default(),
            Err(e) => {
                eprintln!("gateway: absorción de {id}: {e}");
                return text(500, "error interno");
            }
        }
    };
    let shown = &series.m15[series.show_from.min(series.m15.len())..];
    let volume = shown.iter().any(|c| c.volume.is_some());
    let events: Vec<Absorption> = if volume {
        let mut levels: Vec<AbsorptionLevel> = series.levels.iter().map(liquidity_level).collect();
        levels.extend(session_level_list(&series.m15, session, &id, &cfg.session));
        absorptions(&series.m15, &levels, Some(&cfg.pivots), &cfg.rules)
            .into_iter()
            .filter(|a| a.index >= series.show_from)
            .collect()
    } else {
        Vec::new()
    };
    let r = &cfg.rules;
    let view = View {
        instrument_id: id.to_string(),
        source: source.as_str(),
        timeframe: "15m",
        as_of: series
            .m15
            .last()
            .map(|c| c.end().to_rfc3339_opts(SecondsFormat::AutoSi, true)),
        volume,
        provisional: true,
        params: Params {
            median_bars: r.median_bars.get(),
            min_relative_volume: r.min_relative_volume.to_string(),
            max_range_atr: r.max_range_atr.to_string(),
            atr_period: r.atr_period.get(),
            touch_tolerance_atr: r.touch_tolerance_atr.to_string(),
            confirm_bars: r.confirm_bars.get(),
        },
        events: &events,
    };
    match serde_json::to_string(&view) {
        Ok(body) => Reply {
            status: 200,
            content_type: "application/json",
            body,
        },
        Err(_) => text(500, "error interno"),
    }
}

/// La absorción leída de PostgreSQL (solo lectura).
pub struct PgAbsorption<'a> {
    pub store: &'a PgStore,
    pub sources: &'a CandleSources,
}

impl AbsorptionStore for PgAbsorption<'_> {
    async fn series(
        &self,
        id: &InstrumentId,
        source: CandleSource,
        at: DateTime<Utc>,
        cfg: &AbsorptionViewConfig,
    ) -> Result<Option<AbsorptionSeries>, String> {
        let s = self.store;
        let err = |e: cfds_storage::StorageError| e.to_string();
        let ibkr = match source {
            CandleSource::Ibkr => match self.sources.ibkr_instrument(id) {
                Some(instrument) => Some(IbkrFeed {
                    source: &self.sources.ibkr.source,
                    instrument,
                    what_to_show: &self.sources.ibkr.what_to_show,
                }),
                None => return Ok(None),
            },
            _ => None,
        };
        let feed = match (source, &ibkr) {
            (CandleSource::Ig, _) => CandleFeed::Ig,
            (CandleSource::Futures, _) => CandleFeed::Futures(&self.sources.futures_source),
            (CandleSource::Ibkr, Some(f)) => CandleFeed::Ibkr(*f),
            (CandleSource::Ibkr, None) => return Ok(None),
        };
        let tf = Timeframe::M15;
        // Solo velas cerradas: la última que empezó a más tardar `at − 15 min`.
        let Some(last) = s
            .last_candle_start_from(feed, id, tf, at - tf.duration())
            .await
            .map_err(err)?
        else {
            return Ok(None);
        };
        let as_of = last + tf.duration();
        let show_at = as_of - cfg.show;
        let m15 = s
            .candles_from(feed, id, id, tf, show_at - cfg.warmup, as_of)
            .await
            .map_err(err)?;
        let show_from = m15.partition_point(|c| c.start < show_at);
        // Los niveles se guardaron bajo el instrumento derivado de la fuente (#259).
        let out = self.sources.instrument_for(source, id)?;
        let first = m15.first().map_or(show_at, |c| c.start);
        let levels = s
            .liquidity_levels(&out, first - cfg.levels, as_of)
            .await
            .map_err(err)?;
        Ok(Some(AbsorptionSeries {
            m15,
            levels,
            show_from,
        }))
    }
}
