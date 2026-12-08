use std::collections::HashMap;
use std::time::Duration;

use futures::TryStreamExt as _;
use server_fn::ServerFnError;
use server_fn::codec::TextStream;
use tonic::Status;

use super::api::MetricDeltas;
use super::backend::Metric;
use crate::api::client_address::ClientAddress;
use crate::backend::client_service::remote_fn_service;
use crate::metrics::backend::MeteredStream as _;
use crate::metrics::backend::gauge;
use crate::utils::ndjson_utils::serialize_line;

pub async fn stream(remote: ClientAddress) -> Result<TextStream, ServerFnError> {
    let stream = METRICS_FN.call(remote, ()).await?;
    let stream = stream
        .map_err(ServerFnError::from)
        .and_then(|deltas| async move { serialize_line(&deltas).map_err(ServerFnError::from) });
    Ok(TextStream::new(stream))
}

remote_fn_service::streaming::declare_remote_fn!(
    METRICS_FN,
    "metrics.stream",
    (),
    MetricDeltas,
    |_server, ()| {
        let mut interval = tokio::time::interval(Duration::from_secs(1));
        interval.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
        futures::stream::try_unfold(
            (interval, HashMap::<String, i64>::new()),
            |(mut interval, mut previous)| async move {
                loop {
                    interval.tick().await;
                    let mut deltas = MetricDeltas::new();
                    for (metric, value) in Metric::values() {
                        let name = format!("{metric:?}");
                        let old = previous.insert(name.clone(), value);
                        if old != Some(value) {
                            let delta = i32::try_from(value - old.unwrap_or(0))
                                .map_err(|error| Status::out_of_range(error.to_string()))?;
                            deltas.insert(name, delta);
                        }
                    }
                    if !deltas.is_empty() {
                        return Ok::<_, Status>(Some((deltas, (interval, previous))));
                    }
                }
            },
        )
        .meter(gauge!(MetricStreams))
    }
);
