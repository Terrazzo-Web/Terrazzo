use futures::channel::oneshot;
use wasm_bindgen::JsCast as _;
use wasm_bindgen::closure::Closure;

use super::draw::canvas_error;

/// Owns one browser frame request, cancelling it when a session ends.
pub(super) struct AnimationFrame {
    id: i32,
    window: web_sys::Window,
    receiver: oneshot::Receiver<()>,
    _callback: Closure<dyn FnMut(f64)>,
}

impl AnimationFrame {
    pub(super) fn request() -> Result<Self, String> {
        let window = web_sys::window().ok_or("Missing browser window")?;
        let (sender, receiver) = oneshot::channel();
        let mut sender = Some(sender);
        let callback = Closure::new(move |_: f64| {
            if let Some(sender) = sender.take() {
                let _ = sender.send(());
            }
        });
        let id = window
            .request_animation_frame(callback.as_ref().unchecked_ref())
            .map_err(canvas_error)?;
        Ok(Self {
            id,
            window,
            receiver,
            _callback: callback,
        })
    }

    pub(super) async fn ready(&mut self) {
        let _ = (&mut self.receiver).await;
    }
}

impl Drop for AnimationFrame {
    fn drop(&mut self) {
        let _ = self.window.cancel_animation_frame(self.id);
    }
}
