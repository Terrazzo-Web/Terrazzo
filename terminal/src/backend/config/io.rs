use std::path::Path;
use std::path::PathBuf;

use nameth::NamedEnumValues as _;
use nameth::nameth;

use super::ConfigFile;
use super::config_format::ConfigFormat;
use super::config_format::FormatError;

impl ConfigFile {
    pub fn load(path: impl AsRef<Path>) -> Result<Self, ConfigFileError> {
        let path = path.as_ref();
        let content = if std::fs::exists(path).map_err(|error| ConfigFileError::IO {
            config_file: path.to_owned(),
            error,
        })? {
            std::fs::read_to_string(path).map_err(|error| ConfigFileError::IO {
                config_file: path.to_owned(),
                error,
            })?
        } else {
            String::default()
        };
        if content.is_empty() {
            return Ok(Self::default());
        }
        ConfigFormat::for_path(path)
            .deserialize(&content)
            .map_err(|error| ConfigFileError::Deserialize {
                config_file: path.to_owned(),
                error,
            })
    }
}

impl ConfigFile {
    pub fn save(&self, path: impl AsRef<Path>) -> Result<(), ConfigFileError> {
        let path = path.as_ref();
        let content = ConfigFormat::for_path(path)
            .serialize(self)
            .map_err(ConfigFileError::Serialize)?;
        let file_name = path.file_name().unwrap_or_default().to_string_lossy();
        let temp_path = path.with_file_name(format!(
            ".{file_name}.{}.tmp",
            uuid::Uuid::new_v4().simple()
        ));
        std::fs::write(&temp_path, &content).map_err(|error| ConfigFileError::IO {
            config_file: temp_path.clone(),
            error,
        })?;
        std::fs::rename(&temp_path, path).map_err(|error| ConfigFileError::IO {
            config_file: path.to_owned(),
            error,
        })?;
        Ok(())
    }
}

#[nameth]
#[derive(thiserror::Error, Debug)]
pub enum ConfigFileError {
    #[error("[{n}] Failed to read config file {config_file:?}: {error}", n = self.name())]
    IO {
        config_file: PathBuf,
        error: std::io::Error,
    },

    #[error("[{n}] Failed to parse config file {config_file:?}: {error}", n = self.name())]
    Deserialize {
        config_file: PathBuf,
        #[source]
        error: FormatError,
    },

    #[error("[{n}] Failed to serialize config file: {0}", n = self.name())]
    Serialize(#[from] FormatError),
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn config_formats_round_trip_through_files() {
        let directory = tempfile::tempdir().unwrap();
        let config: ConfigFile = toml::from_str(
            "[server]\nports = [3000]\nhost = 'localhost'\n[server.auth.mtls]\n'secure.example' = [{ cn = 'client', sha256 = 'abcdef', source_ips = ['192.0.2.0/24', '2001:db8::1'] }]",
        ).unwrap();
        let expected = serde_json::to_value(&config).unwrap();
        for name in [
            "config.json",
            "config.yaml",
            "config.yml",
            "config.toml",
            "config.JSON",
            "config.YAML",
            "config.YML",
            "config.TOML",
            "config",
            "config.conf",
        ] {
            let path = directory.path().join(name);
            config.save(&path).unwrap();
            let content = std::fs::read_to_string(&path).unwrap();
            // Parse independently to check that save selected the expected format.
            let parsed: ConfigFile = match path
                .extension()
                .and_then(|extension| extension.to_str())
                .map(str::to_ascii_lowercase)
                .as_deref()
            {
                Some("json") => serde_json::from_str(&content).unwrap(),
                Some("yaml" | "yml") => serde_saphyr::from_str(&content).unwrap(),
                _ => toml::from_str(&content).unwrap(),
            };
            assert_eq!(serde_json::to_value(parsed).unwrap(), expected, "{name}");
            assert_eq!(
                serde_json::to_value(ConfigFile::load(&path).unwrap()).unwrap(),
                expected,
                "{name}"
            );
            // Exercise replacement of an existing file as well as initial creation.
            config.save(&path).unwrap();
        }
    }

    #[test]
    fn config_format_errors_preserve_the_filename_and_source() {
        let directory = tempfile::tempdir().unwrap();
        for extension in ["json", "yaml", "yml", "toml"] {
            let path = directory.path().join(format!("config.{extension}"));
            std::fs::write(&path, "[broken").unwrap();
            let error = ConfigFile::load(&path).unwrap_err();
            assert!(std::error::Error::source(&error).is_some());
            match error {
                ConfigFileError::Deserialize { config_file, .. } => assert_eq!(config_file, path),
                error => panic!("Unexpected error: {error}"),
            }
        }
    }

    #[test]
    fn missing_and_empty_configs_keep_using_defaults() {
        let directory = tempfile::tempdir().unwrap();
        let expected = serde_json::to_value(ConfigFile::default()).unwrap();
        for extension in ["json", "yaml", "yml", "toml"] {
            let path = directory.path().join(format!("config.{extension}"));
            assert_eq!(
                serde_json::to_value(ConfigFile::load(&path).unwrap()).unwrap(),
                expected
            );
            std::fs::write(&path, "").unwrap();
            assert_eq!(
                serde_json::to_value(ConfigFile::load(&path).unwrap()).unwrap(),
                expected
            );
        }
    }
}
