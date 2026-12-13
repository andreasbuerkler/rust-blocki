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
/// New squares are added as `INITIAL_SIDE`×`INITIAL_SIDE` squares placed
/// on the routing grid; an edge/corner drag can then stretch them into a
/// rectangle — `size` carries the independent width and height the user
/// selected (always multiples of [`GRID_STEP`]).
///
/// **Two size values.** `size` is the size the *user selected*;
/// `route_size` is the size given by the router's automatic resize: the
/// router extends the rectangle in one direction (right/down from the
/// base min corner) to provide the connection points the lines on its
/// edges need — with several lines on an edge they are equally spaced
/// (equal gaps between the lines *and* between the lines and the edge
/// ends, each a grid multiple), which may require extending the edge
/// even when it has enough points; a lone line keeps the middle
/// placement under the capacity rule (`L/GRID_STEP − 1` interior
/// connection points). `route_size ≥ size` per axis, and `route_size`
/// reverts to `size` as soon as the extension is not needed anymore
/// (recomputed every frame by [`crate::document::Document::reroute`]).
/// [`rect`] is the **rendered** rect (`route_size`); [`base_rect`] is
/// the user-selected one.
///
/// The square is **not** an egui widget and **not** drawn with the egui
/// painter: it only exists in the SVG string (see `build_screen_svg`), and its
/// pixels come from that string being rasterized (resvg) into the shared
/// texture. The app only hit-tests the square's screen rect against which
/// edges (or the center) (no egui interaction claim, no pixels, no layout
/// space) so — with the Select tool active — a left press on the center
/// moves it and a left press near an edge resizes that edge (a corner,
/// both of its edges — see [`hit_edges`]).
///
/// `PartialEq` is derived so the Add tool's placement preview (a ghost
/// `Rectangle` in `App::preview`) can be change-detected against the stored
/// one — the same idiom as `RectangleHint`.
#[derive(Clone, Copy, PartialEq, Debug)]
pub(crate) struct Rectangle {
    /// Stable id (identifies the square while it is being dragged).
    pub(crate) id: u32,
    /// Center (SVG units) of the **user-selected** rectangle
    /// (image space — the canvas is `0..160`, but a square may also live
    /// anywhere in the visible view, which can extend beyond the canvas
    /// when zoomed/panned out).
    pub(crate) center: egui::Pos2,
    /// The size the **user selected** (width, height) in SVG units —
    /// independent (a resize can stretch the square into a rectangle),
    /// always a multiple of [`GRID_STEP`] and at least [`MIN_SIDE`].
    pub(crate) size: egui::Vec2,
    /// The size given by the router's automatic resize for adding
    /// connection points (≥ `size` per axis; extends right/down from
    /// the base min corner). Recomputed from the line counts every
    /// frame (`Document::reroute`) — the extension reverts to `size`
    /// automatically when the extra connection points are not needed
    /// anymore.
    pub(crate) route_size: egui::Vec2,
    pub(crate) color: egui::Color32,
}

impl Rectangle {
    /// The **user-selected** rect (base geometry): `center ± size / 2`.
    /// The line-edge assignment and the routing extension are computed
    /// from this geometry — stable against the extension itself.
    pub(crate) fn base_rect(&self) -> egui::Rect {
        egui::Rect::from_center_size(self.center, self.size)
    }

    /// The square's **rendered** rect in SVG units: the base min corner
    /// (the router extends right/down only) with the effective
    /// `route_size`.
    pub(crate) fn rect(&self) -> egui::Rect {
        egui::Rect::from_min_size(self.base_rect().min, self.route_size)
    }
}

/// The edge of the line's `from` rectangle `a` the line leaves from
/// (index 0 = left, 1 = right, 2 = top, 3 = bottom), and its `to`
/// rectangle `c`'s key along that edge — `c.center.y` on a vertical
/// edge, `c.center.x` on a horizontal one (the occupant ordering): the
/// `from` rectangle always keeps the edge facing `c` along the
/// **dominant axis** of the center-to-center direction — left/right
/// when the centers share a row or differ more along x (a tie goes to
/// x), top/bottom otherwise — so the segment leaving `a` is
/// perpendicular to it.
pub(crate) fn from_edge_and_key(a: &Rectangle, c: &Rectangle) -> (usize, f32) {
    let dx = c.center.x - a.center.x;
    let dy = c.center.y - a.center.y;
    if dy == 0.0 || dx.abs() >= dy.abs() {
        (if dx >= 0.0 { 1 } else { 0 }, c.center.y)
    } else {
        (if dy >= 0.0 { 3 } else { 2 }, c.center.x)
    }
}

/// The edge of the line's `to` rectangle `a` the line lands on (index
/// 0 = left, 1 = right, 2 = top, 3 = bottom), and its `from` rectangle
/// `c`'s key along that edge — `c.center.y` on a vertical edge,
/// `c.center.x` on a horizontal one (the occupant ordering): the
/// complement of [`from_edge_and_key`] — the **facing edge** of `a`
/// along the dominant axis: a line is always connected between two
/// **facing edges** of its two rectangles, and the segment arriving at
/// `a` is perpendicular to its edge (a tie between the axes goes to
/// x).
pub(crate) fn to_edge_and_key(a: &Rectangle, c: &Rectangle) -> (usize, f32) {
    let dx = a.center.x - c.center.x;
    let dy = a.center.y - c.center.y;
    if dy == 0.0 || dx.abs() >= dy.abs() {
        (if dx >= 0.0 { 0 } else { 1 }, c.center.y)
    } else {
        (if dy >= 0.0 { 2 } else { 3 }, c.center.x)
    }
}

/// The on-screen shape of a line — the polyline the router produced
/// (see [`crate::router`]): its points, starting at the endpoint on the
/// `from` rectangle and ending at the endpoint on the `to` rectangle
/// (both perpendicular to their rectangle's edge), with the 90° bends
/// between them as intermediate points. Consecutive points differ on
/// exactly one axis (every segment is horizontal or vertical); collinear
/// and duplicate points are compressed away, so a straight line is the
/// plain two-point segment.
///
/// `dashed` marks the **fallback** shape: no valid grid route existed
/// (the routing rules — no crossing, no overlap, the 5-unit keep-out —
/// could not be satisfied), so the line connects the two rectangles in
/// the shortest way instead, drawn dashed and *not* following the grid.
#[derive(Clone, Debug)]
pub(crate) struct LineShape {
    /// The polyline's points (≥ 2) — endpoint, bends, endpoint.
    pub(crate) points: Vec<egui::Pos2>,
    /// `true` for the unroutable fallback (drawn dashed, off-grid).
    pub(crate) dashed: bool,
}

/// A line drawn between two rectangles: it connects at a 90° angle to
/// each of the rectangles with ids `from` and `to`, on the edges the
/// rule assigns to each end (equally spaced along the edge when
/// several lines share it — see [`crate::router`]). The route is resolved at
/// render time from the current rectangle positions — moving or deleting
/// an endpoint rectangle moves or removes the line. The line runs only
/// horizontally or vertically along the 5-unit routing grid with the
/// least bends possible, never crossing or touching another line
/// ([`crate::router`]); when no valid grid route exists it falls back to
/// the shortest direct connection, drawn dashed ([`LineShape`]) — and is
/// drawn inside the SVG (below the rectangles)
/// in its own color
/// ([`color`]), is never an egui widget, and is saved with the document
/// (the `<metadata>` JSON carries the two endpoint ids and the color,
/// see `file_io::svg_metadata`).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct Line {
    /// Stable id.
    pub(crate) id: u32,
    /// The id of the first endpoint rectangle.
    pub(crate) from: u32,
    /// The id of the second endpoint rectangle.
    pub(crate) to: u32,
    /// The line's color (one of [`COLOR_CHOICES`]): a new line takes the
    /// **Color** tool's currently selected color (the same one new
    /// squares get), and the **Color** tool recolors it — see
    /// `ImageView::update_color`.
    pub(crate) color: egui::Color32,
}

/// Which edges of a square the pointer is near (screen space): any
/// combination of the four sides — all `false` (center) means a left press
/// *moves* the square, one edge means the pointer is near that edge (a
/// left press *resizes* it along that edge's axis), two adjacent edges
/// means a corner (a left press resizes both axes).
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub(crate) struct Edges {
    /// Near the left edge.
    pub(crate) left: bool,
    /// Near the right edge.
    pub(crate) right: bool,
    /// Near the top edge.
    pub(crate) top: bool,
    /// Near the bottom edge.
    pub(crate) bottom: bool,
}

impl Edges {
    /// No edge — the pointer is over the square's center.
    pub(crate) const NONE: Self = Self {
        left: false,
        right: false,
        top: false,
        bottom: false,
    };

    /// `true` when the pointer is near at least one edge (a left press
    /// resizes the square).
    pub(crate) fn is_edge(self) -> bool {
        self.left || self.right || self.top || self.bottom
    }

    /// `true` when a left- or right-edge grab: those edges resize the
    /// *width*.
    pub(crate) fn resizes_width(self) -> bool {
        self.left || self.right
    }

    /// `true` when a top- or bottom-edge grab: those edges resize the
    /// *height*.
    pub(crate) fn resizes_height(self) -> bool {
        self.top || self.bottom
    }
}

/// The hover highlight of one square: which square (`id`) and which of
/// its edges the pointer is near (all `false` = its center) — or the drag
/// is grabbing. A screen aid drawn *inside the SVG* (see
/// `build_screen_svg`): the shared hover highlight — a 50%-opaque
/// `#808080` rect, expanded 5 px in all directions (5-px rounded
/// corners), on top of the square (center) or of each selected edge
/// (edge/corner — one bar per
/// edge). The Delete and Color tools always use `whole()` — their
/// press acts on the square as a whole (removal/recolor), so they
/// highlight the whole square, never an edge. Never drawn with egui,
/// never saved (the `file_io` module's `build_save_svg` takes no hint).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct RectangleHint {
    /// The highlighted square's id.
    pub(crate) id: u32,
    /// The highlighted part of the square: the edges the pointer is near
    /// (all `false` = the center).
    pub(crate) edges: Edges,
}

impl RectangleHint {
    /// The same square with **no edges** (the whole-square highlight):
    /// the hover case of the Delete and Color tools — a left press acts
    /// on the square as a whole (it removes or recolors it), so the
    /// highlight is the whole-rect one wherever on the square the
    /// pointer sits (the same point would resize the square under the
    /// Select tool, but not under these).
    pub(crate) fn whole(self) -> Self {
        Self {
            id: self.id,
            edges: Edges::NONE,
        }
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
///   (frontmost) square under the cursor, or a placed line in empty image
///   space — the delete target is highlighted on hover with the shared
///   hover highlight (a 50%-opaque `#808080` rect on top of the item,
///   expanded 5 px, with 5-px rounded corners) (see `update_delete`).
/// - [`Tool::Line`]: a left click on a rectangle starts a line from it;
///   a second click on another rectangle commits the line between the
///   two rectangles (each connected at a 90° angle), a click on the first
///   rectangle (or on empty image space) cancels it (see `update_line`).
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
    /// cursor position in the **Color** tool's selected color (one of
    /// [`COLOR_CHOICES`]).
    Add,
    /// Remove squares and lines: a left click on the image deletes the
    /// square under the cursor, or a placed line in empty image space —
    /// the delete target is highlighted on hover with the shared hover
    /// highlight (a 50%-opaque `#808080` rect on top of the item,
    /// expanded 5 px, with 5-px rounded corners).
    Delete,
    /// Draw lines between rectangles (add-only — removing a line is the
    /// Delete tool's job): a left click on one rectangle starts the line,
    /// a second click on another rectangle connects the two rectangles —
    /// each at a 90° angle, routed along the 5-unit grid (see
    /// [`crate::router`]) and equally spaced along the edge when
    /// several lines share it — a click on the first
    /// rectangle or on empty image space cancels.
    Line,
    /// Recolor rectangles and lines: a left click on a rectangle or on
    /// a placed line in empty image space sets it to the currently
    /// selected color (one of [`COLOR_CHOICES`], picked on the Color
    /// button's dropdown — see `Buttons::color_menu`); the target (the
    /// frontmost rectangle under the cursor, or the line under it while
    /// no rectangle is) is highlighted the same way the Delete tool
    /// highlights its target (see `ImageView::update_color`).
    Color,
}

/// The in-flight left-drag interaction with a square (Select tool), held
/// for as long as the button is held (grab-and-hold, driven from raw
/// primary-pointer state in `update_square_drag`):
#[derive(Clone, Copy, PartialEq, Debug)]
pub(crate) enum DragState {
    /// The square (id) is being moved — grabbed at its center; it follows
    /// the pointer while the button is held. `min` is the **un-snapped**
    /// min corner (SVG units) the drag has accumulated so far: the
    /// stored square always sits on the routing grid, but the pointer
    /// position keeps accumulating between grid crossings, so a slow
    /// drag (less than half a grid step per frame) still moves the
    /// square once it crosses a boundary — the sub-step movement is
    /// never dropped.
    Move { id: u32, min: egui::Pos2 },
    /// The square (id) is being resized — grabbed at the edges in
    /// `edges` (a corner grabs both of its edges), with the side opposite
    /// the grab point fixed at `anchor` (SVG units) and the grabbed edge(s)
    /// extending `dir` (±1 per axis) toward the pointer (see
    /// `anchor_and_dir`).
    Resize {
        id: u32,
        edges: Edges,
        anchor: egui::Pos2,
        dir: egui::Vec2,
    },
}

impl DragState {
    /// The hover highlight (`App::hint`) a drag represents: a move
    /// highlights the center (no edges), a resize the grabbed edges.
    pub(crate) fn hint(self) -> RectangleHint {
        match self {
            DragState::Move { id, .. } => RectangleHint {
                id,
                edges: Edges::NONE,
            },
            DragState::Resize { id, edges, .. } => RectangleHint { id, edges },
        }
    }
}

/// Minimum width/height of a square (or rectangle) in SVG units: a resize
/// never shrinks a side below this — one routing-grid step, so every
/// side stays a multiple of [`GRID_STEP`].
pub(crate) const MIN_SIDE: f32 = 5.0_f32;

/// The routing grid step (SVG units): lines run along the grid lines
/// every `GRID_STEP` units, rectangles are placed only on the grid and
/// every side is a multiple of it, and the keep-out spacing around a
/// rectangle is `GRID_STEP` too (see [`crate::router`]).
pub(crate) const GRID_STEP: f32 = 5.0_f32;

/// Side of a new square (SVG units): every rectangle the **Add** tool
/// places starts as this exact square (`25 = 5 × 5` grid steps — the
/// initial size the routing rules define).
pub(crate) const INITIAL_SIDE: f32 = 25.0_f32;

/// On-screen width (px) of the outline band of a square: a left press
/// inside the band resizes the square, one in the center moves it. The
/// band is capped per axis at a quarter of the square's on-screen size in
/// that axis, so even a small square keeps a usable center.
pub(crate) const EDGE_BAND_PX: f32 = 6.0_f32;

/// On-screen hit tolerance (px) of a placed line: a left press (Delete
/// tool) within this distance of the line's on-screen segment removes
/// the line (see `point_segment_distance` and `update_delete`).
pub(crate) const LINE_HIT_PX: f32 = 3.0_f32;

/// The 9 colors a rectangle can have — the **Color** tool's dropdown
/// choices (see `Buttons::color_menu`) and the color the **Add** tool
/// gives each new square: every color a rectangle can have is
/// therefore selectable, ordered from lightest to darkest (Platinum,
/// Vanilla Custard, Thistle, Muted Teal, Cool Steel, Sky Surge,
/// Tangerine Dream, Old Rose and Carbon Black).
pub(crate) const COLOR_CHOICES: [egui::Color32; 9] = [
    egui::Color32::from_rgb(0xEB, 0xEB, 0xEB), // Platinum
    egui::Color32::from_rgb(0xFF, 0xEF, 0xAD), // Vanilla Custard
    egui::Color32::from_rgb(0xCF, 0xBA, 0xE1), // Thistle
    egui::Color32::from_rgb(0x98, 0xCB, 0xB4), // Muted Teal
    egui::Color32::from_rgb(0x9C, 0xAF, 0xB7), // Cool Steel
    egui::Color32::from_rgb(0x58, 0xB7, 0xDA), // Sky Surge
    egui::Color32::from_rgb(0xE5, 0x8F, 0x65), // Tangerine Dream
    egui::Color32::from_rgb(0xD1, 0x7B, 0x88), // Old Rose
    egui::Color32::from_rgb(0x1F, 0x1F, 0x1F), // Carbon Black
];

/// The default selected color — Platinum, the first `COLOR_CHOICES`
/// entry: the **Color** tool's selection at startup (`Buttons::new`) —
/// and therefore the color new Add squares and new Line-tool lines get
/// until the user picks another.
pub(crate) const DEFAULT_COLOR: egui::Color32 = egui::Color32::from_rgb(0xEB, 0xEB, 0xEB);

/// The square's on-screen rect at the current zoom: its SVG rect mapped
/// into `img_rect`. (Built from min/max — `from_center_size` with a
/// top-left point as the "center" would shift the rect up-left by half
/// the square.)
pub(crate) fn sq_screen_rect(view: egui::Rect, sq: &Rectangle, img_rect: egui::Rect) -> egui::Rect {
    let scale = img_rect.width() / view.width(); // points per SVG unit
    let r = sq.rect();
    let min = img_rect.left_top()
        + egui::vec2(
            (r.min.x - view.min.x) * scale,
            (r.min.y - view.min.y) * scale,
        );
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

/// The screen point of an SVG point `pos` at the current view: the exact
/// inverse of `screen_to_svg` — per axis,
/// `img.min + (pos − view.min) · (img.size / view.size)`. (The view keeps
/// the image's aspect — see `fit_view_aspect` — so both axes use the same
/// scale.)
///
/// Used by the Delete tool to map a line's endpoints
/// into screen space for its line-removal hit test
/// (`point_segment_distance` with the `LINE_HIT_PX` tolerance).
pub(crate) fn svg_to_screen(view: egui::Rect, img_rect: egui::Rect, pos: egui::Pos2) -> egui::Pos2 {
    egui::pos2(
        img_rect.min.x + (pos.x - view.min.x) * (img_rect.width() / view.width()),
        img_rect.min.y + (pos.y - view.min.y) * (img_rect.height() / view.height()),
    )
}

/// Which edges of `rect` (screen space) `pos` is near, or `None` when the
/// pointer is outside the square: the center (all edges `false`, a left
/// press moves the square) or the band of `band.x` px around the left and
/// right edges and `band.y` px around the top and bottom edges (a left
/// press resizes those edges). A point near a corner is near both of its
/// edges.
pub(crate) fn hit_edges(rect: egui::Rect, pos: egui::Pos2, band: egui::Vec2) -> Option<Edges> {
    if !rect.contains(pos) {
        return None;
    }
    Some(Edges {
        left: pos.x <= rect.min.x + band.x,
        right: pos.x >= rect.max.x - band.x,
        top: pos.y <= rect.min.y + band.y,
        bottom: pos.y >= rect.max.y - band.y,
    })
}

/// The frontmost square under a screen point `pos`, with the edges the
/// pointer is near, or `None` when the pointer is over no square: the
/// squares in *reverse* document order (later squares paint over earlier
/// ones in the SVG, so the last one covering the point is the frontmost
/// one), each mapped to its on-screen rect (`sq_screen_rect`) and tested
/// with `hit_edges` — the edge band being the per-axis capped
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
    squares: &[Rectangle],
    pos: egui::Pos2,
    img_rect: egui::Rect,
) -> Option<RectangleHint> {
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
        hit_edges(sq_rect, pos, band).map(|edges| RectangleHint { id: sq.id, edges })
    })
}

/// The distance (screen-space px) from the point `p` to the line
/// segment `a`–`b`: the perpendicular distance to the segment when the
/// foot of the perpendicular falls between `a` and `b`, otherwise the
/// distance to the nearer endpoint (a degenerate segment — `a == b` — is
/// the distance to that point). Used by the Delete/Color tool's line hit
/// test, per segment of the line's shape (tolerance `LINE_HIT_PX`).
pub(crate) fn point_segment_distance(p: egui::Pos2, a: egui::Pos2, b: egui::Pos2) -> f32 {
    let ab = egui::vec2(b.x - a.x, b.y - a.y);
    let len_sq = (ab.x * ab.x + ab.y * ab.y).max(f32::EPSILON);
    let t = (((p.x - a.x) * ab.x + (p.y - a.y) * ab.y) / len_sq).clamp(0.0_f32, 1.0_f32);
    let foot = egui::pos2(a.x + t * ab.x, a.y + t * ab.y);
    p.distance(foot)
}

/// The fixed anchor + per-axis direction of an outline-band resize of `sq`
/// when the grab point (SVG units) is on the outline band: on each axis,
/// the side of the square *opposite* the grab point is fixed — grab on the
/// left half → the right side stays put (dir −1), right half → the left
/// side (dir +1); same top/bottom — so the grabbed edge follows the
/// pointer while the opposite edge stays put. (For a single-edge grab only
/// the grabbed axis matters; the other axis is left untouched.)
///
/// The anchor is taken from the **base** (user-selected) rect, not the
/// rendered one: `resize_square` writes the user-selected size, so the
/// whole resize stays in the base geometry — a transient router
/// extension (`route_size`) never shifts the anchor.
pub(crate) fn anchor_and_dir(sq: &Rectangle, grab: egui::Pos2) -> (egui::Pos2, egui::Vec2) {
    let r = sq.base_rect();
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

/// Resize `sq`'s **user-selected** size in place, anchored at `anchor`
/// (SVG units), so the grabbed outline passes through `grab`: on each
/// active axis (a left/right edge grab → width, a top/bottom edge grab
/// → height, a corner grab → both) the extent from the anchor toward
/// the grab side becomes `|grab − anchor|`, **quantized to a multiple
/// of [`GRID_STEP`]** (sizes are always grid multiples) and clamped to
/// `[MIN_SIDE, limit]` — `limit` being how far the anchor reaches
/// toward the grab side within the current view (its `min` corner to
/// its `max` corner), quantized down to a grid multiple and floored at
/// `MIN_SIDE` (a side never ends up below the minimum, even when the
/// anchor sits closer to the view edge than `MIN_SIDE`). Inactive axes
/// are untouched, so a square can be stretched into a rectangle (and
/// back). (`Edges::NONE` never resizes; keep the function total.)
pub(crate) fn resize_square(
    sq: &mut Rectangle,
    anchor: egui::Pos2,
    dir: egui::Vec2,
    edges: Edges,
    grab: egui::Pos2,
    view: egui::Rect,
) {
    if edges.resizes_width() {
        // The limit is quantized down to the grid and floored at
        // MIN_SIDE: after a pan/zoom the view edge can sit closer to
        // the anchor than MIN_SIDE (e.g. past a MIN_SIDE-wide square),
        // and a plain clamp-to-limit would shrink the side below the
        // minimum — the floor keeps it at MIN_SIDE.
        let limit = if dir.x < 0.0_f32 {
            anchor.x - view.min.x
        } else {
            view.max.x - anchor.x
        };
        let limit = quantize_down(limit).max(MIN_SIDE);
        let w = quantize((grab.x - anchor.x).abs()).clamp(MIN_SIDE, limit);
        sq.size.x = w;
        sq.center.x = anchor.x + dir.x * w / 2.0_f32;
    }
    if edges.resizes_height() {
        let limit = if dir.y < 0.0_f32 {
            anchor.y - view.min.y
        } else {
            view.max.y - anchor.y
        };
        let limit = quantize_down(limit).max(MIN_SIDE);
        let h = quantize((grab.y - anchor.y).abs()).clamp(MIN_SIDE, limit);
        sq.size.y = h;
        sq.center.y = anchor.y + dir.y * h / 2.0_f32;
    }
}

/// Round `v` to the nearest multiple of [`GRID_STEP`] (halves away from
/// zero): the quantization every rectangle side goes through.
pub(crate) fn quantize(v: f32) -> f32 {
    (v / GRID_STEP).round() * GRID_STEP
}

/// Floor `v` to the nearest multiple of [`GRID_STEP`] at or below it —
/// the view-edge limit of a resize, quantized so the result stays a
/// grid multiple.
pub(crate) fn quantize_down(v: f32) -> f32 {
    (v / GRID_STEP).floor() * GRID_STEP
}

/// Snap a placement so the rectangle's **min corner** lands on the
/// routing grid (nearest multiple of [`GRID_STEP`] per axis): the
/// Add tool places its 25×25 ghost/placement on the grid, and a move
/// re-snaps the grabbed rectangle every frame — rectangles only ever
/// live on the grid. `size` is the rectangle's base (user-selected)
/// size; the min corner is `center − size / 2`.
pub(crate) fn snap_to_grid(center: egui::Pos2, size: egui::Vec2) -> egui::Pos2 {
    let min = center - size / 2.0;
    let snapped = egui::vec2(quantize(min.x), quantize(min.y));
    egui::pos2(snapped.x + size.x / 2.0, snapped.y + size.y / 2.0)
}

// `pub(crate)` so the other modules' tests (e.g. `svg`) can reuse
// the `sample_rectangle` fixture defined in the test file.
#[cfg(test)]
#[path = "../test/model_tests.rs"]
pub(crate) mod tests;
