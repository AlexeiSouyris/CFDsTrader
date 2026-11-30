//! Rutas de los interactivos «Interactivo» de las lecciones de la Academia (#925, unificadas en
//! #956). Un solo módulo y un solo despacho ([`route`]); cada submódulo atiende sus rutas y todo
//! lo calcula el motor (la UI no hace cuentas, CLAUDE.md §1). Ninguna ruta guarda nada ni toca el
//! riesgo, el paper o las órdenes.
//!
//! | Ruta | Contrato | Lección | Submódulo |
//! |---|---|---|---|
//! | `POST /api/v1/academy/widgets/position_pnl` | `academy_position_pnl.v1` | 1.2 | [`market`] |
//! | `POST /api/v1/academy/widgets/candle_spread` | `academy_candle_spread.v1` | 2.1 | [`market`] |
//! | `POST /api/v1/academy/widgets/news_fill` | `academy_news_fill.v1` | 2.3 | [`market`] |
//! | `POST /api/v1/academy/widgets/session_flow` | `academy_session_flow.v1` | 11.5–11.7 | [`market`] |
//! | `GET /api/v1/academy/tools/r` | `academy_tool_r.v1` | 7.1 | [`tools`] |
//! | `GET /api/v1/academy/tools/streak` | `academy_tool_streak.v1` | 7.4 | [`tools`] |
//! | `GET /api/v1/academy/tools/daily_vol` | `academy_tool_daily_vol.v1` | 6.3 | [`tools_data`] |
//! | `GET /api/v1/academy/tools/alpha_budget` | `academy_tool_alpha_budget.v1` | 10.2 | [`tools_data`] |
//! | `GET /api/v1/academy/tools/edge_filter` | `academy_tool_edge_filter.v1` | 10.2 | [`tools_data`] |
//! | `GET /api/v1/academy/tools/atr` | `academy_tool_atr.v1` | 6.1 | [`tools_data`] |
//! | `GET /api/v1/academy/tools/trend_r016` | `academy_tool_trend.v1` | 10.5 | [`tools_data`] ([`trend`]) |
//! | `GET /api/v1/academy/tools/fvg_placebo` | `academy_tool_fvg_placebo.v1` | 5.4 | [`tools_data`] ([`fvg`]) |
//!
//! - [`market`]: `POST` con el pedido en JSON y el token anti-CSRF de la Academia; velas y costos
//!   del replay (solo período de investigación) y publicaciones oficiales.
//! - [`tools`]: `GET` sin estado ni base (`cfds_risk::drill` con `config/risk.toml`).
//! - [`tools_data`]: `GET` de solo lectura sobre datos guardados o configuración.

pub mod fvg;
pub mod market;
pub mod tools;
pub mod tools_data;
pub mod trend;

pub use market::{PgReleases, is_widget_route, respond_widgets};
pub use tools::{is_academy_tools_route, respond_academy_tools};
pub use tools_data::{
    ATR_SHOW, AcademyDataDeps, DailyStore, M15Store, is_academy_data_route, parse_ledger,
    respond_academy_data,
};

/// Qué submódulo atiende una ruta de los interactivos.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WidgetRoute {
    /// `POST /api/v1/academy/widgets/*` ([`market`]).
    Market,
    /// Las `GET /api/v1/academy/tools/*` que leen datos o configuración ([`tools_data`]).
    Data,
    /// El resto de `GET /api/v1/academy/tools/*` ([`tools`]; las desconocidas dan 404 ahí).
    Tools,
}

/// El submódulo que atiende `path`, o `None` si no es una ruta de los interactivos. Va antes que
/// [`crate::academy::is_academy_route`], que también empieza con `/api/v1/academy/`.
pub fn route(path: &str) -> Option<WidgetRoute> {
    if is_widget_route(path) {
        Some(WidgetRoute::Market)
    } else if is_academy_data_route(path) {
        Some(WidgetRoute::Data)
    } else if is_academy_tools_route(path) {
        Some(WidgetRoute::Tools)
    } else {
        None
    }
}
