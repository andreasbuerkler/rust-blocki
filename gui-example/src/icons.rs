//! The icon draws shared by all ten buttons: a simple shape picture of
//! the function each button performs (never a text glyph: shapes stay
//! geometrically centered regardless of font metrics).
//!
//! Row 2 (drawn by `buttons.rs`): Save a down arrow into a tray, Load an
//! up arrow out of a tray, Add a rectangle outline, Select a cursor
//! arrow, Delete a trash can, Line two dots joined by a segment, Color a
//! paintbrush. The Add and Color icons are drawn in the selected color
//! while their tool is active (the button previews the current color),
//! in the button foreground otherwise.
//!
//! Row 1 (drawn by `window.rs`): Minimize a short horizontal line,
//! Fullscreen a screen outline, Close an ×.
//!
//! Every icon matches `round_button`'s draw arguments `(painter,
//! center, foreground)`, so each can be passed to `round_button` as-is.

use eframe::egui;

/// Save: a down arrow into a tray — "write the image out to a file".
pub(crate) fn save_icon(p: &egui::Painter, c: egui::Pos2, fg: egui::Color32) {
    let stroke = egui::Stroke::new(1.8_f32, fg);
    // Shaft and arrowhead (pointing down), then the tray below.
    p.line_segment(
        [c + egui::vec2(0.0, -6.5), c + egui::vec2(0.0, 2.5)],
        stroke,
    );
    p.line_segment(
        [c + egui::vec2(-3.5, -1.5), c + egui::vec2(0.0, 2.5)],
        stroke,
    );
    p.line_segment(
        [c + egui::vec2(3.5, -1.5), c + egui::vec2(0.0, 2.5)],
        stroke,
    );
    p.line_segment(
        [c + egui::vec2(-6.0, 5.5), c + egui::vec2(6.0, 5.5)],
        stroke,
    );
}

/// Load: an up arrow out of a tray — "read an image in from a file"
/// (the mirror of [`save_icon`]).
pub(crate) fn load_icon(p: &egui::Painter, c: egui::Pos2, fg: egui::Color32) {
    let stroke = egui::Stroke::new(1.8_f32, fg);
    // Shaft and arrowhead (pointing up), then the tray below.
    p.line_segment(
        [c + egui::vec2(0.0, 2.5), c + egui::vec2(0.0, -5.5)],
        stroke,
    );
    p.line_segment(
        [c + egui::vec2(-3.5, -1.5), c + egui::vec2(0.0, -5.5)],
        stroke,
    );
    p.line_segment(
        [c + egui::vec2(3.5, -1.5), c + egui::vec2(0.0, -5.5)],
        stroke,
    );
    p.line_segment(
        [c + egui::vec2(-6.0, 5.5), c + egui::vec2(6.0, 5.5)],
        stroke,
    );
}

/// Add: a rectangle outline — "place a new square" (the object the
/// tool adds).
pub(crate) fn add_icon(p: &egui::Painter, c: egui::Pos2, fg: egui::Color32) {
    let stroke = egui::Stroke::new(1.5_f32, fg);
    p.rect_stroke(
        egui::Rect::from_center_size(c, egui::vec2(13.0_f32, 9.0_f32)),
        0.0,
        stroke,
    );
}

/// Select: the outline of a classic cursor arrow — the pointer a mouse
/// click uses. The polygon is not convex, so it is drawn as line
/// segments (not a filled shape). The outline's bounding box is
/// centered on the button center (the raw points are not centered on
/// the origin, so they are shifted accordingly) with a small rightward
/// nudge — the arrowhead (the visual mass) sits on the left of the box,
/// so box-centering still reads as left-leaning.
pub(crate) fn select_icon(p: &egui::Painter, c: egui::Pos2, fg: egui::Color32) {
    let stroke = egui::Stroke::new(1.5_f32, fg);
    let points: [egui::Vec2; 7] = [
        egui::vec2(-6.0, -7.0), // tip
        egui::vec2(-6.0, 7.0),  // left side, down
        egui::vec2(-2.0, 2.5),  // notch in
        egui::vec2(0.0, 7.5),   // tail, lower left
        egui::vec2(2.0, 6.5),   // tail, lower right
        egui::vec2(0.0, 2.0),   // notch back
        egui::vec2(4.5, 2.0),   // right wing
    ];
    // Bounding box of the outline → the shift that puts its center on
    // the button center, plus the rightward nudge above.
    let (lo, hi) = points.iter().fold((points[0], points[0]), |(lo, hi), v| {
        (lo.min(*v), hi.max(*v))
    });
    let o = c - (lo + hi) / 2.0_f32 + egui::vec2(1.0, 0.0);
    for w in points.windows(2) {
        p.line_segment([o + w[0], o + w[1]], stroke);
    }
    p.line_segment([o + points[6], o + points[0]], stroke); // close the outline
}

/// Delete: a trash can — lid, handle, body and two ribs.
pub(crate) fn delete_icon(p: &egui::Painter, c: egui::Pos2, fg: egui::Color32) {
    let stroke = egui::Stroke::new(1.5_f32, fg);
    // Lid.
    p.line_segment(
        [c + egui::vec2(-6.5, -4.5), c + egui::vec2(6.5, -4.5)],
        stroke,
    );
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
    p.line_segment(
        [c + egui::vec2(-1.5, -0.5), c + egui::vec2(-1.5, 4.5)],
        stroke,
    );
    p.line_segment(
        [c + egui::vec2(1.5, -0.5), c + egui::vec2(1.5, 4.5)],
        stroke,
    );
}

/// Color: a paintbrush — handle, ferrule and bristle tip — "paint the
/// rectangle under the cursor with the selected color". The brush is
/// drawn in the selected color while the **Color** tool is active (the
/// button previews what a click will paint) and in the button
/// foreground otherwise (the other icons' treatment).
pub(crate) fn color_icon(p: &egui::Painter, c: egui::Pos2, color: egui::Color32) {
    // Handle (top).
    p.line_segment(
        [c + egui::vec2(0.0, -7.0), c + egui::vec2(0.0, -2.0)],
        egui::Stroke::new(2.0_f32, color),
    );
    // Ferrule (middle).
    p.rect_filled(
        egui::Rect::from_min_max(c + egui::vec2(-2.0, -2.0), c + egui::vec2(2.0, 0.5)),
        egui::Rounding::same(0.5_f32),
        color,
    );
    // Bristle tip (bottom), rounded.
    p.rect_filled(
        egui::Rect::from_min_max(c + egui::vec2(-2.6, 0.5), c + egui::vec2(2.6, 7.0)),
        egui::Rounding::same(2.0_f32),
        color,
    );
}

/// Line: two dots (the connected endpoints) joined by a segment.
pub(crate) fn line_icon(p: &egui::Painter, c: egui::Pos2, fg: egui::Color32) {
    let stroke = egui::Stroke::new(1.5_f32, fg);
    let left = c + egui::vec2(-6.0, 0.0);
    let right = c + egui::vec2(6.0, 0.0);
    p.line_segment([left, right], stroke);
    p.circle_filled(left, 2.5_f32, fg);
    p.circle_filled(right, 2.5_f32, fg);
}

/// Close: an × — two crossing diagonals (egui Y grows downward).
pub(crate) fn close_icon(p: &egui::Painter, c: egui::Pos2, fg: egui::Color32) {
    let half = 6.0; // half the × size
    let stroke = egui::Stroke::new(2.0_f32, fg);
    p.line_segment(
        [c + egui::vec2(-half, -half), c + egui::vec2(half, half)],
        stroke,
    );
    p.line_segment(
        [c + egui::vec2(half, -half), c + egui::vec2(-half, half)],
        stroke,
    );
}

/// Minimize: a short horizontal line, slightly below the center (the
/// standard minimize position).
pub(crate) fn minimize_icon(p: &egui::Painter, c: egui::Pos2, fg: egui::Color32) {
    let half = 5.0;
    let stroke = egui::Stroke::new(2.0_f32, fg);
    p.line_segment(
        [c + egui::vec2(-half, 4.0), c + egui::vec2(half, 4.0)],
        stroke,
    );
}

/// Fullscreen: a small landscape rounded-rect outline (a "screen").
pub(crate) fn fullscreen_icon(p: &egui::Painter, c: egui::Pos2, fg: egui::Color32) {
    p.rect_stroke(
        egui::Rect::from_center_size(c, egui::vec2(13.0_f32, 9.0_f32)),
        egui::Rounding::same(2.0_f32),
        egui::Stroke::new(2.0_f32, fg),
    );
}
