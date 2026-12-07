//! Dynamic configuration backed by Tokio watch channels and synchronous callbacks.

use std::collections::BTreeMap;
use std::fmt::Debug;
use std::ops::Deref;
use std::sync::Arc;
use std::sync::Mutex;
use std::sync::atomic::AtomicUsize;
use std::sync::atomic::Ordering;

use serde::Deserialize;
use serde::Deserializer;
use serde::Serialize;
use tokio::sync::watch;
use tracing::Instrument as _;

use crate::is_global::IsGlobal;

/// A struct that contains a piece of configuration that can change.
pub struct DynamicConfig<T>(Arc<DynamicConfigImpl<T>>);

type Callback<T> = Arc<dyn Fn(&T) -> bool + Send + Sync>;

pub struct DynamicConfigImpl<T> {
    tx: watch::Sender<T>,
    pub rx: watch::Receiver<T>,
    callbacks: Mutex<BTreeMap<usize, Callback<T>>>,
    next_callback: AtomicUsize,
    on_drop: Mutex<Vec<Box<dyn Fn() + Send + Sync>>>,
}

impl<T> Drop for DynamicConfigImpl<T> {
    fn drop(&mut self) {
        for callback in self.on_drop.get_mut().unwrap() {
            callback();
        }
    }
}

impl<T> Deref for DynamicConfig<T> {
    type Target = DynamicConfigImpl<T>;

    fn deref(&self) -> &Self::Target {
        &self.0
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
        Self(Arc::new(DynamicConfigImpl {
            tx,
            rx,
            callbacks: Mutex::new(BTreeMap::new()),
            next_callback: AtomicUsize::new(0),
            on_drop: Mutex::new(Vec::new()),
        }))
    }
}

impl<T> DynamicConfig<T> {
    /// Returns a snapshot of the current value.
    pub fn get(&self) -> T
    where
        T: Clone,
    {
        self.borrow().clone()
    }

    /// Borrows the current value without marking it as seen.
    /// Drop the guard before modifying this configuration or awaiting.
    pub fn borrow(&self) -> watch::Ref<'_, T> {
        self.rx.borrow()
    }

    fn add_callback(&self, callback: Callback<T>) -> usize {
        let id = self.next_callback.fetch_add(1, Ordering::Relaxed);
        self.callbacks.lock().unwrap().insert(id, callback);
        id
    }
}

impl<T: Clone> DynamicConfig<T> {
    /// Updates the value and synchronously propagates changes to derived configs and views.
    pub fn set(&self, make_new_config: impl FnOnce(&T) -> T) {
        self.send_if_modified(|old| {
            *old = make_new_config(old);
            true
        });
    }

    /// Like `set`, but leaves the value unchanged if the closure returns an error.
    pub fn try_set<E>(&self, make_new_config: impl FnOnce(&T) -> Result<T, E>) -> Result<(), E> {
        let mut result = Ok(());
        self.send_if_modified(|old| match make_new_config(old) {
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

    /// Mutates the value and propagates it synchronously when the closure returns true.
    pub fn send_if_modified(&self, modify: impl FnOnce(&mut T) -> bool) -> bool {
        if !self.tx.send_if_modified(modify) {
            return false;
        }
        // Release both locks before invoking callbacks: a derived config can update its base.
        let callbacks = self.callbacks.lock().unwrap().clone();
        for (id, callback) in callbacks {
            if !callback(&self.get()) {
                self.callbacks.lock().unwrap().remove(&id);
            }
        }
        true
    }

    /// Returns a derived config whose changes are synchronously applied to the base.
    /// `from` must return `None` when unchanged to terminate feedback between the configs.
    pub fn derive<U>(
        &self,
        to: impl Fn(&T) -> U + IsGlobal,
        from: impl Fn(T, &U) -> Option<T> + IsGlobal,
    ) -> DynamicConfig<U>
    where
        T: IsGlobal,
        U: Clone + IsGlobal,
    {
        let initial = self.borrow();
        let derived = DynamicConfig::from(to(&initial));
        let derived_weak = Arc::downgrade(&derived.0);
        let forward_id = self.add_callback(Arc::new(move |base| {
            let Some(derived) = derived_weak.upgrade() else {
                return false;
            };
            DynamicConfig(derived).set(|_| to(base));
            true
        }));
        let base = self.clone();
        derived.add_callback(Arc::new(move |value| {
            base.send_if_modified(|base| {
                let Some(new) = from(base.clone(), value) else {
                    return false;
                };
                *base = new;
                true
            });
            true
        }));
        let base = Arc::downgrade(&self.0);
        derived.on_drop.lock().unwrap().push(Box::new(move || {
            if let Some(base) = base.upgrade() {
                base.callbacks.lock().unwrap().remove(&forward_id);
            }
        }));
        drop(initial);
        derived
    }
}

pub trait DynamicConfigView<T> {
    /// Returns a view of the configuration.
    fn view<U>(&self, to: impl Fn(&T) -> U + IsGlobal) -> watch::Receiver<U>
    where
        T: Clone + IsGlobal,
        U: Clone + IsGlobal;
}

impl<T> DynamicConfigView<T> for DynamicConfig<T> {
    fn view<U>(&self, to: impl Fn(&T) -> U + IsGlobal) -> watch::Receiver<U>
    where
        T: Clone + IsGlobal,
        U: Clone + IsGlobal,
    {
        let initial = self.borrow();
        let (tx, rx) = watch::channel(to(&initial));
        self.add_callback(Arc::new(move |value| {
            if tx.is_closed() {
                return false;
            }
            tx.send(to(value)).is_ok()
        }));
        drop(initial);
        rx
    }
}

// A bare watch receiver has no callback registry. Its views follow channel notifications.
impl<T> DynamicConfigView<T> for watch::Receiver<T> {
    fn view<U>(&self, to: impl Fn(&T) -> U + IsGlobal) -> watch::Receiver<U>
    where
        T: Clone + IsGlobal,
        U: Clone + IsGlobal,
    {
        let mut channel = self.clone();
        let (tx, rx) = watch::channel(to(&*channel.borrow_and_update()));
        tokio::spawn(
            async move {
                while let Ok(()) = channel.changed().await {
                    if tx.send(to(&*channel.borrow_and_update())).is_err() {
                        return;
                    }
                }
            }
            .in_current_span(),
        );
        rx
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
    use std::sync::Mutex;

    use super::DynamicConfig;
    use super::DynamicConfigView as _;

    #[test]
    fn changes_reach_base_siblings_and_views_before_returning() {
        // No Tokio runtime: persistence callbacks must run before a short-lived CLI exits.
        let base = DynamicConfig::from(1);
        let first = base.derive(
            |value| *value,
            |base, value| (base != *value).then_some(*value),
        );
        let second = base.derive(
            |value| value * 10,
            |base, value| (base != value / 10).then_some(value / 10),
        );
        let saved = Arc::new(Mutex::new(Vec::new()));
        let saved_in_view = saved.clone();
        let view = base.view(move |value| saved_in_view.lock().unwrap().push(*value));
        let derived_view = first.view(|value| *value);

        first.set(|_| 2);
        assert_eq!(2, base.get());
        assert_eq!(20, second.get());
        assert_eq!(2, *derived_view.borrow());
        assert_eq!([1, 2], saved.lock().unwrap().as_slice());

        base.set(|_| 3);
        assert_eq!(3, first.get());
        assert_eq!(30, second.get());
        assert_eq!([1, 2, 3], saved.lock().unwrap().as_slice());
        assert!(view.has_changed().unwrap());
    }

    #[test]
    fn derived_updates_are_normalized_through_the_base() {
        let base = DynamicConfig::from("hello".to_owned());
        let derived = base.derive(
            |base| base.to_uppercase(),
            |base, value| {
                let new = value.to_lowercase();
                (base != new).then_some(new)
            },
        );
        let view = derived.view(Clone::clone);
        derived.set(|_| "World".to_owned());
        assert_eq!("world", base.get());
        assert_eq!("WORLD", derived.get());
        assert_eq!("WORLD", *view.borrow());
    }

    #[test]
    fn failed_and_unchanged_updates_do_not_notify() {
        let config = DynamicConfig::from(1);
        let view = config.view(|value| *value);
        assert_eq!(Err("failed"), config.try_set(|_| Err::<i32, _>("failed")));
        assert!(!config.send_if_modified(|_| false));
        assert_eq!(1, config.get());
        assert!(!view.has_changed().unwrap());
        assert!(config.send_if_modified(|value| {
            *value = 2;
            true
        }));
        assert_eq!(2, *view.borrow());
        assert!(view.has_changed().unwrap());
    }

    #[test]
    fn derived_keeps_base_alive_and_removes_callback_on_drop() {
        let base = DynamicConfig::from(1);
        let derived = base.derive(
            |value| *value,
            |base, value| (base != *value).then_some(*value),
        );
        assert_eq!(1, base.callbacks.lock().unwrap().len());
        let weak = Arc::downgrade(&base.0);
        drop(base);
        derived.set(|_| 2);
        assert_eq!(2, DynamicConfig(weak.upgrade().unwrap()).get());
        drop(derived);
        assert!(weak.upgrade().is_none());

        let base = DynamicConfig::from(1);
        let derived = base.derive(
            |value| *value,
            |base, value| (base != *value).then_some(*value),
        );
        drop(derived);
        assert!(base.callbacks.lock().unwrap().is_empty());
        base.set(|_| 3);
    }

    #[test]
    fn dropped_views_are_pruned_on_update() {
        let base = DynamicConfig::from(1);
        let view = base.view(|value| *value);
        drop(view);
        base.set(|_| 2);
        assert!(base.callbacks.lock().unwrap().is_empty());
    }
}
