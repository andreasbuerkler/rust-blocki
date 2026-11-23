use eframe::egui;

/// Size of the SVG image space: the reset viewBox is `0 0 160 160`.
const IMG_SIZE: f32 = 160.0_f32;

/// View-size (zoom) limits in SVG units: the view is always at least
/// `MIN_VIEW` and at most `MAX_VIEW` wide/tall. `MAX_VIEW` is also the
/// largest a rectangle can get (a resize is limited to the view).
const MIN_VIEW: f32 = 20.0_f32;
const MAX_VIEW: f32 = 640.0_f32;

/// The region where rectangles can be placed: a `MAX_VIEW`×`MAX_VIEW`
/// square centered on the `IMG_SIZE`×`IMG_SIZE` canvas, i.e.
/// `[WORLD_MIN, WORLD_MAX]²` (`[-240, 400]²`). The view must stay
/// entirely inside this region at any zoom — that limits right-drag
/// panning (and zooming) to the placeable region: zoomed out to
/// `MAX_VIEW` the whole region is visible and panning is a no-op;
/// zoomed in, the view can slide inside it.
const WORLD_MIN: f32 = IMG_SIZE / 2.0 - MAX_VIEW / 2.0; // -240
const WORLD_MAX: f32 = IMG_SIZE / 2.0 + MAX_VIEW / 2.0; // 400

/// A square drawn as a `<rect>` inside the dynamically generated SVG image.
///
/// New squares are added as true squares (equal width and height); an
/// edge/corner drag can then stretch them into a rectangle — `size`
/// carries independent width and height.
///
/// The square is **not** an egui widget and **not** drawn with the egui
/// painter: it only exists in the SVG string (see [`build_svg`]), and its
/// pixels come from that string being rasterized (resvg) into the shared
/// texture. The app only hit-tests the square's screen rect against a
/// center/outline-band zone (no egui interaction claim, no pixels, no
/// layout space) so — with the Select tool active — a left press on the
/// center moves it and a left press on the outline band resizes it (see
/// [`hit_zone`]).
struct Square {
    /// Stable id (identifies the square while it is being dragged).
    id: u32,
    /// Center in SVG units (image space — the canvas is `0..160`, but a
    /// square may also live anywhere in the visible view, which can
    /// extend beyond the canvas when zoomed/panned out).
    center: egui::Pos2,
    /// Width and height in SVG units (independent — a resize can stretch
    /// the square into a rectangle).
    size: egui::Vec2,
    color: egui::Color32,
}

impl Square {
    /// The square's rect in SVG units.
    fn rect(&self) -> egui::Rect {
        egui::Rect::from_center_size(self.center, self.size)
    }
}

/// Which part of a square the pointer is over (screen space): its center
/// (a left press *moves* the square) or the band around its outline
/// (a left press *resizes* it).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Zone {
    /// Inside the square, away from the outline.
    Center,
    /// Near a vertical edge (left or right side).
    EdgeX,
    /// Near a horizontal edge (top or bottom side).
    EdgeY,
    /// Near a corner.
    Corner,
}

impl Zone {
    /// `true` for the outline-band zones (a left press resizes the square).
    fn is_edge(self) -> bool {
        !matches!(self, Zone::Center)
    }
}

/// The active left-mouse tool over the image (selected with the Add / Select
/// buttons in the top row):
///
/// - [`Tool::Select`] (the default): a left press on a square's center
///   moves it, on its outline band resizes it (grab-and-hold, see
///   `update_square_drag`).
/// - [`Tool::Add`]: a left click on the image places a new square at the
///   cursor position (see `update_add`).
/// - [`Tool::Delete`]: a left click on the image removes the highlighted
///   (frontmost) square under the cursor (see `update_delete`).
///
/// The tool only changes what the left button does over the image — the
/// buttons, the right-drag pan, the wheel zoom and the window move/resize
/// behave the same in every tool.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Tool {
    /// Select & manipulate squares: left-drag the center (move) or the
    /// outline band (resize).
    Select,
    /// Place new squares: a left click on the image adds a square at the
    /// cursor position.
    Add,
    /// Remove squares: a left click on the image deletes the square under
    /// the cursor.
    Delete,
}

/// Minimum width/height of a square (or rectangle) in SVG units: a resize
/// never shrinks a side below this.
const MIN_SIDE: f32 = 4.0_f32;
/// On-screen width (px) of the outline band of a square: a left press
/// inside the band resizes the square, one in the center moves it. The
/// band is capped per axis at a quarter of the square's on-screen size in
/// that axis, so even a small square keeps a usable center.
const EDGE_BAND_PX: f32 = 6.0_f32;
/// Square outline (stroke), default: a subtle dark line.
const STROKE_DEFAULT: (u8, u8, u8) = (71, 85, 105); // #475569
/// Square outline when the outline band is hovered / being resized:
/// clearly darker (and thicker), so a left press there reads as "resize".
const STROKE_EDGE_HOVER: (u8, u8, u8) = (15, 23, 42); // #0f172a
/// Square fill when the center is hovered / being moved: a strong
/// highlight, so a left press there reads as "move".
const FILL_CENTER_HOVER: (u8, u8, u8) = (37, 99, 235); // #2563eb
/// Corner radius of every `<rect>` (SVG units) — shared by the rendered
/// rect and the saved-file metadata (one source of truth).
const RX: f32 = 3.0_f32;
/// Default outline width of a square (SVG units).
const STROKE_WIDTH: f32 = 0.8_f32;
/// Grab zone (px) along each edge of the window: a left press starting in
/// these bands resizes the window natively in that direction (see
/// `resize_dir_at` and `window_action_at`).
const RESIZE_EDGE_PX: f32 = 8.0_f32;
/// Grab zone (px, square) at each corner of the window; wins over the
/// edge bands in the overlap.
const RESIZE_CORNER_PX: f32 = 16.0_f32;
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

/// Top-row button layout for a window of the given width (panel-relative
/// x, all y 10–38): five 64 px text buttons (Save, Load, Add, Select,
/// Delete) plus the 28 px Close button, 10 px outer margins, equal gaps —
/// the gap is computed from the width and shrinks to 8 px at the minimum
/// window width (`WIN_MIN_WIDTH`). At the default 428 px width this is
/// Save 10–74, Load 86–150, Add 162–226, Select 238–302, Delete 314–378,
/// Close 390–418 (12 px gaps).
fn button_row(
    width: f32,
) -> (egui::Rect, egui::Rect, egui::Rect, egui::Rect, egui::Rect, egui::Rect) {
    const BTN: f32 = 64.0_f32;
    const CLOSE: f32 = 28.0_f32;
    const MARGIN: f32 = 10.0_f32;
    const MIN_GAP: f32 = 8.0_f32;
    let gap = ((width - 2.0_f32 * MARGIN - (5.0_f32 * BTN + CLOSE)) / 5.0_f32).max(MIN_GAP);
    let rect = |x: f32, w: f32| {
        egui::Rect::from_min_max(egui::pos2(x, 10.0_f32), egui::pos2(x + w, 38.0_f32))
    };
    let x_save = MARGIN;
    let x_load = x_save + BTN + gap;
    let x_add = x_load + BTN + gap;
    let x_select = x_add + BTN + gap;
    let x_delete = x_select + BTN + gap;
    let x_close = width - MARGIN - CLOSE;
    (
        rect(x_save, BTN),
        rect(x_load, BTN),
        rect(x_add, BTN),
        rect(x_select, BTN),
        rect(x_delete, BTN),
        rect(x_close, CLOSE),
    )
}

/// On-screen rect (px) of the SVG image for a window of the given size:
/// 10 px margin on the left and right, below the 48 px button row, and
/// 8 px above the bottom border — `(10, 48)` to `(width − 10, height − 8)`,
/// with each dimension floored at 10 px. The image is therefore
/// *rectangular* — it follows the window's shape (no more square). At
/// the default 428×464 window it is 408×408 (bottom edge y 456, all four
/// corners inside the rounded window).
fn image_rect(width: f32, height: f32) -> egui::Rect {
    let w = (width - 20.0_f32).max(10.0_f32);
    let h = (height - 56.0_f32).max(10.0_f32);
    egui::Rect::from_min_max(
        egui::pos2(10.0_f32, 48.0_f32),
        egui::pos2(10.0_f32 + w, 48.0_f32 + h),
    )
}

/// `x` clamped to `[lo, hi]` without the panic `clamp` causes when the
/// bounds cross — which the per-aspect zoom limits (`view_width_limits`)
/// can do for extreme image aspects (wider than 32:1 or taller, where no
/// width satisfies both dimensions' limits at once). Then the result is
/// the closer bound (`x` itself when exactly halfway).
fn clampf(x: f32, lo: f32, hi: f32) -> f32 {
    if lo <= hi {
        x.clamp(lo, hi)
    } else {
        let d_lo = (x - lo).abs();
        let d_hi = (x - hi).abs();
        if d_lo < d_hi {
            lo
        } else if d_hi < d_lo {
            hi
        } else {
            x
        }
    }
}

/// Width limits of the view for an image aspect `a = img_h / img_w`.
///
/// The view always keeps the image's aspect ratio (uniform scale, no
/// distortion — see `fit_view_aspect`), so the zoom limits
/// `[MIN_VIEW, MAX_VIEW]` apply to *both* dimensions: with `w = view_w`
/// and `h = view_w · a`, we need `w ≥ MIN_VIEW` and `w·a ≥ MIN_VIEW`
/// (→ `w ≥ MIN_VIEW / a`) and `w ≤ MAX_VIEW` and `w·a ≤ MAX_VIEW`
/// (→ `w ≤ MAX_VIEW / a`). For `a = 1` this is exactly
/// `[MIN_VIEW, MAX_VIEW]` (the legacy behavior).
fn view_width_limits(a: f32) -> (f32, f32) {
    (MIN_VIEW.max(MIN_VIEW / a), MAX_VIEW.min(MAX_VIEW / a))
}

/// Enforce the aspect invariant: the view keeps the image area's aspect
/// ratio `a = img_h / img_w`, so the scale is uniform (a square in SVG
/// space renders as a square on screen — no distortion).
///
/// A window resize keeps the **zoom level** (SVG units per pixel)
/// constant: the view width scales with the relative change of the image
/// width, `w' = w · (W'/W)`, and the height follows the aspect,
/// `h' = w'·a` — since the old view was fitted to the old image aspect,
/// that also equals `h·(H'/H)`, so both axes keep the same scale. The
/// view's center is preserved. With `old_img == new_img` (no resize —
/// e.g. a freshly loaded view being aspect-corrected) the ratio is 1, so
/// this is a pure aspect fit with the zoom level unchanged, and it is a
/// no-op on an already-fitted view — safe to run every frame (the
/// caller's tolerance guards against floating-point noise). `old_img` is
/// the previous frame's image size (`App::img_size`); a degenerate
/// `old_img` (first frame) also means ratio 1. The width is clamped to
/// the per-aspect zoom limits (see [`view_width_limits`]) so both
/// dimensions stay inside `[MIN_VIEW, MAX_VIEW]`, and the view is
/// clamped into the placeable region (see [`clamp_view`]).
fn fit_view_aspect(view: [f32; 4], a: f32, old_img: egui::Vec2, new_img: egui::Vec2) -> [f32; 4] {
    let (min_w, max_w) = view_width_limits(a);
    let ratio = if old_img.x > 0.0_f32 { new_img.x / old_img.x } else { 1.0_f32 };
    let w = clampf(view[2] * ratio, min_w, max_w);
    let h = w * a;
    let cx = view[0] + view[2] / 2.0_f32;
    let cy = view[1] + view[3] / 2.0_f32;
    clamp_view([cx - w / 2.0_f32, cy - h / 2.0_f32, w, h])
}

/// Whether the view needs a re-fit (the aspect invariant in `show_svg`):
/// the image area's size changed by more than `0.5` px, or the view's
/// aspect no longer matches the image's aspect (within `1e-3` relative).
/// Both tolerances keep ordinary frames — no resize, already fitted — a
/// no-op (naive inequalities would chase floating-point/sub-pixel noise).
fn needs_refit(view: [f32; 4], aspect: f32, old_img: egui::Vec2, new_img: egui::Vec2) -> bool {
    let size_changed = (new_img.x - old_img.x).abs() > 0.5_f32
        || (new_img.y - old_img.y).abs() > 0.5_f32;
    let aspect_wrong = (view[3] / view[2] - aspect).abs() > aspect * 1.0e-3_f32;
    size_changed || aspect_wrong
}

/// The reset view (double-click) for an image aspect `a = img_h / img_w`:
/// the whole 160×160 canvas, centered on (80, 80), as large as the zoom
/// limits allow — `w = min(max(160, 160/a), max_w)`, `h = w·a`, clamped
/// into the placeable region. For `a = 1` this is exactly the legacy
/// `0 0 160 160`; a wider image shows the canvas with horizontal margin,
/// a taller one with vertical margin.
fn reset_view(a: f32) -> [f32; 4] {
    let (_min_w, max_w) = view_width_limits(a);
    let w = IMG_SIZE.max(IMG_SIZE / a).min(max_w);
    let h = w * a;
    let center = IMG_SIZE / 2.0_f32;
    clamp_view([center - w / 2.0_f32, center - h / 2.0_f32, w, h])
}

/// The window-edge/corner resize direction (if any) a point inside the
/// panel belongs to: 16 px squares at the four corners win over the 8 px
/// edge bands (see `RESIZE_EDGE_PX` / `RESIZE_CORNER_PX`); `None` in the
/// interior content area.
fn resize_dir_at(panel: egui::Rect, pos: egui::Pos2) -> Option<egui::ResizeDirection> {
    let dx0 = pos.x - panel.min.x;
    let dy0 = pos.y - panel.min.y;
    let dx1 = panel.max.x - pos.x;
    let dy1 = panel.max.y - pos.y;
    // Corners (16 px) win over the edge bands (8 px):
    if dx0 <= RESIZE_CORNER_PX && dy0 <= RESIZE_CORNER_PX {
        return Some(egui::ResizeDirection::NorthWest);
    }
    if dx1 <= RESIZE_CORNER_PX && dy0 <= RESIZE_CORNER_PX {
        return Some(egui::ResizeDirection::NorthEast);
    }
    if dx0 <= RESIZE_CORNER_PX && dy1 <= RESIZE_CORNER_PX {
        return Some(egui::ResizeDirection::SouthWest);
    }
    if dx1 <= RESIZE_CORNER_PX && dy1 <= RESIZE_CORNER_PX {
        return Some(egui::ResizeDirection::SouthEast);
    }
    if dy0 <= RESIZE_EDGE_PX {
        return Some(egui::ResizeDirection::North);
    }
    if dy1 <= RESIZE_EDGE_PX {
        return Some(egui::ResizeDirection::South);
    }
    if dx0 <= RESIZE_EDGE_PX {
        return Some(egui::ResizeDirection::West);
    }
    if dx1 <= RESIZE_EDGE_PX {
        return Some(egui::ResizeDirection::East);
    }
    None
}

/// The window interaction a left press in the empty space or a resize band
/// starts (see [`window_action_at`]): a native window move or a native
/// edge/corner resize.
#[derive(Debug, PartialEq)]
enum WindowAction {
    /// Move the whole window (native `ViewportCommand::StartDrag`).
    StartDrag,
    /// Resize the window natively in the given direction
    /// (`ViewportCommand::BeginResize`).
    BeginResize(egui::ResizeDirection),
}

/// The window interaction (if any) a **left press** at `pos` starts:
///
/// - a press in a **resize band** (8 px edge / 16 px corner, see
///   [`resize_dir_at`]) that is not covered by a button → a native resize
///   in that direction;
/// - a press in the **empty space** (not over a button, a resize band, or
///   the image) → a native window move;
/// - a press over a **button** or the **image** → `None` (the button or
///   the image handles it).
///
/// Priority: buttons > resize bands > image > window move. This is a pure
/// function (unit-tested) so the runtime and the tests share one source of
/// truth for the window-interaction hit test — the same convention the
/// claim-based registration order used to express implicitly (last =
/// topmost).
fn window_action_at(
    panel: egui::Rect,
    pos: egui::Pos2,
    img_rect: egui::Rect,
    buttons: &[egui::Rect],
) -> Option<WindowAction> {
    if !panel.contains(pos) {
        return None;
    }
    let in_button = buttons.iter().any(|b| b.contains(pos));
    if in_button {
        return None;
    }
    if let Some(dir) = resize_dir_at(panel, pos) {
        return Some(WindowAction::BeginResize(dir));
    }
    if img_rect.contains(pos) {
        return None;
    }
    Some(WindowAction::StartDrag)
}

/// The resize cursor icon matching a resize direction (for the band hover
/// cursor).
fn cursor_for_dir(dir: egui::ResizeDirection) -> egui::CursorIcon {
    match dir {
        egui::ResizeDirection::North => egui::CursorIcon::ResizeNorth,
        egui::ResizeDirection::South => egui::CursorIcon::ResizeSouth,
        egui::ResizeDirection::East => egui::CursorIcon::ResizeEast,
        egui::ResizeDirection::West => egui::CursorIcon::ResizeWest,
        egui::ResizeDirection::NorthEast => egui::CursorIcon::ResizeNorthEast,
        egui::ResizeDirection::NorthWest => egui::CursorIcon::ResizeNorthWest,
        egui::ResizeDirection::SouthEast => egui::CursorIcon::ResizeSouthEast,
        egui::ResizeDirection::SouthWest => egui::CursorIcon::ResizeSouthWest,
    }
}

/// Draw a round button (the style shared by Save / Load / Add / Select /
/// Delete / Close) and return its response.
///
/// `active` renders the "selected" state (used by the Add / Select /
/// Delete tool buttons so the active tool stays visibly selected): a solid
/// accent
/// background (slightly brighter on hover) with white text — distinct
/// from the plain hover highlight (gray → light blue) the other buttons
/// use.
///
/// The buttons are `ui.interact` claims over fixed rects — not layout
/// widgets — so nothing shifts when they are used. The sense is
/// click*and*drag (not click-only), so a drag starting on a button is
/// captured by the button itself and does not fall through to the
/// window-drag claim (a click-only widget on top of a drag-only widget would
/// report *both*: click to the button and drag to the window, which would
/// start a native window drag while trying to click the button).
fn round_button(
    ui: &mut egui::Ui,
    id: &str,
    rect: egui::Rect,
    active: bool,
    draw: impl FnOnce(&egui::Painter, egui::Pos2, egui::Color32),
) -> egui::Response {
    let response = ui.interact(rect, egui::Id::new(id), egui::Sense::click_and_drag());
    // Highlight from a geometric hit test (`contains_pointer`) rather than
    // `hovered`: after a native window move/resize the button release is
    // consumed by the window manager during the pointer grab and never
    // reaches egui, so the primary button stays stuck "held". While that
    // stale state lasts, `hovered` is empty (egui believes a click/drag is
    // active) — which kills both the button highlight *and* the canvas
    // zoom (gated on the same `hovered`) until the next real click clears
    // it. `contains_pointer` stays true whenever the pointer is over the
    // button, so it is immune to the stale state. Clicks still work via
    // `response.clicked()`, which is driven by the click event, not hover.
    let hovered = response.contains_pointer();
    // Palette: the active (selected) tool button gets a solid accent
    // background (slightly brighter on hover) with white text; the other
    // buttons are gray with a light-blue hover highlight (white on hover).
    let bg = if active {
        if hovered {
            egui::Color32::from_rgb(56, 130, 240)
        } else {
            egui::Color32::from_rgb(37, 99, 235)
        }
    } else if hovered {
        egui::Color32::from_rgb(100, 160, 255)
    } else {
        egui::Color32::from_gray(70)
    };
    let fg = if active || hovered {
        egui::Color32::WHITE
    } else {
        egui::Color32::from_gray(230)
    };
    ui.painter().rect_filled(rect, egui::Rounding::same(99.0), bg); // fully round
    draw(ui.painter(), rect.center(), fg);
    response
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

/// The square's on-screen rect at the current zoom: its SVG rect mapped
/// into `img_rect`. (Built from min/max — `from_center_size` with a
/// top-left point as the "center" would shift the rect up-left by half
/// the square.)
fn sq_screen_rect(view: [f32; 4], sq: &Square, img_rect: egui::Rect) -> egui::Rect {
    let scale = img_rect.width() / view[2]; // points per SVG unit
    let r = sq.rect();
    let min = img_rect.left_top()
        + egui::vec2((r.min.x - view[0]) * scale, (r.min.y - view[1]) * scale);
    egui::Rect::from_min_max(min, min + egui::vec2(r.width() * scale, r.height() * scale))
}

/// Which zone of `rect` (screen space) contains `pos`, or `None` when the
/// pointer is outside the square: the center (a left press moves the
/// square) or the band of `band.x` px around the left/right outline and
/// `band.y` px around the top/bottom outline (a left press resizes it).
/// Corners count as the outline band.
fn hit_zone(rect: egui::Rect, pos: egui::Pos2, band: egui::Vec2) -> Option<Zone> {
    if !rect.contains(pos) {
        return None;
    }
    let near_v = pos.x <= rect.min.x + band.x || pos.x >= rect.max.x - band.x;
    let near_h = pos.y <= rect.min.y + band.y || pos.y >= rect.max.y - band.y;
    Some(match (near_v, near_h) {
        (false, false) => Zone::Center,
        (true, true) => Zone::Corner,
        (true, false) => Zone::EdgeX,
        (false, true) => Zone::EdgeY,
    })
}

/// The fixed anchor + per-axis direction of an outline-band resize of `sq`
/// when the grab point (SVG units) is on the outline band: on each axis,
/// the side of the square *opposite* the grab point is fixed — grab on the
/// left half → the right side stays put (dir −1), right half → the left
/// side (dir +1); same top/bottom — so the grabbed edge follows the
/// pointer while the opposite edge stays put. (For a single-edge zone only
/// the grabbed axis matters; the other axis is left untouched.)
fn anchor_and_dir(sq: &Square, grab: egui::Pos2) -> (egui::Pos2, egui::Vec2) {
    let r = sq.rect();
    let (ax, dx) = if grab.x < sq.center.x {
        (r.max.x, -1.0_f32)
    } else {
        (r.min.x, 1.0_f32)
    };
    let (ay, dy) = if grab.y < sq.center.y {
        (r.max.y, -1.0_f32)
    } else {
        (r.min.y, 1.0_f32)
    };
    (egui::pos2(ax, ay), egui::vec2(dx, dy))
}

/// Resize `sq` in place, anchored at `anchor` (SVG units), so the grabbed
/// outline passes through `grab`: on each active axis (zone `EdgeX` →
/// width, `EdgeY` → height, `Corner` → both) the extent from the anchor
/// toward the grab side becomes `|grab − anchor|`, clamped to
/// `[MIN_SIDE, limit]` — `limit` being how far the anchor reaches toward
/// the grab side within the current view (`[view_x, view_y, view_w,
/// view_h]`). Inactive axes are untouched, so a square can be stretched
/// into a rectangle (and back). (`Zone::Center` never resizes; keep the
/// function total.)
fn resize_square(
    sq: &mut Square,
    anchor: egui::Pos2,
    dir: egui::Vec2,
    zone: Zone,
    grab: egui::Pos2,
    view: [f32; 4],
) {
    if zone == Zone::EdgeX || zone == Zone::Corner {
        // `max`/`min` instead of `clamp`: when the anchor sits within
        // MIN_SIDE of the view edge the limit can be smaller than
        // MIN_SIDE, and `clamp` would panic. (In reachable states the
        // limit is always ≥ MIN_SIDE — the anchor is the near side of a
        // rect that is at most as big as the view.)
        let limit = if dir.x < 0.0_f32 {
            anchor.x - view[0]
        } else {
            view[0] + view[2] - anchor.x
        };
        let w = (grab.x - anchor.x).abs().max(MIN_SIDE).min(limit);
        sq.size.x = w;
        sq.center.x = anchor.x + dir.x * w / 2.0_f32;
    }
    if zone == Zone::EdgeY || zone == Zone::Corner {
        let limit = if dir.y < 0.0_f32 {
            anchor.y - view[1]
        } else {
            view[1] + view[3] - anchor.y
        };
        let h = (grab.y - anchor.y).abs().max(MIN_SIDE).min(limit);
        sq.size.y = h;
        sq.center.y = anchor.y + dir.y * h / 2.0_f32;
    }
}

/// `#rrggbb` from a `Color32` (`r()`/`g()`/`b()` are methods in egui 0.29).
fn hex_color(c: egui::Color32) -> String {
    format!("#{:02x}{:02x}{:02x}", c.r(), c.g(), c.b())
}

/// `#rrggbb` from an `(r, g, b)` tuple.
fn hex_rgb(rgb: (u8, u8, u8)) -> String {
    format!("#{:02x}{:02x}{:02x}", rgb.0, rgb.1, rgb.2)
}

/// Grid lines (graph paper) covering `view`: one line at every multiple of
/// `step`, spanning the full visible view.
///
/// Lines are aligned to the canvas grid (multiples of `step` in SVG space),
/// so the pattern is fixed in the artwork: it stays put and stays visible
/// no matter where the view pans.
fn grid_line_d(view: [f32; 4], step: f32) -> String {
    let (x0, y0) = (view[0], view[1]);
    let x1 = x0 + view[2];
    let y1 = y0 + view[3];
    let mut d = String::new();
    for k in (x0 / step).floor() as i64..=(x1 / step).floor() as i64 {
        let x = k as f32 * step;
        d.push_str(&format!("M{:.2} {:.2}L{:.2} {:.2}", x, y0, x, y1));
    }
    for k in (y0 / step).floor() as i64..=(y1 / step).floor() as i64 {
        let y = k as f32 * step;
        d.push_str(&format!("M{:.2} {:.2}L{:.2} {:.2}", x0, y, x1, y));
    }
    d
}

/// Compact JSON document describing the saved image well enough to
/// reconstruct it (see [`build_svg`]): every rectangle's id, shape,
/// position, size, corner radius and colors, plus the `viewBox` and the
/// canvas size.
///
/// The JSON contains no XML-special characters (`<`, `>`, `&`), so it can
/// be embedded as plain text in the SVG's `<metadata>` element.
fn svg_metadata(squares: &[Square], view: [f32; 4]) -> String {
    let mut json = String::with_capacity(200 + 140 * squares.len());
    json.push_str("{\"format\":\"squares-svg\",\"version\":1,\"generator\":\"gui-example\"");
    json.push_str(&format!(
        ",\"viewBox\":[{:.3},{:.3},{:.3},{:.3}]",
        view[0], view[1], view[2], view[3]
    ));
    json.push_str(&format!(
        ",\"canvas\":{{\"width\":{:.1},\"height\":{:.1}}}",
        IMG_SIZE, IMG_SIZE
    ));
    json.push_str(",\"rectangles\":[");
    for (i, sq) in squares.iter().enumerate() {
        if i > 0 {
            json.push(',');
        }
        let r = sq.rect();
        json.push_str(&format!(
            "{{\"id\":{},\"shape\":\"rect\",\"x\":{:.3},\"y\":{:.3},\"width\":{:.3},\"height\":{:.3},\"rx\":{:.1},\"fill\":\"{}\",\"stroke\":\"{}\",\"stroke-width\":{:.1}}}",
            sq.id,
            r.min.x,
            r.min.y,
            r.width(),
            r.height(),
            RX,
            hex_color(sq.color),
            hex_rgb(STROKE_DEFAULT),
            STROKE_WIDTH
        ));
    }
    json.push_str("]}");
    json
}

/// Build the current SVG: the optional grid background plus one `<rect>`
/// per square, with a custom `viewBox` (the region to rasterize) and raster
/// size.
///
/// The grid (when `with_grid`) spans the full `view` (see [`grid_line_d`]),
/// so it stays visible while the view pans; it has no base fill, so the
/// panel shows through. The saved file is built with `with_grid = false`
/// — just the squares on a transparent background — and with
/// `with_metadata = true`: a `<metadata>` element carrying the JSON
/// reconstruction data (see [`svg_metadata`]). The on-screen build never
/// carries the metadata.
///
/// Every square carries a subtle outline (`STROKE_DEFAULT`); `hint`
/// (the hovered square + zone, a screen aid — never passed by the save
/// path) restyles that one square *inside the SVG* as a press cue:
/// center → hover fill (`FILL_CENTER_HOVER`), outline band → hover stroke
/// (`STROKE_EDGE_HOVER`, wider).
///
/// The squares are plain SVG elements — the app draws nothing itself; the
/// only pixels come from this string being rasterized by resvg.
fn build_svg(
    squares: &[Square],
    view: [f32; 4],
    pixel_size: egui::Vec2,
    with_grid: bool,
    hint: Option<(u32, Zone)>,
    with_metadata: bool,
) -> String {
    let mut svg = String::with_capacity(1024 + 112 * squares.len());
    svg.push_str(&format!(
        r#"<svg xmlns="http://www.w3.org/2000/svg" width="{:.0}" height="{:.0}" viewBox="{:.2} {:.2} {:.2} {:.2}">"#,
        pixel_size.x, pixel_size.y, view[0], view[1], view[2], view[3]
    ));
    if with_metadata {
        // Reconstruction metadata (saved file only, never on-screen): the
        // JSON document goes right after the <svg> tag, before any
        // graphics.
        svg.push_str("<metadata>");
        svg.push_str(&svg_metadata(squares, view));
        svg.push_str("</metadata>");
    }
    if with_grid {
        // Grid background (graph paper) — the "empty" canvas at startup:
        // minor lines every 10 units, major every 50. No base fill rect:
        // the transparent background lets the panel show through.
        //
        // The color literals contain a `"#` sequence, so they must stay
        // `r##"..."##` raw strings (a plain `"..."` or `r#"..."#` would
        // terminate early at the first `"#`).
        svg.push_str(&format!(
            r##"<path d="{}" fill="none" stroke="#334155" stroke-width="0.35"/>"##,
            grid_line_d(view, 10.0_f32)
        ));
        svg.push_str(&format!(
            r##"<path d="{}" fill="none" stroke="#475569" stroke-width="0.75"/>"##,
            grid_line_d(view, 50.0_f32)
        ));
    }
    // One <rect> per square (later squares paint over earlier ones — SVG
    // document order). The hovered square (the `hint`) is restyled in place
    // — center hover → hover fill, edge hover → hover stroke — so the
    // user sees what a left press will do:
    for sq in squares {
        let r = sq.rect();
        let center_hint = matches!(hint, Some((id, Zone::Center)) if id == sq.id);
        let edge_hint = matches!(hint, Some((id, z)) if id == sq.id && z.is_edge());
        let fill = if center_hint {
            hex_rgb(FILL_CENTER_HOVER)
        } else {
            hex_color(sq.color)
        };
        let (stroke, stroke_width) = if edge_hint {
            (hex_rgb(STROKE_EDGE_HOVER), 1.6_f32)
        } else {
            (hex_rgb(STROKE_DEFAULT), STROKE_WIDTH)
        };
        svg.push_str(&format!(
            r##"<rect x="{:.2}" y="{:.2}" width="{:.2}" height="{:.2}" rx="{:.0}" fill="{}" stroke="{}" stroke-width="{:.1}"/>"##,
            r.min.x,
            r.min.y,
            r.width(),
            r.height(),
            RX,
            fill,
            stroke,
            stroke_width
        ));
    }
    svg.push_str("</svg>");
    svg
}

/// Parse a `#rgb` or `#rrggbb` hex color (as stored in the saved-file
/// metadata) into a `Color32`.
fn color_from_hex(s: &str) -> Option<egui::Color32> {
    let hex = s.trim().strip_prefix('#')?;
    let hex = match hex.len() {
        3 => hex.chars().flat_map(|c| [c, c]).collect(),
        6 => hex.to_owned(),
        _ => return None,
    };
    Some(egui::Color32::from_rgb(
        u8::from_str_radix(&hex[0..2], 16).ok()?,
        u8::from_str_radix(&hex[2..4], 16).ok()?,
        u8::from_str_radix(&hex[4..6], 16).ok()?,
    ))
}

/// The parts of the saved-file metadata JSON (see [`svg_metadata`]) that
/// are needed to rebuild the image. Unknown fields (`id`, `shape`, `rx`,
/// `stroke`, `stroke-width`, `format`, …) are ignored by serde.
#[derive(serde::Deserialize)]
struct MetaDoc {
    #[serde(rename = "viewBox", default)]
    view_box: Option<[f64; 4]>,
    #[serde(default)]
    rectangles: Option<Vec<MetaRect>>,
}

/// One rectangle entry of the saved-file metadata.
#[derive(serde::Deserialize)]
struct MetaRect {
    x: f64,
    y: f64,
    width: f64,
    height: f64,
    #[serde(default)]
    fill: Option<String>,
}

/// The content of the `<metadata>` element of `svg`, or `None` when the
/// element is missing or empty.
fn metadata_text(svg: &str) -> Option<&str> {
    let start = svg.find("<metadata>")? + "<metadata>".len();
    let end = svg.find("</metadata>")?;
    let content = &svg[start..end];
    (!content.trim().is_empty()).then_some(content)
}

/// Parse the reconstruction metadata of a saved SVG file (see
/// [`svg_metadata`]) into the image it describes: the squares (ids
/// reassigned `1..n`, in document order) and the saved view (the
/// `viewBox`, size clamped to `MIN_VIEW`–`MAX_VIEW`, then
/// [`clamp_view`]-ed into the placeable region).
///
/// Fails with a human-readable message when the file has no `<metadata>`
/// element or its JSON is not the expected document — the Load button
/// reports that on itself (`Failed` + hover message).
fn parse_saved_svg(svg: &str) -> Result<(Vec<Square>, [f32; 4]), String> {
    let json = metadata_text(svg).ok_or_else(|| {
        "no <metadata> element — is this a file saved by the Squares app?".to_owned()
    })?;
    let doc: MetaDoc =
        serde_json::from_str(json).map_err(|err| format!("invalid metadata JSON: {err}"))?;
    let mut squares = Vec::new();
    for (i, rect) in doc.rectangles.unwrap_or_default().iter().enumerate() {
        let w = rect.width as f32;
        let h = rect.height as f32;
        if w <= 0.0_f32 || h <= 0.0_f32 {
            continue; // skip malformed entries
        }
        let color = rect
            .fill
            .as_deref()
            .and_then(color_from_hex)
            .unwrap_or(egui::Color32::from_rgb(255, 214, 90));
        squares.push(Square {
            id: (i + 1) as u32,
            center: egui::pos2(rect.x as f32 + w / 2.0_f32, rect.y as f32 + h / 2.0_f32),
            size: egui::vec2(w, h),
            color,
        });
    }
    let mut view = doc
        .view_box
        .map(|[x, y, w, h]| [x as f32, y as f32, w as f32, h as f32])
        .unwrap_or([0.0, 0.0, IMG_SIZE, IMG_SIZE]);
    view[2] = view[2].clamp(MIN_VIEW, MAX_VIEW);
    view[3] = view[3].clamp(MIN_VIEW, MAX_VIEW);
    view = clamp_view(view);
    Ok((squares, view))
}

/// `true` when `view` lies entirely inside `region` (both `[x, y, w, h]`).
fn view_inside(view: [f32; 4], region: [f32; 4]) -> bool {
    view[0] >= region[0]
        && view[1] >= region[1]
        && view[0] + view[2] <= region[0] + region[2]
        && view[1] + view[3] <= region[1] + region[3]
}

/// Clamp a view `[x, y, w, h]` so it lies entirely inside the placeable
/// region `[WORLD_MIN, WORLD_MAX]²` (the `MAX_VIEW`×`MAX_VIEW` square
/// centered on the `IMG_SIZE`×`IMG_SIZE` canvas — the region where
/// rectangles can be placed, see [`WORLD_MIN`]/[`WORLD_MAX`]).
///
/// The view's top-left corner may not go above/left of the region and its
/// bottom-right corner may not go below/right of it. Because the view size
/// is always ≤ `MAX_VIEW` (the zoom limit) the region is always at least
/// as large as the view, so the lower bound never exceeds the upper bound
/// and `max().min()` cannot panic. At maximum zoom-out the view is pinned
/// to exactly the region (panning becomes a no-op — the whole placeable
/// region is visible); zoomed in, the view may slide inside it.
fn clamp_view(view: [f32; 4]) -> [f32; 4] {
    let lo = WORLD_MIN;
    let hi_x = WORLD_MAX - view[2];
    let hi_y = WORLD_MAX - view[3];
    [view[0].max(lo).min(hi_x), view[1].max(lo).min(hi_y), view[2], view[3]]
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

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_square(id: u32) -> Square {
        Square {
            id,
            center: egui::pos2(80.0, 80.0),
            size: egui::vec2(20.0, 20.0),
            color: egui::Color32::from_rgb(255, 122, 89),
        }
    }

    #[test]
    fn empty_svg_render_has_grid_only() {
        let svg = build_svg(&[], [0.0, 0.0, 160.0, 160.0], egui::vec2(1280.0, 1280.0), true, None, false);
        assert!(svg.starts_with(
            "<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"1280\" height=\"1280\" viewBox=\"0.00 0.00 160.00 160.00\">"
        ));
        // grid lines: minor every 10 units, major every 50 units:
        assert!(svg.contains("M10.00 0.00L10.00 160.00"));
        assert!(svg.contains("M50.00 0.00L50.00 160.00"));
        assert!(!svg.contains("ff7a59")); // no square colors yet
        assert!(svg.ends_with("</svg>"));
        // the grid extends beyond the 160×160 canvas, following the view:
        let svg = build_svg(&[], [200.0, 200.0, 100.0, 100.0], egui::vec2(640.0, 640.0), true, None, false);
        assert!(svg.contains("M210.00 200.00L210.00 300.00"));
    }

    #[test]
    fn empty_svg_save_has_no_grid() {
        let svg = build_svg(&[], [0.0, 0.0, 160.0, 160.0], egui::vec2(1280.0, 1280.0), false, None, false);
        // no grid paths, no base fill — the saved file stays transparent:
        assert!(!svg.contains("<path"));
        assert!(!svg.contains("f8fafc"));
        assert!(svg.ends_with("</svg>"));
    }

    #[test]
    fn svg_contains_one_rect_per_square() {
        let squares = [sample_square(1), sample_square(2)];
        let svg = build_svg(&squares, [10.0, 10.0, 100.0, 100.0], egui::vec2(640.0, 640.0), false, None, false);
        // 80-20/2 = 70, side 20, color #ff7a59, default outline:
        assert!(svg.contains(
            r##"<rect x="70.00" y="70.00" width="20.00" height="20.00" rx="3" fill="#ff7a59" stroke="#475569" stroke-width="0.8"/>"##
        ));
        // Custom viewBox + raster size:
        assert!(svg.contains("viewBox=\"10.00 10.00 100.00 100.00\""));
        assert!(svg.contains("width=\"640\" height=\"640\""));
    }

    #[test]
    fn view_inside_checks() {
        assert!(view_inside([0.0, 0.0, 160.0, 160.0], [0.0, 0.0, 160.0, 160.0]));
        assert!(view_inside([40.0, 40.0, 80.0, 80.0], [0.0, 0.0, 160.0, 160.0]));
        assert!(!view_inside([10.0, 10.0, 180.0, 180.0], [0.0, 0.0, 160.0, 160.0]));
        assert!(!view_inside([-1.0, 0.0, 100.0, 100.0], [0.0, 0.0, 160.0, 160.0]));
    }

    #[test]
    fn hit_zone_center_edge() {
        let rect = egui::Rect::from_min_max(egui::pos2(100.0, 100.0), egui::pos2(140.0, 140.0));
        let band = egui::vec2(6.0_f32, 6.0_f32);
        // outside the square → no zone at all:
        assert_eq!(hit_zone(rect, egui::pos2(99.0, 120.0), band), None);
        assert_eq!(hit_zone(rect, egui::pos2(141.0, 120.0), band), None);
        // inside, away from the outline → center (move):
        assert_eq!(hit_zone(rect, egui::pos2(120.0, 120.0), band), Some(Zone::Center));
        assert_eq!(hit_zone(rect, egui::pos2(115.0, 120.0), band), Some(Zone::Center));
        // the outline band → resize:
        assert_eq!(hit_zone(rect, egui::pos2(101.0, 120.0), band), Some(Zone::EdgeX)); // left
        assert_eq!(hit_zone(rect, egui::pos2(139.0, 120.0), band), Some(Zone::EdgeX)); // right
        assert_eq!(hit_zone(rect, egui::pos2(120.0, 101.0), band), Some(Zone::EdgeY)); // top
        assert_eq!(hit_zone(rect, egui::pos2(120.0, 139.0), band), Some(Zone::EdgeY)); // bottom
        // the band boundary itself counts as the outline:
        assert_eq!(hit_zone(rect, egui::pos2(106.0, 120.0), band), Some(Zone::EdgeX));
        // corners count as the outline band:
        assert_eq!(hit_zone(rect, egui::pos2(101.0, 101.0), band), Some(Zone::Corner));
        assert_eq!(hit_zone(rect, egui::pos2(139.0, 139.0), band), Some(Zone::Corner));
        // a 40×20 rectangle: the band caps per axis (6 px left/right,
        // 5 px top/bottom) — a point within 6 px horizontally but 5+ px
        // vertically is still the left/right outline:
        let rrect = egui::Rect::from_min_max(egui::pos2(100.0, 110.0), egui::pos2(140.0, 130.0));
        let rband = egui::vec2(6.0_f32, 5.0_f32);
        assert_eq!(hit_zone(rrect, egui::pos2(120.0, 120.0), rband), Some(Zone::Center));
        assert_eq!(hit_zone(rrect, egui::pos2(105.5, 120.0), rband), Some(Zone::EdgeX));
        assert_eq!(hit_zone(rrect, egui::pos2(134.5, 120.0), rband), Some(Zone::EdgeX));
        assert_eq!(hit_zone(rrect, egui::pos2(120.0, 115.0), rband), Some(Zone::EdgeY));
        assert_eq!(hit_zone(rrect, egui::pos2(120.0, 125.0), rband), Some(Zone::EdgeY));
        assert_eq!(hit_zone(rrect, egui::pos2(105.5, 115.0), rband), Some(Zone::Corner));
    }

    #[test]
    fn anchor_and_dir_pick() {
        let sq = sample_square(1); // center (80,80), 20×20 → x 70..90, y 70..90
        // grab on the left edge → the right side stays fixed (dir −1);
        // the grab point is on the center line vertically → the bottom
        // side (min_y, dir +1):
        let (anchor, dir) = anchor_and_dir(&sq, egui::pos2(72.0, 80.0));
        assert_eq!(anchor, egui::pos2(90.0, 70.0));
        assert_eq!(dir, egui::vec2(-1.0, 1.0));
        // grab on the top edge → the bottom side stays fixed (dir −1):
        let (anchor, dir) = anchor_and_dir(&sq, egui::pos2(80.0, 72.0));
        assert_eq!(anchor, egui::pos2(70.0, 90.0));
        assert_eq!(dir, egui::vec2(1.0, -1.0));
        // grab on the bottom-left corner → the top-right side stays fixed:
        let (anchor, dir) = anchor_and_dir(&sq, egui::pos2(71.0, 89.0));
        assert_eq!(anchor, egui::pos2(90.0, 70.0));
        assert_eq!(dir, egui::vec2(-1.0, 1.0));
        // grab on the top-right corner → the bottom-left side stays fixed:
        let (anchor, dir) = anchor_and_dir(&sq, egui::pos2(89.0, 71.0));
        assert_eq!(anchor, egui::pos2(70.0, 90.0));
        assert_eq!(dir, egui::vec2(1.0, -1.0));
    }

    #[test]
    fn resize_square_edge_and_corner() {
        let mut sq = sample_square(1); // center (80,80), 20×20 → x 70..90, y 70..90
        // left edge (the right side x=90 stays fixed, dir −1), grow to x=50:
        // the width becomes 40, the height stays 20:
        resize_square(
            &mut sq,
            egui::pos2(90.0, 70.0),
            egui::vec2(-1.0, 1.0),
            Zone::EdgeX,
            egui::pos2(50.0, 80.0),
            [0.0, 0.0, 160.0, 160.0],
        );
        assert_eq!(sq.center, egui::pos2(70.0, 80.0));
        assert_eq!(sq.size, egui::vec2(40.0, 20.0));
        // shrinking is clamped to MIN_SIDE (width only — an edge drag
        // leaves the other axis untouched):
        resize_square(
            &mut sq,
            egui::pos2(90.0, 70.0),
            egui::vec2(-1.0, 1.0),
            Zone::EdgeX,
            egui::pos2(88.0, 80.0),
            [0.0, 0.0, 160.0, 160.0],
        );
        assert_eq!(sq.center, egui::pos2(88.0, 80.0));
        assert_eq!(sq.size, egui::vec2(MIN_SIDE, 20.0));
        // top edge of a fresh square (the bottom side y=90 stays fixed,
        // dir −1), grow upward to y=40: the height becomes 50, the width
        // stays 20 — an edge drag resizes one axis only:
        let mut sq = sample_square(2);
        resize_square(
            &mut sq,
            egui::pos2(70.0, 90.0),
            egui::vec2(1.0, -1.0),
            Zone::EdgeY,
            egui::pos2(80.0, 40.0),
            [0.0, 0.0, 160.0, 160.0],
        );
        assert_eq!(sq.center, egui::pos2(80.0, 65.0));
        assert_eq!(sq.size, egui::vec2(20.0, 50.0));
        // a corner grab resizes both axes independently (a square becomes
        // a rectangle): anchor at the bottom-right corner (90,90),
        // dir (−1,−1), grab to (60,50):
        let mut sq = sample_square(3);
        resize_square(
            &mut sq,
            egui::pos2(90.0, 90.0),
            egui::vec2(-1.0, -1.0),
            Zone::Corner,
            egui::pos2(60.0, 50.0),
            [0.0, 0.0, 160.0, 160.0],
        );
        assert_eq!(sq.center, egui::pos2(75.0, 70.0));
        assert_eq!(sq.size, egui::vec2(30.0, 40.0));
        // the view edge limits the growth (view = the 160×160 canvas
        // here; bottom edge y=110, dir +1):
        let mut sq = Square {
            id: 4,
            center: egui::pos2(80.0, 100.0),
            size: egui::vec2(20.0, 20.0),
            color: egui::Color32::from_rgb(255, 122, 89),
        };
        resize_square(
            &mut sq,
            egui::pos2(70.0, 110.0),
            egui::vec2(1.0, 1.0),
            Zone::EdgeY,
            egui::pos2(80.0, 300.0),
            [0.0, 0.0, 160.0, 160.0],
        );
        assert_eq!(sq.center, egui::pos2(80.0, 135.0));
        assert_eq!(sq.size, egui::vec2(20.0, 50.0));
        // extending away from the canvas is limited by the anchor itself
        // (left edge x=80, anchor at x=100, dir −1):
        let mut sq = Square {
            id: 5,
            center: egui::pos2(90.0, 80.0),
            size: egui::vec2(20.0, 20.0),
            color: egui::Color32::from_rgb(255, 122, 89),
        };
        resize_square(
            &mut sq,
            egui::pos2(100.0, 70.0),
            egui::vec2(-1.0, 1.0),
            Zone::EdgeX,
            egui::pos2(20.0, 80.0),
            [0.0, 0.0, 160.0, 160.0],
        );
        assert_eq!(sq.center, egui::pos2(60.0, 80.0));
        assert_eq!(sq.size, egui::vec2(80.0, 20.0));
        // zoomed-out view (640×640): the limit follows the view, not the
        // 160×160 canvas. Square at (300,300), 20×20 → x 290..310;
        // right-edge grab → anchor at the left side (290), dir +1, grab
        // to x = 500 → width 210 (the old canvas limit would have been
        // 160 − 290 < 0 and broken this):
        let mut sq = Square {
            id: 6,
            center: egui::pos2(300.0, 300.0),
            size: egui::vec2(20.0, 20.0),
            color: egui::Color32::from_rgb(255, 122, 89),
        };
        resize_square(
            &mut sq,
            egui::pos2(290.0, 290.0),
            egui::vec2(1.0, 1.0),
            Zone::EdgeX,
            egui::pos2(500.0, 300.0),
            [0.0, 0.0, 640.0, 640.0],
        );
        assert_eq!(sq.center, egui::pos2(395.0, 300.0));
        assert_eq!(sq.size, egui::vec2(210.0, 20.0));
        // and the growth is capped at the opposite view edge (grab to
        // x = 700 → width capped at 640 − 290 = 350, flush with the
        // edge):
        resize_square(
            &mut sq,
            egui::pos2(290.0, 290.0),
            egui::vec2(1.0, 1.0),
            Zone::EdgeX,
            egui::pos2(700.0, 300.0),
            [0.0, 0.0, 640.0, 640.0],
        );
        assert_eq!(sq.center, egui::pos2(465.0, 300.0));
        assert_eq!(sq.size, egui::vec2(350.0, 20.0));
    }

    #[test]
    fn svg_hint_changes_fill_and_stroke() {
        let squares = [sample_square(1), sample_square(2)];
        let view = [0.0, 0.0, 160.0, 160.0];
        let base = r##"<rect x="70.00" y="70.00" width="20.00" height="20.00" rx="3" fill="#ff7a59" stroke="#475569" stroke-width="0.8"/>"##;
        // no hint → the square's own color + the subtle default outline:
        let svg = build_svg(&squares, view, egui::vec2(640.0, 640.0), false, None, false);
        assert!(svg.contains(base));
        // a hint on the *other* square leaves this one untouched:
        let svg = build_svg(&squares, view, egui::vec2(640.0, 640.0), false, Some((2, Zone::Center)), false);
        assert!(svg.contains(base));
        // center hover → the fill changes to the hover color, outline stays:
        let svg = build_svg(&squares, view, egui::vec2(640.0, 640.0), false, Some((1, Zone::Center)), false);
        assert!(svg.contains(
            r##"<rect x="70.00" y="70.00" width="20.00" height="20.00" rx="3" fill="#2563eb" stroke="#475569" stroke-width="0.8"/>"##
        ));
        // edge hover → the outline gets darker + wider, fill stays:
        let svg = build_svg(&squares, view, egui::vec2(640.0, 640.0), false, Some((1, Zone::EdgeX)), false);
        assert!(svg.contains(
            r##"<rect x="70.00" y="70.00" width="20.00" height="20.00" rx="3" fill="#ff7a59" stroke="#0f172a" stroke-width="1.6"/>"##
        ));
        // a corner hover also counts as the outline:
        let svg = build_svg(&squares, view, egui::vec2(640.0, 640.0), false, Some((1, Zone::Corner)), false);
        assert!(svg.contains(
            r##"<rect x="70.00" y="70.00" width="20.00" height="20.00" rx="3" fill="#ff7a59" stroke="#0f172a" stroke-width="1.6"/>"##
        ));
    }

    #[test]
    fn saved_svg_metadata_reconstructs_all_rectangles() {
        let squares = [
            sample_square(1), // rect (70, 70, 20, 20)
            Square {
                id: 2,
                center: egui::pos2(30.0, 50.0),
                size: egui::vec2(40.0, 10.0),
                color: egui::Color32::from_rgb(255, 122, 89),
            }, // rect (10, 45, 40, 10)
        ];
        let view = [0.0, 0.0, 160.0, 160.0];
        let saved = build_svg(&squares, view, egui::vec2(640.0, 640.0), false, None, true);
        // the metadata sits right after the <svg> tag, before the first
        // <rect>, and is properly closed:
        assert!(saved.find("<metadata>").is_some_and(|i| i < saved.find("<rect").unwrap()));
        assert!(saved.find("</metadata>").is_some_and(|i| i < saved.find("</svg>").unwrap()));
        // every rectangle's position + size is in the JSON — the same
        // numbers as the <rect> elements:
        for sq in &squares {
            let r = sq.rect();
            let expected = format!(
                "\"x\":{:.3},\"y\":{:.3},\"width\":{:.3},\"height\":{:.3}",
                r.min.x, r.min.y, r.width(), r.height()
            );
            assert!(saved.contains(&expected), "{saved}");
        }
        // ... plus the shape, the viewBox and the canvas size:
        assert!(saved.contains("\"shape\":\"rect\""));
        assert!(saved.contains("\"viewBox\":[0.000,0.000,160.000,160.000]"));
        assert!(saved.contains("\"canvas\":{\"width\":160.0,\"height\":160.0}"));
        // an empty image saves with an empty rectangles list:
        let saved_empty = build_svg(&[], view, egui::vec2(640.0, 640.0), false, None, true);
        assert!(saved_empty.contains("\"rectangles\":[]"));
        // the on-screen build never carries the metadata:
        let screen = build_svg(&squares, view, egui::vec2(640.0, 640.0), true, None, false);
        assert!(!screen.contains("<metadata>"));
    }

    #[test]
    fn load_roundtrip_restores_squares_and_view() {
        let squares = [
            sample_square(1), // rect (70, 70, 20, 20), #ff7a59
            Square {
                id: 2,
                center: egui::pos2(30.0, 50.0),
                size: egui::vec2(40.0, 10.0),
                color: egui::Color32::from_rgb(94, 225, 145),
            }, // rect (10, 45, 40, 10), #5ee191
        ];
        let view = [0.0, 0.0, 160.0, 160.0];
        let saved = build_svg(&squares, view, egui::vec2(640.0, 640.0), false, None, true);
        let (loaded, lview) = parse_saved_svg(&saved).unwrap();
        // the saved view (viewBox) is restored:
        assert_eq!(lview, view);
        // every square comes back with the same rect and color:
        assert_eq!(loaded.len(), squares.len());
        for (orig, got) in squares.iter().zip(&loaded) {
            assert_eq!(got.rect(), orig.rect());
            assert_eq!(got.color, orig.color);
        }
        // ids are reassigned 1..n:
        assert_eq!(
            loaded.iter().map(|s| s.id).collect::<Vec<_>>(),
            vec![1, 2]
        );
    }

    #[test]
    fn load_rejects_files_without_usable_metadata() {
        // the on-screen build (no <metadata> element):
        let screen =
            build_svg(&[sample_square(1)], [0.0, 0.0, 160.0, 160.0], egui::vec2(640.0, 640.0), true, None, false);
        assert!(parse_saved_svg(&screen).is_err());
        // a hand-rolled SVG without any <metadata> element:
        assert!(parse_saved_svg(
            r#"<svg xmlns="http://www.w3.org/2000/svg"><rect x="1" y="2" width="3" height="4"/></svg>"#
        ).is_err());
        // an empty <metadata> element:
        assert!(parse_saved_svg(r#"<svg><metadata></metadata></svg>"#).is_err());
        // malformed JSON inside the metadata element:
        assert!(parse_saved_svg(r#"<svg><metadata>{nope}</metadata></svg>"#).is_err());
    }

    #[test]
    fn load_empty_metadata_yields_no_squares() {
        let saved = build_svg(&[], [10.0, 10.0, 100.0, 100.0], egui::vec2(640.0, 640.0), false, None, true);
        let (loaded, view) = parse_saved_svg(&saved).unwrap();
        assert!(loaded.is_empty());
        assert_eq!(view, [10.0, 10.0, 100.0, 100.0]);
    }

    #[test]
    fn load_clamps_an_out_of_range_saved_view() {
        let svg = r#"<svg><metadata>{"viewBox":[500,500,100,100],"rectangles":[]}</metadata></svg>"#;
        let (_, view) = parse_saved_svg(svg).unwrap();
        // kept inside the placeable region [-240, 400]²:
        assert_eq!(view, [300.0, 300.0, 100.0, 100.0]);
        let svg = r#"<svg><metadata>{"viewBox":[0,0,2000,2000],"rectangles":[]}</metadata></svg>"#;
        let (_, view) = parse_saved_svg(svg).unwrap();
        // the zoom limits apply to a saved view too:
        assert_eq!(view[2], MAX_VIEW);
        assert_eq!(view[3], MAX_VIEW);
    }

    #[test]
    fn color_from_hex_parses_short_and_long_forms() {
        assert_eq!(
            color_from_hex("#ff7a59"),
            Some(egui::Color32::from_rgb(255, 122, 89))
        );
        assert_eq!(
            color_from_hex("#5ee191"),
            Some(egui::Color32::from_rgb(94, 225, 145))
        );
        // 3-digit shorthand is expanded:
        assert_eq!(
            color_from_hex("#f7a"),
            Some(egui::Color32::from_rgb(255, 119, 170))
        );
        assert_eq!(color_from_hex("ff7a59"), None); // '#' required
        assert_eq!(color_from_hex("#12345"), None);
        assert_eq!(color_from_hex(""), None);
    }

    #[test]
    fn pan_and_zoom_are_limited_to_the_placeable_region() {
        // The placeable region is [WORLD_MIN, WORLD_MAX]² = [-240, 400]² —
        // a 640×640 square centered on the 160×160 canvas:
        assert_eq!(WORLD_MIN, -240.0_f32);
        assert_eq!(WORLD_MAX, 400.0_f32);
        // Compile-time invariants: the region contains the canvas (where
        // new squares are added), the view limits are ordered, and at
        // maximum zoom-out the view is exactly the region:
        const {
            assert!(WORLD_MIN < 0.0);
            assert!(WORLD_MAX > IMG_SIZE);
            assert!(MIN_VIEW < MAX_VIEW);
            assert!(MAX_VIEW == WORLD_MAX - WORLD_MIN);
        }
        // At maximum zoom-out the view is pinned to exactly the region
        // (panning is a no-op — the whole placeable region is visible):
        assert_eq!(clamp_view([-300.0, -300.0, 640.0, 640.0]), [-240.0, -240.0, 640.0, 640.0]);
        assert_eq!(clamp_view([100.0, 500.0, 640.0, 640.0]), [-240.0, -240.0, 640.0, 640.0]);
        // A zoomed-in view may slide inside the region, but never outside it
        // (top-left ≥ region min, bottom-right ≤ region max):
        assert_eq!(clamp_view([-300.0, 390.0, 20.0, 20.0]), [-240.0, 380.0, 20.0, 20.0]);
        assert_eq!(clamp_view([399.0, -250.0, 20.0, 20.0]), [380.0, -240.0, 20.0, 20.0]);
        // A view already inside the region (e.g. the reset view) is
        // unchanged:
        assert_eq!(clamp_view([0.0, 0.0, 160.0, 160.0]), [0.0, 0.0, 160.0, 160.0]);
    }

    #[test]
    fn button_row_layout_at_428() {
        let (save, load, add, select, delete, close) = button_row(428.0_f32);
        let at = |x: f32, w: f32| egui::Rect::from_min_max(egui::pos2(x, 10.0), egui::pos2(x + w, 38.0));
        assert_eq!(save, at(10.0, 64.0));
        assert_eq!(load, at(86.0, 64.0));
        assert_eq!(add, at(162.0, 64.0));
        assert_eq!(select, at(238.0, 64.0));
        assert_eq!(delete, at(314.0, 64.0));
        assert_eq!(close, at(390.0, 28.0));
    }

    #[test]
    fn button_row_stays_inside_and_ordered_at_any_width() {
        for width in [408.0_f32, 428.0_f32, 800.0_f32] {
            let (save, load, add, select, delete, close) = button_row(width);
            assert!(save.min.x >= 0.0_f32);
            assert!(save.max.x <= load.min.x + 1e-6);
            assert!(load.max.x <= add.min.x + 1e-6);
            assert!(add.max.x <= select.min.x + 1e-6);
            assert!(select.max.x <= delete.min.x + 1e-6);
            assert!(delete.max.x <= close.min.x + 1e-6);
            assert!(close.max.x <= width + 1e-6);
        }
    }

    #[test]
    fn image_rect_fits_the_window_with_margins() {
        // The default 428×464 window → the 408×408 square at (10,48):
        assert_eq!(
            image_rect(428.0_f32, 464.0_f32),
            egui::Rect::from_min_max(egui::pos2(10.0, 48.0), egui::pos2(418.0, 456.0))
        );
        // The image follows the window's shape (rectangular, not square) —
        // width and height are limited independently:
        let r = image_rect(760.0_f32, 396.0_f32);
        assert_eq!(r.size(), egui::vec2(740.0, 340.0));
        let r = image_rect(360.0_f32, 796.0_f32);
        assert_eq!(r.size(), egui::vec2(340.0, 740.0));
        // Margins: 10 px left/right, 48 px top (button row), 8 px bottom:
        let r = image_rect(500.0_f32, 800.0_f32);
        assert_eq!(r.left_top(), egui::pos2(10.0, 48.0));
        assert_eq!(r.right_bottom(), egui::pos2(490.0, 792.0));
        // Each dimension is floored at 10 px:
        let r = image_rect(20.0_f32, 20.0_f32);
        assert!(r.width() >= 10.0_f32 && r.height() >= 10.0_f32);
    }

    #[test]
    fn clampf_clamps_and_survives_crossing_bounds() {
        assert_eq!(clampf(5.0, 0.0, 10.0), 5.0);
        assert_eq!(clampf(-1.0, 0.0, 10.0), 0.0);
        assert_eq!(clampf(11.0, 0.0, 10.0), 10.0);
        // Crossing bounds (extreme image aspects) must not panic — the
        // closer bound wins (the midpoint itself stays put):
        assert_eq!(clampf(5.0, 10.0, 0.0), 5.0);
        assert_eq!(clampf(1.0, 10.0, 0.0), 0.0);
        assert_eq!(clampf(9.0, 10.0, 0.0), 10.0);
    }

    #[test]
    fn view_width_limits_respect_both_dimensions() {
        // Aspect 1: the legacy limits:
        assert_eq!(view_width_limits(1.0_f32), (MIN_VIEW, MAX_VIEW));
        // Wide image (a = 0.5): the height w·a must stay ≥ MIN_VIEW → the
        // width minimum doubles; the width maximum stays MAX_VIEW (height
        // 320 ≤ MAX_VIEW):
        let (lo, hi) = view_width_limits(0.5_f32);
        assert_eq!((lo, hi), (40.0_f32, 640.0_f32));
        assert!(lo * 0.5_f32 >= MIN_VIEW && hi * 0.5_f32 <= MAX_VIEW);
        // Tall image (a = 2): the height w·2 must stay ≤ MAX_VIEW → the
        // width maximum halves; the width minimum stays MIN_VIEW (height
        // 40 ≥ MIN_VIEW):
        let (lo, hi) = view_width_limits(2.0_f32);
        assert_eq!((lo, hi), (20.0_f32, 320.0_f32));
        assert!(lo * 2.0_f32 >= MIN_VIEW && hi * 2.0_f32 <= MAX_VIEW);
    }

    #[test]
    fn fit_view_aspect_keeps_the_zoom_level_across_resizes() {
        // No resize (old == new), aspect already fitted: exact no-op:
        assert_eq!(
            fit_view_aspect(
                [0.0, 20.0, 100.0, 100.0],
                1.0_f32,
                egui::vec2(340.0, 340.0),
                egui::vec2(340.0, 340.0)
            ),
            [0.0, 20.0, 100.0, 100.0]
        );
        // No resize but a foreign aspect (e.g. a freshly loaded view):
        // the aspect is fitted, the zoom level (100 units / 680 px) and
        // the center (50, 70) are preserved:
        let v = fit_view_aspect(
            [0.0, 20.0, 100.0, 100.0],
            0.5_f32,
            egui::vec2(680.0, 340.0),
            egui::vec2(680.0, 340.0),
        );
        assert!((v[2] - 100.0).abs() < 1e-6);
        assert!((v[3] - 50.0).abs() < 1e-6);
        let center = egui::pos2(v[0] + v[2] / 2.0, v[1] + v[3] / 2.0);
        assert!((center.x - 50.0).abs() < 1e-6);
        assert!((center.y - 70.0).abs() < 1e-6);
        // Window resize square → wide (a: 1 → 0.5): the zoom level
        // (100/340 units per px) is kept — the view doubles its width,
        // the height follows the aspect — and the center (50, 70) stays:
        let v = fit_view_aspect(
            [0.0, 20.0, 100.0, 100.0],
            0.5_f32,
            egui::vec2(340.0, 340.0),
            egui::vec2(680.0, 340.0),
        );
        assert!((v[2] - 200.0).abs() < 1e-6);
        assert!((v[3] - 100.0).abs() < 1e-6);
        assert!((v[2] / 680.0 - 100.0 / 340.0).abs() < 1e-9); // zoom kept
        let center = egui::pos2(v[0] + v[2] / 2.0, v[1] + v[3] / 2.0);
        assert!((center.x - 50.0).abs() < 1e-6);
        assert!((center.y - 70.0).abs() < 1e-6);
        // And back (a: 0.5 → 1): the zoom level is kept again, so the
        // original view is restored:
        let v = fit_view_aspect(
            v,
            1.0_f32,
            egui::vec2(680.0, 340.0),
            egui::vec2(340.0, 340.0),
        );
        assert!((v[0] - 0.0).abs() < 1e-6);
        assert!((v[1] - 20.0).abs() < 1e-6);
        assert!((v[2] - 100.0).abs() < 1e-6);
        assert!((v[3] - 100.0).abs() < 1e-6);
        // The zoom limits still apply after a resize:
        let v = fit_view_aspect(
            [0.0, 0.0, 640.0, 640.0],
            0.5_f32,
            egui::vec2(340.0, 340.0),
            egui::vec2(680.0, 340.0),
        );
        assert!((v[2] - 640.0).abs() < 1e-6); // clamped to the width limit
        assert!((v[3] - 320.0).abs() < 1e-6);
        assert!(v[3] >= MIN_VIEW && v[3] <= MAX_VIEW);
    }

    #[test]
    fn needs_refit_fires_on_size_or_aspect_change_but_not_on_idle_frames() {
        // A fitted square view (aspect 1.0) and a square image (aspect 1.0):
        let view = [0.0_f32, 20.0_f32, 100.0_f32, 100.0_f32];
        let aspect = 1.0_f32;
        let img = egui::vec2(340.0_f32, 340.0_f32);

        // Idle frame — same size, aspect already fitted: no re-fit:
        assert!(!needs_refit(view, aspect, img, img));
        // Uniform resize (same aspect, larger size): re-fit (keep zoom):
        assert!(needs_refit(view, aspect, img, egui::vec2(680.0_f32, 680.0_f32)));
        // Shape change (aspect changed): re-fit:
        assert!(needs_refit(view, aspect, img, egui::vec2(680.0_f32, 340.0_f32)));
        // Sub-pixel size change (within the 0.5 px tolerance) and a
        // matching aspect: no re-fit:
        assert!(!needs_refit(view, aspect, img, egui::vec2(340.4_f32, 340.0_f32)));
        // Foreign-aspect view (e.g. freshly loaded) at the same size:
        // re-fit to correct the aspect:
        let foreign = [0.0_f32, 0.0_f32, 200.0_f32, 100.0_f32]; // aspect 0.5
        assert!(needs_refit(foreign, aspect, img, img));
    }

    #[test]
    fn reset_view_shows_the_whole_canvas_centered() {
        // Aspect 1 → exactly the legacy reset view:
        assert_eq!(reset_view(1.0_f32), [0.0, 0.0, IMG_SIZE, IMG_SIZE]);
        // Wide image (a = 0.5): the canvas needs w ≥ 320 (h = w·0.5 ≥ 160),
        // centered on (80,80):
        assert_eq!(reset_view(0.5_f32), [-80.0, 0.0, 320.0, 160.0]);
        // Tall image (a = 2): the canvas needs h ≥ 320 → w = 160:
        assert_eq!(reset_view(2.0_f32), [0.0, -80.0, 160.0, 320.0]);
        // For moderate aspects the whole canvas is visible, and every reset
        // view respects the per-aspect zoom limits:
        for a in [0.25_f32, 0.5_f32, 1.0_f32, 2.0_f32, 4.0_f32] {
            let v = reset_view(a);
            assert!(v[0] <= 0.0_f32 && v[1] <= 0.0_f32);
            assert!(v[0] + v[2] >= IMG_SIZE && v[1] + v[3] >= IMG_SIZE);
            let (min_w, max_w) = view_width_limits(a);
            assert!(v[2] >= min_w - 1e-6 && v[2] <= max_w + 1e-6);
        }
    }

    #[test]
    fn resize_dir_at_maps_edges_corners_and_interior() {
        let panel = egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(360.0, 396.0));
        assert_eq!(resize_dir_at(panel, egui::pos2(4.0, 200.0)), Some(egui::ResizeDirection::West));
        assert_eq!(resize_dir_at(panel, egui::pos2(356.0, 200.0)), Some(egui::ResizeDirection::East));
        assert_eq!(resize_dir_at(panel, egui::pos2(180.0, 4.0)), Some(egui::ResizeDirection::North));
        assert_eq!(resize_dir_at(panel, egui::pos2(180.0, 392.0)), Some(egui::ResizeDirection::South));
        // corners (16 px) win over the edge bands (8 px):
        assert_eq!(resize_dir_at(panel, egui::pos2(4.0, 4.0)), Some(egui::ResizeDirection::NorthWest));
        assert_eq!(resize_dir_at(panel, egui::pos2(356.0, 4.0)), Some(egui::ResizeDirection::NorthEast));
        assert_eq!(resize_dir_at(panel, egui::pos2(4.0, 392.0)), Some(egui::ResizeDirection::SouthWest));
        assert_eq!(resize_dir_at(panel, egui::pos2(356.0, 392.0)), Some(egui::ResizeDirection::SouthEast));
        // interior: no resize direction:
        assert_eq!(resize_dir_at(panel, egui::pos2(20.0, 20.0)), None);
        assert_eq!(resize_dir_at(panel, egui::pos2(180.0, 200.0)), None);
    }

    #[test]
    fn window_action_at_maps_buttons_bands_image_and_empty_space() {
        let panel = egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(428.0, 464.0));
        let img = image_rect(panel.width(), panel.height());
        let (save, load, add, select, delete, close) = button_row(panel.width());
        let buttons = [save, load, add, select, delete, close];

        // Outside the panel: no window action.
        assert_eq!(window_action_at(panel, egui::pos2(500.0, 200.0), img, &buttons), None);

        // Over a button: the button handles it (its egui claim), not the window.
        assert_eq!(window_action_at(panel, egui::pos2(40.0, 24.0), img, &buttons), None); // Save
        assert_eq!(window_action_at(panel, egui::pos2(270.0, 24.0), img, &buttons), None); // Select
        assert_eq!(window_action_at(panel, egui::pos2(346.0, 24.0), img, &buttons), None); // Delete
        assert_eq!(window_action_at(panel, egui::pos2(404.0, 24.0), img, &buttons), None); // Close

        // Edge bands: a native resize in that direction.
        assert_eq!(
            window_action_at(panel, egui::pos2(4.0, 200.0), img, &buttons),
            Some(WindowAction::BeginResize(egui::ResizeDirection::West))
        );
        assert_eq!(
            window_action_at(panel, egui::pos2(424.0, 200.0), img, &buttons),
            Some(WindowAction::BeginResize(egui::ResizeDirection::East))
        );

        // Corner band: a native corner resize. (4,4) is in the NorthWest
        // corner band and in no button.
        assert_eq!(
            window_action_at(panel, egui::pos2(4.0, 4.0), img, &buttons),
            Some(WindowAction::BeginResize(egui::ResizeDirection::NorthWest))
        );
        // (12,12) is in the NorthWest corner band *and* over the Save button
        // — the button wins, so no window action.
        assert_eq!(
            window_action_at(panel, egui::pos2(12.0, 12.0), img, &buttons),
            None,
            "a press in both a corner band and a button belongs to the button"
        );

        // Over the image: the canvas/squares handle it, not the window.
        assert_eq!(window_action_at(panel, egui::pos2(180.0, 200.0), img, &buttons), None);

        // Empty top-row gap (between Save and Load, above the image): the only
        // place a left press still moves the whole window. (81, 24) sits in
        // that 74–86 gap at the default width.
        assert_eq!(
            window_action_at(panel, egui::pos2(81.0, 24.0), img, &buttons),
            Some(WindowAction::StartDrag)
        );
    }
}
