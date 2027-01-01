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

/// A square drawn as a `<rect>` inside the dynamically generated SVG
/// image — **not** an egui widget and not drawn with the egui painter:
/// it only exists in the SVG string (see `build_screen_svg`), and its
/// pixels come from that string being rasterized (resvg) into the
/// shared texture. The app only hit-tests the square's screen rect
/// (no egui claim): a left press on the center moves it, one near an
/// edge resizes that edge (a corner, both of its edges — see
/// [`hit_edges`]).
///
/// New squares are added as true squares (equal width and height); an
/// edge/corner drag can then stretch them into a rectangle — `size`
/// carries independent width and height. `PartialEq` is derived so the
/// Add tool's placement preview (the ghost `Rectangle`, id `0`) can be
/// change-detected against the stored one — the same idiom as
/// `RectangleHint`.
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

/// A line drawn between two rectangles: its endpoints lie on the edges
/// of the rectangles with ids `from` and `to`, resolved at render time
/// by the [`crate::routing`] module — a deterministic orthogonal route
/// (perpendicular exits, 90° bends, 5-unit clearances to rectangle
/// edges and between lines that do **not** belong to the same bundle —
/// same-bundle mates keep rule 15's bundle spacing; several lines
/// sharing an edge leave through evenly spaced slots). Moving or
/// deleting an endpoint rectangle moves or removes the line (the route
/// is derived from the geometry, never stored). The line is drawn
/// inside the SVG (below the rectangles) in
/// its own color ([`Self::color`]), is never an egui widget, and is
/// saved with
/// the document (the `<metadata>` JSON carries the two endpoint ids and
/// the color, see `file_io::svg_metadata`).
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

/// What a [`HoverInfo`] points at: a rectangle or a placed line — the
/// kind decides the readout label's prefix (`rect=` / `line=`).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum HoverKind {
    /// A rectangle (the id as in [`Rectangle::id`]).
    Rect,
    /// A placed line (the id as in [`Line::id`]).
    Line,
}

/// The element a [`HoverInfo`] points at: its kind and its id (the id
/// as in [`Rectangle::id`] / [`Line::id`]).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct HoverElement {
    /// The element's kind.
    pub(crate) kind: HoverKind,
    /// The element's id.
    pub(crate) id: u32,
}

/// The hover readout: the cursor's position in **SVG units** and the
/// element under it (the frontmost square, else the line within
/// [`LINE_HIT_PX`] of it — the same precedence the tools' hover hints
/// use; `None` over empty image space — the readout then shows the bare
/// coordinates). Recomputed every frame by the `image_view` module
/// (whatever the active tool), drawn by the shell as plain text right
/// of the Delete button (`buttons::hover_label`, the strip
/// `button_rows` reserves for it) — never part of the SVG, never
/// saved.
#[derive(Clone, Copy, PartialEq, Debug)]
pub(crate) struct HoverInfo {
    /// The element under the cursor (`None` over empty image space —
    /// the readout label then shows only the coordinates).
    pub(crate) element: Option<HoverElement>,
    /// The cursor's SVG-units position.
    pub(crate) pos: egui::Pos2,
}

/// The current group selection: the ids of the selected rectangles and
/// lines — the target of the group actions (move, delete, recolor,
/// copy) of the Select, Delete and Color tools. Built from a
/// rubber-band marquee by [`select_in_rect`] (everything lying fully
/// inside it) — or by a center press on an unselected square (the
/// Select tool's grab replaces the selection with that square) —
/// carried across tool switches, and replaced by the paste
/// result of `Document::paste`. Empty until the first selection (a
/// click on empty image space without a drag clears it).
#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub(crate) struct Selection {
    /// The ids of the selected rectangles.
    pub rects: Vec<u32>,
    /// The ids of the selected lines.
    pub lines: Vec<u32>,
}

impl Selection {
    /// `true` when nothing is selected (no rectangle and no line).
    pub(crate) fn is_empty(&self) -> bool {
        self.rects.is_empty() && self.lines.is_empty()
    }

    /// `true` when the rectangle `id` is selected.
    pub(crate) fn has_rect(&self, id: u32) -> bool {
        self.rects.contains(&id)
    }

    /// `true` when the line `id` is selected.
    pub(crate) fn has_line(&self, id: u32) -> bool {
        self.lines.contains(&id)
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
///   two rectangles (the `routing` module's deterministic orthogonal
///   route), a click on the first rectangle (or on
///   empty image space) cancels it (see `update_line`).
///
/// The tool only changes what the left button does over the image — the
/// buttons, the right-drag pan, the wheel zoom and the window move/resize
/// behave the same in every tool.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Tool {
    /// Select & manipulate squares: move (center drag) or resize
    /// (outline-band drag).
    Select,
    /// Place new squares at the cursor, in the **Color** tool's
    /// selected color.
    Add,
    /// Remove the hovered square or a placed line in empty image space
    /// (see `ImageView::update_delete`).
    Delete,
    /// Connect two rectangles with a routed line (see
    /// `ImageView::update_line`).
    Line,
    /// Recolor the hovered rectangle — or a placed line in empty image
    /// space — to the selected color (see `ImageView::update_color`).
    Color,
}

/// The in-flight left-drag interaction with a square (Select tool), held
/// for as long as the button is held (grab-and-hold, driven from raw
/// primary-pointer state in `update_square_drag`):
///
/// Not `Copy` — [`DragState::Move`] carries the ids of the squares the
/// grab moves as a `Vec` (the group; a single-square move is
/// `vec![id]`).
#[derive(Clone, PartialEq, Debug)]
pub(crate) enum DragState {
    /// The squares (`ids`) are being moved — the **grabbed square is
    /// `ids[0]`** (the one grabbed at its center; the hint highlights
    /// it), the further ids ride along as a group (a center press on a
    /// square **in the selection** grabs the whole selected group; a
    /// single-square move is `vec![id]`). Never empty (the grab always
    /// starts from one square). The squares follow the pointer while
    /// the button is held — a group moves rigid (its bounding box is
    /// what the view clamp reads, see `ImageView`'s `move_group`).
    Move { ids: Vec<u32> },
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
    /// highlights the center (no edges) of the **grabbed square** —
    /// `ids[0]`, the first moved id — a resize the grabbed edges.
    pub(crate) fn hint(self) -> RectangleHint {
        match self {
            DragState::Move { ids } => RectangleHint {
                id: ids[0],
                edges: Edges::NONE,
            },
            DragState::Resize { id, edges, .. } => RectangleHint { id, edges },
        }
    }
}

/// The in-flight marquee (rubber band) drag of the three marquee tools
/// (Select, Delete, Color): a left press on **empty image space** starts
/// it, the band from `start` to `current` follows the pointer while the
/// button is held (even outside the image, like the square drag), and
/// the release builds the group selection ([`select_in_rect`] over the
/// band's SVG rect) — or, for a press-release pair that stayed within
/// [`MARQUEE_CLICK_THRESHOLD_PX`] on both axes (a plain click on empty
/// space, [`is_marquee_click`]), clears it.
///
/// Both points are in **screen** coordinates (px): the band is converted
/// to SVG units per frame (`screen_to_svg`), so a view change mid-drag
/// (a zoom, a pan) keeps the band under the pointer instead of sticking
/// to a stale SVG rect. Cleared on release, on a tool switch to a
/// non-marquee tool (the selection persists), and on `apply_load` — see
/// `ImageView::update_marquee`.
#[derive(Clone, Copy, PartialEq, Debug)]
pub(crate) struct MarqueeDrag {
    /// The press point (screen px) — one corner of the band.
    pub(crate) start: egui::Pos2,
    /// The current pointer point (screen px) — the other corner.
    pub(crate) current: egui::Pos2,
}

/// The plain-click threshold of the marquee, in **screen pixels**: a
/// press that releases within this distance of the press point on
/// **both** axes ([`is_marquee_click`]) is a plain click on empty space
/// — it clears the selection instead of selecting whatever a tiny band
/// happens to cover. 4 px: a deliberate drag always exceeds it, while a
/// trembling click never does.
pub(crate) const MARQUEE_CLICK_THRESHOLD_PX: f32 = 4.0_f32;

/// Is the press→release pair of a marquee drag a **plain click** on
/// empty space — did the pointer stay within
/// [`MARQUEE_CLICK_THRESHOLD_PX`] of the press point on **both** axes?
/// A plain click clears the selection; anything beyond it is a marquee
/// selection ([`select_in_rect`]). Pure, so the decision is unit-tested.
pub(crate) fn is_marquee_click(start: egui::Pos2, end: egui::Pos2) -> bool {
    (end.x - start.x).abs() <= MARQUEE_CLICK_THRESHOLD_PX
        && (end.y - start.y).abs() <= MARQUEE_CLICK_THRESHOLD_PX
}

/// Does a left press at `pos` land on **empty image space** — the start
/// condition of the marquee ([`MarqueeDrag`])? Empty means: inside
/// `img_rect`, not over the Color tool's open dropdown (`menu` — a
/// press there belongs to a swatch), and hitting neither a square
/// (`square_hit`, the shared `frontmost_hit` test) nor a placed line
/// (`line_hit`, the shared `hit_line` test — `false` for the Select
/// tool, which does not act on lines). It is the exact complement of
/// the Delete/Color press actions (which fire only on a square or a
/// line hit), so a press starts either the tool action or the marquee,
/// never both. Pure, so the rule is unit-tested.
pub(crate) fn marquee_press_is_empty(
    pos: egui::Pos2,
    img_rect: egui::Rect,
    menu: Option<egui::Rect>,
    square_hit: bool,
    line_hit: bool,
) -> bool {
    img_rect.contains(pos)
        && !menu.is_some_and(|r| r.contains(pos))
        && !square_hit
        && !line_hit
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
/// Used by the Delete tool to map a line's routed points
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

/// The selection a rubber-band marquee rectangle yields: every square
/// and line lying **fully** inside `marquee` (SVG units) — the
/// multi-rectangle group selection of the Select, Delete and Color
/// tools (a left press on empty image space starts the marquee, the
/// release builds the selection; a click without a drag yields the
/// empty selection, clearing it).
///
/// The rules:
///
/// - a rectangle is selected when its full SVG rect ([`Rectangle::rect`])
///   lies fully inside the marquee — **inclusive**: a rect exactly flush
///   with a marquee edge is selected;
/// - a line is selected when **all** of its points lie fully inside the
///   marquee — `line_points` supplies them by line id (the routed
///   polyline, or — for an unroutable line — the fallback center-to-center
///   segment); a line whose points are unavailable (`None`) is skipped;
/// - the marquee is normalized inside (any min/max order — a drag may
///   run in any direction).
///
/// Pure over its inputs (the caller supplies the line geometry), so the
/// selection is unit-tested without any interaction state.
pub(crate) fn select_in_rect(
    marquee: egui::Rect,
    squares: &[Rectangle],
    lines: &[Line],
    line_points: impl Fn(u32) -> Option<Vec<egui::Pos2>>,
) -> Selection {
    // Normalize the marquee (a drag may run in any direction): per axis,
    // the smaller coordinate is the min.
    let min = egui::pos2(
        marquee.min.x.min(marquee.max.x),
        marquee.min.y.min(marquee.max.y),
    );
    let max = egui::pos2(
        marquee.min.x.max(marquee.max.x),
        marquee.min.y.max(marquee.max.y),
    );
    let rect_inside = |r: egui::Rect| {
        r.min.x >= min.x && r.max.x <= max.x && r.min.y >= min.y && r.max.y <= max.y
    };
    let point_inside = |p: &egui::Pos2| p.x >= min.x && p.x <= max.x && p.y >= min.y && p.y <= max.y;
    Selection {
        rects: squares
            .iter()
            .filter(|sq| rect_inside(sq.rect()))
            .map(|sq| sq.id)
            .collect(),
        lines: lines
            .iter()
            .filter(|line| {
                line_points(line.id)
                    .is_some_and(|points| points.iter().all(point_inside))
            })
            .map(|line| line.id)
            .collect(),
    }
}

// `pub(crate)` so the other modules' tests (e.g. `svg`) can reuse
// the `sample_rectangle` fixture defined in the test file.
#[cfg(test)]
#[path = "../test/model_tests.rs"]
pub(crate) mod tests;
