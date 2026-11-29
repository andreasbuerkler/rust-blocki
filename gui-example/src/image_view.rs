//! The SVG image domain: the `ImageView` class — the document (the
//! squares, the lines between them, the view, the next-Add roll, the
//! RNG), the render state (the resvg texture and the rebuild
//! bookkeeping), the live pointer interaction (right-drag pan, wheel
//! zoom, double-click reset, the Select / Add / Delete / Line
//! left-click handling).
//!
//! The active tool is *not* owned here: the `Buttons` class owns it and
//! the app shell passes it to the interaction methods each frame. The
//! phantom-hold flag is owned by the `Window` class (set by
//! `Window::move_or_resize`); `ImageView::update_add` threads it through
//! as `&mut bool` where its ghost gate `primary_really_held` needs it.
//!
//! Also the image-geometry helper `image_rect`, the per-frame pointer
//! snapshot `PointerFrame` (shared with the window domain), the Add-tool
//! ghost gate `primary_really_held`, and the wheel-zoom speed
//! `ZOOM_SPEED`.

use eframe::egui;

use crate::layout::{BOTTOM_MARGIN, IMAGE_TOP, MARGIN};
use crate::model::{
    anchor_and_dir, frontmost_hit, point_segment_distance, resize_square, screen_to_svg,
    svg_to_screen, DragState, IMG_SIZE, Line, LINE_HIT_PX, PALETTE, Rectangle, RectangleHint,
    SQ_SIDE_MAX, SQ_SIDE_MIN, Tool,
};
use crate::svg::{build_screen_svg, ScreenAids};
use crate::view::{
    clamp_view, clampf, fit_view_aspect, needs_refit, RASTER_OVERSAMPLE, reset_view, view_inside,
    view_past_zoom_in_headroom, view_width_limits,
};
use crate::window::resize_dir_at;

/// Wheel-zoom speed (per scroll pixel): the view is scaled by
/// `(-ZOOM_SPEED * scroll.y).exp()` (the zoom block in `show_svg`).
const ZOOM_SPEED: f32 = 0.001_f32;

/// The document being edited: the squares, the lines between them, the
/// current view, and the roll for the next **Add** (its id and
/// pre-rolled side), plus the RNG state behind the random sides.
///
/// `squares`, `lines` and `view` are `pub(crate)` because the `FileIo`
/// class (the file I/O domain) reads them for the save
/// (`ImageView::save_inputs`) and writes them for the load
/// (`ImageView::apply_load`).
pub(crate) struct Document {
    /// Squares drawn inside the SVG (SVG units, image space `0..160`).
    /// Empty at startup — the image starts with just the background.
    pub(crate) squares: Vec<Rectangle>,
    /// Lines between the squares (each a [`Line`] whose endpoints are
    /// the **ids** of the two rectangles it connects — resolved to their
    /// centers at render time, so moving a rectangle later moves its
    /// lines). Empty at startup.
    pub(crate) lines: Vec<Line>,
    /// Id for the next square to add.
    next_id: u32,
    /// Id for the next line to add.
    next_line_id: u32,
    /// Side (SVG units) the next **Add** click will place: pre-rolled
    /// from the `SQ_SIDE_MIN`–`SQ_SIDE_MAX` range (see
    /// `roll_square_side`) so the placement preview shows the exact size
    /// the click will place; `add_square_at` consumes it and rolls a
    /// fresh one (the same idiom as `next_square_color`).
    next_square_side: f32,
    /// Current visible viewBox of the SVG: top-left `min` + size, in SVG
    /// units. The view always keeps the image area's aspect ratio
    /// (uniform scale, no distortion — see `fit_view_aspect`); a window
    /// resize keeps the zoom level (SVG units per pixel) constant — the
    /// view scales with the image size instead.
    /// Right-dragging over the image pans it, the scroll wheel zooms it,
    /// and a double-click resets it to the view showing the whole 160×160
    /// canvas at the image's aspect (`reset_view`; exactly `0 0 160 160`
    /// for a square image).
    pub(crate) view: egui::Rect,
    /// xorshift64* RNG state (no extra dependency): the random side of
    /// the squares added (pre-rolled into `next_square_side`; the
    /// position is the cursor position and the color is the next of a
    /// fixed palette cycle — see `add_square_at`).
    rng: u64,
}

impl Document {
    /// An empty document with the RNG seeded: the first Add click's side
    /// is already rolled (`next_square_side`) so the placement preview
    /// can show the exact size the click will place before it happens.
    pub(crate) fn new(seed: u64) -> Self {
        let mut doc = Self {
            squares: Vec::new(),
            lines: Vec::new(),
            next_id: 1,
            next_line_id: 1,
            next_square_side: 0.0,
            view: egui::Rect::from_min_size(egui::pos2(0.0, 0.0), egui::vec2(IMG_SIZE, IMG_SIZE)),
            rng: seed,
        };
        doc.next_square_side = doc.roll_square_side();
        doc
    }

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
    /// the document RNG. `Document::new` rolls the first one and
    /// `add_square_at` rolls the next after placing: the pre-rolled side
    /// is exactly what the placement preview shows, so the preview and
    /// the placed square match in size (the same idiom as
    /// `next_square_color`).
    pub(crate) fn roll_square_side(&mut self) -> f32 {
        SQ_SIDE_MIN + (SQ_SIDE_MAX - SQ_SIDE_MIN) * self.next_float()
    }

    /// Add a new square centered at `center` (SVG units) with the
    /// pre-rolled side `next_square_side` — the exact size the Add
    /// tool's placement preview showed (the preview and the placed square
    /// match) — and the next `PALETTE` color (see
    /// `next_square_color`); a fresh side is rolled for the next
    /// placement (see `roll_square_side`). The caller marks the SVG
    /// content dirty (`ImageView` owns the render bookkeeping) so the
    /// texture is re-rasterized on the next frame (the square appears as
    /// a new `<rect>` inside the image — no egui widget is involved).
    pub(crate) fn add_square_at(&mut self, center: egui::Pos2) {
        let side = self.next_square_side;
        self.next_square_side = self.roll_square_side();
        self.squares.push(Rectangle {
            id: self.next_id,
            center,
            // New squares start as true squares (equal width and height);
            // an edge/corner drag (Select tool) can stretch them into a
            // rectangle.
            size: egui::vec2(side, side),
            color: self.next_square_color(),
        });
        self.next_id += 1;
    }

    /// Connect the two rectangles `from` and `to` (their **ids**) with a
    /// new line: its endpoints are the two rectangles' centers, resolved
    /// at render time — moving a rectangle later moves its lines.
    /// Returns `false`, leaving the document unchanged, when the
    /// unordered pair is already connected (a line has no direction —
    /// [`Line::same_pair`]) or `from == to` (a self-loop is
    /// meaningless).
    pub(crate) fn add_line(&mut self, from: u32, to: u32) -> bool {
        if from == to || self.lines.iter().any(|l| l.same_pair(Line { id: 0, from, to })) {
            return false;
        }
        self.lines.push(Line {
            id: self.next_line_id,
            from,
            to,
        });
        self.next_line_id += 1;
        true
    }

    /// Remove the line `id`: `true` when a line with that id existed.
    pub(crate) fn remove_line(&mut self, id: u32) -> bool {
        let before = self.lines.len();
        self.lines.retain(|l| l.id != id);
        self.lines.len() != before
    }

    /// Remove every line attached to the rectangle `id` — a deleted
    /// rectangle must not leave its lines behind (their endpoints are
    /// resolved at render time, so they would silently stop drawing).
    pub(crate) fn remove_lines_for_rect(&mut self, id: u32) {
        self.lines.retain(|l| l.from != id && l.to != id);
    }

    /// The center (SVG units) of the rectangle `id`, `None` when it does
    /// not exist — the Delete tool maps it to a screen point
    /// (`svg_to_screen`) for its line-removal hit test.
    pub(crate) fn square_center(&self, id: u32) -> Option<egui::Pos2> {
        self.squares.iter().find(|s| s.id == id).map(|s| s.center)
    }
}

// Texture raster strategy. Raster pass cost (resvg, measured 2026-11-21
// on this machine, 0–25 squares): dev profile 340² ≈ 21 ms, 680² ≈ 46 ms;
// release profile 340² ≈ 0.4 ms, 680² ≈ 1.5 ms. Run the app with
// `cargo run --release` — the unoptimized dev-profile resvg caps drags at
// ~20 fps, while release stays at 60+ fps even with a re-raster per frame.
//
// The texture always covers exactly the current view (no pan margin) and
// is rasterized at 2× the image side (896×816 px at the default window — a
// 2× supersample, one ~1.5 ms pass in release) in every state: at rest,
// while a square is being dragged, and while the image is panned.
// Rasterizing at a different scale during motion made the thin grid lines
// render ~2× fainter (0.35 units = 1.49 texture px at 2× vs 0.74 px at
// 1×), so the image visibly changed while dragging — a constant 2× keeps
// it identical in all states. The old 3×-margin 2040 px texture cost
// 200 ms per re-raster in the dev profile: the square drag ran at ~5 fps
// and kept dropping.

/// The render state: the rasterized SVG texture and the bookkeeping
/// that decides when it must be rebuilt.
struct RenderState {
    /// Region of the SVG (top-left + size) that the current texture covers
    /// — always exactly the view at the moment of the last rasterization.
    rendered: egui::Rect,
    /// Raster pixel size of the current texture (width, height): always
    /// 2× the image size (same appearance at rest and while
    /// dragging/panning); (0, 0) until the first successful render.
    tex_size: egui::Vec2,
    /// Image-area size (px) of the previous frame (`image_rect`): the
    /// caller of `fit_view_aspect` compares it with the current size so a
    /// window resize keeps the zoom level (SVG units per pixel)
    /// constant; `(0, 0)` before the first frame.
    img_size: egui::Vec2,
    /// Rasterized SVG (a window into the artwork around `rendered`). Owned so
    /// the GPU texture outlives the frame; rebuilt when the view leaves
    /// `rendered`, when it zooms in past the raster's 2× headroom (the
    /// texture would otherwise be displayed upscaled — blurry), a square is
    /// added/moved/resized, or the hover highlight changed
    /// (`content_dirty`), or the window size changes.
    svg_texture: Option<egui::TextureHandle>,
    /// Last SVG render error (if any).
    svg_error: Option<String>,
    /// `true` after a square was added, moved, or resized, or the hover
    /// highlight or the Add-tool placement preview changed: the SVG
    /// content changed, so the texture must be re-rasterized on the next
    /// frame.
    content_dirty: bool,
}

/// The interaction state: the live pointer state — an in-flight pan or
/// square drag, the hover hint, the Add-tool placement preview, the
/// Delete tool's hovered-line hint, and the Line tool's pending
/// endpoint + dashed preview.
/// (The active tool belongs to the `Buttons` class and the phantom-hold
/// flag to the `Window` class.)
struct InteractionState {
    /// Right-drag panning of the whole image in progress. Kept while the
    /// button is held (even if the pointer leaves the image), like egui's
    /// drag capture; cleared when the button is released.
    panning: bool,
    /// Left-drag interaction with a square in progress: [`DragState::Move`]
    /// — the square is being moved (grabbed at its center);
    /// [`DragState::Resize`] — it is being resized (grabbed at its edges —
    /// a corner grabs both of its edges — with the fixed anchor and
    /// per-axis direction). Driven from raw
    /// primary-pointer state (like `panning` for the right button); held
    /// while the button is held, cleared on release.
    drag_state: Option<DragState>,
    /// Hover highlight (screen aid): the frontmost square under the
    /// pointer with the edges the pointer is near — or the square being
    /// dragged with its edges — `None` when the pointer is not over a
    /// square. Passed to [`crate::svg::build_screen_svg`], which changes the hovered square's
    /// fill (center) or the edge(s) the pointer is near (a corner →
    /// both of its edges) *inside the SVG*: nothing
    /// is drawn with egui, and the saved file (the `file_io` module's
    /// `build_save_svg`) never carries a hint.
    hint: Option<RectangleHint>,
    /// Delete tool (screen aid): the id of the placed line the cursor
    /// is over (in empty image space — no square under the pointer),
    /// restyled by [`crate::svg::build_screen_svg`] with a thicker,
    /// darker stroke (`STROKE_EDGE_HOVER` @ `LINE_HOVER_WIDTH` — the
    /// same restyle a square's edge hover gets), so the user sees which
    /// line a left press would remove. Owned by `update_delete`: set on
    /// its active path (every frame, while the pointer is inside the
    /// image), cleared in its own early return when the tool switches
    /// away (the same invariant as the Add tool's ghost and the Line
    /// tool's aids — `clear_non_select_state` must not touch it,
    /// because that cleanup also runs every frame while the Delete
    /// tool is active), and in `apply_load` (the ids changed). Never
    /// saved (the `file_io` module's `build_save_svg` takes no line
    /// hint).
    line_hint: Option<u32>,
    /// Placement preview (screen aid): the ghost of the square a click
    /// with the **Add** tool would place — centered on the cursor, side
    /// `next_square_side` (the exact size the click will place —
    /// pre-rolled, consumed and re-rolled by `add_square_at`), the exact
    /// next palette color (`next_square_color`, shared with
    /// `add_square_at`); `None`
    /// when the Add tool is inactive, the pointer is off the image, or
    /// the button is really held (the commit frame and real holds — the
    /// phantom hold left by the eaten release of a native move/resize is
    /// not one; see the `Window`'s `grab_release_lost` flag).
    /// Passed to [`crate::svg::build_screen_svg`], which draws it
    /// *inside the SVG* as a 50%-opacity (`PREVIEW_OPACITY`) dashed
    /// `<rect>` after the squares (on top): nothing is drawn with egui,
    /// and the saved file (the `file_io` module's `build_save_svg`) never
    /// carries a preview.
    preview: Option<Rectangle>,
    /// Line tool (screen aid): the pending first endpoint — the id of
    /// the rectangle the first click selected (`None` while no line is
    /// being started). Drawn with the center-hover fill by
    /// [`crate::svg::build_screen_svg`] (the same highlight a Select-tool
    /// center hover gets), so the user sees which rectangle the line
    /// would start from.
    line_pending: Option<u32>,
    /// Line tool (screen aid): the dashed preview — the `(pending,
    /// hovered)` rectangle ids of the line the next click would commit,
    /// or `None` (no pending endpoint, or the pointer is not over a
    /// *different* rectangle). Drawn *inside the SVG* as a dashed
    /// `<line>` between the two rectangles' centers, on top of
    /// everything (see `build_screen_svg`); never saved (the `file_io`
    /// module's `build_save_svg` takes no pending endpoint or preview
    /// line).
    line_preview: Option<(u32, u32)>,
}

/// The SVG image: the document being edited (`doc`), its rasterized
/// texture and rebuild bookkeeping (`render`), and the live pointer
/// state (`interaction`).
///
/// The active tool is owned by the `Buttons` class (passed in per
/// frame); the phantom-hold flag is owned by the `Window` class
/// (threaded through `update_add` as `&mut bool`).
pub struct ImageView {
    /// The document being edited: squares, lines, view, the next-Add
    /// roll, RNG.
    doc: Document,
    /// The rasterized SVG texture and when it must be rebuilt.
    render: RenderState,
    /// The live pointer state (pan, drag, hint, preview).
    interaction: InteractionState,
}

impl ImageView {
    /// Construct the image view from a fixed RNG seed: the app shell
    /// seeds from the system time (so "Add" differs between runs); the
    /// unit tests use a constant. The document starts empty with the
    /// first Add click's side already rolled (`Document::new`), so the
    /// placement preview can show it before the first click.
    pub fn from_seed(seed: u64) -> Self {
        Self {
            doc: Document::new(seed),
            render: RenderState {
                rendered: egui::Rect::NOTHING,
                tex_size: egui::vec2(0.0_f32, 0.0_f32),
                img_size: egui::vec2(0.0_f32, 0.0_f32),
                svg_texture: None,
                svg_error: None,
                content_dirty: false,
            },
            interaction: InteractionState {
                panning: false,
                drag_state: None,
                hint: None,
                line_hint: None,
                preview: None,
                line_pending: None,
                line_preview: None,
            },
        }
    }

    /// Show the dynamically generated SVG image, below the two top button
    /// rows (row 1, top right: Minimize / Fullscreen / Close; row 2:
    /// Save / Load / Add / Line / Select / Delete):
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
    ///
    /// `tool` is the active tool (owned by the `Buttons` class) — the
    /// tool-driven square handling below reads it; `release_lost` is the
    /// `Window`'s phantom-hold flag, threaded through to `update_add`
    /// (which reads and clears it via the `primary_really_held` gate).
    pub fn show_svg(
        &mut self,
        ui: &mut egui::Ui,
        img: egui::Rect,
        tool: Tool,
        release_lost: &mut bool,
    ) {
        // The two top button rows (row 1, top right: Minimize / Fullscreen /
        // Close; row 2: Save / Load / Add / Line / Select / Delete) span
        // y 10–76, so
        // the image starts 10 px below them (y 86) and never overlaps the
        // buttons. The image is rectangular and follows the window's
        // shape (`image_rect`): at the default 508×464 window it is
        // 488×370 and ends at y 456, 8 px above the bottom border, all
        // four corners inside the rounded window. The rect is computed once
        // in `App::update` (the same one the window-drag / resize-band hit
        // tests use) and passed in, so rendering and hit-testing share one
        // source of truth.
        let aspect = self.fit_view(img);

        // Skip the button rows' space: the image starts `IMAGE_TOP` (y 86)
        // below the top of the panel — the two rows (y 10–76) plus the
        // 10 px gap (the same geometry `image_rect` places the rect at).
        ui.add_space(IMAGE_TOP);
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
        self.reraster_if_needed(ui, raster);

        // The handle is cloned out before the layout closure so the
        // closure body can take `&mut self` without overlapping the
        // borrow of `self.render.svg_texture` (the handle is cheap to clone —
        // epaint's refcounted texture).
        let texture = self.render.svg_texture.clone();
        ui.with_layout(egui::Layout::top_down(egui::Align::Center), |ui| {
            match texture {
                Some(texture) => self.show_texture(ui, texture, img, aspect, tool, release_lost),
                None => {
                    ui.colored_label(
                        egui::Color32::RED,
                        format!("SVG error: {}", self.render.svg_error.clone().unwrap_or_default()),
                    );
                }
            }
        });
    }

    /// Enforce the aspect invariant (uniform scale, no distortion): the
    /// view keeps the image area's aspect ratio. Re-fit when the window's
    /// size or shape changed (or a loaded view has a foreign aspect); any
    /// resize keeps the zoom level — SVG units per pixel — constant (the
    /// view scales with the image size, `self.render.img_size` being the
    /// previous frame's size). The 0.5 px size and 0.1 % aspect
    /// tolerances keep this a no-op on ordinary frames. Returns the
    /// image's aspect (`view_h / view_w`).
    fn fit_view(&mut self, img: egui::Rect) -> f32 {
        let aspect = img.height() / img.width(); // invariant: = view_h / view_w
        if needs_refit(self.doc.view, aspect, self.render.img_size, img.size()) {
            self.doc.view = fit_view_aspect(self.doc.view, aspect, self.render.img_size, img.size());
        }
        self.render.img_size = img.size();
        aspect
    }

    /// Re-rasterize the SVG texture when the view *left* the rendered
    /// region (a zoom-out, or a pan past its edge), when it zoomed *in*
    /// past the raster's 2× headroom (displaying the region's 2× raster
    /// cropped to the view would upsample it — the zoom-out → zoom-in
    /// blur), when the SVG content changed (a square added/moved, the
    /// hover hint changed — `content_dirty`), when the raster size
    /// changed (window resize), or on the first frame / after an error.
    fn reraster_if_needed(&mut self, ui: &mut egui::Ui, raster: egui::Vec2) {
        let region = self.doc.view;
        let needs_render = self.render.svg_texture.is_none()
            || !view_inside(self.doc.view, self.render.rendered)
            || view_past_zoom_in_headroom(self.doc.view, self.render.rendered)
            || (self.render.tex_size.x - raster.x).abs() > 0.5_f32
            || (self.render.tex_size.y - raster.y).abs() > 0.5_f32
            || self.render.content_dirty;
        if needs_render {
            // Free the old GPU texture before uploading the new one.
            self.render.svg_texture = None;
            let aids = ScreenAids {
                hint: self.interaction.hint,
                line_hint: self.interaction.line_hint,
                preview: self.interaction.preview,
                pending: self.interaction.line_pending,
                preview_line: self.interaction.line_preview,
            };
            let svg = build_screen_svg(
                &self.doc.squares,
                &self.doc.lines,
                region,
                raster,
                aids,
            ); // grid + hover hints + add preview + line pending/preview, no metadata
            let size_hint = egui::SizeHint::Size(raster.x as u32, raster.y as u32);
            match egui_extras::image::load_svg_bytes_with_size(svg.as_bytes(), Some(size_hint)) {
                Ok(image) => {
                    let handle = ui
                        .ctx()
                        .load_texture("squares", image, egui::TextureOptions::LINEAR);
                    self.render.rendered = region;
                    self.render.tex_size = raster;
                    self.render.svg_texture = Some(handle);
                    self.render.content_dirty = false;
                    self.render.svg_error = None;
                }
                Err(err) => {
                    self.render.svg_error = Some(err);
                }
            }
        }
    }

    /// Show the rasterized texture at the image size (rectangular,
    /// following the window's shape — see `image_rect`), cropped to the
    /// current view, and run the per-frame interaction on the canvas:
    /// right-drag pan, wheel zoom, double-click reset, and the
    /// tool-driven square handling.
    fn show_texture(
        &mut self,
        ui: &mut egui::Ui,
        texture: egui::TextureHandle,
        img: egui::Rect,
        aspect: f32,
        tool: Tool,
        release_lost: &mut bool,
    ) {
        // The visible view is a sub-rect of the rendered region.
        // egui UV (0,0) = top-left, (1,1) = bottom-right, and both
        // egui and SVG grow downward, so the mapping is direct.
        let u0 = (self.doc.view.min.x - self.render.rendered.min.x) / self.render.rendered.width();
        let v0 = (self.doc.view.min.y - self.render.rendered.min.y) / self.render.rendered.height();
        let u1 = (self.doc.view.max.x - self.render.rendered.min.x) / self.render.rendered.width();
        let v1 = (self.doc.view.max.y - self.render.rendered.min.y) / self.render.rendered.height();
        let uv_rect = egui::Rect::from_min_max(egui::pos2(u0, v0), egui::pos2(u1, v1));

        // Show the texture at the image size (rectangular, following the
        // window's shape — see `image_rect`), cropped to the current view.
        let img_response = ui.add(
            egui::Image::new(&texture)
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

        // Wheel zoom (see `update_zoom`).
        self.update_zoom(ui, &canvas, img_rect, aspect);

        // Double-click view reset (see `reset_view_on_double_click`).
        self.reset_view_on_double_click(&canvas, aspect, tool);

        // Squares (left mouse): the Select tool moves them
        // (center) or resizes them (outline band) and
        // highlights them on hover (see `update_square_drag`);
        // the Add tool places a new square at the cursor
        // position (see `update_add`); the Delete tool removes
        // the highlighted (frontmost) square under the cursor
        // (or a placed line in empty image space — see
        // `update_delete`); the Line tool only adds lines between
        // two rectangles (see `update_line`).
        self.update_square_drag(ui, img_rect, tool);
        self.update_add(ui, img_rect, tool, release_lost);
        self.update_delete(ui, img_rect, tool);
        self.update_line(ui, img_rect, tool);
    }

    /// Wheel-zoom over the image: scrolling scales the view about the
    /// cursor (triggers one re-raster, since the zoom changed). Gated on
    /// `contains_pointer` (a geometric hit test), not `hovered` — see
    /// `round_button`: after a native window move/resize the primary
    /// button is stuck "held", so `hovered` goes dead and would silently
    /// disable wheel-zoom until the next real click.
    fn update_zoom(
        &mut self,
        ui: &mut egui::Ui,
        canvas: &egui::Response,
        img_rect: egui::Rect,
        aspect: f32,
    ) {
        if !canvas.contains_pointer() {
            return;
        }
        let scroll = ui.input(|i| i.raw_scroll_delta);
        if scroll.y == 0.0_f32 {
            return;
        }
        // Wheel up (scroll.y > 0) zooms in (smaller view).
        let zoom = (-ZOOM_SPEED * scroll.y).exp();
        // Anchor on the raw pointer position, which is available even
        // while the primary button is stuck "held" (`canvas.hover_pos()`
        // needs `hovered()`).
        let anchor = ui
            .input(|i| i.pointer.interact_pos())
            .unwrap_or(img_rect.center());
        // The SVG point under the cursor must stay under it:
        let anchor_view = screen_to_svg(self.doc.view, img_rect, anchor);
        // The zoom limits are per image aspect, so that *both* view
        // dimensions stay inside MIN_VIEW..=MAX_VIEW (see
        // `view_width_limits`):
        let (min_w, max_w) = view_width_limits(aspect);
        let new_w = clampf(self.doc.view.width() * zoom, min_w, max_w);
        let new_h = new_w * aspect;
        self.doc.view = egui::Rect::from_min_size(
            egui::pos2(
                anchor_view.x - (anchor.x - img_rect.min.x) * (new_w / img_rect.width()),
                anchor_view.y - (anchor.y - img_rect.min.y) * (new_h / img_rect.height()),
            ),
            egui::vec2(new_w, new_h),
        );
        // Zooming about the cursor may push the view outside the placeable
        // region (e.g. zooming out near a corner); keep it inside
        // [WORLD_MIN, WORLD_MAX]² (see `clamp_view`).
        self.doc.view = clamp_view(self.doc.view);
    }

    /// Reset the view to the whole 160×160 canvas on a double-click
    /// (`reset_view`; exactly `0 0 160 160` for a square image) — Select
    /// tool only: in the Add tool a double-click would place two squares,
    /// so it must not also reset the view (and in the Delete tool the
    /// first click already removed the square under the cursor).
    fn reset_view_on_double_click(&mut self, canvas: &egui::Response, aspect: f32, tool: Tool) {
        if tool == Tool::Select && canvas.double_clicked() {
            self.doc.view = reset_view(aspect);
        }
    }

    /// Pan the whole image with the **right** mouse button.
    ///
    /// egui's core interaction system does not distinguish which button
    /// started a drag (`PointerEvent::Pressed` ignores the button), so the
    /// canvas claim above cannot tell a right-drag from a left one. The pan
    /// is therefore driven directly from the pointer state: it starts when
    /// the secondary button is pressed over the image area and keeps going
    /// while it is held (even if the pointer leaves the image, like egui's
    /// drag capture), stopping when the button is released.
    /// Left-drag is reserved for moving the squares.
    ///
    /// The pan is limited to the placeable region: after each step the view
    /// is clamped to stay inside `[WORLD_MIN, WORLD_MAX]²` (the
    /// `MAX_VIEW`×`MAX_VIEW` square centered on the canvas, see
    /// [`crate::view::clamp_view`]), so the image can never be dragged out of the region
    /// where squares can be placed — at maximum zoom-out the whole region is
    /// visible and panning is a no-op.
    pub fn update_pan(&mut self, ui: &mut egui::Ui, img_rect: egui::Rect) {
        let frame = PointerFrame::snapshot(ui);
        if frame.secondary_pressed && frame.pos.is_some_and(|p| img_rect.contains(p)) {
            self.interaction.panning = true;
        }
        if frame.secondary_released {
            self.interaction.panning = false;
        }
        if self.interaction.panning {
            // Points per SVG unit at the current zoom; move the viewBox
            // against the pointer.
            let scale = img_rect.width() / self.doc.view.width();
            self.doc.view =
                self.doc.view.translate(egui::vec2(-frame.delta.x / scale, -frame.delta.y / scale));
            // The pan is limited to the placeable region (see `clamp_view`).
            self.doc.view = clamp_view(self.doc.view);
        }
    }

    /// The per-frame cleanup that runs whenever the **Select** tool is
    /// *not* active — the `update_square_drag` early return, shared by
    /// the Add, Delete and Line tools (all of them are non-Select): drop
    /// the in-flight grab and the Select-/Delete-tool hover hint, so a
    /// stale grab or highlight never survives a tool switch.
    ///
    /// - Clearing `hint` is the real invariant — `update_add` and
    ///   `update_delete` never touch it, so without this a stale
    ///   Select-tool highlight would survive the switch to another tool.
    /// - Clearing `drag_state` is a safety net for the one case where a
    ///   tool switch can actually carry a grab over: after a native
    ///   window move/resize the terminating release is lost (the WM eats
    ///   it), so a held grab persists until the next real click.
    ///
    /// It deliberately does **not** touch the **Line** tool's aids (the
    /// pending endpoint and the preview). This cleanup runs every frame
    /// while the Line tool is active (the Line tool is a non-Select
    /// tool), so clearing them here would wipe the pending endpoint on
    /// the frame after the first click — before the second click could
    /// commit the line ("select the Line tool, click two rectangles,
    /// nothing happens"). `update_line`'s own early return clears them
    /// when the tool switches away — the single source of truth, like
    /// the Add tool's ghost in `update_add`.
    ///
    /// Likewise it does **not** touch the **Delete** tool's line hover
    /// hint (`line_hint`): the Delete tool is a non-Select tool, so
    /// this cleanup runs every frame while it is active — clearing the
    /// hint here would wipe it on the very frame `update_delete` sets
    /// it (and mark the content dirty every frame while a line is
    /// hovered). `update_delete`'s own early return clears it when the
    /// tool switches away — the single source of truth.
    ///
    /// Pure over the interaction state (no `egui::Ui`), so the contract
    /// is unit-tested directly.
    pub(crate) fn clear_non_select_state(&mut self) {
        self.interaction.drag_state = None;
        if self.interaction.hint.is_some() {
            self.interaction.hint = None;
            self.render.content_dirty = true;
        }
    }

    /// Interact with the squares with the **left** mouse button:
    ///
    /// - a press in a square's **center** grabs it for a **move**;
    /// - a press in the **outline band** around it grabs it for a
    ///   **resize** — the grabbed edge/corner follows the pointer while
    ///   the opposite side stays put (width and height change
    ///   independently, so a square becomes a rectangle);
    /// - hovering the center highlights the square's fill, hovering the
    ///   outline band highlights its outline — both *inside the SVG* (the
    ///   `hint` passed to [`crate::svg::build_screen_svg`]), so the user sees what a left
    ///   press will do; nothing is drawn with egui.
    ///
    /// The squares themselves are `<rect>`s inside the SVG (see
    /// [`crate::svg::build_screen_svg`]) — nothing is drawn with egui. The drag is driven
    /// directly from the primary pointer state, exactly like the right-drag
    /// pan in [`crate::image_view::ImageView::update_pan`] (egui's per-frame interaction claims proved
    /// unreliable here — the drag kept dropping between frames):
    ///
    /// - on left press, a rect-containment + outline-band hit test decides
    ///   which square is grabbed and how (frontmost first — later squares
    ///   paint over earlier ones in the SVG);
    /// - while the button is held, the grab follows the pointer (even if
    ///   the pointer leaves the square or the image, like egui's drag
    ///   capture): a move follows the pointer delta (kept inside the
    ///   visible image — the current view), a resize extends the anchored
    ///   square to the pointer's position (limited by the opposite view
    ///   edge);
    /// - on release the grab is dropped.
    pub fn update_square_drag(&mut self, ui: &mut egui::Ui, img_rect: egui::Rect, tool: Tool) {
        // The Select tool owns the left-drag move/resize: in the Add and
        // Delete tools a left click places or removes a square instead
        // (`update_add` / `update_delete`), so drop any in-flight grab and
        // the hover hint (they would keep a misleading highlight). See
        // `clear_non_select_state` for what this does — and deliberately
        // does *not* do — to the Line tool's aids.
        if tool != Tool::Select {
            self.clear_non_select_state();
            return;
        }
        let frame = PointerFrame::snapshot(ui);

        // A held grab follows the pointer (even if the pointer leaves the
        // square or the image — like egui's drag capture).
        if let Some(state) = self.interaction.drag_state {
            match state {
                // Move: the grabbed square follows the pointer delta
                // (points per SVG unit at the current zoom). Applied on the
                // release frame too, if that frame still has a delta — the
                // grab is dropped only after this (below).
                DragState::Move { id }
                    if (frame.delta.x != 0.0_f32 || frame.delta.y != 0.0_f32)
                        && let Some(sq) = self.doc.squares.iter_mut().find(|s| s.id == id) =>
                {
                    let scale = img_rect.width() / self.doc.view.width();
                    sq.center += frame.delta / scale;
                    // Keep the square inside the visible image (the current
                    // view); if it is larger than the view on an axis it
                    // stays flush with that view edge. `max`/`min` instead of
                    // `clamp` (which would panic when the rect is bigger than
                    // the view).
                    let view = self.doc.view;
                    let half = egui::vec2(sq.size.x, sq.size.y) / 2.0_f32;
                    sq.center.x = sq.center.x.max(view.min.x + half.x).min(view.max.x - half.x);
                    sq.center.y = sq.center.y.max(view.min.y + half.y).min(view.max.y - half.y);
                    // The SVG content changed → re-rasterize on the next frame.
                    self.render.content_dirty = true;
                }
                // Resize: the shape anchored at the fixed side(s) extends
                // in its grab direction to the pointer's SVG position
                // (`screen_to_svg` at the current view).
                DragState::Resize { id, edges, anchor, dir }
                    if !frame.primary_released && let Some(pos) = frame.pos =>
                {
                    let grab = screen_to_svg(self.doc.view, img_rect, pos);
                    if let Some(sq) = self.doc.squares.iter_mut().find(|s| s.id == id) {
                        resize_square(sq, anchor, dir, edges, grab, self.doc.view);
                    }
                    // The SVG content changed → re-rasterize on the next frame.
                    self.render.content_dirty = true;
                }
                _ => {}
            }
        }

        // Release drops the grab (after the final state above was applied).
        if frame.primary_released {
            self.interaction.drag_state = None;
        }

        // A left press grabs the frontmost square under the pointer — its
        // center (move) or an edge (resize — a corner grabs both of its
        // edges) — the shared hit test (see `frontmost_hit`), which only
        // hits inside the image rect.
        if frame.primary_pressed && let Some(pos) = frame.pos
            && let Some(RectangleHint { id, edges }) = frontmost_hit(self.doc.view, &self.doc.squares, pos, img_rect)
            && let Some(sq) = self.doc.squares.iter().find(|s| s.id == id)
        {
            if edges.is_edge() {
                // Per axis, the side opposite the grab point stays
                // fixed; the grabbed edge(s) extend from it.
                let grab = screen_to_svg(self.doc.view, img_rect, pos);
                let (anchor, dir) = anchor_and_dir(sq, grab);
                self.interaction.drag_state = Some(DragState::Resize { id, edges, anchor, dir });
            } else {
                self.interaction.drag_state = Some(DragState::Move { id });
            }
        }

        // Hover highlight (screen aid): the frontmost square under the
        // pointer with its edges — or the square being grabbed, so the
        // highlight stays on it while a drag is held. Only the SVG changes
        // (the hint is passed to `build_screen_svg`); the re-raster happens only
        // when the hint actually changes.
        let hint = self
            .interaction
            .drag_state
            .map(DragState::hint)
            .or_else(|| {
                frame
                    .pos
                    .and_then(|pos| frontmost_hit(self.doc.view, &self.doc.squares, pos, img_rect))
            });
        if hint != self.interaction.hint {
            self.interaction.hint = hint;
            self.render.content_dirty = true;
        }
    }

    /// Interact with the image with the **left** mouse button while the
    /// **Add** tool is active: a click on the image places a new square
    /// centered at the cursor position (the cursor's screen point
    /// converted to SVG units with the current view; the square is a new
    /// `<rect>` inside the SVG — see `add_square_at`, nothing is drawn
    /// with egui).
    ///
    /// Before the click, a **placement preview** guides the position:
    /// while the pointer is over the image (the same gate the click
    /// uses) and the primary button is not *really* held, the
    /// `preview` holds the ghost of the square the click would place —
    /// centered on the cursor, side `next_square_side` (the exact size the click will
    /// place — pre-rolled, consumed and re-rolled by `add_square_at`),
    /// and the exact color the click will get (`next_square_color`).
    ///
    /// "Really held" is the pure gate `primary_really_held`
    /// (unit-tested in `image_view_tests.rs`): a real hold hides the
    /// ghost (the commit frame), but the *phantom* hold left when the WM
    /// eats the terminating release of a native move/resize we started
    /// does not — `Window::move_or_resize` sets the `Window`'s
    /// `grab_release_lost` flag (threaded in as `release_lost`), and the
    /// gate clears it once the down state recovers or a fresh press
    /// lands over the image (a press that cannot have initiated the
    /// native op), so the ghost is not dead after a window drag/resize.
    /// [`crate::svg::build_screen_svg`] draws it as a 50%-opacity
    /// (`PREVIEW_OPACITY`) dashed `<rect>` *inside the SVG*, after the
    /// squares (on top): nothing is drawn with egui, and the saved file
    /// (the `file_io` module's `build_save_svg`) never carries a preview.
    /// A preview change sets
    /// `content_dirty` → one re-raster (the hover-hint idiom).
    ///
    /// Driven from the raw primary-pointer state, exactly like the
    /// Select-tool drag in [`crate::image_view::ImageView::update_square_drag`] and the
    /// right-drag pan in [`crate::image_view::ImageView::update_pan`] — one-shot on the press
    /// frame, no egui claim — so it cannot leave a stale interaction
    /// behind.
    pub fn update_add(
        &mut self,
        ui: &mut egui::Ui,
        img_rect: egui::Rect,
        tool: Tool,
        release_lost: &mut bool,
    ) {
        if tool != Tool::Add {
            // A stale preview (switched away from the Add tool) is a
            // screen aid like the Select-tool hint: clear it — the same
            // invariant `update_square_drag` applies to the hint.
            if self.interaction.preview.is_some() {
                self.interaction.preview = None;
                self.render.content_dirty = true;
            }
            return;
        }
        let frame = PointerFrame::snapshot(ui);
        if frame.primary_pressed && let Some(pos) = frame.pos && img_rect.contains(pos) {
            // Cursor screen point → SVG units at the current view (the
            // same mapping `update_square_drag` uses for its hit test).
            let center = screen_to_svg(self.doc.view, img_rect, pos);
            self.doc.add_square_at(center);
            self.render.content_dirty = true;
        }
        // Is the primary button *really* held? A real hold hides the
        // ghost (on the press frame the click commits — the ghost would
        // sit on top of the fresh square). A *phantom* hold must not:
        // after the native move/resize we started, the WM ate the
        // terminating release, so `primary_down()` is stuck `true` until
        // the next real click — treating that as a hold would keep the
        // ghost dead until then. The pure gate `primary_really_held`
        // (unit-tested) applies the `Window`'s `grab_release_lost` flag
        // (set by `Window::move_or_resize`, threaded in as
        // `release_lost`) and clears it when the down state recovers or
        // a fresh press lands over the image (a press that cannot have
        // initiated the native op — `window_action_at` never fires over
        // the image).
        let pressed_over_image =
            frame.primary_pressed && frame.pos.is_some_and(|p| img_rect.contains(p));
        let (held, release_lost_now) = primary_really_held(
            frame.primary_down,
            pressed_over_image,
            *release_lost,
        );
        *release_lost = release_lost_now;
        let preview = if held {
            None
        } else {
            frame.pos.filter(|p| img_rect.contains(*p)).map(|p| Rectangle {
                id: 0, // a ghost, not a real square — the id is unused
                center: screen_to_svg(self.doc.view, img_rect, p),
                size: egui::vec2(self.doc.next_square_side, self.doc.next_square_side),
                color: self.doc.next_square_color(),
            })
        };
        if preview != self.interaction.preview {
            self.interaction.preview = preview;
            self.render.content_dirty = true;
        }
    }

    /// Clear the Delete tool's line hover hint (`line_hint`) — the
    /// screen aid `update_delete` sets while the Delete tool is active.
    /// Called from `update_delete`'s early return (the single source of
    /// truth for its lifetime — the same invariant as the Add tool's
    /// ghost in `update_add` and the Line tool's aids in `update_line`;
    /// `clear_non_select_state` must *not* clear it, because that
    /// cleanup also runs every frame while the Delete tool is active)
    /// and from `apply_load` (the ids changed).
    ///
    /// Pure over the interaction state (no `egui::Ui`), so the contract
    /// is unit-tested directly.
    pub(crate) fn clear_line_hint(&mut self) {
        if self.interaction.line_hint.is_some() {
            self.interaction.line_hint = None;
            self.render.content_dirty = true;
        }
    }

    /// Interact with the image with the **left** mouse button while the
    /// **Delete** tool is active: a click on a square removes it (the
    /// frontmost square under the cursor — the one the hover hint
    /// highlights, the same target the Select tool would grab — and its
    /// lines with it); a click on a placed line in empty image space
    /// (within `LINE_HIT_PX` of its on-screen segment, see `hit_line`)
    /// removes the line — the line's only removal path, since the Line
    /// tool only adds lines; a click in space that hits neither does
    /// nothing.
    ///
    /// Driven from the raw primary-pointer state, exactly like the Add tool
    /// in [`crate::image_view::ImageView::update_add`] and the right-drag pan in
    /// [`crate::image_view::ImageView::update_pan`] — one-shot on the press frame, no
    /// egui claim — so it cannot leave a stale interaction behind. The
    /// hover hint is the same SVG screen aid as in the Select tool
    /// (the `hint` field), so the user sees which square a left click
    /// would remove; the hint is cleared after a successful delete.
    /// While no square is under the pointer, the line hint
    /// (`line_hint`, a screen aid owned by this method — set on this
    /// path, cleared in this method's early return and in `apply_load`;
    /// `clear_non_select_state` must not touch it, because it also runs
    /// every frame while the Delete tool is active) highlights the
    /// placed line under the cursor the same way a square's edge hover
    /// is highlighted, so the user sees which line a left click would
    /// remove; it is cleared after a successful line delete.
    pub fn update_delete(&mut self, ui: &mut egui::Ui, img_rect: egui::Rect, tool: Tool) {
        if tool != Tool::Delete {
            // A stale line hover hint (switched away from the Delete
            // tool) is a screen aid like the Add tool's ghost: clear it
            // here — this method's own early return is the single
            // source of truth (like `update_add` for its preview and
            // `update_line` for its aids; `clear_non_select_state`
            // must not clear it, because it also runs every frame while
            // the Delete tool is active).
            self.clear_line_hint();
            return;
        }
        let frame = PointerFrame::snapshot(ui);
        // The square under the pointer (frontmost first) and its edges —
        // the shared hit test (see `frontmost_hit`), which only hits inside the
        // image rect, so a square bigger than the current view cannot be
        // highlighted or removed from over the button rows or the margins;
        // only the id matters for a delete.
        let hit = frame
            .pos
            .and_then(|pos| frontmost_hit(self.doc.view, &self.doc.squares, pos, img_rect));
        if hit != self.interaction.hint {
            self.interaction.hint = hit;
            self.render.content_dirty = true;
        }
        // The line hover hint (screen aid, see `line_hint`): when no
        // square is under the pointer (the square hint wins — squares
        // are hit-tested first), the placed line within `LINE_HIT_PX`
        // of the cursor (see `hit_line`) is highlighted the same way a
        // square's edge hover is, so the user sees which line a left
        // click would remove. Gated on the image rect, like the square
        // hint; the re-raster happens only when the hint actually
        // changes (the hover-hint idiom).
        let line_hint = match hit {
            Some(_) => None,
            None => frame
                .pos
                .filter(|pos| img_rect.contains(*pos))
                .and_then(|pos| self.hit_line(pos, img_rect)),
        };
        if line_hint != self.interaction.line_hint {
            self.interaction.line_hint = line_hint;
            self.render.content_dirty = true;
        }
        if frame.primary_pressed
            && let Some(pos) = frame.pos
            && img_rect.contains(pos)
        {
            if let Some(RectangleHint { id, .. }) = hit {
                // The frontmost square under the cursor (the one the
                // hover hint highlights) is removed…
                self.doc.squares.retain(|s| s.id != id);
                // …and a deleted rectangle must not leave its lines
                // behind.
                self.doc.remove_lines_for_rect(id);
                self.interaction.hint = None;
                self.render.content_dirty = true;
            } else if let Some(line_id) = self.hit_line(pos, img_rect) {
                // Empty image space: a placed line within `LINE_HIT_PX`
                // of the cursor is removed — the line's only removal
                // path (the Line tool never deletes) — and its hover
                // hint (the line is gone).
                self.doc.remove_line(line_id);
                self.interaction.line_hint = None;
                self.render.content_dirty = true;
            }
            // A press in space that hits neither does nothing.
        }
    }

    /// Interact with the image with the **left** mouse button while the
    /// **Line** tool is active:
    ///
    /// - a first click on a rectangle makes it the **pending** endpoint
    ///   (it is drawn with the center-hover fill — the same highlight a
    ///   Select-tool center hover gets);
    /// - while the pending endpoint is set, hovering a *different*
    ///   rectangle shows a **dashed preview** of the line the next click
    ///   would commit — center to center (`line_preview`, drawn inside
    ///   the SVG, on top);
    /// - a second click on that other rectangle **commits** the line
    ///   (endpoints are the two rectangles' **ids** — the on-screen
    ///   position is resolved from their centers at render time, so
    ///   moving a rectangle later moves its lines); a click on the
    ///   pending rectangle again, or on empty image space, **cancels**;
    /// - the tool only **adds** lines: a click in empty image space (even
    ///   over a placed line) just **cancels** a pending endpoint — removing
    ///   a line is the Delete tool's job (see `update_delete`).
    ///
    /// The unordered pair is deduped (`Document::add_line`): a second
    /// line between the same two rectangles is a no-op.
    ///
    /// Driven from the raw primary-pointer state, exactly like the Add
    /// tool in [`crate::image_view::ImageView::update_add`] — one-shot on the press
    /// frame, no egui claim — so it cannot leave a stale interaction
    /// behind. The pending highlight and the preview are screen aids
    /// (like the Add tool's ghost): they are cleared when the tool
    /// switches away (this method's own early return — the same invariant
    /// as the Add tool's ghost; `update_square_drag` must not clear them,
    /// because its non-Select early return also runs every frame while
    /// the Line tool is active) and are never saved (the `file_io`
    /// module's `build_save_svg` takes no pending endpoint or preview
    /// line).
    pub fn update_line(&mut self, ui: &mut egui::Ui, img_rect: egui::Rect, tool: Tool) {
        if tool != Tool::Line {
            // A stale pending endpoint / preview (switched away from the
            // Line tool) is a screen aid like the Add tool's ghost:
            // clear it — the same invariant `update_square_drag` applies
            // to the hint.
            if self.interaction.line_pending.is_some() || self.interaction.line_preview.is_some() {
                self.interaction.line_pending = None;
                self.interaction.line_preview = None;
                self.render.content_dirty = true;
            }
            return;
        }
        let frame = PointerFrame::snapshot(ui);
        // The rectangle under the pointer (frontmost first) — the shared
        // hit test (see `frontmost_hit`), which only hits inside the
        // image rect.
        let hovered_id = frame
            .pos
            .and_then(|pos| frontmost_hit(self.doc.view, &self.doc.squares, pos, img_rect))
            .map(|hint| hint.id);

        if frame.primary_pressed && let Some(pos) = frame.pos && img_rect.contains(pos) {
            match (self.interaction.line_pending, hovered_id) {
                (Some(pending), Some(hovered)) if pending == hovered => {
                    // Clicking the pending rectangle again cancels.
                    self.interaction.line_pending = None;
                    self.interaction.line_preview = None;
                    self.render.content_dirty = true;
                }
                (Some(pending), Some(hovered)) => {
                    // Second endpoint: commit the line (a duplicated
                    // unordered pair is a no-op — `add_line`).
                    self.doc.add_line(pending, hovered);
                    self.interaction.line_pending = None;
                    self.interaction.line_preview = None;
                    self.render.content_dirty = true;
                }
                (None, Some(hovered)) => {
                    // First endpoint.
                    self.interaction.line_pending = Some(hovered);
                    self.interaction.line_preview = None;
                    self.render.content_dirty = true;
                }
                (_, None) => {
                    // Empty image space: a pending endpoint is cancelled
                    // (even over a placed line — the Line tool never
                    // deletes; the Delete tool removes lines, see
                    // `update_delete`).
                    self.interaction.line_pending = None;
                    self.interaction.line_preview = None;
                    self.render.content_dirty = true;
                }
            }
        }

        // Dashed preview (screen aid): from the pending rectangle to the
        // rectangle under the cursor — only while that is a *different*
        // rectangle (hovering the pending one keeps its highlight, no
        // line). The re-raster happens only when the preview changes
        // (the hover-hint idiom).
        let preview = self.interaction.line_pending.and_then(|pending| {
            hovered_id
                .filter(|hovered| *hovered != pending)
                .map(|hovered| (pending, hovered))
        });
        if preview != self.interaction.line_preview {
            self.interaction.line_preview = preview;
            self.render.content_dirty = true;
        }
    }

    /// The first placed line whose on-screen segment (the two endpoint
    /// rectangles' centers, mapped to screen points at the current view)
    /// lies within `LINE_HIT_PX` of `pos` — or `None`. The Delete tool's
    /// line-removal hit test: squares are hit-tested first (the
    /// `frontmost_hit` in `update_delete`), so this only sees clicks in
    /// empty image space — over a line, or off it (a miss removes
    /// nothing).
    fn hit_line(&self, pos: egui::Pos2, img_rect: egui::Rect) -> Option<u32> {
        self.doc.lines.iter().find_map(|line| {
            let a = svg_to_screen(self.doc.view, img_rect, self.doc.square_center(line.from)?);
            let b = svg_to_screen(self.doc.view, img_rect, self.doc.square_center(line.to)?);
            (point_segment_distance(pos, a, b) <= LINE_HIT_PX).then_some(line.id)
        })
    }

    /// Add- / Delete- / Line-tool cursor (a plain position test — no
    /// claim, so it cannot leave a stale interaction): a crosshair over
    /// the image, outside the buttons and the resize bands, tells the
    /// user a left click acts on the image — Add places a new square at
    /// the cursor position, Delete removes the square or the line under
    /// the cursor, Line connects two rectangles.
    /// With `bands_active = false` (full screen — the caller sends no
    /// BeginResize there) the crosshair covers the whole image: the
    /// 16 px corner bands no longer shadow its corner slivers.
    pub fn update_tool_cursor(
        &self,
        ui: &mut egui::Ui,
        panel: egui::Rect,
        img_rect: egui::Rect,
        buttons: &[egui::Rect],
        bands_active: bool,
        tool: Tool,
    ) {
        let frame = PointerFrame::snapshot(ui);
        if (tool == Tool::Add || tool == Tool::Delete || tool == Tool::Line)
            && let Some(pos) = frame.pos
            && img_rect.contains(pos)
            && !buttons.iter().any(|b| b.contains(pos))
            && (!bands_active || resize_dir_at(panel, pos).is_none())
        {
            ui.ctx().set_cursor_icon(egui::CursorIcon::Crosshair);
        }
    }

    /// The save inputs for the `FileIo` class (`FileIo::save`): the
    /// document — the squares, the lines between them, and the current
    /// view — plus the raster
    /// size (`tex_size`, always 2× the image rect, set by `show_svg`),
    /// so the saved file uses exactly the same raster convention as the
    /// screen.
    pub(crate) fn save_inputs(&self) -> (&Document, egui::Vec2) {
        (&self.doc, self.render.tex_size)
    }

    /// Apply a loaded image (for the `FileIo` class, `FileIo::load`):
    /// replace the current squares and lines with `squares` and `lines`
    /// (ids already reassigned `1..n` in document order by the parser)
    /// and restore the saved `view`; drop any in-flight interaction —
    /// an in-flight drag, a right-drag pan, and the Line tool's pending
    /// endpoint / preview — and the stale hover hint and the Delete
    /// tool's line hint (the ids changed);
    /// mark the content dirty so the texture is rebuilt on the next
    /// frame.
    pub(crate) fn apply_load(
        &mut self,
        squares: Vec<Rectangle>,
        lines: Vec<Line>,
        view: egui::Rect,
    ) {
        self.doc.squares = squares;
        self.doc.lines = lines;
        self.doc.view = view;
        self.doc.next_id = self.doc.squares.len() as u32 + 1;
        self.doc.next_line_id = self.doc.lines.len() as u32 + 1;
        self.interaction.drag_state = None;
        self.interaction.panning = false;
        self.interaction.hint = None;
        self.interaction.line_hint = None;
        self.interaction.line_pending = None;
        self.interaction.line_preview = None;
        self.render.content_dirty = true;
    }
}

/// The per-frame slice of the pointer state the interaction layer needs:
/// both buttons' press / release / down flags, the pointer position, and
/// the frame delta. One [`PointerFrame::snapshot`] replaces the seven
/// near-identical `ui.input` tuple extractions the `update_*` methods
/// used to repeat; every field is `Copy`, so the struct is built
/// entirely inside the `ui.input` closure (no borrowed egui state escapes
/// it) and snapshotting is cheap even where a method only uses one or two
/// fields.
#[derive(Clone, Copy)]
pub(crate) struct PointerFrame {
    pub(crate) primary_pressed: bool,
    pub(crate) primary_released: bool,
    pub(crate) primary_down: bool,
    pub(crate) secondary_pressed: bool,
    pub(crate) secondary_released: bool,
    pub(crate) pos: Option<egui::Pos2>,
    pub(crate) delta: egui::Vec2,
}

impl PointerFrame {
    pub(crate) fn snapshot(ui: &egui::Ui) -> Self {
        ui.input(|i| {
            let p = &i.pointer;
            Self {
                primary_pressed: p.primary_pressed(),
                primary_released: p.primary_released(),
                primary_down: p.primary_down(),
                secondary_pressed: p.secondary_pressed(),
                secondary_released: p.secondary_released(),
                pos: p.interact_pos(),
                delta: p.delta(),
            }
        })
    }
}

/// Is the primary button *really* held — i.e. does its hold hide the
/// Add tool's placement ghost (the commit frame and any real hold)?
///
/// A *phantom* hold must not hide it: after a native window move/resize
/// we started, the window manager eats the terminating button release
/// during the pointer grab, so egui's `primary_down()` stays stuck
/// `true` until the user's next real click — and while it is stuck, a
/// plain "is the button held?" test keeps the ghost dead until then
/// (the "preview ghost stays dead after a window move/resize" bug).
///
/// `release_lost` (the `Window`'s `grab_release_lost` flag) is set by
/// [`crate::window::Window::move_or_resize`] when it starts such a native
/// op. The phantom ends when the down state recovers (`!down`) or when
/// a fresh primary press lands **over the image** — a press that cannot
/// have initiated the native op (`window_action_at` never fires over
/// the image), so the down state is real again — in which case the hold
/// is honored and the flag cleared. A press elsewhere (the initiating
/// press itself, a button, empty space) is too ambiguous to end the
/// phantom, so the flag is kept — it self-heals on the next recovery or
/// image press. Returns `(really_held, release_lost')`.
///
/// Pure, so the state machine is unit-tested (`image_view_tests.rs`).
pub(crate) fn primary_really_held(
    down: bool,
    pressed_over_image: bool,
    release_lost: bool,
) -> (bool, bool) {
    let release_lost = release_lost && down && !pressed_over_image;
    (down && !release_lost, release_lost)
}

/// On-screen rect (px) of the SVG image for a window of the given size:
/// `MARGIN` (10 px) on the left and right, below the two button rows
/// (`IMAGE_TOP` = y 86), and `BOTTOM_MARGIN` (8 px) above the bottom
/// border — `(10, 86)` to `(width − 10, height − 8)`, with each
/// dimension floored at 10 px. The image is therefore *rectangular* —
/// it follows the window's shape (no more square). At the default
/// 508×464 window it is 488×370 (bottom edge y 456, all four corners
/// inside the rounded window).
pub(crate) fn image_rect(width: f32, height: f32) -> egui::Rect {
    const MIN_SIZE: f32 = 10.0_f32;
    let w = (width - 2.0_f32 * MARGIN).max(MIN_SIZE);
    let h = (height - IMAGE_TOP - BOTTOM_MARGIN).max(MIN_SIZE);
    egui::Rect::from_min_max(
        egui::pos2(MARGIN, IMAGE_TOP),
        egui::pos2(MARGIN + w, IMAGE_TOP + h),
    )
}

#[cfg(test)]
#[path = "../test/image_view_tests.rs"]
mod tests;
