//! Dynamic configuration.

use std::fmt::Debug;

use serde::Deserialize;
use serde::Deserializer;
use serde::Serialize;
use tokio::sync::watch;

use crate::is_global::IsGlobal;

/// A struct that contains a piece of configuration that can change.
#[derive(Clone)]
pub struct DynamicConfig<T> {
    pub tx: watch::Sender<T>,
    pub rx: watch::Receiver<T>,
}

impl<T> From<T> for DynamicConfig<T> {
    fn from(config: T) -> Self {
        let (tx, rx) = watch::channel(config);
        Self { tx, rx }
    }
}

impl<T> DynamicConfig<T> {
    /// Returns the current value.
    ///
    /// Note: the returned value is not dynamic.
    pub fn get(&self) -> T
    where
        T: Clone,
    {
        self.with(T::clone)
    }

    /// Computes a result based on the current configuration value.
    ///
    /// Useful when the configuration is not [Copy] and [get()](DynamicConfig::get) cannot be used.
    pub fn with<R>(&self, f: impl FnOnce(&T) -> R) -> R {
        f(&*self.rx.borrow())
    }

    /// Modifies the current configuration.
    pub fn set(&self, make_new_config: impl FnOnce(&T) -> T)
    where
        T: Clone,
    {
        self.tx.send_modify(|old| *old = make_new_config(old));
    }
}

pub trait DynamicConfigView<T> {
    /// Returns a view of the dynamic configuration.
    fn view<U>(&self, to: impl Fn(&T) -> U + IsGlobal) -> watch::Receiver<U>
    where
        T: Clone + IsGlobal,
        U: Clone + IsGlobal,
    {
        let mut channel = self.get_original().clone();
        let (tx, rx) = watch::channel(to(&*channel.borrow_and_update()));
        tokio::spawn(async move {
            while let Ok(()) = channel.changed().await {
                match tx.send(to(&*channel.borrow_and_update())) {
                    Ok(()) => (),
                    Err(_send_error) => return,
                }
            }
        });
        return rx;
    }

    #[doc(hidden)]
    fn get_original(&self) -> &watch::Receiver<T>;
}

impl<T> DynamicConfigView<T> for DynamicConfig<T> {
    fn get_original(&self) -> &watch::Receiver<T> {
        &self.rx
    }
}

impl<T> DynamicConfigView<T> for watch::Receiver<T> {
    fn get_original(&self) -> &watch::Receiver<T> {
        self
    }
}

impl<T: Debug> std::fmt::Debug for DynamicConfig<T> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        self.with(|config| {
            f.debug_struct("DynamicConfig")
                .field("config", config)
                .finish()
        })
    }
}

impl<T: Serialize> Serialize for DynamicConfig<T> {
    fn serialize<S>(&self, serializer: S) -> Result<S::Ok, S::Error>
    where
        S: serde::Serializer,
    {
        self.with(|v| v.serialize(serializer))
    }
}

impl<'de, T: Deserialize<'de>> Deserialize<'de> for DynamicConfig<T> {
    fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
    where
        D: Deserializer<'de>,
    {
        Ok(T::deserialize(deserializer)?.into())
    }
}
