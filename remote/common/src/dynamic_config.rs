//! Dynamic configuration.

use std::fmt::Debug;
use std::ops::Deref;
use std::pin::pin;
use std::sync::Arc;

use serde::Deserialize;
use serde::Deserializer;
use serde::Serialize;
use tokio::sync::watch;
use tracing::Instrument as _;

use crate::is_global::IsGlobal;

/// A struct that contains a piece of configuration that can change.
pub struct DynamicConfig<T>(Arc<DynamicConfigImpl<T>>);

pub struct DynamicConfigImpl<T> {
    pub tx: watch::Sender<T>,
    pub rx: watch::Receiver<T>,
    live: watch::Sender<()>,
}

impl<T> Deref for DynamicConfig<T> {
    type Target = DynamicConfigImpl<T>;

    fn deref(&self) -> &Self::Target {
        &self.0
    }
}

impl<T> From<DynamicConfigImpl<T>> for DynamicConfig<T> {
    fn from(config: DynamicConfigImpl<T>) -> Self {
        Self(config.into())
    }
}

impl<T> Clone for DynamicConfig<T> {
    fn clone(&self) -> Self {
        Self(self.0.clone())
    }
}

impl<T> From<T> for DynamicConfig<T> {
    fn from(config: T) -> Self {
        let (tx, rx) = watch::channel(config);
        let live = watch::channel(()).0;
        DynamicConfigImpl { tx, rx, live }.into()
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
        self.borrow().clone()
    }

    /// Borrows the current configuration value without marking it as seen.
    ///
    /// The returned guard must be dropped before modifying the configuration or awaiting.
    pub fn borrow(&self) -> watch::Ref<'_, T> {
        self.rx.borrow()
    }

    /// Modifies the current configuration.
    pub fn set(&self, make_new_config: impl FnOnce(&T) -> T) {
        self.tx.send_modify(|old| *old = make_new_config(old));
    }

    /// Modifies the current configuration.
    ///
    /// Same as [set()](DynamicConfig::set) but accepts a mutation that could return an error.
    pub fn try_set<E>(&self, make_new_config: impl FnOnce(&T) -> Result<T, E>) -> Result<(), E> {
        let mut result = Ok(());
        self.tx.send_if_modified(|old| match make_new_config(old) {
            Ok(new) => {
                *old = new;
                true
            }
            Err(error) => {
                result = Err(error);
                false
            }
        });
        result
    }

    /// Returns a derived piece of configuration.
    ///
    /// Unlike [view()](DynamicConfig::view), changes made to the derived configuration are
    /// applied back to the original configuration.
    pub fn derive<U>(
        &self,
        to: impl Fn(&T) -> U + IsGlobal,
        from: impl Fn(T, &U) -> Option<T> + IsGlobal,
    ) -> DynamicConfig<U>
    where
        T: Clone + IsGlobal,
        U: IsGlobal,
    {
        let mut base_rx = self.rx.clone();
        let base_tx = self.tx.clone();
        let mut base_live = self.live.subscribe();

        let (derived_tx, derived_rx) = watch::channel(to(&*base_rx.borrow_and_update()));
        let derived_tx2 = derived_tx.clone();
        let (derived_live_tx, mut derived_live_rx) = watch::channel(());

        tokio::spawn(
            async move {
                let mut derived_live_changed = pin!(derived_live_rx.changed());
                loop {
                    {
                        let base_rx_changed = pin!(base_rx.changed());
                        let futures::future::Either::Left((Ok(()), derived_live_changed2)) =
                            futures::future::select(base_rx_changed, derived_live_changed).await
                        else {
                            // derived dropped
                            break;
                        };
                        derived_live_changed = derived_live_changed2;
                    }
                    match derived_tx2.send(to(&*base_rx.borrow_and_update())) {
                        Ok(()) => (),
                        Err(_send_error) => return,
                    }
                }
            }
            .in_current_span(),
        );

        let mut derived_rx2 = derived_rx.clone();
        tokio::spawn(
            async move {
                let mut base_live_changed = pin!(base_live.changed());
                loop {
                    {
                        let base_rx_changed = pin!(derived_rx2.changed());
                        let futures::future::Either::Left((Ok(()), base_live_changed2)) =
                            futures::future::select(base_rx_changed, base_live_changed).await
                        else {
                            // base dropped
                            break;
                        };
                        base_live_changed = base_live_changed2;
                    }

                    if base_tx.receiver_count() == 0 {
                        continue;
                    }
                    base_tx.send_if_modified(|base| {
                        match from(base.clone(), &*derived_rx2.borrow_and_update()) {
                            Some(new_base) => {
                                *base = new_base;
                                true
                            }
                            None => false,
                        }
                    });
                }
            }
            .in_current_span(),
        );

        return DynamicConfigImpl {
            tx: derived_tx,
            rx: derived_rx,
            live: derived_live_tx,
        }
        .into();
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
        tokio::spawn(
            async move {
                while let Ok(()) = channel.changed().await {
                    match tx.send(to(&*channel.borrow_and_update())) {
                        Ok(()) => (),
                        Err(_send_error) => return,
                    }
                }
            }
            .in_current_span(),
        );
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
        f.debug_struct("DynamicConfig")
            .field("config", &*self.borrow())
            .finish()
    }
}

impl<T: Serialize> Serialize for DynamicConfig<T> {
    fn serialize<S>(&self, serializer: S) -> Result<S::Ok, S::Error>
    where
        S: serde::Serializer,
    {
        self.borrow().serialize(serializer)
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

pub trait HasDiff {
    fn is_same(&self, right: &Self) -> bool;
}

impl<T> HasDiff for Arc<T> {
    fn is_same(&self, other: &Self) -> bool {
        Arc::ptr_eq(self, other)
    }
}

impl<T> HasDiff for Option<Arc<T>> {
    fn is_same(&self, other: &Self) -> bool {
        match (self.as_ref(), other.as_ref()) {
            (None, None) => true,
            (Some(left), Some(right)) if Arc::ptr_eq(left, right) => true,
            _ => false,
        }
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;
    use std::time::Duration;
    use std::time::Instant;

    use super::DynamicConfig;
    use crate::dynamic_config::DynamicConfigView as _;

    #[tokio::test]
    async fn set() {
        let cfg = DynamicConfig::from("hello".to_owned());
        let mut rx = cfg.rx.clone();
        let () = cfg.set(|old| format!("{old} world"));
        rx.changed().await.unwrap();
        assert_eq!("hello world", cfg.get());
    }

    #[tokio::test]
    async fn derive() {
        let main = Arc::new(DynamicConfig::from("hello".to_owned()));
        let derived = main.derive(
            |main| Box::new(main.to_uppercase()),
            |m, d| {
                let new_main = d.to_lowercase();
                if new_main != m { Some(new_main) } else { None }
            },
        );
        assert_eq!("hello", main.get());
        assert_eq!("HELLO", *derived.get());
        let mut main_rx = main.rx.clone();
        let mut derived_rx = derived.rx.clone();

        derived.set(|_| Box::new("HELLO_WORLD".to_owned()));
        main_rx.changed().await.unwrap();
        assert_eq!("hello_world", main.get());
        derived_rx.changed().await.unwrap();
        assert_eq!("HELLO_WORLD", *derived.get());

        assert_eq!(3, main.tx.receiver_count());
        assert_eq!(3, derived.tx.receiver_count());

        let mut derived_live = derived.live.subscribe();
        drop(derived);
        derived_live.changed().await.unwrap_err();
        let ttl = Instant::now();
        while main.tx.receiver_count() != 2 && ttl.elapsed() < Duration::from_secs(5) {
            tokio::time::sleep(Duration::from_millis(100)).await
        }
        assert_eq!(2, main.tx.receiver_count());
    }

    #[tokio::test]
    async fn view() {
        let main = Arc::new(DynamicConfig::from("hello".to_owned()));
        let mut view = main.view(|main| Box::new(main.to_uppercase()));
        assert_eq!("hello", main.get());
        assert_eq!("HELLO", view.borrow().as_str());

        main.set(|_| "Hello World".to_owned());
        view.changed().await.unwrap();
        assert_eq!("Hello World", main.get());
        assert_eq!("HELLO WORLD", view.borrow().as_str());
    }
}
