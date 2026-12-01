//! `config/cloud_sync.toml`: qué tablas suben a la nube, con qué columnas y en qué ventana.
//!
//! Se valida al arrancar. Una tabla solo entra si está en [`ALLOWED_TABLES`] (las cuatro
//! categorías que eligió el dueño el 30-11-2026) con su misma categoría, y nunca si está en
//! [`is_denied`] (datos licenciados, credenciales, órdenes, broker o riesgo: ADR 0019 §3.2).

use std::collections::HashSet;

use serde::Deserialize;

/// Error de configuración: el texto dice qué arreglar.
#[derive(Debug, thiserror::Error)]
pub enum ConfigError {
    #[error("config/cloud_sync.toml no se pudo leer: {0}")]
    Parse(#[from] toml::de::Error),
    #[error("config/cloud_sync.toml inválido: {0}")]
    Invalid(String),
}

/// Las tablas que pueden subir y su categoría (decisión del dueño, 30-11-2026, #962).
pub const ALLOWED_TABLES: &[(&str, Category)] = &[
    ("academy_events", Category::Academy),
    ("journal_notes", Category::Journal),
    ("backtest_runs", Category::Backtest),
    ("news_items", Category::NewsEnergy),
    ("eia_releases", Category::NewsEnergy),
    ("eia_weekly_values", Category::NewsEnergy),
    ("gdelt_articles", Category::NewsEnergy),
    ("gdelt_events", Category::NewsEnergy),
];

/// Tablas que **nunca** suben (ADR 0019 §3.2): precios licenciados de IG, IBKR, Databento y
/// Cboe; propios con precios adentro; órdenes, broker, riesgo y operación.
const DENIED_TABLES: &[&str] = &[
    "candles",
    "candle_spreads",
    "daily_candles",
    "daily_indicators",
    "daily_drawdowns",
    "daily_vol_terciles",
    "sentiment_observations",
    "sentiment_index",
    "vix_daily",
    "proposals",
    "proposals_shown",
    "outcomes",
    "backtest_run_curves",
    "walk_forward_reports",
    "analog_reports",
    "emotional_states",
    "fund_movements",
    "ops_events",
    "tradingview_alerts",
    "instruments",
    "ml_features",
    "ml_labels",
];

/// Prefijos que nunca suben: fuentes licenciadas, broker simulado, liquidez (precios), IG.
const DENIED_PREFIXES: &[&str] = &[
    "ig_",
    "ibkr_",
    "futures_",
    "tiingo",
    "databento",
    "paper_",
    "liquidity_",
    "risk",
    "broker",
    "order",
    "kill_switch",
    "lab_",
];

/// Palabras que delatan credenciales: una tabla que las tenga nunca sube.
const DENIED_WORDS: &[&str] = &["credential", "secret", "token", "password", "key"];

/// `true` si la tabla no puede subir nunca a la nube.
pub fn is_denied(table: &str) -> bool {
    DENIED_TABLES.contains(&table)
        || DENIED_PREFIXES.iter().any(|p| table.starts_with(p))
        || DENIED_WORDS.iter().any(|w| table.contains(w))
}

/// Las cuatro categorías que eligió el dueño.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Category {
    Academy,
    Journal,
    Backtest,
    NewsEnergy,
}

/// La configuración entera, ya validada.
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CloudSyncConfig {
    pub sync: SyncSettings,
    pub tables: Vec<TableSpec>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SyncSettings {
    /// Filas por lote.
    pub batch_rows: u32,
    /// Minutos que se vuelve atrás el cursor de tiempo en cada corrida.
    pub overlap_minutes: u32,
    /// Tope de la base de la nube, en MB.
    pub max_cloud_mb: u32,
    /// Checkpoint local, relativo a la raíz del repo.
    pub state_path: String,
}

/// Una tabla que sube.
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TableSpec {
    pub name: String,
    pub category: Category,
    /// Columna `TIMESTAMPTZ` del cursor incremental.
    pub cursor: String,
    /// Columnas de la clave única (local y nube).
    pub key: Vec<String>,
    /// Columnas que suben, iguales en la nube.
    pub columns: Vec<String>,
    /// Columna `TIMESTAMPTZ` de la ventana reciente (solo GDELT).
    #[serde(default)]
    pub window_column: Option<String>,
    /// Días de la ventana reciente.
    #[serde(default)]
    pub window_days: Option<u32>,
}

impl TableSpec {
    /// Columnas calculadas que arma el crate (no la config): nombre y expresión SQL fija.
    pub fn derived(&self) -> &'static [(&'static str, &'static str)] {
        match self.name.as_str() {
            // De un examen de replay sube solo si aprobó: exam_result.v1 trae niveles con precios.
            "academy_events" => &[("replay_passed", "(replay ->> 'passed')::boolean")],
            _ => &[],
        }
    }

    /// La ventana reciente, si la tabla tiene.
    pub fn window(&self) -> Option<(&str, u32)> {
        match (&self.window_column, self.window_days) {
            (Some(c), Some(d)) => Some((c.as_str(), d)),
            _ => None,
        }
    }
}

/// Un nombre de tabla o columna seguro para armar SQL: `[a-z_][a-z0-9_]{0,62}`.
fn is_identifier(s: &str) -> bool {
    let mut chars = s.chars();
    matches!(chars.next(), Some(c) if c.is_ascii_lowercase() || c == '_')
        && chars.all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_')
        && s.len() <= 63
}

impl CloudSyncConfig {
    /// Lee y valida el TOML.
    pub fn from_toml(text: &str) -> Result<Self, ConfigError> {
        let cfg: Self = toml::from_str(text)?;
        cfg.validate()?;
        Ok(cfg)
    }

    fn validate(&self) -> Result<(), ConfigError> {
        let bad = |m: String| Err(ConfigError::Invalid(m));
        let s = &self.sync;
        if !(1..=5_000).contains(&s.batch_rows) {
            return bad(format!("batch_rows = {} (de 1 a 5000)", s.batch_rows));
        }
        if s.overlap_minutes > 24 * 60 {
            return bad(format!(
                "overlap_minutes = {} (hasta 1440)",
                s.overlap_minutes
            ));
        }
        if !(1..=500).contains(&s.max_cloud_mb) {
            return bad(format!(
                "max_cloud_mb = {} (de 1 a 500: el plan gratis tiene 500 MB)",
                s.max_cloud_mb
            ));
        }
        if s.state_path.is_empty() || s.state_path.starts_with('/') || s.state_path.contains("..") {
            return bad(format!(
                "state_path {:?}: tiene que ser relativo a la raíz del repo, sin '..'",
                s.state_path
            ));
        }
        if self.tables.is_empty() {
            return bad("no hay ninguna tabla en [[tables]]".into());
        }
        let mut seen = HashSet::new();
        for t in &self.tables {
            if !seen.insert(t.name.as_str()) {
                return bad(format!("la tabla {} está repetida", t.name));
            }
            if is_denied(&t.name) {
                return bad(format!(
                    "la tabla {} NUNCA sube a la nube (datos licenciados, credenciales, órdenes, \
                     broker o riesgo: ADR 0019 §3.2)",
                    t.name
                ));
            }
            match ALLOWED_TABLES.iter().find(|(n, _)| *n == t.name) {
                None => {
                    return bad(format!(
                        "la tabla {} no está en la lista blanca del crate (ALLOWED_TABLES)",
                        t.name
                    ));
                }
                Some((_, c)) if *c != t.category => {
                    return bad(format!(
                        "la tabla {} no es de la categoría {:?}",
                        t.name, t.category
                    ));
                }
                Some(_) => {}
            }
            let mut names: Vec<&str> = vec![t.name.as_str(), t.cursor.as_str()];
            names.extend(t.key.iter().map(String::as_str));
            names.extend(t.columns.iter().map(String::as_str));
            names.extend(t.window_column.as_deref());
            if let Some(n) = names.iter().find(|n| !is_identifier(n)) {
                return bad(format!(
                    "{}: nombre inválido {n:?} (solo [a-z0-9_])",
                    t.name
                ));
            }
            let cols: HashSet<&str> = t.columns.iter().map(String::as_str).collect();
            if cols.len() != t.columns.len() {
                return bad(format!("{}: columnas repetidas", t.name));
            }
            if t.key.is_empty() || t.key.iter().any(|k| !cols.contains(k.as_str())) {
                return bad(format!(
                    "{}: la clave tiene que estar entre las columnas",
                    t.name
                ));
            }
            if cols.contains("owner_id") || cols.contains("synced_at") {
                return bad(format!("{}: owner_id y synced_at los pone la nube", t.name));
            }
            if t.derived().iter().any(|(d, _)| cols.contains(d)) {
                return bad(format!(
                    "{}: una columna calculada no va en columns",
                    t.name
                ));
            }
            match (&t.window_column, t.window_days) {
                (None, None) => {}
                (Some(_), Some(d)) if (1..=90).contains(&d) => {}
                _ => {
                    return bad(format!(
                        "{}: window_column y window_days van juntos, y window_days de 1 a 90",
                        t.name
                    ));
                }
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const REAL: &str = include_str!("../../../../config/cloud_sync.toml");

    #[test]
    fn real_config_is_valid_and_has_the_owner_categories() {
        let cfg = CloudSyncConfig::from_toml(REAL).unwrap();
        for c in [
            Category::Academy,
            Category::Journal,
            Category::Backtest,
            Category::NewsEnergy,
        ] {
            assert!(cfg.tables.iter().any(|t| t.category == c), "{c:?}");
        }
        let gdelt: Vec<_> = cfg
            .tables
            .iter()
            .filter(|t| t.name.starts_with("gdelt_"))
            .collect();
        assert_eq!(gdelt.len(), 2);
        assert!(gdelt.iter().all(|t| t.window().is_some()));
    }

    /// ADR 0019 §3.2: el CI falla si una tabla licenciada aparece en la lista blanca.
    #[test]
    fn allowlist_never_contains_licensed_or_sensitive_tables() {
        for (t, _) in ALLOWED_TABLES {
            assert!(!is_denied(t), "{t} está en la lista blanca y en la negra");
        }
        for t in [
            "candles",
            "candle_spreads",
            "daily_candles",
            "sentiment_observations",
            "ibkr_bars",
            "ibkr_bar_corrections",
            "futures_bars_1m",
            "futures_bars_1d",
            "futures_candles",
            "vix_daily",
            "proposals",
            "outcomes",
            "backtest_run_curves",
            "emotional_states",
            "liquidity_levels",
            "paper_orders",
            "paper_kill_switch",
            "ops_events",
            "ig_allowance_log",
            "risk_limits",
            "broker_accounts",
            "api_tokens",
        ] {
            assert!(is_denied(t), "{t} tendría que estar prohibida");
        }
    }

    fn with_table(name: &str, category: &str) -> String {
        format!(
            "[sync]\nbatch_rows = 10\noverlap_minutes = 5\nmax_cloud_mb = 100\n\
             state_path = \"logs/x.json\"\n\n[[tables]]\nname = \"{name}\"\n\
             category = \"{category}\"\ncursor = \"inserted_at\"\nkey = [\"id\"]\n\
             columns = [\"id\", \"inserted_at\"]\n"
        )
    }

    #[test]
    fn licensed_table_in_config_fails_at_start() {
        for t in [
            "candles",
            "ibkr_bars",
            "futures_bars_1m",
            "vix_daily",
            "paper_orders",
        ] {
            let err = CloudSyncConfig::from_toml(&with_table(t, "news_energy")).unwrap_err();
            assert!(err.to_string().contains("NUNCA"), "{t}: {err}");
        }
    }

    #[test]
    fn unknown_table_or_wrong_category_fails() {
        let err = CloudSyncConfig::from_toml(&with_table("other_table", "academy")).unwrap_err();
        assert!(err.to_string().contains("lista blanca"), "{err}");
        let err = CloudSyncConfig::from_toml(&with_table("journal_notes", "academy")).unwrap_err();
        assert!(err.to_string().contains("categoría"), "{err}");
    }

    #[test]
    fn unsafe_identifiers_fail() {
        let text = REAL.replacen("\"title\"", "\"title; drop table x\"", 1);
        let err = CloudSyncConfig::from_toml(&text).unwrap_err();
        assert!(err.to_string().contains("nombre inválido"), "{err}");
    }

    #[test]
    fn limits_are_checked() {
        let text = REAL.replace("max_cloud_mb = 400", "max_cloud_mb = 900");
        assert!(CloudSyncConfig::from_toml(&text).is_err());
        let text = REAL.replacen("window_days = 7", "window_days = 0", 1);
        assert!(CloudSyncConfig::from_toml(&text).is_err());
        let text = REAL.replace("logs/cloud_sync_state.json", "../afuera.json");
        assert!(CloudSyncConfig::from_toml(&text).is_err());
    }
}
