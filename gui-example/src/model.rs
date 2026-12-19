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

/// The lattice step of the routing offsets (SVG units): every routable
/// line sits at a perpendicular offset of `k · LINE_OFFSET_STEP`
/// (`k ≠ 0`) from the center line of its rectangle pair — so no line is
/// ever placed *between* the two rectangles' centers (the offset 0 is
/// not a slot), no two lines overlap (the step keeps consecutive slots
/// apart), and the slot search has finitely many deterministic
/// candidates.
pub(crate) const LINE_OFFSET_STEP: f32 = 2.0_f32;

/// Numerical slack of the routing math (SVG units / dimensionless):
/// chord containment and the rule-9 sign comparisons use it so a slot
/// exactly at a chord end or a crossing exactly at an anchor still
/// counts as feasible instead of flipping on f32 noise.
pub(crate) const ROUTE_EPS: f32 = 1e-4_f32;

/// The resolved slot of one line: the two **drawn** endpoints and the
/// routability flag (see [`LineEndpointLayout`]).
#[derive(Clone, Copy, Debug)]
struct LineSlot {
    /// The endpoint drawn on the `line.from` rectangle.
    from: egui::Pos2,
    /// The endpoint drawn on the `line.to` rectangle.
    to: egui::Pos2,
    /// `true` when the line found a feasible offset (see the routing
    /// rules on [`LineEndpointLayout`]); `false` when it is **unroutable**
    /// — [`LineSlot::from`]/[`LineSlot::to`] then carry the two
    /// rectangle centers (the dashed center-line fallback).
    routable: bool,
}

/// The two endpoints of a line and the rule that resolves them —
/// built once per pass over a document snapshot (`squares`, `lines`)
/// and then queried per line:
///
/// For every pair of connected rectangles the layout builds the routing
/// frame: the **center line** connecting the two centers, and at each
/// end the **perpendicular chord** — the line through the rectangle's
/// center perpendicular to the center line, cropped at the rectangle's
/// edges (virtual aids, never drawn). A **routing line** is parallel to
/// the center line and starts and ends on the two chords — so it is
/// fully described by its perpendicular offset `t` (both endpoints are
/// `center + t · perp̂`), taken from the [`LINE_OFFSET_STEP`] lattice.
///
/// The offsets are assigned by a deterministic greedy pass — the lines
/// in id order, each taking the feasible offset that **minimizes the
/// crossings** with the already-placed lines, ties by the smallest
/// `|t|`, then by `t` itself — under these rules:
///
/// - `t ≠ 0`: no line is placed at the center between the two
///   rectangles (the lattice guarantees it),
/// - lines never overlap (distinct lattice slots per pair),
/// - two routing lines never **cross outside the rectangles** — a
///   crossing inside any rectangle's area is fine,
/// - **rule 9 (passing lines):** if a routing line *passes through* a
///   rectangle — neither of its endpoints lies inside it — and crosses
///   one of its chords at parameter `s`, the lines anchored on that
///   chord may not be placed between the crossing and the rectangle's
///   edge: an anchor `t` and a crossing `s` conflict when they share a
///   sign and `|t| > |s|` (the anchor then sits between the crossing
///   and the edge). A line anchored on the chord crosses the other
///   chords right near its own anchor — an artifact of the local
///   anchor geometry, not passing traffic — so such crossings do not
///   count (user-confirmed refinement). Checked in both directions at
///   placement time: an existing crossing forbids the new line's
///   anchor beyond it, and a new line's crossing may not land beyond
///   an existing anchor of the chord it crosses.
///
/// A line with **no feasible offset is unroutable**: it keeps existing
/// (and saving) but is drawn as a dashed line between the two
/// rectangle **centers** — the fallback the render and the hit test
/// (`ImageView::hit_line`) read from [`LineEndpointLayout::endpoints_of`].
/// Unroutable lines take no part in the routing: they place no anchor
/// and cross no chord.
///
/// The one place the rule is defined, used everywhere a line's
/// endpoints are resolved at render time — the placed lines and the
/// Line tool's preview (`svg::build_svg`) and the Delete tool's
/// line-removal hit test (`ImageView::hit_line`) — so they all agree on
/// where a line touches a rectangle.
///
/// Contract: [`LineEndpointLayout::endpoints_of`] expects `line` to be
/// one of the `lines` passed to [`LineEndpointLayout::new`] — the Line
/// tool's preview appends its candidate to a copy of `lines` before
/// building, so it counts itself in the slot search (it shows the slot
/// the line will have once placed). `endpoints_of` returns `None` if
/// either endpoint rectangle is missing from `squares`.
pub(crate) struct LineEndpointLayout {
    /// The resolved slot of every line whose both endpoint rectangles
    /// exist, keyed by line id — the O(1) query answer.
    slots: std::collections::HashMap<u32, LineSlot>,
}

impl LineEndpointLayout {
    /// Resolve the slot of every line (the greedy routing pass — see
    /// the type docs): a line whose endpoint rectangle is missing from
    /// `squares` gets no slot (`endpoints_of` returns `None` for it).
    pub(crate) fn new(squares: &[Rectangle], lines: &[Line]) -> Self {
        let mut by_id: Vec<&Rectangle> = squares.iter().collect();
        by_id.sort_by_key(|a| a.id);
        let index_of = |id: u32| by_id.binary_search_by(|s| s.id.cmp(&id)).ok();
        // The pair frames, built on demand (a pair = the unordered
        // endpoint-id tuple, sorted so `from`/`to` order does not
        // matter): `None` when the pair's centers coincide (no center
        // line → nothing to route against — every line of the pair is
        // unroutable).
        let mut frames: std::collections::HashMap<(u32, u32), Option<PairFrame>> =
            std::collections::HashMap::new();
        // Per pair: the offsets already taken by its placed (routable)
        // lines — the no-overlap rule and the rule-9 anchor side.
        let mut used: std::collections::HashMap<(u32, u32), Vec<f32>> =
            std::collections::HashMap::new();
        // The placed (routable) lines in placement order — the crossing
        // and rule-9 constraints every candidate is checked against.
        let mut placed: Vec<PlacedLine> = Vec::new();
        let mut order: Vec<&Line> = lines.iter().collect();
        // Deterministic placement order: the line ids (the preview's
        // `u32::MAX` candidate lands last — it counts every placed
        // line, so it shows the slot the line will really get).
        order.sort_by_key(|l| l.id);
        let mut slots = std::collections::HashMap::new();
        for line in order {
            let (Some(ia), Some(ib)) = (index_of(line.from), index_of(line.to)) else {
                continue;
            };
            let (a, b) = (*by_id[ia], *by_id[ib]);
            let pair = pair_key(a.id, b.id);
            let frame = *frames.entry(pair).or_insert_with(|| PairFrame::new(a, b));
            let Some(frame) = frame else {
                // Coinciding centers: unroutable — the center line
                // (the fallback) has zero length.
                slots.insert(line.id, LineSlot { from: a.center, to: b.center, routable: false });
                continue;
            };
            let limit = frame.half_a.min(frame.half_b);
            // The candidate offsets, in the deterministic search
            // order: |t| ascending, then t ascending (the negative
            // side wins a tie).
            let mut candidates: Vec<f32> = Vec::new();
            let mut k = 1;
            while (k as f32 * LINE_OFFSET_STEP) <= limit + ROUTE_EPS {
                let t = k as f32 * LINE_OFFSET_STEP;
                candidates.push(-t);
                candidates.push(t);
                k += 1;
            }
            candidates.sort_by(|x, y| x.abs().total_cmp(&y.abs()).then(x.total_cmp(y)));
            // The offsets this pair's placed lines already took (a
            // copy — the `used` map is borrowed immutably by the
            // candidate checks below).
            let taken: Vec<f32> = used.get(&pair).cloned().unwrap_or_default();
            // Score every feasible candidate; keep the best (the first
            // in the search order — the candidates are already sorted,
            // so the fewest crossings wins, then the smallest |t|).
            let mut best: Option<(f32, usize)> = None;
            for &t in &candidates {
                if taken.iter().any(|u| (u - t).abs() < ROUTE_EPS) {
                    continue; // a line of the same pair already sits here
                }
                let p1 = egui::pos2(a.center.x + t * frame.perp.x, a.center.y + t * frame.perp.y);
                let p2 = egui::pos2(b.center.x + t * frame.perp.x, b.center.y + t * frame.perp.y);
                if let Some(cost) =
                    slot_cost(t, p1, p2, &frame, &a, &b, pair, &placed, &used, squares, &frames)
                    && best.is_none_or(|(_, c)| cost < c)
                {
                    best = Some((t, cost));
                }
            }
            match best {
                Some((t, _)) => {
                    let p1 =
                        egui::pos2(a.center.x + t * frame.perp.x, a.center.y + t * frame.perp.y);
                    let p2 =
                        egui::pos2(b.center.x + t * frame.perp.x, b.center.y + t * frame.perp.y);
                    used.entry(pair).or_default().push(t);
                    placed.push(PlacedLine { pair, p1, p2 });
                    slots.insert(line.id, LineSlot { from: p1, to: p2, routable: true });
                }
                // Unroutable: the dashed center-line fallback — no
                // anchor, no segment for the other lines to avoid.
                None => {
                    slots.insert(line.id, LineSlot { from: a.center, to: b.center, routable: false });
                }
            }
        }
        Self { slots }
    }

    /// `line`'s **drawn** endpoints — the routed slot (both endpoints on
    /// the pair's perpendicular chords), or the two rectangle centers
    /// when the line is unroutable — or `None` if either endpoint
    /// rectangle is missing from the snapshot.
    pub(crate) fn endpoints_of(&self, line: &Line) -> Option<(egui::Pos2, egui::Pos2)> {
        let slot = self.slots.get(&line.id)?;
        Some((slot.from, slot.to))
    }

    /// Whether `line` got a feasible offset — `false` when it is
    /// unroutable (drawn as the dashed center line) or when an endpoint
    /// rectangle is missing (no slot at all).
    pub(crate) fn routable_of(&self, line: &Line) -> bool {
        self.slots.get(&line.id).is_some_and(|s| s.routable)
    }
}

/// The pair key of two rectangle ids — the unordered tuple, sorted, so
/// a line's `from`/`to` order does not matter.
fn pair_key(a: u32, b: u32) -> (u32, u32) {
    (a.min(b), a.max(b))
}

/// The routing frame of one rectangle pair: the center line's unit
/// direction, its unit perpendicular (the chord direction and the
/// offset axis), and the two rectangles' **chord half-lengths** — how
/// far the perpendicular line through each center reaches before it is
/// cropped at the rectangle's edge. `None` when the centers coincide
/// (no center line — the pair cannot be routed).
#[derive(Clone, Copy)]
struct PairFrame {
    /// Unit direction from the lower-id center to the higher-id one.
    dir: egui::Vec2,
    /// Unit perpendicular of `dir` (`(-dir.y, dir.x)`) — the chords'
    /// direction and the routing lines' offset axis.
    perp: egui::Vec2,
    /// The lower id of the pair — its rectangle carries [`PairFrame::half_a`].
    id_lo: u32,
    /// The higher id of the pair — its rectangle carries [`PairFrame::half_b`].
    id_hi: u32,
    /// Chord half-length inside the lower-id rectangle.
    half_a: f32,
    /// Chord half-length inside the higher-id rectangle.
    half_b: f32,
}

impl PairFrame {
    /// The frame of the pair (`a`, `b`) — or `None` when their centers
    /// coincide (see the struct docs).
    fn new(a: Rectangle, b: Rectangle) -> Option<Self> {
        let (a, b) = if a.id <= b.id { (a, b) } else { (b, a) };
        let d = egui::vec2(b.center.x - a.center.x, b.center.y - a.center.y);
        let len = d.length();
        if len < ROUTE_EPS {
            return None;
        }
        let dir = d / len;
        let perp = egui::vec2(-dir.y, dir.x);
        Some(Self {
            dir,
            perp,
            id_lo: a.id,
            id_hi: b.id,
            half_a: chord_half(&a, perp),
            half_b: chord_half(&b, perp),
        })
    }

    /// The chord half-length inside the rectangle with id `id` (one of
    /// the pair's two — see [`PairFrame::id_lo`] / [`PairFrame::id_hi`]).
    fn half_of(&self, id: u32) -> f32 {
        if id == self.id_lo {
            self.half_a
        } else {
            self.half_b
        }
    }
}

/// How far a line through `sq`'s center in the unit direction `u`
/// reaches before it leaves the rectangle — the perpendicular chord's
/// half-length (the crop at the rectangle's edge).
fn chord_half(sq: &Rectangle, u: egui::Vec2) -> f32 {
    let tx = if u.x.abs() > ROUTE_EPS {
        (sq.size.x / 2.0_f32) / u.x.abs()
    } else {
        f32::INFINITY
    };
    let ty = if u.y.abs() > ROUTE_EPS {
        (sq.size.y / 2.0_f32) / u.y.abs()
    } else {
        f32::INFINITY
    };
    tx.min(ty)
}

/// A placed (routable) line — the segment every later candidate is
/// checked against (the no-crossing rule and the rule-9 crossings).
struct PlacedLine {
    /// The pair key of the line's endpoint rectangles.
    pair: (u32, u32),
    /// The drawn segment's endpoints.
    p1: egui::Pos2,
    p2: egui::Pos2,
}

/// The cost of placing a line of the pair `pair` at the offset `t`
/// (its drawn segment `p1`–`p2`): the number of crossings with the
/// already-placed lines — the "minimize crossings" objective — or
/// `None` when the slot is **infeasible** (off the chords, crossing a
/// placed line outside the rectangles, or breaking rule 9 in either
/// direction). See [`LineEndpointLayout`] for the rules.
#[allow(clippy::too_many_arguments)]
fn slot_cost(
    t: f32,
    p1: egui::Pos2,
    p2: egui::Pos2,
    frame: &PairFrame,
    a: &Rectangle,
    b: &Rectangle,
    pair: (u32, u32),
    placed: &[PlacedLine],
    used: &std::collections::HashMap<(u32, u32), Vec<f32>>,
    squares: &[Rectangle],
    frames: &std::collections::HashMap<(u32, u32), Option<PairFrame>>,
) -> Option<usize> {
    // Rule 9 on the line's own chords: a placed line of another pair
    // crossing chord `a` (or `b`) beyond the anchor puts the anchor
    // between the crossing and the rectangle's edge.
    for rect in [a, b] {
        let half = frame.half_of(rect.id);
        for pl in placed {
            if pl.pair == pair {
                continue; // same pair: parallel — it anchors on the chord, it does not cross it
            }
            // The crossing only counts when the line truly *passes* the
            // rectangle: a line that starts or ends inside it (anchored
            // on one of its chords) crosses the other chords right near
            // its own anchor — an artifact of the local anchor geometry,
            // not passing traffic (user-confirmed refinement).
            if point_in_rect(pl.p1, rect.rect()) || point_in_rect(pl.p2, rect.rect()) {
                continue;
            }
            if let Some(s) = chord_crossing(rect, frame.perp, frame.dir, pl.p1, pl.p2, half)
                && rule9_conflict(t, s)
            {
                return None;
            }
        }
    }
    // The no-crossing rule + the crossing count, in one pass over the
    // placed lines.
    let mut cost = 0usize;
    for pl in placed {
        if pl.pair == pair {
            continue; // parallel — cannot cross
        }
        if let Some(x) = segments_intersect(p1, p2, pl.p1, pl.p2) {
            cost += 1;
            // A crossing is only forbidden outside the rectangles —
            // inside any rectangle's area it is fine.
            if !squares.iter().any(|sq| point_in_rect(x, sq.rect())) {
                return None;
            }
        }
    }
    // Rule 9 the other way round: the new line's own segment crossing
    // another chord beyond one of its anchors would put that anchor
    // between the crossing and the rectangle's edge.
    let bounds = egui::Rect::from_two_pos(p1, p2);
    for (key, frame) in frames {
        let Some(frame) = frame.as_ref() else { continue };
        if *key == pair {
            continue; // covered above (the line's own chords)
        }
        // The chord of this pair inside each of its two rectangles —
        // a segment that does not reach the rectangle cannot cross it.
        for &id in &[frame.id_lo, frame.id_hi] {
            let Some(rect) = squares.iter().find(|s| s.id == id) else {
                continue;
            };
            if !bounds.intersects(rect.rect()) {
                continue;
            }
            // The same refinement, mirrored: the candidate crossing a
            // chord of a rectangle it is itself anchored in (an endpoint
            // inside it) starts on one chord and crosses another — it
            // does not *pass* the rectangle, so the crossing does not
            // count.
            if point_in_rect(p1, rect.rect()) || point_in_rect(p2, rect.rect()) {
                continue;
            }
            let half = frame.half_of(id);
            if let Some(s) = chord_crossing(rect, frame.perp, frame.dir, p1, p2, half) {
                // The anchors already taken on that chord: the placed
                // lines of its pair — a conflict when the new crossing
                // lands beyond one of them.
                let anchors = used.get(key).map(Vec::as_slice).unwrap_or_default();
                if anchors.iter().any(|anchor_t| rule9_conflict(*anchor_t, s)) {
                    return None;
                }
            }
        }
    }
    Some(cost)
}

/// Rule 9's conflict test: a crossing at chord parameter `s` forbids
/// anchors between it and the rectangle's edge — an anchor `t`
/// conflicts when it shares the crossing's sign and sits **farther
/// from the center** than the crossing (`|t| > |s|`). A crossing at
/// the center (`s ≈ 0`) conflicts with every anchor (the whole chord
/// minus the center lies between it and an edge).
fn rule9_conflict(t: f32, s: f32) -> bool {
    if s.abs() <= ROUTE_EPS {
        return t.abs() > ROUTE_EPS;
    }
    t * s > 0.0 && t.abs() > s.abs() + ROUTE_EPS
}

/// The chord parameter `s` where the segment `q1`–`q2` crosses the
/// perpendicular chord of `sq` — the line through `sq.center` in the
/// direction `perp` (normal `dir`) — or `None` when the segment does
/// not cross it, or the crossing falls off the chord (beyond `half`
/// from the center — the crop at the rectangle's edge).
fn chord_crossing(
    sq: &Rectangle,
    perp: egui::Vec2,
    dir: egui::Vec2,
    q1: egui::Pos2,
    q2: egui::Pos2,
    half: f32,
) -> Option<f32> {
    // Signed distance of the segment's endpoints from the chord's
    // line: the crossing is where it changes sign (or touches zero).
    let d1 = (q1 - sq.center).dot(dir);
    let d2 = (q2 - sq.center).dot(dir);
    let u = if (d2 - d1).abs() <= ROUTE_EPS {
        // Parallel to the chord's line: only a touching crossing on
        // the line itself counts.
        if d1.abs() > ROUTE_EPS {
            return None;
        }
        0.5_f32
    } else {
        let u = (-d1 / (d2 - d1)).clamp(0.0_f32, 1.0_f32);
        // The crossing must fall *on* the segment (the clamp alone
        // would also accept a crossing of its extension):
        if u <= 0.0 || u >= 1.0 {
            // A touch exactly at an endpoint still counts:
            if !(d1.abs() <= ROUTE_EPS || d2.abs() <= ROUTE_EPS) {
                return None;
            }
        }
        u
    };
    let point = egui::pos2(q1.x + u * (q2.x - q1.x), q1.y + u * (q2.y - q1.y));
    let s = (point - sq.center).dot(perp);
    (s.abs() <= half + ROUTE_EPS).then_some(s)
}

/// Where the segments `p1`–`p2` and `q1`–`q2` cross, or `None` when
/// they do not (parallel or disjoint; a crossing exactly at a shared
/// endpoint counts, within [`ROUTE_EPS`]).
fn segments_intersect(
    p1: egui::Pos2,
    p2: egui::Pos2,
    q1: egui::Pos2,
    q2: egui::Pos2,
) -> Option<egui::Pos2> {
    let r = egui::vec2(p2.x - p1.x, p2.y - p1.y);
    let s = egui::vec2(q2.x - q1.x, q2.y - q1.y);
    let denom = r.x * s.y - r.y * s.x;
    if denom.abs() <= ROUTE_EPS {
        return None; // parallel (or degenerate) — no single crossing
    }
    let qp = egui::vec2(q1.x - p1.x, q1.y - p1.y);
    let u = (qp.x * s.y - qp.y * s.x) / denom;
    let v = (qp.x * r.y - qp.y * r.x) / denom;
    let slack = 1e-3_f32;
    if !(0.0_f32 - slack <= u && u <= 1.0 + slack && 0.0 - slack <= v && v <= 1.0 + slack) {
        return None;
    }
    Some(egui::pos2(p1.x + u * r.x, p1.y + u * r.y))
}

/// Whether the point `p` lies inside (or on) the rectangle `r` —
/// inclusive on both edges, so a crossing exactly on a rectangle's
/// boundary counts as "inside" (the crossing-allowed area).
fn point_in_rect(p: egui::Pos2, r: egui::Rect) -> bool {
    p.x >= r.min.x - ROUTE_EPS
        && p.x <= r.max.x + ROUTE_EPS
        && p.y >= r.min.y - ROUTE_EPS
        && p.y <= r.max.y + ROUTE_EPS
}

/// A line drawn between two rectangles: its endpoints are resolved at
/// render time by [`LineEndpointLayout`] — a segment **parallel to the
/// center line** connecting the two rectangles, anchored on the
/// perpendicular chords inside both rectangles at a lattice offset
/// from the center line (never on it), or — when no crossing-free
/// offset exists — the dashed center-line fallback between the two
/// rectangle centers (unroutable). Moving or deleting an endpoint
/// rectangle moves or removes the line. The line is drawn inside the
/// SVG (below the rectangles) in its own color ([`color`]), is never
/// an egui widget, and is saved with the document (the `<metadata>`
/// JSON carries the two endpoint ids and the color, see
/// `file_io::svg_metadata` — the offsets are derived, never stored).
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
///   two rectangles (routed parallel to their center line — see
///   `LineEndpointLayout`), a click on the first rectangle (or on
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
    /// highlight (a 50%-opaque `#808080` rect on top of the item,
    /// expanded 5 px, with 5-px rounded corners).
    Delete,
    /// Draw lines between rectangles (add-only — removing a line is the
    /// Delete tool's job): a left click on one rectangle starts the line,
    /// a second click on another rectangle connects the two rectangles
    /// (routed parallel to their center line — see `LineEndpointLayout`),
    /// a click on the first rectangle or on empty image space cancels.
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
/// Used by the Delete tool to map a line's resolved endpoints (see
/// [`LineEndpointLayout`]) into screen space for its line-removal hit
/// test (`point_segment_distance` with the `LINE_HIT_PX` tolerance).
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
