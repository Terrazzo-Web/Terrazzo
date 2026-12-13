use std::sync::Arc;

use nameth::NamedType as _;
use nameth::nameth;
use terrazzo::prelude::*;

use super::SearchResult;
use crate::text_editor::manager::EditorState;
use crate::text_editor::side::SideViewNode;

#[derive(Clone)]
#[nameth]
pub struct EditorSearchState {
    pub(super) prev: Box<EditorState>,
    pub results: Arc<Vec<SearchResult>>,
}

impl std::fmt::Debug for EditorSearchState {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct(EditorSearchState::type_name()).finish()
    }
}

#[derive(Clone, Debug)]
pub struct SearchPreview {
    pub name: Arc<str>,
    pub query: Arc<str>,
    pub matched: super::SearchMatch,
}

pub struct SearchState {
    pub preview: XSignal<Option<SearchPreview>>,
    pub selection: XSignal<
        Option<(
            crate::text_editor::file_path::FilePath<Arc<std::path::Path>>,
            crate::text_editor::fsio::CursorPosition,
        )>,
    >,
    pub query: XSignal<Arc<str>>,
    pub is_active: XSignal<bool>,
    pub prev_side_view: XSignal<Option<Arc<SideViewNode>>>,
}

impl SearchState {
    pub fn new() -> Ptr<Self> {
        Self {
            preview: XSignal::new("search-preview", None),
            selection: XSignal::new("search-selection", None),
            query: XSignal::new("search-query", Default::default()),
            is_active: XSignal::new("is-search-active", false),
            prev_side_view: XSignal::new("prev-side-view", None),
        }
        .into()
    }
}
