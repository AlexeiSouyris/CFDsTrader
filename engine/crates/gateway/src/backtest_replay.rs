//! Backtest visual (#965): corre el backtest de una estrategia sobre las velas de futuros
//! guardadas y devuelve la línea de tiempo vela por vela (`backtest_replay.v1`). Todo el cálculo
//! es de `cfds_backtest` (`replay::prepare_futures` y `replay::timeline`, que usan `run_checked`
//! o `plans_from_spec` + `run_plans`); acá solo se lee la base y se arma la respuesta.
//!
//! | Ruta | Contrato |
//! |---|---|
//! | `GET /api/v1/backtest/replay/options` | `backtest_replay.v1#/$defs/options` |
//! | `POST /api/v1/backtest/replay` | `backtest_replay.v1#/$defs/request` → `backtest_replay.v1` |
//!
//! El `POST` no escribe nada, pero lleva los chequeos de escritura del gateway (token anti-CSRF,
//! JSON y tope del body) porque manda una spec y hace trabajo pesado. Un tramo que llega al fuera
//! de muestra se rechaza (la separación sale de la última vela de futuros guardada, como en el
//! Laboratorio), y uno más largo que `[backtest_replay] max_days` también, con el tope en el
//! mensaje: hay que partirlo. A diferencia del Laboratorio, esta corrida **no** es un ensayo: no
//! se guarda ni cuenta para el Sharpe deflactado; es para mirar, no para medir.

use std::future::Future;
use std::path::Path;

use cfds_backtest::lab::{StrategyCatalog, StrategySpec, validate_spec};
use cfds_backtest::replay::{Prepared, ReplayInputs, ReplayStrategy, Timeline};
use cfds_backtest::{
    AccountFx, BacktestConfig, DailyRates, FundingRates, FuturesBasis, FxRates, Setup,
    setup_from_catalog, splice_rates,
};
use cfds_core::candle::utc_z;
use cfds_core::{Candle, FxRate, InstrumentId, ReferenceRate, Timeframe, decimal_str};
use cfds_market_data::{
    CandleSources, Catalog, ExchangeCalendar, RateSegment, RollDay, SplitConfig,
    TradingWindowConfig, ValidationConfig, plan,
};
use cfds_risk::RiskConfig;
use cfds_storage::CandleFeed;
use cfds_strategy::Configs;
use chrono::{DateTime, TimeDelta, Utc};
use rust_decimal::Decimal;
use serde::{Deserialize, Serialize};

use crate::lab::{PgLabStore, internal, json};
use crate::paper::{HttpIn, write_guard};
use crate::{Reply, text};

pub const ROUTE: &str = "/api/v1/backtest/replay";
pub const OPTIONS: &str = "/api/v1/backtest/replay/options";

/// `true` si la ruta es de este módulo.
pub fn is_backtest_replay_route(path: &str) -> bool {
    path == ROUTE || path == OPTIONS
}

/// `[backtest_replay]` de `config/gateway.toml`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ReplayLimits {
    pub max_days: u32,
    pub warmup_days: u32,
    pub max_body_bytes: usize,
}

impl ReplayLimits {
    pub fn from_toml(text: &str) -> Result<Self, String> {
        #[derive(Deserialize)]
        struct Raw {
            backtest_replay: RawLimits,
        }
        #[derive(Deserialize)]
        #[serde(deny_unknown_fields)]
        struct RawLimits {
            max_days: u32,
            warmup_days: u32,
            max_body_bytes: usize,
        }
        let r = toml::from_str::<Raw>(text)
            .map_err(|e| format!("gateway.toml [backtest_replay]: {e}"))?
            .backtest_replay;
        if r.max_days == 0 || r.warmup_days == 0 || r.max_body_bytes == 0 {
            return Err(
                "gateway.toml [backtest_replay]: todos los valores tienen que ser > 0".into(),
            );
        }
        Ok(Self {
            max_days: r.max_days,
            warmup_days: r.warmup_days,
            max_body_bytes: r.max_body_bytes,
        })
    }
}

/// Lo que necesita el backtest visual, validado al arrancar.
#[derive(Debug, Clone)]
pub struct BacktestReplayDeps {
    pub limits: ReplayLimits,
    pub instruments: Catalog,
    pub sources: CandleSources,
    pub calendar: ExchangeCalendar,
    pub validation: ValidationConfig,
    pub window: TradingWindowConfig,
    pub strategy: Configs,
    pub risk: RiskConfig,
    pub backtest: BacktestConfig,
    /// El catálogo del Laboratorio: sus mercados son los instrumentos con velas de futuros, y
    /// valida las specs.
    pub lab_catalog: StrategyCatalog,
    pub split_cfg: SplitConfig,
    /// Desde dónde cuenta la separación de datos (`[worker] load_from` del Laboratorio).
    pub load_from: DateTime<Utc>,
}

/// Los archivos de `config/` que lee, por nombre.
pub struct ReplayConfigTexts<'a> {
    pub gateway: &'a str,
    pub data_validation: &'a str,
    pub trading_window: &'a str,
    pub patterns: &'a str,
    pub liquidity: &'a str,
    pub indicators: &'a str,
    pub strategy: &'a str,
}

impl BacktestReplayDeps {
    #[allow(
        clippy::too_many_arguments,
        reason = "cada config ya validada por el gateway al arrancar"
    )]
    pub fn from_config(
        texts: &ReplayConfigTexts,
        config_dir: &Path,
        instruments: &Catalog,
        sources: &CandleSources,
        risk: &RiskConfig,
        backtest: &BacktestConfig,
        lab_catalog: &StrategyCatalog,
        split_cfg: &SplitConfig,
        load_from: DateTime<Utc>,
    ) -> Result<Self, String> {
        let e = |e: &dyn std::fmt::Display| e.to_string();
        Ok(Self {
            limits: ReplayLimits::from_toml(texts.gateway)?,
            instruments: instruments.clone(),
            sources: sources.clone(),
            calendar: ExchangeCalendar::load(config_dir, instruments.exchange_map())
                .map_err(|x| e(&x))?,
            validation: ValidationConfig::from_toml(texts.data_validation).map_err(|x| e(&x))?,
            window: TradingWindowConfig::from_toml(texts.trading_window)?,
            strategy: cfds_runner::strategy_from_toml(
                texts.patterns,
                texts.liquidity,
                texts.indicators,
                texts.strategy,
            )?,
            risk: risk.clone(),
            backtest: *backtest,
            lab_catalog: lab_catalog.clone(),
            split_cfg: *split_cfg,
            load_from,
        })
    }
}

/// Inicio de la primera y de la última vela guardadas.
pub type CandleRange = Option<(DateTime<Utc>, DateTime<Utc>)>;

/// Lo que se lee de la base. En producción, PostgreSQL ([`PgLabStore`]).
pub trait ReplayStore: Sync {
    /// Inicio de la primera y de la última vela de 15m de futuros guardadas de `id`.
    fn range(&self, id: &InstrumentId) -> impl Future<Output = Result<CandleRange, String>> + Send;
    /// Velas de futuros de `id` con inicio en `[from, to)`, en orden.
    fn candles(
        &self,
        id: &InstrumentId,
        timeframe: Timeframe,
        from: DateTime<Utc>,
        to: DateTime<Utc>,
    ) -> impl Future<Output = Result<Vec<Candle>, String>> + Send;
    /// Valores de `series` publicados hasta `until`.
    fn reference_rates(
        &self,
        series: &str,
        until: DateTime<Utc>,
    ) -> impl Future<Output = Result<Vec<ReferenceRate>, String>> + Send;
    /// Tipos de `pair` publicados hasta `until`.
    fn fx_rates(
        &self,
        pair: &str,
        until: DateTime<Utc>,
    ) -> impl Future<Output = Result<Vec<FxRate>, String>> + Send;
}

impl ReplayStore for PgLabStore {
    async fn range(&self, id: &InstrumentId) -> Result<CandleRange, String> {
        self.store
            .futures_candle_range(&self.futures_source, id, Timeframe::M15)
            .await
            .map_err(|e| e.to_string())
    }

    async fn candles(
        &self,
        id: &InstrumentId,
        timeframe: Timeframe,
        from: DateTime<Utc>,
        to: DateTime<Utc>,
    ) -> Result<Vec<Candle>, String> {
        let feed = CandleFeed::Futures(&self.futures_source);
        self.store
            .candles_from(feed, id, id, timeframe, from, to)
            .await
            .map_err(|e| e.to_string())
    }

    async fn reference_rates(
        &self,
        series: &str,
        until: DateTime<Utc>,
    ) -> Result<Vec<ReferenceRate>, String> {
        self.store
            .reference_rates(series, until)
            .await
            .map_err(|e| e.to_string())
    }

    async fn fx_rates(&self, pair: &str, until: DateTime<Utc>) -> Result<Vec<FxRate>, String> {
        self.store
            .fx_rates(pair, until)
            .await
            .map_err(|e| e.to_string())
    }
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum EngineStrategy {
    Confluence,
}

#[derive(Debug, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub(crate) enum StrategyChoice {
    Engine { id: EngineStrategy },
    Lab { spec: Box<StrategySpec> },
}

/// `backtest_replay.v1#/$defs/request`.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct ReplayRequest {
    strategy: StrategyChoice,
    instrument_id: InstrumentId,
    timeframe: Timeframe,
    #[serde(with = "utc_z")]
    from: DateTime<Utc>,
    #[serde(with = "utc_z")]
    to: DateTime<Utc>,
    #[serde(with = "decimal_str")]
    initial_equity: Decimal,
}

#[derive(Debug, Serialize)]
struct StrategyMeta {
    kind: &'static str,
    id: Option<&'static str>,
    label: String,
    spec_sha256: Option<String>,
    #[serde(with = "decimal_str::option")]
    cost_multiplier: Option<Decimal>,
}

/// `backtest_replay.v1`.
#[derive(Debug, Serialize)]
struct ReplayResponse {
    strategy: StrategyMeta,
    instrument_id: InstrumentId,
    candle_source: &'static str,
    source_label: String,
    timeframe: Timeframe,
    execution_timeframe: Timeframe,
    #[serde(with = "utc_z")]
    from: DateTime<Utc>,
    #[serde(with = "utc_z")]
    to: DateTime<Utc>,
    #[serde(with = "utc_z")]
    warmup_from: DateTime<Utc>,
    #[serde(with = "utc_z")]
    holdout_start: DateTime<Utc>,
    #[serde(with = "decimal_str")]
    initial_equity: Decimal,
    account_currency: String,
    #[serde(flatten)]
    timeline: Timeline,
    suspicious_candles: usize,
    rolls: usize,
    notes: Vec<String>,
}

#[derive(Debug, Serialize)]
struct OptionStrategy {
    kind: &'static str,
    id: &'static str,
    label: &'static str,
    timeframes: Vec<Timeframe>,
}

#[derive(Debug, Serialize)]
struct OptionInstrument {
    instrument_id: InstrumentId,
    #[serde(with = "utc_z")]
    first_candle: DateTime<Utc>,
    #[serde(with = "utc_z")]
    holdout_start: DateTime<Utc>,
}

/// `backtest_replay.v1#/$defs/options`.
#[derive(Debug, Serialize)]
struct ReplayOptions {
    max_days: u32,
    warmup_days: u32,
    source_label: String,
    strategies: Vec<OptionStrategy>,
    instruments: Vec<OptionInstrument>,
}

pub(crate) const CONFLUENCE_LABEL: &str = "Confluencia del motor (spec §6)";

/// Atiende las dos rutas. `token` es el token local esperado (`None`: escritura apagada).
pub async fn respond_backtest_replay<S: ReplayStore>(
    store: &S,
    deps: &BacktestReplayDeps,
    token: Option<&str>,
    req: HttpIn<'_>,
) -> Reply {
    match (req.method, req.path) {
        ("GET", OPTIONS) => options(store, deps).await,
        ("POST", ROUTE) => replay(store, deps, token, &req).await,
        (_, OPTIONS) => text(405, "solo GET"),
        (_, ROUTE) => text(405, "solo POST"),
        _ => text(404, "ruta desconocida"),
    }
}

/// Primera vela guardada e inicio del fuera de muestra de `id`, o la respuesta de error.
pub(crate) async fn split_of<S: ReplayStore>(
    store: &S,
    deps: &BacktestReplayDeps,
    id: &InstrumentId,
) -> Result<(DateTime<Utc>, cfds_market_data::DataSplit), Reply> {
    let (first, last) = match store.range(id).await {
        Ok(Some(r)) => r,
        Ok(None) => {
            return Err(text(
                409,
                &format!("sin velas de futuros guardadas de {id}"),
            ));
        }
        Err(e) => return Err(internal(e)),
    };
    let split = plan(deps.load_from, last, &deps.split_cfg)
        .map_err(|e| text(409, &format!("separación de datos de {id}: {e}")))?;
    Ok((first, split))
}

/// `true` si el catálogo tiene todo para operar `id` y su vencimiento se calcula con el
/// calendario (el oro, con `contract_change`, necesita el contrato de cada vela).
pub(crate) fn runnable(deps: &BacktestReplayDeps, id: &InstrumentId) -> bool {
    deps.sources
        .roll
        .get(id)
        .is_some_and(|r| *r != RollDay::ContractChange)
        && setup_from_catalog(
            &deps.instruments,
            id,
            deps.strategy,
            deps.risk.clone(),
            deps.backtest,
            Decimal::ONE,
        )
        .is_ok()
}

async fn options<S: ReplayStore>(store: &S, deps: &BacktestReplayDeps) -> Reply {
    let mut instruments = Vec::new();
    for m in deps
        .lab_catalog
        .markets
        .iter()
        .filter(|m| runnable(deps, &m.instrument_id))
    {
        match split_of(store, deps, &m.instrument_id).await {
            Ok((first, split)) => instruments.push(OptionInstrument {
                instrument_id: m.instrument_id.clone(),
                first_candle: first,
                holdout_start: split.out_of_sample.start,
            }),
            // sin velas o sin separación posible: no se ofrece
            Err(r) if r.status == 409 => {}
            Err(r) => return r,
        }
    }
    json(&ReplayOptions {
        max_days: deps.limits.max_days,
        warmup_days: deps.limits.warmup_days,
        source_label: deps.sources.futures_label.clone(),
        strategies: vec![OptionStrategy {
            kind: "engine",
            id: "confluence",
            label: CONFLUENCE_LABEL,
            timeframes: vec![Timeframe::M15],
        }],
        instruments,
    })
}

/// Tipo de referencia diario de `segments`, empalmado (#467).
async fn spliced<S: ReplayStore>(
    store: &S,
    segments: &[RateSegment],
    to: DateTime<Utc>,
) -> Result<DailyRates, Reply> {
    let mut rows = Vec::with_capacity(segments.len());
    for s in segments {
        rows.push(
            store
                .reference_rates(&s.series, to)
                .await
                .map_err(internal)?,
        );
    }
    let label: Vec<&str> = segments.iter().map(|s| s.series.as_str()).collect();
    let label = label.join("→");
    splice_rates(segments, rows, &label)
        .ok_or_else(|| text(409, &format!("no hay valores de {label} guardados")))
}

/// El `Setup` del catálogo con la financiación diaria guardada, el tipo de cambio (si hace falta)
/// y la base del futuro. Sin un dato, error: nunca se inventa.
pub(crate) async fn setup_for<S: ReplayStore>(
    store: &S,
    deps: &BacktestReplayDeps,
    id: &InstrumentId,
    equity: Decimal,
    to: DateTime<Utc>,
    rolls: &[DateTime<Utc>],
) -> Result<(Setup, String), Reply> {
    let mut setup = setup_from_catalog(
        &deps.instruments,
        id,
        deps.strategy,
        deps.risk.clone(),
        deps.backtest,
        equity,
    )
    .map_err(|e| text(422, &e.to_string()))?;
    let series = deps
        .instruments
        .instruments
        .get(id)
        .and_then(|s| s.terms.funding_benchmark.value())
        .ok_or_else(|| {
            text(
                422,
                "el instrumento no tiene tipo de referencia de financiación",
            )
        })?
        .clone();
    let rates = store.reference_rates(&series, to).await.map_err(internal)?;
    let daily = DailyRates::new(rates)
        .ok_or_else(|| text(409, &format!("no hay valores de {series} guardados")))?;
    setup.funding_rates = FundingRates::Daily(daily);
    if let AccountFx::Missing { pair } = &setup.account_to_instrument {
        let rows = store.fx_rates(pair, to).await.map_err(internal)?;
        let fx = FxRates::new(rows)
            .ok_or_else(|| text(409, &format!("no hay tipos de {pair} guardados")))?;
        setup.account_to_instrument = AccountFx::Daily(fx);
    }
    let basis = deps.sources.basis.instruments.get(id).ok_or_else(|| {
        text(
            422,
            &format!("falta futures.basis.rates.{id} en config/candle_sources.toml (#467)"),
        )
    })?;
    let rate = spliced(store, &basis.rate, to).await?;
    let dividends = match &basis.dividends {
        Some(d) => Some(FundingRates::Daily(spliced(store, d, to).await?)),
        None => None,
    };
    setup.futures_basis = Some(FuturesBasis {
        rate: FundingRates::Daily(rate),
        dividends,
        rolls: rolls.to_vec(),
    });
    Ok((setup, series))
}

async fn replay<S: ReplayStore>(
    store: &S,
    deps: &BacktestReplayDeps,
    token: Option<&str>,
    req: &HttpIn<'_>,
) -> Reply {
    if let Some(refused) = write_guard(token, req, deps.limits.max_body_bytes) {
        return refused;
    }
    let r: ReplayRequest = match serde_json::from_slice(req.body) {
        Ok(r) => r,
        Err(e) => return text(400, &format!("no es un pedido válido: {e}")),
    };
    if r.initial_equity <= Decimal::ZERO {
        return text(400, "initial_equity tiene que ser mayor que 0");
    }
    if r.from >= r.to {
        return text(400, "from tiene que ser anterior a to");
    }
    let max = TimeDelta::days(i64::from(deps.limits.max_days));
    if r.to - r.from > max {
        return text(
            422,
            &format!(
                "el tramo pasa el máximo de {} días por reproducción: partilo en tramos más cortos",
                deps.limits.max_days
            ),
        );
    }
    let id = &r.instrument_id;
    if !deps
        .lab_catalog
        .markets
        .iter()
        .any(|m| &m.instrument_id == id)
    {
        return text(
            404,
            "ese instrumento no tiene velas de futuros en el catálogo",
        );
    }
    let (_, split) = match split_of(store, deps, id).await {
        Ok(s) => s,
        Err(reply) => return reply,
    };
    let holdout = split.out_of_sample.start;
    if r.to > holdout {
        return text(
            422,
            &format!(
                "el tramo toca el fuera de muestra (desde {}): solo se reproduce el período de \
                 investigación",
                holdout.format("%Y-%m-%d %H:%M UTC")
            ),
        );
    }
    let (kind, spec) = match r.strategy {
        StrategyChoice::Engine {
            id: EngineStrategy::Confluence,
        } => {
            if r.timeframe != Timeframe::M15 {
                return text(422, "la confluencia del motor decide en 15m");
            }
            ("engine", None)
        }
        StrategyChoice::Lab { spec } => {
            let mut spec = *spec;
            if &spec.market.instrument_id != id || spec.market.timeframe != r.timeframe {
                return text(
                    422,
                    "el instrumento y el timeframe tienen que ser los de la spec",
                );
            }
            spec.period.from = r.from;
            spec.period.to = r.to;
            match validate_spec(&spec, &deps.lab_catalog, &split) {
                Ok(v) => ("lab", Some(v)),
                Err(errors) => {
                    let msg: Vec<String> = errors
                        .iter()
                        .map(|e| format!("{}: {}", e.path, e.message))
                        .collect();
                    return text(422, &format!("la spec no es válida: {}", msg.join("; ")));
                }
            }
        }
    };

    let warmup_from = r.from - TimeDelta::days(i64::from(deps.limits.warmup_days));
    let load = |tf| store.candles(id, tf, warmup_from, r.to);
    let (raw_m15, raw_h1) = match (load(Timeframe::M15).await, load(Timeframe::H1).await) {
        (Ok(a), Ok(b)) => (a, b),
        (Err(e), _) | (_, Err(e)) => return internal(e),
    };
    let prepared: Prepared = match cfds_backtest::replay::prepare_futures(
        id,
        &raw_m15,
        &raw_h1,
        &deps.calendar,
        &deps.validation,
        &deps.window,
        &deps.sources,
    ) {
        Ok(p) => p,
        Err(e) => return text(409, &e),
    };
    let (setup, funding_series) =
        match setup_for(store, deps, id, r.initial_equity, r.to, &prepared.rolls).await {
            Ok(s) => s,
            Err(reply) => return reply,
        };
    let Some(session) = deps.calendar.session_for(id) else {
        return text(409, &format!("{id}: sin bolsa en el calendario"));
    };
    let strategy = match &spec {
        Some(v) => ReplayStrategy::Lab(v),
        None => ReplayStrategy::Confluence,
    };
    let timeline = match cfds_backtest::replay::timeline(&ReplayInputs {
        strategy,
        prepared: &prepared,
        session,
        setup: &setup,
        from: r.from,
        to: r.to,
    }) {
        Ok(t) => t,
        Err(e) => return text(409, &e.to_string()),
    };
    let mut notes = vec![
        format!(
            "Velas guardadas de {}. Los costos usan el spread de config, no uno medido.",
            deps.sources.futures_label
        ),
        format!(
            "Financiación (swap) con el tipo diario {funding_series} de config/instruments.toml, \
             menos lo que la base del futuro ya descontó (#467)."
        ),
        "Sin filtro de spread (§7.3) ni filtro de noticias de alto impacto (§7.2): no hay spread \
         medido ni calendario guardado para estas fechas."
            .to_owned(),
        "Mirar no es medir: esta reproducción no se guarda ni cuenta como ensayo. Para medir una \
         idea, el Laboratorio (que registra cada corrida)."
            .to_owned(),
    ];
    let (label, spec_sha256, cost_multiplier) = match &spec {
        Some(v) => {
            if v.spec.cost_multiplier != Decimal::ONE {
                notes.push(format!(
                    "El informe del Laboratorio multiplica los costos por {}; acá se muestran tal \
                     como se ejecutan (× 1).",
                    v.spec.cost_multiplier.normalize()
                ));
            }
            let blocks: Vec<&str> = v.spec.entry.iter().map(|b| b.kind.as_str()).collect();
            (
                format!("Laboratorio: {}", blocks.join(" + ")),
                Some(v.spec_sha256.clone()),
                Some(v.spec.cost_multiplier),
            )
        }
        None => {
            notes.push(
                "Sin ajuste de noticias del puntaje (§9): no hay interpretaciones guardadas para \
                 estas fechas."
                    .to_owned(),
            );
            (CONFLUENCE_LABEL.to_owned(), None, None)
        }
    };
    let account_currency = deps
        .instruments
        .account_currency
        .value()
        .map(ToString::to_string)
        .unwrap_or_default();
    json(&ReplayResponse {
        strategy: StrategyMeta {
            kind,
            id: (kind == "engine").then_some("confluence"),
            label,
            spec_sha256,
            cost_multiplier,
        },
        instrument_id: id.clone(),
        candle_source: "futures",
        source_label: deps.sources.futures_label.clone(),
        timeframe: r.timeframe,
        execution_timeframe: Timeframe::M15,
        from: r.from,
        to: r.to,
        warmup_from,
        holdout_start: holdout,
        initial_equity: r.initial_equity,
        account_currency,
        timeline,
        suspicious_candles: prepared.suspicious,
        rolls: prepared.rolls.len(),
        notes,
    })
}
