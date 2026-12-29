#![cfg(test)]

use std::sync::atomic::AtomicI32;
use std::sync::atomic::Ordering::SeqCst;

use autoclone::autoclone;

use super::XSignal;
use crate::signal::derive::if_change;
use crate::utils::Ptr;

struct DropProbe {
    value: i32,
    on_drop: Option<Box<dyn FnOnce()>>,
}

impl DropProbe {
    fn new(value: i32) -> Ptr<Self> {
        Ptr::new(Self {
            value,
            on_drop: None,
        })
    }

    fn observing_drop(
        value: i32,
        signal: &XSignal<Ptr<Self>>,
        dropped: XSignal<bool>,
    ) -> Ptr<Self> {
        let signal = signal.downgrade();
        Ptr::new(Self {
            value,
            on_drop: Some(Box::new(move || {
                let signal = signal.upgrade().unwrap();
                // Fail rather than deadlock if the value is dropped under the lock.
                assert!(signal.current_value.try_lock().is_ok());
                dropped.set(true);
            })),
        })
    }
}

impl std::fmt::Debug for DropProbe {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        self.value.fmt(f)
    }
}

impl PartialEq for DropProbe {
    fn eq(&self, other: &Self) -> bool {
        self.value == other.value
    }
}

impl Eq for DropProbe {}

impl Drop for DropProbe {
    fn drop(&mut self) {
        if let Some(on_drop) = self.on_drop.take() {
            on_drop();
        }
    }
}

#[test]
fn replaced_values_are_dropped_outside_the_signal_lock() {
    let _lock = super::batch::TEST_LOCK.lock().unwrap();

    fn check(replace: impl FnOnce(&XSignal<Ptr<DropProbe>>, Ptr<DropProbe>)) {
        let signal = XSignal::new("value", DropProbe::new(0));
        let dropped = XSignal::new("dropped", false);
        let _subscription = dropped.add_subscriber({
            let signal = signal.clone();
            move |_| assert_eq!(signal.get_value_untracked().value, 2)
        });
        signal.force(DropProbe::observing_drop(1, &signal, dropped.clone()));
        replace(&signal, DropProbe::new(2));
        assert!(dropped.get_value_untracked());
        assert_eq!(signal.get_value_untracked().value, 2);
    }

    check(|signal, replacement| signal.set(replacement));
    check(|signal, replacement| signal.force(replacement));
    check(|signal, replacement| signal.update(|_| Some(replacement)));
    check(|signal, replacement| signal.update_ne(|_| Some(replacement)));
    check(|signal, replacement| signal.update_mut(|_| replacement));
}

#[test]
fn equal_candidates_are_dropped_outside_the_signal_lock_without_notifying() {
    let _lock = super::batch::TEST_LOCK.lock().unwrap();

    fn check(reject: impl FnOnce(&XSignal<Ptr<DropProbe>>, Ptr<DropProbe>)) {
        let signal = XSignal::new("value", DropProbe::new(1));
        let _subscription = signal.add_subscriber(|_| panic!("Equal value must not notify"));
        let dropped = XSignal::new("dropped", false);
        let _subscription = dropped.add_subscriber({
            let signal = signal.clone();
            move |_| assert_eq!(signal.get_value_untracked().value, 1)
        });
        reject(
            &signal,
            DropProbe::observing_drop(1, &signal, dropped.clone()),
        );
        assert!(dropped.get_value_untracked());
    }

    check(|signal, candidate| signal.set(candidate));
    check(|signal, candidate| signal.update_ne(|_| Some(candidate)));
}

#[test]
fn derive() {
    let _lock = super::batch::TEST_LOCK.lock().unwrap();
    setup_logs();
    let main = XSignal::new("main", 1i32);
    let derived = main.derive(
        "derived",
        |main: &i32| (main + 1) as usize,
        if_change(|_main: &i32, derived: &usize| Some((derived - 1) as i32)),
    );

    assert_eq!(1, main.get_value_untracked());
    assert_eq!(2, derived.get_value_untracked());

    derived.set(3usize);
    assert_eq!(2, main.get_value_untracked());
    assert_eq!(3, derived.get_value_untracked());

    main.set(5i32);
    assert_eq!(5, main.get_value_untracked());
    assert_eq!(6, derived.get_value_untracked());
}

#[autoclone]
#[test]
fn derive2() {
    let _lock = super::batch::TEST_LOCK.lock().unwrap();
    setup_logs();
    let main = XSignal::new("main", "1".to_owned());
    let to_exec = Ptr::new(AtomicI32::new(0));
    let from_exec = Ptr::new(AtomicI32::new(0));
    let derived = main.derive(
        "derived",
        /* to: */
        move |main| {
            autoclone!(to_exec);
            to_exec.fetch_add(1, SeqCst);
            main.parse::<i32>().unwrap()
        },
        /* from: */
        if_change(move |_main: &String, derived: &i32| {
            autoclone!(from_exec);
            from_exec.fetch_add(1, SeqCst);
            Some(derived.to_string())
        }),
    );

    assert_eq!("1", main.get_value_untracked());
    assert_eq!(1, derived.get_value_untracked());
    assert_eq!(1, to_exec.swap(0, SeqCst));
    assert_eq!(0, from_exec.swap(0, SeqCst));

    derived.set(2);
    assert_eq!("2", main.get_value_untracked());
    assert_eq!(2, derived.get_value_untracked());

    // Updating derived updates main, which updates derived again but to the same value.
    assert_eq!(1, to_exec.swap(0, SeqCst));
    assert_eq!(1, from_exec.swap(0, SeqCst));

    main.set("3");
    assert_eq!("3", main.get_value_untracked());
    assert_eq!(3, derived.get_value_untracked());

    // Updating main updates derived, which updates main again but to the same value.
    assert_eq!(1, to_exec.load(SeqCst));
    assert_eq!(1, from_exec.load(SeqCst));
}

#[autoclone]
#[test]
fn derive_diff() {
    let _lock = super::batch::TEST_LOCK.lock().unwrap();
    setup_logs();
    let main = XSignal::new("main", "1".to_owned());
    let compute_derived = Ptr::new(AtomicI32::new(0));
    let compute_main = Ptr::new(AtomicI32::new(0));

    let derived_nodiff = main.derive(
        "derived",
        /* to: */
        move |main| {
            autoclone!(compute_derived);
            compute_derived.fetch_add(1, SeqCst);
            main.parse::<i32>().unwrap()
        },
        /* from: */
        move |_main: &String, derived: &i32| {
            autoclone!(compute_main);
            compute_main.fetch_add(1, SeqCst);
            Some(derived.to_string())
        },
    );

    assert_eq!("1", main.get_value_untracked());
    assert_eq!(1, derived_nodiff.get_value_untracked());
    assert_eq!(1, compute_derived.swap(0, SeqCst));
    assert_eq!(0, compute_main.swap(0, SeqCst));

    // 1. Updating `main` updates `derived`
    // 2. Which updates `main` again
    // 3. Which updates `derived` but to the same value
    main.set("2");
    assert_eq!("2", main.get_value_untracked());
    assert_eq!(2, derived_nodiff.get_value_untracked());
    assert_eq!(2, compute_derived.swap(0, SeqCst));
    assert_eq!(1, compute_main.swap(0, SeqCst));

    // Updating `main` to the same value is a no-op.
    main.set("2");
    assert_eq!("2", main.get_value_untracked());
    assert_eq!(2, derived_nodiff.get_value_untracked());
    assert_eq!(0, compute_derived.swap(0, SeqCst));
    assert_eq!(0, compute_main.swap(0, SeqCst));

    // Reset
    drop(derived_nodiff);
    main.set("1");

    let derived_diff = main.derive(
        "derived",
        /* to: */
        move |main| {
            autoclone!(compute_derived);
            compute_derived.fetch_add(1, SeqCst);
            main.parse::<i32>().unwrap()
        },
        /* from: */
        if_change(move |_main: &String, derived: &i32| {
            autoclone!(compute_main);
            compute_main.fetch_add(1, SeqCst);
            Some(derived.to_string())
        }),
    );

    assert_eq!("1", main.get_value_untracked());
    assert_eq!(1, derived_diff.get_value_untracked());
    compute_derived.store(0, SeqCst);
    compute_main.store(0, SeqCst);

    // Updating `main` updates `derived`, which updates `main` again but to the same value.
    main.set("2");
    assert_eq!("2", main.get_value_untracked());
    assert_eq!(2, derived_diff.get_value_untracked());
    assert_eq!(1, compute_derived.swap(0, SeqCst));
    assert_eq!(1, compute_main.swap(0, SeqCst));

    // Updating `main` to the same value is a no-op.
    main.set("2");
    assert_eq!("2", main.get_value_untracked());
    assert_eq!(2, derived_diff.get_value_untracked());
    assert_eq!(0, compute_derived.swap(0, SeqCst));
    assert_eq!(0, compute_main.swap(0, SeqCst));
}

#[test]
fn drop_main() {
    let _lock = super::batch::TEST_LOCK.lock().unwrap();
    setup_logs();
    let main = XSignal::new("main", 1i32);
    let derived = main.derive(
        "derived",
        |main: &i32| (main + 1) as usize,
        if_change(|_main: &i32, derived: &usize| Some((derived - 1) as i32)),
    );

    assert_eq!(1, derived.0.producer.consumers().count());
    drop(main);
    assert_eq!(0, derived.0.producer.consumers().count());
    derived.set(3usize);
    assert_eq!(0, derived.0.producer.consumers().count());
    assert_eq!(3, derived.get_value_untracked());
}

#[test]
fn drop_derived() {
    let _lock = super::batch::TEST_LOCK.lock().unwrap();
    setup_logs();
    let main = XSignal::new("main", 1i32);
    let derived = main.derive(
        "derived",
        |main: &i32| (main + 1) as usize,
        if_change(|_main: &i32, derived: &usize| Some((derived - 1) as i32)),
    );

    assert_eq!(1, main.0.producer.consumers().count());
    drop(derived);
    assert_eq!(0, main.0.producer.consumers().count());
    main.set(3i32);
    assert_eq!(0, main.0.producer.consumers().count());
    assert_eq!(3, main.get_value_untracked());
}

fn setup_logs() {
    let _ = tracing_subscriber::fmt()
        .with_max_level(tracing::Level::TRACE)
        .with_ansi(true)
        .with_file(true)
        .with_line_number(true)
        .with_target(false)
        .try_init();
}
