//! Liquidez en el marco ICT/SMC (spec §5.4). Definiciones objetivas y parametrizadas
//! (`config/liquidity.toml`); todo se evalúa en velas **cerradas** y con pivotes **confirmados**.
//!
//! La spec describe los largos; los cortos son el espejo exacto.

pub mod absorption;
pub mod config;
pub mod fvg;
pub mod imbalance;
pub mod levels;
pub mod order_blocks;
pub mod profile;
pub mod rejection;
pub mod session_flow;
pub mod stats;
pub mod structure;
pub mod sweep;

pub use absorption::{
    Absorption, AbsorptionConfig, AbsorptionLevel, AbsorptionSide, Confirmation, LevelOrigin,
    LevelRole, PivotLevels, TouchedLevel, absorptions,
};
pub use config::LiquidityConfig;
pub use fvg::{Fvg, fvg_touches_at, fvgs_up_to};
pub use imbalance::{ImbalanceConfig, OhlcBar, displacement, imbalance_series};
pub use levels::{
    LevelsConfig, RoundNumbersConfig, SessionWindow, is_active_at, liquidity_levels,
    round_number_levels,
};
pub use order_blocks::{OrderBlock, order_block_touches_at, order_blocks};
pub use rejection::{Rejection, RejectionInputs, RejectionVia, rejection_state_at};
pub use session_flow::{
    Divergence, Exhaustion, FlowBar, SessionFlowConfig, SessionLevel, SessionLevelKind,
    SessionLevels, estimated_delta, prior_session, session_flow, session_levels,
};
pub use stats::{StatsBar, StatsConfig, fvg_events, fvg_stats, gap_stats, opening_gaps};
pub use structure::{BreakKind, StructureBreak, recent_choch, structure_breaks};
pub use sweep::{
    Sweep, SweepVolumeConfig, SweepWithVolume, relative_volume, sweeps_at, sweeps_with_volume_at,
};

/// Lado de la operación que sugiere una señal.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Side {
    Long,
    Short,
}

impl From<Side> for cfds_core::OrderSide {
    fn from(s: Side) -> Self {
        match s {
            Side::Long => Self::Long,
            Side::Short => Self::Short,
        }
    }
}
