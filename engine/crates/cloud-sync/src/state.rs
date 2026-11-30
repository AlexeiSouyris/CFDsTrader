//! Checkpoint local de la sincronización: hasta dónde subió cada tabla.
//!
//! Es un JSON chico en `logs/` (fuera del repo). Si se pierde, la próxima corrida vuelve a
//! mandar todo y la nube no duplica nada (`ON CONFLICT DO NOTHING`). Guarda a qué nube apunta
//! (servidor, base y usuario, **nunca** la contraseña): si cambia, arranca de cero.

use std::collections::BTreeMap;
use std::path::Path;

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};

/// El último par (cursor, clave) subido de una tabla.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Checkpoint {
    pub cursor: DateTime<Utc>,
    pub key: String,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct SyncState {
    /// `servidor/base/usuario` de la nube (sin contraseña).
    pub target: String,
    pub tables: BTreeMap<String, Checkpoint>,
}

impl SyncState {
    /// Lee el checkpoint. Sin archivo, ilegible o de otra nube: vacío (se sube todo de nuevo).
    pub fn load(path: &Path, target: &str) -> Self {
        let fresh = || Self {
            target: target.to_owned(),
            tables: BTreeMap::new(),
        };
        match std::fs::read_to_string(path) {
            Ok(text) => match serde_json::from_str::<Self>(&text) {
                Ok(s) if s.target == target => s,
                _ => fresh(),
            },
            Err(_) => fresh(),
        }
    }

    /// Guarda el checkpoint de forma atómica (archivo temporal y renombre).
    pub fn save(&self, path: &Path) -> std::io::Result<()> {
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir)?;
        }
        let tmp = path.with_extension("json.tmp");
        let text = serde_json::to_string_pretty(self).map_err(std::io::Error::other)?;
        std::fs::write(&tmp, text)?;
        std::fs::rename(&tmp, path)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn roundtrip_and_other_target_starts_fresh() {
        let dir = std::env::temp_dir().join(format!("cfds-cloud-sync-{}", std::process::id()));
        let path = dir.join("state.json");
        let mut s = SyncState::load(&path, "host/db/user");
        assert!(s.tables.is_empty());
        s.tables.insert(
            "news_items".into(),
            Checkpoint {
                cursor: "2026-11-30T12:00:00.123456Z".parse().unwrap(),
                key: "fed|1".into(),
            },
        );
        s.save(&path).unwrap();
        assert_eq!(SyncState::load(&path, "host/db/user"), s);
        assert!(SyncState::load(&path, "otro/db/user").tables.is_empty());
        std::fs::remove_dir_all(dir).unwrap();
    }
}
