//! The button domain: the `Buttons` class — the two-row Save / Load /
//! Add / Select / Delete / Line / Minimize / Fullscreen / Close buttons
//! (row 1, top right: Minimize / Fullscreen / Close; row 2: the other
//! six),
//! the active tool (selected by the Add / Select / Delete / Line tool
//! buttons),
//! and the pure two-row geometry (`ButtonRects`, `button_rows`,
//! `round_button`, `text_button`).

use eframe::egui;

use crate::layout::{MARGIN, ROW_1_BOTTOM, ROW_2_BOTTOM, ROW_2_TOP, ROW_TOP};
use crate::model::Tool;

/// Corner radius for the pill buttons ([`round_button`]): a value large
/// enough that both short ends become full semicircles at any button size.
pub(crate) const PILL_RADIUS: f32 = 99.0_f32;

/// The two-row button layout for a window of a given width:
///
/// - **row 1** (y 10–38) — the window controls in the top-right corner:
///   Minimize / Fullscreen / Close (28 px each, fixed 7 px gaps, Close
///   flush with the right margin);
/// - **row 2** (y 48–76) — Save / Load / Add / Select / Delete (64 px
///   each) plus the 28 px Line, left-aligned from the left margin with
///   equal gaps — the gap is computed from the width and shrinks to
///   22.4 px at the minimum window width (`WIN_MIN_WIDTH`; the `MIN_GAP`
///   3 px clamp is a safety net below that).
///
/// At the default 508 px width this is Minimize 400–428, Fullscreen
/// 435–463, Close 470–498 (row 1, 7 px gaps) and Save 10–74,
/// Load 102–166, Add 194–258, Select 286–350, Delete 378–442,
/// Line 470–498 (row 2, 28 px gaps).
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct ButtonRects {
    /// The "Save" button (row 2, leftmost).
    pub(crate) save: egui::Rect,
    /// The "Load" button (right of Save).
    pub(crate) load: egui::Rect,
    /// The "Add" tool button (right of Load).
    pub(crate) add: egui::Rect,
    /// The "Select" tool button (right of Add).
    pub(crate) select: egui::Rect,
    /// The "Delete" tool button (right of Select).
    pub(crate) delete: egui::Rect,
    /// The "Line" tool button (28 px icon, right of Delete).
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
            self.select,
            self.delete,
            self.line,
            self.minimize,
            self.fullscreen,
            self.close,
        ]
    }
}

/// Compute the [`ButtonRects`] for a window of the given width (see
/// [`ButtonRects`] for the row layout): row 1 (the window controls) with
/// fixed gaps, row 2 (the main buttons) with the width-adaptive gap.
pub(crate) fn button_rows(width: f32) -> ButtonRects {
    const BTN: f32 = 64.0_f32;
    const ICON: f32 = 28.0_f32;
    const GAP_1: f32 = 7.0_f32;
    const MIN_GAP: f32 = 3.0_f32;
    // Row 1 (y 10–38, top right): the three window controls, fixed gaps,
    // Close flush with the right margin.
    let x_close = width - MARGIN - ICON;
    let x_fullscreen = x_close - ICON - GAP_1;
    let x_minimize = x_fullscreen - ICON - GAP_1;
    // Row 2 (y 48–76): the six main buttons, left-aligned from the left
    // margin with equal width-adaptive gaps.
    let gap =
        ((width - 2.0_f32 * MARGIN - (5.0_f32 * BTN + ICON)) / 5.0_f32).max(MIN_GAP);
    let row1 = |x: f32| {
        egui::Rect::from_min_max(egui::pos2(x, ROW_TOP), egui::pos2(x + ICON, ROW_1_BOTTOM))
    };
    let row2 = |x: f32, w: f32| {
        egui::Rect::from_min_max(egui::pos2(x, ROW_2_TOP), egui::pos2(x + w, ROW_2_BOTTOM))
    };
    let x_save = MARGIN;
    let x_load = x_save + BTN + gap;
    let x_add = x_load + BTN + gap;
    let x_select = x_add + BTN + gap;
    let x_delete = x_select + BTN + gap;
    let x_line = x_delete + BTN + gap;
    ButtonRects {
        save: row2(x_save, BTN),
        load: row2(x_load, BTN),
        add: row2(x_add, BTN),
        select: row2(x_select, BTN),
        delete: row2(x_delete, BTN),
        line: row2(x_line, ICON),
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
    ui.painter().rect_filled(rect, egui::Rounding::same(PILL_RADIUS), bg); // fully round
    draw(ui.painter(), rect.center(), fg);
    response
}

/// A labeled round button — the style of Save / Load / Add / Select /
/// Delete: [`round_button`] with `label` centered in a 14 pt proportional
/// font. The Line, Minimize, Fullscreen and Close buttons keep their
/// custom icon draws (the Line icon two small circles joined by a
/// segment, the Minimize icon a short horizontal line, the Fullscreen
/// icon a small landscape rounded-rect outline, the Close × two line
/// segments — never glyphs) and call `round_button` directly.
pub(crate) fn text_button(
    ui: &mut egui::Ui,
    id: &str,
    rect: egui::Rect,
    active: bool,
    label: &str,
) -> egui::Response {
    round_button(ui, id, rect, active, |p, c, fg| {
        p.text(
            c,
            egui::Align2::CENTER_CENTER,
            label,
            egui::FontId::proportional(14.0_f32),
            fg,
        );
    })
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

/// The top-row buttons: Save / Load / Add / Select / Delete (the five
/// text buttons) plus the 28 px Line icon button, and the active tool
/// selected by the Add / Select / Delete / Line buttons. The Minimize,
/// Fullscreen and Close buttons are window-level controls and live in
/// the `Window` class.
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
    /// (`ImageView::update_delete`); `Line` makes a left click on a
    /// rectangle connect it with the pending rectangle (center to
    /// center) and a left click on a placed line remove it
    /// (`ImageView::update_line`). The active button renders a distinct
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

    /// The Add / Select / Delete / Line tool buttons (row 2, between
    /// Load and the row end): each selects its tool — the active one
    /// renders in the "selected" state (the `active` flag of
    /// `round_button`).
    pub fn tool_buttons(
        &mut self,
        ui: &mut egui::Ui,
        add_rect: egui::Rect,
        select_rect: egui::Rect,
        delete_rect: egui::Rect,
        line_rect: egui::Rect,
    ) {
        // "Add" tool button (row 2, between Load and Select): selects
        // the Add tool — while it is the active tool (rendered in the
        // "selected" state), a left click on the image places a new
        // square at the cursor position (see `ImageView::update_add`).
        let add = text_button(ui, "add_button", add_rect, self.tool == Tool::Add, "Add");
        if add.clicked() {
            self.tool = Tool::Add;
        }
        add.on_hover_text("Add tool: left-click on the image to place a new square");

        // "Select" tool button (row 2, between Add and Delete): selects
        // the Select tool — the default; while it is the active tool,
        // a left press on a square moves it (center) or resizes it
        // (outline band) — grab-and-hold (see `ImageView::update_square_drag`).
        let select =
            text_button(ui, "select_button", select_rect, self.tool == Tool::Select, "Select");
        if select.clicked() {
            self.tool = Tool::Select;
        }
        select.on_hover_text("Select tool: left-drag a square's center to move it, its edge to resize it");

        // "Delete" tool button (row 2, between Select and Line):
        // selects the Delete tool — while it is the active tool, the
        // highlighted (frontmost) square under the cursor is removed
        // by a left click (see `ImageView::update_delete`).
        let delete =
            text_button(ui, "delete_button", delete_rect, self.tool == Tool::Delete, "Delete");
        if delete.clicked() {
            self.tool = Tool::Delete;
        }
        delete.on_hover_text("Delete tool: left-click a square to remove it");

        // "Line" tool button (row 2, right of Delete):
        // selects the Line tool — while it is the active tool, a left
        // click on a rectangle sets or cancels the pending endpoint, a
        // left click on a second rectangle connects the two centers,
        // and a left click on a placed line removes it (see
        // `ImageView::update_line`). The icon is two small circles (the
        // connected centers) joined by a segment — drawn as shapes,
        // never a glyph (the same idiom as the Minimize, Fullscreen and
        // Close icons).
        let line =
            round_button(ui, "line_button", line_rect, self.tool == Tool::Line, |p, c, fg| {
                let stroke = egui::Stroke::new(1.5_f32, fg);
                let left = c + egui::vec2(-6.0, 0.0);
                let right = c + egui::vec2(6.0, 0.0);
                p.line_segment([left, right], stroke);
                p.circle_filled(left, 2.5_f32, fg);
                p.circle_filled(right, 2.5_f32, fg);
            });
        if line.clicked() {
            self.tool = Tool::Line;
        }
        line.on_hover_text(
            "Line tool: left-click two rectangles to connect their centers, or click a placed line to remove it",
        );
    }

    /// The "Save" and "Load" buttons (row 2, left of the tool
    /// buttons): clicking one returns the corresponding `IoAction` — the
    /// app shell routes it to `FileIo::save` (native save dialog, rfd) or
    /// `FileIo::load` (native open dialog, rfd). Each
    /// button is passed as `(rect, label, hover)`, where the label +
    /// hover pair are the (possibly feedback) texts computed in the
    /// shell's `update` (see `Feedback::label`).
    pub fn save_load_buttons(
        &mut self,
        ui: &mut egui::Ui,
        save: (egui::Rect, &str, &str),
        load: (egui::Rect, &str, &str),
    ) -> Option<IoAction> {
        let (save_rect, save_label, save_hover) = save;
        let (load_rect, load_label, load_hover) = load;

        // "Save" button (row 2, leftmost): saves the
        // current image (all squares, no grid, current viewBox) via a
        // native save dialog (rfd).
        let save = text_button(ui, "save_button", save_rect, false, save_label);
        let mut action = if save.clicked() { Some(IoAction::Save) } else { None };
        save.on_hover_text(save_hover);

        // "Load" button (row 2, right of Save, same style as the
        // other text buttons): opens a native open dialog (rfd),
        // extracts the JSON reconstruction metadata from the chosen
        // SVG, and replaces the current image with it (the current
        // squares are discarded, the saved viewBox is restored).
        let load = text_button(ui, "load_button", load_rect, false, load_label);
        if load.clicked() {
            action = Some(IoAction::Load);
        }
        load.on_hover_text(load_hover);

        action
    }
}

#[cfg(test)]
#[path = "../tests/unit/buttons_tests.rs"]
mod tests;
