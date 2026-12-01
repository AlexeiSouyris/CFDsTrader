//! Estudios descriptivos de la vista Estudios (#1031): estacionalidad, estudio de evento y
//! correlación móvil. **No son pronósticos ni pruebas de hipótesis**: no votan, no gastan
//! presupuesto de error y no van al registro de resultados.
//!
//! Funciones puras (misma entrada, misma salida). La configuración sale de
//! `config/analytics.toml`, una sección por estudio; cada una se lee aparte.

pub mod composite_alerts;
pub mod correlation;
pub mod dark_fleet;
pub mod event_study;
pub mod seasonality;
pub mod tension;

/// Error de configuración de un estudio.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ConfigError(pub String);

impl std::fmt::Display for ConfigError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "config/analytics.toml inválida: {}", self.0)
    }
}

impl std::error::Error for ConfigError {}

/// Lee la sección `name` de `config/analytics.toml` (las demás se ignoran: son de otro estudio).
pub(crate) fn section<T: serde::de::DeserializeOwned>(
    text: &str,
    name: &str,
) -> Result<T, ConfigError> {
    let table: toml::Table = toml::from_str(text).map_err(|e| ConfigError(e.to_string()))?;
    let value = table
        .get(name)
        .cloned()
        .ok_or_else(|| ConfigError(format!("falta la sección [{name}]")))?;
    value
        .try_into()
        .map_err(|e: toml::de::Error| ConfigError(format!("[{name}]: {e}")))
}
