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
//! - Save/Load clicks (`Buttons::save_load_buttons` → [`IoAction`]) are
//!   routed to the `FileIo` class's `save` / `load`;
//! - the active tool (`Buttons::tool`) is passed to the image view's
//!   per-frame interaction methods;
//! - the phantom-hold flag (`Window::grab_release_lost_mut`) is threaded
//!   into `ImageView::show_svg` → `update_add`.

use eframe::egui;

use crate::buttons::{Buttons, IoAction, Tooltips, button_rows, file_name_label};
use crate::feedback::Feedback;
use crate::file_io::{FileIo, file_name_of};
use crate::image_view::{ImageView, image_rect};
use crate::window::{WIN_RADIUS, Window};

/// The app shell (see the module docs): the window, the buttons, the
/// image view and the file I/O, composed into the single type eframe
/// drives.
pub struct App {
    /// Whole-window move/resize, the resize-band cursor, and the Close /
    /// Minimize / Fullscreen control buttons.
    window: Window,
    /// Save / Load / Add / Line / Select / Delete and the active tool.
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
        // the loaded or last-saved file's name, "not saved" in a fresh
        // session (no successful save or load yet). Owned strings,
        // because the panel closure borrows `self` mutably.
        let (file_label, file_path) = match self.io.current_file() {
            Some(path) => (file_name_of(path), Some(path.display().to_string())),
            None => ("not saved".to_owned(), None),
        };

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
                self.image.show_svg(
                    ui,
                    img_rect,
                    self.buttons.tool(),
                    self.window.grab_release_lost_mut(),
                );

                // Two button rows (see `button_rows`): row 1 (y 10–38)
                // holds the window controls in the top-right corner —
                // Minimize 400–428, Fullscreen 435–463, Close 470–498 (fixed
                // 7 px gaps); row 2 (y 48–76) holds the six icon buttons
                // Save, Load, Add, Line, Select, Delete (64 px gaps at the
                // default 508 px width, 58.4 px at the minimum width).
                // The button tooltips: collected over the rows and drawn
                // last, on top of everything (see `Tooltips`).
                let mut tips = Tooltips::new(panel.width());
                self.buttons.tool_buttons(
                    ui,
                    rows.add,
                    rows.line,
                    rows.select,
                    rows.delete,
                    &mut tips,
                );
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

                // Row-1 center file-name label: the loaded or last-saved
                // file's name ("not saved" until the first successful save
                // or load), centered in row 1 between the left edge and the
                // window controls (see `file_name_label`).
                file_name_label(
                    ui,
                    panel.width(),
                    &file_label,
                    file_path.as_deref(),
                    &mut tips,
                );

                // The tooltips last — on top of every button and the
                // image (geometric gate — see `Tooltips`).
                tips.draw(ui);
            });
    }
}
