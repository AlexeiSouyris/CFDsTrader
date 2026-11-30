//! Compara los indicadores del motor contra un CSV exportado de TradingView (#945). Guía paso a
//! paso: `docs/guides/comparar-con-tradingview.md`.
//!
//! ```text
//! # Solo la fórmula (motor sobre el OHLC de TradingView). No necesita la base.
//! cargo run -p cfds-ingest --bin tv_compare -- ~/cfds-golden/us500_1h.csv
//!
//! # Fórmula + precios + total contra nuestras velas (lee PostgreSQL, solo lectura).
//! DATABASE_URL=... cargo run -p cfds-ingest --bin tv_compare -- ~/cfds-golden/us500_1h.csv \
//!     --instrument US500 --timeframe 1h --out docs/analysis/2026-12-tradingview-us500-1h.md
//! ```
//!
//! Parámetros (tolerancia, calentamiento, alias de columnas) en `config/tv_compare.toml`; otra
//! ruta con `--config`. El informe no copia precios de la exportación (el repo es público): solo
//! diferencias, conteos y horas. Termina con código 1 si alguna fórmula no coincide.

use std::path::PathBuf;

use cfds_core::{InstrumentId, Timeframe};
use cfds_indicators::{TvCompareConfig, compare, parse_tv_csv};
use cfds_storage::PgStore;
use chrono::TimeDelta;

const USAGE: &str = "uso: tv_compare <export.csv> [--instrument ID --timeframe 15m|1h] \
                     [--out informe.md] [--config tv_compare.toml]";

#[tokio::main(flavor = "current_thread")]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mut args = std::env::args().skip(1);
    let mut csv: Option<PathBuf> = None;
    let mut instrument: Option<InstrumentId> = None;
    let mut timeframe: Option<Timeframe> = None;
    let mut out: Option<PathBuf> = None;
    let mut config =
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../../config/tv_compare.toml");
    while let Some(a) = args.next() {
        let mut value = || args.next().ok_or(format!("falta el valor de {a}\n{USAGE}"));
        match a.as_str() {
            "--instrument" => instrument = Some(value()?.parse()?),
            "--timeframe" => timeframe = Some(value()?.parse()?),
            "--out" => out = Some(value()?.into()),
            "--config" => config = value()?.into(),
            _ if a.starts_with("--") || csv.is_some() => return Err(USAGE.into()),
            _ => csv = Some(a.into()),
        }
    }
    let csv = csv.ok_or(USAGE)?;
    let cfg = TvCompareConfig::from_toml(&std::fs::read_to_string(&config)?)
        .map_err(|e| format!("{}: {e}", config.display()))?;
    let export = parse_tv_csv(&std::fs::read_to_string(&csv)?, &cfg)
        .map_err(|e| format!("{}: {e}", csv.display()))?;
    if export.indicators.is_empty() {
        return Err(format!(
            "la exportación no tiene columnas de SMA, EMA ni ATR (columnas: {}). Usá el script \
             de la guía o un alias en {}",
            export.ignored.join(", "),
            config.display()
        )
        .into());
    }

    let ours = match (&instrument, timeframe) {
        (Some(id), Some(tf)) => {
            let store = PgStore::connect(&std::env::var("DATABASE_URL")?).await?;
            let first = export.bars[0].time;
            let last = export.bars[export.bars.len() - 1].time;
            let from = first - TimeDelta::days(i64::from(cfg.history_days));
            let candles = store.candles(id, tf, from, last + tf.duration()).await?;
            if candles.is_empty() {
                return Err(
                    format!("no hay velas {id} {} entre {from} y {last}", tf.as_str()).into(),
                );
            }
            Some(candles)
        }
        (None, None) => None,
        _ => return Err("--instrument y --timeframe van juntos".into()),
    };

    let report = compare(&export, ours.as_deref(), &cfg);
    let title = match (&instrument, timeframe) {
        (Some(id), Some(tf)) => format!(
            "Indicadores del motor contra TradingView: {id} {}",
            tf.as_str()
        ),
        _ => "Indicadores del motor contra TradingView (solo fórmula)".to_owned(),
    };
    let md = report.to_markdown(&title);
    match &out {
        Some(path) => {
            std::fs::write(path, &md)?;
            println!("informe en {}", path.display());
        }
        None => print!("{md}"),
    }
    if !report.formulas_match() {
        eprintln!("alguna fórmula no coincide con TradingView: ver el informe");
        std::process::exit(1);
    }
    Ok(())
}
