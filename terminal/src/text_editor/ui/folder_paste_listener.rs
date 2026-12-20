use std::path::Path;
use std::sync::Arc;

use terrazzo::prelude::*;
use wasm_bindgen::JsCast;
use wasm_bindgen::closure::Closure;
use wasm_bindgen_futures::spawn_local;
use web_sys::ClipboardEvent;
use web_sys::Document;

use self::diagnostics::Instrument as _;
use super::drag::upload_file;
use crate::text_editor::file_path::FilePath;
use crate::text_editor::manager::TextEditorManager;

/// Listen in the capture phase so file pastes reach the hovered folder even
/// when keyboard focus is still in an editor elsewhere on the page.
/// Dropping the registration removes the listener when the view is unmounted.
pub(super) struct FolderPasteListener {
    document: Document,
    listener: Closure<dyn Fn(ClipboardEvent)>,
}

impl FolderPasteListener {
    pub fn new(
        manager: Ptr<TextEditorManager>,
        destination_folder: FilePath<Arc<Path>>,
        element: web_sys::Element,
    ) -> Self {
        let document = web_sys::window().unwrap().document().unwrap();
        let listener = Closure::<dyn Fn(ClipboardEvent)>::new(move |event: ClipboardEvent| {
            if !element.is_connected() || !element.matches(":hover").unwrap_or(false) {
                return;
            }
            let Some(files) = event.clipboard_data().and_then(|data| data.files()) else {
                return;
            };
            if files.length() == 0 {
                return;
            }
            // Leave ordinary text paste untouched.
            event.prevent_default();
            event.stop_propagation();
            for i in 0..files.length() {
                if let Some(file) = files.get(i) {
                    spawn_local(
                        upload_file(manager.clone(), destination_folder.clone(), file)
                            .in_current_span(),
                    );
                }
            }
        });
        document
            .add_event_listener_with_callback_and_bool(
                "paste",
                listener.as_ref().unchecked_ref(),
                true,
            )
            .expect("Failed to attach folder paste listener");
        Self { document, listener }
    }
}

impl Drop for FolderPasteListener {
    fn drop(&mut self) {
        let _ = self.document.remove_event_listener_with_callback_and_bool(
            "paste",
            self.listener.as_ref().unchecked_ref(),
            true,
        );
    }
}
