use eframe::egui;

/// Grab zone (px) along each edge of the window: a left press starting in
/// these bands resizes the window natively in that direction (see
/// `resize_dir_at` and `window_action_at`).
pub(crate) const RESIZE_EDGE_PX: f32 = 8.0_f32;

/// Grab zone (px, square) at each corner of the window; wins over the
/// edge bands in the overlap.
pub(crate) const RESIZE_CORNER_PX: f32 = 16.0_f32;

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
