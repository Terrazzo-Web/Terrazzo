use ironrdp::session::image::DecodedImage;
use wasm_bindgen::Clamped;
use wasm_bindgen::JsCast as _;
use web_sys::CanvasRenderingContext2d;
use web_sys::HtmlCanvasElement;
use web_sys::ImageData;

/// The tile canvas and its 2D context, retained for the session's lifetime.
pub(super) struct CanvasRenderer {
    canvas: HtmlCanvasElement,
    context: CanvasRenderingContext2d,
}

impl CanvasRenderer {
    /// Captures the canvas context once, before the first desktop frame.
    pub(super) fn new(canvas: HtmlCanvasElement) -> Result<Self, String> {
        let context = canvas
            .get_context("2d")
            .map_err(canvas_error)?
            .ok_or("Canvas 2D context unavailable")?
            .dyn_into::<CanvasRenderingContext2d>()
            .map_err(canvas_error)?;
        Ok(Self { canvas, context })
    }

    /// Resizes the framebuffer if needed and paints the decoded RGBA desktop.
    pub(super) fn draw(&self, image: &DecodedImage) -> Result<(), String> {
        let width = u32::from(image.width());
        let height = u32::from(image.height());
        if self.canvas.width() != width {
            self.canvas.set_width(width);
        }
        if self.canvas.height() != height {
            self.canvas.set_height(height);
        }
        let data =
            ImageData::new_with_u8_clamped_array_and_sh(Clamped(image.data()), width, height)
                .map_err(canvas_error)?;
        self.context
            .put_image_data(&data, 0.0, 0.0)
            .map_err(canvas_error)
    }
}

/// Converts browser canvas/observer exceptions into session failures.
pub(super) fn canvas_error(error: impl std::fmt::Debug) -> String {
    format!("Canvas error: {error:?}")
}
