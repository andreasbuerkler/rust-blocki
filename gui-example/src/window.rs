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
mod tests {
    use super::*;
    use crate::layout::{button_row, image_rect};

    #[test]
    fn resize_dir_at_maps_edges_corners_and_interior() {
        let panel = egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(360.0, 396.0));
        assert_eq!(resize_dir_at(panel, egui::pos2(4.0, 200.0)), Some(egui::ResizeDirection::West));
        assert_eq!(resize_dir_at(panel, egui::pos2(356.0, 200.0)), Some(egui::ResizeDirection::East));
        assert_eq!(resize_dir_at(panel, egui::pos2(180.0, 4.0)), Some(egui::ResizeDirection::North));
        assert_eq!(resize_dir_at(panel, egui::pos2(180.0, 392.0)), Some(egui::ResizeDirection::South));
        // corners (16 px) win over the edge bands (8 px):
        assert_eq!(resize_dir_at(panel, egui::pos2(4.0, 4.0)), Some(egui::ResizeDirection::NorthWest));
        assert_eq!(resize_dir_at(panel, egui::pos2(356.0, 4.0)), Some(egui::ResizeDirection::NorthEast));
        assert_eq!(resize_dir_at(panel, egui::pos2(4.0, 392.0)), Some(egui::ResizeDirection::SouthWest));
        assert_eq!(resize_dir_at(panel, egui::pos2(356.0, 392.0)), Some(egui::ResizeDirection::SouthEast));
        // interior: no resize direction:
        assert_eq!(resize_dir_at(panel, egui::pos2(20.0, 20.0)), None);
        assert_eq!(resize_dir_at(panel, egui::pos2(180.0, 200.0)), None);
    }

    #[test]
    fn window_action_at_maps_buttons_bands_image_and_empty_space() {
        let panel = egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(428.0, 464.0));
        let img = image_rect(panel.width(), panel.height());
        let (save, load, add, select, delete, close) = button_row(panel.width());
        let buttons = [save, load, add, select, delete, close];

        // Outside the panel: no window action.
        assert_eq!(window_action_at(panel, egui::pos2(500.0, 200.0), img, &buttons), None);

        // Over a button: the button handles it (its egui claim), not the window.
        assert_eq!(window_action_at(panel, egui::pos2(40.0, 24.0), img, &buttons), None); // Save
        assert_eq!(window_action_at(panel, egui::pos2(270.0, 24.0), img, &buttons), None); // Select
        assert_eq!(window_action_at(panel, egui::pos2(346.0, 24.0), img, &buttons), None); // Delete
        assert_eq!(window_action_at(panel, egui::pos2(404.0, 24.0), img, &buttons), None); // Close

        // Edge bands: a native resize in that direction.
        assert_eq!(
            window_action_at(panel, egui::pos2(4.0, 200.0), img, &buttons),
            Some(WindowAction::BeginResize(egui::ResizeDirection::West))
        );
        assert_eq!(
            window_action_at(panel, egui::pos2(424.0, 200.0), img, &buttons),
            Some(WindowAction::BeginResize(egui::ResizeDirection::East))
        );

        // Corner band: a native corner resize. (4,4) is in the NorthWest
        // corner band and in no button.
        assert_eq!(
            window_action_at(panel, egui::pos2(4.0, 4.0), img, &buttons),
            Some(WindowAction::BeginResize(egui::ResizeDirection::NorthWest))
        );
        // (12,12) is in the NorthWest corner band *and* over the Save button
        // — the button wins, so no window action.
        assert_eq!(
            window_action_at(panel, egui::pos2(12.0, 12.0), img, &buttons),
            None,
            "a press in both a corner band and a button belongs to the button"
        );

        // Over the image: the canvas/squares handle it, not the window.
        assert_eq!(window_action_at(panel, egui::pos2(180.0, 200.0), img, &buttons), None);

        // Empty top-row gap (between Save and Load, above the image): the only
        // place a left press still moves the whole window. (81, 24) sits in
        // that 74–86 gap at the default width.
        assert_eq!(
            window_action_at(panel, egui::pos2(81.0, 24.0), img, &buttons),
            Some(WindowAction::StartDrag)
        );
    }
}
