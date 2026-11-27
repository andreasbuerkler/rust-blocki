use eframe::egui;

mod fileio;
mod interaction;
mod layout;
mod model;
mod render;
mod svg;
mod view;
mod window;

use crate::fileio::Feedback;
use crate::layout::{
    button_row, image_rect, round_button, text_button, WIN_MIN_HEIGHT, WIN_MIN_WIDTH, WIN_RADIUS,
};
use crate::model::{DragState, IMG_SIZE, Square, SquareHint, Tool};

/// The document being edited: the squares, the current view, and the
/// roll for the next **Add** (its id and pre-rolled side), plus the RNG
/// state behind the random sides.
struct Document {
    /// Squares drawn inside the SVG (SVG units, image space `0..160`).
    /// Empty at startup — the image starts with just the background.
    squares: Vec<Square>,
    /// Id for the next square to add.
    next_id: u32,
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
    view: egui::Rect,
    /// xorshift64* RNG state (no extra dependency): the random side of
    /// the squares added (pre-rolled into `next_square_side`; the
    /// position is the cursor position and the color is the next of a
    /// fixed palette cycle — see `add_square_at`).
    rng: u64,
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

/// The interaction state: the active tool and the live pointer state —
/// an in-flight pan or square drag, the hover hint, the Add-tool
/// placement preview, and the phantom-hold flag after a native window
/// move/resize.
struct InteractionState {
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
    /// Left-drag interaction with a square in progress: [`DragState::Move`]
    /// — the square is being moved (grabbed at its center);
    /// [`DragState::Resize`] — it is being resized (grabbed at the outline
    /// band, with the fixed anchor and per-axis direction). Driven from raw
    /// primary-pointer state (like `panning` for the right button); held
    /// while the button is held, cleared on release.
    drag_state: Option<DragState>,
    /// Hover highlight (screen aid): the frontmost square under the
    /// pointer with the zone the pointer is in — or the square being
    /// dragged with its zone — `None` when the pointer is not over a
    /// square. Passed to [`crate::svg::build_screen_svg`], which changes the hovered square's
    /// fill (center) or outline (outline band) *inside the SVG*: nothing
    /// is drawn with egui, and the saved file (`build_save_svg`) never
    /// carries a hint.
    hint: Option<SquareHint>,
    /// Placement preview (screen aid): the ghost of the square a click
    /// with the **Add** tool would place — centered on the cursor, side
    /// `next_square_side` (the exact size the click will place —
    /// pre-rolled, consumed and re-rolled by `add_square_at`), the exact
    /// next palette color (`next_square_color`, shared with
    /// `add_square_at`); `None`
    /// when the Add tool is inactive, the pointer is off the image, or
    /// the button is really held (the commit frame and real holds — the
    /// phantom hold left by the eaten release of a native move/resize is
    /// not one; see `native_grab_release_lost`).
    /// Passed to [`crate::svg::build_screen_svg`], which draws it
    /// *inside the SVG* as a 50%-opacity (`PREVIEW_OPACITY`) dashed
    /// `<rect>` after the squares (on top): nothing is drawn with egui,
    /// and the saved file (`build_save_svg`) never carries a preview.
    preview: Option<Square>,
    /// Set while the terminating release of a native window move/resize
    /// we started is lost (the WM eats it during the pointer grab, so
    /// egui's `primary_down()` stays stuck `true` until the user's next
    /// real click): that "hold" is a *phantom* and must not hide the
    /// Add tool's placement ghost. Set by `window_move_or_resize`;
    /// cleared by the `primary_really_held` gate (in `interaction.rs`)
    /// once the down state recovers or a fresh press lands over the
    /// image — a press that cannot have initiated the native op.
    native_grab_release_lost: bool,
}

/// The feedback of the last Save and Load attempt: each is shown on its
/// button for a couple of seconds, then the label reverts.
struct FeedbackState {
    /// Last save attempt ([`Feedback`]: time, success, detail message).
    /// Shown on the Save button for a couple of seconds, then the label
    /// reverts to "Save".
    save: Option<Feedback>,
    /// Last load attempt ([`Feedback`]: time, success, detail message).
    /// Shown on the Load button for a couple of seconds, then the label
    /// reverts to "Load".
    load: Option<Feedback>,
}

/// The app: the document being edited (`doc`), its rasterized texture
/// and rebuild bookkeeping (`render`), the active tool and live pointer
/// state (`interaction`), and the Save/Load feedback labels
/// (`feedback`).
struct App {
    /// The document being edited: squares, view, the next-Add roll, RNG.
    doc: Document,
    /// The rasterized SVG texture and when it must be rebuilt.
    render: RenderState,
    /// The active tool and the live pointer state (pan, drag, hint,
    /// preview, phantom hold).
    interaction: InteractionState,
    /// The last Save/Load feedback labels.
    feedback: FeedbackState,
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
        Self::from_seed(seed)
    }

    /// Construct the app from a fixed RNG seed: `new` seeds from the
    /// system time (so "Add" differs between runs); the unit tests use a
    /// constant (`eframe::CreationContext` has no public constructor, so
    /// the tests can't call `new`).
    fn from_seed(seed: u64) -> Self {
        let mut app = Self {
            doc: Document {
                squares: Vec::new(),
                next_id: 1,
                next_square_side: 0.0,
                view: egui::Rect::from_min_size(egui::pos2(0.0, 0.0), egui::vec2(IMG_SIZE, IMG_SIZE)),
                rng: seed,
            },
            render: RenderState {
                rendered: egui::Rect::NOTHING,
                tex_size: egui::vec2(0.0_f32, 0.0_f32),
                img_size: egui::vec2(0.0_f32, 0.0_f32),
                svg_texture: None,
                svg_error: None,
                content_dirty: false,
            },
            interaction: InteractionState {
                tool: Tool::Select,
                panning: false,
                drag_state: None,
                hint: None,
                preview: None,
                native_grab_release_lost: false,
            },
            feedback: FeedbackState {
                save: None,
                load: None,
            },
        };
        // Pre-roll the side the first Add click will place: the placement
        // preview shows exactly that size (`add_square_at` consumes it
        // and rolls the next):
        app.doc.next_square_side = app.roll_square_side();
        app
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
        // The Save/Load labels depend on `feedback.save` / `feedback.load`
        // + the current time; compute them before the panel closure (which
        // borrows `self` mutably for `show_svg` / `add_square_at`).
        let now = ctx.input(|i| i.time);
        let (save_label, save_hover) = Self::feedback_label(
            &self.feedback.save,
            now,
            "Save",
            "Saved",
            "Save the current image as an SVG file",
        );
        let (load_label, load_hover) = Self::feedback_label(
            &self.feedback.load,
            now,
            "Load",
            "Loaded",
            "Load a saved SVG image (replaces the current image)",
        );

        egui::CentralPanel::default()
            .frame(egui::Frame::none()) // transparent: we paint the background ourselves
            .show(ctx, |ui| {
            // Rounded window background: the OS window is transparent, so only
            // this rounded rect is visible and the four corners stay see-through.
            ui.painter().rect_filled(
                ui.max_rect().shrink2(egui::vec2(1.0, 1.0)),
                egui::Rounding::same(WIN_RADIUS),
                egui::Color32::from_gray(30),
            );

            let panel = ui.max_rect();

            // The image rect and the button rects are computed *before* the
            // window interactions below, so the hit tests and the rendering
            // share one source of truth.
            let img_rect = image_rect(panel.width(), panel.height());
            let row = button_row(panel.width());
            let buttons = row.all();

            // Window move/resize, the resize-band cursor, and the
            // Add/Delete tool cursor — all claim-free (see the methods).
            // In full screen the window cannot be moved or resized (the
            // WM owns the full-screen state), so the window-level
            // interactions are inert: no StartDrag/BeginResize on press
            // (a press at the screen edge would otherwise be swallowed by
            // a resize band instead of reaching the image), no resize
            // cursor at the screen edges — the cursor is left unchanged —
            // and the Add/Delete crosshair is not shadowed by the bands.
            let full_screen = Self::is_full_screen(ctx);
            if !full_screen {
                self.window_move_or_resize(ctx, ui, panel, img_rect, &buttons);
                self.update_band_cursor(ui, panel, &buttons);
            }
            self.update_tool_cursor(ui, panel, img_rect, &buttons, !full_screen);

            // The SVG image with its movable squares (positioned below the
            // top button row, so it does not overlap the buttons).
            self.show_svg(ui, img_rect);

            // Top row (12 px gaps at the default 508 px width, shrinking to
            // 8 px at the minimum width): Save, Load, Add, Select, Delete,
            // Minimize, Fullscreen, Close — all y 10–38 (see `button_row`).
            self.tool_buttons(ui, row.add, row.select, row.delete);
            self.save_load_buttons(
                ctx,
                ui,
                (row.save, &save_label, &save_hover),
                (row.load, &load_label, &load_hover),
            );
            self.minimize_button(ctx, ui, row.minimize);
            self.full_screen_button(ctx, ui, row.fullscreen);
            self.close_button(ctx, ui, row.close);
        });
    }
}

impl App {
    /// The Add / Select / Delete tool buttons (top row, between Load and
    /// Close): each selects its tool — the active one renders in the
    /// "selected" state (the `active` flag of `round_button`).
    fn tool_buttons(
        &mut self,
        ui: &mut egui::Ui,
        add_rect: egui::Rect,
        select_rect: egui::Rect,
        delete_rect: egui::Rect,
    ) {
        // "Add" tool button (top row, between Load and Select): selects
        // the Add tool — while it is the active tool (rendered in the
        // "selected" state), a left click on the image places a new
        // square at the cursor position (see `update_add`).
        let add = text_button(ui, "add_button", add_rect, self.interaction.tool == Tool::Add, "Add");
        if add.clicked() {
            self.interaction.tool = Tool::Add;
        }
        add.on_hover_text("Add tool: left-click on the image to place a new square");

        // "Select" tool button (top row, between Add and Close): selects
        // the Select tool — the default; while it is the active tool,
        // a left press on a square moves it (center) or resizes it
        // (outline band) — grab-and-hold (see `update_square_drag`).
        let select =
            text_button(ui, "select_button", select_rect, self.interaction.tool == Tool::Select, "Select");
        if select.clicked() {
            self.interaction.tool = Tool::Select;
        }
        select.on_hover_text("Select tool: left-drag a square's center to move it, its edge to resize it");

        // "Delete" tool button (top row, between Select and Close):
        // selects the Delete tool — while it is the active tool, the
        // highlighted (frontmost) square under the cursor is removed
        // by a left click (see `update_delete`).
        let delete =
            text_button(ui, "delete_button", delete_rect, self.interaction.tool == Tool::Delete, "Delete");
        if delete.clicked() {
            self.interaction.tool = Tool::Delete;
        }
        delete.on_hover_text("Delete tool: left-click a square to remove it");
    }

    /// The "Save" and "Load" buttons (top row, left of the tool
    /// buttons): `save_svg` stores the current image via a native save
    /// dialog (rfd); `load_svg` replaces the current image with a saved
    /// one via a native open dialog. Each button is passed as
    /// `(rect, label, hover)`, where the label + hover pair are the
    /// (possibly feedback) texts computed in `update` (see
    /// `feedback_label`).
    fn save_load_buttons(
        &mut self,
        ctx: &egui::Context,
        ui: &mut egui::Ui,
        save: (egui::Rect, &str, &str),
        load: (egui::Rect, &str, &str),
    ) {
        let (save_rect, save_label, save_hover) = save;
        let (load_rect, load_label, load_hover) = load;

        // "Save" button (top left, mirrors the close button): saves the
        // current image (all squares, no grid, current viewBox) via a
        // native save dialog (rfd).
        let save = text_button(ui, "save_button", save_rect, false, save_label);
        if save.clicked() {
            self.save_svg(ctx);
        }
        save.on_hover_text(save_hover);

        // "Load" button (top row, right of Save, same style as the
        // other text buttons): opens a native open dialog (rfd),
        // extracts the JSON reconstruction metadata from the chosen
        // SVG, and replaces the current image with it (the current
        // squares are discarded, the saved viewBox is restored).
        let load = text_button(ui, "load_button", load_rect, false, load_label);
        if load.clicked() {
            self.load_svg(ctx);
        }
        load.on_hover_text(load_hover);
    }

    /// Round × button in the top-right corner (important for a borderless
    /// window!). The × is drawn as two centered line segments instead of
    /// a text glyph, so it is *geometrically* centered regardless of
    /// font metrics. The rect is pinned to the panel's full `max_rect`
    /// (a `with_layout` child ui starts at the parent's *current* layout
    /// cursor and would be pushed down by earlier widgets).
    fn close_button(&self, ctx: &egui::Context, ui: &mut egui::Ui, close_rect: egui::Rect) {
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
    }

    /// Round "Minimize" button (top row, between Delete and Fullscreen):
    /// sends the native `ViewportCommand::Minimized(true)` — the window
    /// manager iconifies the window (restoring is the WM's job, e.g. the
    /// taskbar; the app cannot un-minimize itself, so the button is
    /// one-way and has no "selected" state). The icon is a short
    /// horizontal line — the standard minimize glyph — drawn as a shape,
    /// never a text glyph (the same idiom as the Close × and the
    /// Fullscreen rect outline).
    fn minimize_button(&self, ctx: &egui::Context, ui: &mut egui::Ui, min_rect: egui::Rect) {
        let min = round_button(ui, "minimize_button", min_rect, false, |p, c, fg| {
            // One short horizontal line, slightly below the center (the
            // standard minimize position) — never a glyph.
            let half = 5.0;
            let stroke = egui::Stroke::new(2.0_f32, fg);
            p.line_segment(
                [c + egui::vec2(-half, 4.0), c + egui::vec2(half, 4.0)],
                stroke,
            );
        });
        if min.clicked() {
            ctx.send_viewport_cmd(egui::ViewportCommand::Minimized(true));
        }
        min.on_hover_text("Minimize");
    }

    /// Round full-screen toggle button (top row, left of Close). Clicking
    /// it toggles **real** full screen via the native
    /// `ViewportCommand::Fullscreen` (the winit backend enters borderless
    /// full screen on the current monitor, and on exit restores the
    /// window's remembered size *and* position). While full screen is
    /// active the button renders in the "selected" state (the `active`
    /// flag of `round_button`) with hover text "Exit full screen"; the
    /// active state is read from `viewport().fullscreen` — the real
    /// window state the backend reports every frame — so there is no
    /// App-side copy to keep in sync.
    fn full_screen_button(
        &mut self,
        ctx: &egui::Context,
        ui: &mut egui::Ui,
        full_rect: egui::Rect,
    ) {
        let active = Self::is_full_screen(ctx);
        let full = round_button(ui, "fullscreen_button", full_rect, active, |p, c, fg| {
            // A small landscape rounded-rect outline (a "screen" icon)
            // — drawn as a shape, like the Close × is two line
            // segments: never a glyph.
            p.rect_stroke(
                egui::Rect::from_center_size(c, egui::vec2(13.0_f32, 9.0_f32)),
                egui::Rounding::same(2.0_f32),
                egui::Stroke::new(2.0_f32, fg),
            );
        });
        if full.clicked() {
            self.toggle_full_screen(ctx);
        }
        full.on_hover_text(if active { "Exit full screen" } else { "Full screen" });
    }

    /// The real full-screen state of the window: the winit backend
    /// reports it as `viewport().fullscreen` (a `Some(bool)` refreshed
    /// every frame from the window's actual state); an unreported
    /// (`None`) backend counts as windowed.
    fn is_full_screen(ctx: &egui::Context) -> bool {
        ctx.input(|i| i.viewport().fullscreen == Some(true))
    }

    /// Toggle real full screen on/off: send the native
    /// `ViewportCommand::Fullscreen` with the opposite of the current
    /// state. The winit backend maps that to a borderless-fullscreen
    /// enter/leave — on entry the window covers the current monitor;
    /// on exit it returns to its remembered size and position. (The
    /// resize-based approach the toggle used to take sent only an
    /// `InnerSize` on exit, which the window manager ignored — the
    /// "can't exit full screen" bug.)
    fn toggle_full_screen(&self, ctx: &egui::Context) {
        ctx.send_viewport_cmd(egui::ViewportCommand::Fullscreen(!Self::is_full_screen(ctx)));
    }
}

fn main() -> eframe::Result<()> {
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_decorations(false) // borderless window (no title bar)
            .with_transparent(true) // transparent pixels for the rounded corners
            .with_inner_size([508.0, 464.0])
            .with_min_inner_size([WIN_MIN_WIDTH, WIN_MIN_HEIGHT]), // WM-enforced lower bound during the edge-resize
        ..Default::default()
    };
    eframe::run_native(
        "Squares",
        options,
        Box::new(|cc| Ok(Box::new(App::new(cc)))),
    )
}
