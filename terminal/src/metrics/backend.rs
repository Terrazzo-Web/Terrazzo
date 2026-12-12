#![allow(unused)]
#![cfg(feature = "server")]

use std::sync::atomic::AtomicI64;
use std::sync::atomic::Ordering::Relaxed;

use futures::Stream;
use futures::StreamExt;

#[repr(usize)]
#[derive(Clone, Copy, Debug)]
pub enum Metric {
    NotifyWatches,
    TerminalStreams,
    RemoteFn,
    StreamingRemoteFn,
    MetricStreams,
    TantivySearches,
    LiveProcess,

    PendingConnections,
    HttpConnections,
    HttpsConnections,

    MetricsCount,
}

static METRICS: [AtomicI64; Metric::MetricsCount.index()] =
    [const { AtomicI64::new(0) }; Metric::MetricsCount.index()];

impl Metric {
    #[inline]
    pub fn incr_by(self, count: i64) {
        METRICS[self.index()].fetch_add(count, Relaxed);
    }
    #[inline]
    pub fn incr(self) {
        self.incr_by(1);
    }

    #[inline]
    pub fn decr_by(self, count: i64) {
        self.incr_by(-count);
    }
    #[inline]
    pub fn decr(self) {
        self.decr_by(1);
    }

    pub fn values() -> [(Metric, i64); Metric::MetricsCount.index()] {
        std::array::from_fn(|index| (Metric::from_index(index), METRICS[index].load(Relaxed)))
    }

    const fn from_index(index: usize) -> Self {
        assert!(index < Self::MetricsCount.index());
        unsafe { std::mem::transmute(index) }
    }

    pub const fn index(self) -> usize {
        self as usize
    }
}

pub struct Gauge<const M: usize>(());

impl<const M: usize> Default for Gauge<M> {
    fn default() -> Self {
        Self::new()
    }
}

impl<const M: usize> Gauge<M> {
    pub fn new() -> Self {
        Metric::from_index(M).incr();
        Self(())
    }

    pub async fn meter_future<T>(self, future: impl Future<Output = T>) -> T {
        future.await
    }

    pub fn meter_stream<T>(self, stream: impl Stream<Item = T>) -> impl Stream<Item = T> {
        stream.inspect(move |_| {
            let _gauge = &self;
        })
    }
}

impl<const M: usize> Default for Gauge<M> {
    fn default() -> Self {
        Self::new()
    }
}

impl<const M: usize> Drop for Gauge<M> {
    fn drop(&mut self) {
        Metric::from_index(M).decr();
    }
}

macro_rules! gauge_t {
    ($metric:ident) => {
        crate::metrics::backend::Gauge::<{ crate::metrics::backend::Metric::$metric.index() }>
    };
}

pub(crate) use gauge_t;

macro_rules! gauge {
    ($metric:ident) => {
        <crate::metrics::backend::gauge_t!($metric)>::new()
    };
}

pub(crate) use gauge;

pub trait MeteredFuture<T>: Future<Output = T> {
    async fn meter<const M: usize>(self, gauge: Gauge<M>) -> T;
}

impl<T, F: Future<Output = T>> MeteredFuture<T> for F {
    async fn meter<const M: usize>(self, gauge: Gauge<M>) -> T {
        gauge.meter_future(self).await
    }
}

pub trait MeteredStream<T>: Stream<Item = T> {
    fn meter<const M: usize>(self, gauge: Gauge<M>) -> impl Stream<Item = T>;
}

impl<T, S: Stream<Item = T>> MeteredStream<T> for S {
    fn meter<const M: usize>(self, gauge: Gauge<M>) -> impl Stream<Item = T> {
        gauge.meter_stream(self)
    }
}
