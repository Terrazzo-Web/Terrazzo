use std::cell::RefCell;
use std::marker::PhantomData;
#[cfg(test)]
use std::sync::LazyLock;
#[cfg(test)]
use std::sync::Mutex;

use super::version::Version;
use crate::prelude::diagnostics::debug;
use crate::prelude::diagnostics::debug_span;
use crate::prelude::diagnostics::error;
use crate::prelude::diagnostics::span::Span;

/// Allows batching several signal writes into one refresh.
///
/// This is an optimization to avoid executing the merge and rendering logic several times.
///
/// The rendering logic is delayed until the [Batch] object is droppped.
///
/// Example:
/// ```
/// # use terrazzo_client::prelude::*;
/// // Define some signals in the application logic
/// let signal1 = XSignal::new("my string signal", "value");
/// let signal2 = XSignal::new("my integer signal", 0);
///
/// // Open a new batch
/// let batch = Batch::use_batch("Update nodes");
///
/// // Updating signals has no side effects...
/// signal1.set("new value");
/// signal2.set(1);
///
/// // ... until the batch is dropped, which triggers all the batched updates and refreshes the UI.
/// drop(batch);
/// ```
pub struct Batch {
    prev: Option<BatchedCallbacks>,
    forget: bool,
    span: Span,
    _not_send: PhantomData<*mut u8>,
}

#[derive(Default)]
struct BatchedCallbacks(Vec<Box<dyn FnOnce(Version)>>);

// Signals and their callbacks belong to the thread that created them.
thread_local! {
    static WAITING_BATCH: RefCell<Option<BatchedCallbacks>> = const { RefCell::new(None) };
}

#[cfg(test)]
pub(super) static TEST_LOCK: LazyLock<Mutex<()>> = LazyLock::new(|| Mutex::new(()));

impl Batch {
    pub fn use_batch(name: &str) -> Self {
        let span = debug_span!("Batch", batch = name);
        let _span = span.clone().entered();
        debug!("Starting batch");
        let prev = WAITING_BATCH.with(|batch| batch.replace(Some(BatchedCallbacks::default())));
        Self {
            prev,
            forget: false,
            span,
            _not_send: PhantomData,
        }
    }

    pub(super) fn try_push<M: FnOnce() -> P, P: FnOnce(Version) + 'static>(
        make_callback: M,
    ) -> Result<(), NotBatched> {
        WAITING_BATCH.with(|batch| {
            if let Some(batch) = &mut *batch.borrow_mut() {
                batch.0.push(Box::new(make_callback()));
                Ok(())
            } else {
                Err(NotBatched(()))
            }
        })
    }

    pub fn forget(&mut self) {
        self.set_forget(true);
    }

    pub fn set_forget(&mut self, forget: bool) {
        self.forget = forget;
    }
}

#[derive(Debug)]
pub(super) struct NotBatched(());

impl Drop for Batch {
    fn drop(&mut self) {
        let _span = self.span.enter();
        debug!("Processing batch...");
        let callbacks = WAITING_BATCH.with(|batch| batch.replace(self.prev.take()));
        let Some(callbacks) = callbacks else {
            error!("Batch::drop failed because WAITING_BATCH was empty");
            return;
        };
        if self.forget {
            debug!("Processing batch: Skipped");
            return;
        }
        for callback in callbacks.0 {
            callback(Version::current());
        }
        debug!("Processing batch: DONE");
    }
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;

    use autoclone::autoclone;

    use super::Batch;
    use super::TEST_LOCK;
    use crate::utils::Ptr;

    #[test]
    fn batches_do_not_capture_callbacks_from_other_threads() {
        let barrier = std::sync::Arc::new(std::sync::Barrier::new(2));
        let worker_barrier = barrier.clone();
        let worker = std::thread::spawn(move || {
            let _batch = Batch::use_batch("Worker batch");
            worker_barrier.wait();
            worker_barrier.wait();
        });
        barrier.wait();
        // A batch on another thread must not delay this thread's updates.
        let batched = Batch::try_push(|| move |_| {}).is_ok();
        barrier.wait();
        worker.join().unwrap();
        assert!(!batched);
    }

    #[test]
    #[autoclone]
    fn batch() {
        let _lock = TEST_LOCK.lock().unwrap();
        let v = Ptr::new(RefCell::new(vec![]));
        v.borrow_mut().push("init");

        {
            let _batch = Batch::use_batch("First batch");
            Batch::try_push(|| {
                move |_version| {
                    autoclone!(v);
                    v.borrow_mut().push("batched")
                }
            })
            .unwrap();
            assert_eq!(vec!["init"], *v.borrow());
        }
        assert_eq!(vec!["init", "batched"], *v.borrow());

        Batch::try_push(|| move |_version| panic!("Batch is not active"))
            .expect_err("Batch is not active");
        assert_eq!(vec!["init", "batched"], *v.borrow());

        {
            let _batch = Batch::use_batch("Second batch");
            Batch::try_push(|| {
                move |_version| {
                    autoclone!(v);
                    v.borrow_mut().push("batched2")
                }
            })
            .unwrap();
            assert_eq!(vec!["init", "batched"], *v.borrow());
        }
        assert_eq!(vec!["init", "batched", "batched2"], *v.borrow());

        Batch::try_push(|| move |_version| panic!("Batch is not active"))
            .expect_err("Batch is not active");
        assert_eq!(vec!["init", "batched", "batched2"], *v.borrow());
    }

    #[test]
    #[autoclone]
    fn forget() {
        let _lock = TEST_LOCK.lock().unwrap();
        let v = Ptr::new(RefCell::new(vec![]));
        v.borrow_mut().push("init");

        {
            let _batch = Batch::use_batch("First batch");
            Batch::try_push(|| {
                move |_version| {
                    autoclone!(v);
                    v.borrow_mut().push("batched")
                }
            })
            .unwrap();
            assert_eq!(vec!["init"], *v.borrow());
        }
        assert_eq!(vec!["init", "batched"], *v.borrow());

        {
            let mut batch = Batch::use_batch("Second batch");
            Batch::try_push(|| {
                move |_version| {
                    autoclone!(v);
                    v.borrow_mut().push("batched2")
                }
            })
            .unwrap();
            batch.forget();
            assert_eq!(vec!["init", "batched"], *v.borrow());
        }
        assert_eq!(vec!["init", "batched"], *v.borrow());
    }
}
