//! Wspólny typ błędu Luna-ISO.

use thiserror::Error;

/// Błąd operacji Luna-ISO. Komunikaty są czytelne dla użytkownika,
/// a warianty pozwalają UI rozróżnić anulowanie i brak narzędzia.
#[derive(Debug, Error)]
pub enum LunaError {
    #[error("I/O: {0}")]
    Io(#[from] std::io::Error),
    #[error("JSON: {0}")]
    Json(#[from] serde_json::Error),
    #[error("TOML: {0}")]
    Toml(String),
    #[error("YAML: {0}")]
    Yaml(String),
    #[error("walidacja: {0}")]
    Validation(String),
    #[error("nieobsługiwane: {0}")]
    Unsupported(String),
    #[error("brak wymaganego narzędzia: {0}")]
    MissingTool(String),
    #[error("polecenie nie powiodło się: {0}")]
    Command(String),
    #[error("budowanie przerwane")]
    Cancelled,
    #[error("nie znaleziono: {0}")]
    NotFound(String),
    #[error("brak uprawnień: {0}")]
    Permission(String),
    #[error("naruszenie bezpieczeństwa: {0}")]
    Security(String),
    #[error("{0}")]
    Other(String),
}

pub type Result<T> = std::result::Result<T, LunaError>;

impl From<toml::de::Error> for LunaError {
    fn from(value: toml::de::Error) -> Self {
        Self::Toml(value.to_string())
    }
}

impl From<toml::ser::Error> for LunaError {
    fn from(value: toml::ser::Error) -> Self {
        Self::Toml(value.to_string())
    }
}

impl From<serde_yaml::Error> for LunaError {
    fn from(value: serde_yaml::Error) -> Self {
        Self::Yaml(value.to_string())
    }
}

impl From<walkdir::Error> for LunaError {
    fn from(value: walkdir::Error) -> Self {
        Self::Io(std::io::Error::other(value.to_string()))
    }
}
