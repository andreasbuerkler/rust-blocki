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
/// painter: it only exists in the SVG string (see `build_screen_svg`), and its
/// pixels come from that string being rasterized (resvg) into the shared
/// texture. The app only hit-tests the square's screen rect against a
/// center/outline-band zone (no egui interaction claim, no pixels, no
/// layout space) so — with the Select tool active — a left press on the
/// center moves it and a left press on the outline band resizes it (see
/// [`hit_zone`]).
#[derive(Clone, Copy)]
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

/// The hover highlight of one square: which square (`id`) and which part
/// of it (`zone`) the pointer is over — or the drag is grabbing. A screen
/// aid restyled *inside the SVG* (see `build_screen_svg`): never drawn with
/// egui, never saved (`build_save_svg` takes no hint).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct SquareHint {
    /// The highlighted square's id.
    pub(crate) id: u32,
    /// The highlighted part of the square: its center or an outline zone.
    pub(crate) zone: Zone,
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

/// The in-flight left-drag interaction with a square (Select tool), held
/// for as long as the button is held (grab-and-hold, driven from raw
/// primary-pointer state in `update_square_drag`):
#[derive(Clone, Copy, PartialEq, Debug)]
pub(crate) enum DragState {
    /// The square (id) is being moved — grabbed at its center; it follows
    /// the pointer while the button is held.
    Move {
        id: u32,
    },
    /// The square (id) is being resized — grabbed at the outline band
    /// (`zone`), with the side opposite the grab point fixed at `anchor`
    /// (SVG units) and the grabbed edge extending `dir` (±1 per axis)
    /// toward the pointer (see `anchor_and_dir`).
    Resize {
        id: u32,
        zone: Zone,
        anchor: egui::Pos2,
        dir: egui::Vec2,
    },
}

impl DragState {
    /// The hover highlight (`App::hint`) a drag represents: a move
    /// highlights the center (the grabbed zone), a resize its band.
    pub(crate) fn hint(self) -> SquareHint {
        match self {
            DragState::Move { id } => SquareHint {
                id,
                zone: Zone::Center,
            },
            DragState::Resize { id, zone, .. } => SquareHint { id, zone },
        }
    }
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

/// The palette of new squares (cycled by id, see `App::add_square_at`):
/// fixed colors — egui 0.29's `Color32` has no HSV constructor.
/// `PALETTE[0]` is also the fallback fill when a saved SVG's rectangle
/// color is missing or unparseable (see `parse_saved_svg`).
pub(crate) const PALETTE: [egui::Color32; 6] = [
    egui::Color32::from_rgb(255, 214, 90),
    egui::Color32::from_rgb(94, 225, 145),
    egui::Color32::from_rgb(255, 122, 89),
    egui::Color32::from_rgb(125, 185, 255),
    egui::Color32::from_rgb(244, 114, 182),
    egui::Color32::from_rgb(235, 235, 245),
];

/// The square's on-screen rect at the current zoom: its SVG rect mapped
/// into `img_rect`. (Built from min/max — `from_center_size` with a
/// top-left point as the "center" would shift the rect up-left by half
/// the square.)
pub(crate) fn sq_screen_rect(view: egui::Rect, sq: &Square, img_rect: egui::Rect) -> egui::Rect {
    let scale = img_rect.width() / view.width(); // points per SVG unit
    let r = sq.rect();
    let min = img_rect.left_top()
        + egui::vec2((r.min.x - view.min.x) * scale, (r.min.y - view.min.y) * scale);
    egui::Rect::from_min_max(min, min + egui::vec2(r.width() * scale, r.height() * scale))
}

/// The SVG point under a screen point `pos` at the current view: the
/// inverse of `sq_screen_rect`'s mapping — per axis,
/// `view.xy + (pos − img.min) · (view.size / img.size)`. (The view keeps
/// the image's aspect — see `fit_view_aspect` — so both axes use the same
/// scale.)
///
/// The one shared screen→SVG conversion: the wheel-zoom anchor, the
/// resize grab point, and the Add tool's cursor position all use it.
pub(crate) fn screen_to_svg(view: egui::Rect, img_rect: egui::Rect, pos: egui::Pos2) -> egui::Pos2 {
    egui::pos2(
        view.min.x + (pos.x - img_rect.min.x) * (view.width() / img_rect.width()),
        view.min.y + (pos.y - img_rect.min.y) * (view.height() / img_rect.height()),
    )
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

/// The frontmost square under a screen point `pos`, with the zone the
/// pointer is in, or `None` when the pointer is over no square: the
/// squares in *reverse* document order (later squares paint over earlier
/// ones in the SVG, so the last one covering the point is the frontmost
/// one), each mapped to its on-screen rect (`sq_screen_rect`) and tested
/// with `hit_zone` — the outline band being the per-axis capped
/// `EDGE_BAND_PX` (see that const).
///
/// Only positions *inside* `img_rect` can hit a square: a square bigger
/// than the current view projects past the image rect, and its on-screen
/// rect then also covers the button row and the window margins — a press
/// or hover there must not grab, resize or highlight it (the Add, Delete
/// and pan interactions gate their own actions on the image rect for the
/// same reason).
///
/// The shared hit test for everything the left button does over a square:
/// the Select tool's press (grab to move or resize) and hover highlight,
/// and the Delete tool's click target — so all three agree on which
/// square a pointer over the image means.
pub(crate) fn frontmost_hit(
    view: egui::Rect,
    squares: &[Square],
    pos: egui::Pos2,
    img_rect: egui::Rect,
) -> Option<SquareHint> {
    // Only positions inside the image rect can hit a square — a square
    // bigger than the current view projects past it (see the doc above).
    if !img_rect.contains(pos) {
        return None;
    }
    squares.iter().rev().find_map(|sq| {
        let sq_rect = sq_screen_rect(view, sq, img_rect);
        let band = egui::vec2(
            EDGE_BAND_PX.min(sq_rect.width() * 0.25_f32),
            EDGE_BAND_PX.min(sq_rect.height() * 0.25_f32),
        );
        hit_zone(sq_rect, pos, band).map(|zone| SquareHint { id: sq.id, zone })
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
/// the grab side within the current view (its `min` corner to its `max`
/// corner), floored at `MIN_SIDE` (a side never ends up below the
/// minimum, even when the anchor sits closer to the view edge than
/// `MIN_SIDE`). Inactive axes are untouched, so a square can be stretched
/// into a rectangle (and back). (`Zone::Center` never resizes; keep the
/// function total.)
pub(crate) fn resize_square(
    sq: &mut Square,
    anchor: egui::Pos2,
    dir: egui::Vec2,
    zone: Zone,
    grab: egui::Pos2,
    view: egui::Rect,
) {
    if zone == Zone::EdgeX || zone == Zone::Corner {
        // The limit is floored at MIN_SIDE: after a pan/zoom the view
        // edge can sit closer to the anchor than MIN_SIDE (e.g. past a
        // MIN_SIDE-wide square), and a plain clamp-to-limit would shrink
        // the side below the minimum — the floor keeps it at MIN_SIDE.
        let limit = if dir.x < 0.0_f32 {
            anchor.x - view.min.x
        } else {
            view.max.x - anchor.x
        };
        let limit = limit.max(MIN_SIDE);
        let w = (grab.x - anchor.x).abs().max(MIN_SIDE).min(limit);
        sq.size.x = w;
        sq.center.x = anchor.x + dir.x * w / 2.0_f32;
    }
    if zone == Zone::EdgeY || zone == Zone::Corner {
        let limit = if dir.y < 0.0_f32 {
            anchor.y - view.min.y
        } else {
            view.max.y - anchor.y
        };
        let limit = limit.max(MIN_SIDE);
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
    fn frontmost_hit_picks_the_topmost_square_and_zone() {
        // view = the 160×160 canvas over the default 408×408 image
        // (2.55 px per SVG unit):
        let view = egui::Rect::from_min_size(egui::pos2(0.0_f32, 0.0_f32), egui::vec2(160.0_f32, 160.0_f32));
        let img = egui::Rect::from_min_max(egui::pos2(10.0, 48.0), egui::pos2(418.0, 456.0));
        // sq1 (center 80,80, 20×20) → screen (188.5,226.5)–(239.5,277.5),
        // outline band 6 px (51·0.25 > 6):
        let sq1 = sample_square(1);
        assert_eq!(
            frontmost_hit(view, &[sq1], egui::pos2(214.0, 252.0), img),
            Some(SquareHint { id: 1, zone: Zone::Center })
        );
        assert_eq!(
            frontmost_hit(view, &[sq1], egui::pos2(192.0, 252.0), img),
            Some(SquareHint { id: 1, zone: Zone::EdgeX })
        );
        assert_eq!(
            frontmost_hit(view, &[sq1], egui::pos2(214.0, 230.0), img),
            Some(SquareHint { id: 1, zone: Zone::EdgeY })
        );
        assert_eq!(
            frontmost_hit(view, &[sq1], egui::pos2(192.0, 230.0), img),
            Some(SquareHint { id: 1, zone: Zone::Corner })
        );
        // outside the square → no hit at all:
        assert_eq!(frontmost_hit(view, &[sq1], egui::pos2(250.0, 252.0), img), None);
        // a small square (center 40,40, 8×8) → screen (101.8,139.8)–
        // (122.2,160.2): the band is capped at ¼ of its on-screen size
        // (5.1 px, not 6), so (107.0,150.0) is still the center — without
        // the cap it would be the left outline band:
        let small = Square {
            id: 2,
            center: egui::pos2(40.0, 40.0),
            size: egui::vec2(8.0, 8.0),
            color: egui::Color32::from_rgb(94, 225, 145),
        };
        assert_eq!(
            frontmost_hit(view, &[small], egui::pos2(107.0, 150.0), img),
            Some(SquareHint { id: 2, zone: Zone::Center })
        );
        assert_eq!(
            frontmost_hit(view, &[small], egui::pos2(104.0, 150.0), img),
            Some(SquareHint { id: 2, zone: Zone::EdgeX })
        );
        // two overlapping squares (sq3 painted over sq1): the frontmost
        // (last in document order) one wins wherever both cover the
        // pointer, and it is the only one hit where they do not — sq3
        // (center 90,90, 20×20) → screen (214,252)–(265,303):
        let sq3 = Square {
            id: 3,
            center: egui::pos2(90.0, 90.0),
            size: egui::vec2(20.0, 20.0),
            color: egui::Color32::from_rgb(125, 185, 255),
        };
        let both = [sq1, sq3];
        // (230,260) is inside both → the frontmost sq3 is reported (its
        // own zone):
        assert_eq!(
            frontmost_hit(view, &both, egui::pos2(230.0, 260.0), img),
            Some(SquareHint { id: 3, zone: Zone::Center })
        );
        // (260,260) is only over sq3, near its right outline → EdgeX:
        assert_eq!(
            frontmost_hit(view, &both, egui::pos2(260.0, 260.0), img),
            Some(SquareHint { id: 3, zone: Zone::EdgeX })
        );
        // (200,250) is only over sq1 (sq3 does not cover it):
        assert_eq!(
            frontmost_hit(view, &both, egui::pos2(200.0, 250.0), img),
            Some(SquareHint { id: 1, zone: Zone::Center })
        );
    }

    #[test]
    fn frontmost_hit_ignores_positions_outside_the_image_rect() {
        // A square bigger than the current view projects past the image
        // rect — its on-screen rect then also covers the button row and
        // the margins. View (0,0) 20×20 over the 40×40 image (2 px per
        // SVG unit); a 20×20 square centered at (0,0) → SVG rect
        // (−10,−10)–(10,10) → screen (−10,28)–(30,68), reaching up into
        // the button-row band (y < 48):
        let view = egui::Rect::from_min_size(egui::pos2(0.0_f32, 0.0_f32), egui::vec2(20.0_f32, 20.0_f32));
        let img = egui::Rect::from_min_max(egui::pos2(10.0, 48.0), egui::pos2(50.0, 88.0));
        let big = Square {
            id: 1,
            center: egui::pos2(0.0, 0.0),
            size: egui::vec2(20.0, 20.0),
            color: egui::Color32::from_rgb(255, 122, 89),
        };
        // (15, 30): over the button-row band, inside the square's
        // on-screen rect, outside the image rect → no hit (without the
        // guard it would be an EdgeY resize grab):
        assert_eq!(frontmost_hit(view, &[big], egui::pos2(15.0, 30.0), img), None);
        // (15, 50): inside the image rect and the square → hits:
        assert_eq!(
            frontmost_hit(view, &[big], egui::pos2(15.0, 50.0), img),
            Some(SquareHint { id: 1, zone: Zone::Center })
        );
    }

    #[test]
    fn screen_to_svg_maps_the_image_into_the_view() {
        // f32 rounding: compare with a tolerance, not `assert_eq`:
        let near = |a: egui::Pos2, b: egui::Pos2| a.distance(b) < 1e-3_f32;
        // The default 408×408 image over the 160×160 canvas (scale
        // 160/408): the image corners and center map to the view corners
        // and center:
        let view = egui::Rect::from_min_size(egui::pos2(0.0_f32, 0.0_f32), egui::vec2(160.0_f32, 160.0_f32));
        let img = egui::Rect::from_min_max(egui::pos2(10.0, 48.0), egui::pos2(418.0, 456.0));
        assert!(near(screen_to_svg(view, img, egui::pos2(10.0, 48.0)), egui::pos2(0.0, 0.0)));
        assert!(near(
            screen_to_svg(view, img, egui::pos2(418.0, 456.0)),
            egui::pos2(160.0, 160.0)
        ));
        assert!(near(
            screen_to_svg(view, img, egui::pos2(214.0, 252.0)),
            egui::pos2(80.0, 80.0)
        ));
        // A panned/zoomed view over a 200×200 image at the origin (2 px
        // per SVG unit): the screen center of the image maps into the
        // middle of the view:
        let view = egui::Rect::from_min_size(egui::pos2(10.0_f32, 20.0_f32), egui::vec2(80.0_f32, 80.0_f32));
        let img = egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(200.0, 200.0));
        assert!(near(
            screen_to_svg(view, img, egui::pos2(100.0, 100.0)),
            egui::pos2(50.0, 60.0)
        ));
        // The inverse of `sq_screen_rect`: the screen center of a square
        // maps back to its SVG center:
        let view = egui::Rect::from_min_size(egui::pos2(5.0_f32, 8.0_f32), egui::vec2(100.0_f32, 50.0_f32));
        let img = egui::Rect::from_min_max(egui::pos2(10.0, 10.0), egui::pos2(410.0, 210.0));
        let sq = sample_square(1); // center (80,80)
        assert!(near(
            screen_to_svg(view, img, sq_screen_rect(view, &sq, img).center()),
            egui::pos2(80.0, 80.0)
        ));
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
            egui::Rect::from_min_size(egui::pos2(0.0, 0.0), egui::vec2(160.0, 160.0)),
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
            egui::Rect::from_min_size(egui::pos2(0.0, 0.0), egui::vec2(160.0, 160.0)),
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
            egui::Rect::from_min_size(egui::pos2(0.0, 0.0), egui::vec2(160.0, 160.0)),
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
            egui::Rect::from_min_size(egui::pos2(0.0, 0.0), egui::vec2(160.0, 160.0)),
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
            egui::Rect::from_min_size(egui::pos2(0.0, 0.0), egui::vec2(160.0, 160.0)),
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
            egui::Rect::from_min_size(egui::pos2(0.0, 0.0), egui::vec2(160.0, 160.0)),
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
            egui::Rect::from_min_size(egui::pos2(0.0, 0.0), egui::vec2(640.0, 640.0)),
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
            egui::Rect::from_min_size(egui::pos2(0.0, 0.0), egui::vec2(640.0, 640.0)),
        );
        assert_eq!(sq.center, egui::pos2(465.0, 300.0));
        assert_eq!(sq.size, egui::vec2(350.0, 20.0));
    }

    #[test]
    fn resize_keeps_min_side_when_the_view_edge_is_closer() {
        // Reachable state: a MIN_SIDE×MIN_SIDE square whose top-left
        // corner (10, 70) sits just outside the view's top-left corner
        // (11, 71) — the view was panned/zoomed past the square. A
        // corner grab from inside the view (11, 71) then has both
        // limits below MIN_SIDE (14 − 11 = 3, 74 − 71 = 3): the old
        // code let both sides shrink to 3, below MIN_SIDE. A side must
        // never end up under the minimum — the square keeps its
        // MIN_SIDE×MIN_SIDE size, anchored at the opposite corner (14, 74).
        let mut sq = Square {
            id: 1,
            center: egui::pos2(12.0, 72.0),
            size: egui::vec2(4.0, 4.0),
            color: egui::Color32::from_rgb(255, 122, 89),
        };
        // the grab (11, 71) is in the top-left quadrant of the square →
        // anchor at the bottom-right corner, dir (−1, −1):
        let (anchor, dir) = anchor_and_dir(&sq, egui::pos2(11.0, 71.0));
        assert_eq!(anchor, egui::pos2(14.0, 74.0));
        assert_eq!(dir, egui::vec2(-1.0, -1.0));
        resize_square(
            &mut sq,
            anchor,
            dir,
            Zone::Corner,
            egui::pos2(11.0, 71.0),
            egui::Rect::from_min_size(egui::pos2(11.0, 71.0), egui::vec2(100.0, 100.0)),
        );
        assert_eq!(sq.size, egui::vec2(MIN_SIDE, MIN_SIDE));
        // the anchored (bottom-right) corner stays put:
        assert_eq!(sq.rect().max, egui::pos2(14.0, 74.0));
    }
}
