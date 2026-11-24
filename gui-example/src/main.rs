use eframe::egui;

mod layout;
mod model;
mod svg;
mod view;
mod window;

use crate::layout::{button_row, image_rect, round_button};
use crate::model::{
    anchor_and_dir, hit_zone, resize_square, sq_screen_rect, EDGE_BAND_PX, IMG_SIZE, Square,
    Tool, Zone,
};
use crate::svg::{build_svg, parse_saved_svg};
use crate::view::{
    clamp_view, clampf, fit_view_aspect, needs_refit, reset_view, view_inside, view_width_limits,
};
use crate::window::{cursor_for_dir, resize_dir_at, window_action_at, WindowAction};

/// Minimum window size, enforced by the window manager during the native
/// edge-resize (`with_min_inner_size` in `main`): the button row still fits
/// with its 8 px minimum gap (2×10 margin + 5×64 + 28 + 5×8), and the
/// image keeps a usable 104 px (48 top row + 104 image + 8 bottom margin).
const WIN_MIN_WIDTH: f32 = 408.0_f32;

const WIN_MIN_HEIGHT: f32 = 160.0_f32;

// Texture raster strategy. Raster pass cost (resvg, measured 2026-11-21
// on this machine, 0–25 squares): dev profile 340² ≈ 21 ms, 680² ≈ 46 ms;
// release profile 340² ≈ 0.4 ms, 680² ≈ 1.5 ms. Run the app with
// `cargo run --release` — the unoptimized dev-profile resvg caps drags at
// ~20 fps, while release stays at 60+ fps even with a re-raster per frame.
//
// The texture always covers exactly the current view (no pan margin) and
// is rasterized at 2× the image side (680 px at the default window — a
// 2× supersample, one ~1.5 ms pass in release) in every state: at rest,
// while a square is being dragged, and while the image is panned.
// Rasterizing at a different scale during motion made the thin grid lines
// render ~2× fainter (0.35 units = 1.49 texture px at 2× vs 0.74 px at
// 1×), so the image visibly changed while dragging — a constant 2× keeps
// it identical in all states. The old 3×-margin 2040 px texture cost
// 200 ms per re-raster in the dev profile: the square drag ran at ~5 fps
// and kept dropping.

struct App {
    /// Current visible viewBox of the SVG: (x, y, width, height) in SVG
    /// units. The view always keeps the image area's aspect ratio
    /// (uniform scale, no distortion — see `fit_view_aspect`); a window
    /// resize keeps the zoom level (SVG units per pixel) constant — the
    /// view scales with the image size instead.
    /// Right-dragging over the image pans it, the scroll wheel zooms it,
    /// and a double-click resets it to the view showing the whole 160×160
    /// canvas at the image's aspect (`reset_view`; exactly `0 0 160 160`
    /// for a square image).
    view: [f32; 4],
    /// Region of the SVG (x, y, w, h) that the current texture covers —
    /// always exactly the view at the moment of the last rasterization.
    rendered: [f32; 4],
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
    /// `rendered`, the zoom changes, a square is added/moved/resized, or
    /// the hover highlight changed (`content_dirty`), or the window size
    /// changes.
    svg_texture: Option<egui::TextureHandle>,
    /// Last SVG render error (if any).
    svg_error: Option<String>,
    /// `true` after a square was added, moved, or resized, or the hover
    /// highlight changed: the SVG content changed, so the texture must be
    /// re-rasterized on the next frame.
    content_dirty: bool,
    /// Squares drawn inside the SVG (SVG units, image space `0..160`).
    /// Empty at startup — the image starts with just the background.
    squares: Vec<Square>,
    /// Id for the next square to add.
    next_id: u32,
    /// xorshift64* RNG state (no extra dependency): random size and color
    /// when a square is added (the position is the cursor position — see
    /// `add_square_at`).
    rng: u64,
    /// The active left-mouse tool over the image (selected with the Add /
    /// Select / Delete buttons in the top row): `Select` (the default)
    /// makes a left press on a square move it (center) or resize it
    /// (outline band) — grab-and-hold, see `update_square_drag`; `Add`
    /// makes a left click on the image place a new square at the cursor
    /// position (`update_add`); `Delete` makes a left click on the image
    /// remove the highlighted (frontmost) square under the cursor
    /// (`update_delete`). The active button renders a distinct "selected"
    /// state (the `active` flag of `round_button`).
    tool: Tool,
    /// Right-drag panning of the whole image in progress. Kept while the
    /// button is held (even if the pointer leaves the image), like egui's
    /// drag capture; cleared when the button is released.
    panning: bool,
    /// Left-drag interaction with a square in progress: (id of the grabbed
    /// square, the zone that was grabbed — `Center` = move, an edge zone =
    /// resize). Driven from raw primary-pointer state (like `panning` for
    /// the right button); held while the button is held, cleared on release.
    dragged: Option<(u32, Zone)>,
    /// For a resize drag: the fixed anchor (per axis, the side of the
    /// square opposite the grab point, in SVG units) and the direction the
    /// square extends from it (±1 per axis). `None` while a move drag is in
    /// progress.
    resize_anchor: Option<egui::Pos2>,
    resize_dir: Option<egui::Vec2>,
    /// Hover highlight (screen aid): the frontmost square under the
    /// pointer with the zone the pointer is in — or the square being
    /// dragged with its zone — `None` when the pointer is not over a
    /// square. Passed to [`build_svg`], which changes the hovered square's
    /// fill (center) or outline (outline band) *inside the SVG*: nothing
    /// is drawn with egui, and the saved file is built with `hint = None`.
    hint: Option<(u32, Zone)>,

    /// Last save attempt: (time, success, detail message). Shown on the Save
    /// button for a couple of seconds, then the label reverts to "Save".
    save_feedback: Option<(f64, bool, String)>,
    /// Last load attempt: (time, success, detail message). Shown on the
    /// Load button for a couple of seconds, then the label reverts to
    /// "Load".
    load_feedback: Option<(f64, bool, String)>,
}

impl App {
    fn new(_cc: &eframe::CreationContext<'_>) -> Self {
        // Seed the RNG so "Add" differs between runs; keep it non-zero
        // (xorshift needs state != 0).
        let seed = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_secs() ^ (d.subsec_nanos() as u64))
            .unwrap_or(0x9E37_79B9_7F4A_7C15_u64)
            | 1_u64;
        Self {
            view: [0.0, 0.0, IMG_SIZE, IMG_SIZE],
            rendered: [0.0, 0.0, 0.0, 0.0],
            tex_size: egui::vec2(0.0_f32, 0.0_f32),
            img_size: egui::vec2(0.0_f32, 0.0_f32),
            svg_texture: None,
            svg_error: None,
            content_dirty: false,
            squares: Vec::new(),
            next_id: 1,
            rng: seed,
            tool: Tool::Select,
            panning: false,
            dragged: None,
            resize_anchor: None,
            resize_dir: None,
            hint: None,
            save_feedback: None,
            load_feedback: None,
        }
    }

    /// xorshift64*: next uniform float in `0.0 .. 1.0`.
    fn next_float(&mut self) -> f32 {
        let mut x = self.rng;
        x ^= x >> 12;
        x ^= x << 25;
        x ^= x >> 27;
        self.rng = x;
        let n = (x.wrapping_mul(0x2545_F491_4F6C_DD1D) >> 40) as u32;
        (n as f32) / (u32::MAX as f32)
    }

    /// Add a new square centered at `center` (SVG units) with a random
    /// size (side 16–42) and a palette color. Marks the SVG content dirty
    /// so the texture is re-rasterized on the next frame (the square
    /// appears as a new `<rect>` inside the image — no egui widget is
    /// involved).
    fn add_square_at(&mut self, center: egui::Pos2) {
        // Fixed palette (egui 0.29's `Color32` has no HSV constructor):
        let palette: [egui::Color32; 6] = [
            egui::Color32::from_rgb(255, 214, 90),
            egui::Color32::from_rgb(94, 225, 145),
            egui::Color32::from_rgb(255, 122, 89),
            egui::Color32::from_rgb(125, 185, 255),
            egui::Color32::from_rgb(244, 114, 182),
            egui::Color32::from_rgb(235, 235, 245),
        ];
        let side = 16.0_f32 + 26.0_f32 * self.next_float(); // 16..42 SVG units
        self.squares.push(Square {
            id: self.next_id,
            center,
            // New squares start as true squares (equal width and height);
            // an edge/corner drag (Select tool) can stretch them into a
            // rectangle.
            size: egui::vec2(side, side),
            color: palette[(self.next_id as usize) % palette.len()],
        });
        self.next_id += 1;
        self.content_dirty = true;
    }
}

impl eframe::App for App {
    /// eframe's default clear color is nearly OPAQUE (rgba 12,12,12,180) — that is
    /// why the corners of the rounded window looked black. Clearing with alpha 0
    /// makes everything egui does not paint (the corners outside the rounded
    /// rectangle) truly see-through to the desktop.
    fn clear_color(&self, _visuals: &egui::Visuals) -> [f32; 4] {
        [0.0, 0.0, 0.0, 0.0]
    }

    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        // The Save label depends on `save_feedback` + the current time;
        // compute it before the panel closure (which borrows `self` mutably
        // for `show_svg` / `add_square_at`).
        let (save_label, save_hover) = {
            let now = ctx.input(|i| i.time);
            match &self.save_feedback {
                Some((t, ok, detail)) if now - *t < 2.5_f64 => (
                    if *ok { "Saved" } else { "Failed" }.to_owned(),
                    detail.clone(),
                ),
                _ => (
                    "Save".to_owned(),
                    "Save the current image as an SVG file".to_owned(),
                ),
            }
        };

        // Same pattern for the Load button (the label depends on
        // `load_feedback` + the current time).
        let (load_label, load_hover) = {
            let now = ctx.input(|i| i.time);
            match &self.load_feedback {
                Some((t, ok, detail)) if now - *t < 2.5_f64 => (
                    if *ok { "Loaded" } else { "Failed" }.to_owned(),
                    detail.clone(),
                ),
                _ => (
                    "Load".to_owned(),
                    "Load a saved SVG image (replaces the current image)"
                        .to_owned(),
                ),
            }
        };

        egui::CentralPanel::default()
            .frame(egui::Frame::none()) // transparent: we paint the background ourselves
            .show(ctx, |ui| {
            // Rounded window background: the OS window is transparent, so only
            // this rounded rect is visible and the four corners stay see-through.
            ui.painter().rect_filled(
                ui.max_rect().shrink2(egui::vec2(1.0, 1.0)),
                egui::Rounding::same(24.0),
                egui::Color32::from_gray(30),
            );

            let panel = ui.max_rect();

            // The image rect and the button rects are computed *before* the
            // window interactions below, so the hit tests and the rendering
            // share one source of truth.
            let img_rect = image_rect(panel.width(), panel.height());
            let (save_rect, load_rect, add_rect, select_rect, delete_rect, close_rect) =
                button_row(panel.width());
            let buttons = [
                save_rect, load_rect, add_rect, select_rect, delete_rect, close_rect
            ];

            // Whole-window move + edge/corner resize, driven from the
            // **raw primary-pointer state** (like `update_pan` /
            // `update_square_drag`) — *not* egui interaction claims. The old
            // claim-based triggers (`ui.interact(..., Sense::drag())` +
            // `drag_started()`) left the egui interaction system in a stale
            // "active" state after the native WM move/resize ended: the
            // terminating button release is consumed by the window manager
            // during the pointer grab and never reaches egui, so the active
            // claim swallowed the very next click on the buttons and the
            // resize bands (after a window drag/resize the first click had
            // to be repeated). Raw-pointer triggers register no claim at
            // all, so nothing is left stale and the next click works — the
            // same reason the square move/resize (also raw-pointer) was never
            // affected. One-shot on the press frame while the button is still
            // held — the same semantics `drag_started()` had. Hit test:
            // `window_action_at` (unit-tested).
            let (pressed, pos) = ui.input(|i| {
                let p = &i.pointer;
                (p.primary_pressed(), p.interact_pos())
            });
            if pressed
                && let Some(pos) = pos
                && let Some(action) = window_action_at(panel, pos, img_rect, &buttons)
            {
                match action {
                    WindowAction::StartDrag => {
                        ctx.send_viewport_cmd(egui::ViewportCommand::StartDrag);
                    }
                    WindowAction::BeginResize(dir) => {
                        ctx.send_viewport_cmd(egui::ViewportCommand::BeginResize(dir));
                    }
                }
            }

            // Resize-band hover cursor (a plain position test — no claim, so
            // it cannot leave a stale interaction): the matching resize
            // cursor when the pointer is over a band that is not covered by a
            // button (the buttons win the 16 px corner slivers that touch
            // Save / Close — the same priority the registration order gave
            // them before).
            if let Some(pos) = ui.input(|i| i.pointer.interact_pos())
                && !buttons.iter().any(|b| b.contains(pos))
                && let Some(dir) = resize_dir_at(panel, pos)
            {
                ui.ctx().set_cursor_icon(cursor_for_dir(dir));
            }

            // Add- / Delete-tool cursor (a plain position test — no claim,
            // so it cannot leave a stale interaction): a crosshair over the
            // image, outside the buttons and the resize bands, tells the
            // user a left click acts on the image — Add places a new square
            // at the cursor position, Delete removes the square under the
            // cursor.
            if (self.tool == Tool::Add || self.tool == Tool::Delete)
                && let Some(pos) = ui.input(|i| i.pointer.interact_pos())
                && img_rect.contains(pos)
                && !buttons.iter().any(|b| b.contains(pos))
                && resize_dir_at(panel, pos).is_none()
            {
                ui.ctx().set_cursor_icon(egui::CursorIcon::Crosshair);
            }

            // The SVG image with its movable squares (positioned below the
            // top button row, so it does not overlap the buttons).
            self.show_svg(ui, img_rect);

            // Top row (12 px gaps at the default 428 px width, shrinking to
            // 8 px at the minimum width): Save, Load, Add, Select, Delete,
            // Close — all y 10–38 (see `button_row`).

            // "Add" tool button (top row, between Load and Select): selects
            // the Add tool — while it is the active tool (rendered in the
            // "selected" state), a left click on the image places a new
            // square at the cursor position (see `update_add`).
            let add = round_button(ui, "add_button", add_rect, self.tool == Tool::Add, |p, c, fg| {
                p.text(
                    c,
                    egui::Align2::CENTER_CENTER,
                    "Add",
                    egui::FontId::proportional(14.0_f32),
                    fg,
                );
            });
            if add.clicked() {
                self.tool = Tool::Add;
            }
            add.on_hover_text("Add tool: left-click on the image to place a new square");

            // "Select" tool button (top row, between Add and Close): selects
            // the Select tool — the default; while it is the active tool,
            // a left press on a square moves it (center) or resizes it
            // (outline band) — grab-and-hold (see `update_square_drag`).
            let select =
                round_button(ui, "select_button", select_rect, self.tool == Tool::Select, |p, c, fg| {
                    p.text(
                        c,
                        egui::Align2::CENTER_CENTER,
                        "Select",
                        egui::FontId::proportional(14.0_f32),
                        fg,
                    );
                });
            if select.clicked() {
                self.tool = Tool::Select;
            }
            select.on_hover_text("Select tool: left-drag a square's center to move it, its edge to resize it");

            // "Delete" tool button (top row, between Select and Close):
            // selects the Delete tool — while it is the active tool, the
            // highlighted (frontmost) square under the cursor is removed
            // by a left click (see `update_delete`).
            let delete = round_button(ui, "delete_button", delete_rect, self.tool == Tool::Delete, |p, c, fg| {
                p.text(
                    c,
                    egui::Align2::CENTER_CENTER,
                    "Delete",
                    egui::FontId::proportional(14.0_f32),
                    fg,
                );
            });
            if delete.clicked() {
                self.tool = Tool::Delete;
            }
            delete.on_hover_text("Delete tool: left-click a square to remove it");

            // "Save" button (top left, mirrors the close button): saves the
            // current image (all squares, no grid, current viewBox) via a
            // native save dialog (rfd).
            let save = round_button(ui, "save_button", save_rect, false, |p, c, fg| {
                p.text(
                    c,
                    egui::Align2::CENTER_CENTER,
                    &save_label,
                    egui::FontId::proportional(14.0_f32),
                    fg,
                );
            });
            if save.clicked() {
                self.save_svg(ctx);
            }
            save.on_hover_text(save_hover);

            // "Load" button (top row, right of Save, same style as the
            // other text buttons): opens a native open dialog (rfd),
            // extracts the JSON reconstruction metadata from the chosen
            // SVG, and replaces the current image with it (the current
            // squares are discarded, the saved viewBox is restored).
            let load = round_button(ui, "load_button", load_rect, false, |p, c, fg| {
                p.text(
                    c,
                    egui::Align2::CENTER_CENTER,
                    &load_label,
                    egui::FontId::proportional(14.0_f32),
                    fg,
                );
            });
            if load.clicked() {
                self.load_svg(ctx);
            }
            load.on_hover_text(load_hover);

            // Round × button in the top-right corner (important for a borderless
            // window!). The × is drawn as two centered line segments instead of
            // a text glyph, so it is *geometrically* centered regardless of
            // font metrics. The rect is pinned to the panel's full `max_rect`
            // (a `with_layout` child ui starts at the parent's *current* layout
            // cursor and would be pushed down by earlier widgets).
            let close = round_button(ui, "close_button", close_rect, false, |p, c, fg| {
                let half = 6.0; // half the × size
                let stroke = egui::Stroke::new(2.0_f32, fg);
                // Two diagonals of the × (egui Y grows downward):
                p.line_segment(
                    [c + egui::vec2(-half, -half), c + egui::vec2(half, half)],
                    stroke,
                );
                p.line_segment(
                    [c + egui::vec2(half, -half), c + egui::vec2(-half, half)],
                    stroke,
                );
            });
            if close.clicked() {
                ctx.send_viewport_cmd(egui::ViewportCommand::Close);
            }
            close.on_hover_text("Close");
        });
    }
}

impl App {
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
    /// view changes (pan/zoom/reset), a square is added/moved/resized, or
    /// the hover highlight changed (`content_dirty`), or the window size
    /// changes.
    fn show_svg(&mut self, ui: &mut egui::Ui, img: egui::Rect) {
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
        let raster = egui::vec2(img.width() * 2.0_f32, img.height() * 2.0_f32);
        let region = self.view;

        // Re-rasterize only when the view changed (pan/zoom/reset) since the
        // last raster, the SVG content changed (a square was added/moved),
        // the raster size changed (window resized), or on the first frame
        // / after an error.
        let needs_render = self.svg_texture.is_none()
            || !view_inside(self.view, self.rendered)
            || (self.tex_size.x - raster.x).abs() > 0.5_f32
            || (self.tex_size.y - raster.y).abs() > 0.5_f32
            || self.content_dirty;
        if needs_render {
            // Free the old GPU texture before uploading the new one.
            self.svg_texture = None;
            let svg = build_svg(&self.squares, region, raster, true, self.hint, false); // grid + hover hint on-screen, no metadata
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
                    let u0 = (self.view[0] - self.rendered[0]) / self.rendered[2];
                    let v0 = (self.view[1] - self.rendered[1]) / self.rendered[3];
                    let u1 = (self.view[0] + self.view[2] - self.rendered[0]) / self.rendered[2];
                    let v1 = (self.view[1] + self.view[3] - self.rendered[1]) / self.rendered[3];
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
                    // *after* the window-drag claim (so it wins there) and
                    // *before* the buttons (so they win over it). This blocks
                    // window-drag over the image and provides hover, zoom,
                    // and double-click; moving squares (left-drag) and panning
                    // (right-drag) are driven from raw pointer state below.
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
                            let scale_x = img_rect.width() / self.view[2];
                            let scale_y = img_rect.height() / self.view[3];
                            // Anchor on the raw pointer position, which is
                            // available even while the primary button is stuck
                            // "held" (`canvas.hover_pos()` needs `hovered()`).
                            let anchor = ui
                                .input(|i| i.pointer.interact_pos())
                                .unwrap_or(img_rect.center());
                            // The SVG point under the cursor must stay under it:
                            let anchor_view = egui::pos2(
                                self.view[0] + (anchor.x - img_rect.min.x) / scale_x,
                                self.view[1] + (anchor.y - img_rect.min.y) / scale_y,
                            );
                            // The zoom limits are per image aspect, so that
                            // *both* view dimensions stay inside
                            // MIN_VIEW..=MAX_VIEW (see `view_width_limits`):
                            let (min_w, max_w) = view_width_limits(aspect);
                            let new_w = clampf(self.view[2] * zoom, min_w, max_w);
                            let new_h = new_w * aspect;
                            self.view[0] =
                                anchor_view.x - (anchor.x - img_rect.min.x) * (new_w / img_rect.width());
                            self.view[1] =
                                anchor_view.y - (anchor.y - img_rect.min.y) * (new_h / img_rect.height());
                            self.view[2] = new_w;
                            self.view[3] = new_h;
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
    /// [`clamp_view`]), so the image can never be dragged out of the region
    /// where squares can be placed — at maximum zoom-out the whole region is
    /// visible and panning is a no-op.
    fn update_pan(&mut self, ui: &mut egui::Ui, img_rect: egui::Rect) {
        let (pressed, released, pos, delta) = ui.input(|i| {
            let p = &i.pointer;
            (
                p.secondary_pressed(),
                p.secondary_released(),
                p.interact_pos(),
                p.delta(),
            )
        });
        if pressed && pos.is_some_and(|p| img_rect.contains(p)) {
            self.panning = true;
        }
        if released {
            self.panning = false;
        }
        if self.panning {
            // Points per SVG unit at the current zoom; move the viewBox
            // against the pointer.
            let scale = img_rect.width() / self.view[2];
            self.view[0] -= delta.x / scale;
            self.view[1] -= delta.y / scale;
            // The pan is limited to the placeable region (see `clamp_view`).
            self.view = clamp_view(self.view);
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
    ///   `hint` passed to [`build_svg`]), so the user sees what a left
    ///   press will do; nothing is drawn with egui.
    ///
    /// The squares themselves are `<rect>`s inside the SVG (see
    /// [`build_svg`]) — nothing is drawn with egui. The drag is driven
    /// directly from the primary pointer state, exactly like the right-drag
    /// pan in [`update_pan`] (egui's per-frame interaction claims proved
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
    fn update_square_drag(&mut self, ui: &mut egui::Ui, img_rect: egui::Rect) {
        // The Select tool owns the left-drag move/resize: in the Add and
        // Delete tools a left click places or removes a square instead
        // (`update_add` / `update_delete`), so drop any in-flight grab and
        // the hover hint (they would keep a misleading highlight).
        // Defensive — a tool switch needs a button click, which needs the
        // button released first.
        if self.tool != Tool::Select {
            self.dragged = None;
            self.resize_anchor = None;
            self.resize_dir = None;
            if self.hint.is_some() {
                self.hint = None;
                self.content_dirty = true;
            }
            return;
        }
        let (pressed, released, pos, delta) = ui.input(|i| {
            let p = &i.pointer;
            (
                p.primary_pressed(),
                p.primary_released(),
                p.interact_pos(),
                p.delta(),
            )
        });

        // A held grab follows the pointer (even if the pointer leaves the
        // square or the image — like egui's drag capture).
        if let Some((id, zone)) = self.dragged {
            if zone.is_edge() && !released {
                // Resize: the shape anchored at the fixed side(s) extends
                // in its grab direction to the pointer's SVG position
                // (points per SVG unit at the current zoom).
                if let (Some(anchor), Some(dir), Some(pos)) =
                    (self.resize_anchor, self.resize_dir, pos)
                {
                    let scale = img_rect.width() / self.view[2];
                    let grab = egui::pos2(
                        self.view[0] + (pos.x - img_rect.min.x) / scale,
                        self.view[1] + (pos.y - img_rect.min.y) / scale,
                    );
                    if let Some(sq) = self.squares.iter_mut().find(|s| s.id == id) {
                        resize_square(sq, anchor, dir, zone, grab, self.view);
                    }
                    // The SVG content changed → re-rasterize on the next frame.
                    self.content_dirty = true;
                }
            } else if !zone.is_edge()
                && (delta.x != 0.0_f32 || delta.y != 0.0_f32)
                && let Some(sq) = self.squares.iter_mut().find(|s| s.id == id)
            {
                // Move: the grabbed square follows the pointer delta
                // (points per SVG unit at the current zoom).
                let scale = img_rect.width() / self.view[2];
                sq.center += delta / scale;
                // Keep the square inside the visible image (the current
                // view); if it is larger than the view on an axis it
                // stays flush with that view edge. `max`/`min` instead of
                // `clamp` (which would panic when the rect is bigger than
                // the view).
                let [vx, vy, vw, vh] = self.view;
                let half = egui::vec2(sq.size.x, sq.size.y) / 2.0_f32;
                sq.center.x = sq.center.x.max(vx + half.x).min(vx + vw - half.x);
                sq.center.y = sq.center.y.max(vy + half.y).min(vy + vh - half.y);
                // The SVG content changed → re-rasterize on the next frame.
                self.content_dirty = true;
            }
        }

        // Release drops the grab (after the final state above was applied).
        if released {
            self.dragged = None;
            self.resize_anchor = None;
            self.resize_dir = None;
        }

        // A left press grabs the frontmost square under the pointer — its
        // center (move) or outline band (resize).
        if pressed && let Some(pos) = pos {
            for sq in self.squares.iter().rev() {
                let sq_rect = sq_screen_rect(self.view, sq, img_rect);
                let band = egui::vec2(
                    EDGE_BAND_PX.min(sq_rect.width() * 0.25_f32),
                    EDGE_BAND_PX.min(sq_rect.height() * 0.25_f32),
                );
                if let Some(zone) = hit_zone(sq_rect, pos, band) {
                    self.dragged = Some((sq.id, zone));
                    if zone.is_edge() {
                        // Per axis, the side opposite the grab point stays
                        // fixed; the grabbed edge extends from it.
                        let scale = img_rect.width() / self.view[2]; // points per SVG unit
                        let grab = egui::pos2(
                            self.view[0] + (pos.x - img_rect.min.x) / scale,
                            self.view[1] + (pos.y - img_rect.min.y) / scale,
                        );
                        let (anchor, dir) = anchor_and_dir(sq, grab);
                        self.resize_anchor = Some(anchor);
                        self.resize_dir = Some(dir);
                    } else {
                        self.resize_anchor = None;
                        self.resize_dir = None;
                    }
                    break;
                }
            }
        }

        // Hover highlight (screen aid): the frontmost square under the
        // pointer with its zone — or the square being grabbed, so the
        // highlight stays on it while a drag is held. Only the SVG changes
        // (the hint is passed to `build_svg`); the re-raster happens only
        // when the hint actually changes.
        let hint = self.dragged.or_else(|| {
            pos.and_then(|pos| {
                for sq in self.squares.iter().rev() {
                    let sq_rect = sq_screen_rect(self.view, sq, img_rect);
                    let band = egui::vec2(
                        EDGE_BAND_PX.min(sq_rect.width() * 0.25_f32),
                        EDGE_BAND_PX.min(sq_rect.height() * 0.25_f32),
                    );
                    if let Some(zone) = hit_zone(sq_rect, pos, band) {
                        return Some((sq.id, zone));
                    }
                }
                None
            })
        });
        if hint != self.hint {
            self.hint = hint;
            self.content_dirty = true;
        }
    }

    /// Interact with the image with the **left** mouse button while the
    /// **Add** tool is active: a click on the image places a new square
    /// centered at the cursor position (the cursor's screen point
    /// converted to SVG units with the current view; the square is a new
    /// `<rect>` inside the SVG — see `add_square_at`, nothing is drawn
    /// with egui).
    ///
    /// Driven from the raw primary-pointer state, exactly like the
    /// Select-tool drag in [`update_square_drag`] and the right-drag pan
    /// in [`update_pan`] — one-shot on the press frame, no egui claim —
    /// so it cannot leave a stale interaction behind.
    fn update_add(&mut self, ui: &mut egui::Ui, img_rect: egui::Rect) {
        if self.tool != Tool::Add {
            return;
        }
        let (pressed, pos) = ui.input(|i| {
            let p = &i.pointer;
            (p.primary_pressed(), p.interact_pos())
        });
        if pressed && let Some(pos) = pos && img_rect.contains(pos) {
            // Cursor screen point → SVG units at the current view (the
            // same mapping `update_square_drag` uses for its hit test).
            let scale = img_rect.width() / self.view[2];
            let center = egui::pos2(
                self.view[0] + (pos.x - img_rect.min.x) / scale,
                self.view[1] + (pos.y - img_rect.min.y) / scale,
            );
            self.add_square_at(center);
        }
    }

    /// Interact with the image with the **left** mouse button while the
    /// **Delete** tool is active: a click on a square removes it (the
    /// frontmost square under the cursor — the one the hover hint
    /// highlights, the same target the Select tool would grab); a click on
    /// empty image space does nothing.
    ///
    /// Driven from the raw primary-pointer state, exactly like the Add tool
    /// in [`update_add`] and the right-drag pan in [`update_pan`] — one-shot
    /// on the press frame, no egui claim — so it cannot leave a stale
    /// interaction behind. The hover hint is the same SVG screen aid as in
    /// the Select tool (`App::hint`), so the user sees which square a left
    /// click would remove; the hint is cleared after a successful delete.
    fn update_delete(&mut self, ui: &mut egui::Ui, img_rect: egui::Rect) {
        if self.tool != Tool::Delete {
            return;
        }
        let (pressed, pos) = ui.input(|i| {
            let p = &i.pointer;
            (p.primary_pressed(), p.interact_pos())
        });
        // The square under the pointer (frontmost first) and its zone — the
        // same hit test the Select tool's drag uses; only the id matters
        // for a delete. Guarded to the image rect (a square partly outside
        // the view would otherwise highlight invisibly).
        let hit = pos.and_then(|pos| {
            if !img_rect.contains(pos) {
                return None;
            }
            for sq in self.squares.iter().rev() {
                let sq_rect = sq_screen_rect(self.view, sq, img_rect);
                let band = egui::vec2(
                    EDGE_BAND_PX.min(sq_rect.width() * 0.25_f32),
                    EDGE_BAND_PX.min(sq_rect.height() * 0.25_f32),
                );
                if let Some(zone) = hit_zone(sq_rect, pos, band) {
                    return Some((sq.id, zone));
                }
            }
            None
        });
        if hit != self.hint {
            self.hint = hit;
            self.content_dirty = true;
        }
        if pressed && let Some((id, _)) = hit {
            self.squares.retain(|s| s.id != id);
            self.hint = None;
            self.content_dirty = true;
        }
    }

    /// Save the current image (all squares on a transparent background,
    /// current `viewBox`) as an SVG file.
    ///
    /// The destination is picked in a native save dialog (rfd); the file is
    /// the same dynamically generated SVG the app renders, minus the
    /// on-screen grid (the grid is a screen aid only), with the `viewBox`
    /// and raster size swapped to the current view, so it shows exactly what
    /// is on screen (zoom/pan included). It also carries a `<metadata>`
    /// element with a JSON document — position, size and style of every
    /// rectangle plus the viewBox — enough to reconstruct the image.
    /// The outcome is reported briefly on the Save button (`save_feedback`).
    fn save_svg(&mut self, ctx: &egui::Context) {
        let now = ctx.input(|i| i.time);

        // Same image rect as the on-screen image (see `image_rect`),
        // rasterized at 2× — the same convention as the displayed image.
        let screen = ctx.screen_rect();
        let img = image_rect(screen.width(), screen.height());
        let pixel_size = egui::vec2(img.width() * 2.0_f32, img.height() * 2.0_f32);
        // No grid and no hover hint in the saved file — both are screen
        // aids — but with the reconstruction metadata (`with_metadata`):
        // the position/size/style of every rectangle, as JSON in a
        // `<metadata>` element (see [`svg_metadata`]).
        let svg = build_svg(&self.squares, self.view, pixel_size, false, None, true);

        // Native "Save as" dialog (blocks until the user picks a path or
        // cancels; `None` = cancelled → nothing to do).
        let path = match rfd::FileDialog::new()
            .set_title("Save SVG image")
            .set_file_name("squares.svg")
            .save_file()
        {
            Some(path) => path,
            None => return,
        };

        match std::fs::write(&path, svg) {
            Ok(()) => self.save_feedback =
                Some((now, true, format!("Saved to {}", path.display()))),
            Err(err) => self.save_feedback = Some((now, false, format!("Save failed: {err}"))),
        }
    }

    /// Load a saved SVG image and make it the current session image.
    ///
    /// The source is picked in a native open dialog (rfd); the file's
    /// `<metadata>` element (the JSON document written by [`save_svg`],
    /// see [`svg_metadata`]) is parsed and the current image is
    /// **replaced** by it: the current squares are discarded, every
    /// rectangle comes back with its position, size and color, the saved
    /// `viewBox` is restored (clamped into the zoom/placement limits), and
    /// the texture is rebuilt on the next frame (`content_dirty`). Files
    /// without a parseable metadata element are rejected. The outcome is
    /// reported briefly on the Load button (`load_feedback`).
    fn load_svg(&mut self, ctx: &egui::Context) {
        let now = ctx.input(|i| i.time);

        // Native "Open" dialog (blocks until the user picks a file or
        // cancels; `None` = cancelled → nothing to do).
        let path = match rfd::FileDialog::new()
            .set_title("Load SVG image")
            .set_file_name("squares.svg")
            .pick_file()
        {
            Some(path) => path,
            None => return,
        };

        match std::fs::read_to_string(&path)
            .map_err(|err| format!("cannot read file: {err}"))
            .and_then(|svg| {
                parse_saved_svg(&svg)
                    .map_err(|err| format!("no usable metadata in {}: {err}", path.display()))
            }) {
            Ok((squares, view)) => {
                // Replace the current image wholesale (the old squares are
                // discarded) and restore the saved view; the texture is
                // rebuilt on the next frame.
                self.squares = squares;
                self.view = view;
                self.next_id = self.squares.len() as u32 + 1;
                // Drop any in-flight interaction (the ids changed) and the
                // stale hover hint.
                self.dragged = None;
                self.resize_anchor = None;
                self.resize_dir = None;
                self.hint = None;
                self.content_dirty = true;
                self.load_feedback = Some((
                    now,
                    true,
                    format!(
                        "Loaded {} rectangle(s) from {}",
                        self.squares.len(),
                        path.display()
                    ),
                ));
            }
            Err(err) => self.load_feedback = Some((now, false, err)),
        }
    }
}

fn main() -> eframe::Result<()> {
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_decorations(false) // borderless window (no title bar)
            .with_transparent(true) // transparent pixels for the rounded corners
            .with_inner_size([428.0, 464.0])
            .with_min_inner_size([WIN_MIN_WIDTH, WIN_MIN_HEIGHT]), // WM-enforced lower bound during the edge-resize
        ..Default::default()
    };
    eframe::run_native(
        "Squares",
        options,
        Box::new(|cc| Ok(Box::new(App::new(cc)))),
    )
}
