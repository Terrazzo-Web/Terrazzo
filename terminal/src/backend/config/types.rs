use std::fmt::Debug;
use std::marker::PhantomData;
use std::path::Path;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

use serde::Deserialize;
use serde::Serialize;
use trz_gateway_common::retry_strategy::RetryStrategy;

pub trait ConfigTypes: Clone + Default {
    type String: Serialize + for<'t> Deserialize<'t> + Debug + Default + Clone;
    type MaybeString: Serialize + for<'t> Deserialize<'t> + Debug + Default + Clone;
    type Path: Serialize + for<'t> Deserialize<'t> + Default + Debug + Clone;
    type MaybePath: Serialize + for<'t> Deserialize<'t> + Debug + Default + Clone;
    type MaybeBool: Serialize + for<'t> Deserialize<'t> + Debug + Default + Clone;
    type Usize: Serialize + for<'t> Deserialize<'t> + Debug + Default + Clone;
    type Port: Serialize + for<'t> Deserialize<'t> + Debug + Default + Clone;
    type Ports: Serialize + for<'t> Deserialize<'t> + Debug + Default + Clone;
    type Duration: Serialize + for<'t> Deserialize<'t> + Debug + Default + Clone;
    type RetryStrategy: Serialize + for<'t> Deserialize<'t> + Debug + Default + Clone;
    type MaybeRetryStrategy: Serialize + for<'t> Deserialize<'t> + Debug + Default + Clone;
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct ConfigFileTypes<T = RuntimeTypes>(PhantomData<T>);

impl<T: ConfigTypes> ConfigTypes for ConfigFileTypes<T> {
    type String = Option<T::String>;
    type MaybeString = Option<T::String>;
    type Path = Option<T::Path>;
    type MaybePath = T::MaybePath;
    type MaybeBool = Option<bool>;
    type Usize = Option<T::Usize>;
    type Port = Option<T::Port>;
    type Ports = T::Ports;
    type Duration = Option<String>;
    type RetryStrategy = Option<RetryStrategy>;
    type MaybeRetryStrategy = Option<RetryStrategy>;
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct RuntimeTypes(PhantomData<()>);

impl ConfigTypes for RuntimeTypes {
    type String = String;
    type MaybeString = Option<String>;
    type Path = ArcPath;
    type MaybePath = Option<Arc<Path>>;
    type MaybeBool = bool;
    type Usize = usize;
    type Port = u16;
    type Ports = Vec<u16>;
    type Duration = Duration;
    type RetryStrategy = RetryStrategy;
    type MaybeRetryStrategy = Option<RetryStrategy>;
}

/// A shared path that supplies the empty default missing from `Arc<Path>`.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(transparent)]
pub struct ArcPath(Arc<Path>);

impl std::ops::Deref for ArcPath {
    type Target = Path;

    fn deref(&self) -> &Self::Target {
        &self.0
    }
}

impl AsRef<Path> for ArcPath {
    fn as_ref(&self) -> &Path {
        self
    }
}

impl From<&Path> for ArcPath {
    fn from(value: &Path) -> Self {
        Self(value.into())
    }
}

impl From<Arc<Path>> for ArcPath {
    fn from(value: Arc<Path>) -> Self {
        Self(value)
    }
}

impl From<ArcPath> for Arc<Path> {
    fn from(value: ArcPath) -> Self {
        value.0
    }
}

impl From<PathBuf> for ArcPath {
    fn from(value: PathBuf) -> Self {
        Self(value.into())
    }
}

impl Default for ArcPath {
    fn default() -> Self {
        Self(Path::new("").into())
    }
}

#[must_use]
#[derive(Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
pub struct Password {
    #[serde(with = "password_serde")]
    pub hash: Vec<u8>,

    pub iterations: u32,

    #[serde(with = "password_serde")]
    pub salt: Vec<u8>,
}

mod password_serde {
    use base64::Engine as _;
    use base64::engine::general_purpose;
    use serde::Deserialize;
    use serde::Deserializer;
    use serde::Serializer;

    pub fn serialize<S>(bytes: &Vec<u8>, serializer: S) -> Result<S::Ok, S::Error>
    where
        S: Serializer,
    {
        let encoded = general_purpose::STANDARD_NO_PAD.encode(bytes);
        serializer.serialize_str(&encoded)
    }

    pub fn deserialize<'de, D>(deserializer: D) -> Result<Vec<u8>, D::Error>
    where
        D: Deserializer<'de>,
    {
        let s = String::deserialize(deserializer)?;
        general_purpose::STANDARD_NO_PAD
            .decode(&s)
            .map_err(serde::de::Error::custom)
    }
}

impl std::fmt::Debug for Password {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        use base64::Engine as _;
        use base64::engine::general_purpose;
        f.debug_struct("Password")
            .field("hash", &general_purpose::STANDARD_NO_PAD.encode(&self.hash))
            .field("iterations", &self.iterations)
            .field("salt", &general_purpose::STANDARD_NO_PAD.encode(&self.salt))
            .finish()
    }
}

#[cfg(test)]
mod tests {
    use super::Password;

    #[test]
    fn serialize_deserialize() {
        let password = Password {
            hash: vec![1, 2, 3, 4],
            iterations: 42,
            salt: vec![11, 12, 13, 14],
        };
        let password = toml::ser::to_string(&password).unwrap();
        assert_eq!(
            "hash = \"AQIDBA\"\niterations = 42\nsalt = \"CwwNDg\"\n",
            password
        );

        let password: Password = toml::de::from_str(&password).unwrap();
        assert_eq!(password.hash, vec![1, 2, 3, 4]);
        assert_eq!(password.iterations, 42);
        assert_eq!(password.salt, vec![11, 12, 13, 14]);
    }
}
