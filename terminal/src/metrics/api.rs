use std::collections::HashMap;

use server_fn::Http;
use server_fn::ServerFnError;
use server_fn::codec::Json;
use server_fn::codec::StreamingText;
use server_fn::codec::TextStream;
use terrazzo::server;

use crate::api::client_address::ClientAddress;

pub type MetricDeltas = HashMap<String, i32>;

#[server(protocol = Http<Json, StreamingText>)]
pub async fn stream_metrics(remote: ClientAddress) -> Result<TextStream, ServerFnError> {
    super::service::stream(remote).await
}
