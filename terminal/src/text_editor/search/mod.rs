use std::sync::Arc;

use super::fsio::CursorPosition;
use super::fsio::FileMetadata;

pub mod api;
#[cfg(feature = "client")]
pub mod client;
#[cfg(feature = "server")]
pub mod service;
#[cfg(feature = "client")]
pub mod state;
#[cfg(feature = "client")]
pub mod ui;

#[derive(Clone, Debug, Default, serde::Serialize, serde::Deserialize)]
pub struct SearchResult {
    pub metadata: FileMetadata,
    pub matches: Arc<Vec<SearchMatch>>,
}

#[derive(Clone, Debug, serde::Serialize, serde::Deserialize)]
pub struct SearchMatch {
    /// One-based source line number.
    pub line: usize,
    pub text: Arc<str>,
    pub context_start: usize,
    pub context: Vec<Arc<str>>,
    pub cursor: CursorPosition,
}
