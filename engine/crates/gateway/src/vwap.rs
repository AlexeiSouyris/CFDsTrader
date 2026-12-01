//! VWAP de sesión de la vista del gráfico (#1087): el campo `vwap` de `liquidity_view.v1`
//! (`contracts/session_vwap.v1`). No calcula nada propio: arma las sesiones del instrumento
//! (`config/sessions.toml`) y llama a [`cfds_indicators::session_vwap`] con `config/vwap.toml`.
//!
//! Calentamiento: si la primera vela de la vista cae a mitad de una sesión, quien llama pasa
//! también las velas de esa sesión anteriores a la vista ([`ViewVwap::anchor_open`]); se calcula
//! con todas y se devuelve solo lo de la vista. Así el valor de una vela cerrada no depende de
//! dónde empiece la vista.

use cfds_core::{Candle, InstrumentId, decimal_str};
use cfds_indicators::{SessionWindow, VwapConfig, VwapPoint, has_volume, session_vwap};
use cfds_market_data::{ExchangeCalendar, Session};
use chrono::{DateTime, TimeDelta, Utc};
use rust_decimal::Decimal;
use serde::Serialize;

/// Lo que necesita el bloque: `config/vwap.toml` y la sesión de cada instrumento.
#[derive(Debug, Clone)]
pub struct ViewVwap {
    pub config: VwapConfig,
    pub calendar: ExchangeCalendar,
}

/// `contracts/session_vwap.v1`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct SessionVwapView {
    pub exchange: Option<String>,
    pub anchor: &'static str,
    pub price: &'static str,
    #[serde(serialize_with = "ser_list")]
    pub bands: Vec<Decimal>,
    pub min_bars: usize,
    pub status: &'static str,
    pub points: Vec<Option<PointView>>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct PointView {
    #[serde(with = "decimal_str::signed")]
    pub vwap: Decimal,
    #[serde(with = "decimal_str")]
    pub sd: Decimal,
    #[serde(serialize_with = "ser_list")]
    pub upper: Vec<Decimal>,
    #[serde(serialize_with = "ser_list")]
    pub lower: Vec<Decimal>,
}

/// Una lista de decimales como strings (con signo: las bandas de abajo pueden ser negativas).
fn ser_list<S: serde::Serializer>(v: &[Decimal], s: S) -> Result<S::Ok, S::Error> {
    s.collect_seq(v.iter().map(Decimal::to_string))
}

impl From<VwapPoint> for PointView {
    fn from(p: VwapPoint) -> Self {
        Self {
            vwap: p.vwap,
            sd: p.sd,
            upper: p.upper,
            lower: p.lower,
        }
    }
}

/// Las sesiones de `session` que se solapan con `[from, to]`, en orden (los días fuera de lo
/// que cubre el archivo de feriados no tienen sesión: sin dato, no se inventa).
pub fn session_windows(
    session: &Session,
    from: DateTime<Utc>,
    to: DateTime<Utc>,
) -> Vec<SessionWindow> {
    let mut out = Vec::new();
    let mut day = session.trading_day(from);
    let last = session.trading_day(to);
    while day <= last {
        if let Some(Some((open, close))) = session.hours(day)
            && close > from
            && open <= to
        {
            out.push(SessionWindow { open, close });
        }
        let Some(next) = day.succ_opt() else { break };
        day = next;
    }
    out
}

impl ViewVwap {
    /// Si la primera vela `first` cae dentro de una sesión que abrió antes, esa apertura: las
    /// velas de `[apertura, first.start)` son el calentamiento.
    pub fn anchor_open(&self, id: &InstrumentId, first: &Candle) -> Option<DateTime<Utc>> {
        let session = self.calendar.session_for(id)?;
        let (open, close) = session.hours(session.trading_day(first.start))??;
        (open < first.start && first.end() <= close).then_some(open)
    }

    /// El bloque de las velas `view`, calculado también con `warmup` (las de su sesión anteriores
    /// a la vista, en orden). `id` es el instrumento del catálogo (su sesión).
    pub fn block(&self, id: &InstrumentId, warmup: &[Candle], view: &[Candle]) -> SessionVwapView {
        let session = self.calendar.session_for(id);
        let mut out = SessionVwapView {
            exchange: session.map(|s| s.exchange.clone()),
            anchor: "session_open",
            price: "hlc3",
            bands: self.config.bands.clone(),
            min_bars: self.config.min_bars,
            status: "ok",
            points: Vec::new(),
        };
        let Some(session) = session else {
            out.status = "no_session";
            return out;
        };
        if !has_volume(view) {
            out.status = "no_volume";
            return out;
        }
        let all: Vec<Candle> = warmup.iter().chain(view).cloned().collect();
        let (Some(first), Some(last)) = (all.first(), all.last()) else {
            return out;
        };
        // Un día de margen a cada lado: las sesiones que cruzan la medianoche abren el anterior.
        let windows = session_windows(
            session,
            first.start - TimeDelta::days(1),
            last.end() + TimeDelta::days(1),
        );
        out.points = session_vwap(&all, &windows, &self.config)
            .into_iter()
            .skip(warmup.len())
            .map(|p| p.map(PointView::from))
            .collect();
        out
    }
}
