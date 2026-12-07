use terrazzo::prelude::Closure;
use wasm_bindgen::JsValue;
use wasm_bindgen::prelude::wasm_bindgen;
use web_sys::Element;

use super::editor::EditorBody;

pub struct CodeMirrorJs {
    inner: CodeMirrorJsImpl,
    _onchange: Closure<dyn FnMut(JsValue, bool)>,
    _onflush: Closure<dyn FnMut()>,
    _ondirty: Closure<dyn FnMut(bool)>,
    _oncursor: Closure<dyn FnMut(JsValue)>,
}

impl Drop for CodeMirrorJs {
    fn drop(&mut self) {
        self.destroy();
    }
}

impl std::ops::Deref for CodeMirrorJs {
    type Target = CodeMirrorJsImpl;

    fn deref(&self) -> &Self::Target {
        &self.inner
    }
}

impl CodeMirrorJs {
    pub fn new(
        element: Element,
        original: JsValue,
        content: JsValue,
        onchange: Closure<dyn FnMut(JsValue, bool)>,
        oncursor: Closure<dyn FnMut(JsValue)>,
        onflush: Closure<dyn FnMut()>,
        ondirty: Closure<dyn FnMut(bool)>,
        cursor_position: JsValue,
        base_path: String,
        full_path: String,
        show_diff: bool,
        read_only: bool,
        focus_on_mount: bool,
    ) -> Self {
        Self {
            inner: CodeMirrorJsImpl::new(
                element,
                original,
                content,
                &onchange,
                &oncursor,
                &onflush,
                &ondirty,
                cursor_position,
                base_path,
                full_path,
                show_diff,
                read_only,
                focus_on_mount,
            ),
            _onchange: onchange,
            _oncursor: oncursor,
            _onflush: onflush,
            _ondirty: ondirty,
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

impl EditorBody for CodeMirrorJs {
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

#[wasm_bindgen(module = "/src/text_editor/ui/code_mirror.js")]
extern "C" {
    #[derive(Clone)]
    pub type CodeMirrorJsImpl;

    #[wasm_bindgen(constructor)]
    fn new(
        element: Element,
        original: JsValue,
        content: JsValue,
        onchange: &Closure<dyn FnMut(JsValue, bool)>,
        oncursor: &Closure<dyn FnMut(JsValue)>,
        onflush: &Closure<dyn FnMut()>,
        ondirty: &Closure<dyn FnMut(bool)>,
        cursor_position: JsValue,
        base_path: String,
        full_path: String,
        show_diff: bool,
        read_only: bool,
        focus_on_mount: bool,
    ) -> CodeMirrorJsImpl;

    #[wasm_bindgen(method)]
    fn flush(this: &CodeMirrorJsImpl, immediate: bool);

    #[wasm_bindgen(method)]
    pub fn has_pending_changes(this: &CodeMirrorJsImpl) -> bool;

    #[wasm_bindgen(method)]
    fn destroy(this: &CodeMirrorJsImpl);

    #[wasm_bindgen(method)]
    pub fn set_content(this: &CodeMirrorJsImpl, content: String);

    #[wasm_bindgen(method)]
    pub fn insert_text(this: &CodeMirrorJsImpl, text: String);

    #[wasm_bindgen(method)]
    pub fn focus(this: &CodeMirrorJsImpl);

    #[wasm_bindgen(method)]
    pub fn set_collapse_unchanged(this: &CodeMirrorJsImpl, collapse: bool);

    #[wasm_bindgen(method)]
    pub fn cargo_check(this: &CodeMirrorJsImpl, diagnostics: JsValue);
}
