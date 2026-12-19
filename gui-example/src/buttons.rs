//! The button domain: the `Buttons` class — the two-row Save / Load /
//! Add / Line / Color / Select / Delete / Minimize / Fullscreen / Close
//! buttons (row 1, top right: Minimize / Fullscreen / Close; row 2:
//! the other seven),
//! the active tool (selected by the Add / Line / Color / Select /
//! Delete tool buttons),
//! the row-1 center file-name label (`file_name_label` — the loaded or
//! last-saved file's name, "not saved" in a fresh session),
//! the button tooltips (`Tooltips` — collected over the buttons, drawn
//! last, gated on the geometric pointer test so they survive the
//! phantom hold),
//! and the pure two-row geometry (`ButtonRects`, `button_rows`,
//! `round_button`).
//!
//! Every button is a shape-drawn icon (`round_button` + one of the icon
//! fns in `icons.rs`) — never a text label: Save a down arrow into a
//! tray, Load an up arrow out of a tray, Add a rectangle outline, Select
//! a cursor arrow, Delete a trash can, Line two dots joined by a segment,
//! Color an artist palette in the currently selected color (row 1:
//! Minimize a short horizontal line, Fullscreen a screen outline, Close
//! an ×).

use std::borrow::Cow;

use eframe::egui;

use crate::icons::{
    add_icon, color_icon, delete_icon, line_icon, load_icon, save_icon, select_icon,
};
use crate::input::PointerFrame;
use crate::layout::{MARGIN, ROW_1_BOTTOM, ROW_2_BOTTOM, ROW_2_TOP, ROW_HEIGHT, ROW_TOP};
use crate::model::{COLOR_CHOICES, DEFAULT_COLOR, Tool};

/// Corner radius for the pill buttons ([`round_button`]): a value large
/// enough that both short ends become full semicircles at any button size.
pub(crate) const PILL_RADIUS: f32 = 99.0_f32;

/// Number of buttons in row 1 (the top-right window controls): Minimize
/// / Fullscreen / Close.
pub(crate) const ROW_1_BUTTONS: usize = 3;

/// Number of buttons in row 2 (the icon buttons): Save / Load / Add /
/// Line / Color / Select / Delete.
pub(crate) const ROW_2_BUTTONS: usize = 7;

/// The Color button's 9-swatch dropdown geometry (`color_menu`): 22 px
/// swatches, 6 px gaps, all 9 `COLOR_CHOICES` in one row, 8 px padding
/// around the swatches.
pub(crate) const SWATCH_SIZE: f32 = 22.0_f32;
pub(crate) const SWATCH_GAP: f32 = 6.0_f32;
/// All swatches on a single row — keeps the dropdown one row even if
/// the palette grows.
pub(crate) const SWATCHES_PER_ROW: usize = COLOR_CHOICES.len();
pub(crate) const MENU_PAD: f32 = 8.0_f32;

/// The two-row button layout for a window of a given width:
///
/// - **row 1** (y 10–38) — the window controls in the top-right corner:
///   Minimize / Fullscreen / Close (28 px each, fixed 7 px gaps, Close
///   flush with the right margin);
/// - **row 2** (y 48–76) — Save / Load / Add / Line / Color / Select /
///   Delete (all 28×28 icon buttons), left-aligned from the left margin
///   with equal gaps — the gap is computed from the width and shrinks
///   to 44 px at the minimum window width (`WIN_MIN_WIDTH`; the
///   `MIN_GAP` 3 px clamp is a safety net below that).
///
/// At the default 508 px width this is Minimize 400–428, Fullscreen
/// 435–463, Close 470–498 (row 1, 7 px gaps) and Save 10–38,
/// Load 86.67–114.67, Add 163.33–191.33, Line 240–268,
/// Color 316.67–344.67, Select 393.33–421.33, Delete 470–498 (row 2,
/// 48.67 px gaps).
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct ButtonRects {
    /// The "Save" button (row 2, leftmost).
    pub(crate) save: egui::Rect,
    /// The "Load" button (right of Save).
    pub(crate) load: egui::Rect,
    /// The "Add" tool button (right of Load).
    pub(crate) add: egui::Rect,
    /// The "Line" tool button (right of Add).
    pub(crate) line: egui::Rect,
    /// The "Color" tool button (right of Line).
    pub(crate) color: egui::Rect,
    /// The "Select" tool button (right of Color).
    pub(crate) select: egui::Rect,
    /// The "Delete" tool button (right of Select).
    pub(crate) delete: egui::Rect,
    /// The Minimize button (row 1, top right, left of Fullscreen).
    pub(crate) minimize: egui::Rect,
    /// The Fullscreen button (row 1, between Minimize and Close).
    pub(crate) fullscreen: egui::Rect,
    /// The Close button (row 1, top right, rightmost).
    pub(crate) close: egui::Rect,
}

impl ButtonRects {
    /// All ten rects in row order (Save … Close), for the claim-free hit
    /// tests that take `&[egui::Rect]` (`window_action_at`,
    /// `update_band_cursor`, `update_tool_cursor`).
    pub(crate) fn all(&self) -> [egui::Rect; ROW_1_BUTTONS + ROW_2_BUTTONS] {
        [
            self.save,
            self.load,
            self.add,
            self.line,
            self.color,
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
/// fixed gaps, row 2 (the seven icon buttons) with the width-adaptive
/// gap.
pub(crate) fn button_rows(width: f32) -> ButtonRects {
    const ICON: f32 = 28.0_f32;
    const GAP_1: f32 = 7.0_f32;
    const MIN_GAP: f32 = 3.0_f32;
    // Row 1 (y 10–38, top right): the window controls (`ROW_1_BUTTONS`),
    // fixed gaps, Close flush with the right margin. `row1_x` indexes
    // them from the right: 0 = Close, `ROW_1_BUTTONS - 1` = the
    // leftmost.
    let x_close = width - MARGIN - ICON;
    let row1_x = |i: usize| x_close - i as f32 * (ICON + GAP_1);
    // Row 2 (y 48–76): the icon buttons (`ROW_2_BUTTONS`), left-aligned
    // from the left margin with equal width-adaptive gaps — the gap
    // derives from the count, so adding a button only needs the count
    // bumped. `row2_x` indexes them from the left: 0 = Save,
    // `ROW_2_BUTTONS - 1` = the rightmost.
    let gap = ((width - 2.0_f32 * MARGIN - ROW_2_BUTTONS as f32 * ICON)
        / (ROW_2_BUTTONS - 1) as f32)
        .max(MIN_GAP);
    let row2_x = |i: usize| MARGIN + i as f32 * (ICON + gap);
    let row1 = |x: f32| {
        egui::Rect::from_min_max(egui::pos2(x, ROW_TOP), egui::pos2(x + ICON, ROW_1_BOTTOM))
    };
    let row2 = |x: f32| {
        egui::Rect::from_min_max(egui::pos2(x, ROW_2_TOP), egui::pos2(x + ICON, ROW_2_BOTTOM))
    };
    ButtonRects {
        save: row2(row2_x(0)),
        load: row2(row2_x(1)),
        add: row2(row2_x(2)),
        line: row2(row2_x(3)),
        color: row2(row2_x(4)),
        select: row2(row2_x(5)),
        delete: row2(row2_x(6)),
        minimize: row1(row1_x(ROW_1_BUTTONS - 1)),
        fullscreen: row1(row1_x(ROW_1_BUTTONS - 2)),
        close: row1(row1_x(0)),
    }
}

/// Draw a round button (the style shared by Save / Load / Add / Line /
/// Color / Select / Delete / Minimize / Fullscreen / Close) and return
/// its response.
///
/// `active` renders the "selected" state (used by the Add / Line / Color
/// / Select / Delete tool buttons so the active tool stays visibly
/// selected): a solid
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
    ui.painter()
        .rect_filled(rect, egui::Rounding::same(PILL_RADIUS), bg); // fully round
    draw(ui.painter(), rect.center(), fg);
    response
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
        ui.fonts(|f| {
            f.layout_no_wrap(s.to_string(), font.clone(), color)
                .size()
                .x
        }) <= max_width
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
/// last-saved file's name — the app shell passes `"not saved"` in a
/// fresh session (from `FileIo::current_file`, `None` until the first
/// successful save or load) — followed by the saved-file format version
/// (from `file_io::file_format_version_string`), so the user sees which
/// file the image belongs to and in which format version it was saved.
///
/// Plain painter text (the `status_label` idiom — no layout space),
/// centered in row 1 (`width / 2`, the row's vertical center), 12 px in
/// the label gray. The label is `"{name} — {version}"`: the version is
/// always fully visible, so the name gets the remainder of the
/// `file_label_max_width(width)` budget and is truncated with an
/// ellipsis (`truncate_to_width`); when `full_path` is set it is
/// registered as a [`Tooltips`] entry over the drawn text, so the full
/// path stays reachable — a geometric tooltip, no egui claim (the row-1
/// center stays claim-free).
pub(crate) fn file_name_label(
    ui: &egui::Ui,
    width: f32,
    name: &str,
    version: &str,
    full_path: Option<&str>,
    tips: &mut Tooltips,
) {
    let font = egui::FontId::proportional(12.0_f32);
    let color = egui::Color32::from_gray(230);
    // The version is always fully visible — the name gets the remainder
    // of the row-1 budget (separator and version measured in the label
    // font):
    let width_of = |s: &str| {
        ui.fonts(|f| {
            f.layout_no_wrap(s.to_string(), font.clone(), color)
                .size()
                .x
        })
    };
    let name_budget =
        (file_label_max_width(width) - width_of(" — ") - width_of(version)).max(0.0_f32);
    let text = format!("{} — {}", truncate_to_width(ui, name, name_budget), version);
    // The drawn text's width (for the hover region below) — measured
    // before `painter().text` moves `text` and `font`.
    let galley_width = ui.fonts(|f| {
        f.layout_no_wrap(text.to_string(), font.clone(), color)
            .size()
            .x
    });
    let center = egui::pos2(width / 2.0, (ROW_TOP + ROW_1_BOTTOM) / 2.0);
    ui.painter()
        .text(center, egui::Align2::CENTER_CENTER, text, font, color);
    if let Some(full_path) = full_path {
        // Tooltip region around the drawn text (measured width + 8 px
        // padding, row-1 height) — the geometric `Tooltips` gate, no
        // egui claim over the row-1 center (see `Tooltips`).
        let rect =
            egui::Rect::from_center_size(center, egui::vec2(galley_width + 8.0_f32, ROW_HEIGHT));
        tips.add(rect, full_path);
    }
}

/// The button tooltips: one entry per button — its rect and its text —
/// collected during the button pass and drawn in a single final pass
/// after all buttons and the image, so a tooltip always ends up on top
/// (egui's own `on_hover_text` would be overpainted by later-drawn
/// buttons and is gated on `hovered()`, which is dead under the
/// phantom hold — see [`round_button`]).
///
/// The gate is the *geometric* pointer test (`rect.contains(pos)`, with
/// the same `pointer.interact_pos()` egui's hit test uses for
/// `contains_pointer()`), so a tooltip shows whenever the pointer is
/// over its button — including after a native window move/resize, when
/// the stuck "held" state would kill `hovered()` for every widget.
///
/// egui-font-dependent (text layout), so untested by the repo's
/// no-`Context` convention (like `truncate_to_width` and
/// `file_name_label`).
#[derive(Debug)]
pub(crate) struct Tooltips {
    /// The panel width — every tooltip stays inside the window.
    width: f32,
    /// The registered tooltips (rect, text), in registration order.
    items: Vec<(egui::Rect, String)>,
}

impl Tooltips {
    /// Collect the tooltips for a panel of the given width.
    pub(crate) fn new(width: f32) -> Self {
        Self {
            width,
            items: Vec::new(),
        }
    }

    /// Register a tooltip shown while the pointer is over `rect`.
    pub(crate) fn add(&mut self, rect: egui::Rect, text: impl Into<String>) {
        self.items.push((rect, text.into()));
    }

    /// Draw the tooltip of the registered rect the pointer is over (if
    /// any): a small rounded box (the label idiom — 12 px, gray 230 on a
    /// dark fill with a 1 px border) just below the rect, centered on it
    /// (clamped to the panel width), above everything drawn earlier this
    /// frame.
    pub(crate) fn draw(self, ui: &egui::Ui) {
        // The same pointer position egui's hit test uses for
        // `contains_pointer()` — the geometric gate that survives the
        // phantom hold.
        let Some(pos) = ui.ctx().input(|i| i.pointer.interact_pos()) else {
            return;
        };
        let Some((rect, text)) = self.items.iter().find(|(r, _)| r.contains(pos)) else {
            return;
        };
        let pad = 6.0_f32;
        // The box must fit the window (its x is clamped to the panel
        // width); a text longer than that is truncated with an ellipsis
        // — the same idiom as the row-1 file-name label.
        let text = truncate_to_width(ui, text, (self.width - 2.0_f32 * pad).max(60.0_f32));
        let font = egui::FontId::proportional(12.0_f32);
        let color = egui::Color32::from_gray(230);
        let galley = ui.fonts(|f| f.layout_no_wrap(text.to_string(), font.clone(), color));
        let w = galley.size().x + 2.0_f32 * pad;
        let h = galley.size().y + 2.0_f32 * pad;
        let cx = rect.center().x.clamp(
            pad + w / 2.0_f32,
            (self.width - pad - w / 2.0_f32).max(pad + w / 2.0_f32),
        );
        let tip = egui::Rect::from_min_max(
            egui::pos2(cx - w / 2.0_f32, rect.max.y + 6.0_f32),
            egui::pos2(cx + w / 2.0_f32, rect.max.y + 6.0_f32 + h),
        );
        ui.painter().rect_filled(
            tip,
            egui::Rounding::same(6.0_f32),
            egui::Color32::from_gray(55),
        );
        ui.painter().rect_stroke(
            tip,
            egui::Rounding::same(6.0_f32),
            egui::Stroke::new(1.0_f32, egui::Color32::from_gray(90)),
        );
        ui.painter()
            .text(tip.center(), egui::Align2::CENTER_CENTER, text, font, color);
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

/// The row-2 buttons: the seven icon buttons (Save / Load / Add / Line /
/// Color / Select / Delete), and the active tool selected by the
/// Add / Line / Color / Select / Delete buttons. The Minimize,
/// Fullscreen and Close buttons are window-level controls and live in
/// the `Window` class.
///
/// Save/Load clicks are reported back to the app shell as an `IoAction`
/// (which then calls `FileIo::save` / `load`) instead of performing the
/// file I/O here — the buttons do not know the file I/O class's API.
pub struct Buttons {
    /// The active left-mouse tool over the image (selected with the
    /// Add / Line / Color / Select / Delete buttons in row 2): `Select`
    /// (the
    /// default) makes a left press on a square move it (center) or resize
    /// it (outline band) — grab-and-hold, see
    /// `ImageView::update_square_drag`; `Add` makes a left click on the
    /// image place a new square at the cursor position
    /// (`ImageView::update_add`); `Delete` makes a left click on the
    /// image remove the highlighted (frontmost) square under the cursor
    /// — or a placed line in empty image space (the delete target is
    /// highlighted on hover — squares with the shared hover highlight,
    /// the 50%-opaque `#808080` rect on top of the item, expanded 5 px,
    /// with 5-px rounded corners; lines with the same 50%-opaque
    /// `#808080` bar as the edge bars — a round-capped stroke
    /// straddling the line, 10 px wide (5-px cap radius), extended
    /// 5 px beyond each end)
    /// (`ImageView::update_delete`); `Line` makes a left click on a
    /// rectangle connect it with the pending rectangle (routed parallel
    /// to their center line — `ImageView::update_line`); `Color` makes a left click on
    /// a rectangle — or on a placed line in empty image space (the
    /// recolor target is highlighted on hover, like the Delete tool's)
    /// — recolor it to the currently selected color (one of
    /// `COLOR_CHOICES`, picked on the Color button's dropdown — see
    /// `color_menu` and `ImageView::update_color`). The active button
    /// renders a distinct "selected" state (the `active` flag of
    /// `round_button`).
    tool: Tool,
    /// The color the **Color** tool applies: the swatch selected on the
    /// Color button's dropdown (one of [`COLOR_CHOICES`]), default
    /// [`DEFAULT_COLOR`] (Platinum).
    color: egui::Color32,
    /// The Color button's 12-color dropdown is open (toggled by the
    /// Color button, closed by a swatch pick, by re-clicking the Color
    /// button, or by a press outside it — see `color_menu`).
    color_menu_open: bool,
}

impl Buttons {
    pub fn new() -> Self {
        Self {
            tool: Tool::Select,
            color: DEFAULT_COLOR,
            color_menu_open: false,
        }
    }

    /// The active tool (the app shell passes it to the `ImageView`
    /// interaction methods each frame).
    pub fn tool(&self) -> Tool {
        self.tool
    }

    /// The color the **Color** tool applies (the app shell passes it to
    /// `update_color` each frame).
    pub fn color(&self) -> egui::Color32 {
        self.color
    }

    /// The Color button's 12-color dropdown is open (the app shell
    /// threads the menu rect into `update_color` while it is).
    pub fn color_menu_open(&self) -> bool {
        self.color_menu_open
    }

    /// The Add / Line / Color / Select / Delete tool buttons (row 2,
    /// between Load and the row end): each selects its tool — the
    /// active one renders in the "selected" state (the `active` flag of
    /// `round_button`). The Color button also toggles the 12-color
    /// dropdown (`color_menu`). `rows` is the two-row layout
    /// ([`ButtonRects`]) — this method uses the five tool rects (the
    /// other buttons take theirs in their own methods).
    pub fn tool_buttons(&mut self, ui: &mut egui::Ui, rows: ButtonRects, tips: &mut Tooltips) {
        // "Add" tool button (row 2, between Load and Line): selects
        // the Add tool — while it is the active tool (rendered in the
        // "selected" state), a left click on the image places a new
        // square at the cursor position (see `ImageView::update_add`).
        // The rectangle icon is drawn in the selected color while the
        // Add tool is active (the button previews the color the new
        // squares get) and in the button foreground otherwise.
        let add_color = self.color;
        let add = round_button(
            ui,
            "add_button",
            rows.add,
            self.tool == Tool::Add,
            |p, c, fg| {
                add_icon(
                    p,
                    c,
                    if self.tool == Tool::Add {
                        add_color
                    } else {
                        fg
                    },
                )
            },
        );
        if add.clicked() {
            self.tool = Tool::Add;
        }
        tips.add(rows.add, "Add a rectangle");

        // "Line" tool button (row 2, right of Add, left of Select):
        // selects the Line tool — while it is the active tool, a left
        // click on a rectangle sets or cancels the pending endpoint, a
        // left click on a second rectangle connects the two rectangles
        // (routed parallel to their center line), and
        // a left click on empty image space cancels (see
        // `ImageView::update_line`). The icon is two small circles (the
        // two connected endpoints) joined by a segment — drawn as shapes,
        // never a glyph (the same idiom as the Minimize, Fullscreen and
        // Close icons).
        let line = round_button(
            ui,
            "line_button",
            rows.line,
            self.tool == Tool::Line,
            line_icon,
        );
        if line.clicked() {
            self.tool = Tool::Line;
        }
        tips.add(rows.line, "Connect two rectangles");

        // "Color" tool button (row 2, between Line and Select): selects
        // the Color tool and toggles the 12-color dropdown (see
        // `color_menu`) — the palette icon is drawn in the selected
        // color while the Color tool is active (the button previews
        // what a click will paint) and in the button foreground
        // otherwise; while it is the active tool, a left click on a
        // rectangle recolors it to that color (see
        // `ImageView::update_color`).
        let selected = self.color;
        let color_button = round_button(
            ui,
            "color_button",
            rows.color,
            self.tool == Tool::Color,
            |p, c, fg| {
                color_icon(
                    p,
                    c,
                    if self.tool == Tool::Color {
                        selected
                    } else {
                        fg
                    },
                )
            },
        );
        if color_button.clicked() {
            self.tool = Tool::Color;
            self.color_menu_open = !self.color_menu_open;
        }
        tips.add(rows.color, "Recolor a rectangle");

        // "Select" tool button (row 2, between Line and Delete): selects
        // the Select tool — the default; while it is the active tool,
        // a left press on a square moves it (center) or resizes it
        // (outline band) — grab-and-hold (see `ImageView::update_square_drag`).
        let select = round_button(
            ui,
            "select_button",
            rows.select,
            self.tool == Tool::Select,
            select_icon,
        );
        if select.clicked() {
            self.tool = Tool::Select;
        }
        tips.add(rows.select, "Move or resize a rectangle");

        // "Delete" tool button (row 2, right of Select, at the row end):
        // selects the Delete tool — while it is the active tool, the
        // highlighted (frontmost) square under the cursor is removed by
        // a left click, as is a placed line in empty image space (see
        // `ImageView::update_delete`).
        let delete = round_button(
            ui,
            "delete_button",
            rows.delete,
            self.tool == Tool::Delete,
            delete_icon,
        );
        if delete.clicked() {
            self.tool = Tool::Delete;
        }
        tips.add(rows.delete, "Remove a rectangle or a line");
    }

    /// The Color button's 9-swatch dropdown, drawn below the Color
    /// button (see `color_menu_rect`): each swatch is a `ui.interact`
    /// claim over a fixed rect — the `round_button` idiom, registered
    /// after the canvas claim, so a swatch over the image wins the click
    /// — filled with its color; the currently selected swatch gets a
    /// white ring, a hovered one a light overlay (both geometric, the
    /// phantom-hold-proof idiom). A click on a swatch selects its color
    /// and closes the menu; a press outside the menu and the Color
    /// button closes it (a geometric check on the raw pointer frame —
    /// no claim needed, the same idiom as the `Tooltips` gating).
    pub fn color_menu(&mut self, ui: &mut egui::Ui, color_rect: egui::Rect) {
        if !self.color_menu_open {
            return;
        }
        let menu = self.color_menu_rect(color_rect, ui.max_rect().width());
        // A press outside the menu (and the Color button, which toggles
        // it in `tool_buttons`) closes it — a geometric check on the raw
        // pointer frame (no claim needed — the same idiom as the tooltip
        // gating in `Tooltips`).
        let frame = PointerFrame::snapshot(ui);
        if frame.primary_pressed
            && let Some(pos) = frame.pos
            && !menu.contains(pos)
            && !color_rect.contains(pos)
        {
            self.color_menu_open = false;
            return;
        }
        for (i, choice) in COLOR_CHOICES.iter().copied().enumerate() {
            let row = i / SWATCHES_PER_ROW;
            let col = i % SWATCHES_PER_ROW;
            let ox = menu.min.x + MENU_PAD + col as f32 * (SWATCH_SIZE + SWATCH_GAP);
            let oy = menu.min.y + MENU_PAD + row as f32 * (SWATCH_SIZE + SWATCH_GAP);
            let rect = egui::Rect::from_min_max(
                egui::pos2(ox, oy),
                egui::pos2(ox + SWATCH_SIZE, oy + SWATCH_SIZE),
            );
            let response = ui.interact(
                rect,
                egui::Id::new(format!("color_swatch_{i}")),
                egui::Sense::click(),
            );
            ui.painter()
                .rect_filled(rect, egui::Rounding::same(4.0_f32), choice);
            if response.contains_pointer() {
                ui.painter().rect_filled(
                    rect,
                    egui::Rounding::same(4.0_f32),
                    egui::Color32::from_rgba_premultiplied(255, 255, 255, 60),
                );
            }
            if choice == self.color {
                ui.painter().rect_stroke(
                    rect,
                    egui::Rounding::same(4.0_f32),
                    egui::Stroke::new(2.0_f32, egui::Color32::WHITE),
                );
            }
            if response.clicked() {
                self.color = choice;
                self.color_menu_open = false;
            }
        }
    }

    /// The Color button's 9-swatch dropdown rect: the
    /// `COLOR_CHOICES` in `SWATCHES_PER_ROW`-per-row rows (one row
    /// today) with `SWATCH_GAP` gaps and
    /// `MENU_PAD` padding, 6 px below the Color button, centered on it,
    /// clamped `MENU_PAD` inside the panel width — pure geometry, so
    /// unit-testable: the app shell threads it into `update_color`,
    /// which must treat a pointer over the open menu as *not* over the
    /// image (the swatch claims are registered after the canvas claim,
    /// but `update_color` is claim-free).
    pub fn color_menu_rect(&self, color_rect: egui::Rect, width: f32) -> egui::Rect {
        const MENU_OFFSET: f32 = 6.0_f32;
        // The swatch rows the `COLOR_CHOICES` fill (one row today) — the
        // height follows the count, so a palette change cannot leave a
        // stranded last row clipped:
        let rows = COLOR_CHOICES.len().div_ceil(SWATCHES_PER_ROW);
        let w = 2.0_f32 * MENU_PAD
            + SWATCHES_PER_ROW as f32 * SWATCH_SIZE
            + (SWATCHES_PER_ROW - 1) as f32 * SWATCH_GAP;
        let h = 2.0_f32 * MENU_PAD + rows as f32 * SWATCH_SIZE + (rows - 1) as f32 * SWATCH_GAP;
        let left = (color_rect.center().x - w / 2.0_f32)
            .clamp(MENU_PAD, (width - w - MENU_PAD).max(MENU_PAD));
        egui::Rect::from_min_max(
            egui::pos2(left, color_rect.max.y + MENU_OFFSET),
            egui::pos2(left + w, color_rect.max.y + MENU_OFFSET + h),
        )
    }

    /// The "Save" and "Load" buttons (row 2, left of the tool
    /// buttons): clicking one returns the corresponding `IoAction` — the
    /// app shell routes it to `FileIo::save` (native save dialog, rfd) or
    /// `FileIo::load` (native open dialog, rfd). Each
    /// button is passed as `(rect, status, hover)`: `status` is the
    /// fresh attempt outcome (`Saved`/`Loaded`/`Failed`, `None` when no
    /// attempt is fresh) drawn as plain text just to the right of the
    /// button (the buttons are icon-only — see `status_label`), and
    /// `hover` is the hover text (the error message while a failed
    /// attempt is still fresh; the plain function description
    /// otherwise). Both are computed in the shell's `update`
    /// (see `Feedback::label`).
    pub fn save_load_buttons(
        &mut self,
        ui: &mut egui::Ui,
        save: (egui::Rect, Option<&str>, &str),
        load: (egui::Rect, Option<&str>, &str),
        tips: &mut Tooltips,
    ) -> Option<IoAction> {
        let (save_rect, save_status, save_hover) = save;
        let (load_rect, load_status, load_hover) = load;

        // "Save" button (row 2, leftmost): saves the
        // current image (all squares, no grid, current viewBox) via a
        // native save dialog (rfd). Icon: a down arrow into a tray
        // (`save_icon`).
        let save = round_button(ui, "save_button", save_rect, false, save_icon);
        status_label(ui, save_rect, save_status);
        let mut action = if save.clicked() {
            Some(IoAction::Save)
        } else {
            None
        };
        tips.add(save_rect, save_hover);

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
        tips.add(load_rect, load_hover);

        action
    }
}

#[cfg(test)]
#[path = "../test/buttons_tests.rs"]
mod tests;
