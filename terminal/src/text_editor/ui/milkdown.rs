use std::path::Path;
use std::sync::Arc;

use terrazzo::prelude::Closure;
use terrazzo::prelude::Ptr;
use wasm_bindgen::JsValue;
use wasm_bindgen::prelude::wasm_bindgen;
use wasm_bindgen_futures::spawn_local;
use web_sys::Element;

use super::editor::EditorBody;
use crate::text_editor::file_path::FilePath;
use crate::text_editor::manager::TextEditorManager;

terrazzo_css::import_style!(pub(super) style, "milkdown.scss");

pub struct MilkdownJs {
    inner: MilkdownJsImpl,
    _onchange: Closure<dyn FnMut(JsValue, bool)>,
    _onflush: Closure<dyn FnMut()>,
    _ondirty: Closure<dyn FnMut(bool)>,
    _oncursor: Closure<dyn FnMut(JsValue)>,
    _onopenfile: Closure<dyn FnMut(String) -> bool>,
}

impl Drop for MilkdownJs {
    fn drop(&mut self) {
        self.destroy();
    }
}

impl std::ops::Deref for MilkdownJs {
    type Target = MilkdownJsImpl;

    fn deref(&self) -> &Self::Target {
        &self.inner
    }
}

impl MilkdownJs {
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        wysiwyg_pane: Element,
        source_pane: Element,
        original: JsValue,
        content: JsValue,
        onchange: Closure<dyn FnMut(JsValue, bool)>,
        oncursor: Closure<dyn FnMut(JsValue)>,
        onflush: Closure<dyn FnMut()>,
        ondirty: Closure<dyn FnMut(bool)>,
        onopenfile: Closure<dyn FnMut(String) -> bool>,
        cursor_position: JsValue,
        base_path: String,
        full_path: String,
        show_diff: bool,
        focus_source: bool,
    ) -> Self {
        Self {
            inner: MilkdownJsImpl::new(
                wysiwyg_pane,
                source_pane,
                original,
                content,
                &onchange,
                &oncursor,
                &onflush,
                &ondirty,
                &onopenfile,
                cursor_position,
                base_path,
                full_path,
                show_diff,
                focus_source,
            ),
            _onchange: onchange,
            _oncursor: oncursor,
            _onflush: onflush,
            _ondirty: ondirty,
            _onopenfile: onopenfile,
        }
    }

    pub fn set_content(&self, content: String) {
        self.inner.set_content(content);
    }

    pub fn insert_text(&self, text: String) {
        self.inner.insert_text(text);
    }

    pub fn focus(&self) {
        self.inner.focus();
    }

    pub fn cargo_check(&self, diagnostics: JsValue) {
        self.inner.cargo_check(diagnostics);
    }
}

pub(super) fn make_on_open_file(
    manager: &Ptr<TextEditorManager>,
    path: &FilePath<Arc<Path>>,
) -> Closure<dyn FnMut(String) -> bool> {
    let manager = manager.clone();
    let path = path.clone();
    Closure::new(move |link: String| {
        let Some(relative) = path.resolve_relative_link(Path::new(&link)) else {
            return false;
        };
        let manager = manager.clone();
        // Defer navigation until the click handler returns, since replacing the
        // editor drops this callback along with its Milkdown instance.
        spawn_local(async move {
            manager.flush_editor();
            manager.path.file.set(relative);
        });
        true
    })
}

impl EditorBody for MilkdownJs {
    fn flush(&self) {
        self.inner.flush(true);
    }

    fn has_pending_changes(&self) -> bool {
        self.inner.has_pending_changes()
    }

    fn set_content(&self, content: String) {
        self.set_content(content);
    }

    fn insert_text(&self, text: String) {
        self.insert_text(text);
    }

    fn focus(&self) {
        self.focus();
    }

    fn set_collapse_unchanged(&self, collapse: bool) {
        self.inner.set_collapse_unchanged(collapse);
    }

    fn cargo_check(&self, diagnostics: JsValue) {
        self.cargo_check(diagnostics);
    }
}

#[wasm_bindgen(module = "/src/text_editor/ui/milkdown.js")]
extern "C" {
    #[derive(Clone)]
    pub type MilkdownJsImpl;

    #[wasm_bindgen(constructor)]
    #[allow(clippy::too_many_arguments)]
    fn new(
        wysiwyg_pane: Element,
        source_pane: Element,
        original: JsValue,
        content: JsValue,
        onchange: &Closure<dyn FnMut(JsValue, bool)>,
        oncursor: &Closure<dyn FnMut(JsValue)>,
        onflush: &Closure<dyn FnMut()>,
        ondirty: &Closure<dyn FnMut(bool)>,
        onopenfile: &Closure<dyn FnMut(String) -> bool>,
        cursor_position: JsValue,
        base_path: String,
        full_path: String,
        show_diff: bool,
        focus_source: bool,
    ) -> MilkdownJsImpl;

    #[wasm_bindgen(method)]
    fn flush(this: &MilkdownJsImpl, immediate: bool);

    #[wasm_bindgen(method)]
    pub fn has_pending_changes(this: &MilkdownJsImpl) -> bool;

    #[wasm_bindgen(method)]
    fn destroy(this: &MilkdownJsImpl);

    #[wasm_bindgen(method)]
    pub fn set_content(this: &MilkdownJsImpl, content: String);

    #[wasm_bindgen(method)]
    pub fn insert_text(this: &MilkdownJsImpl, text: String);

    #[wasm_bindgen(method)]
    pub fn focus(this: &MilkdownJsImpl);

    #[wasm_bindgen(method)]
    pub fn set_collapse_unchanged(this: &MilkdownJsImpl, collapse: bool);

    #[wasm_bindgen(method)]
    pub fn cargo_check(this: &MilkdownJsImpl, diagnostics: JsValue);
}
