//! The app shell: composes the four domain classes — the window
//! ([`crate::window::Window`]), the top-row buttons
//! ([`crate::buttons::Buttons`]), the SVG image
//! ([`crate::image_view::ImageView`]), and the file I/O
//! ([`crate::file_io::FileIo`]) — and drives them in the
//! per-frame order egui's registration and hit tests expect.
//!
//! The shell owns no app state of its own (eframe needs one concrete
//! root type). It only *routes* between the classes:
//!
//! - the async routing worker — `ImageView::ensure_routing_worker`
//!   spawns the dedicated routing thread on the first frame (with the
//!   egui context for its repaint wake-up — see
//!   [`crate::routing::worker`]); every frame's routing pump runs inside
//!   `ImageView::show_svg`, so the UI never blocks on the router;
//! - Save/Load clicks (`Buttons::save_load_buttons` → [`IoAction`]) are
//!   routed to the `FileIo` class's `save` / `load`;
//! - the per-frame tool input ([`crate::image_view::ToolFrame`]) is
//!   built each frame from the active tool and the Color tool's input
//!   (the selected color and the open dropdown's rect, built from
//!   `Buttons::tool` / `color` / `color_menu_open` as
//!   [`crate::image_view::ColorTool`]) and the phantom-hold state
//!   (`Window::grab_release_mut`), and threaded into
//!   `ImageView::show_svg` (→ `update_add` / `update_color`); the Color
//!   dropdown itself is drawn by `Buttons::color_menu` after the canvas
//!   claim (so a swatch over the image wins its click);

use eframe::egui;

use crate::buttons::{Buttons, IoAction, Tooltips, button_rows, file_name_label, hover_label};
use crate::feedback::Feedback;
use crate::file_io::{FileIo, file_format_version_string, file_name_of};
use crate::image_view::{ColorTool, ImageView, ToolFrame, image_rect};
use crate::window::{WIN_RADIUS, Window};

/// The app shell (see the module docs): the window, the buttons, the
/// image view and the file I/O, composed into the single type eframe
/// drives.
pub struct App {
    /// Whole-window move/resize, the resize-band cursor, and the Close /
    /// Minimize / Fullscreen control buttons.
    window: Window,
    /// Save / Load / Add / Line / Color / Select / Delete and the active
    /// tool (plus the Color tool's selected color and dropdown state).
    buttons: Buttons,
    /// The SVG image: document, texture, zoom/pan, square interaction.
    image: ImageView,
    /// The file I/O: Save/Load dialogs, file read/write, the saved-file
    /// format, and the feedback status shown next to the two icon
    /// buttons.
    io: FileIo,
}

impl App {
    /// Construct the app: seeds the image view's RNG from the system time
    /// (so "Add" differs between runs); the domain classes start in their
    /// default states.
    pub fn new(_cc: &eframe::CreationContext<'_>) -> Self {
        // Seed the RNG so "Add" differs between runs; keep it non-zero
        // (xorshift needs state != 0).
        let seed = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_secs() ^ (d.subsec_nanos() as u64))
            .unwrap_or(0x9E37_79B9_7F4A_7C15_u64)
            | 1_u64;
        Self {
            window: Window::new(),
            buttons: Buttons::new(),
            image: ImageView::from_seed(seed),
            io: FileIo::new(),
        }
    }
}

impl eframe::App for App {
    /// eframe's default clear color is nearly OPAQUE (rgba 12,12,12,180) —
    /// that is why the corners of the rounded window looked black.
    /// Clearing with alpha 0 makes everything egui does not paint (the
    /// corners outside the rounded rectangle) truly see-through to the
    /// desktop.
    fn clear_color(&self, _visuals: &egui::Visuals) -> [f32; 4] {
        [0.0, 0.0, 0.0, 0.0]
    }

    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        // The async routing worker (see `crate::routing::worker`): the
        // first frame spawns it with the egui context (the worker needs
        // the context clone for its repaint wake-up); from then on the
        // whole-document routing runs on its own thread and the UI never
        // blocks on it — `ImageView::show_svg` pumps it per frame.
        self.image.ensure_routing_worker(ctx);

        // The Save/Load status texts depend on the file I/O's feedback
        // entries + the current time; compute them before the panel
        // closure (which borrows `self` mutably for `show_svg` /
        // the button widgets).
        let now = ctx.input(|i| i.time);
        let (save_status, save_hover) =
            Feedback::label(self.io.save_feedback(), now, "Saved", "Save the image");
        let (load_status, load_hover) =
            Feedback::label(self.io.load_feedback(), now, "Loaded", "Load an image");
        // The row-1 center file-name label (see `file_name_label`):
        // the loaded or last-saved file's name — "not saved" in a fresh
        // session (no successful save or load yet) — followed by the
        // saved-file format version (`FILE_FORMAT_VERSION` as a string).
        // Owned strings, because the panel closure borrows `self`
        // mutably.
        let (file_label, file_path) = match self.io.current_file() {
            Some(path) => (file_name_of(path), Some(path.display().to_string())),
            None => ("not saved".to_owned(), None),
        };
        let format_version = file_format_version_string();

        // The clipboard / paste-mode keys (**Ctrl-C** copy, **Ctrl-V**
        // paste mode, **Escape** cancel → `copy_selection` / `paste_arm`
        // / `cancel_paste`); `clipboard_keys` carries the egui-winit
        // clipboard-shortcut gotcha that makes this more than a plain
        // `key_pressed` check.
        let (copy_key, paste_key, escape_key) = ctx.input(clipboard_keys);
        if copy_key {
            self.image.copy_selection();
        }
        if paste_key {
            self.image.paste_arm();
        }
        if escape_key {
            // Only meaningful while paste mode is armed — `cancel_paste`
            // is a no-op otherwise.
            self.image.cancel_paste();
        }

        egui::CentralPanel::default()
            .frame(egui::Frame::none()) // transparent: we paint the background ourselves
            .show(ctx, |ui| {
                // Rounded window background: the OS window is transparent, so
                // only this rounded rect is visible and the four corners stay
                // see-through.
                ui.painter().rect_filled(
                    ui.max_rect().shrink2(egui::vec2(1.0, 1.0)),
                    egui::Rounding::same(WIN_RADIUS),
                    egui::Color32::from_gray(30),
                );

                let panel = ui.max_rect();

                // The image rect and the button rects are computed *before*
                // the window interactions below, so the hit tests and the
                // rendering share one source of truth.
                let img_rect = image_rect(panel.width(), panel.height());
                let rows = button_rows(panel.width());
                let buttons = rows.all();

                // Window move/resize, the resize-band cursor, and the
                // Add/Delete tool cursor — all claim-free (see the methods).
                // In full screen the window cannot be moved or resized (the
                // WM owns the full-screen state), so the window-level
                // interactions are inert: no StartDrag/BeginResize on press
                // (a press at the screen edge would otherwise be swallowed
                // by a resize band instead of reaching the image), no resize
                // cursor at the screen edges — the cursor is left unchanged —
                // and the Add/Delete crosshair is not shadowed by the bands.
                let full_screen = Window::is_full_screen(ctx);
                if !full_screen {
                    self.window
                        .move_or_resize(ctx, ui, panel, img_rect, &buttons);
                    self.window.update_band_cursor(ui, panel, &buttons);
                }
                self.image.update_tool_cursor(
                    ui,
                    panel,
                    img_rect,
                    &buttons,
                    !full_screen,
                    self.buttons.tool(),
                );

                // The SVG image with its movable squares (positioned below
                // the two top button rows, so it does not overlap the
                // buttons).
                // Registered *before* the button widgets, so the buttons win
                // the corner slivers they share (Close in the top-right
                // corner; for the claimed widgets, egui registration order =
                // hit priority, last = topmost).
                // The per-frame tool input for the canvas (see
                // `ToolFrame`): the active tool and the Color tool's
                // state from the `Buttons` class — the open dropdown's
                // rect makes the claim-free `update_color` exclude a
                // pointer over it (the swatch claims — registered
                // after this canvas claim, below — win the click; the
                // exclusion is geometric) — and the Add tool's
                // phantom-hold state from the `Window` class.
                let tool_frame = ToolFrame {
                    tool: self.buttons.tool(),
                    grab: self.window.grab_release_mut(),
                    color_tool: ColorTool {
                        color: self.buttons.color(),
                        menu: self
                            .buttons
                            .color_menu_open()
                            .then(|| self.buttons.color_menu_rect(rows.color, panel.width())),
                    },
                };
                self.image.show_svg(ui, img_rect, tool_frame);

                // The two button rows (see `button_rows`): row 1 the
                // window controls, row 2 the seven icon buttons. The
                // tooltips are collected over them and drawn last, on
                // top of everything (see `Tooltips`).
                let mut tips = Tooltips::new(panel.width());
                self.buttons.tool_buttons(ui, rows, &mut tips);
                // The Color dropdown's swatch claims register after the
                // canvas claim, so a swatch over the image wins the
                // click (see `color_menu`).
                self.buttons.color_menu(ui, rows.color);
                // Save/Load: the buttons report the click, the shell routes
                // it to the file I/O class.
                match self.buttons.save_load_buttons(
                    ui,
                    (rows.save, save_status.as_deref(), &save_hover),
                    (rows.load, load_status.as_deref(), &load_hover),
                    &mut tips,
                ) {
                    Some(IoAction::Save) => self.io.save(ctx, &self.image),
                    Some(IoAction::Load) => self.io.load(ctx, &mut self.image),
                    None => {}
                }
                self.window
                    .minimize_button(ctx, ui, rows.minimize, &mut tips);
                self.window
                    .full_screen_button(ctx, ui, rows.fullscreen, &mut tips);
                self.window.close_button(ctx, ui, rows.close, &mut tips);

                // The hover readout right of the Delete button (row
                // 2): the cursor's SVG coordinates + the hovered
                // rect/line id (`hover_label` — plain painter text in
                // the strip `button_rows` reserves for it, computed by
                // `ImageView::show_svg` earlier this frame; `None`
                // while the pointer is off the image draws nothing).
                let readout = self.image.hover_readout();
                hover_label(ui, rows.delete, panel.width(), readout.as_ref());

                // Row-1 center file-name label: the loaded or last-saved
                // file's name ("not saved" until the first successful save
                // or load) followed by the saved-file format version,
                // centered in row 1 between the left edge and the window
                // controls (see `file_name_label`).
                file_name_label(
                    ui,
                    panel.width(),
                    &file_label,
                    &format_version,
                    file_path.as_deref(),
                    &mut tips,
                );

                // The tooltips last — on top of every button and the
                // image (geometric gate — see `Tooltips`).
                tips.draw(ui);
            });
    }
}

/// The per-frame copy/paste/cancel key state for [`eframe::App::update`] —
/// `(copy, paste, escape)` — as a pure function of the frame's input, so
/// the detection logic is unit-testable (`test/app_tests.rs`) without an
/// eframe `Frame`.
///
/// The layers, in order of reliability (see the comment at the call site
/// for the egui-winit clipboard-shortcut gotcha in full):
///
/// - **copy:** `Event::Copy` — egui-winit converts the Ctrl+C key *press*
///   into this platform event unconditionally (no system-clipboard
///   involvement), so it is the reliable primary signal; the raw
///   `key_pressed(C)` disjunct covers the modifier-lag case where
///   egui-winit did not intercept the press (and other platforms that
///   deliver raw presses),
/// - **paste:** `Event::Paste` — egui-winit converts the Ctrl+V key
///   *press* into this platform event, but **only when the system
///   clipboard is non-empty** — the app's own clipboard is independent of
///   the system one, so an empty system clipboard would swallow the
///   shortcut entirely; the raw-key disjuncts cover that hole: the
///   press (the non-intercepted case) and the **release** with the
///   command modifier held (the release event always arrives as a raw
///   `Event::Key`, whatever the system clipboard holds — the one signal
///   that survives the interception),
/// - **escape:** the raw `key_pressed(Escape)` (never intercepted).
///
/// The dispatch is idempotent, so a tap that lights up two disjuncts on
/// two frames (the `Event::Paste` press and the raw release) merely
/// re-arms paste mode — no state change.
pub(crate) fn clipboard_keys(input: &egui::InputState) -> (bool, bool, bool) {
    let copy = input
        .events
        .iter()
        .any(|ev| matches!(ev, egui::Event::Copy))
        || (input.modifiers.command && input.key_pressed(egui::Key::C));
    let paste = input
        .events
        .iter()
        .any(|ev| matches!(ev, egui::Event::Paste(_)))
        || (input.modifiers.command
            && (input.key_pressed(egui::Key::V) || input.key_released(egui::Key::V)));
    let escape = input.key_pressed(egui::Key::Escape);
    (copy, paste, escape)
}

#[cfg(test)]
#[path = "../test/app_tests.rs"]
pub(crate) mod tests;
