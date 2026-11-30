//! Herramientas de las lecciones que leen datos guardados o configuración (#925). Solo lectura.
//!
//! | Ruta | Contrato | Lección |
//! |---|---|---|
//! | `GET /api/v1/academy/tools/daily_vol?instrument=&days=` | `academy_tool_daily_vol.v1` | 6.3 |
//! | `GET /api/v1/academy/tools/alpha_budget` | `academy_tool_alpha_budget.v1` | 10.2 |
//! | `GET /api/v1/academy/tools/edge_filter?sigma=&cost=[&ic=]` | `academy_tool_edge_filter.v1` | 10.2 |
//! | `GET /api/v1/academy/tools/atr?instrument=&period=` | `academy_tool_atr.v1` | 6.1 |
//! | `GET /api/v1/academy/tools/trend_r016` | `academy_tool_trend.v1` | 10.5 |
//! | `GET /api/v1/academy/tools/fvg_placebo` | `academy_tool_fvg_placebo.v1` | 5.4 |
//!
//! - `daily_vol`: los últimos días de `daily_indicators` y `daily_vol_terciles` (lo que escribe el
//!   ejemplo `daily_indicators` de `cfds-ingest`), con los parámetros de `config/indicators.toml`.
//!   No recalcula nada.
//! - `alpha_budget`: `[alpha_budget]` de `config/research.toml` y el libro de
//!   `docs/analysis/registro-de-resultados.md` (leído al compilar, entre sus marcadores), con la
//!   apuesta máxima de hoy (`AlphaBudgetConfig::max_bet_for`) y lo que dejaría.
//! - `edge_filter`: `AlphaBudgetConfig::edge_filter` con los números que se escriben.
//! - `atr`: el ATR de Wilder (`cfds_indicators::wilder_atr`, el mismo de la capa del gráfico) con
//!   el período que se elige, sobre las últimas velas **cerradas** de 15 m de IG. Se calcula sobre
//!   [`ATR_LOAD`] velas y se devuelven las últimas [`ATR_SHOW`].

use std::future::Future;

use cfds_backtest::research::config::{AlphaBudgetConfig, ResearchConfig};
use cfds_core::{Candle, DailyIndicator, DailyVolTercile, InstrumentId, Timeframe};
use cfds_indicators::{DailyConfig, wilder_atr};
use cfds_storage::{CandleFeed, PgStore};
use chrono::{DateTime, Duration, NaiveDate, Utc};
use rust_decimal::Decimal;
use serde::Serialize;

use crate::{Reply, param};

const PREFIX: &str = "/api/v1/academy/tools/";
const ROUTES: [&str; 6] = [
    "daily_vol",
    "alpha_budget",
    "edge_filter",
    "atr",
    "trend_r016",
    "fvg_placebo",
];
/// Velas de 15 m que se muestran y las que se cargan (el resto es el calentamiento del ATR).
pub const ATR_SHOW: usize = 96;
pub const ATR_LOAD: usize = 600;
/// Períodos que acepta el deslizador.
pub const ATR_PERIODS: std::ops::RangeInclusive<usize> = 2..=100;
/// Días corridos hacia atrás donde se buscan las velas (fines de semana y feriados incluidos).
const ATR_LOOKBACK_DAYS: i64 = 21;
/// Días por defecto y máximos de la tabla de volatilidad.
const DEFAULT_DAYS: usize = 20;
const MAX_DAYS: usize = 120;
const LEDGER_START: &str = "<!-- libro-alfa:inicio -->";
const LEDGER_END: &str = "<!-- libro-alfa:fin -->";

/// `true` si la ruta es de este módulo (va antes que [`crate::academy_tools`]).
pub fn is_academy_data_route(path: &str) -> bool {
    path.strip_prefix(PREFIX)
        .is_some_and(|r| ROUTES.contains(&r))
}

/// Una fila del libro del presupuesto global, tal como está escrita.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct LedgerRow {
    pub date: String,
    pub hypothesis: String,
    pub reference: String,
    pub bet: String,
    pub cost: String,
    pub payout: String,
    pub wealth_before: String,
    pub wealth_after: String,
}

/// Lo que necesitan estas rutas, validado al arrancar.
#[derive(Debug, Clone)]
pub struct AcademyDataDeps {
    pub budget: AlphaBudgetConfig,
    /// El libro y la `W` de su última fila (en fracción). Un libro ilegible no frena el gateway:
    /// solo `alpha_budget` responde 500 con el motivo en el log.
    pub ledger: Result<(Vec<LedgerRow>, Decimal), String>,
    pub daily: DailyConfig,
    /// R016 mes a mes ([`crate::academy_trend`]). Como el libro: si no se lee, solo esa ruta falla.
    pub trend: Result<crate::academy_trend::TrendReport, String>,
    /// H5.1 mes a mes ([`crate::academy_fvg`]). Igual: si no se lee, solo esa ruta falla.
    pub fvg: Result<crate::academy_fvg::FvgReport, String>,
}

/// `"4,7500 %"` → `0.047500`.
fn percent_text(s: &str) -> Option<Decimal> {
    let t = s
        .trim()
        .strip_suffix('%')?
        .trim()
        .replace('.', "")
        .replace(',', ".");
    t.parse::<Decimal>().ok().map(|d| d / Decimal::ONE_HUNDRED)
}

/// Las filas del libro entre sus marcadores (sin el encabezado ni la línea `|---|`).
pub fn parse_ledger(md: &str) -> Result<Vec<LedgerRow>, String> {
    let body = md
        .split_once(LEDGER_START)
        .and_then(|(_, r)| r.split_once(LEDGER_END))
        .ok_or("el registro no tiene el libro del presupuesto global")?
        .0;
    let rows: Vec<LedgerRow> = body
        .lines()
        .map(str::trim)
        .filter(|l| l.starts_with('|'))
        .skip(2)
        .map(|l| {
            let c: Vec<String> = l
                .trim_matches('|')
                .split('|')
                .map(|x| x.trim().to_owned())
                .collect();
            if c.len() != 8 {
                return Err(format!("fila del libro con {} columnas: {l}", c.len()));
            }
            let mut it = c.into_iter();
            let mut next = || it.next().unwrap_or_default();
            Ok(LedgerRow {
                date: next(),
                hypothesis: next(),
                reference: next(),
                bet: next(),
                cost: next(),
                payout: next(),
                wealth_before: next(),
                wealth_after: next(),
            })
        })
        .collect::<Result<_, _>>()?;
    if rows.is_empty() {
        return Err("el libro del presupuesto global está vacío".into());
    }
    Ok(rows)
}

impl AcademyDataDeps {
    pub fn from_config(
        research: &str,
        indicators: &str,
        registro: &str,
        trend_csv: &str,
        fvg_csv: &str,
    ) -> Result<Self, String> {
        let budget = ResearchConfig::from_toml(research)?.alpha_budget;
        let ledger = parse_ledger(registro).and_then(|rows| {
            let last = rows.last().map(|r| r.wealth_after.as_str()).unwrap_or("");
            let w = percent_text(last).ok_or_else(|| format!("W del libro ilegible: {last:?}"))?;
            Ok((rows, w))
        });
        let trend = crate::academy_trend::trend_report(trend_csv);
        let fvg = crate::academy_fvg::fvg_report(fvg_csv);
        for e in [
            ledger.as_ref().err(),
            trend.as_ref().err(),
            fvg.as_ref().err(),
        ]
        .into_iter()
        .flatten()
        {
            eprintln!("gateway: herramientas de la Academia: {e}");
        }
        Ok(Self {
            budget,
            ledger,
            daily: DailyConfig::from_toml(indicators)?,
            trend,
            fvg,
        })
    }
}

/// Los indicadores y tercios guardados de un instrumento con día en `[from, to)`.
pub trait DailyStore: Sync {
    fn daily(
        &self,
        instrument: &InstrumentId,
        cfg: &DailyConfig,
        from: NaiveDate,
        to: NaiveDate,
    ) -> impl Future<Output = Result<(Vec<DailyIndicator>, Vec<DailyVolTercile>), String>> + Send;
}

/// Las velas cerradas de 15 m de IG de un instrumento: las que empezaron en `[from, to)`.
pub trait M15Store: Sync {
    fn m15(
        &self,
        instrument: &InstrumentId,
        from: DateTime<Utc>,
        to: DateTime<Utc>,
    ) -> impl Future<Output = Result<Vec<Candle>, String>> + Send;
}

impl M15Store for PgStore {
    async fn m15(
        &self,
        instrument: &InstrumentId,
        from: DateTime<Utc>,
        to: DateTime<Utc>,
    ) -> Result<Vec<Candle>, String> {
        self.candles_from(
            CandleFeed::Ig,
            instrument,
            instrument,
            Timeframe::M15,
            from,
            to,
        )
        .await
        .map_err(|e| e.to_string())
    }
}

impl DailyStore for PgStore {
    async fn daily(
        &self,
        instrument: &InstrumentId,
        cfg: &DailyConfig,
        from: NaiveDate,
        to: NaiveDate,
    ) -> Result<(Vec<DailyIndicator>, Vec<DailyVolTercile>), String> {
        let atr = u32::try_from(cfg.atr_period).unwrap_or(u32::MAX);
        let vol = u32::try_from(cfg.realized_vol_window).unwrap_or(u32::MAX);
        let ind = self
            .daily_indicators(instrument, atr, vol, from, to)
            .await
            .map_err(|e| e.to_string())?;
        let ter = self
            .daily_vol_terciles(instrument, vol, cfg.vol_tercile_years, from, to)
            .await
            .map_err(|e| e.to_string())?;
        Ok((ind, ter))
    }
}

fn text(status: u16, body: &str) -> Reply {
    Reply {
        status,
        content_type: "text/plain; charset=utf-8",
        body: body.to_owned(),
    }
}

fn json<T: Serialize>(v: &T) -> Reply {
    match serde_json::to_string(v) {
        Ok(body) => Reply {
            status: 200,
            content_type: "application/json",
            body,
        },
        Err(e) => internal(&e.to_string()),
    }
}

fn internal(e: &str) -> Reply {
    eprintln!("gateway: herramientas de la Academia: {e}");
    text(500, "error interno")
}

fn dec(d: Decimal, dp: u32) -> String {
    d.round_dp(dp).normalize().to_string()
}

/// Decimal sin signo de la query, como el contrato (`\d+(\.\d+)?`), hasta 12 cifras por lado.
fn positive(s: &str) -> Option<Decimal> {
    let mut parts = s.splitn(2, '.');
    let digits = |p: &str| !p.is_empty() && p.len() <= 12 && p.bytes().all(|b| b.is_ascii_digit());
    if !digits(parts.next().unwrap_or("")) || !parts.next().is_none_or(digits) {
        return None;
    }
    s.parse().ok()
}

#[derive(Serialize)]
struct DailyVolReply<'a> {
    instrument_id: &'a str,
    atr_period: usize,
    realized_vol_window: usize,
    vol_tercile_years: u32,
    indicators: Vec<DailyIndicator>,
    terciles: Vec<DailyVolTercile>,
}

#[derive(Serialize)]
struct BudgetReply<'a> {
    alpha: String,
    initial_wealth: String,
    start: String,
    max_bet: String,
    payout: String,
    edge_cost_factor: String,
    default_ic: String,
    wealth: String,
    next_bet: String,
    next_cost: String,
    wealth_after_next: String,
    ledger: &'a [LedgerRow],
}

#[derive(Serialize)]
struct AtrReply<'a> {
    instrument_id: &'a str,
    period: usize,
    candles: &'a [Candle],
    #[serde(serialize_with = "atr_values")]
    atr: &'a [Option<Decimal>],
}

fn atr_values<S: serde::Serializer>(v: &&[Option<Decimal>], s: S) -> Result<S::Ok, S::Error> {
    s.collect_seq(v.iter().map(|x| x.map(|d| dec(d, 6))))
}

#[derive(Serialize)]
struct EdgeReply {
    ic: String,
    ic_is_default: bool,
    sigma_h: String,
    cost: String,
    edge_cost_factor: String,
    gross_edge: String,
    threshold: String,
    passes: bool,
}

/// Atiende las rutas del módulo. `today` es la fecha UTC de hoy (el fin del rango, exclusivo, es
/// mañana).
pub async fn respond_academy_data<S: DailyStore + M15Store>(
    store: &S,
    deps: &AcademyDataDeps,
    method: &str,
    path: &str,
    query: Option<&str>,
    now: DateTime<Utc>,
) -> Reply {
    let today = now.date_naive();
    let rest = path.strip_prefix(PREFIX).unwrap_or_default();
    if !ROUTES.contains(&rest) {
        return text(404, "ruta desconocida");
    }
    if method != "GET" {
        return text(405, "solo GET");
    }
    match rest {
        "daily_vol" => {
            let Some(id) = param(query, "instrument").and_then(|s| s.parse::<InstrumentId>().ok())
            else {
                return text(400, "falta instrument");
            };
            let days = match param(query, "days") {
                None => DEFAULT_DAYS,
                Some(d) => match d.parse::<usize>() {
                    Ok(n) if (1..=MAX_DAYS).contains(&n) => n,
                    _ => return text(400, "days entre 1 y 120"),
                },
            };
            // con fines de semana y feriados, el doble de días corridos alcanza de sobra
            let from = today - Duration::days(i64::try_from(days * 2 + 14).unwrap_or(300));
            let to = today + Duration::days(1);
            match store.daily(&id, &deps.daily, from, to).await {
                Ok((mut ind, mut ter)) => {
                    ind.drain(..ind.len().saturating_sub(days));
                    ter.drain(..ter.len().saturating_sub(days));
                    json(&DailyVolReply {
                        instrument_id: id.as_str(),
                        atr_period: deps.daily.atr_period,
                        realized_vol_window: deps.daily.realized_vol_window,
                        vol_tercile_years: deps.daily.vol_tercile_years,
                        indicators: ind,
                        terciles: ter,
                    })
                }
                Err(e) => internal(&e),
            }
        }
        "atr" => {
            let Some(id) = param(query, "instrument").and_then(|s| s.parse::<InstrumentId>().ok())
            else {
                return text(400, "falta instrument");
            };
            let Some(period) = param(query, "period")
                .and_then(|p| p.parse::<usize>().ok())
                .filter(|p| ATR_PERIODS.contains(p))
            else {
                return text(400, "period entre 2 y 100");
            };
            // solo velas cerradas: las que empezaron a más tardar 15 minutos antes de ahora
            let to = now - Timeframe::M15.duration() + Duration::nanoseconds(1);
            let from = now - Duration::days(ATR_LOOKBACK_DAYS);
            match store.m15(&id, from, to).await {
                Ok(mut c) => {
                    c.drain(..c.len().saturating_sub(ATR_LOAD));
                    let atr = wilder_atr(&c, period);
                    let skip = c.len().saturating_sub(ATR_SHOW);
                    json(&AtrReply {
                        instrument_id: id.as_str(),
                        period,
                        candles: &c[skip..],
                        atr: &atr[skip..],
                    })
                }
                Err(e) => internal(&e),
            }
        }
        "trend_r016" => match &deps.trend {
            Ok(r) => json(r),
            Err(e) => internal(e),
        },
        "fvg_placebo" => match &deps.fvg {
            Ok(r) => json(r),
            Err(e) => internal(e),
        },
        "alpha_budget" => {
            let (ledger, wealth) = match &deps.ledger {
                Ok((rows, w)) => (rows.as_slice(), *w),
                Err(e) => return internal(e),
            };
            let b = &deps.budget;
            let bet = b.max_bet_for(wealth);
            let (cost, after) = if bet > Decimal::ZERO {
                (
                    AlphaBudgetConfig::cost(bet),
                    b.wealth_after(wealth, bet, Decimal::ZERO).unwrap_or(wealth),
                )
            } else {
                (Decimal::ZERO, wealth)
            };
            json(&BudgetReply {
                alpha: dec(b.alpha, 6),
                initial_wealth: dec(b.initial_wealth, 6),
                start: b.start.to_string(),
                max_bet: dec(b.max_bet, 6),
                payout: dec(b.payout, 6),
                edge_cost_factor: dec(b.edge_cost_factor, 4),
                default_ic: dec(b.default_ic, 4),
                wealth: dec(wealth, 6),
                next_bet: dec(bet, 6),
                next_cost: dec(cost, 6),
                wealth_after_next: dec(after, 6),
                ledger,
            })
        }
        _ => {
            let num = |n: &str| param(query, n).map(positive);
            let (Some(Some(sigma)), Some(Some(cost))) = (num("sigma"), num("cost")) else {
                return text(400, "faltan sigma y cost (decimales)");
            };
            let ic = match num("ic") {
                None => None,
                Some(Some(ic)) => Some(ic),
                Some(None) => return text(400, "ic tiene que ser decimal"),
            };
            match deps.budget.edge_filter(ic, sigma, cost) {
                Some((ic_used, gross, threshold, passes)) => json(&EdgeReply {
                    ic: dec(ic_used, 6),
                    ic_is_default: ic.is_none(),
                    sigma_h: dec(sigma, 6),
                    cost: dec(cost, 6),
                    edge_cost_factor: dec(deps.budget.edge_cost_factor, 4),
                    gross_edge: dec(gross, 6),
                    threshold: dec(threshold, 6),
                    passes,
                }),
                None => text(400, "sigma, cost e ic tienen que ser mayores que 0"),
            }
        }
    }
}
