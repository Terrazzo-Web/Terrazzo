use std::cell::Cell;

use ironrdp::pdu::geometry::InclusiveRectangle;
use ironrdp::session::image::DecodedImage;
use wasm_bindgen::Clamped;
use wasm_bindgen::JsCast as _;
use web_sys::CanvasRenderingContext2d;
use web_sys::HtmlCanvasElement;
use web_sys::ImageData;
use web_sys::js_sys::Date;

/// The tile canvas and accumulated damage awaiting the next browser frame.
pub(super) struct CanvasRenderer {
    canvas: HtmlCanvasElement,
    context: CanvasRenderingContext2d,
    damage: Vec<InclusiveRectangle>,
    reset: bool,
    paints: Cell<usize>,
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
        Ok(Self {
            canvas,
            context,
            damage: Vec::new(),
            reset: true,
            paints: Cell::new(0),
        })
    }

    /// Accumulates changed rectangles without copying the framebuffer.
    pub(super) fn invalidate(&mut self, region: InclusiveRectangle) {
        // Bound bookkeeping when a hidden browser tab suspends animation frames.
        if self.damage.len() >= 64 {
            let region = self.damage.iter().fold(region, |mut region, other| {
                region.left = region.left.min(other.left);
                region.top = region.top.min(other.top);
                region.right = region.right.max(other.right);
                region.bottom = region.bottom.max(other.bottom);
                region
            });
            self.damage.clear();
            self.damage.push(region);
        } else {
            self.damage.push(region);
        }
    }

    /// Discards old damage after a framebuffer replacement.
    pub(super) fn reset(&mut self) {
        self.damage.clear();
        self.reset = true;
    }

    pub(super) fn needs_paint(&self) -> bool {
        self.reset || !self.damage.is_empty()
    }

    /// Copies and uploads only damaged pixels, using the latest decoded image.
    pub(super) fn draw(&mut self, image: &DecodedImage) -> Result<(), String> {
        let started = Date::now();
        let width = u32::from(image.width());
        let height = u32::from(image.height());
        if self.canvas.width() != width || self.canvas.height() != height {
            self.canvas.set_width(width);
            self.canvas.set_height(height);
            self.reset = true;
        }
        if self.reset {
            self.damage.clear();
            self.damage.push(InclusiveRectangle {
                left: 0,
                top: 0,
                right: image.width() - 1,
                bottom: image.height() - 1,
            });
            self.reset = false;
        }
        for region in self.damage.drain(..) {
            let Some((left, top, width, height, pixels)) = region_pixels(image, &region) else {
                continue;
            };
            let data = ImageData::new_with_u8_clamped_array_and_sh(Clamped(&pixels), width, height)
                .map_err(canvas_error)?;
            self.context
                .put_image_data(&data, f64::from(left), f64::from(top))
                .map_err(canvas_error)?;
        }
        let paint = self.paints.get() + 1;
        self.paints.set(paint);
        let paint_ms = Date::now() - started;
        if paint <= 20 || paint_ms >= 50.0 {
            tracing::info!(paint, width, height, paint_ms, "RDP: canvas painted");
        }
        Ok(())
    }
}

/// Converts browser canvas/observer exceptions into session failures.
pub(super) fn canvas_error(error: impl std::fmt::Debug) -> String {
    format!("Canvas error: {error:?}")
}

/// Clips inclusive protocol coordinates and packs RGBA rows without a full-frame copy.
fn region_pixels(
    image: &DecodedImage,
    region: &InclusiveRectangle,
) -> Option<(u32, u32, u32, u32, Vec<u8>)> {
    let left = u32::from(region.left);
    let top = u32::from(region.top);
    let right = (u32::from(region.right) + 1).min(u32::from(image.width()));
    let bottom = (u32::from(region.bottom) + 1).min(u32::from(image.height()));
    if left >= right || top >= bottom {
        return None;
    }
    let width = right - left;
    let height = bottom - top;
    let stride = usize::from(image.width()) * 4;
    let mut pixels = Vec::with_capacity((width * height * 4) as usize);
    for row in top..bottom {
        let start = row as usize * stride + left as usize * 4;
        pixels.extend_from_slice(&image.data()[start..start + width as usize * 4]);
    }
    Some((left, top, width, height, pixels))
}

#[cfg(test)]
mod tests {
    use super::*;
    use ironrdp::graphics::image_processing::PixelFormat;

    #[test]
    fn damage_coordinates_are_inclusive_and_clipped() {
        let image = DecodedImage::new(PixelFormat::RgbA32, 4, 3);
        let region = InclusiveRectangle {
            left: 2,
            top: 1,
            right: 9,
            bottom: 9,
        };
        let (left, top, width, height, pixels) = region_pixels(&image, &region).unwrap();
        assert_eq!((left, top, width, height), (2, 1, 2, 2));
        assert_eq!(pixels.len(), 16);
        assert!(
            region_pixels(
                &image,
                &InclusiveRectangle {
                    left: 4,
                    top: 0,
                    right: 5,
                    bottom: 1
                }
            )
            .is_none()
        );
    }
}
