use eframe::egui;

/// Size of the SVG image space: the reset viewBox is `0 0 160 160`.
pub(crate) const IMG_SIZE: f32 = 160.0_f32;

/// View-size (zoom) limits in SVG units: the view is always at least
/// `MIN_VIEW` and at most `MAX_VIEW` wide/tall. `MAX_VIEW` is also the
/// largest a rectangle can get (a resize is limited to the view).
pub(crate) const MIN_VIEW: f32 = 20.0_f32;

pub(crate) const MAX_VIEW: f32 = 640.0_f32;

/// The region where rectangles can be placed: a `MAX_VIEW`×`MAX_VIEW`
/// square centered on the `IMG_SIZE`×`IMG_SIZE` canvas, i.e.
/// `[WORLD_MIN, WORLD_MAX]²` (`[-240, 400]²`). The view must stay
/// entirely inside this region at any zoom — that limits right-drag
/// panning (and zooming) to the placeable region: zoomed out to
/// `MAX_VIEW` the whole region is visible and panning is a no-op;
/// zoomed in, the view can slide inside it.
pub(crate) const WORLD_MIN: f32 = IMG_SIZE / 2.0 - MAX_VIEW / 2.0; // -240

pub(crate) const WORLD_MAX: f32 = IMG_SIZE / 2.0 + MAX_VIEW / 2.0; // 400

/// A square drawn as a `<rect>` inside the dynamically generated SVG image.
///
/// New squares are added as true squares (equal width and height); an
/// edge/corner drag can then stretch them into a rectangle — `size`
/// carries independent width and height.
///
/// The square is **not** an egui widget and **not** drawn with the egui
/// painter: it only exists in the SVG string (see [`build_svg`]), and its
/// pixels come from that string being rasterized (resvg) into the shared
/// texture. The app only hit-tests the square's screen rect against a
/// center/outline-band zone (no egui interaction claim, no pixels, no
/// layout space) so — with the Select tool active — a left press on the
/// center moves it and a left press on the outline band resizes it (see
/// [`hit_zone`]).
pub(crate) struct Square {
    /// Stable id (identifies the square while it is being dragged).
    pub(crate) id: u32,
    /// Center in SVG units (image space — the canvas is `0..160`, but a
    /// square may also live anywhere in the visible view, which can
    /// extend beyond the canvas when zoomed/panned out).
    pub(crate) center: egui::Pos2,
    /// Width and height in SVG units (independent — a resize can stretch
    /// the square into a rectangle).
    pub(crate) size: egui::Vec2,
    pub(crate) color: egui::Color32,
}

impl Square {
    /// The square's rect in SVG units.
    pub(crate) fn rect(&self) -> egui::Rect {
        egui::Rect::from_center_size(self.center, self.size)
    }
}

/// Which part of a square the pointer is over (screen space): its center
/// (a left press *moves* the square) or the band around its outline
/// (a left press *resizes* it).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Zone {
    /// Inside the square, away from the outline.
    Center,
    /// Near a vertical edge (left or right side).
    EdgeX,
    /// Near a horizontal edge (top or bottom side).
    EdgeY,
    /// Near a corner.
    Corner,
}

impl Zone {
    /// `true` for the outline-band zones (a left press resizes the square).
    pub(crate) fn is_edge(self) -> bool {
        !matches!(self, Zone::Center)
    }
}

/// The active left-mouse tool over the image (selected with the Add / Select
/// buttons in the top row):
///
/// - [`Tool::Select`] (the default): a left press on a square's center
///   moves it, on its outline band resizes it (grab-and-hold, see
///   `update_square_drag`).
/// - [`Tool::Add`]: a left click on the image places a new square at the
///   cursor position (see `update_add`).
/// - [`Tool::Delete`]: a left click on the image removes the highlighted
///   (frontmost) square under the cursor (see `update_delete`).
///
/// The tool only changes what the left button does over the image — the
/// buttons, the right-drag pan, the wheel zoom and the window move/resize
/// behave the same in every tool.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Tool {
    /// Select & manipulate squares: left-drag the center (move) or the
    /// outline band (resize).
    Select,
    /// Place new squares: a left click on the image adds a square at the
    /// cursor position.
    Add,
    /// Remove squares: a left click on the image deletes the square under
    /// the cursor.
    Delete,
}

/// Minimum width/height of a square (or rectangle) in SVG units: a resize
/// never shrinks a side below this.
pub(crate) const MIN_SIDE: f32 = 4.0_f32;

/// On-screen width (px) of the outline band of a square: a left press
/// inside the band resizes the square, one in the center moves it. The
/// band is capped per axis at a quarter of the square's on-screen size in
/// that axis, so even a small square keeps a usable center.
pub(crate) const EDGE_BAND_PX: f32 = 6.0_f32;

/// Square outline (stroke), default: a subtle dark line.
pub(crate) const STROKE_DEFAULT: (u8, u8, u8) = (71, 85, 105); // #475569

/// Square outline when the outline band is hovered / being resized:
/// clearly darker (and thicker), so a left press there reads as "resize".
pub(crate) const STROKE_EDGE_HOVER: (u8, u8, u8) = (15, 23, 42); // #0f172a

/// Square fill when the center is hovered / being moved: a strong
/// highlight, so a left press there reads as "move".
pub(crate) const FILL_CENTER_HOVER: (u8, u8, u8) = (37, 99, 235); // #2563eb

/// Corner radius of every `<rect>` (SVG units) — shared by the rendered
/// rect and the saved-file metadata (one source of truth).
pub(crate) const RX: f32 = 3.0_f32;

/// Default outline width of a square (SVG units).
pub(crate) const STROKE_WIDTH: f32 = 0.8_f32;

/// The square's on-screen rect at the current zoom: its SVG rect mapped
/// into `img_rect`. (Built from min/max — `from_center_size` with a
/// top-left point as the "center" would shift the rect up-left by half
/// the square.)
pub(crate) fn sq_screen_rect(view: [f32; 4], sq: &Square, img_rect: egui::Rect) -> egui::Rect {
    let scale = img_rect.width() / view[2]; // points per SVG unit
    let r = sq.rect();
    let min = img_rect.left_top()
        + egui::vec2((r.min.x - view[0]) * scale, (r.min.y - view[1]) * scale);
    egui::Rect::from_min_max(min, min + egui::vec2(r.width() * scale, r.height() * scale))
}

/// Which zone of `rect` (screen space) contains `pos`, or `None` when the
/// pointer is outside the square: the center (a left press moves the
/// square) or the band of `band.x` px around the left/right outline and
/// `band.y` px around the top/bottom outline (a left press resizes it).
/// Corners count as the outline band.
pub(crate) fn hit_zone(rect: egui::Rect, pos: egui::Pos2, band: egui::Vec2) -> Option<Zone> {
    if !rect.contains(pos) {
        return None;
    }
    let near_v = pos.x <= rect.min.x + band.x || pos.x >= rect.max.x - band.x;
    let near_h = pos.y <= rect.min.y + band.y || pos.y >= rect.max.y - band.y;
    Some(match (near_v, near_h) {
        (false, false) => Zone::Center,
        (true, true) => Zone::Corner,
        (true, false) => Zone::EdgeX,
        (false, true) => Zone::EdgeY,
    })
}

/// The fixed anchor + per-axis direction of an outline-band resize of `sq`
/// when the grab point (SVG units) is on the outline band: on each axis,
/// the side of the square *opposite* the grab point is fixed — grab on the
/// left half → the right side stays put (dir −1), right half → the left
/// side (dir +1); same top/bottom — so the grabbed edge follows the
/// pointer while the opposite edge stays put. (For a single-edge zone only
/// the grabbed axis matters; the other axis is left untouched.)
pub(crate) fn anchor_and_dir(sq: &Square, grab: egui::Pos2) -> (egui::Pos2, egui::Vec2) {
    let r = sq.rect();
    let (ax, dx) = if grab.x < sq.center.x {
        (r.max.x, -1.0_f32)
    } else {
        (r.min.x, 1.0_f32)
    };
    let (ay, dy) = if grab.y < sq.center.y {
        (r.max.y, -1.0_f32)
    } else {
        (r.min.y, 1.0_f32)
    };
    (egui::pos2(ax, ay), egui::vec2(dx, dy))
}

/// Resize `sq` in place, anchored at `anchor` (SVG units), so the grabbed
/// outline passes through `grab`: on each active axis (zone `EdgeX` →
/// width, `EdgeY` → height, `Corner` → both) the extent from the anchor
/// toward the grab side becomes `|grab − anchor|`, clamped to
/// `[MIN_SIDE, limit]` — `limit` being how far the anchor reaches toward
/// the grab side within the current view (`[view_x, view_y, view_w,
/// view_h]`). Inactive axes are untouched, so a square can be stretched
/// into a rectangle (and back). (`Zone::Center` never resizes; keep the
/// function total.)
pub(crate) fn resize_square(
    sq: &mut Square,
    anchor: egui::Pos2,
    dir: egui::Vec2,
    zone: Zone,
    grab: egui::Pos2,
    view: [f32; 4],
) {
    if zone == Zone::EdgeX || zone == Zone::Corner {
        // `max`/`min` instead of `clamp`: when the anchor sits within
        // MIN_SIDE of the view edge the limit can be smaller than
        // MIN_SIDE, and `clamp` would panic. (In reachable states the
        // limit is always ≥ MIN_SIDE — the anchor is the near side of a
        // rect that is at most as big as the view.)
        let limit = if dir.x < 0.0_f32 {
            anchor.x - view[0]
        } else {
            view[0] + view[2] - anchor.x
        };
        let w = (grab.x - anchor.x).abs().max(MIN_SIDE).min(limit);
        sq.size.x = w;
        sq.center.x = anchor.x + dir.x * w / 2.0_f32;
    }
    if zone == Zone::EdgeY || zone == Zone::Corner {
        let limit = if dir.y < 0.0_f32 {
            anchor.y - view[1]
        } else {
            view[1] + view[3] - anchor.y
        };
        let h = (grab.y - anchor.y).abs().max(MIN_SIDE).min(limit);
        sq.size.y = h;
        sq.center.y = anchor.y + dir.y * h / 2.0_f32;
    }
}

#[cfg(test)]
pub(crate) fn sample_square(id: u32) -> Square {
    Square {
        id,
        center: egui::pos2(80.0, 80.0),
        size: egui::vec2(20.0, 20.0),
        color: egui::Color32::from_rgb(255, 122, 89),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hit_zone_center_edge() {
        let rect = egui::Rect::from_min_max(egui::pos2(100.0, 100.0), egui::pos2(140.0, 140.0));
        let band = egui::vec2(6.0_f32, 6.0_f32);
        // outside the square → no zone at all:
        assert_eq!(hit_zone(rect, egui::pos2(99.0, 120.0), band), None);
        assert_eq!(hit_zone(rect, egui::pos2(141.0, 120.0), band), None);
        // inside, away from the outline → center (move):
        assert_eq!(hit_zone(rect, egui::pos2(120.0, 120.0), band), Some(Zone::Center));
        assert_eq!(hit_zone(rect, egui::pos2(115.0, 120.0), band), Some(Zone::Center));
        // the outline band → resize:
        assert_eq!(hit_zone(rect, egui::pos2(101.0, 120.0), band), Some(Zone::EdgeX)); // left
        assert_eq!(hit_zone(rect, egui::pos2(139.0, 120.0), band), Some(Zone::EdgeX)); // right
        assert_eq!(hit_zone(rect, egui::pos2(120.0, 101.0), band), Some(Zone::EdgeY)); // top
        assert_eq!(hit_zone(rect, egui::pos2(120.0, 139.0), band), Some(Zone::EdgeY)); // bottom
        // the band boundary itself counts as the outline:
        assert_eq!(hit_zone(rect, egui::pos2(106.0, 120.0), band), Some(Zone::EdgeX));
        // corners count as the outline band:
        assert_eq!(hit_zone(rect, egui::pos2(101.0, 101.0), band), Some(Zone::Corner));
        assert_eq!(hit_zone(rect, egui::pos2(139.0, 139.0), band), Some(Zone::Corner));
        // a 40×20 rectangle: the band caps per axis (6 px left/right,
        // 5 px top/bottom) — a point within 6 px horizontally but 5+ px
        // vertically is still the left/right outline:
        let rrect = egui::Rect::from_min_max(egui::pos2(100.0, 110.0), egui::pos2(140.0, 130.0));
        let rband = egui::vec2(6.0_f32, 5.0_f32);
        assert_eq!(hit_zone(rrect, egui::pos2(120.0, 120.0), rband), Some(Zone::Center));
        assert_eq!(hit_zone(rrect, egui::pos2(105.5, 120.0), rband), Some(Zone::EdgeX));
        assert_eq!(hit_zone(rrect, egui::pos2(134.5, 120.0), rband), Some(Zone::EdgeX));
        assert_eq!(hit_zone(rrect, egui::pos2(120.0, 115.0), rband), Some(Zone::EdgeY));
        assert_eq!(hit_zone(rrect, egui::pos2(120.0, 125.0), rband), Some(Zone::EdgeY));
        assert_eq!(hit_zone(rrect, egui::pos2(105.5, 115.0), rband), Some(Zone::Corner));
    }

    #[test]
    fn anchor_and_dir_pick() {
        let sq = sample_square(1); // center (80,80), 20×20 → x 70..90, y 70..90
        // grab on the left edge → the right side stays fixed (dir −1);
        // the grab point is on the center line vertically → the bottom
        // side (min_y, dir +1):
        let (anchor, dir) = anchor_and_dir(&sq, egui::pos2(72.0, 80.0));
        assert_eq!(anchor, egui::pos2(90.0, 70.0));
        assert_eq!(dir, egui::vec2(-1.0, 1.0));
        // grab on the top edge → the bottom side stays fixed (dir −1):
        let (anchor, dir) = anchor_and_dir(&sq, egui::pos2(80.0, 72.0));
        assert_eq!(anchor, egui::pos2(70.0, 90.0));
        assert_eq!(dir, egui::vec2(1.0, -1.0));
        // grab on the bottom-left corner → the top-right side stays fixed:
        let (anchor, dir) = anchor_and_dir(&sq, egui::pos2(71.0, 89.0));
        assert_eq!(anchor, egui::pos2(90.0, 70.0));
        assert_eq!(dir, egui::vec2(-1.0, 1.0));
        // grab on the top-right corner → the bottom-left side stays fixed:
        let (anchor, dir) = anchor_and_dir(&sq, egui::pos2(89.0, 71.0));
        assert_eq!(anchor, egui::pos2(70.0, 90.0));
        assert_eq!(dir, egui::vec2(1.0, -1.0));
    }

    #[test]
    fn resize_square_edge_and_corner() {
        let mut sq = sample_square(1); // center (80,80), 20×20 → x 70..90, y 70..90
        // left edge (the right side x=90 stays fixed, dir −1), grow to x=50:
        // the width becomes 40, the height stays 20:
        resize_square(
            &mut sq,
            egui::pos2(90.0, 70.0),
            egui::vec2(-1.0, 1.0),
            Zone::EdgeX,
            egui::pos2(50.0, 80.0),
            [0.0, 0.0, 160.0, 160.0],
        );
        assert_eq!(sq.center, egui::pos2(70.0, 80.0));
        assert_eq!(sq.size, egui::vec2(40.0, 20.0));
        // shrinking is clamped to MIN_SIDE (width only — an edge drag
        // leaves the other axis untouched):
        resize_square(
            &mut sq,
            egui::pos2(90.0, 70.0),
            egui::vec2(-1.0, 1.0),
            Zone::EdgeX,
            egui::pos2(88.0, 80.0),
            [0.0, 0.0, 160.0, 160.0],
        );
        assert_eq!(sq.center, egui::pos2(88.0, 80.0));
        assert_eq!(sq.size, egui::vec2(MIN_SIDE, 20.0));
        // top edge of a fresh square (the bottom side y=90 stays fixed,
        // dir −1), grow upward to y=40: the height becomes 50, the width
        // stays 20 — an edge drag resizes one axis only:
        let mut sq = sample_square(2);
        resize_square(
            &mut sq,
            egui::pos2(70.0, 90.0),
            egui::vec2(1.0, -1.0),
            Zone::EdgeY,
            egui::pos2(80.0, 40.0),
            [0.0, 0.0, 160.0, 160.0],
        );
        assert_eq!(sq.center, egui::pos2(80.0, 65.0));
        assert_eq!(sq.size, egui::vec2(20.0, 50.0));
        // a corner grab resizes both axes independently (a square becomes
        // a rectangle): anchor at the bottom-right corner (90,90),
        // dir (−1,−1), grab to (60,50):
        let mut sq = sample_square(3);
        resize_square(
            &mut sq,
            egui::pos2(90.0, 90.0),
            egui::vec2(-1.0, -1.0),
            Zone::Corner,
            egui::pos2(60.0, 50.0),
            [0.0, 0.0, 160.0, 160.0],
        );
        assert_eq!(sq.center, egui::pos2(75.0, 70.0));
        assert_eq!(sq.size, egui::vec2(30.0, 40.0));
        // the view edge limits the growth (view = the 160×160 canvas
        // here; bottom edge y=110, dir +1):
        let mut sq = Square {
            id: 4,
            center: egui::pos2(80.0, 100.0),
            size: egui::vec2(20.0, 20.0),
            color: egui::Color32::from_rgb(255, 122, 89),
        };
        resize_square(
            &mut sq,
            egui::pos2(70.0, 110.0),
            egui::vec2(1.0, 1.0),
            Zone::EdgeY,
            egui::pos2(80.0, 300.0),
            [0.0, 0.0, 160.0, 160.0],
        );
        assert_eq!(sq.center, egui::pos2(80.0, 135.0));
        assert_eq!(sq.size, egui::vec2(20.0, 50.0));
        // extending away from the canvas is limited by the anchor itself
        // (left edge x=80, anchor at x=100, dir −1):
        let mut sq = Square {
            id: 5,
            center: egui::pos2(90.0, 80.0),
            size: egui::vec2(20.0, 20.0),
            color: egui::Color32::from_rgb(255, 122, 89),
        };
        resize_square(
            &mut sq,
            egui::pos2(100.0, 70.0),
            egui::vec2(-1.0, 1.0),
            Zone::EdgeX,
            egui::pos2(20.0, 80.0),
            [0.0, 0.0, 160.0, 160.0],
        );
        assert_eq!(sq.center, egui::pos2(60.0, 80.0));
        assert_eq!(sq.size, egui::vec2(80.0, 20.0));
        // zoomed-out view (640×640): the limit follows the view, not the
        // 160×160 canvas. Square at (300,300), 20×20 → x 290..310;
        // right-edge grab → anchor at the left side (290), dir +1, grab
        // to x = 500 → width 210 (the old canvas limit would have been
        // 160 − 290 < 0 and broken this):
        let mut sq = Square {
            id: 6,
            center: egui::pos2(300.0, 300.0),
            size: egui::vec2(20.0, 20.0),
            color: egui::Color32::from_rgb(255, 122, 89),
        };
        resize_square(
            &mut sq,
            egui::pos2(290.0, 290.0),
            egui::vec2(1.0, 1.0),
            Zone::EdgeX,
            egui::pos2(500.0, 300.0),
            [0.0, 0.0, 640.0, 640.0],
        );
        assert_eq!(sq.center, egui::pos2(395.0, 300.0));
        assert_eq!(sq.size, egui::vec2(210.0, 20.0));
        // and the growth is capped at the opposite view edge (grab to
        // x = 700 → width capped at 640 − 290 = 350, flush with the
        // edge):
        resize_square(
            &mut sq,
            egui::pos2(290.0, 290.0),
            egui::vec2(1.0, 1.0),
            Zone::EdgeX,
            egui::pos2(700.0, 300.0),
            [0.0, 0.0, 640.0, 640.0],
        );
        assert_eq!(sq.center, egui::pos2(465.0, 300.0));
        assert_eq!(sq.size, egui::vec2(350.0, 20.0));
    }
}
