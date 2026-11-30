//! Rutas de los interactivos de las lecciones (#925). Todo lo calcula `cfds_academy::widgets`; el
//! gateway lee el pedido y responde. Ninguna guarda nada ni toca el riesgo, el paper o las órdenes:
//! son `POST` solo para mandar el pedido en JSON, con los mismos chequeos que el resto de la
//! Academia ([`crate::paper::write_guard`]).
//!
//! | Ruta | Contrato |
//! |---|---|
//! | `POST /api/v1/academy/widgets/position_pnl` | `academy_position_pnl.v1#/$defs/request` → `academy_position_pnl.v1` (lección 1.2) |
//! | `POST /api/v1/academy/widgets/candle_spread` | `academy_candle_spread.v1#/$defs/request` → `academy_candle_spread.v1` (lección 2.1) |
//! | `POST /api/v1/academy/widgets/news_fill` | `academy_news_fill.v1#/$defs/request` → `academy_news_fill.v1` (lección 2.3) |
//! | `POST /api/v1/academy/widgets/session_flow` | `academy_session_flow.v1#/$defs/request` → `academy_session_flow.v1` (lecciones 11.5 a 11.7, #967) |
//!
//! Las velas son las del replay (`[replay]` de `config/academy.toml`: sus instrumentos, su fuente
//! y el período de investigación de `config/data_split.toml`), los costos, los del catálogo, y
//! las publicaciones oficiales, las de `official_releases` ([`PgReleases`]).

use cfds_academy::AcademyConfig;
use cfds_academy::replay::BarStore;
use cfds_academy::session_flow::{SessionFlowRequest, session_flow_day};
use cfds_academy::widgets::{
    CandleSpreadRequest, NewsFillRequest, NewsRelease, PositionPnlRequest, ReleaseStore,
    WidgetError, candle_spread, news_fill, position_pnl,
};
use cfds_backtest::research::program4::SplitMix64;
use cfds_storage::PgStore;
use chrono::{DateTime, Utc};
use serde::de::DeserializeOwned;

use crate::Reply;
use crate::academy::AcademyRoutes;
use crate::academy_replay::ReplayDeps;
use crate::paper::{HttpIn, write_guard};

const PREFIX: &str = "/api/v1/academy/widgets/";

/// Las publicaciones oficiales guardadas (`official_releases`, ADR 0016), sin las canceladas.
pub struct PgReleases<'a>(pub &'a PgStore);

impl ReleaseStore for PgReleases<'_> {
    async fn releases(
        &self,
        from: DateTime<Utc>,
        to: DateTime<Utc>,
    ) -> Result<Vec<NewsRelease>, String> {
        let rows = self
            .0
            .official_releases_between(from, to, to)
            .await
            .map_err(|e| e.to_string())?;
        Ok(rows
            .into_iter()
            .filter(|r| r.status != "cancelled")
            .map(|r| NewsRelease {
                series: r.series,
                published_at: r.published_at,
            })
            .collect())
    }
}

/// `true` si la ruta es de este módulo.
pub fn is_widget_route(path: &str) -> bool {
    path.starts_with(PREFIX)
}

fn text(status: u16, body: &str) -> Reply {
    Reply {
        status,
        content_type: "text/plain; charset=utf-8",
        body: body.to_owned(),
    }
}

fn json<T: serde::Serialize>(v: &T) -> Reply {
    match serde_json::to_string(v) {
        Ok(body) => Reply {
            status: 200,
            content_type: "application/json",
            body,
        },
        Err(e) => {
            eprintln!("gateway: interactivos: {e}");
            text(500, "error interno")
        }
    }
}

fn error(e: WidgetError) -> Reply {
    match e {
        WidgetError::Invalid(_) => text(400, &e.to_string()),
        WidgetError::NoData(_) | WidgetError::NoCandle(_) | WidgetError::NoRelease(_) => {
            text(503, &e.to_string())
        }
        WidgetError::Store(msg) => {
            eprintln!("gateway: interactivos: {msg}");
            text(500, "error interno")
        }
    }
}

fn parse<T: DeserializeOwned>(body: &[u8], what: &str) -> Result<T, Reply> {
    serde_json::from_slice(body).map_err(|e| text(400, &format!("no es un {what} válido: {e}")))
}

/// La semilla del pedido o, si no vino, una nueva a partir de la hora.
fn seed_of(given: Option<&str>, now: DateTime<Utc>) -> Result<u64, Reply> {
    match given.map(str::parse::<u64>) {
        Some(Ok(s)) => Ok(s),
        Some(Err(_)) => Err(text(400, "seed tiene que ser un entero de 64 bits")),
        None => {
            let nanos = now.timestamp_nanos_opt().unwrap_or_default();
            Ok(SplitMix64::new(u64::try_from(nanos).unwrap_or_default()).next_u64())
        }
    }
}

/// Atiende las rutas de los interactivos. `bars` son las velas del replay y `releases`, las
/// publicaciones oficiales.
#[allow(clippy::too_many_arguments)]
pub async fn respond_widgets<B: BarStore, R: ReleaseStore>(
    bars: &B,
    releases: &R,
    deps: &ReplayDeps,
    academy: &AcademyConfig,
    routes: &AcademyRoutes,
    token: Option<&str>,
    req: HttpIn<'_>,
    now: DateTime<Utc>,
) -> Reply {
    let name = req.path.strip_prefix(PREFIX).unwrap_or_default();
    if !matches!(
        name,
        "position_pnl" | "candle_spread" | "news_fill" | "session_flow"
    ) {
        return text(404, "ese interactivo no existe");
    }
    if req.method != "POST" {
        return text(405, "solo POST");
    }
    if let Some(refused) = write_guard(token, &req, routes.max_body_bytes) {
        return refused;
    }
    let max_draws = usize::try_from(academy.replay.max_draws).unwrap_or(usize::MAX);
    let ids = &academy.replay.instruments;
    match name {
        "session_flow" => {
            let Some(flow) = deps.session_flow.as_ref() else {
                return text(
                    503,
                    "el interactivo de niveles de sesión no está configurado",
                );
            };
            let r: SessionFlowRequest = match parse(req.body, "pedido de session_flow") {
                Ok(r) => r,
                Err(reply) => return reply,
            };
            let seed = match seed_of(r.seed.as_deref(), now) {
                Ok(s) => s,
                Err(reply) => return reply,
            };
            match session_flow_day(bars, &deps.split, ids, flow, &r, seed, max_draws).await {
                Ok(v) => json(&v),
                Err(e) => error(e),
            }
        }
        "news_fill" => {
            let r: NewsFillRequest = match parse(req.body, "pedido de news_fill") {
                Ok(r) => r,
                Err(reply) => return reply,
            };
            let Some(costs) = r
                .instrument_id
                .as_ref()
                .or(ids.first())
                .and_then(|id| deps.costs.get(id))
            else {
                return text(400, "ese instrumento no está en el replay de la Academia");
            };
            let seed = match seed_of(r.seed.as_deref(), now) {
                Ok(s) => s,
                Err(reply) => return reply,
            };
            match news_fill(bars, releases, &deps.split, ids, costs, &r, seed, max_draws).await {
                Ok(v) => json(&v),
                Err(e) => error(e),
            }
        }
        "position_pnl" => match parse::<PositionPnlRequest>(req.body, "pedido de position_pnl") {
            Ok(r) => position_pnl(&r).map_or_else(error, |v| json(&v)),
            Err(reply) => reply,
        },
        _ => {
            let r: CandleSpreadRequest = match parse(req.body, "pedido de candle_spread") {
                Ok(r) => r,
                Err(reply) => return reply,
            };
            let Some(costs) = r
                .instrument_id
                .as_ref()
                .or(ids.first())
                .and_then(|id| deps.costs.get(id))
            else {
                return text(400, "ese instrumento no está en el replay de la Academia");
            };
            let seed = match seed_of(r.seed.as_deref(), now) {
                Ok(s) => s,
                Err(reply) => return reply,
            };
            match candle_spread(
                bars,
                &deps.split,
                ids,
                costs.costs.spread,
                &r,
                seed,
                max_draws,
            )
            .await
            {
                Ok(v) => json(&v),
                Err(e) => error(e),
            }
        }
    }
}
