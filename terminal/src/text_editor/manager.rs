#![cfg(feature = "text-editor-client")]

use std::cell::RefCell;
use std::collections::HashSet;
use std::path::Path;
use std::sync::Arc;
use std::sync::atomic::AtomicBool;
use std::sync::atomic::Ordering::SeqCst;

use terrazzo::prelude::*;

use super::file_path::FilePath;
use super::fsio;
use super::notify::ui::NotifyService;
use super::search::state::EditorSearchState;
use super::search::state::SearchState;
use super::side::SideViewNode;
use super::state::PreviewMode;
use super::synchronized_state::SynchronizedState;
use crate::frontend::mousemove::MousemoveManager;
use crate::frontend::remotes::Remote;
use crate::tiles::signals::TilePtr;

pub(super) struct TextEditorManager {
    pub flush_editor: std::cell::RefCell<Option<Ptr<dyn Fn()>>>,
    pub git_branches: XSignal<super::git::Branches>,
    pub git_branch: XSignal<Option<String>>,
    pub git_changes: XSignal<Option<Arc<Vec<fsio::FileMetadata>>>>,
    pub viewed_paths: std::cell::RefCell<HashSet<Arc<Path>>>,
    pub tile: TilePtr,
    pub remote: Remote,
    pub path: FilePath<XSignal<Arc<Path>>>,
    pub file_history: XSignal<Vec<Arc<Path>>>,
    pub while_prev_nav: AtomicBool,
    pub force_edit_path: XSignal<bool>,
    pub editor_state: XSignal<EditorState>,
    pub show_editor_diff: XSignal<bool>,
    pub collapse_unchanged: XSignal<bool>,
    pub show_html_preview: XSignal<PreviewMode>,
    pub synchronized_state: XSignal<SynchronizedState>,
    pub side_view_mode: XSignal<SideViewMode>,
    pub files_side_view: XSignal<Option<Arc<SideViewNode>>>,
    pub search_side_view: XSignal<Option<Arc<SideViewNode>>>,
    pub git_side_view: XSignal<Option<Arc<SideViewNode>>>,
    pub is_git_repo: XSignal<bool>,
    pub notify_service: Ptr<NotifyService>,
    pub search: Ptr<SearchState>,
    pub side_view_resize_manager: MousemoveManager,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) enum SideViewMode {
    #[default]
    Files,
    Search,
    Git,
}

#[derive(Clone, Debug, Default)]
pub(super) enum EditorState {
    Data(EditorDataState),
    Search(EditorSearchState),
    #[default]
    Empty,
}

impl TextEditorManager {
    /// Each view owns its tree independently; changing modes only selects a tree.
    pub(super) fn active_side_view(&self) -> &XSignal<Option<Arc<SideViewNode>>> {
        match self.side_view_mode.get_value_untracked() {
            SideViewMode::Files => &self.files_side_view,
            SideViewMode::Search => &self.search_side_view,
            SideViewMode::Git => &self.git_side_view,
        }
    }

    pub(super) fn track_file_history(self: &Ptr<Self>) -> Consumers {
        let previous = RefCell::new(self.path.as_ref().map(|path| path.get_value_untracked()));
        let manager = self.clone();
        self.path.file.add_subscriber(move |file| {
            let path = FilePath {
                base: manager.path.base.get_value_untracked(),
                file,
            };
            let previous = previous.replace(path.clone());
            let while_prev_nav = manager.while_prev_nav.swap(false, SeqCst);
            if previous.base != path.base {
                manager.file_history.set(vec![]);
            } else if !while_prev_nav && previous.file != path.file {
                manager.file_history.update(|history| {
                    let mut history = history.iter().take(100).cloned().collect::<Vec<_>>();
                    history.push(previous.file);
                    Some(history)
                });
            }
        })
    }

    pub(super) fn navigate_to_previous_file(&self) {
        let previous = self.file_history.update(|history| {
            let mut history = history.clone();
            let previous = history.pop();
            previous.is_some().then_some(history).and_return(previous)
        });
        if let Some(previous) = previous {
            self.flush_editor();
            self.while_prev_nav.store(true, SeqCst);
            // Force a notification so the registration always clears the guard.
            self.path.file.force(previous);
        }
    }

    pub(super) fn flush_editor(&self) {
        let flush = self.flush_editor.borrow().clone();
        if let Some(flush) = flush {
            flush();
        }
    }

    pub(super) fn update_text_content(data: &XSignal<Arc<fsio::File>>, content: Arc<str>) {
        data.update(|file| {
            let fsio::File::TextFile { .. } = &**file else {
                return None;
            };
            let mut file = file.clone();
            if let fsio::File::TextFile {
                content: current, ..
            } = Arc::make_mut(&mut file)
            {
                *current = content;
            }
            Some(file)
        });
    }
}

impl EditorState {
    pub(super) fn is_html(&self) -> bool {
        matches!(self, Self::Data(editor_state) if editor_state.is_html())
    }

    pub(super) fn supports_preview(&self) -> bool {
        matches!(self, Self::Data(editor_state) if editor_state.supports_preview())
    }
}

#[derive(Clone)]
pub(super) struct EditorDataState {
    pub path: FilePath<Arc<Path>>,
    // Content updates notify document consumers without replacing the mounted editor.
    pub data: XSignal<Arc<fsio::File>>,
    pub cursor_position: Option<fsio::CursorPosition>,
}

impl EditorDataState {
    pub(super) fn is_html(&self) -> bool {
        self.path.file.extension() == Some("html".as_ref())
    }

    pub(super) fn is_markdown(&self) -> bool {
        self.path.file.extension() == Some("md".as_ref())
    }

    pub(super) fn supports_preview(&self) -> bool {
        self.is_html() || self.is_markdown()
    }
}

impl PreviewMode {
    pub(super) fn next(self) -> Self {
        match self {
            Self::Preview => Self::Editor,
            Self::Editor => Self::SideBySide,
            Self::SideBySide => Self::Preview,
        }
    }

    pub(super) fn shows_editor(self) -> bool {
        matches!(self, Self::Editor | Self::SideBySide)
    }
}

impl std::fmt::Debug for EditorDataState {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Editor")
            .field("path", &self.path)
            .field("data", &self.data)
            .finish()
    }
}
