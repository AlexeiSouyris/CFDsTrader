//! «Lente Bruni» del gráfico (#968), **solo lectura**:
//!
//! | Ruta | Contrato |
//! |---|---|
//! | `GET /api/v1/bruni_lens?instrument=<id>[&source=futures\|ibkr\|ig][&before=<UTC>]` | `bruni_lens.v1` |
//!
//! Las velas cerradas de 15 m de la fuente (las mismas de la vista de liquidez) más, si la fuente
//! tiene volumen, las barras de 1 minuto para el perfil de cada sesión del CME: Databento (NQ)
//! con `futures` e IBKR (MNQ) con `ibkr`. El CFD de IG no trae volumen: con `ig` las condiciones
//! de volumen y del perfil salen `no_data`. Los días con roll y con datos fuertes (las mismas
//! series de `[program4]` y `[program4_c]`) salen de `official_releases`, publicados hasta el
//! cierre de la última vela. Todo lo calcula `cfds_backtest::research::bruni_lens` con los
//! valores congelados de `config/research.toml`.
//!
//! Educativa: no es una señal de operar, no guarda nada ni toca el riesgo, el paper o las órdenes.

use std::collections::BTreeSet;
use std::future::Future;

use cfds_backtest::research::bruni_lens::{LensInputs, LensRules, LensView, bruni_lens};
use cfds_backtest::research::program4::{release_days, roll_days};
use cfds_backtest::research::program4_c::release_dates;
use cfds_backtest::research::{ChampionshipConfig, Program4Config, ResearchConfig};
use cfds_core::{Candle, FuturesBar, InstrumentId, Timeframe};
use cfds_market_data::{CandleSource, CandleSources, ExchangeCalendar, FuturesFeeds};
use cfds_storage::{CandleFeed, IbkrFeed, PgStore};
use chrono::{DateTime, TimeDelta, Utc};
use serde::Deserialize;

use crate::{Reply, param, parse_before};

pub const PATH: &str = "/api/v1/bruni_lens";

pub fn is_bruni_lens_route(path: &str) -> bool {
    path == PATH
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Raw {
    instruments: Vec<InstrumentId>,
    show_days: u32,
    lookback_days: u32,
}

#[derive(Deserialize)]
struct File {
    bruni_lens: Raw,
}

/// `[bruni_lens]` de `config/gateway.toml` y los valores congelados del programa 4.
#[derive(Debug, Clone)]
pub struct LensConfig {
    pub instruments: Vec<InstrumentId>,
    pub show: TimeDelta,
    /// Hasta dónde se busca el último vencimiento (la estructura arranca ahí).
    pub lookback: TimeDelta,
    pub cfg4: Program4Config,
    pub cfg: ChampionshipConfig,
}

impl LensConfig {
    pub fn from_toml(gateway: &str, research: &str) -> Result<Self, String> {
        let raw = toml::from_str::<File>(gateway)
            .map_err(|e| format!("config/gateway.toml [bruni_lens]: {e}"))?
            .bruni_lens;
        if raw.instruments.is_empty() || raw.show_days == 0 || raw.lookback_days <= raw.show_days {
            return Err(
                "[bruni_lens]: instrumentos, show_days > 0 y lookback_days > show_days".into(),
            );
        }
        let r = ResearchConfig::from_toml(research)?;
        Ok(Self {
            instruments: raw.instruments,
            show: TimeDelta::days(i64::from(raw.show_days)),
            lookback: TimeDelta::days(i64::from(raw.lookback_days)),
            cfg4: r.program4,
            cfg: r.program4_c,
        })
    }
}

/// Lo que la lente necesita leer. `releases_*`: horas programadas de los datos fuertes de A
/// (`[program4]`) y de C (`[program4_c]`).
#[derive(Debug, Clone, Default)]
pub struct LensSeries {
    pub m15: Vec<Candle>,
    pub bars: Option<Vec<FuturesBar>>,
    pub rolls: Vec<DateTime<Utc>>,
    pub releases_a: Vec<DateTime<Utc>>,
    pub releases_c: Vec<DateTime<Utc>>,
    /// Primera vela que se muestra (antes: calentamiento).
    pub show_from: usize,
}

/// De dónde salen las velas. En producción, PostgreSQL ([`PgLens`]).
pub trait LensStore: Sync {
    /// Las velas cerradas hasta `at`, o `None` si la fuente no tiene velas.
    fn series(
        &self,
        id: &InstrumentId,
        source: CandleSource,
        at: DateTime<Utc>,
        cfg: &LensConfig,
    ) -> impl Future<Output = Result<Option<LensSeries>, String>> + Send;
}

fn text(status: u16, body: &str) -> Reply {
    Reply {
        status,
        content_type: "text/plain; charset=utf-8",
        body: body.to_owned(),
    }
}

/// Responde la ruta de la lente.
pub async fn respond_bruni_lens<S: LensStore>(
    store: &S,
    cfg: &LensConfig,
    calendar: &ExchangeCalendar,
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
    if !cfg.instruments.contains(&id) {
        return text(
            404,
            "la lente solo existe para los instrumentos donde se congelaron las reglas",
        );
    }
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
        return text(500, "instrumento sin bolsa");
    };
    let series = match store.series(&id, source, at, cfg).await {
        Ok(s) => s.unwrap_or_default(),
        Err(e) => {
            eprintln!("gateway: lente Bruni de {id}: {e}");
            return text(500, "error interno");
        }
    };
    let rolled = roll_days(session, &series.rolls);
    let excluded_a: BTreeSet<_> = rolled
        .union(&release_days(session, &series.releases_a))
        .copied()
        .collect();
    let excluded_c: BTreeSet<_> = rolled
        .union(&release_dates(session, &series.releases_c))
        .copied()
        .collect();
    let lens = bruni_lens(
        &LensInputs {
            m15: &series.m15,
            bars: series.bars.as_deref(),
            rolls: &series.rolls,
            session,
            excluded_a: &excluded_a,
            excluded_c: &excluded_c,
            show_from: series.show_from,
            hide_dates: false,
        },
        &cfg.cfg4,
        &cfg.cfg,
    );
    let view = LensView::new(
        id.to_string(),
        source.as_str().to_owned(),
        series.m15.last().map(Candle::end),
        LensRules::new(&cfg.cfg4, &cfg.cfg),
        lens,
    );
    match serde_json::to_string(&view) {
        Ok(body) => Reply {
            status: 200,
            content_type: "application/json",
            body,
        },
        Err(_) => text(500, "error interno"),
    }
}

/// Contrato de una barra de IBKR como número estable (FNV-1a de su nombre): el perfil solo
/// necesita saber si dos barras son del mismo contrato.
fn contract_number(contract: &str) -> u64 {
    contract.bytes().fold(0xcbf2_9ce4_8422_2325, |h, b| {
        (h ^ u64::from(b)).wrapping_mul(0x0100_0000_01b3)
    })
}

/// La lente leída de PostgreSQL (solo lectura).
pub struct PgLens<'a> {
    pub store: &'a PgStore,
    pub sources: &'a CandleSources,
    pub feeds: &'a FuturesFeeds,
    pub calendar: &'a ExchangeCalendar,
}

impl LensStore for PgLens<'_> {
    async fn series(
        &self,
        id: &InstrumentId,
        source: CandleSource,
        at: DateTime<Utc>,
        cfg: &LensConfig,
    ) -> Result<Option<LensSeries>, String> {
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
        let all = s
            .candles_from(feed, id, id, tf, show_at - cfg.lookback, as_of)
            .await
            .map_err(err)?;
        let session = self
            .calendar
            .session_for(id)
            .ok_or("instrumento sin bolsa")?;
        // Vencimientos del calendario público (también con el CFD, que no vence: así la
        // estructura se reinicia en los mismos instantes y no depende de dónde empieza la
        // ventana). La serie arranca en el último antes de lo que se muestra.
        let all_rolls = self.sources.roll_instants(id, session, &all)?;
        let anchor = all_rolls
            .iter()
            .rev()
            .find(|r| **r <= show_at)
            .copied()
            .unwrap_or_else(|| all.first().map_or(show_at, |c| c.start));
        let first = all.partition_point(|c| c.start < anchor);
        let m15 = all[first..].to_vec();
        let rolls: Vec<_> = all_rolls.into_iter().filter(|r| *r > anchor).collect();
        let show_from = m15.partition_point(|c| c.start < show_at);
        // Barras de 1 minuto: el perfil de una vela usa solo su sesión y la anterior.
        let from = show_at - TimeDelta::days(5);
        let bars = match (source, &ibkr) {
            (CandleSource::Futures, _) => match self.feeds.get(id) {
                Some(f) => Some(
                    s.futures_bars(
                        &self.sources.futures_source,
                        &f.dataset,
                        &f.symbol,
                        id,
                        from,
                        as_of,
                    )
                    .await
                    .map_err(err)?,
                ),
                None => None,
            },
            (CandleSource::Ibkr, Some(f)) => Some(
                s.ibkr_minute_bars(f, from, as_of)
                    .await
                    .map_err(err)?
                    .into_iter()
                    .filter_map(|r| {
                        Some(FuturesBar {
                            source: r.source,
                            dataset: "ibkr".into(),
                            symbol: r.instrument_id,
                            instrument_id: id.clone(),
                            contract_id: contract_number(&r.contract),
                            start: r.start,
                            open: r.open,
                            high: r.high,
                            low: r.low,
                            close: r.close,
                            volume: rust_decimal::prelude::ToPrimitive::to_u64(&r.volume?)?,
                        })
                    })
                    .collect(),
            ),
            _ => None,
        };
        let scheduled = |list: &[(String, String)], rescheduled: bool| {
            let list = list.to_vec();
            async move {
                let mut out = Vec::new();
                for (src, series) in &list {
                    let rows = s.official_releases(src, series, as_of).await.map_err(err)?;
                    out.extend(
                        rows.iter()
                            .filter(|r| {
                                r.status == "scheduled"
                                    || (rescheduled && r.status == "rescheduled")
                            })
                            .filter_map(|r| r.scheduled_at),
                    );
                }
                Ok::<_, String>(out)
            }
        };
        // Lo mismo que leyeron los ejemplos de H4.1 (solo programados) y de H4.3 (también
        // reprogramados).
        let releases_a = scheduled(&cfg.cfg4.strong_releases, false).await?;
        let releases_c = scheduled(&cfg.cfg.strong_releases, true).await?;
        Ok(Some(LensSeries {
            m15,
            bars,
            rolls,
            releases_a,
            releases_c,
            show_from,
        }))
    }
}
