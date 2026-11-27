use eframe::egui;

/// Minimum window size, enforced by the window manager during the native
/// edge-resize (`with_min_inner_size` in `main`): the button row still fits
/// with its 8 px minimum gap (2×10 margin + 5×64 + 3×28 + 7×8), and the
/// image keeps a usable 104 px (48 top row + 104 image + 8 bottom margin).
pub(crate) const WIN_MIN_WIDTH: f32 = 480.0_f32;

pub(crate) const WIN_MIN_HEIGHT: f32 = 160.0_f32;

/// Corner radius (px) of the rounded window background: the OS window is
/// transparent and borderless, so only this rounded rect is visible and
/// the four corners stay see-through (painted in `App::update`).
pub(crate) const WIN_RADIUS: f32 = 24.0_f32;

/// Corner radius for the pill buttons ([`round_button`]): a value large
/// enough that both short ends become full semicircles at any button size.
pub(crate) const PILL_RADIUS: f32 = 99.0_f32;

/// The top-row button layout for a window of a given width (panel-relative
/// x, all y 10–38): five 64 px text buttons (Save, Load, Add, Select,
/// Delete) plus the 28 px Minimize, Fullscreen and Close buttons, 10 px
/// outer margins, equal gaps — the gap is computed from the width and
/// shrinks to 8 px at the minimum window width (`WIN_MIN_WIDTH`). At the
/// default 508 px width this is Save 10–74, Load 86–150, Add 162–226,
/// Select 238–302, Delete 314–378, Minimize 390–418, Fullscreen 430–458,
/// Close 470–498 (12 px gaps).
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct ButtonRects {
    /// The "Save" button (top left).
    pub(crate) save: egui::Rect,
    /// The "Load" button (right of Save).
    pub(crate) load: egui::Rect,
    /// The "Add" tool button (right of Load).
    pub(crate) add: egui::Rect,
    /// The "Select" tool button (right of Add).
    pub(crate) select: egui::Rect,
    /// The "Delete" tool button (right of Select).
    pub(crate) delete: egui::Rect,
    /// The Minimize button (right of Delete).
    pub(crate) minimize: egui::Rect,
    /// The Fullscreen button (right of Minimize, left of Close).
    pub(crate) fullscreen: egui::Rect,
    /// The Close button (top right).
    pub(crate) close: egui::Rect,
}

impl ButtonRects {
    /// All eight rects in row order (Save … Close), for the claim-free hit
    /// tests that take `&[egui::Rect]` (`window_action_at`,
    /// `update_band_cursor`, `update_tool_cursor`).
    pub(crate) fn all(&self) -> [egui::Rect; 8] {
        [
            self.save,
            self.load,
            self.add,
            self.select,
            self.delete,
            self.minimize,
            self.fullscreen,
            self.close,
        ]
    }
}

/// Compute the [`ButtonRects`] for a window of the given width.
pub(crate) fn button_row(width: f32) -> ButtonRects {
    const BTN: f32 = 64.0_f32;
    const CLOSE: f32 = 28.0_f32;
    const MARGIN: f32 = 10.0_f32;
    const MIN_GAP: f32 = 8.0_f32;
    let gap =
        ((width - 2.0_f32 * MARGIN - (5.0_f32 * BTN + 3.0_f32 * CLOSE)) / 7.0_f32).max(MIN_GAP);
    let rect = |x: f32, w: f32| {
        egui::Rect::from_min_max(egui::pos2(x, 10.0_f32), egui::pos2(x + w, 38.0_f32))
    };
    let x_save = MARGIN;
    let x_load = x_save + BTN + gap;
    let x_add = x_load + BTN + gap;
    let x_select = x_add + BTN + gap;
    let x_delete = x_select + BTN + gap;
    let x_close = width - MARGIN - CLOSE;
    let x_fullscreen = x_close - CLOSE - gap;
    let x_minimize = x_fullscreen - CLOSE - gap;
    ButtonRects {
        save: rect(x_save, BTN),
        load: rect(x_load, BTN),
        add: rect(x_add, BTN),
        select: rect(x_select, BTN),
        delete: rect(x_delete, BTN),
        minimize: rect(x_minimize, CLOSE),
        fullscreen: rect(x_fullscreen, CLOSE),
        close: rect(x_close, CLOSE),
    }
}

/// On-screen rect (px) of the SVG image for a window of the given size:
/// 10 px margin on the left and right, below the 48 px button row, and
/// 8 px above the bottom border — `(10, 48)` to `(width − 10, height − 8)`,
/// with each dimension floored at 10 px. The image is therefore
/// *rectangular* — it follows the window's shape (no more square). At
/// the default 508×464 window it is 488×408 (bottom edge y 456, all four
/// corners inside the rounded window).
pub(crate) fn image_rect(width: f32, height: f32) -> egui::Rect {
    let w = (width - 20.0_f32).max(10.0_f32);
    let h = (height - 56.0_f32).max(10.0_f32);
    egui::Rect::from_min_max(
        egui::pos2(10.0_f32, 48.0_f32),
        egui::pos2(10.0_f32 + w, 48.0_f32 + h),
    )
}

/// Draw a round button (the style shared by Save / Load / Add / Select /
/// Delete / Minimize / Fullscreen / Close) and return its response.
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
/// font. The Minimize, Close and Fullscreen buttons keep their custom
/// icon draws (the Minimize icon a short horizontal line, the Close ×
/// two line segments, the Fullscreen icon a small landscape rounded-rect
/// outline — never glyphs) and call `round_button` directly.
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

#[cfg(test)]
#[path = "../tests/unit/layout_tests.rs"]
mod tests;
