use std::path::Path;
use std::sync::Arc;
use std::sync::LazyLock;
use std::time::Duration;

use nameth::NamedEnumValues as _;
use nameth::nameth;
use server_fn::Http;
use server_fn::ServerFnError;
use server_fn::codec::Json;
use terrazzo::server;

use super::file_path::FilePath;
use super::side::SideViewNode;
use crate::api::client_address::ClientAddress;

#[cfg(feature = "text-editor-server")]
pub mod api;
#[cfg(feature = "text-editor-client")]
pub mod client;
#[cfg(feature = "text-editor-server")]
mod cursor_positions;
#[cfg(feature = "text-editor-server")]
mod fsmetadata;
#[cfg(feature = "text-editor-server")]
pub(super) mod git;
#[cfg(all(feature = "text-editor-server", feature = "converter-server"))]
pub mod pfx;
#[cfg(feature = "text-editor-server")]
mod remote;
#[cfg(feature = "text-editor-server")]
mod service;
#[cfg(feature = "text-editor-client")]
pub mod ux;

pub static ROOT_BASE_PATH: LazyLock<Arc<Path>> = LazyLock::new(|| Path::new("/").into());
pub static ROOT_FILE_PATH: LazyLock<Arc<Path>> = LazyLock::new(|| Path::new("").into());

#[derive(Clone, Copy, Debug, serde::Serialize, serde::Deserialize)]
pub struct CursorPosition {
    pub anchor: u32,
    pub head: u32,
}

#[nameth]
#[derive(Clone, serde::Serialize, serde::Deserialize)]
pub enum File {
    #[cfg_attr(not(feature = "diagnostics"), serde(rename = "D"))]
    TextFile {
        metadata: Arc<FileMetadata>,
        content: Arc<str>,
        original: Option<Arc<str>>,
        #[serde(default, skip_serializing_if = "is_false")]
        read_only: bool,
        /// Transport marker for a Git baseline identical to `content`.
        #[serde(default, skip_serializing_if = "is_false")]
        #[cfg_attr(not(feature = "diagnostics"), serde(rename = "oc"))]
        original_is_content: bool,
    },
    #[cfg_attr(not(feature = "diagnostics"), serde(rename = "P"))]
    PdfFile {
        metadata: Arc<FileMetadata>,
        base64: Arc<str>,
    },
    #[cfg_attr(not(feature = "diagnostics"), serde(rename = "I"))]
    ImageFile { metadata: Arc<FileMetadata> },
    #[cfg_attr(not(feature = "diagnostics"), serde(rename = "F"))]
    Folder(Arc<Vec<FileMetadata>>),
    #[cfg_attr(not(feature = "diagnostics"), serde(rename = "E"))]
    Error(String),
}

#[cfg(feature = "text-editor-server")]
pub(super) fn image_mime_type(path: &Path) -> Option<&'static str> {
    match path.extension()?.to_str()?.to_ascii_lowercase().as_str() {
        "gif" => Some("image/gif"),
        "png" => Some("image/png"),
        "bmp" => Some("image/bmp"),
        "ico" => Some("image/vnd.microsoft.icon"),
        "jpeg" | "jpg" => Some("image/jpeg"),
        "svg" => Some("image/svg+xml"),
        _ => None,
    }
}

fn is_false(value: &bool) -> bool {
    !value
}

impl File {
    /// Restores an omitted clean Git baseline by sharing the content allocation.
    #[cfg(any(feature = "text-editor-client", test))]
    pub(super) fn restore_original(&mut self) {
        if let Self::TextFile {
            content,
            original,
            original_is_content,
            ..
        } = self
            && *original_is_content
        {
            original.get_or_insert_with(|| content.clone());
            *original_is_content = false;
        }
    }

    #[cfg(any(feature = "text-editor-client", test))]
    pub(super) fn has_diff(&self, content: &str) -> bool {
        matches!(self, Self::TextFile { original: Some(original), .. } if original.as_ref() != content)
    }
}

#[cfg(test)]
mod diff_tests {
    use super::*;

    #[test]
    fn omitted_baseline_shares_content_and_still_tracks_edits() {
        let file = File::TextFile {
            metadata: Default::default(),
            read_only: false,
            original: None,
            original_is_content: true,
            content: Arc::from("clean baseline"),
        };
        let payload = serde_json::to_string(&file).unwrap();
        assert_eq!(payload.matches("clean baseline").count(), 1);
        let mut file: File = serde_json::from_str(&payload).unwrap();
        file.restore_original();
        let File::TextFile {
            content,
            original: Some(original),
            ..
        } = &file
        else {
            panic!("missing baseline")
        };
        assert!(Arc::ptr_eq(content, original));
        assert!(!file.has_diff("clean baseline"));
        assert!(file.has_diff("edited"));
    }

    #[test]
    fn missing_git_baseline_stays_missing() {
        let mut file = File::TextFile {
            metadata: Default::default(),
            read_only: false,
            original: None,
            original_is_content: false,
            content: Arc::from("untracked"),
        };
        file.restore_original();
        assert!(!file.has_diff("edited"));
    }

    #[test]
    fn diff_tracks_edits_and_reverts_against_git_baseline() {
        let file = File::TextFile {
            metadata: Default::default(),
            read_only: false,
            original_is_content: false,
            original: Some(Arc::from("original")),
            content: Arc::from("original"),
        };
        assert!(!file.has_diff("original"));
        assert!(file.has_diff("edited"));
        assert!(!file.has_diff("original"));
        let file = File::TextFile {
            metadata: Default::default(),
            read_only: false,
            original_is_content: false,
            original: Some(Arc::from("")),
            content: Arc::from(""),
        };
        assert!(file.has_diff("added"));
        let file = File::TextFile {
            metadata: Default::default(),
            read_only: false,
            original_is_content: false,
            original: None,
            content: Arc::from("untracked"),
        };
        assert!(!file.has_diff("edited"));
    }
}

#[derive(Clone, Debug, Default, serde::Serialize, serde::Deserialize)]
pub struct FileMetadata {
    #[cfg_attr(not(feature = "diagnostics"), serde(rename = "n"))]
    pub name: Arc<str>,
    #[cfg_attr(not(feature = "diagnostics"), serde(rename = "s"))]
    pub size: Option<u64>,
    #[cfg_attr(not(feature = "diagnostics"), serde(rename = "d"))]
    pub is_dir: bool,
    #[cfg_attr(not(feature = "diagnostics"), serde(rename = "ct"))]
    pub created: Option<Duration>,
    #[cfg_attr(not(feature = "diagnostics"), serde(rename = "at"))]
    pub accessed: Option<Duration>,
    #[cfg_attr(not(feature = "diagnostics"), serde(rename = "mt"))]
    pub modified: Option<Duration>,
    #[cfg_attr(not(feature = "diagnostics"), serde(rename = "m"))]
    pub mode: Option<u32>,
    #[cfg_attr(not(feature = "diagnostics"), serde(rename = "u"))]
    pub user: Option<Arc<str>>,
    #[cfg_attr(not(feature = "diagnostics"), serde(rename = "g"))]
    pub group: Option<Arc<str>>,
}

impl std::fmt::Debug for File {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let mut f = f.debug_tuple(self.name());
        match self {
            Self::TextFile { content, .. } => f.field(&content.len()),
            Self::PdfFile { base64, .. } => f.field(&base64.len()),
            Self::ImageFile { metadata } => f.field(&metadata.name),
            Self::Folder(folder) => f.field(&folder.len()),
            Self::Error(error) => f.field(error),
        }
        .finish()
    }
}

#[server(protocol = Http<Json, Json>)]
#[nameth]
async fn load_file(
    remote: ClientAddress,
    path: FilePath<Arc<Path>>,
) -> Result<Option<File>, ServerFnError> {
    Ok(remote::LOAD_FILE_REMOTE_FN
        .call(remote, remote::LoadFileRequest { path })
        .await?)
}

#[server(protocol = Http<Json, Json>)]
#[nameth]
async fn load_file_metadata(
    remote: ClientAddress,
    path: FilePath<Arc<Path>>,
) -> Result<Option<File>, ServerFnError> {
    Ok(remote::LOAD_FILE_METADATA_REMOTE_FN
        .call(remote, remote::LoadFileRequest { path })
        .await?)
}

#[server(protocol = Http<Json, Json>)]
#[nameth]
async fn list_folder(
    remote: ClientAddress,
    path: FilePath<Arc<Path>>,
) -> Result<Option<Arc<Vec<FileMetadata>>>, ServerFnError> {
    Ok(remote::LIST_FOLDER_REMOTE_FN
        .call(remote, remote::ListFolderRequest { path })
        .await?)
}

#[server(protocol = Http<Json, Json>)]
#[nameth]
async fn file_exists(
    remote: ClientAddress,
    path: FilePath<Arc<Path>>,
) -> Result<bool, ServerFnError> {
    Ok(remote::FILE_EXISTS_REMOTE_FN
        .call(remote, remote::FileExistsRequest { path })
        .await?)
}

#[server(protocol = Http<Json, Json>)]
#[nameth]
async fn prune_side_view(
    remote: ClientAddress,
    base: Arc<Path>,
    node: Arc<SideViewNode<()>>,
) -> Result<Option<Arc<SideViewNode<()>>>, ServerFnError> {
    Ok(remote::PRUNE_SIDE_VIEW_REMOTE_FN
        .call(remote, remote::PruneSideViewRequest { base, node })
        .await?)
}

#[server(protocol = Http<Json, Json>)]
#[nameth]
async fn create_file(
    remote: ClientAddress,
    path: FilePath<Arc<Path>>,
    name: String,
) -> Result<(), ServerFnError> {
    Ok(remote::CREATE_FILE_REMOTE_FN
        .call(remote, remote::CreateEntryRequest { path, name })
        .await?)
}

#[server(protocol = Http<Json, Json>)]
#[nameth]
async fn create_folder(
    remote: ClientAddress,
    path: FilePath<Arc<Path>>,
    name: String,
) -> Result<(), ServerFnError> {
    Ok(remote::CREATE_FOLDER_REMOTE_FN
        .call(remote, remote::CreateEntryRequest { path, name })
        .await?)
}

#[server(protocol = Http<Json, Json>)]
#[nameth]
async fn move_file(
    remote: ClientAddress,
    source: FilePath<Arc<Path>>,
    destination_folder: FilePath<Arc<Path>>,
) -> Result<(), ServerFnError> {
    Ok(remote::MOVE_FILE_REMOTE_FN
        .call(
            remote,
            remote::MoveFileRequest {
                source,
                destination_folder,
            },
        )
        .await?)
}

#[server(protocol = Http<Json, Json>)]
#[nameth]
async fn delete_file(
    remote: ClientAddress,
    path: FilePath<Arc<Path>>,
) -> Result<(), ServerFnError> {
    Ok(remote::DELETE_FILE_REMOTE_FN
        .call(remote, remote::DeleteFileRequest { path })
        .await?)
}

#[server(protocol = Http<Json, Json>)]
#[nameth]
async fn store_file_impl(
    remote: ClientAddress,
    path: FilePath<Arc<Path>>,
    content: String,
) -> Result<(), ServerFnError> {
    #[cfg(debug_assertions)]
    tokio::time::sleep(std::time::Duration::from_secs(1)).await;
    Ok(remote::STORE_FILE_REMOTE_FN
        .call(remote, remote::StoreFileRequest { path, content })
        .await?)
}

#[server(protocol = Http<Json, Json>)]
#[nameth]
async fn load_cursor_position(
    remote: ClientAddress,
    path: FilePath<Arc<Path>>,
) -> Result<Option<CursorPosition>, ServerFnError> {
    Ok(remote::LOAD_CURSOR_POSITION_REMOTE_FN
        .call(remote, remote::LoadCursorPositionRequest { path })
        .await?)
}

#[server(protocol = Http<Json, Json>)]
#[nameth]
async fn store_cursor_position(
    remote: ClientAddress,
    path: FilePath<Arc<Path>>,
    position: CursorPosition,
) -> Result<(), ServerFnError> {
    Ok(remote::STORE_CURSOR_POSITION_REMOTE_FN
        .call(
            remote,
            remote::StoreCursorPositionRequest { path, position },
        )
        .await?)
}
