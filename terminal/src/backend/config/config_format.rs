use std::error::Error;
use std::path::Path;

use super::ConfigFile;

pub(super) type FormatError = Box<dyn Error + Send + Sync>;

#[derive(Clone, Copy)]
pub(super) enum ConfigFormat {
    Json,
    Yaml,
    Toml,
}

impl ConfigFormat {
    pub(super) fn for_path(path: &Path) -> Self {
        match path
            .extension()
            .and_then(|extension| extension.to_str())
            .map(str::to_ascii_lowercase)
            .as_deref()
        {
            Some("json") => Self::Json,
            Some("yaml" | "yml") => Self::Yaml,
            _ => Self::Toml,
        }
    }

    pub(super) fn deserialize(self, content: &str) -> Result<ConfigFile, FormatError> {
        match self {
            Self::Json => serde_json::from_str(content).map_err(Into::into),
            Self::Yaml => serde_saphyr::from_str(content).map_err(Into::into),
            Self::Toml => toml::from_str(content).map_err(Into::into),
        }
    }

    pub(super) fn serialize(self, config: &ConfigFile) -> Result<String, FormatError> {
        match self {
            Self::Json => serde_json::to_string_pretty(config).map_err(Into::into),
            Self::Yaml => serde_saphyr::to_string(config).map_err(Into::into),
            Self::Toml => toml::to_string_pretty(config).map_err(Into::into),
        }
    }
}
