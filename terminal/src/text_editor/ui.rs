#![cfg(feature = "text-editor-client")]

use std::path::Path;
use std::rc::Rc;
use std::sync::Arc;
use std::sync::Mutex;
use std::sync::atomic::AtomicU32;
use std::time::Duration;

use nameth::nameth;
use scopeguard::guard;
use server_fn::ServerFnError;
use terrazzo::autoclone;
use terrazzo::html;
use terrazzo::prelude::*;
use terrazzo::template;
use terrazzo::widgets::debounce::DoDebounce as _;
use terrazzo::widgets::element_capture::ElementCapture;
use wasm_bindgen_futures::spawn_local;
use web_sys::HtmlInputElement;
use web_sys::KeyboardEvent;

use self::diagnostics::Instrument as _;
use self::diagnostics::debug;
use self::diagnostics::debug_span;
use self::diagnostics::warn;
use self::editor::EditorDocument;
use self::editor::editor;
use self::folder::folder;
use super::file_path::FilePath;
use super::fsio;
use super::fsio::ROOT_BASE_PATH;
use super::fsio::ROOT_FILE_PATH;
use super::manager::EditorDataState;
use super::manager::EditorState;
use super::manager::SideViewMode;
use super::manager::TextEditorManager;
use super::notify::manager::SideViewNotify;
use super::notify::ui::NotifyService;
use super::search::state::EditorSearchState;
use super::search::state::SearchState;
use super::side::SideViewNode;
use super::side::SvnItem;
use super::side::SvnProperties;
use super::side::SvnStatus;
use super::state;
use super::state::PreviewMode;
use super::style;
use super::synchronized_state::SynchronizedState;
use super::synchronized_state::show_synchronized_state;
use crate::assets::icons;
use crate::frontend::menu::menu;
use crate::frontend::mousemove::MousemoveManager;
use crate::frontend::remotes::Remote;
use crate::frontend::remotes_ui::show_remote;
use crate::frontend::resize_bar::resize_bar_horz;
use crate::tiles::APP_COLLAPSIBLE_CONTENT;
use crate::tiles::id::TileId;
use crate::tiles::signals::TilePtr;

mod code_mirror;
pub mod drag;
mod editor;
mod editor_render;
pub(super) mod folder;
mod folder_diff;
mod folder_paste_listener;
mod html_viewer;
mod image_viewer;
mod milkdown;
mod pdf_viewer;
pub(super) mod side_view;
#[cfg(feature = "terminal")]
mod terminal;

pub(super) const STORE_FILE_DEBOUNCE_DELAY: Duration = if cfg!(debug_assertions) {
    Duration::from_millis(1500)
} else {
    Duration::from_millis(500)
};

/// The UI for the text editor app.
#[html]
#[template(tag = div)]
pub fn text_editor(tile: TilePtr) -> XElement {
    tag(
        style = "height: 100%;",
        text_editor_impl(tile.clone(), tile.remote.clone()),
    )
}

#[autoclone]
#[html]
#[template(tag = div)]
fn text_editor_impl(tile: TilePtr, #[signal] remote: Remote) -> XElement {
    let manager = Ptr::new(TextEditorManager {
        flush_editor: Default::default(),
        git_branches: XSignal::new("git-branches", Default::default()),
        git_branch: XSignal::new("git-branch", None),
        git_changes: XSignal::new("git-changes", None),
        viewed_paths: Default::default(),
        tile,
        remote: remote.clone(),
        path: FilePath {
            base: XSignal::new("base-path", ROOT_BASE_PATH.clone()),
            file: XSignal::new("file-path", ROOT_FILE_PATH.clone()),
        },
        file_history: XSignal::new("file-history", vec![]),
        while_prev_nav: Default::default(),
        force_edit_path: XSignal::new("force-edit-path", false),
        editor_state: XSignal::new("editor-state", EditorState::default()),
        show_editor_diff: XSignal::new("show-editor-diff", false),
        collapse_unchanged: XSignal::new("collapse-unchanged", true),
        show_html_preview: XSignal::new("show-html-preview", PreviewMode::default()),
        synchronized_state: XSignal::new("synchronized-state", SynchronizedState::Sync),
        side_view_mode: XSignal::new("side-view-mode", SideViewMode::Files),
        files_side_view: XSignal::new("files-side-view", None),
        search_side_view: XSignal::new("search-side-view", None),
        git_side_view: XSignal::new("git-side-view", None),
        is_git_repo: XSignal::new("is-git-repo", false),
        notify_service: Ptr::new(NotifyService::new(remote)),
        search: SearchState::new(),
        side_view_resize_manager: MousemoveManager::new(),
    });

    let consumers = Arc::default();
    manager.restore_paths(&consumers);
    let search_input: ElementCapture<HtmlInputElement> = ElementCapture::default();
    let search_shortcut = move |event: KeyboardEvent| {
        autoclone!(manager);
        autoclone!(search_input);
        if (event.ctrl_key() || event.meta_key())
            && event.shift_key()
            && event.key().eq_ignore_ascii_case("f")
        {
            event.prevent_default();
            manager.search.is_active.set(true);
            search_input.with(|input| {
                let () = input.focus().or_throw("focus");
                input.select();
            });
        }
    };

    div(
        key = "text-editor",
        class = style::TEXT_EDITOR,
        keydown = search_shortcut,
        mouseenter = super::git::ui::refresh_branches_on_enter(manager.clone()),
        mousemove = super::git::ui::refresh_on_mouse_activity(manager.clone()),
        #[cfg(not(feature = "client-prod"))]
        class = "text-editor-app",
        class %= is_focusable(
            manager.editor_state.clone(),
            manager.show_html_preview.clone(),
        ),
        div(
            class = style::HEADER,
            menu(manager.tile.clone()),
            super::git::ui::git_button(&manager),
            manager.base_path_selector(),
            previous_file_button(manager.clone(), manager.file_history.clone()),
            manager.file_path_selector(),
            manager.search_selector(search_input),
            fsio::ux::create_entry_controls(manager.clone(), manager.editor_state.clone()),
            toggle_html_preview(
                manager.editor_state.clone(),
                manager.show_html_preview.clone(),
            ),
            editor_diff_controls(
                manager.editor_state.clone(),
                manager.show_editor_diff.clone(),
                manager.show_html_preview.clone(),
                manager.collapse_unchanged.clone(),
            ),
            #[cfg(feature = "terminal")]
            manager.terminal_toggle(),
            manager.refresh_editor(),
            show_synchronized_state(manager.synchronized_state.clone()),
            show_remote(manager.tile.remote.clone()),
        ),
        editor_body(manager.clone()),
        super::git::ui::status_bar(manager.git_branches.clone(), manager.is_git_repo.clone()),
        #[cfg(feature = "terminal")]
        manager.terminal_panel(),
        after_render = move |_| {
            let _moved = &consumers;
        },
    )
}

#[html]
#[template(tag = button)]
fn previous_file_button(
    manager: Ptr<TextEditorManager>,
    #[signal] history: Vec<Arc<Path>>,
) -> XElement {
    let title = "Previous file";
    let title = if let Some(last) = history.last() {
        format!("{title}: {}", last.display()).into()
    } else {
        XString::from(title)
    };
    tag(
        r#type = "button",
        class = style::PREVIOUS_FILE,
        #[cfg(not(feature = "client-prod"))]
        class = "previous-file",
        title = title,
        aria_label = title.clone(),
        disabled = history.is_empty().then_some("disabled"),
        click = move |_| manager.navigate_to_previous_file(),
        img(src = icons::previous_file(), alt = ""),
    )
}

impl TextEditorManager {
    #[html]
    fn refresh_editor(&self) -> XElement {
        let file_path = self.path.file.clone();
        img(
            class = style::REFRESH_EDITOR,
            #[cfg(not(feature = "client-prod"))]
            class = "refresh-editor",
            src = icons::refresh(),
            title = "Refresh editor",
            click = move |_| file_path.force(file_path.get_value_untracked()),
        )
    }
}

#[html]
fn editor_body(manager: Ptr<TextEditorManager>) -> XElement {
    div(
        class = super::style::BODY,
        class = APP_COLLAPSIBLE_CONTENT,
        #[cfg(not(feature = "client-prod"))]
        class = "editor-body",
        manager.show_side_view(),
        resize_bar_horz(manager.side_view_resize_manager.clone(), Default::default()),
        div(
            class = style::EDITOR_PANE,
            editor_container(
                manager.clone(),
                manager.editor_state.clone(),
                manager.show_editor_diff.clone(),
                manager.show_html_preview.clone(),
                manager.side_view_mode.clone(),
            ),
            super::search::ui::previews::preview(manager.search.preview.clone()),
        ),
    )
}

#[html]
#[template(tag = span)]
fn toggle_html_preview(
    #[signal] editor_state: EditorState,
    show_html_preview: XSignal<PreviewMode>,
) -> XElement {
    if !editor_state.supports_preview() {
        return tag(style::display = "none", style::visibility = "hidden");
    }

    #[template(wrap = true)]
    fn make_class(#[signal] show_html_preview: PreviewMode) -> XAttributeValue {
        (show_html_preview != PreviewMode::Editor).then_some(style::ACTIVE)
    }

    #[template(wrap = true)]
    fn make_title(#[signal] show_html_preview: PreviewMode) -> XAttributeValue {
        match show_html_preview {
            PreviewMode::Preview => "Show editor",
            PreviewMode::Editor => "Show preview and editor",
            PreviewMode::SideBySide => "Show preview",
        }
    }

    img(
        class = style::TOGGLE_HTML_PREVIEW,
        class %= make_class(show_html_preview.clone()),
        #[cfg(not(feature = "client-prod"))]
        class = "toggle-html-preview",
        src = icons::text_editor(),
        title %= make_title(show_html_preview.clone()),
        click = move |_| show_html_preview.update(|show| Some(show.next())),
    )
}

#[html]
#[template(tag = span)]
fn editor_diff_controls(
    #[signal] editor_state: EditorState,
    show_editor_diff: XSignal<bool>,
    #[signal] show_html_preview: PreviewMode,
    collapse_unchanged: XSignal<bool>,
) -> XElement {
    let preview_only = editor_state.supports_preview() && !show_html_preview.shows_editor();
    let EditorState::Data(editor) = editor_state else {
        return tag(style::display = "none");
    };
    if preview_only {
        return tag(style::display = "none");
    }
    let file = editor.data.get_value_untracked();
    let has_diff = XSignal::new("diff-available", file_has_diff(&file));
    let generation = Arc::new(AtomicU32::new(0));
    let registration = editor.data.add_subscriber({
        let has_diff = has_diff.clone();
        let data = editor.data.clone();
        move |_| {
            use std::sync::atomic::Ordering::SeqCst;
            let version = generation.fetch_add(1, SeqCst) + 1;
            let generation = generation.clone();
            let has_diff = has_diff.clone();
            let data = data.clone();
            spawn_local(async move {
                if terrazzo::widgets::sleep::sleep(Duration::from_millis(150))
                    .await
                    .is_ok()
                    && generation.load(SeqCst) == version
                {
                    has_diff.set(file_has_diff(&data.get_value_untracked()));
                }
            });
        }
    });
    tag(
        class = style::DIFF_CONTROLS,
        diff_controls(has_diff, show_editor_diff, collapse_unchanged),
        after_render = move |_| {
            let _keep = &registration;
        },
    )
}

fn file_has_diff(file: &fsio::File) -> bool {
    match file {
        fsio::File::TextFile { content, .. } => file.has_diff(content),
        _ => false,
    }
}

#[html]
#[template(tag = span)]
fn diff_controls(
    #[signal] has_diff: bool,
    show_editor_diff: XSignal<bool>,
    collapse_unchanged: XSignal<bool>,
) -> XElement {
    if !has_diff {
        return tag(style::display = "none");
    }
    tag(
        class = style::DIFF_CONTROLS,
        toggle_unchanged_regions(show_editor_diff.clone(), collapse_unchanged),
        toggle_editor_diff(show_editor_diff),
    )
}

#[html]
fn toggle_editor_diff(show_editor_diff: XSignal<bool>) -> XElement {
    #[template(wrap = true)]
    fn make_class(#[signal] show_editor_diff: bool) -> XAttributeValue {
        show_editor_diff.then_some(style::ACTIVE)
    }

    #[template(wrap = true)]
    fn make_title(#[signal] show_editor_diff: bool) -> XAttributeValue {
        if show_editor_diff {
            "Hide diff"
        } else {
            "Show diff"
        }
    }

    img(
        class = style::TOGGLE_EDITOR_DIFF,
        class %= make_class(show_editor_diff.clone()),
        #[cfg(not(feature = "client-prod"))]
        class = "toggle-editor-diff",
        src = icons::diff(),
        title %= make_title(show_editor_diff.clone()),
        click = move |_| show_editor_diff.update(|show| Some(!show)),
    )
}

#[html]
#[template(tag = span)]
fn toggle_unchanged_regions(
    #[signal] show_editor_diff: bool,
    collapse_unchanged: XSignal<bool>,
) -> XElement {
    if !show_editor_diff {
        return tag(style::display = "none");
    }
    #[template(wrap = true)]
    fn make_src(#[signal] collapse_unchanged: bool) -> XAttributeValue {
        if collapse_unchanged {
            icons::chevron_bar_expand()
        } else {
            icons::chevron_bar_contract()
        }
    }
    #[template(wrap = true)]
    fn make_title(#[signal] collapse_unchanged: bool) -> XAttributeValue {
        if collapse_unchanged {
            "Show unchanged regions"
        } else {
            "Hide unchanged regions"
        }
    }
    img(
        class = style::TOGGLE_EDITOR_DIFF,
        #[cfg(not(feature = "client-prod"))]
        class = "toggle-unchanged-regions",
        src %= make_src(collapse_unchanged.clone()),
        title %= make_title(collapse_unchanged.clone()),
        click = move |_| collapse_unchanged.update(|collapse| Some(!collapse)),
    )
}

#[html]
#[template(tag = div)]
fn editor_container(
    manager: Ptr<TextEditorManager>,
    #[signal] editor_state: EditorState,
    #[signal] show_editor_diff: bool,
    #[signal] show_html_preview: PreviewMode,
    #[signal] side_view_mode: SideViewMode,
) -> XElement {
    // Flush before taking the content snapshot for a replacement editor.
    manager.flush_editor();
    let body = match editor_state {
        EditorState::Data(editor_state) => match &*editor_state.data.get_value_untracked() {
            fsio::File::TextFile {
                original,
                content,
                read_only,
                ..
            } => {
                let editor_document = EditorDocument::Text {
                    read_only: *read_only,
                    original: original.clone(),
                    content: content.clone(),
                };
                editor(
                    manager,
                    editor_state,
                    editor_document,
                    show_editor_diff,
                    show_html_preview,
                )
            }
            fsio::File::ImageFile { .. } => editor(
                manager,
                editor_state,
                EditorDocument::Image,
                show_editor_diff,
                show_html_preview,
            ),
            fsio::File::PdfFile { base64, .. } => {
                let base64 = base64.clone();
                editor(
                    manager,
                    editor_state,
                    EditorDocument::Pdf(base64),
                    show_editor_diff,
                    show_html_preview,
                )
            }
            fsio::File::Folder(list) => {
                let list = list.clone();
                match side_view_mode {
                    SideViewMode::Git => folder_diff::folder_diff(manager, editor_state.path),
                    SideViewMode::Files | SideViewMode::Search => {
                        folder(manager, Some(editor_state), list)
                    }
                }
            }
            fsio::File::Error(error) => {
                warn!("Failed to load file: {error}");
                return tag(
                    class = super::style::EDITOR_CONTAINER,
                    #[cfg(not(feature = "client-prod"))]
                    class = "editor-container",
                );
            }
        },
        EditorState::Search(EditorSearchState { results, .. }) => {
            let results = Arc::new(
                results
                    .iter()
                    .map(|result| result.metadata.clone())
                    .collect(),
            );
            folder(manager, None, results)
        }
        EditorState::Empty => {
            return tag(
                class = super::style::EDITOR_CONTAINER,
                #[cfg(not(feature = "client-prod"))]
                class = "editor-container",
            );
        }
    };
    tag(
        class = super::style::EDITOR_CONTAINER,
        #[cfg(not(feature = "client-prod"))]
        class = "editor-container",
        body,
    )
}

impl TextEditorManager {
    fn empty_side_view(self: &Ptr<Self>, base: Arc<Path>) -> Arc<SideViewNode> {
        Arc::new(SideViewNode {
            properties: SvnProperties {
                status: SvnStatus::Active,
            },
            item: SvnItem::Folder {
                folder: Default::default(),
                notify: self.watch_side_view_folder(&FilePath {
                    base,
                    file: ROOT_FILE_PATH.clone(),
                }),
            },
        })
    }

    /// Restores the paths
    #[autoclone]
    #[nameth]
    fn restore_paths(self: &Ptr<Self>, consumers: &Arc<Mutex<Consumers>>) {
        let this = self;
        spawn_local(async move {
            autoclone!(this, consumers);
            let registrations = Consumers::default().append(this.make_file_async_view());
            let registrations = guard(registrations, |registrations| {
                *consumers.lock().unwrap() = registrations
                    .append(this.save_editor_path_on_change())
                    .append(this.save_on_change(this.path.base.clone(), state::base_path::set))
                    .append(this.save_on_change(this.path.file.clone(), state::file_path::set))
                    .append(this.save_on_change(
                        this.show_editor_diff.clone(),
                        state::show_editor_diff::set,
                    ))
                    .append(this.save_on_change(
                        this.show_html_preview.clone(),
                        state::show_html_preview::set,
                    ))
                    .append(this.save_side_view_on_change())
                    .append(this.save_on_change(this.search.query.clone(), state::search::set))
                    .append(this.path.base.add_subscriber(move |base_path| {
                        autoclone!(this);
                        let batch = Batch::use_batch("Update base path");
                        this.side_view_mode.set(SideViewMode::Files);
                        this.search_side_view.force(None);
                        this.git_side_view.force(None);
                        this.git_changes.force(None);
                        this.is_git_repo.set(false);
                        this.git_branch.set(None);
                        this.git_branches.set(super::git::Branches::default());
                        this.viewed_paths.borrow_mut().clear();
                        this.file_history.set(vec![]);
                        this.path.file.force(ROOT_FILE_PATH.clone());
                        this.files_side_view
                            .force(Some(this.empty_side_view(base_path)));
                        drop(batch);
                        super::git::ui::refresh(&this);
                    }))
                    .append(this.track_file_history())
            });
            let tile_id = this.tile.id;
            let remote: Remote = this.remote.clone();
            let (get_paths, get_editor_diff, get_html_preview) = futures::future::join3(
                futures::future::join4(
                    state::side_view::get(Some(tile_id), remote.clone()),
                    state::base_path::get(Some(tile_id), remote.clone()),
                    state::file_path::get(Some(tile_id), remote.clone()),
                    state::search::get(Some(tile_id), remote.clone()),
                ),
                state::show_editor_diff::get(Some(tile_id), remote.clone()),
                state::show_html_preview::get(Some(tile_id), remote.clone()),
            )
            .await;
            let (get_side_view, get_base_path, get_file_path, get_search) = get_paths;
            let saved_path = this.tile.app_config.get_value_untracked().editor_path;
            let base_path = saved_path
                .as_ref()
                .map(|path| path.base.clone())
                .or_else(|| get_base_path.as_ref().ok().cloned());
            let file_path = saved_path
                .map(|path| path.file)
                .or_else(|| get_file_path.ok());
            let side_view = if let Ok(side_view) = get_side_view {
                debug!("Setting side_view to {side_view:?}");
                let base_path = base_path
                    .clone()
                    .unwrap_or_else(|| this.path.base.get_value_untracked());
                match fsio::client::prune_side_view(
                    this.remote.clone(),
                    base_path.clone(),
                    side_view.clone(),
                )
                .await
                {
                    Ok(pruned_side_view) => {
                        debug!("Pruned stale side_view entries: {pruned_side_view:?}");
                        Some((base_path, pruned_side_view))
                    }
                    Err(error) => {
                        warn!("Failed to prune stale side_view entries: {error}");
                        None
                    }
                }
            } else {
                None
            };
            let batch = Batch::use_batch(Self::RESTORE_PATHS);
            if let Some(p) = base_path {
                this.path.base.force(p);
            }
            if let Some(p) = file_path {
                this.path.file.force(p);
            }
            if let Some((base_path, side_view)) = side_view {
                this.files_side_view
                    .force(this.live_side_view(&base_path, side_view));
            }
            // A new tile has no saved tree, but still needs a root folder to expand.
            this.files_side_view.update(|side_view| {
                side_view
                    .is_none()
                    .then(|| Some(this.empty_side_view(this.path.base.get_value_untracked())))
            });
            this.force_edit_path.set(
                this.path.base.get_value_untracked().iter().next().is_none()
                    || this.path.file.get_value_untracked().iter().next().is_none(),
            );
            if let Ok(value) = get_editor_diff {
                this.show_editor_diff.force(value);
            }
            if let Ok(value) = get_html_preview {
                this.show_html_preview.force(value);
            }
            if let Ok(p) = get_search {
                this.search.query.force(p);
            }

            super::git::ui::refresh(&this);

            drop(batch);
            drop(registrations);
        });
    }

    #[autoclone]
    fn make_file_async_view(self: &Ptr<Self>) -> Consumers {
        let this = self;
        this.path.file.add_subscriber(move |file_path| {
            autoclone!(this);
            let _span = debug_span!("File path changed").entered();
            let end = guard((), |()| debug!("End"));
            debug!("Start");
            let loading = SynchronizedState::enqueue(this.synchronized_state.clone());
            let task = async move {
                autoclone!(this);
                let path = FilePath {
                    base: this.path.base.get_value_untracked(),
                    file: file_path,
                };
                let selection = this
                    .search
                    .selection
                    .get_value_untracked()
                    .filter(|(selected_path, _)| *selected_path == path)
                    .map(|(_, cursor)| cursor);
                let branch = this.git_branch.get_value_untracked();
                let data = super::git::ui::load_file(&this, path.clone())
                    .await
                    .unwrap_or_else(|error| Some(fsio::File::Error(error.to_string())))
                    .map(Arc::new);
                let cursor_position = match data.as_deref() {
                    Some(fsio::File::TextFile { .. }) => {
                        if selection.is_some() {
                            selection
                        } else if this.search.is_active.get_value_untracked() {
                            super::search::api::get_highlight_ranges(
                                this.remote.clone(),
                                path.clone(),
                                this.search.query.get_value_untracked().to_string(),
                            )
                            .await
                            .unwrap_or_else(|error| {
                                warn!("Failed to load search highlights: {error}");
                                None
                            })
                        } else {
                            fsio::client::load_cursor_position(this.remote.clone(), path.clone())
                                .await
                                .unwrap_or_else(|error| {
                                    warn!("Failed to load cursor position: {error}");
                                    None
                                })
                        }
                    }
                    _ => None,
                };

                if this.path.as_ref().map(|s| s.get_value_untracked()) != path
                    || this.git_branch.get_value_untracked() != branch
                {
                    debug!("Ignoring stale file load for {:?}", path);
                    drop(loading);
                    return;
                }

                if let Some(
                    fsio::File::TextFile { metadata, .. }
                    | fsio::File::PdfFile { metadata, .. }
                    | fsio::File::ImageFile { metadata, .. },
                ) = data.as_deref()
                {
                    let metadata = metadata.clone();
                    this.add_to_side_view(&path, |old| {
                        if let Some(old) = old
                            && matches!(old.item, SvnItem::SearchFile { .. })
                        {
                            return Some(old.clone());
                        }
                        Some(SideViewNode {
                            properties: SvnProperties {
                                status: SvnStatus::Active,
                            },
                            item: SvnItem::File { metadata },
                        })
                    });
                }

                this.search.selection.force(None);
                let batch = Batch::use_batch("Update editor document");
                let has_diff = match data.as_deref() {
                    Some(file @ fsio::File::TextFile { content, .. }) => file.has_diff(content),
                    _ => false,
                };
                if !has_diff {
                    this.show_editor_diff.set(false);
                }
                if let Some(data) = data {
                    this.editor_state.force(EditorState::Data(EditorDataState {
                        path,
                        data: XSignal::new("editor-document", data),
                        cursor_position,
                    }))
                } else {
                    this.editor_state.force(EditorState::default());
                }
                drop(batch);
                drop(loading);
                drop(end);
            };
            spawn_local(task.in_current_span());
        })
    }

    #[autoclone]
    fn save_side_view_on_change(self: &Ptr<Self>) -> Consumers {
        let tile_id = self.tile.id;
        let remote = self.remote.clone();
        self.files_side_view.add_subscriber(move |side_view| {
            spawn_local(async move {
                autoclone!(remote);
                let side_view = Self::stored_side_view(side_view);
                let () = state::side_view::set(Some(tile_id), remote, side_view)
                    .await
                    .unwrap_or_else(|error| warn!("Failed to save: {error}"));
            })
        })
    }

    fn save_editor_path_on_change(self: &Ptr<Self>) -> Consumers {
        let tile_id = self.tile.id;
        let remote = self.remote.clone();
        // Serialize saves for both selectors so base-path resets and rapid navigation
        // cannot leave an older file selection on disk.
        let save = Rc::new(Duration::from_millis(100).async_debounce(move |path| {
            let remote = remote.clone();
            async move {
                if let Err(error) = crate::tiles::api::set_editor_path(tile_id, remote, path).await
                {
                    warn!("Failed to save editor path: {error}");
                }
            }
        }));
        let mut consumers = Consumers::default();
        for signal in [self.path.base.clone(), self.path.file.clone()] {
            let this = self.clone();
            let save = save.clone();
            consumers = consumers.append(signal.add_subscriber(move |_| {
                let path = FilePath {
                    base: this.path.base.get_value_untracked(),
                    file: this.path.file.get_value_untracked(),
                };
                let mut config = this.tile.app_config.get_value_untracked();
                // File notifications force the path signal to reload the document.
                // Reloading the same path must not write tiles.json again.
                if config.editor_path.as_ref() == Some(&path) {
                    return;
                }
                config.editor_path = Some(path.clone());
                this.tile.app_config.set(config);
                let saving = save(path);
                spawn_local(async move {
                    saving.await;
                });
            }));
        }
        consumers
    }

    #[autoclone]
    fn save_on_change<T>(
        &self,
        path: XSignal<T>,
        setter: impl AsyncFn(Option<TileId>, Remote, T) -> Result<(), ServerFnError> + Copy + 'static,
    ) -> Consumers
    where
        T: Clone + 'static,
    {
        let tile_id = self.tile.id;
        let remote = self.remote.clone();
        path.add_subscriber(move |p| {
            spawn_local(async move {
                autoclone!(remote);
                let () = setter(Some(tile_id), remote, p)
                    .await
                    .unwrap_or_else(|error| warn!("Failed to save: {error}"));
            })
        })
    }
}

#[derive(Clone, Copy, Debug)]
pub enum RemoveBehavior {
    Hard,
    Soft,
}

#[template(wrap = true)]
fn is_focusable(
    #[signal] state: EditorState,
    #[signal] show_html_preview: PreviewMode,
) -> XAttributeValue {
    let EditorState::Data(EditorDataState { data, .. }) = &state else {
        return None;
    };
    let fsio::File::TextFile { .. } = *data.get_value_untracked() else {
        return None;
    };
    let is_html_preview = state.is_html() && show_html_preview == PreviewMode::Preview;
    (!is_html_preview).then_some(style::IS_FOCUSABLE)
}
