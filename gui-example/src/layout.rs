use eframe::egui;

/// Minimum window size, enforced by the window manager during the native
/// edge-resize (`with_min_inner_size` in `main`): the button row still fits
/// with its 8 px minimum gap (2×10 margin + 5×64 + 28 + 5×8), and the
/// image keeps a usable 104 px (48 top row + 104 image + 8 bottom margin).
pub(crate) const WIN_MIN_WIDTH: f32 = 408.0_f32;

pub(crate) const WIN_MIN_HEIGHT: f32 = 160.0_f32;

/// Corner radius for the pill buttons ([`round_button`]): a value large
/// enough that both short ends become full semicircles at any button size.
pub(crate) const PILL_RADIUS: f32 = 99.0_f32;

/// Top-row button layout for a window of the given width (panel-relative
/// x, all y 10–38): five 64 px text buttons (Save, Load, Add, Select,
/// Delete) plus the 28 px Close button, 10 px outer margins, equal gaps —
/// the gap is computed from the width and shrinks to 8 px at the minimum
/// window width (`WIN_MIN_WIDTH`). At the default 428 px width this is
/// Save 10–74, Load 86–150, Add 162–226, Select 238–302, Delete 314–378,
/// Close 390–418 (12 px gaps).
pub(crate) fn button_row(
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
pub(crate) fn image_rect(width: f32, height: f32) -> egui::Rect {
    let w = (width - 20.0_f32).max(10.0_f32);
    let h = (height - 56.0_f32).max(10.0_f32);
    egui::Rect::from_min_max(
        egui::pos2(10.0_f32, 48.0_f32),
        egui::pos2(10.0_f32 + w, 48.0_f32 + h),
    )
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
/// font. The Close button keeps its custom draw (the × is two line
/// segments, never a glyph) and calls `round_button` directly.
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
mod tests {
    use super::*;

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
}
