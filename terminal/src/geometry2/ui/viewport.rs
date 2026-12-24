use std::rc::Rc;

use terrazzo::prelude::Closure;
use wasm_bindgen::JsCast as _;
use web_sys::Element;
use web_sys::ResizeObserver;

use super::super::figure::CanvasBounds;
use super::canvas_state::CanvasState;

/// Own the observer and callback for exactly as long as the canvas is mounted.
pub(super) struct Viewport {
    observer: ResizeObserver,
    _callback: Closure<dyn FnMut()>,
}

impl Viewport {
    pub(super) fn watch(canvas: &Element, state: Rc<CanvasState>) -> Option<Self> {
        let element = canvas.clone();
        let measure = move || {
            let rect = element.get_bounding_client_rect();
            state.set_bounds(CanvasBounds {
                width: rect.width(),
                height: rect.height(),
            });
        };
        measure();
        let callback = Closure::<dyn FnMut()>::new(measure);
        let observer = ResizeObserver::new(callback.as_ref().unchecked_ref()).ok()?;
        observer.observe(canvas);
        Some(Self {
            observer,
            _callback: callback,
        })
    }
}

impl Drop for Viewport {
    fn drop(&mut self) {
        self.observer.disconnect();
    }
}
