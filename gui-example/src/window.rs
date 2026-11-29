//! The window domain: the `Window` class — whole-window move /
//! edge-corner resize (claim-free, raw-pointer triggers), the resize-band
//! hover cursor, and the window control buttons (Close, Minimize,
//! Fullscreen) — plus the pure band geometry (`resize_dir_at`,
//! `window_action_at`, `cursor_for_dir`) and the window-size constants
//! the entry point and the app shell use.

use eframe::egui;

use crate::buttons::round_button;
use crate::image_view::PointerFrame;

/// Minimum window size, enforced by the window manager during the native
/// edge-resize (`with_min_inner_size` in `main`): both button rows still
/// fit (row 1 needs 3×28 + 2×7 + 10 = 112 px; row 2 needs 2×10 margin +
/// 5×64 + 28 + 5×3 = 473 ≤ 480, the `MIN_GAP` 3 px minimum gap of
/// `button_rows`), and the image keeps a usable 66 px (86 px of rows +
/// 66 image + 8 bottom margin, above the 10 px floor of `image_rect`).
pub(crate) const WIN_MIN_WIDTH: f32 = 480.0_f32;

pub(crate) const WIN_MIN_HEIGHT: f32 = 160.0_f32;

/// Corner radius (px) of the rounded window background: the OS window is
/// transparent and borderless, so only this rounded rect is visible and
/// the four corners stay see-through (painted in `App::update`).
pub(crate) const WIN_RADIUS: f32 = 24.0_f32;

/// Grab zone (px) along each edge of the window: a left press starting in
/// these bands resizes the window natively in that direction (see
/// `resize_dir_at` and `window_action_at`).
pub(crate) const RESIZE_EDGE_PX: f32 = 8.0_f32;

/// Grab zone (px, square) at each corner of the window; wins over the
/// edge bands in the overlap.
pub(crate) const RESIZE_CORNER_PX: f32 = 16.0_f32;

/// The window management: whole-window move and edge/corner resize
/// (claim-free, raw-pointer triggers), the resize-band hover cursor, the
/// Close / Minimize / Fullscreen control buttons, and the phantom-hold
/// flag set when a native move/resize we started loses its terminating
/// release (the Add tool's placement-ghost gate `primary_really_held` in
/// `image_view.rs` reads and clears it).
pub struct Window {
    /// Set while the terminating release of a native window move/resize
    /// we started is lost (the WM eats it during the pointer grab, so
    /// egui's `primary_down()` stays stuck `true` until the user's next
    /// real click): that "hold" is a *phantom* and must not hide the
    /// Add tool's placement ghost. Set by `Window::move_or_resize`;
    /// cleared by the `primary_really_held` gate (in `image_view.rs`)
    /// once the down state recovers or a fresh press lands over the
    /// image — a press that cannot have initiated the native op.
    grab_release_lost: bool,
}

impl Window {
    pub fn new() -> Self {
        Self { grab_release_lost: false }
    }

    /// The phantom-hold flag (see `grab_release_lost`): the Add tool's
    /// placement-ghost gate in `ImageView::update_add` reads it and
    /// clears it when the phantom ends.
    pub fn grab_release_lost_mut(&mut self) -> &mut bool {
        &mut self.grab_release_lost
    }

    /// Whole-window move + edge/corner resize, driven from the
    /// **raw primary-pointer state** (like `update_pan` /
    /// `update_square_drag`) — *not* egui interaction claims. The old
    /// claim-based triggers (`ui.interact(..., Sense::drag())` +
    /// `drag_started()`) left the egui interaction system in a stale
    /// "active" state after the native WM move/resize ended: the
    /// terminating button release is consumed by the window manager
    /// during the pointer grab and never reaches egui, so the active
    /// claim swallowed the very next click on the buttons and the
    /// resize bands (after a window drag/resize the first click had
    /// to be repeated). Raw-pointer triggers register no claim at
    /// all, so nothing is left stale and the next click works — the
    /// same reason the square move/resize (also raw-pointer) was never
    /// affected. One-shot on the press frame while the button is still
    /// held — the same semantics `drag_started()` had. Hit test:
    /// `window_action_at` (unit-tested).
    ///
    /// Starting one of these native operations also sets
    /// `grab_release_lost`: the WM eats the terminating button release
    /// during the pointer grab, so egui's `primary_down()` stays stuck
    /// `true` until the next real click — and that phantom hold must
    /// not hide the Add tool's placement ghost (the gate is
    /// `primary_really_held` in `update_add`).
    pub fn move_or_resize(
        &mut self,
        ctx: &egui::Context,
        ui: &mut egui::Ui,
        panel: egui::Rect,
        img_rect: egui::Rect,
        buttons: &[egui::Rect],
    ) {
        let frame = PointerFrame::snapshot(ui);
        if frame.primary_pressed
            && let Some(pos) = frame.pos
            && let Some(action) = window_action_at(panel, pos, img_rect, buttons)
        {
            // The native operation that is about to start will lose its
            // terminating release to the WM (see above) — flag the hold
            // as a phantom so the Add tool's ghost is not left dead.
            self.grab_release_lost = true;
            match action {
                WindowAction::StartDrag => {
                    ctx.send_viewport_cmd(egui::ViewportCommand::StartDrag);
                }
                WindowAction::BeginResize(dir) => {
                    ctx.send_viewport_cmd(egui::ViewportCommand::BeginResize(dir));
                }
            }
        }
    }

    /// Resize-band hover cursor (a plain position test — no claim, so
    /// it cannot leave a stale interaction): the matching resize
    /// cursor when the pointer is over a band that is not covered by a
    /// button (Close wins the 16 px top-right corner sliver it touches
    /// — the same priority the registration order gave it before). In
    /// full screen the caller skips this — the window
    /// cannot be moved or resized, so the bands are inert and the
    /// cursor is left unchanged at the screen edges.
    pub fn update_band_cursor(&self, ui: &mut egui::Ui, panel: egui::Rect, buttons: &[egui::Rect]) {
        let frame = PointerFrame::snapshot(ui);
        if let Some(pos) = frame.pos
            && !buttons.iter().any(|b| b.contains(pos))
            && let Some(dir) = resize_dir_at(panel, pos)
        {
            ui.ctx().set_cursor_icon(cursor_for_dir(dir));
        }
    }

    /// Round × button in the top-right corner (important for a borderless
    /// window!). The × is drawn as two centered line segments instead of
    /// a text glyph, so it is *geometrically* centered regardless of
    /// font metrics. The rect is pinned to the panel's full `max_rect`
    /// (a `with_layout` child ui starts at the parent's *current* layout
    /// cursor and would be pushed down by earlier widgets).
    pub fn close_button(&self, ctx: &egui::Context, ui: &mut egui::Ui, close_rect: egui::Rect) {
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

    /// Round "Minimize" button (row 1, top right, left of Fullscreen):
    /// sends the native `ViewportCommand::Minimized(true)` — the window
    /// manager iconifies the window (restoring is the WM's job, e.g. the
    /// taskbar; the app cannot un-minimize itself, so the button is
    /// one-way and has no "selected" state). The icon is a short
    /// horizontal line — the standard minimize glyph — drawn as a shape,
    /// never a text glyph (the same idiom as the Close × and the
    /// Fullscreen rect outline).
    pub fn minimize_button(&self, ctx: &egui::Context, ui: &mut egui::Ui, min_rect: egui::Rect) {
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

    /// Round full-screen toggle button (row 1, top right, between Minimize and Close). Clicking
    /// it toggles **real** full screen via the native
    /// `ViewportCommand::Fullscreen` (the winit backend enters borderless
    /// full screen on the current monitor, and on exit restores the
    /// window's remembered size *and* position). While full screen is
    /// active the button renders in the "selected" state (the `active`
    /// flag of `round_button`) with hover text "Exit full screen"; the
    /// active state is read from `viewport().fullscreen` — the real
    /// window state the backend reports every frame — so there is no
    /// app-side copy to keep in sync.
    pub fn full_screen_button(
        &self,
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
    pub fn is_full_screen(ctx: &egui::Context) -> bool {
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
    pub fn toggle_full_screen(&self, ctx: &egui::Context) {
        ctx.send_viewport_cmd(egui::ViewportCommand::Fullscreen(!Self::is_full_screen(ctx)));
    }
}

/// The window-edge/corner resize direction (if any) a point inside the
/// panel belongs to: 16 px squares at the four corners win over the 8 px
/// edge bands (see `RESIZE_EDGE_PX` / `RESIZE_CORNER_PX`); `None` in the
/// interior content area.
pub(crate) fn resize_dir_at(panel: egui::Rect, pos: egui::Pos2) -> Option<egui::ResizeDirection> {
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
pub(crate) enum WindowAction {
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
pub(crate) fn window_action_at(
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
pub(crate) fn cursor_for_dir(dir: egui::ResizeDirection) -> egui::CursorIcon {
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

#[cfg(test)]
#[path = "../tests/unit/window_tests.rs"]
mod tests;
