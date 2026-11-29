//! The button domain: the `Buttons` class — the two-row Save / Load /
//! Add / Line / Select / Delete / Minimize / Fullscreen / Close buttons
//! (row 1, top right: Minimize / Fullscreen / Close; row 2: the other
//! six),
//! the active tool (selected by the Add / Line / Select / Delete tool
//! buttons),
//! the row-1 center file-name label (`file_name_label` — the loaded or
//! last-saved file's name, "not saved" in a fresh session),
//! and the pure two-row geometry (`ButtonRects`, `button_rows`,
//! `round_button`).
//!
//! Every button is a shape-drawn icon (`round_button` + one of the
//! `*_icon` draw functions) — never a text label: Save a down arrow
//! into a tray, Load an up arrow out of a tray, Add a rectangle outline,
//! Select a
//! cursor arrow, Delete a trash can, Line two dots joined by a segment
//! (row 1 in `window.rs`: Minimize a short horizontal line, Fullscreen
//! a screen outline, Close an ×).

use std::borrow::Cow;

use eframe::egui;

use crate::layout::{MARGIN, ROW_1_BOTTOM, ROW_2_BOTTOM, ROW_2_TOP, ROW_HEIGHT, ROW_TOP};
use crate::model::Tool;

/// Corner radius for the pill buttons ([`round_button`]): a value large
/// enough that both short ends become full semicircles at any button size.
pub(crate) const PILL_RADIUS: f32 = 99.0_f32;

/// The two-row button layout for a window of a given width:
///
/// - **row 1** (y 10–38) — the window controls in the top-right corner:
///   Minimize / Fullscreen / Close (28 px each, fixed 7 px gaps, Close
///   flush with the right margin);
/// - **row 2** (y 48–76) — Save / Load / Add / Line / Select / Delete
///   (all 28×28 icon buttons), left-aligned from the left margin with
///   equal gaps — the gap is computed from the width and shrinks to
///   58.4 px at the minimum window width (`WIN_MIN_WIDTH`; the `MIN_GAP`
///   3 px clamp is a safety net below that).
///
/// At the default 508 px width this is Minimize 400–428, Fullscreen
/// 435–463, Close 470–498 (row 1, 7 px gaps) and Save 10–38,
/// Load 102–130, Add 194–222, Line 286–314, Select 378–406,
/// Delete 470–498 (row 2, 64 px gaps).
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct ButtonRects {
    /// The "Save" button (row 2, leftmost).
    pub(crate) save: egui::Rect,
    /// The "Load" button (right of Save).
    pub(crate) load: egui::Rect,
    /// The "Add" tool button (right of Load).
    pub(crate) add: egui::Rect,
    /// The "Select" tool button (right of Line).
    pub(crate) select: egui::Rect,
    /// The "Delete" tool button (right of Select).
    pub(crate) delete: egui::Rect,
    /// The "Line" tool button (right of Add).
    pub(crate) line: egui::Rect,
    /// The Minimize button (row 1, top right, left of Fullscreen).
    pub(crate) minimize: egui::Rect,
    /// The Fullscreen button (row 1, between Minimize and Close).
    pub(crate) fullscreen: egui::Rect,
    /// The Close button (row 1, top right, rightmost).
    pub(crate) close: egui::Rect,
}

impl ButtonRects {
    /// All nine rects in row order (Save … Close), for the claim-free hit
    /// tests that take `&[egui::Rect]` (`window_action_at`,
    /// `update_band_cursor`, `update_tool_cursor`).
    pub(crate) fn all(&self) -> [egui::Rect; 9] {
        [
            self.save,
            self.load,
            self.add,
            self.line,
            self.select,
            self.delete,
            self.minimize,
            self.fullscreen,
            self.close,
        ]
    }
}

/// Compute the [`ButtonRects`] for a window of the given width (see
/// [`ButtonRects`] for the row layout): row 1 (the window controls) with
/// fixed gaps, row 2 (the six icon buttons) with the width-adaptive gap.
pub(crate) fn button_rows(width: f32) -> ButtonRects {
    const ICON: f32 = 28.0_f32;
    const GAP_1: f32 = 7.0_f32;
    const MIN_GAP: f32 = 3.0_f32;
    // Row 1 (y 10–38, top right): the three window controls, fixed gaps,
    // Close flush with the right margin.
    let x_close = width - MARGIN - ICON;
    let x_fullscreen = x_close - ICON - GAP_1;
    let x_minimize = x_fullscreen - ICON - GAP_1;
    // Row 2 (y 48–76): the six icon buttons, left-aligned from the left
    // margin with equal width-adaptive gaps.
    let gap = ((width - 2.0_f32 * MARGIN - 6.0_f32 * ICON) / 5.0_f32).max(MIN_GAP);
    let row1 = |x: f32| {
        egui::Rect::from_min_max(egui::pos2(x, ROW_TOP), egui::pos2(x + ICON, ROW_1_BOTTOM))
    };
    let row2 = |x: f32| {
        egui::Rect::from_min_max(egui::pos2(x, ROW_2_TOP), egui::pos2(x + ICON, ROW_2_BOTTOM))
    };
    let x_save = MARGIN;
    let x_load = x_save + ICON + gap;
    let x_add = x_load + ICON + gap;
    let x_line = x_add + ICON + gap;
    let x_select = x_line + ICON + gap;
    let x_delete = x_select + ICON + gap;
    ButtonRects {
        save: row2(x_save),
        load: row2(x_load),
        add: row2(x_add),
        select: row2(x_select),
        delete: row2(x_delete),
        line: row2(x_line),
        minimize: row1(x_minimize),
        fullscreen: row1(x_fullscreen),
        close: row1(x_close),
    }
}

/// Draw a round button (the style shared by Save / Load / Add / Select /
/// Delete / Line / Minimize / Fullscreen / Close) and return its response.
///
/// `active` renders the "selected" state (used by the Add / Select /
/// Delete tool buttons so the active tool stays visibly selected): a solid
/// accent
/// background (slightly brighter on hover) with a white icon — distinct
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
pub(crate) fn round_button(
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
    // background (slightly brighter on hover) with a white icon; the
    // other buttons are gray with a light-blue hover highlight (white
    // icon on hover).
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
    ui.painter().rect_filled(rect, egui::Rounding::same(PILL_RADIUS), bg); // fully round
    draw(ui.painter(), rect.center(), fg);
    response
}

// The row-2 icon draws — a simple shape picture of each function
// (never a text glyph: the same shape-drawn idiom as the Minimize,
// Fullscreen and Close icons in `window.rs`, and shapes stay
// geometrically centered regardless of font metrics). Each matches
// `round_button`'s draw arguments `(painter, center, foreground)`, so
// it can be passed to `round_button` as-is.

/// Save: a down arrow into a tray — "write the image out to a file".
fn save_icon(p: &egui::Painter, c: egui::Pos2, fg: egui::Color32) {
    let stroke = egui::Stroke::new(1.8_f32, fg);
    // Shaft and arrowhead (pointing down), then the tray below.
    p.line_segment([c + egui::vec2(0.0, -6.5), c + egui::vec2(0.0, 2.5)], stroke);
    p.line_segment([c + egui::vec2(-3.5, -1.5), c + egui::vec2(0.0, 2.5)], stroke);
    p.line_segment([c + egui::vec2(3.5, -1.5), c + egui::vec2(0.0, 2.5)], stroke);
    p.line_segment([c + egui::vec2(-6.0, 5.5), c + egui::vec2(6.0, 5.5)], stroke);
}

/// Load: an up arrow out of a tray — "read an image in from a file"
/// (the mirror of [`save_icon`]).
fn load_icon(p: &egui::Painter, c: egui::Pos2, fg: egui::Color32) {
    let stroke = egui::Stroke::new(1.8_f32, fg);
    // Shaft and arrowhead (pointing up), then the tray below.
    p.line_segment([c + egui::vec2(0.0, 2.5), c + egui::vec2(0.0, -5.5)], stroke);
    p.line_segment([c + egui::vec2(-3.5, -1.5), c + egui::vec2(0.0, -5.5)], stroke);
    p.line_segment([c + egui::vec2(3.5, -1.5), c + egui::vec2(0.0, -5.5)], stroke);
    p.line_segment([c + egui::vec2(-6.0, 5.5), c + egui::vec2(6.0, 5.5)], stroke);
}

/// Add: a rectangle outline — "place a new square" (the object the
/// tool adds).
fn add_icon(p: &egui::Painter, c: egui::Pos2, fg: egui::Color32) {
    let stroke = egui::Stroke::new(1.5_f32, fg);
    p.rect_stroke(
        egui::Rect::from_center_size(c, egui::vec2(13.0_f32, 9.0_f32)),
        0.0,
        stroke,
    );
}

/// Select: the outline of a classic cursor arrow — the pointer a mouse
/// click uses. The polygon is not convex, so it is drawn as line
/// segments (not a filled shape).
fn select_icon(p: &egui::Painter, c: egui::Pos2, fg: egui::Color32) {
    let stroke = egui::Stroke::new(1.5_f32, fg);
    let points: [egui::Pos2; 7] = [
        c + egui::vec2(-6.0, -7.0), // tip
        c + egui::vec2(-6.0, 7.0),  // left side, down
        c + egui::vec2(-2.0, 2.5),  // notch in
        c + egui::vec2(0.0, 7.5),   // tail, lower left
        c + egui::vec2(2.0, 6.5),   // tail, lower right
        c + egui::vec2(0.0, 2.0),   // notch back
        c + egui::vec2(4.5, 2.0),   // right wing
    ];
    for w in points.windows(2) {
        p.line_segment([w[0], w[1]], stroke);
    }
    p.line_segment([points[6], points[0]], stroke); // close the outline
}

/// Delete: a trash can — lid, handle, body and two ribs.
fn delete_icon(p: &egui::Painter, c: egui::Pos2, fg: egui::Color32) {
    let stroke = egui::Stroke::new(1.5_f32, fg);
    // Lid.
    p.line_segment([c + egui::vec2(-6.5, -4.5), c + egui::vec2(6.5, -4.5)], stroke);
    // Handle.
    p.rect_stroke(
        egui::Rect::from_min_max(c + egui::vec2(-2.0, -7.0), c + egui::vec2(2.0, -4.5)),
        egui::Rounding::same(1.0_f32),
        stroke,
    );
    // Body.
    p.rect_stroke(
        egui::Rect::from_min_max(c + egui::vec2(-4.5, -2.5), c + egui::vec2(4.5, 6.5)),
        egui::Rounding::same(1.0_f32),
        stroke,
    );
    // Ribs.
    p.line_segment([c + egui::vec2(-1.5, -0.5), c + egui::vec2(-1.5, 4.5)], stroke);
    p.line_segment([c + egui::vec2(1.5, -0.5), c + egui::vec2(1.5, 4.5)], stroke);
}

/// Line: two dots (the connected centers) joined by a segment.
fn line_icon(p: &egui::Painter, c: egui::Pos2, fg: egui::Color32) {
    let stroke = egui::Stroke::new(1.5_f32, fg);
    let left = c + egui::vec2(-6.0, 0.0);
    let right = c + egui::vec2(6.0, 0.0);
    p.line_segment([left, right], stroke);
    p.circle_filled(left, 2.5_f32, fg);
    p.circle_filled(right, 2.5_f32, fg);
}

/// Draw the fresh Save/Load outcome (`Saved`/`Loaded`/`Failed`) as plain
/// text just to the right of the affected button, vertically centered on
/// it — the buttons themselves are icon-only, so the brief outcome that
/// used to replace the button's text label now sits beside it.
fn status_label(ui: &egui::Ui, rect: egui::Rect, status: Option<&str>) {
    if let Some(status) = status {
        ui.painter().text(
            egui::pos2(rect.max.x + 6.0, rect.center().y),
            egui::Align2::LEFT_CENTER,
            status,
            egui::FontId::proportional(12.0_f32),
            egui::Color32::from_gray(230),
        );
    }
}

/// The maximum width (px) of the row-1 file-name label at a given window
/// width: the label is centered in the row, and the row's window controls
/// (see [`button_rows`]) span from the Minimize button to the right
/// margin — keep the label clear of them (the same span is reserved on
/// the left; the right side is the binding one). Clamped to 60 px so the
/// label never gets a zero or negative width at degenerate widths.
///
/// Pure over the width, so it is unit-tested directly.
pub(crate) fn file_label_max_width(width: f32) -> f32 {
    let right_span = width - button_rows(width).minimize.min.x;
    (width - 2.0_f32 * right_span).max(60.0_f32)
}

/// Shrink `text` (dropping characters from the end, appending an
/// ellipsis) until it fits `max_width` px in the label font — so a long
/// file name can never collide with the row-1 window controls at narrow
/// widths.
///
/// Needs the egui font definitions (`ui.fonts`), so it is not
/// unit-tested (the repo's no-egui-`Context` test pattern).
fn truncate_to_width<'a>(ui: &egui::Ui, text: &'a str, max_width: f32) -> Cow<'a, str> {
    let font = egui::FontId::proportional(12.0_f32);
    let color = egui::Color32::from_gray(230);
    let fits = |s: &str| {
        // `font.clone()`: the closure must stay `Fn` (the font is not
        // `Copy` in egui 0.29), so capture the font by reference.
        ui.fonts(|f| f.layout_no_wrap(s.to_string(), font.clone(), color).size().x) <= max_width
    };
    if fits(text) {
        return Cow::Borrowed(text);
    }
    // Drop characters from the end (one at a time) until "prefix…" fits;
    // the byte indices of `char_indices` are character boundaries.
    for (i, _) in text.char_indices().rev() {
        let candidate = format!("{}…", &text[..i]);
        if fits(&candidate) || i == 0 {
            return Cow::Owned(candidate);
        }
    }
    Cow::Owned("…".to_owned())
}

/// Draw the current file name (the row-1 center label): the loaded or
/// last-saved file's name, so the user sees which file the image belongs
/// to — the app shell passes `"not saved"` in a fresh session (from
/// `FileIo::current_file`, `None` until the first successful save or
/// load).
///
/// Plain painter text (the `status_label` idiom — no layout space),
/// centered in row 1 (`width / 2`, the row's vertical center), 12 px in
/// the label gray. A name wider than `file_label_max_width(width)` is
/// truncated with an ellipsis (`truncate_to_width`); when `full_path` is
/// set it is shown as hover text over the label, so the full path stays
/// reachable. The hover claim sits over the row-1 center, where no other
/// widget is registered (the window controls are top-right, the canvas
/// starts below row 2).
pub(crate) fn file_name_label(
    ui: &mut egui::Ui,
    width: f32,
    name: &str,
    full_path: Option<&str>,
) {
    let font = egui::FontId::proportional(12.0_f32);
    let color = egui::Color32::from_gray(230);
    let text = truncate_to_width(ui, name, file_label_max_width(width));
    // The drawn text's width (for the hover region below) — measured
    // before `painter().text` moves `text` and `font`.
    let galley_width = ui
        .fonts(|f| f.layout_no_wrap(text.to_string(), font.clone(), color).size().x);
    let center = egui::pos2(width / 2.0, (ROW_TOP + ROW_1_BOTTOM) / 2.0);
    ui.painter().text(center, egui::Align2::CENTER_CENTER, text, font, color);
    if let Some(full_path) = full_path {
        // Hover region around the drawn text (measured width + 8 px
        // padding, row-1 height) — nothing else is registered over the
        // row-1 center, so the claim cannot steal any interaction.
        let rect =
            egui::Rect::from_center_size(center, egui::vec2(galley_width + 8.0_f32, ROW_HEIGHT));
        ui.interact(rect, egui::Id::new("file_name_label"), egui::Sense::hover())
            .on_hover_text(full_path);
    }
}

/// A Save/Load button click the app shell should route to the file I/O
/// class: the buttons own only the click detection, not the file I/O
/// (the `FileIo` class owns `save` / `load`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum IoAction {
    /// The Save button was clicked — the shell calls `FileIo::save`.
    Save,
    /// The Load button was clicked — the shell calls `FileIo::load`.
    Load,
}

/// The row-2 buttons: the six icon buttons (Save / Load / Add / Select /
/// Delete / Line), and the active tool selected by the Add / Select /
/// Delete / Line buttons. The Minimize, Fullscreen and Close buttons
/// are window-level controls and live in the `Window` class.
///
/// Save/Load clicks are reported back to the app shell as an `IoAction`
/// (which then calls `FileIo::save` / `load`) instead of performing the
/// file I/O here — the buttons do not know the file I/O class's API.
pub struct Buttons {
    /// The active left-mouse tool over the image (selected with the Add /
    /// Select / Delete / Line buttons in row 2): `Select` (the
    /// default) makes a left press on a square move it (center) or resize
    /// it (outline band) — grab-and-hold, see
    /// `ImageView::update_square_drag`; `Add` makes a left click on the
    /// image place a new square at the cursor position
    /// (`ImageView::update_add`); `Delete` makes a left click on the
    /// image remove the highlighted (frontmost) square under the cursor
    /// — or a placed line in empty image space (the delete target is
    /// highlighted on hover: the square's edge hover, or a darker,
    /// thicker stroke on the line)
    /// (`ImageView::update_delete`); `Line` makes a left click on a
    /// rectangle connect it with the pending rectangle (center to
    /// center) (`ImageView::update_line`). The active button renders a distinct
    /// "selected" state (the `active` flag of `round_button`).
    tool: Tool,
}

impl Buttons {
    pub fn new() -> Self {
        Self { tool: Tool::Select }
    }

    /// The active tool (the app shell passes it to the `ImageView`
    /// interaction methods each frame).
    pub fn tool(&self) -> Tool {
        self.tool
    }

    /// The Add / Line / Select / Delete tool buttons (row 2, between
    /// Load and the row end): each selects its tool — the active one
    /// renders in the "selected" state (the `active` flag of
    /// `round_button`).
    pub fn tool_buttons(
        &mut self,
        ui: &mut egui::Ui,
        add_rect: egui::Rect,
        line_rect: egui::Rect,
        select_rect: egui::Rect,
        delete_rect: egui::Rect,
    ) {
        // "Add" tool button (row 2, between Load and Line): selects
        // the Add tool — while it is the active tool (rendered in the
        // "selected" state), a left click on the image places a new
        // square at the cursor position (see `ImageView::update_add`).
        let add = round_button(ui, "add_button", add_rect, self.tool == Tool::Add, add_icon);
        if add.clicked() {
            self.tool = Tool::Add;
        }
        add.on_hover_text("Add tool: left-click on the image to place a new square");

        // "Line" tool button (row 2, right of Add, left of Select):
        // selects the Line tool — while it is the active tool, a left
        // click on a rectangle sets or cancels the pending endpoint, a
        // left click on a second rectangle connects the two centers, and
        // a left click on empty image space cancels (see
        // `ImageView::update_line`). The icon is two small circles (the
        // connected centers) joined by a segment — drawn as shapes,
        // never a glyph (the same idiom as the Minimize, Fullscreen and
        // Close icons).
        let line = round_button(ui, "line_button", line_rect, self.tool == Tool::Line, line_icon);
        if line.clicked() {
            self.tool = Tool::Line;
        }
        line.on_hover_text(
            "Line tool: left-click two rectangles to connect their centers (remove lines with the Delete tool)",
        );

        // "Select" tool button (row 2, between Line and Delete): selects
        // the Select tool — the default; while it is the active tool,
        // a left press on a square moves it (center) or resizes it
        // (outline band) — grab-and-hold (see `ImageView::update_square_drag`).
        let select =
            round_button(ui, "select_button", select_rect, self.tool == Tool::Select, select_icon);
        if select.clicked() {
            self.tool = Tool::Select;
        }
        select.on_hover_text("Select tool: left-drag a square's center to move it, its edge to resize it");

        // "Delete" tool button (row 2, right of Select, at the row end):
        // selects the Delete tool — while it is the active tool, the
        // highlighted (frontmost) square under the cursor is removed by
        // a left click, as is a placed line in empty image space (see
        // `ImageView::update_delete`).
        let delete =
            round_button(ui, "delete_button", delete_rect, self.tool == Tool::Delete, delete_icon);
        if delete.clicked() {
            self.tool = Tool::Delete;
        }
        delete.on_hover_text("Delete tool: hover highlights a square or a line, left-click removes it");
    }

    /// The "Save" and "Load" buttons (row 2, left of the tool
    /// buttons): clicking one returns the corresponding `IoAction` — the
    /// app shell routes it to `FileIo::save` (native save dialog, rfd) or
    /// `FileIo::load` (native open dialog, rfd). Each
    /// button is passed as `(rect, status, hover)`: `status` is the
    /// fresh attempt outcome (`Saved`/`Loaded`/`Failed`, `None` when no
    /// attempt is fresh) drawn as plain text just to the right of the
    /// button (the buttons are icon-only — see `status_label`), and
    /// `hover` is the hover text (the full detail message while the
    /// attempt is still fresh). Both are computed in the shell's
    /// `update` (see `Feedback::label`).
    pub fn save_load_buttons(
        &mut self,
        ui: &mut egui::Ui,
        save: (egui::Rect, Option<&str>, &str),
        load: (egui::Rect, Option<&str>, &str),
    ) -> Option<IoAction> {
        let (save_rect, save_status, save_hover) = save;
        let (load_rect, load_status, load_hover) = load;

        // "Save" button (row 2, leftmost): saves the
        // current image (all squares, no grid, current viewBox) via a
        // native save dialog (rfd). Icon: a down arrow into a tray
        // (`save_icon`).
        let save = round_button(ui, "save_button", save_rect, false, save_icon);
        status_label(ui, save_rect, save_status);
        let mut action = if save.clicked() { Some(IoAction::Save) } else { None };
        save.on_hover_text(save_hover);

        // "Load" button (row 2, right of Save, same icon-button style):
        // opens a native open dialog (rfd),
        // extracts the JSON reconstruction metadata from the chosen
        // SVG, and replaces the current image with it (the current
        // squares are discarded, the saved viewBox is restored). Icon:
        // an up arrow out of a tray (`load_icon`).
        let load = round_button(ui, "load_button", load_rect, false, load_icon);
        status_label(ui, load_rect, load_status);
        if load.clicked() {
            action = Some(IoAction::Load);
        }
        load.on_hover_text(load_hover);

        action
    }
}

#[cfg(test)]
#[path = "../test/buttons_tests.rs"]
mod tests;
