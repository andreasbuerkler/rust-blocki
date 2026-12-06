//! The line routing: how a [`crate::model::Line`] between two
//! [`crate::model::Rectangle`]s resolves to on-screen points — the
//! [`LineRouter`] class (the one class consumers use: built once per
//! pass over a document snapshot, then queried per line), the
//! [`LineMode`] connection modes (straight, one 90° bend, the two-bend
//! span-overlap fallback), the resolved [`LineShape`] the render and
//! hit-test code draw, and the stateless helpers the router is built
//! from (the edge assignment, the even edge spacing, the crossing swap,
//! the bend staggering).
//!
//! The consumers — `svg::build_screen_svg` (the placed lines and the
//! Line tool's preview) and `ImageView::hit_line` (the Delete/Color
//! tool's line hit test) — only ever call `LineRouter::new(squares,
//! lines)` and then `endpoints_of`/`shape_of`. The pure geometry
//! primitives the router's crossing swap and bend staggering build on
//! (segment intersection, segment distance) live in [`crate::geom`].

use eframe::egui;

use crate::geom::{segment_distance, segments_intersect};
use crate::model::{Line, Rectangle};

/// The largest channel size (lines sharing the same pair of endpoint
/// rectangles) whose bend coordinates [`LineRouter::assign_bends`]
/// assigns by **exhaustive search** over all `k!` permutations instead
/// of the greedy transposition descent: the search is exact for every
/// geometry, while the descent can stall on a plateau of equal scores
/// (see [`LineRouter::assign_bends_exhaustive`]). The cap keeps the
/// per-build cost smooth while dragging: `6! = 720` permutations × the
/// O(k²)-pair separation objective measures ~2.6 ms per build (release),
/// while `7!` already costs ~26 ms and `8!` ~276 ms — the router is
/// rebuilt every frame while a square is dragged. Channels larger than
/// the cap fall back to the descent (crossing-free, but a near-miss can
/// remain — a configuration this app does not realistically reach).
const EXHAUSTIVE_CHANNEL_LIMIT: usize = 6;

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
///   the two rectangles — a span-overlapping pair (the two spans overlap
///   on at least one axis): then both endpoints sit on the **facing**
///   (dominant-axis) edges and the line bends 90° twice, the two corners
///   on the midpoint between the facing edges ([`LineMode::Bend2`] — the
///   trigger is in [`line_mode`]).
///
/// When several lines share a rectangle's edge, they are spaced evenly
/// along it instead of stacking in the middle: with `n` lines on the
/// edge, the `i`-th — ordered by the other endpoint's position along
/// the edge (ties by line id) — sits at `i / (n + 1)` of the way from
/// the edge's start, so consecutive lines and both edge ends are
/// `edge length / (n + 1)` apart. A line alone on its edge lands in the
/// middle — the edge's midpoint. Lines on the same edge that would
/// cross each other (one line's segment passing through another's) take
/// each other's slots instead — the pass is
/// [`LineRouter::swap_crossing_pairs`]: it chooses every multi-line
/// edge's slot permutation together, minimizing the total crossing
/// count, so two lines that share both endpoint edges come out
/// crossing-free too and three or more lines on one edge no longer
/// cross.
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
/// lines); each [`LineRouter::endpoints_of`] query is
/// O(log S + log L) — a pass over all L lines costs O(S·L + L log L)
/// instead of the O(L²·S) of re-scanning all lines for every endpoint.
///
/// Contract: [`LineRouter::endpoints_of`] expects `line` to be
/// one of the `lines` passed to [`LineRouter::new`] — the Line
/// tool's preview appends its candidate to a copy of `lines` before
/// building, so it counts itself in the spacing (it shows the slot the
/// line will have once placed). `endpoints_of` returns `None` if either
/// endpoint rectangle is missing from `squares`.
pub(crate) struct LineRouter<'a> {
    /// `squares` sorted by id — the O(log S) endpoint-square lookup.
    by_id: Vec<&'a Rectangle>,
    /// Parallel to [`by_id`]: for each square, its four edges — index
    /// 0 = left, 1 = right, 2 = top, 3 = bottom — each holding the
    /// (key along the edge, line id) of the lines landing on that edge,
    /// sorted, so a line's slot is its rank in the list.
    edges: Vec<[Vec<(f32, u32)>; 4]>,
    /// Parallel to [`edges`]: for each edge, the slot permutation the
    /// crossing pass of [`new`] chose — `slot_order[a_idx][e_idx][r]`
    /// is the slot (position index `0..n`) the line with key-rank `r`
    /// in the (still sorted) occupant list occupies. It starts as the
    /// identity and the crossing pass swaps entries to minimize the
    /// total crossing count; the occupant list itself is never
    /// re-ordered, so [`rank_in`]'s binary search stays valid.
    slot_order: Vec<[Vec<usize>; 4]>,
    /// The two-bend lines' staggered bend coordinates — (line id,
    /// coordinate on the line's dominant axis), sorted by id — set by
    /// the bend-stagger pass of [`new`] ([`assign_bends`]) so two-bend
    /// lines sharing a channel (the same pair of endpoint rectangles,
    /// hence the same two facing edges) do not overlap; a two-bend line
    /// absent here bends at the midpoint between its facing edges (the
    /// default: alone on its channel).
    bend: Vec<(u32, f32)>,
}

impl<'a> LineRouter<'a> {
    /// Build the per-edge occupant lists for `lines` over `squares`:
    /// each line that touches a square lands exactly once, on the edge
    /// the rule above assigns to it for its role in the line (`from`
    /// or `to`); a line whose other endpoint is missing from `squares`
    /// is skipped (its endpoints resolve to `None`). The final step
    /// ([`finalize`]) fixes the placement: it alternates the crossing
    /// swap ([`swap_crossing_pairs`]) and the bend stagger
    /// ([`assign_bends`]) until neither changes, so both optimize under
    /// the same (staggered) geometry — the crossing swap chooses the
    /// slots on the multi-line edges so the lines cross as little as the
    /// slot permutations allow (a swap removes a crossing while keeping
    /// the even spacing), and the bend stagger places the shared-channel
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
        // The identity slot order per edge — the crossing pass
        // ([`swap_crossing_pairs`]) permutes the entries of multi-line
        // edges to minimize the total crossing count.
        let slot_order = edges
            .iter()
            .map(|edges_of_sq| {
                let mut order: [Vec<usize>; 4] = Default::default();
                for (e_idx, edge) in edges_of_sq.iter().enumerate() {
                    order[e_idx] = (0..edge.len()).collect();
                }
                order
            })
            .collect();
        let mut layout = Self {
            by_id,
            edges,
            slot_order,
            bend: Vec::new(),
        };
        layout.finalize(lines);
        layout
    }

    /// The joint placement pass — the last step of [`new`]: the slot
    /// permutation ([`swap_crossing_pairs`]) and the bend assignment
    /// ([`assign_bends`]) are coupled — each pass's objective is
    /// evaluated under the other pass's current result, so a local
    /// optimum of one under the other's initial state need not be a
    /// local optimum once both are in play. The old code ran the
    /// crossing pass first, while every bend still sat at the
    /// midpoint, so it minimized a different objective than the
    /// staggered render actually uses — a local optimum there can leave
    /// visible crossings once the bends are staggered (the user's
    /// `squares.svg` repro: four lines between one pair, two more
    /// sharing one of their edges, came out with five crossings).
    ///
    /// The two passes are therefore alternated until neither changes:
    /// both now see the same (staggered) geometry, so their local
    /// optima are consistent. The best state — by (total crossings,
    /// then global separation — [`global_separation`]) — is tracked
    /// and restored at the end, so the alternation can never leave a
    /// worse layout than it started with (it guards against the passes
    /// oscillating between states of equal objective, which the strict
    /// improvement tests alone would not stop).
    fn finalize(&mut self, lines: &'a [Line]) {
        const MAX_ITER: usize = 8;
        let mut best: Option<(usize, f32, Vec<[Vec<usize>; 4]>, Vec<(u32, f32)>)> = None;
        let mut prev = (self.slot_order.clone(), self.bend.clone());
        for _ in 0..MAX_ITER {
            self.assign_bends(lines);
            self.swap_crossing_pairs(lines);
            let (cross, sep) = (self.total_crossings(lines), self.global_separation(lines));
            if best.as_ref().map_or(true, |b| cross < b.0 || (cross == b.0 && sep > b.1)) {
                best = Some((cross, sep, self.slot_order.clone(), self.bend.clone()));
            }
            let now = (self.slot_order.clone(), self.bend.clone());
            if now == prev {
                break; // joint fixpoint — neither pass changes the state
            }
            prev = now;
        }
        if let Some((_, _, slots, bends)) = best {
            self.slot_order = slots;
            self.bend = bends;
        }
    }

    /// The global minimum pairwise line separation over all multi-line
    /// channels — the secondary quality measure [`finalize`] tracks
    /// after the crossing count when choosing the best state: the
    /// smallest [`channel_separation`] across the channels holding two
    /// or more lines; `∞` when no such channel exists (the best
    /// possible — no near-miss is even possible).
    fn global_separation(&self, lines: &'a [Line]) -> f32 {
        let mut min = f32::INFINITY;
        for (_lo, _hi, ids) in self.channels_of(lines) {
            if ids.len() >= 2 {
                min = min.min(self.channel_separation(lines, &ids));
            }
        }
        min
    }

    /// The multi-line Bend2 channels — (low id, high id, line ids) — the
    /// shared grouping of [`assign_bends`] and [`global_separation`]:
    /// two-bend lines that share the same unordered pair of endpoint
    /// rectangles (hence the same two facing edges) form one channel.
    fn channels_of(&self, lines: &'a [Line]) -> Vec<(u32, u32, Vec<u32>)> {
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
        channels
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
    /// the edge's occupant list. The line's key-rank is mapped through
    /// the edge's slot permutation ([`slot_order`]), which the crossing
    /// pass ([`swap_crossing_pairs`]) sets.
    fn endpoint_on(&self, a_idx: usize, b_idx: usize, is_from: bool, line: &Line) -> egui::Pos2 {
        let a = self.by_id[a_idx];
        let (edge, key) = if is_from {
            from_edge_and_key(a, self.by_id[b_idx])
        } else {
            to_edge_and_key(a, self.by_id[b_idx])
        };
        let occupants = &self.edges[a_idx][edge];
        let rank = rank_in(occupants, key, line.id);
        let slot = self.slot_order[a_idx][edge][rank];
        position_on_edge(a, edge, (slot + 1) as f32 / (occupants.len() + 1) as f32)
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
    /// edges holding two or more lines (the pass's scope — every other
    /// edge keeps the key order), choose which line takes which slot so
    /// the total crossing count ([`total_crossings`]) is as low as the
    /// slot permutations allow: start every multi-line edge in the key
    /// order and in a fixed edge order try each of that edge's slot
    /// permutations' transpositions ([`slot_order`]), keeping the ones
    /// that strictly lower the total — repeating full passes until one
    /// lowers nothing (every accepted swap lowers a non-negative
    /// integer, so the passes terminate; the fixed order and the
    /// strict test make the outcome deterministic). With three or more
    /// lines on an edge the identity order is not always crossing-free
    /// (the key order along the edge and the slot order need not agree
    /// with the lines' other-endpoint order), and the pass permutes the
    /// edge's slots until it is as crossing-free as the transpositions
    /// reach. The objective is global — not per edge against the
    /// unswapped state — because lines that share both endpoint edges
    /// (two lines between the same pair of rectangles) interact through
    /// both: there the crossing-free outcome is a swap on exactly one
    /// of the two edges, which a per-edge comparison would miss
    /// (flipping both recreates the crossing). The even spacing along
    /// every edge is unchanged (only which line gets which slot moves;
    /// [`endpoint_on`] reads the permutation, so the sorted occupant
    /// lists stay as-is).
    fn swap_crossing_pairs(&mut self, lines: &'a [Line]) {
        // The multi-line edges — the ones the descent acts on (an edge
        // with fewer than two lines has no slot choice to make):
        let mut multi: Vec<(usize, usize)> = Vec::new();
        for (a_idx, edges) in self.edges.iter().enumerate() {
            for (e_idx, edge) in edges.iter().enumerate() {
                if edge.len() >= 2 {
                    multi.push((a_idx, e_idx));
                }
            }
        }
        if multi.is_empty() {
            return;
        }
        let mut current = self.total_crossings(lines);
        let mut improved = true;
        while improved {
            improved = false;
            for &(a_idx, e_idx) in &multi {
                let n = self.slot_order[a_idx][e_idx].len();
                for i in 0..n {
                    for j in (i + 1)..n {
                        self.slot_order[a_idx][e_idx].swap(i, j);
                        let candidate = self.total_crossings(lines);
                        if candidate < current {
                            current = candidate;
                            improved = true;
                        } else {
                            self.slot_order[a_idx][e_idx].swap(i, j);
                        }
                    }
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
    /// the lines to maximize the channel's minimum pairwise line
    /// distance ([`channel_separation`]) — so the channel's lines stay
    /// as far apart as the slots allow and do not come close (a
    /// near-miss) even when they do not literally cross. A channel of
    /// at most [`EXHAUSTIVE_CHANNEL_LIMIT`] lines gets the assignment by
    /// **exhaustive search** over all `k!` permutations
    /// ([`assign_bends_exhaustive`] — exact for every geometry); a
    /// larger one by the greedy transposition descent
    /// ([`assign_bends_descent`]). A line alone on its channel keeps the
    /// midpoint (the default — no entry in [`bend`]).
    fn assign_bends(&mut self, lines: &'a [Line]) {
        // The channels ([`channels_of`]) — the unordered pair of
        // endpoint ids → the channel's line ids (two-bend lines only;
        // a line whose endpoint rectangle is missing resolves no mode
        // and is skipped):
        for (lo_id, hi_id, line_ids) in self.channels_of(lines) {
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
            // Assign the channel's coordinates to its lines: exhaustively
            // for a channel of at most [`EXHAUSTIVE_CHANNEL_LIMIT`] lines
            // (exact for every geometry), greedily for a larger one:
            if k <= EXHAUSTIVE_CHANNEL_LIMIT {
                self.assign_bends_exhaustive(lines, &line_ids, &coords);
            } else {
                self.assign_bends_descent(lines, &line_ids, &coords);
            }
        }
        self.bend.sort_by_key(|x| x.0);
    }

    /// Assign the channel's bend coordinates to its lines by **exhaustive
    /// search** over all `k!` permutations ([`next_permutation`], in
    /// lexicographic order): keep the assignment maximizing the channel's
    /// minimum pairwise line distance ([`channel_separation`]); ties keep
    /// the first (lexicographically smallest) permutation, so the outcome
    /// is deterministic. Exact for every geometry — unlike the greedy
    /// transposition descent ([`assign_bends_descent`]), which can stall
    /// on a plateau of equal scores: the user's `squares.svg` repro (three
    /// lines between one pair) has its separation-maximizing assignment a
    /// 3-cycle away from the key order, unreachable by any single
    /// strictly-improving swap, so the descent leaves the lines ~0.17 px
    /// apart (a visible overlap) where the search finds the ~4 px one.
    fn assign_bends_exhaustive(&mut self, lines: &'a [Line], line_ids: &[u32], coords: &[f32]) {
        let mut perm: Vec<usize> = (0..line_ids.len()).collect();
        let mut best: Vec<usize> = perm.clone();
        let mut best_score = {
            let cs: Vec<f32> = best.iter().map(|&p| coords[p]).collect();
            self.set_channel_bends(lines, line_ids, &cs)
        };
        while next_permutation(&mut perm) {
            let cs: Vec<f32> = perm.iter().map(|&p| coords[p]).collect();
            let score = self.set_channel_bends(lines, line_ids, &cs);
            if score > best_score {
                best_score = score;
                best = perm.clone();
            }
        }
        // Apply the best assignment — every `set_channel_bends` call left
        // `bend` holding the last candidate scored, not the best:
        let cs: Vec<f32> = best.iter().map(|&p| coords[p]).collect();
        self.set_channel_bends(lines, line_ids, &cs);
    }

    /// Assign the channel's bend coordinates to its lines by the greedy
    /// transposition descent (the fallback for a channel larger than
    /// [`EXHAUSTIVE_CHANNEL_LIMIT`], where `k!` permutations would be
    /// too many to enumerate per build): the lines (in id order) start on
    /// the coordinates (in order); a fixed-order scan of line pairs swaps
    /// two lines' coordinates whenever the swap strictly raises the
    /// channel's minimum pairwise line distance ([`channel_separation`])
    /// — repeating full passes until one swaps nothing (every accepted
    /// swap raises the objective, which is bounded above over the finite
    /// set of permutations, so the passes terminate; the fixed order and
    /// the strict test make the outcome deterministic). Can stall on a
    /// plateau of equal scores — see [`assign_bends_exhaustive`].
    fn assign_bends_descent(&mut self, lines: &'a [Line], line_ids: &[u32], coords: &[f32]) {
        let k = line_ids.len();
        let mut perm: Vec<usize> = (0..k).collect();
        let mut current = {
            let cs: Vec<f32> = perm.iter().map(|&p| coords[p]).collect();
            self.set_channel_bends(lines, line_ids, &cs)
        };
        let mut improved = true;
        while improved {
            improved = false;
            for i in 0..k {
                for j in (i + 1)..k {
                    perm.swap(i, j);
                    let cs: Vec<f32> = perm.iter().map(|&p| coords[p]).collect();
                    let candidate = self.set_channel_bends(lines, line_ids, &cs);
                    if candidate > current {
                        current = candidate;
                        improved = true;
                    } else {
                        perm.swap(i, j);
                    }
                }
            }
        }
        // Re-apply the best assignment — every `set_channel_bends` call
        // left `bend` holding the last candidate scored, not the best:
        let cs: Vec<f32> = perm.iter().map(|&p| coords[p]).collect();
        self.set_channel_bends(lines, line_ids, &cs);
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
    /// the span-overlap fallback.
    Bend2,
}

/// The line's [`LineMode`] for the `from` rectangle `a` and the `to`
/// rectangle `b`:
///
/// [`LineMode::Straight`] when the centers share a row or column.
/// Otherwise [`LineMode::Bend1`] — unless the two rectangles' **spans
/// overlap with positive length on at least one axis**
/// ([`spans_overlap`]): then the line falls back to the facing edges
/// with two bends ([`LineMode::Bend2`]).
///
/// The overlap test is what makes the single bend safe: its corner is
/// `(to.x, from.y)` (dominant x) or `(from.x, to.y)` (dominant y) —
/// built from the **endpoint** coordinates, which spread over the whole
/// edge when several lines share it. That corner can sit on or inside
/// one of the rectangles exactly when the two rectangles' spans overlap
/// on at least one axis — even when the *centers* do not overlap (the
/// user's `squares.svg` repro: the facing edges overlap by 45% of the
/// width while each center sits ~0.8 px outside the other's span) — so
/// the single bend's corner and its arriving segment would run through
/// the rectangle's interior. When the spans do not overlap (or only
/// touch), the corner stays outside both rectangles for every slot
/// assignment and the single bend is clean: the endpoint slots are
/// strictly inside their edges, so the corner can never land exactly on
/// a touching edge.
///
/// (Direction-sensitive: `a` and `b` are the line's from/to rectangles —
/// the dominant axis, and hence which pair of edges faces, follows the
/// line's order. The overlap test itself is symmetric: it only compares
/// the two rectangles' spans.)
fn line_mode(a: &Rectangle, b: &Rectangle) -> LineMode {
    let dx = b.center.x - a.center.x;
    let dy = b.center.y - a.center.y;
    if dx == 0.0 || dy == 0.0 {
        return LineMode::Straight;
    }
    if spans_overlap(a, b) {
        LineMode::Bend2
    } else {
        LineMode::Bend1
    }
}

/// Whether the two rectangles' spans overlap with **positive length** on
/// at least one axis — the [`LineMode::Bend2`] trigger (see [`line_mode`]).
///
/// This is exactly the condition for the single-bend corner to be able to
/// land on or inside one of the two rectangles: the corner is built from
/// one endpoint coordinate on each rectangle's edge, and those coordinates
/// spread over the whole edge when several lines share it, so a slot can
/// fall inside the other rectangle's span whenever the spans overlap on
/// that axis. When they do, the line must use the facing edges with two
/// bends instead.
///
/// Exactly touching spans (a zero-length intersection) do not count: the
/// endpoint slots are strictly inside their edges (at `i / (n + 1)` of the
/// edge, never at an endpoint), so the corner can never land exactly on
/// the touching edge — touching pairs stay on the clean single bend.
///
/// The test is symmetric — a property of the rectangle pair alone (not of
/// the lines between them) — so the mode is stable while lines come and go.
fn spans_overlap(a: &Rectangle, b: &Rectangle) -> bool {
    let (ra, rb) = (a.rect(), b.rect());
    let x_overlap = ra.min.x < rb.max.x && rb.min.x < ra.max.x;
    let y_overlap = ra.min.y < rb.max.y && rb.min.y < ra.max.y;
    x_overlap || y_overlap
}

/// The on-screen shape of a line — the two 90°-connected endpoints (as
/// resolved by [`LineRouter::endpoints_of`]) and the 90°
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
///   [`LineRouter::assign_bends`]): `(bend_coord, from.y)` and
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
/// [`LineRouter::new`]) — binary search by (key, id).
fn rank_in(occupants: &[(f32, u32)], key: f32, id: u32) -> usize {
    occupants
        .binary_search_by(|(k, l)| k.total_cmp(&key).then(l.cmp(&id)))
        .expect("LineRouter contract: `line` is one of `lines`")
}

/// Advance `perm` to the next permutation in lexicographic order —
/// `false` once the last (descending) one was yielded — the enumeration
/// behind [`LineRouter::assign_bends_exhaustive`]:
///
/// 1. find the longest non-increasing suffix — the element before it
///    (`pivot`) is the one to raise;
/// 2. swap `pivot` with the smallest element to its right that is
///    larger than it;
/// 3. reverse the suffix (the smallest order from there on).
///
/// Starting from the identity permutation, the sequence of calls yields
/// every permutation of `0..n` exactly once, in lexicographic order.
fn next_permutation(perm: &mut [usize]) -> bool {
    let n = perm.len();
    if n < 2 {
        return false;
    }
    // 1. the pivot: the first element of the longest non-increasing
    //    suffix — `perm[i - 1]` is the largest value that still has a
    //    larger one to its right:
    let mut i = n - 1;
    while i > 0 && perm[i - 1] >= perm[i] {
        i -= 1;
    }
    if i == 0 {
        return false; // the whole list is non-increasing — the last permutation
    }
    let pivot = perm[i - 1];
    // 2. the smallest element right of the pivot that is larger than it:
    let mut j = n - 1;
    while perm[j] <= pivot {
        j -= 1;
    }
    perm.swap(i - 1, j);
    // 3. the suffix in its smallest order:
    perm[i..].reverse();
    true
}

/// A point `fraction` of the way along a square's edge — `0.0` at the
/// edge's start (top for a vertical edge, left for a horizontal one),
/// `1.0` at its end — the slot position of a line on the edge (the
/// point-of-edge math of [`LineRouter::endpoint_on`]):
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

/// The number of the two lines' segment pairs (every segment of one
/// against every segment of the other) that share a point — the
/// crossing count behind
/// [`LineRouter::swap_crossing_pairs`]:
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

/// The shortest distance between the two lines — the minimum of
/// [`crate::geom::segment_distance`] over every segment pair (every
/// segment of one line against every segment of the other) — the objective
/// [`LineRouter::channel_separation`] maximizes, so two lines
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

#[cfg(test)]
#[path = "../test/routing_tests.rs"]
mod tests;
