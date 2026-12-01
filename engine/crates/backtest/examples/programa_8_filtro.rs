//! Programa 8 (#1083, #1108), punto 12 autorizado por el dueño el 01-12-2026 («Correr solo el
//! filtro (Recommended)»): **σ_h** del filtro de borde bruto
//! (`docs/analysis/2026-12-programa-8-vwap-fade-preregistro.md` §7). Dato descriptivo: desvío
//! estándar muestral del cambio del cierre del ES en 60 velas de 1 m, con la vela inicial y la
//! final dentro de la misma sesión de contado (XNYS, con feriados y cierres tempranos de
//! `config/holidays/XNYS.toml`) y del mismo contrato, inicial desde el 01-02-2013. Las ventanas
//! se superponen (una por vela). **No usa ninguna señal** (ni VWAP, ni bandas, ni niveles, ni
//! régimen), no calcula P/L ni cuenta eventos (el punto 13 no se corre). El fuera de muestra no
//! se carga. Estudio: no guarda nada en la base.
//!
//! ```text
//! DATABASE_URL=...?options=-c%20default_transaction_read_only%3Don \
//! cargo run --release -p cfds-backtest --example programa_8_filtro -- US500
//! ```

use std::path::PathBuf;

use cfds_backtest::research::stats::std_dev;
use cfds_core::InstrumentId;
use cfds_market_data::{Catalog, ExchangeCalendar, FuturesFeeds};
use cfds_storage::PgStore;
use chrono::{DateTime, TimeDelta, Utc};
use rust_decimal::prelude::ToPrimitive;

macro_rules! cfg {
    ($f:literal) => {
        include_str!(concat!("../../../../config/", $f))
    };
}

/// Período de σ_h del pre-registro (§7.2).
const EVAL_FROM: &str = "2013-02-01T00:00:00Z";
/// Inicio del fuera de muestra (`config/analytics.toml` `oos_from`): no se carga nada desde acá.
const OOS_FROM: &str = "2025-11-01T00:00:00Z";
const SECOND_HALF_FROM: &str = "2021-01-01T00:00:00Z";
/// Horizonte de §3.5 (60 velas de 1 m).
const HOLD_BARS: usize = 60;
/// Fuente de `futures_bars_1m` (`config/candle_sources.toml`).
const SOURCE: &str = "databento";

#[tokio::main(flavor = "current_thread")]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    let id: InstrumentId = std::env::args()
        .nth(1)
        .ok_or("uso: programa_8_filtro US500")?
        .parse()?;
    let eval_from: DateTime<Utc> = EVAL_FROM.parse()?;
    let oos: DateTime<Utc> = OOS_FROM.parse()?;
    let half: DateTime<Utc> = SECOND_HALF_FROM.parse()?;

    let catalog = Catalog::from_toml(cfg!("instruments.toml"))?;
    let config_dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../../config");
    let calendar = ExchangeCalendar::load(&config_dir, catalog.exchange_map())?;
    let session = calendar.session_for(&id).ok_or("sin sesión")?.clone();
    let feeds = FuturesFeeds::from_toml(cfg!("databento.toml"))?;
    let feed = feeds.get(&id).ok_or("sin futuro en databento.toml")?;
    let store = PgStore::connect(&std::env::var("DATABASE_URL")?).await?;

    let bars = store
        .futures_bars(SOURCE, &feed.dataset, &feed.symbol, &id, eval_from, oos)
        .await?;
    if bars.last().is_some_and(|b| b.start >= oos) {
        return Err("se cargó una vela del fuera de muestra".into());
    }
    println!(
        "══ {id} ({} {}): {} velas de 1m en [{eval_from}, {oos})",
        feed.dataset,
        feed.symbol,
        bars.len()
    );

    let minute = TimeDelta::minutes(1);
    let mut deltas: [Vec<f64>; 3] = [Vec::new(), Vec::new(), Vec::new()];
    let mut closes = Vec::new();
    let mut sessions = 0usize;
    let (first, last) = match (bars.first(), bars.last()) {
        (Some(f), Some(l)) => (f.start.date_naive(), l.start.date_naive()),
        _ => return Err("sin velas".into()),
    };
    let mut d = first;
    while d <= last {
        if let Some(Some((open, close))) = session.hours(d)
            && open >= eval_from
            && close <= oos
        {
            let lo = bars.partition_point(|b| b.start < open);
            let hi = bars.partition_point(|b| b.start + minute <= close);
            if hi > lo {
                sessions += 1;
            }
            // Índices consecutivos de la sesión: 60 velas guardadas (un minuto sin operaciones
            // no tiene vela, como en el programa 7).
            for a in lo..hi.saturating_sub(HOLD_BARS) {
                let b = a + HOLD_BARS;
                if bars[a].contract_id != bars[b].contract_id {
                    continue;
                }
                let x = (bars[b].close - bars[a].close).to_f64().unwrap_or(f64::NAN);
                deltas[0].push(x);
                deltas[if bars[a].start < half { 1 } else { 2 }].push(x);
                closes.push(bars[a].close);
            }
        }
        d = d.succ_opt().ok_or("fecha")?;
    }
    closes.sort();
    let sd = |v: &[f64]| std_dev(v).unwrap_or(f64::NAN);
    println!("sesiones: {sessions}");
    println!(
        "σ_h ({HOLD_BARS} velas de 1m, sesión, mismo contrato): {:.3} puntos (n = {}); 2013-02 → 2020: {:.3} (n = {}); 2021 → 2025-10: {:.3} (n = {}); mediana del cierre {}",
        sd(&deltas[0]),
        deltas[0].len(),
        sd(&deltas[1]),
        deltas[1].len(),
        sd(&deltas[2]),
        deltas[2].len(),
        closes.get(closes.len() / 2).copied().unwrap_or_default()
    );
    Ok(())
}
