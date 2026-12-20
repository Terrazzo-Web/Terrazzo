use std::path::Path;
use std::sync::Arc;

use server_fn::Http;
use server_fn::ServerFnError;
use server_fn::codec::Json;
use terrazzo::server;

use crate::api::client_address::ClientAddress;
use crate::text_editor::fsio::FileMetadata;

#[server(protocol = Http<Json, Json>)]
pub async fn git_diff_ls(
    remote: ClientAddress,
    base: Arc<Path>,
) -> Result<Option<Vec<FileMetadata>>, ServerFnError> {
    service::git_diff_ls(remote, base).await
}

#[cfg(feature = "text-editor-server")]
mod service;
#[cfg(feature = "text-editor-client")]
pub(super) mod ui;
