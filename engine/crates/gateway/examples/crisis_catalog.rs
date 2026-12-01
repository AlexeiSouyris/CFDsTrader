//! Qué exámenes de crisis (#1040) se pueden rendir con los datos guardados, y el movimiento real
//! de cada pregunta (para revisar la config). Solo lee la base.
//!
//! ```text
//! DATABASE_URL=... cargo run -p cfds-gateway --example crisis_catalog
//! ```

use cfds_academy::AcademyConfig;
use cfds_academy::crisis::{CrisisConfig, CrisisError, CrisisSession, load_event};
use cfds_gateway::crisis_exam::PgCrisis;
use cfds_market_data::SplitConfig;
use cfds_storage::PgStore;

const CRISIS: &str = include_str!("../../../../config/crisis_exams.toml");
const ACADEMY: &str = include_str!("../../../../config/academy.toml");
const DATA_SPLIT: &str = include_str!("../../../../config/data_split.toml");

#[tokio::main(flavor = "current_thread")]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    let cfg = CrisisConfig::from_toml(CRISIS)?;
    let academy = AcademyConfig::from_toml(ACADEMY)?;
    let split = SplitConfig::from_toml(DATA_SPLIT)?;
    let store = PgStore::connect(&std::env::var("DATABASE_URL")?).await?;
    let pg = PgCrisis {
        store: &store,
        source: &academy.replay.futures_source,
    };
    for e in &cfg.events {
        match load_event(&pg, &split, e).await {
            Ok(data) => {
                println!("{}: disponible", e.id);
                let s = CrisisSession::new("cx-0000000000000000".into(), data);
                println!(
                    "  información en el último punto de control: {}",
                    s.view().info.len()
                );
                let r = s.grade(&cfg.scoring, &cfg.pass, cfg.version, chrono::Utc::now());
                for q in r.questions {
                    println!(
                        "  {} {} {}: base {} → {} ({} %), tramo {}",
                        q.id,
                        q.instrument_id,
                        q.outcome_end,
                        q.base_close,
                        q.outcome_close,
                        q.move_pct,
                        q.realized_bucket
                    );
                }
            }
            Err(CrisisError::Unavailable(m)) => println!("{}: NO disponible: {m}", e.id),
            Err(other) => return Err(other.into()),
        }
    }
    Ok(())
}
