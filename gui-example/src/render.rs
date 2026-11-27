//! The SVG render path: content creation (the xorshift64* RNG and the
//! random square), the per-frame re-raster decision, the texture upload,
//! the UV-mapped image display, and the cursor-anchored zoom and
//! double-click reset.

use eframe::egui;

use crate::App;
use crate::model::{screen_to_svg, PALETTE, Square, SQ_SIDE_MAX, SQ_SIDE_MIN, Tool};
use crate::svg::build_screen_svg;
use crate::view::{
    clamp_view, clampf, fit_view_aspect, needs_refit, RASTER_OVERSAMPLE, reset_view, view_inside,
    view_past_zoom_in_headroom, view_width_limits,
};

impl App {
    /// xorshift64*: next uniform float in `0.0 ..= 1.0`.
    pub(crate) fn next_float(&mut self) -> f32 {
        let mut x = self.rng;
        x ^= x >> 12;
        x ^= x << 25;
        x ^= x >> 27;
        self.rng = x;
        let n = (x.wrapping_mul(0x2545_F491_4F6C_DD1D) >> 40) as u32;
        (n as f32) / (u32::MAX as f32)
    }

    /// The color of the next square to be added: the fixed `PALETTE`
    /// cycled by id — shared by `add_square_at` and the Add tool's
    /// placement preview (`update_add`), so the preview shows the exact
    /// color the click will place.
    pub(crate) fn next_square_color(&self) -> egui::Color32 {
        PALETTE[(self.next_id as usize) % PALETTE.len()]
    }

    /// A fresh random side (`SQ_SIDE_MIN`–`SQ_SIDE_MAX`, SVG units) from
    /// the app RNG. `App::new` rolls the first one and `add_square_at`
    /// rolls the next after placing: the pre-rolled side is exactly what
    /// the placement preview shows, so the preview and the placed square
    /// match in size (the same idiom as `next_square_color`).
    pub(crate) fn roll_square_side(&mut self) -> f32 {
        SQ_SIDE_MIN + (SQ_SIDE_MAX - SQ_SIDE_MIN) * self.next_float()
    }

    /// Add a new square centered at `center` (SVG units) with the
    /// pre-rolled side `next_square_side` — the exact size the Add
    /// tool's placement preview showed (the preview and the placed square
    /// match) — and the next `PALETTE` color (see
    /// `next_square_color`); a fresh side is rolled for the next
    /// placement (see `roll_square_side`). Marks the SVG content dirty
    /// so the texture is re-rasterized on the next frame (the square
    /// appears as a new `<rect>` inside the image — no egui widget is
    /// involved).
    pub(crate) fn add_square_at(&mut self, center: egui::Pos2) {
        let side = self.next_square_side;
        self.next_square_side = self.roll_square_side();
        self.squares.push(Square {
            id: self.next_id,
            center,
            // New squares start as true squares (equal width and height);
            // an edge/corner drag (Select tool) can stretch them into a
            // rectangle.
            size: egui::vec2(side, side),
            color: self.next_square_color(),
        });
        self.next_id += 1;
        self.content_dirty = true;
    }

    /// Show the dynamically generated SVG image, below the top button row
    /// (Save / Load / Add / Select / Delete / Close):
    ///
    /// - **left-drag** on a square's *center* moves that square; on its
    ///   *outline band* resizes it (a square is a `<rect>` inside the SVG —
    ///   nothing is drawn with the egui painter). Hovering the center
    ///   highlights the square's fill, hovering the outline band highlights
    ///   its outline — both inside the SVG — so the user sees what a left
    ///   press will do
    /// - **right-drag** over the image pans the whole image (the viewBox),
    ///   limited to the placeable region — the `MAX_VIEW`×`MAX_VIEW` square
    ///   centered on the canvas (`[WORLD_MIN, WORLD_MAX]²`); zoomed out to
    ///   `MAX_VIEW` the whole region is visible and panning is a no-op
    /// - **scroll wheel** over the image zooms (cursor-anchored; the zoom
    ///   limits are applied per image aspect — `view_width_limits` — so
    ///   width *and* height stay inside `MIN_VIEW`..=`MAX_VIEW` SVG
    ///   units, view kept inside the placeable region)
    /// - **double-click** resets the view to the whole 160×160 canvas at
    ///   the image's aspect (`reset_view`; exactly `0 0 160 160` for a
    ///   square image)
    ///
    /// Rendering: the texture always covers exactly the current view and
    /// is rasterized at 2× the image size (a 2× supersample, one ~1.5 ms
    /// resvg pass in release; ~46 ms in the unoptimized dev profile — run
    /// `cargo run --release` for smooth drags) in every state — at rest
    /// and while a square is being
    /// dragged/resized or the image is panned — so the image looks exactly
    /// the same while dragging as at rest. The texture is rebuilt when the
    /// view *leaves* the rendered region (a zoom-out, or a pan past its
    /// edge), a square is added/moved/resized, or the hover highlight
    /// changed (`content_dirty`), or the window size changes. Zooming
    /// *in* or panning within the rendered region does not re-raster,
    /// either: the UV sub-rect below crops the existing texture to the
    /// view — still sharp while that crop is a downsample (a zoom-in of at
    /// most `RASTER_OVERSAMPLE`×, the raster's headroom). Past that
    /// headroom the display would upsample the texture and the image turns
    /// blurry (the classic zoom-out → zoom-in blur: the zoom-out
    /// re-rasterized at the large region, and zooming back in then
    /// upsamples it), so a view more than 2× inside the rendered region
    /// triggers one re-raster at its own size, restoring the full 2×
    /// supersample (`view_past_zoom_in_headroom`).
    pub(crate) fn show_svg(&mut self, ui: &mut egui::Ui, img: egui::Rect) {
        // The top button row (Save / Load / Add / Select / Delete / Close) spans y 10–38, so
        // the image starts 10 px below it (y 48) and never overlaps the
        // buttons. The image is rectangular and follows the window's
        // shape (`image_rect`): at the default 428×464 window it is
        // 408×408 and ends at y 456, 8 px above the bottom border, all
        // four corners inside the rounded window. The rect is computed once
        // in `update` (the same one the window-drag / resize-band hit tests
        // use) and passed in, so rendering and hit-testing share one source
        // of truth.
        let aspect = img.height() / img.width(); // invariant: = view_h / view_w

        // Aspect invariant (uniform scale, no distortion): the view keeps
        // the image area's aspect ratio. Re-fit when the window's size or
        // shape changed (or a loaded view has a foreign aspect); any resize
        // keeps the zoom level — SVG units per pixel — constant (the view
        // scales with the image size, `self.img_size` being the previous
        // frame's size). The 0.5 px size and 0.1 % aspect tolerances keep
        // this a no-op on ordinary frames.
        if needs_refit(self.view, aspect, self.img_size, img.size()) {
            self.view = fit_view_aspect(self.view, aspect, self.img_size, img.size());
        }
        self.img_size = img.size();

        ui.add_space(48.0_f32);
        // The texture covers exactly the current view and is always
        // rasterized at 2× the image size (both dimensions) (a 2×
        // supersample, one ~1.5 ms pass in release) — the same in every
        // state, so the image looks identical while dragging or panning
        // as at rest (a 1× raster during motion made the thin grid lines
        // render ~2× fainter and shimmer).
        let raster = egui::vec2(
            img.width() * RASTER_OVERSAMPLE,
            img.height() * RASTER_OVERSAMPLE,
        );
        let region = self.view;

        // Re-rasterize when the view *left* the rendered region (a
        // zoom-out, or a pan past its edge), when it zoomed *in* past the
        // raster's 2× headroom (displaying the region's 2× raster cropped
        // to the view would upsample it — the zoom-out → zoom-in blur),
        // when the SVG content changed (a square added/moved, the hover
        // hint changed — `content_dirty`), when the raster size changed
        // (window resize), or on the first frame / after an error.
        let needs_render = self.svg_texture.is_none()
            || !view_inside(self.view, self.rendered)
            || view_past_zoom_in_headroom(self.view, self.rendered)
            || (self.tex_size.x - raster.x).abs() > 0.5_f32
            || (self.tex_size.y - raster.y).abs() > 0.5_f32
            || self.content_dirty;
        if needs_render {
            // Free the old GPU texture before uploading the new one.
            self.svg_texture = None;
            let svg = build_screen_svg(&self.squares, region, raster, self.hint, self.preview); // grid + hover hint + add preview, no metadata
            let size_hint = egui::SizeHint::Size(raster.x as u32, raster.y as u32);
            match egui_extras::image::load_svg_bytes_with_size(svg.as_bytes(), Some(size_hint)) {
                Ok(image) => {
                    let handle = ui
                        .ctx()
                        .load_texture("squares", image, egui::TextureOptions::LINEAR);
                    self.rendered = region;
                    self.tex_size = raster;
                    self.svg_texture = Some(handle);
                    self.content_dirty = false;
                    self.svg_error = None;
                }
                Err(err) => {
                    self.svg_error = Some(err);
                }
            }
        }

        ui.with_layout(egui::Layout::top_down(egui::Align::Center), |ui| {
            match self.svg_texture.as_ref() {
                Some(texture) => {
                    // The visible view is a sub-rect of the rendered region.
                    // egui UV (0,0) = top-left, (1,1) = bottom-right, and both
                    // egui and SVG grow downward, so the mapping is direct.
                    let u0 = (self.view.min.x - self.rendered.min.x) / self.rendered.width();
                    let v0 = (self.view.min.y - self.rendered.min.y) / self.rendered.height();
                    let u1 = (self.view.max.x - self.rendered.min.x) / self.rendered.width();
                    let v1 = (self.view.max.y - self.rendered.min.y) / self.rendered.height();
                    let uv_rect = egui::Rect::from_min_max(egui::pos2(u0, v0), egui::pos2(u1, v1));

                    // Show the texture at the image size (rectangular,
                    // following the window's shape — see `image_rect`),
                    // cropped to the current view.
                    let img_response = ui.add(
                        egui::Image::new(texture)
                            .fit_to_exact_size(img.size())
                            .uv(uv_rect),
                    );
                    let img_rect = img_response.rect;

                    // Claim the image area with a click-and-drag interaction
                    // *before* the buttons (so they win over it). Window-drag
                    // is claim-free (raw pointer), so this registration
                    // position does not arbitrate it — over the image the
                    // `window_action_at` hit test loses the window move —
                    // but the claim provides hover, zoom, and double-click;
                    // moving squares (left-drag) and panning (right-drag)
                    // are driven from raw pointer state below.
                    let canvas = ui.interact(
                        img_rect,
                        egui::Id::new("svg_image_area"),
                        egui::Sense::click_and_drag(),
                    );

                    // Pan the whole image: right-drag (see `update_pan`).
                    self.update_pan(ui, img_rect);

                    // Zoom: scrolling over the image scales the view about the
                    // cursor (triggers one re-raster, since the zoom changed).
                    // Gated on `contains_pointer` (a geometric hit test), not
                    // `hovered` — see `round_button`: after a native window
                    // move/resize the primary button is stuck "held", so
                    // `hovered` goes dead and would silently disable
                    // wheel-zoom until the next real click.
                    if canvas.contains_pointer() {
                        let scroll = ui.input(|i| i.raw_scroll_delta);
                        if scroll.y != 0.0_f32 {
                            // Wheel up (scroll.y > 0) zooms in (smaller view).
                            let zoom = (-0.001_f32 * scroll.y).exp();
                            // Anchor on the raw pointer position, which is
                            // available even while the primary button is stuck
                            // "held" (`canvas.hover_pos()` needs `hovered()`).
                            let anchor = ui
                                .input(|i| i.pointer.interact_pos())
                                .unwrap_or(img_rect.center());
                            // The SVG point under the cursor must stay under it:
                            let anchor_view = screen_to_svg(self.view, img_rect, anchor);
                            // The zoom limits are per image aspect, so that
                            // *both* view dimensions stay inside
                            // MIN_VIEW..=MAX_VIEW (see `view_width_limits`):
                            let (min_w, max_w) = view_width_limits(aspect);
                            let new_w = clampf(self.view.width() * zoom, min_w, max_w);
                            let new_h = new_w * aspect;
                            self.view = egui::Rect::from_min_size(
                                egui::pos2(
                                    anchor_view.x - (anchor.x - img_rect.min.x) * (new_w / img_rect.width()),
                                    anchor_view.y - (anchor.y - img_rect.min.y) * (new_h / img_rect.height()),
                                ),
                                egui::vec2(new_w, new_h),
                            );
                            // Zooming about the cursor may push the view
                            // outside the placeable region (e.g. zooming out
                            // near a corner); keep it inside
                            // [WORLD_MIN, WORLD_MAX]² (see `clamp_view`).
                            self.view = clamp_view(self.view);
                        }
                    }

                    // Reset: double-click shows the whole canvas at the
                    // image's aspect (see `reset_view`) — Select tool only:
                    // in the Add tool a double-click would place two
                    // squares, so it must not also reset the view (and in
                    // the Delete tool the first click already removed the
                    // square under the cursor).
                    if self.tool == Tool::Select && canvas.double_clicked() {
                        self.view = reset_view(aspect);
                    }

                    // Squares (left mouse): the Select tool moves them
                    // (center) or resizes them (outline band) and
                    // highlights them on hover (see `update_square_drag`);
                    // the Add tool places a new square at the cursor
                    // position (see `update_add`); the Delete tool removes
                    // the highlighted (frontmost) square under the cursor
                    // (see `update_delete`).
                    self.update_square_drag(ui, img_rect);
                    self.update_add(ui, img_rect);
                    self.update_delete(ui, img_rect);
                }
                None => {
                    ui.colored_label(
                        egui::Color32::RED,
                        format!("SVG error: {}", self.svg_error.clone().unwrap_or_default()),
                    );
                }
            }
        });
    }
}

#[cfg(test)]
#[path = "../tests/unit/render_tests.rs"]
mod tests;
