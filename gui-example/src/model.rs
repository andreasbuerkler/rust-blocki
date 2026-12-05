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
/// The line always connects at a **90° angle** to each of its endpoint
/// rectangles — the segment touching a rectangle is perpendicular to the
/// edge it meets. `line.from`'s rectangle gets the first endpoint,
/// `line.to`'s the second:
///
/// - When the centers share a row (or column) the line is the straight
///   segment between the facing left/right (top/bottom) edges —
///   perpendicular to both.
/// - Otherwise the line bends 90° exactly once: the `from` rectangle
///   keeps the edge facing the `to` rectangle along the **dominant
///   axis** of the center-to-center direction (left/right when the
///   centers differ more along x, top/bottom otherwise; a tie goes to
///   x), and the `to` rectangle gets the edge facing the `from`
///   rectangle along the **other** axis — so the segment at each end
///   is perpendicular to its rectangle's edge.
/// - …unless that single bend's corner would land on or inside one of
///   the two rectangles — a nearly-aligned pair: then both endpoints
///   sit on the **facing** (dominant-axis) edges and the line bends
///   90° twice, the two corners on the midpoint between the facing
///   edges ([`LineMode::Bend2`] — the trigger is in [`line_mode`]).
///
/// When several lines share a rectangle's edge, they are spaced evenly
/// along it instead of stacking in the middle: with `n` lines on the
/// edge, the `i`-th — ordered by the other endpoint's position along
/// the edge (ties by line id) — sits at `i / (n + 1)` of the way from
/// the edge's start, so consecutive lines and both edge ends are
/// `edge length / (n + 1)` apart. A line alone on its edge lands in the
/// middle — the edge's midpoint. Two lines on the same edge that would
/// cross each other (one line's segment passing through the other's)
/// swap their slots instead — the swap removes the crossing while
/// keeping the even spacing (the pass is
/// [`LineEndpointLayout::swap_crossing_pairs`] — it chooses the slot
/// swaps over all two-line edges together, so two lines that share
/// both endpoint edges come out crossing-free too).
///
/// The endpoints alone do not make the line — the line runs only
/// horizontally or vertically: the straight segment between them when
/// the centers share a row (or column), otherwise the 90° bend(s)
/// above ([`line_bends`] — one corner at `(to.x, from.y)` or
/// `(from.x, to.y)` in the single-bend case, the two midpoint
/// corners in the two-bend fallback).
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
    /// 0 = left, 1 = right, 2 = top, 3 = bottom — each holding the
    /// (key along the edge, line id) of the lines landing on that edge,
    /// sorted, so a line's slot is its rank in the list.
    edges: Vec<[Vec<(f32, u32)>; 4]>,
    /// Parallel to [`edges`]: the two-slot edges whose slots the
    /// crossing-swap pass of [`new`] flipped — on such an edge a line's
    /// rank `r` in the (still sorted) list occupies slot `n − 1 − r`
    /// (for `n = 2` exactly the slot swap) — the occupant list itself is
    /// never re-ordered, so [`rank_in`]'s binary search stays valid.
    swapped: Vec<[bool; 4]>,
    /// The two-bend lines' staggered bend coordinates — (line id,
    /// coordinate on the line's dominant axis), sorted by id — set by
    /// the bend-stagger pass of [`new`] ([`assign_bends`]) so two-bend
    /// lines sharing a channel (the same pair of endpoint rectangles,
    /// hence the same two facing edges) do not overlap; a two-bend line
    /// absent here bends at the midpoint between its facing edges (the
    /// default: alone on its channel).
    bend: Vec<(u32, f32)>,
}

impl<'a> LineEndpointLayout<'a> {
    /// Build the per-edge occupant lists for `lines` over `squares`:
    /// each line that touches a square lands exactly once, on the edge
    /// the rule above assigns to it for its role in the line (`from`
    /// or `to`); a line whose other endpoint is missing from `squares`
    /// is skipped (its endpoints resolve to `None`). The final two
    /// passes fix the placement: the crossing swap
    /// ([`swap_crossing_pairs`]) chooses the slots on the two-line
    /// edges so the lines cross as little as the slot swaps allow (a
    /// swap removes a crossing while keeping the even spacing), and
    /// the bend stagger ([`assign_bends`]) places the shared-channel
    /// two-bend lines' bends as far apart as the slots allow (removing
    /// the overlap and the near-miss the midpoint rule would leave).
    pub(crate) fn new(squares: &'a [Rectangle], lines: &'a [Line]) -> Self {
        let mut by_id: Vec<&Rectangle> = squares.iter().collect();
        by_id.sort_by_key(|a| a.id);
        let mut edges = Vec::with_capacity(by_id.len());
        for a in &by_id {
            let mut list: [Vec<(f32, u32)>; 4] = Default::default();
            for line in lines {
                let (is_from, other_id) = match (line.from, line.to) {
                    (f, t) if f == a.id => (true, t),
                    (f, t) if t == a.id => (false, f),
                    _ => continue,
                };
                let Some(i) = by_id.binary_search_by(|s| s.id.cmp(&other_id)).ok() else {
                    continue;
                };
                let (edge, key) = if is_from {
                    from_edge_and_key(a, by_id[i])
                } else {
                    to_edge_and_key(a, by_id[i])
                };
                list[edge].push((key, line.id));
            }
            for edge in list.iter_mut() {
                edge.sort_by(|x, y| x.0.total_cmp(&y.0).then(x.1.cmp(&y.1)));
            }
            edges.push(list);
        }
        let swapped = vec![[false; 4]; by_id.len()];
        let mut layout = Self {
            by_id,
            edges,
            swapped,
            bend: Vec::new(),
        };
        layout.swap_crossing_pairs(lines);
        layout.assign_bends(lines);
        layout
    }

    /// `line`'s endpoints — one on each endpoint rectangle, connecting
    /// at a 90° angle (the rule above), or `None` if either endpoint
    /// rectangle is missing from the snapshot (checked first, as before).
    pub(crate) fn endpoints_of(&self, line: &Line) -> Option<(egui::Pos2, egui::Pos2)> {
        let from = self.index_of(line.from)?;
        let to = self.index_of(line.to)?;
        Some((
            self.endpoint_on(from, to, true, line),
            self.endpoint_on(to, from, false, line),
        ))
    }

    /// `line`'s shape — the two 90°-connected endpoints (as
    /// [`endpoints_of`]) plus the 90° bend(s) between them when they
    /// do not share a row/column ([`line_bends`] — all `None` = the
    /// straight case) — or `None` if either endpoint rectangle is
    /// missing from the snapshot.
    pub(crate) fn shape_of(&self, line: &Line) -> Option<LineShape> {
        let (from, to) = self.endpoints_of(line)?;
        let (mode, dominant_x) = self.mode_of(line)?;
        // The two-bend line's bend coordinate — its staggered one
        // ([`assign_bends`]) or the midpoint between its facing edges
        // (a line alone on its channel — the default):
        let midpoint = if dominant_x {
            (from.x + to.x) / 2.0
        } else {
            (from.y + to.y) / 2.0
        };
        let bend_coord = self.bend_coord_of(line.id).unwrap_or(midpoint);
        Some(LineShape {
            bends: line_bends(from, to, mode, dominant_x, bend_coord),
            from,
            to,
        })
    }

    /// `line_id`'s staggered bend coordinate (on its dominant axis) —
    /// set by [`assign_bends`] — or `None` when the line bends at the
    /// midpoint (the default).
    fn bend_coord_of(&self, line_id: u32) -> Option<f32> {
        self.bend
            .binary_search_by(|(id, _)| id.cmp(&line_id))
            .ok()
            .map(|i| self.bend[i].1)
    }

    /// `line`'s [`LineMode`] and its dominant axis (the pair
    /// [`shape_of`] uses for the bends) — `None` if either endpoint
    /// rectangle is missing from the snapshot.
    fn mode_of(&self, line: &Line) -> Option<(LineMode, bool)> {
        let from_sq = self.by_id[self.index_of(line.from)?];
        let to_sq = self.by_id[self.index_of(line.to)?];
        let dominant_x =
            (to_sq.center.x - from_sq.center.x).abs() >= (to_sq.center.y - from_sq.center.y).abs();
        Some((line_mode(from_sq, to_sq), dominant_x))
    }

    /// `line`'s endpoint on the square at `a_idx` (its `from` square
    /// when `is_from`, its `to` square otherwise): the point of the
    /// edge the rule above assigns to that role — the one facing the
    /// square at `b_idx` — where the line's slot lands — O(log L) in
    /// the edge's occupant list. On an edge whose two slots the
    /// crossing pass flipped, the rank is mirrored (`n − 1 − r`,
    /// `n = 2` — the slot swap).
    fn endpoint_on(&self, a_idx: usize, b_idx: usize, is_from: bool, line: &Line) -> egui::Pos2 {
        let a = self.by_id[a_idx];
        let (edge, key) = if is_from {
            from_edge_and_key(a, self.by_id[b_idx])
        } else {
            to_edge_and_key(a, self.by_id[b_idx])
        };
        let occupants = &self.edges[a_idx][edge];
        let rank = rank_in(occupants, key, line.id);
        let rank = if self.swapped[a_idx][edge] {
            occupants.len() - 1 - rank
        } else {
            rank
        };
        position_on_edge(a, edge, (rank + 1) as f32 / (occupants.len() + 1) as f32)
    }

    /// The index of the square with `id` in the sorted `by_id` —
    /// O(log S); `None` when the square is missing.
    fn index_of(&self, id: u32) -> Option<usize> {
        self.by_id.binary_search_by(|s| s.id.cmp(&id)).ok()
    }

    /// The total crossing count over all unordered line pairs — the
    /// objective [`swap_crossing_pairs`] minimizes: every point shared
    /// by a segment pair of the two lines (a proper crossing, an
    /// endpoint touch or a collinear overlap — the inclusive test is
    /// deliberate: the pass prefers fewer crossings, so counting
    /// touches can never be the deciding mistake). A line whose shape
    /// does not resolve (a missing endpoint rectangle) contributes
    /// nothing.
    fn total_crossings(&self, lines: &'a [Line]) -> usize {
        let mut shapes = Vec::with_capacity(lines.len());
        for line in lines {
            if let Some(shape) = self.shape_of(line) {
                shapes.push(shape);
            }
        }
        let mut total = 0;
        for i in 0..shapes.len() {
            for j in i + 1..shapes.len() {
                total += crossing_count(&shapes[i], &shapes[j]);
            }
        }
        total
    }

    /// The channel's minimum pairwise line distance — the shortest
    /// distance between any two of the channel's lines (under the
    /// current [`bend`] assignment — [`shape_of`] reads it) — the
    /// objective [`assign_bends`] maximizes, so the channel's lines do
    /// not come close (a near-miss) even when they do not literally
    /// cross. A line whose shape does not resolve (a missing endpoint
    /// rectangle) contributes nothing; with fewer than two resolved
    /// lines the distance is `∞` (a channel here always holds two or
    /// more, so this is a defensive default, not an expected value).
    fn channel_separation(&self, lines: &'a [Line], line_ids: &[u32]) -> f32 {
        let mut shapes: Vec<LineShape> = Vec::with_capacity(line_ids.len());
        for id in line_ids {
            let Some(line) = lines.iter().find(|l| l.id == *id) else {
                continue;
            };
            if let Some(shape) = self.shape_of(line) {
                shapes.push(shape);
            }
        }
        let mut min = f32::INFINITY;
        for i in 0..shapes.len() {
            for j in (i + 1)..shapes.len() {
                min = min.min(line_distance(&shapes[i], &shapes[j]));
            }
        }
        min
    }

    /// The crossing swap pass — the last step of [`new`]: over the
    /// edges holding exactly two lines (the swap rule's scope — every
    /// other edge keeps the key order), choose which line takes which
    /// slot so the total crossing count ([`total_crossings`]) is as low
    /// as it gets by single-edge slot swaps: start in the key order and
    /// in a fixed edge order flip a two-line edge's slots whenever the
    /// flip strictly lowers the total — repeating full passes until one
    /// flips nothing (every accepted flip lowers a non-negative
    /// integer, so the passes terminate; the fixed order and the
    /// strict test make the outcome deterministic). The objective is
    /// global — not per edge against the unswapped state — because two
    /// lines that share both endpoint edges (two lines between the same
    /// pair of rectangles) interact through both: there the
    /// crossing-free outcome is a swap on exactly one of the two edges,
    /// which a per-edge comparison would miss (flipping both recreates
    /// the crossing). The even spacing along every edge is unchanged
    /// (only which line gets which slot moves; [`endpoint_on`] reads a
    /// flipped edge as the mirrored rank, so the sorted occupant lists
    /// stay as-is).
    fn swap_crossing_pairs(&mut self, lines: &'a [Line]) {
        let mut flags: Vec<(usize, usize)> = Vec::new();
        for (a_idx, edges) in self.edges.iter().enumerate() {
            for (e_idx, edge) in edges.iter().enumerate() {
                if edge.len() == 2 {
                    flags.push((a_idx, e_idx));
                }
            }
        }
        if flags.is_empty() {
            return;
        }
        let mut current = self.total_crossings(lines);
        let mut improved = true;
        while improved {
            improved = false;
            for (a_idx, e_idx) in &flags {
                self.swapped[*a_idx][*e_idx] = !self.swapped[*a_idx][*e_idx];
                let candidate = self.total_crossings(lines);
                if candidate < current {
                    current = candidate;
                    improved = true;
                } else {
                    self.swapped[*a_idx][*e_idx] = !self.swapped[*a_idx][*e_idx];
                }
            }
        }
    }

    /// The bend-stagger pass — the last step of [`new`]: two-bend lines
    /// sharing a **channel** — the same unordered pair of endpoint
    /// rectangles, hence the same two facing edges along the same
    /// dominant axis — would all otherwise bend at the midpoint between
    /// those edges and overlap. For a channel with `k` lines, the bends
    /// are staggered onto the `k` evenly-spaced coordinates
    /// `lo + (i + 1) · gap / (k + 1)` (`lo`/`hi` the facing edges'
    /// positions on the dominant axis, `gap = hi − lo` — the same
    /// `i/(n + 1)` spacing as the edge slots, so the bends and both
    /// edges stay evenly apart), and those coordinates are assigned to
    /// the lines by the same greedy descent as
    /// [`swap_crossing_pairs`]: start in line-id order, and in a fixed
    /// order swap two lines' coordinates whenever the swap strictly
    /// raises the channel's minimum pairwise line distance
    /// ([`channel_separation`]) — so the channel's lines stay as far
    /// apart as the slots allow and do not come close (a near-miss)
    /// even when they do not literally cross — repeating full passes
    /// until one swaps nothing (every accepted swap raises the
    /// objective, which is bounded above over the finite set of
    /// permutations, so the passes terminate; the fixed order and the
    /// strict test make the outcome deterministic). A line alone
    /// on its channel keeps the midpoint (the default — no entry in
    /// [`bend`]).
    fn assign_bends(&mut self, lines: &'a [Line]) {
        // The channels — the unordered pair of endpoint ids → the
        // channel's line ids (two-bend lines only; a line whose endpoint
        // rectangle is missing resolves no mode and is skipped):
        let mut channels: Vec<(u32, u32, Vec<u32>)> = Vec::new();
        for line in lines {
            let Some((mode, _)) = self.mode_of(line) else {
                continue;
            };
            if mode != LineMode::Bend2 {
                continue;
            }
            let (lo, hi) = if line.from <= line.to {
                (line.from, line.to)
            } else {
                (line.to, line.from)
            };
            match channels.iter_mut().find(|(a, b, _)| *a == lo && *b == hi) {
                Some(channel) => channel.2.push(line.id),
                None => channels.push((lo, hi, vec![line.id])),
            }
        }
        for (lo_id, hi_id, line_ids) in channels {
            if line_ids.len() < 2 {
                continue; // alone on its channel → the midpoint (default)
            }
            let Some(a_idx) = self.index_of(lo_id) else {
                continue;
            };
            let Some(b_idx) = self.index_of(hi_id) else {
                continue;
            };
            let (a, b) = (self.by_id[a_idx], self.by_id[b_idx]);
            let dominant_x = (b.center.x - a.center.x).abs() >= (b.center.y - a.center.y).abs();
            // The two facing edges' positions on the dominant axis —
            // the interval `lo..hi` the bends live in (it is `hi − lo`
            // wide when the rectangles are separated and `lo − hi` wide
            // when they overlap — the staggering formula below handles
            // both, placing the bends between the edges either way):
            let (lo, hi) = if dominant_x {
                let (left, right) = if a.center.x <= b.center.x {
                    (a, b)
                } else {
                    (b, a)
                };
                (left.rect().max.x, right.rect().min.x)
            } else {
                let (top, bottom) = if a.center.y <= b.center.y {
                    (a, b)
                } else {
                    (b, a)
                };
                (top.rect().max.y, bottom.rect().min.y)
            };
            let (lo, hi) = (lo.min(hi), lo.max(hi));
            let k = line_ids.len();
            let gap = hi - lo;
            let coords: Vec<f32> = (0..k)
                .map(|i| lo + (i as f32 + 1.0) * gap / (k as f32 + 1.0))
                .collect();
            // The greedy descent: the lines (in id order) start on the
            // coordinates (in order); a fixed-order scan of line pairs
            // swaps two lines' coordinates whenever it strictly raises
            // the channel's minimum pairwise line distance (the
            // objective) — repeating until a full pass swaps nothing:
            let mut perm: Vec<usize> = (0..k).collect();
            let mut current = {
                let cs: Vec<f32> = perm.iter().map(|&p| coords[p]).collect();
                self.set_channel_bends(lines, &line_ids, &cs)
            };
            let mut improved = true;
            while improved {
                improved = false;
                for i in 0..k {
                    for j in (i + 1)..k {
                        perm.swap(i, j);
                        let cs: Vec<f32> = perm.iter().map(|&p| coords[p]).collect();
                        let candidate = self.set_channel_bends(lines, &line_ids, &cs);
                        if candidate > current {
                            current = candidate;
                            improved = true;
                        } else {
                            perm.swap(i, j);
                        }
                    }
                }
            }
            // Re-apply the best assignment — every `set_channel_bends`
            // overwrote `bend` with the candidate it scored, so after the
            // descent it holds the last candidate tried (which a rejected
            // one overwrote the best with), not the best:
            let cs: Vec<f32> = perm.iter().map(|&p| coords[p]).collect();
            self.set_channel_bends(lines, &line_ids, &cs);
        }
        self.bend.sort_by_key(|x| x.0);
    }

    /// Set the bend coordinate of each line in `ids` to the matching
    /// coordinate in `coords` (both parallel) in [`bend`], and return
    /// the resulting channel separation (the minimum pairwise line
    /// distance, [`channel_separation`]) — the objective
    /// [`assign_bends`] maximizes (the other channels' bends stay put).
    fn set_channel_bends(&mut self, lines: &'a [Line], ids: &[u32], coords: &[f32]) -> f32 {
        self.bend.retain(|(id, _)| !ids.contains(id));
        for (id, c) in ids.iter().zip(coords.iter()) {
            let pos = self.bend.partition_point(|(existing, _)| *existing < *id);
            self.bend.insert(pos, (*id, *c));
        }
        self.channel_separation(lines, ids)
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
fn from_edge_and_key(a: &Rectangle, c: &Rectangle) -> (usize, f32) {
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
/// complement of [`from_edge_and_key`] — the segment arriving at `a`
/// must be perpendicular to its edge too: on the **dominant** axis's
/// edge in the straight and two-bend cases, on the **other** axis's
/// edge in the single-bend case — which the line's [`line_mode`]
/// decides (a tie between the axes goes to x).
fn to_edge_and_key(a: &Rectangle, c: &Rectangle) -> (usize, f32) {
    let dx = a.center.x - c.center.x;
    let dy = a.center.y - c.center.y;
    // The `to` edge is on the dominant axis except in the single-bend
    // case, where it is on the other axis:
    let on_dominant_axis = line_mode(c, a) != LineMode::Bend1;
    let to_is_x_edge = on_dominant_axis == (dx.abs() >= dy.abs());
    if to_is_x_edge {
        (if dx >= 0.0 { 0 } else { 1 }, c.center.y)
    } else {
        (if dy >= 0.0 { 2 } else { 3 }, c.center.x)
    }
}

/// The connection mode of a line between its `from` rectangle and its
/// `to` rectangle — it decides the `to` rectangle's edge
/// ([`to_edge_and_key`]) and the bend(s) between the endpoints
/// ([`line_bends`]):
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum LineMode {
    /// The centers share a row or column — the straight segment.
    Straight,
    /// One 90° bend — the `to` edge on the other axis.
    Bend1,
    /// Two 90° bends around the midpoint between the facing edges —
    /// the nearly-aligned-pair fallback.
    Bend2,
}

/// The line's [`LineMode`] for the `from` rectangle `a` and the `to`
/// rectangle `b`:
///
/// [`LineMode::Straight`] when the centers share a row or column.
/// Otherwise, on the dominant axis (x when the centers differ more
/// along x — a tie goes to x), the single-bend rule's corner is
/// `(to.x, from.y)` (dominant x) or `(from.x, to.y)` (dominant y);
/// when that corner would land on or inside one of the two
/// rectangles — a nearly-aligned pair — the line falls back to the
/// facing edges with two bends ([`LineMode::Bend2`]). The boundary is
/// included deliberately: exactly on the edge, the single bend would
/// run along the edge (a 180°/T junction, not a 90° one).
///
/// (Direction-sensitive: `a` and `b` are the line's from/to
/// rectangles — the corner and its containment test follow the line's
/// order.)
fn line_mode(a: &Rectangle, b: &Rectangle) -> LineMode {
    let dx = b.center.x - a.center.x;
    let dy = b.center.y - a.center.y;
    if dx == 0.0 || dy == 0.0 {
        return LineMode::Straight;
    }
    let (ra, rb) = (a.rect(), b.rect());
    let corner_on_or_inside = if dx.abs() >= dy.abs() {
        // The single-bend corner (to.x, from.y): on/inside `a` when
        // `b`'s center x sits within `a`'s x span (from.y is on `a`'
        // left/right edge, hence inside its y span), on/inside `b`
        // when `a`'s center y sits within `b`'s y span (to.x is on
        // `b`'s top/bottom edge, hence inside its x span):
        (ra.left() <= b.center.x && b.center.x <= ra.right())
            || (rb.top() <= a.center.y && a.center.y <= rb.bottom())
    } else {
        // The single-bend corner (from.x, to.y), the symmetric test:
        (ra.top() <= b.center.y && b.center.y <= ra.bottom())
            || (rb.left() <= a.center.x && a.center.x <= rb.right())
    };
    if corner_on_or_inside {
        LineMode::Bend2
    } else {
        LineMode::Bend1
    }
}

/// The on-screen shape of a line — the two 90°-connected endpoints (as
/// resolved by [`LineEndpointLayout::endpoints_of`]) and the 90°
/// bend(s) between them ([`line_bends`] — all `None` = the straight
/// case: the line is the segment between the two endpoints).
#[derive(Clone, Copy, Debug)]
pub(crate) struct LineShape {
    /// The endpoint on the `line.from` square (perpendicular to its edge).
    pub(crate) from: egui::Pos2,
    /// The endpoint on the `line.to` square (perpendicular to its edge).
    pub(crate) to: egui::Pos2,
    /// The bends between them — `[None, None]` straight, `[Some(bend),
    /// None]` the single-bend case, `[Some(b1), Some(b2)]` the
    /// two-bend fallback (see [`line_bends`]).
    pub(crate) bends: [Option<egui::Pos2>; 2],
}

/// The 90° bend(s) between the endpoints of a line in `mode` — all
/// `None` for [`LineMode::Straight`] (the line is the segment between
/// the endpoints), one for [`LineMode::Bend1`], two for
/// [`LineMode::Bend2`] — `dominant_x` as in [`line_mode`] (it picks
/// the corner positions):
///
/// - `Bend1`: the single corner at `(to.x, from.y)` for a dominant-x
///   line, `(from.x, to.y)` otherwise — the same corner the old rule
///   used (the `to` edge is on the other axis, so the segment at each
///   endpoint is perpendicular to its rectangle's edge).
/// - `Bend2`: the two corners on `bend_coord`, the line's staggered
///   bend coordinate (on the dominant axis — the midpoint between the
///   facing edges for a line alone on its channel, an evenly-spaced
///   position for one sharing its channel — see
///   [`LineEndpointLayout::assign_bends`]): `(bend_coord, from.y)` and
///   `(bend_coord, to.y)` for a dominant-x line, `(from.x,
///   bend_coord)` and `(to.x, bend_coord)` otherwise — every segment
///   horizontal or vertical, every junction 90°.
///
/// (Direction-sensitive: the corner positions follow the line's
/// from/to order — the same direction-sensitivity as [`line_mode`].)
fn line_bends(
    from: egui::Pos2,
    to: egui::Pos2,
    mode: LineMode,
    dominant_x: bool,
    bend_coord: f32,
) -> [Option<egui::Pos2>; 2] {
    match mode {
        LineMode::Straight => [None, None],
        LineMode::Bend1 => [
            Some(if dominant_x {
                egui::pos2(to.x, from.y)
            } else {
                egui::pos2(from.x, to.y)
            }),
            None,
        ],
        LineMode::Bend2 => {
            if dominant_x {
                [
                    Some(egui::pos2(bend_coord, from.y)),
                    Some(egui::pos2(bend_coord, to.y)),
                ]
            } else {
                [
                    Some(egui::pos2(from.x, bend_coord)),
                    Some(egui::pos2(to.x, bend_coord)),
                ]
            }
        }
    }
}

/// `id`'s 0-based rank in a sorted occupant list (the sort order of
/// [`LineEndpointLayout::new`]) — binary search by (key, id).
fn rank_in(occupants: &[(f32, u32)], key: f32, id: u32) -> usize {
    occupants
        .binary_search_by(|(k, l)| k.total_cmp(&key).then(l.cmp(&id)))
        .expect("LineEndpointLayout contract: `line` is one of `lines`")
}

/// A point `fraction` of the way along a square's edge — `0.0` at the
/// edge's start (top for a vertical edge, left for a horizontal one),
/// `1.0` at its end — the slot position of a line on the edge (the
/// point-of-edge math of [`LineEndpointLayout::endpoint_on`]):
fn position_on_edge(a: &Rectangle, edge: usize, fraction: f32) -> egui::Pos2 {
    let ra = a.rect();
    match edge {
        0 => egui::pos2(ra.min.x, ra.min.y + fraction * ra.height()),
        1 => egui::pos2(ra.max.x, ra.min.y + fraction * ra.height()),
        2 => egui::pos2(ra.min.x + fraction * ra.width(), ra.min.y),
        3 => egui::pos2(ra.min.x + fraction * ra.width(), ra.max.y),
        _ => unreachable!("the edge rules return an edge index 0..=3"),
    }
}

/// The line's on-screen segments — the endpoints joined through its
/// bends (one segment for a straight line, two for the single-bend
/// case, three for the two-bend fallback):
fn shape_segments(shape: &LineShape) -> Vec<[egui::Pos2; 2]> {
    let mut pts = vec![shape.from];
    for bend in shape.bends.iter().flatten() {
        pts.push(*bend);
    }
    pts.push(shape.to);
    (0..pts.len() - 1).map(|i| [pts[i], pts[i + 1]]).collect()
}

/// The orientation of the triple `a`, `b`, `c` — the sign of the cross
/// product of `b − a` and `c − a` (the segment-intersection test's
/// primitive):
fn orient(a: egui::Pos2, b: egui::Pos2, c: egui::Pos2) -> i32 {
    let cross = (b.x - a.x) * (c.y - a.y) - (b.y - a.y) * (c.x - a.x);
    if cross > 0.0_f32 {
        1
    } else if cross < 0.0_f32 {
        -1
    } else {
        0
    }
}

/// `true` when the collinear point `p` lies on the segment `a`–`b`
/// (inside its bounding box):
fn on_segment(a: egui::Pos2, b: egui::Pos2, p: egui::Pos2) -> bool {
    orient(a, b, p) == 0
        && p.x >= a.x.min(b.x)
        && p.x <= a.x.max(b.x)
        && p.y >= a.y.min(b.y)
        && p.y <= a.y.max(b.y)
}

/// `true` when the segments `a`–`b` and `c`–`d` share any point — a
/// proper crossing, an endpoint touch or a collinear overlap (the
/// inclusive test is deliberate — see
/// [`LineEndpointLayout::total_crossings`]):
fn segments_intersect(a: egui::Pos2, b: egui::Pos2, c: egui::Pos2, d: egui::Pos2) -> bool {
    let (o1, o2) = (orient(a, b, c), orient(a, b, d));
    let (o3, o4) = (orient(c, d, a), orient(c, d, b));
    if o1 != o2 && o3 != o4 {
        return true;
    }
    on_segment(a, b, c) || on_segment(a, b, d) || on_segment(c, d, a) || on_segment(c, d, b)
}

/// The number of the two lines' segment pairs (every segment of one
/// against every segment of the other) that share a point — the
/// crossing count behind
/// [`LineEndpointLayout::swap_crossing_pairs`]:
fn crossing_count(l1: &LineShape, l2: &LineShape) -> usize {
    let (s1, s2) = (shape_segments(l1), shape_segments(l2));
    let mut count = 0;
    for p in &s1 {
        for q in &s2 {
            if segments_intersect(p[0], p[1], q[0], q[1]) {
                count += 1;
            }
        }
    }
    count
}

/// The shortest distance between the two segments `a`–`b` and `c`–`d` —
/// the minimum of the four endpoint-to-segment distances (each
/// endpoint of one segment to the other segment, via
/// [`point_segment_distance`]). It is `0` exactly when the two
/// segments share a point (a crossing, an endpoint touch or a
/// collinear overlap):
fn segment_distance(a: egui::Pos2, b: egui::Pos2, c: egui::Pos2, d: egui::Pos2) -> f32 {
    point_segment_distance(a, c, d)
        .min(point_segment_distance(b, c, d))
        .min(point_segment_distance(c, a, b))
        .min(point_segment_distance(d, a, b))
}

/// The shortest distance between the two lines — the minimum of
/// [`segment_distance`] over every segment pair (every segment of one
/// line against every segment of the other) — the objective
/// [`LineEndpointLayout::channel_separation`] maximizes, so two lines
/// sharing a channel stay as far apart as the slots allow and do not
/// come close (a near-miss) even when they do not literally cross:
fn line_distance(l1: &LineShape, l2: &LineShape) -> f32 {
    let (s1, s2) = (shape_segments(l1), shape_segments(l2));
    let mut min = f32::INFINITY;
    for p in &s1 {
        for q in &s2 {
            min = min.min(segment_distance(p[0], p[1], q[0], q[1]));
        }
    }
    min
}

/// A line drawn between two rectangles: it connects at a 90° angle to
/// each of the rectangles with ids `from` and `to`, on the edges the
/// rule assigns to each end (spaced evenly along the edge when several
/// lines share it — the two lines on an edge that would cross each
/// other swap their slots — see [`LineEndpointLayout`]). The endpoints are
/// resolved at render time from the current rectangle positions — moving
/// or deleting an endpoint rectangle moves or removes the line. The line
/// runs only horizontally or vertically — straight, one 90° bend, or
/// the two-bend fallback for nearly-aligned pairs ([`LineShape`]) —
/// and is drawn inside the SVG (below the rectangles)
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
    /// each at a 90° angle, spaced evenly along the edge when several
    /// lines share it (the two lines on an edge that would cross each
    /// other swap their slots — see `LineEndpointLayout`) — a click on
    /// the first rectangle or on empty image space cancels.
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
