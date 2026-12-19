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
    /// Center in SVG units (image space — the canvas is `0..160`, but a
    /// square may also live anywhere in the visible view, which can
    /// extend beyond the canvas when zoomed/panned out).
    pub(crate) center: egui::Pos2,
    /// Width and height in SVG units (independent — a resize can stretch
    /// the square into a rectangle).
    pub(crate) size: egui::Vec2,
    pub(crate) color: egui::Color32,
}

impl Rectangle {
    /// The square's rect in SVG units.
    pub(crate) fn rect(&self) -> egui::Rect {
        egui::Rect::from_center_size(self.center, self.size)
    }
}

/// The two endpoints of a line and the rule that resolves them —
/// built once per pass over a document snapshot (`squares`, `lines`)
/// and then queried per line:
///
/// Each endpoint lies on its endpoint rectangle's **facing edge** — the
/// pair of edges that face each other. The dominant axis of the
/// center-to-center direction decides the pair: the left/right pair when
/// the centers differ more along x, the top/bottom pair otherwise; a tie
/// goes to the left/right pair. `line.from`'s rectangle gets the first
/// endpoint, `line.to`'s the second.
///
/// When several lines share a rectangle's edge, they are spaced evenly
/// along it instead of stacking in the middle: with `n` lines on the
/// edge, the `i`-th — ordered by the other endpoint's position along
/// the edge (ties by line id) — sits at `i / (n + 1)` of the way from
/// the edge's start, so consecutive lines and both edge ends are
/// `edge length / (n + 1)` apart. A line alone on its edge lands in the
/// middle — the plain facing-edge midpoint.
///
/// The one place the rule is defined, used everywhere a line's
/// endpoints are resolved at render time — the placed lines and the
/// Line tool's preview (`svg::build_svg`) and the Delete tool's
/// line-removal hit test (`ImageView::hit_line`) — so they all agree on
/// where a line touches a rectangle.
///
/// Cost: the build is O(S log S + S·L + L log L) (S = squares, L =
/// lines); each [`LineEndpointLayout::endpoints_of`] query is
/// O(log S + log L) — a pass over all L lines costs O(S·L + L log L)
/// instead of the O(L²·S) of re-scanning all lines for every endpoint.
///
/// Contract: [`LineEndpointLayout::endpoints_of`] expects `line` to be
/// one of the `lines` passed to [`LineEndpointLayout::new`] — the Line
/// tool's preview appends its candidate to a copy of `lines` before
/// building, so it counts itself in the spacing (it shows the slot the
/// line will have once placed). `endpoints_of` returns `None` if either
/// endpoint rectangle is missing from `squares`.
pub(crate) struct LineEndpointLayout<'a> {
    /// `squares` sorted by id — the O(log S) endpoint-square lookup.
    by_id: Vec<&'a Rectangle>,
    /// Parallel to [`by_id`]: for each square, its four edges — index
    /// 0 = left, 1 = right, 2 = bottom, 3 = top — each holding the
    /// (key along the edge, line id) of the lines landing on that edge,
    /// sorted, so a line's slot is its rank in the list.
    edges: Vec<[Vec<(f32, u32)>; 4]>,
}

impl<'a> LineEndpointLayout<'a> {
    /// Build the per-edge occupant lists for `lines` over `squares`:
    /// each line that touches a square lands exactly once, on the edge
    /// that faces its other endpoint; a line whose other endpoint is
    /// missing from `squares` is skipped (its endpoints resolve to
    /// `None`).
    pub(crate) fn new(squares: &'a [Rectangle], lines: &'a [Line]) -> Self {
        let mut by_id: Vec<&Rectangle> = squares.iter().collect();
        by_id.sort_by_key(|a| a.id);
        let mut edges = Vec::with_capacity(by_id.len());
        for a in &by_id {
            let mut list: [Vec<(f32, u32)>; 4] = Default::default();
            for line in lines {
                let other_id = match (line.from, line.to) {
                    (f, t) if f == a.id => t,
                    (f, t) if t == a.id => f,
                    _ => continue,
                };
                let Some(i) = by_id.binary_search_by(|s| s.id.cmp(&other_id)).ok() else {
                    continue;
                };
                let (edge, key) = edge_and_key(a, by_id[i]);
                list[edge].push((key, line.id));
            }
            for edge in list.iter_mut() {
                edge.sort_by(|x, y| x.0.total_cmp(&y.0).then(x.1.cmp(&y.1)));
            }
            edges.push(list);
        }
        Self { by_id, edges }
    }

    /// `line`'s endpoints — one on each endpoint rectangle's facing
    /// edge (the rule above), or `None` if either endpoint rectangle is
    /// missing from the snapshot (checked first, as before).
    pub(crate) fn endpoints_of(&self, line: &Line) -> Option<(egui::Pos2, egui::Pos2)> {
        let from = self.index_of(line.from)?;
        let to = self.index_of(line.to)?;
        Some((
            self.endpoint_on(from, to, line),
            self.endpoint_on(to, from, line),
        ))
    }

    /// `line`'s endpoint on the square at `a_idx`: the point of its
    /// facing edge (the one facing the square at `b_idx`) where the
    /// line's slot lands — O(log L) in the edge's occupant list.
    fn endpoint_on(&self, a_idx: usize, b_idx: usize, line: &Line) -> egui::Pos2 {
        let a = self.by_id[a_idx];
        let (edge, key) = edge_and_key(a, self.by_id[b_idx]);
        let occupants = &self.edges[a_idx][edge];
        let rank = rank_in(occupants, key, line.id);
        let fraction = (rank + 1) as f32 / (occupants.len() + 1) as f32;
        let ra = a.rect();
        match edge {
            0 => egui::pos2(ra.min.x, ra.min.y + fraction * ra.height()),
            1 => egui::pos2(ra.max.x, ra.min.y + fraction * ra.height()),
            2 => egui::pos2(ra.min.x + fraction * ra.width(), ra.min.y),
            3 => egui::pos2(ra.min.x + fraction * ra.width(), ra.max.y),
            _ => unreachable!("edge_and_key returns an edge index 0..=3"),
        }
    }

    /// The index of the square with `id` in the sorted `by_id` —
    /// O(log S); `None` when the square is missing.
    fn index_of(&self, id: u32) -> Option<usize> {
        self.by_id.binary_search_by(|s| s.id.cmp(&id)).ok()
    }
}

/// The edge of `a` that faces `c` (index 0 = left, 1 = right,
/// 2 = bottom, 3 = top), and `c`'s key along that edge — `c.center.y`
/// on a vertical edge, `c.center.x` on a horizontal one: the dominant
/// axis of the center-to-center direction decides the pair (a tie →
/// left/right), and within the pair the sign decides the side.
fn edge_and_key(a: &Rectangle, c: &Rectangle) -> (usize, f32) {
    let dx = c.center.x - a.center.x;
    let dy = c.center.y - a.center.y;
    if dx.abs() >= dy.abs() {
        (if dx >= 0.0 { 1 } else { 0 }, c.center.y)
    } else {
        (if dy >= 0.0 { 3 } else { 2 }, c.center.x)
    }
}

/// `id`'s 0-based rank in a sorted occupant list (the sort order of
/// [`LineEndpointLayout::new`]) — binary search by (key, id).
fn rank_in(occupants: &[(f32, u32)], key: f32, id: u32) -> usize {
    occupants
        .binary_search_by(|(k, l)| k.total_cmp(&key).then(l.cmp(&id)))
        .expect("LineEndpointLayout contract: `line` is one of `lines`")
}

/// A line drawn between two rectangles: its endpoints lie on the
/// **facing edges** of the rectangles with ids `from` and `to` (the pair
/// of edges facing each other, spaced evenly along the edge when several
/// lines share it — see [`LineEndpointLayout`]). The endpoints are
/// resolved at render time from the current rectangle positions — moving
/// or deleting an endpoint rectangle moves or removes the line. The line
/// is drawn inside the SVG (below the rectangles) in its own color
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
///   hover highlight (a 50%-opaque `#808080` cue on top of the item — a
///   rect for a square, a transparent round-capped line following the
///   line itself for a line) (see `update_delete`).
/// - [`Tool::Line`]: a left click on a rectangle starts a line from it;
///   a second click on another rectangle commits the line between the
///   two rectangles' facing edges, a click on the first rectangle (or on
///   empty image space) cancels it (see `update_line`).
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
    /// highlight (a 50%-opaque `#808080` cue on top of the item — a rect
    /// for a square, a transparent round-capped line following the line
    /// itself for a line).
    Delete,
    /// Draw lines between rectangles (add-only — removing a line is the
    /// Delete tool's job): a left click on one rectangle starts the line,
    /// a second click on another rectangle connects the two rectangles'
    /// facing edges (spaced evenly along the edge when several lines
    /// share it — see `LineEndpointLayout`), a click on the first rectangle
    /// or on empty image space cancels.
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
    /// the pointer while the button is held.
    Move { id: u32 },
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
            DragState::Move { id } => RectangleHint {
                id,
                edges: Edges::NONE,
            },
            DragState::Resize { id, edges, .. } => RectangleHint { id, edges },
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

/// On-screen hit tolerance (px) of a placed line: a left press (Delete
/// tool) within this distance of the line's on-screen segment removes
/// the line (see `point_segment_distance` and `update_delete`).
pub(crate) const LINE_HIT_PX: f32 = 3.0_f32;

/// Side of a new square (SVG units): a random draw from this range when
/// a square is placed (`Document::add_square_at`) — new objects start
/// as true squares.
pub(crate) const SQ_SIDE_MIN: f32 = 16.0_f32;

pub(crate) const SQ_SIDE_MAX: f32 = 42.0_f32;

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
/// Used by the Delete tool to map a line's facing-edge endpoints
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
/// the distance to that point). Used by the Delete tool's line-removal
/// hit test (tolerance `LINE_HIT_PX`).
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
pub(crate) fn anchor_and_dir(sq: &Rectangle, grab: egui::Pos2) -> (egui::Pos2, egui::Vec2) {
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
/// outline passes through `grab`: on each active axis (a left/right edge
/// grab → width, a top/bottom edge grab → height, a corner grab → both)
/// the extent from the anchor toward the grab side becomes `|grab −
/// anchor|`, clamped to `[MIN_SIDE, limit]` — `limit` being how far the
/// anchor reaches toward the grab side within the current view (its `min`
/// corner to its `max` corner), floored at `MIN_SIDE` (a side never ends
/// up below the minimum, even when the anchor sits closer to the view edge
/// than `MIN_SIDE`). Inactive axes are untouched, so a square can be
/// stretched into a rectangle (and back). (`Edges::NONE` never resizes;
/// keep the function total.)
pub(crate) fn resize_square(
    sq: &mut Rectangle,
    anchor: egui::Pos2,
    dir: egui::Vec2,
    edges: Edges,
    grab: egui::Pos2,
    view: egui::Rect,
) {
    if edges.resizes_width() {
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
    if edges.resizes_height() {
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

// `pub(crate)` so the other modules' tests (e.g. `svg`) can reuse
// the `sample_rectangle` fixture defined in the test file.
#[cfg(test)]
#[path = "../test/model_tests.rs"]
pub(crate) mod tests;
