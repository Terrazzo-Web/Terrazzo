use server_fn::Http;
use server_fn::ServerFnError;
use server_fn::codec::Json;
use server_fn::codec::StreamingText;
use server_fn::codec::TextStream;
use terrazzo::server;

use crate::api::client_address::ClientAddress;

#[derive(Clone, Debug, serde::Serialize, serde::Deserialize)]
pub struct OpenRequest {
    pub host: String,
    pub port: u16,
    pub certificate_sha256: Option<String>,
}

#[derive(Clone, Debug, serde::Serialize, serde::Deserialize)]
pub enum TransportCommand {
    Write(String),
    UpgradeTls,
    Close,
}

#[derive(Clone, Debug, serde::Serialize, serde::Deserialize)]
pub enum Event {
    Data(String),
    TlsReady,
    Certificate { sha256: String },
    Error(String),
    Closed,
}

#[server(protocol = Http<Json, Json>)]
pub async fn open(remote: ClientAddress, request: OpenRequest) -> Result<String, ServerFnError> {
    Ok(super::service::OPEN.call(remote, request).await?)
}

#[server(protocol = Http<Json, Json>)]
pub async fn command(
    remote: ClientAddress,
    session: String,
    command: TransportCommand,
) -> Result<(), ServerFnError> {
    Ok(super::service::COMMAND
        .call(remote, (session, command))
        .await?)
}

#[server(protocol = Http<Json, StreamingText>)]
pub async fn stream(remote: ClientAddress, session: String) -> Result<TextStream, ServerFnError> {
    use futures::TryStreamExt as _;

    use crate::utils::ndjson_utils::serialize_line;
    let stream = super::service::STREAM
        .call(remote, session)
        .await?
        .map_err(ServerFnError::from)
        .and_then(|event| async move { serialize_line(&event).map_err(ServerFnError::from) });
    Ok(TextStream::new(stream))
}

/// Used only during connection setup; plaintext never enters saved tile state.
#[server(protocol = Http<Json, Json>)]
#[middleware(tower::util::MapResponseLayer::new(super::password::no_store))]
pub async fn cleartext_password(password: String) -> Result<String, ServerFnError> {
    Ok(super::password::cleartext(
        &password,
        super::password::server_hash().as_deref(),
    ))
}
