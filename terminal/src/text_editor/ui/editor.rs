use std::path::Path;
use std::sync::Arc;
use std::sync::Mutex;
use std::sync::atomic::AtomicU32;
use std::sync::atomic::Ordering::SeqCst;

use scopeguard::guard;
use terrazzo::autoclone;
use terrazzo::html;
use terrazzo::prelude::*;
use terrazzo::template;
use wasm_bindgen::JsValue;
use wasm_bindgen_futures::spawn_local;
use web_sys::Element;

use self::diagnostics::Instrument as _;
use self::diagnostics::debug;
use self::diagnostics::debug_span;
use self::diagnostics::warn;
use super::editor_render::EditorBodyContext;
use super::editor_render::EditorType;
use super::editor_render::make_pdf_body;
use super::fsio;
use super::fsio::client::store_file;
use super::style;
use crate::frontend::input_overlay::InputOverlay;
use crate::text_editor::file_path::FilePath;
use crate::text_editor::manager::EditorDataState;
use crate::text_editor::manager::TextEditorManager;
use crate::text_editor::notify::server_fn::EventKind;
use crate::text_editor::notify::server_fn::FileEventKind;
use crate::text_editor::notify::server_fn::NotifyResponse;
use crate::text_editor::state::PreviewMode;
use crate::text_editor::synchronized_state::SynchronizedState;
use crate::text_editor::ui::ROOT_FILE_PATH;

#[derive(Clone)]
pub(super) enum EditorDocument {
    Text {
        read_only: bool,
        original: Option<Arc<str>>,
        content: Arc<str>,
    },
    Pdf(Arc<str>),
    Image,
}

pub(super) trait EditorBody {
    fn flush(&self) {}

    fn has_pending_changes(&self) -> bool {
        false
    }

    fn set_content(&self, content: String);

    fn insert_text(&self, _text: String) {}

    fn focus(&self) {}

    fn cargo_check(&self, _diagnostics: JsValue) {}

    fn set_collapse_unchanged(&self, _collapse: bool) {}
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum EditorMode {
    SingleFile,
    FolderDiff,
}

pub fn editor(
    manager: Ptr<TextEditorManager>,
    editor_state: EditorDataState,
    document: EditorDocument,
    show_editor_diff: bool,
    show_html_preview: PreviewMode,
) -> XElement {
    let collapse = manager.collapse_unchanged.clone();
    editor_with_options(
        manager,
        editor_state,
        document,
        show_editor_diff,
        show_html_preview,
        collapse,
        EditorMode::SingleFile,
    )
}

#[autoclone]
#[html]
#[template(tag = div, key = {
    use std::sync::atomic::AtomicI32;
    use std::sync::atomic::Ordering::SeqCst;
    static NEXT: AtomicI32 = AtomicI32::new(1);
    format!("editor-{}", NEXT.fetch_add(1, SeqCst))
})]
pub(super) fn editor_with_options(
    manager: Ptr<TextEditorManager>,
    editor_state: EditorDataState,
    document: EditorDocument,
    show_editor_diff: bool,
    show_html_preview: PreviewMode,
    collapse_unchanged: XSignal<bool>,
    mode: EditorMode,
) -> XElement {
    let read_only = matches!(
        document,
        EditorDocument::Text {
            read_only: true,
            ..
        }
    );
    let is_html = mode == EditorMode::SingleFile && editor_state.is_html();
    let is_svg = mode == EditorMode::SingleFile
        && editor_state
            .path
            .file
            .extension()
            .is_some_and(|extension| extension.eq_ignore_ascii_case("svg"));
    let show_html_preview = if is_svg {
        PreviewMode::SideBySide
    } else {
        show_html_preview
    };
    let is_markdown = mode == EditorMode::SingleFile && editor_state.is_markdown();
    let data = editor_state.data.clone();
    let EditorDataState {
        path,
        cursor_position,
        ..
    } = editor_state;
    let editor_type = if matches!(document, EditorDocument::Pdf(_)) {
        EditorType::Pdf
    } else if matches!(document, EditorDocument::Image) {
        EditorType::Image
    } else if is_markdown {
        EditorType::Markdown
    } else if is_svg {
        EditorType::Svg
    } else if is_html {
        EditorType::Html
    } else {
        EditorType::Text
    };
    let preview_pane = match (&document, editor_type) {
        (EditorDocument::Text { content, .. }, EditorType::Html) => {
            Some(super::html_viewer::html_viewer(content.clone()))
        }
        (EditorDocument::Text { content, .. }, EditorType::Svg) => {
            Some(super::html_viewer::svg_viewer(content.clone()))
        }
        (EditorDocument::Image, _) => Some(super::image_viewer::image_viewer(&manager, &path)),
        (_, EditorType::Markdown) => Some(div(
            class = super::milkdown::style::MILKDOWN_WYSIWYG_PANE,
            #[cfg(not(feature = "client-prod"))]
            class = "milkdown-wysiwyg-pane",
        )),
        _ => None,
    };
    let source_pane = match editor_type {
        EditorType::Html | EditorType::Svg => Some(div(
            class = super::html_viewer::style::HTML_SOURCE_PANE,
            #[cfg(not(feature = "client-prod"))]
            class = "html-source-pane",
        )),
        EditorType::Markdown => Some(div(
            class = super::milkdown::style::MILKDOWN_SOURCE_PANE,
            #[cfg(not(feature = "client-prod"))]
            class = "milkdown-source-pane",
        )),
        _ => None,
    };

    // Count edits waiting (debounced) to be committed. Notifications can arrive
    // out of causal order, so don't refresh CodeMirror while local edits are pending.
    let writing = Arc::new(AtomicU32::new(0));

    let editor_body: Ptr<Mutex<Option<Box<dyn EditorBody>>>> = Ptr::new(Mutex::new(None));
    let collapse_registration = collapse_unchanged.add_subscriber(move |collapse| {
        autoclone!(editor_body);
        if let Some(body) = &*editor_body.lock().unwrap() {
            body.set_collapse_unchanged(collapse);
        }
    });
    let focus_editor: Ptr<dyn Fn()> = Ptr::new(move || {
        autoclone!(editor_body);
        if let Some(editor_body) = &*editor_body.lock().unwrap() {
            editor_body.focus();
        }
    });
    let (input_overlay_html, input_overlay) =
        if !read_only && editor_type.use_overlay(show_html_preview) {
            let send_to_editor: Ptr<dyn Fn(String)> = Ptr::new(move |text| {
                autoclone!(editor_body);
                if let Some(editor_body) = &*editor_body.lock().unwrap() {
                    editor_body.insert_text(text);
                }
            });

            let InputOverlay {
                is_open: is_input_overlay_open,
                html: input_overlay_html,
                textarea: input_overlay_textarea,
            } = InputOverlay::new(send_to_editor, focus_editor.clone());
            (
                Some(input_overlay_html),
                Some((is_input_overlay_open, input_overlay_textarea)),
            )
        } else {
            (None, None)
        };

    let edits_notify_registration = manager.notify_service.watch_file(
        &path,
        make_edits_notify_handler(&manager, &editor_body, &path, &writing, &data),
    );
    let base_path = FilePath {
        base: path.base.clone(),
        file: ROOT_FILE_PATH.clone(),
    };
    let diagnostics_notify_registration = manager.notify_service.watch_file(
        &base_path,
        make_diagnostics_notify_handler(&editor_body, &base_path),
    );

    tag(
        class = style::EDITOR,
        class = (mode == EditorMode::FolderDiff).then_some(super::folder_diff::style::DIFF_EDITOR),
        class = editor_type.class(),
        class = (editor_type == EditorType::Svg).then_some(super::html_viewer::style::SVG_VIEWER),
        class = editor_type.preview_mode_class(show_html_preview),
        #[cfg(not(feature = "client-prod"))]
        class = (editor_type == EditorType::Pdf).then_some("pdf-viewer"),
        #[cfg(not(feature = "client-prod"))]
        class = matches!(editor_type, EditorType::Html | EditorType::Svg).then_some("html-viewer"),
        #[cfg(not(feature = "client-prod"))]
        class = (editor_type == EditorType::Markdown).then_some("milkdown-editor"),
        #[cfg(not(feature = "client-prod"))]
        class = (editor_type == EditorType::Text).then_some("code-mirror-editor"),
        preview_pane..,
        source_pane..,
        input_overlay_html..,
        mouseenter = move |_| {
            // Focusing a diff editor on hover can scroll its header out from
            // under the pointer while the user is clicking a card control.
            if mode == EditorMode::FolderDiff {
                return;
            }
            if let Some((is_input_overlay_open, input_overlay_textarea)) = &input_overlay
                && is_input_overlay_open.get_value_untracked()
            {
                input_overlay_textarea.try_with(|textarea| {
                    textarea.focus().unwrap_or_else(|error| {
                        warn!("Failed to focus: {error:?}");
                    })
                });
            } else if editor_type != EditorType::Markdown {
                focus_editor()
            }
        },
        after_render = move |element| {
            autoclone!(path);
            let _moved = &collapse_registration;
            let _moved = &edits_notify_registration;
            let _moved = &diagnostics_notify_registration;
            let context = EditorBodyContext {
                manager: &manager,
                path: &path,
                writing: &writing,
                data: &data,
                element,
                cursor_position,
                editor_type,
                show_editor_diff,
                read_only,
                focus_on_mount: mode == EditorMode::SingleFile,
                show_html_preview,
            };
            let body = match &document {
                EditorDocument::Text {
                    original, content, ..
                } => context.make_text_body(original, content),
                EditorDocument::Pdf(base64) => Some(make_pdf_body(element, base64)),
                EditorDocument::Image => None,
            };
            if let Some(body) = &body {
                body.set_collapse_unchanged(collapse_unchanged.get_value_untracked());
            }
            *editor_body.lock().unwrap() = body;
            if mode == EditorMode::SingleFile {
                // Preserve the single-file flush before taking a replacement snapshot.
                let body = Ptr::downgrade(&editor_body);
                *manager.flush_editor.borrow_mut() = Some(Ptr::new(move || {
                    if let Some(body) = body.upgrade()
                        && let Some(body) = &*body.lock().unwrap()
                    {
                        body.flush();
                    }
                }));
            }
        },
    )
}

/// Receives full documents after the editors' 200 ms trailing debounce, or
/// immediately on teardown. Serialization and JS-to-Rust copying happen once
/// per emission rather than per keystroke. Normal saves are coalesced separately;
/// teardown bypasses that save window. Cursor updates and disk reloads are excluded.
pub(super) fn make_on_change(
    manager: &Ptr<TextEditorManager>,
    path: &FilePath<Arc<Path>>,
    writing: &Arc<AtomicU32>,
    data: &XSignal<Arc<fsio::File>>,
    html_preview: Option<Element>,
    editor_type: EditorType,
) -> Closure<dyn FnMut(JsValue, bool)> {
    let manager = manager.clone();
    let data = data.clone();
    let path = path.clone();
    let writing = writing.clone();
    Closure::new(move |content: JsValue, immediate: bool| {
        let path = path.clone();
        let writing = writing.clone();
        let Some(content) = content.as_string() else {
            debug!("Changed content is not a string");
            return;
        };
        if let Some(html_preview) = &html_preview {
            super::html_viewer::update_preview(editor_type, html_preview, &content);
        }
        TextEditorManager::update_text_content(&data, Arc::from(content.as_str()));
        writing.fetch_add(1, SeqCst);
        let writing_done = guard((), move |()| {
            writing.fetch_sub(1, SeqCst);
        });
        let synchronized_state_done =
            SynchronizedState::enqueue(manager.synchronized_state.clone());
        let write = store_file(
            manager.remote.clone(),
            path,
            content,
            guard((), move |()| ()),
            (writing_done, synchronized_state_done),
            immediate,
        );
        spawn_local(write.in_current_span());
    })
}

/// Mark the debounce window as unsaved without transferring any document text.
pub(super) fn make_on_dirty(manager: &Ptr<TextEditorManager>) -> Closure<dyn FnMut(bool)> {
    let state = manager.synchronized_state.clone();
    let mut pending: Option<Box<dyn Send + Sync>> = None;
    Closure::new(move |dirty: bool| {
        if dirty {
            if pending.is_none() {
                pending = Some(Box::new(SynchronizedState::enqueue(state.clone())));
            }
        } else {
            pending = None;
        }
    })
}

pub(super) fn make_on_flush(
    manager: &Ptr<TextEditorManager>,
    path: &FilePath<Arc<Path>>,
) -> Closure<dyn FnMut()> {
    let manager = manager.clone();
    let path = path.clone();
    Closure::new(move || {
        fsio::client::flush_file(&manager.remote, &path);
    })
}

#[autoclone]
pub(super) fn make_on_cursor_position_change(
    manager: &Ptr<TextEditorManager>,
    path: &FilePath<Arc<Path>>,
) -> Closure<dyn FnMut(JsValue)> {
    Closure::new(move |cursor_position: JsValue| {
        autoclone!(manager, path);
        let Ok(cursor_position) = serde_wasm_bindgen::from_value(cursor_position) else {
            debug!("Changed cursor position is invalid");
            return;
        };
        let write = async move {
            autoclone!(manager, path);
            let synchronized_state_done =
                SynchronizedState::enqueue(manager.synchronized_state.clone());
            let () =
                fsio::client::store_cursor_position(manager.remote.clone(), path, cursor_position)
                    .await;
            drop(synchronized_state_done);
        };
        spawn_local(write.in_current_span());
    })
}

#[autoclone]
fn make_edits_notify_handler(
    manager: &Ptr<TextEditorManager>,
    editor_body: &Ptr<Mutex<Option<Box<dyn EditorBody>>>>,
    path: &FilePath<Arc<Path>>,
    writing: &Arc<AtomicU32>,
    data: &XSignal<Arc<fsio::File>>,
) -> impl Fn(&NotifyResponse) + 'static {
    move |event| {
        autoclone!(manager, editor_body, path, writing, data);
        let _span = debug_span!("Editor notifier", ?path).entered();
        let EventKind::File(FileEventKind::Create | FileEventKind::Modify) = event.kind else {
            return;
        };
        spawn_local(
            notify_edit(
                manager.clone(),
                editor_body.clone(),
                path.clone(),
                writing.clone(),
                data.clone(),
            )
            .in_current_span(),
        );
    }
}

/// Reloads the full file once for each Create/Modify event delivered by the file
/// watcher, including events caused by our own saves. Events are not debounced
/// here, so one disk operation may trigger multiple reloads.
///
/// Each invocation performs a full-file server read and response transfer, which
/// scale with file size. Pending local writes suppress applying the response to
/// the editor, but the load has already happened. For multi-megabyte files, bursts
/// of notifications can therefore cause repeated large transfers even when the
/// response is discarded; this path does not send incremental changes.
async fn notify_edit(
    manager: Ptr<TextEditorManager>,
    editor_body: Ptr<Mutex<Option<Box<dyn EditorBody>>>>,
    path: FilePath<Arc<Path>>,
    writing: Arc<AtomicU32>,
    data: XSignal<Arc<fsio::File>>,
) {
    debug!("Loading modified file");
    match fsio::client::load_file(manager.remote.clone(), path.clone()).await {
        Ok(Some(fsio::File::TextFile {
            metadata: _,
            original: _,
            content,
            ..
        })) => {
            debug!("Loaded modified file");
            let Some(editor_body) = &*editor_body.lock().unwrap() else {
                debug!("The modified file has no mutable editor body, force reload");
                manager.path.file.force(path.file);
                return;
            };
            if writing.load(SeqCst) == 0 && !editor_body.has_pending_changes() {
                TextEditorManager::update_text_content(&data, content.clone());
                editor_body.set_content(content.to_string());
            }
        }
        Ok(Some(fsio::File::ImageFile { .. })) => {
            manager.path.file.force(path.file);
        }
        Ok(Some(fsio::File::PdfFile { base64, .. })) => {
            debug!("Loaded modified file");
            let Some(editor_body) = &*editor_body.lock().unwrap() else {
                return;
            };
            editor_body.set_content(base64.to_string());
        }
        Ok(None) => {
            debug!("The modified file is gone");
            manager.path.file.update(|file_path| {
                let parent = file_path.parent().unwrap_or_else(|| "/".as_ref());
                Some(Arc::from(parent))
            })
        }
        Ok(Some(fsio::File::Folder { .. })) => {
            debug!("The modified file is a folder, force reload");
            manager.path.file.force(path.file);
        }
        Ok(Some(fsio::File::Error(error))) => {
            warn!("Loading file returned {error}");
        }
        Err(error) => {
            warn!("Failed to load file: {error}")
        }
    };
}

#[autoclone]
fn make_diagnostics_notify_handler(
    editor_body: &Ptr<Mutex<Option<Box<dyn EditorBody>>>>,
    path: &FilePath<Arc<Path>>,
) -> impl Fn(&NotifyResponse) + 'static {
    move |event| {
        autoclone!(editor_body, path);
        let _span = debug_span!("Diagnostics notifier", ?path).entered();
        let EventKind::CargoCheck(diagnostics) = &event.kind else {
            return;
        };
        if let Ok(diagnostics) = serde_wasm_bindgen::to_value(diagnostics)
            && let Some(editor_body) = &*editor_body.lock().unwrap()
        {
            editor_body.cargo_check(diagnostics);
        }
    }
}
