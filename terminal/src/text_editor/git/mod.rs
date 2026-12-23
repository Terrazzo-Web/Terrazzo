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
    branch: Option<String>,
) -> Result<Option<Vec<FileMetadata>>, ServerFnError> {
    service::git_diff_ls(remote, base, branch).await
}

#[cfg(feature = "text-editor-server")]
mod service;
#[cfg(feature = "text-editor-client")]
pub(super) mod ui;

#[derive(Clone, Debug, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct Branches {
    pub current: String,
    pub local: Vec<String>,
}

#[server(protocol = Http<Json, Json>)]
pub async fn git_branches(
    remote: ClientAddress,
    base: Arc<Path>,
) -> Result<Branches, ServerFnError> {
    Ok(service::GIT_BRANCHES_FN.call(remote, base).await?)
}

#[server(protocol = Http<Json, Json>)]
pub async fn git_original(
    remote: ClientAddress,
    path: Arc<Path>,
    branch: String,
) -> Result<String, ServerFnError> {
    Ok(service::GIT_ORIGINAL_FN
        .call(remote, (path, branch))
        .await?)
}
