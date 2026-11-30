//! Rutas de los interactivos de las lecciones (#925). Todo lo calcula `cfds_academy::widgets`; el
//! gateway lee el pedido y responde. Ninguna guarda nada ni toca el riesgo, el paper o las órdenes:
//! son `POST` solo para mandar el pedido en JSON, con los mismos chequeos que el resto de la
//! Academia ([`crate::paper::write_guard`]).
//!
//! | Ruta | Contrato |
//! |---|---|
//! | `POST /api/v1/academy/widgets/position_pnl` | `academy_position_pnl.v1#/$defs/request` → `academy_position_pnl.v1` (lección 1.2) |
//! | `POST /api/v1/academy/widgets/candle_spread` | `academy_candle_spread.v1#/$defs/request` → `academy_candle_spread.v1` (lección 2.1) |
//!
//! Las velas son las del replay (`[replay]` de `config/academy.toml`: sus instrumentos, su fuente
//! y el período de investigación de `config/data_split.toml`) y los costos, los del catálogo.

use cfds_academy::AcademyConfig;
use cfds_academy::replay::BarStore;
use cfds_academy::widgets::{
    CandleSpreadRequest, PositionPnlRequest, WidgetError, candle_spread, position_pnl,
};
use cfds_backtest::research::program4::SplitMix64;
use chrono::{DateTime, Utc};
use serde::de::DeserializeOwned;

use crate::Reply;
use crate::academy::AcademyRoutes;
use crate::academy_replay::ReplayDeps;
use crate::paper::{HttpIn, write_guard};

const PREFIX: &str = "/api/v1/academy/widgets/";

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
        WidgetError::NoData(_) | WidgetError::NoCandle(_) => text(503, &e.to_string()),
        WidgetError::Store(msg) => {
            eprintln!("gateway: interactivos: {msg}");
            text(500, "error interno")
        }
    }
}

fn parse<T: DeserializeOwned>(body: &[u8], what: &str) -> Result<T, Reply> {
    serde_json::from_slice(body).map_err(|e| text(400, &format!("no es un {what} válido: {e}")))
}

/// Atiende las rutas de los interactivos. `bars` son las velas del replay.
pub async fn respond_widgets<B: BarStore>(
    bars: &B,
    deps: &ReplayDeps,
    academy: &AcademyConfig,
    routes: &AcademyRoutes,
    token: Option<&str>,
    req: HttpIn<'_>,
    now: DateTime<Utc>,
) -> Reply {
    let name = req.path.strip_prefix(PREFIX).unwrap_or_default();
    if !matches!(name, "position_pnl" | "candle_spread") {
        return text(404, "ese interactivo no existe");
    }
    if req.method != "POST" {
        return text(405, "solo POST");
    }
    if let Some(refused) = write_guard(token, &req, routes.max_body_bytes) {
        return refused;
    }
    match name {
        "position_pnl" => match parse::<PositionPnlRequest>(req.body, "pedido de position_pnl") {
            Ok(r) => position_pnl(&r).map_or_else(error, |v| json(&v)),
            Err(reply) => reply,
        },
        _ => {
            let r: CandleSpreadRequest = match parse(req.body, "pedido de candle_spread") {
                Ok(r) => r,
                Err(reply) => return reply,
            };
            let ids = &academy.replay.instruments;
            let Some(costs) = r
                .instrument_id
                .as_ref()
                .or(ids.first())
                .and_then(|id| deps.costs.get(id))
            else {
                return text(400, "ese instrumento no está en el replay de la Academia");
            };
            let seed = match r.seed.as_deref().map(str::parse::<u64>) {
                Some(Ok(s)) => s,
                Some(Err(_)) => return text(400, "seed tiene que ser un entero de 64 bits"),
                None => {
                    let nanos = now.timestamp_nanos_opt().unwrap_or_default();
                    SplitMix64::new(u64::try_from(nanos).unwrap_or_default()).next_u64()
                }
            };
            let max_draws = usize::try_from(academy.replay.max_draws).unwrap_or(usize::MAX);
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
