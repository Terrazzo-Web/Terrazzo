use std::sync::Arc;

use super::fsio::CursorPosition;
use super::fsio::FileMetadata;

pub mod api;
#[cfg(feature = "text-editor-client")]
pub mod client;
#[cfg(feature = "text-editor-server")]
pub mod service;
#[cfg(feature = "text-editor-client")]
pub mod state;
#[cfg(feature = "text-editor-client")]
pub mod ui;

#[derive(Clone, Debug, Default, serde::Serialize, serde::Deserialize)]
pub struct SearchResult {
    #[cfg_attr(not(feature = "diagnostics"), serde(rename = "m"))]
    pub metadata: FileMetadata,
    #[cfg_attr(not(feature = "diagnostics"), serde(rename = "r"))]
    pub matches: Arc<Vec<SearchMatch>>,
}

#[derive(Clone, Debug, serde::Serialize, serde::Deserialize)]
pub struct SearchMatch {
    /// One-based source line number.
    #[cfg_attr(not(feature = "diagnostics"), serde(rename = "l"))]
    pub line: usize,
    #[cfg_attr(not(feature = "diagnostics"), serde(rename = "t"))]
    pub text: Arc<str>,
    #[cfg_attr(not(feature = "diagnostics"), serde(rename = "s"))]
    pub context_start: usize,
    #[cfg_attr(not(feature = "diagnostics"), serde(rename = "c"))]
    pub context: Vec<Arc<str>>,
    #[cfg_attr(not(feature = "diagnostics"), serde(rename = "p"))]
    pub cursor: CursorPosition,
}
