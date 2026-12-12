//! The line routing: how a [`crate::model::Line`] between two
//! [`crate::model::Rectangle`]s resolves to on-screen points — the
//! [`LineRouter`] class (the one class consumers use: built once per
//! pass over a document snapshot, then queried per line), the resolved
//! [`LineShape`] the render and hit-test code draw, and the routing
//! grid the lines run on.
//!
//! # The routing grid
//!
//! The routing grid is derived from the connection points: once the
//! connection points are resolved, the grid is built from them — a
//! horizontal routing grid line (a constant-y line) at every connection
//! point's y on a *vertical* rectangle edge (0 = left, 1 = right), a
//! vertical routing grid line (a constant-x line) at every connection
//! point's x on a *horizontal* rectangle edge (2 = top, 3 = bottom).
//! The routing grid is independent of the background's visual graph
//! paper (which is only a visual aid for the user) — routing lines need
//! not align with it, and need not sit at any multiple of a pitch.
//!
//! Why this seeding makes every line follow the grid: the facing rule
//! gives both endpoints of a line the same edge family — the edge
//! facing the other rectangle's center along the dominant
//! center-to-center axis (a tie goes to x) — and the rule is symmetric
//! between the two rectangles, so every line is either V→V (both
//! connection points on vertical edges) or H→H (both on horizontal
//! ones). A V→V line's travel runs along the horizontal grid lines at
//! its connection points' y's (seeded by those very points), plus one
//! vertical *turn line* in the gap between the two facing edges; an
//! H→H line mirrors this (vertical grid lines at the connection
//! points' x's plus one horizontal turn line). The turn lines are the
//! routing's only free variable: a line uses a seeded grid line in its
//! gap when one can carry its travel without overlapping or crossing
//! another line's travel, and the grid gains a new line otherwise —
//! placed evenly within the gap, midway between the existing grid
//! lines, preferring a placement whose travel does not cross an
//! occupied stretch (see [`Grid::insert_turn_coord`]).
//!
//! # No overlap, no crossing
//!
//! The grid's stretches are exclusive resources: every travel stretch a
//! *routed* line takes — the turn travel it chooses and the travel its
//! connection points force — is recorded in the occupancy as the line is
//! routed (lines are routed in id order), and a line's turn travel is
//! placed only where the occupancy says it is free (no stretch overlap,
//! no proper crossing). The travel a line is *forced* to take — the row
//! or column through its connection points — is geometry, not choice: two
//! lines whose connection points share a row or column with overlapping
//! travel ranges overlap there no matter how the grid is built (both
//! lines run through the same two points). What a line *chooses* — its
//! turn line — is exclusive.
//!
//! Two line kinds are exempt from the occupancy: the **direct segments**
//! (the connection points share a row or column within `EPS` — their
//! touches are recorded like any other, so later lines' turn travels
//! keep away from their crossings) and the **dashed fallbacks** (grid
//! routing impossible — nothing is recorded, so they never affect other
//! lines' routing; see *Minimum stub, dashed fallback*).
//!
//! The occupancy alone cannot keep two lines from crossing, though: the
//! crossing between two lines whose connection-point spans overlap is
//! decided by the *order* of their turn lines, not by which stretches
//! are free — the lines' forced travels run through the same band
//! regardless, and they cross unless the turn lines come out in the
//! order the connection-point arrangement demands. Which order that is
//! is a property of the lines' **rect pair**, not of a single axis: for
//! two lines `i < j` (id order — the routing order) of the same rect
//! pair, the crossing-free turn order is
//!
//! ```text
//! sign(T_i - T_j) = orient * s_ij
//! ```
//!
//! where `T_i` / `T_j` are the lines' turn coordinates, `orient` is the
//! pair's travel orientation — the sign of the higher-id rect's facing
//! edge coordinate minus the lower-id rect's, along the turn axis (the
//! direction a line from the lower-id to the higher-id rect travels;
//! ±1, 0 only when the pair's facing edges coincide — the degenerate
//! gap) — and `s_ij` describes the arrangement of the two lines'
//! connection points on the facing edges: with `pA_i` / `pB_i` the
//! perpendicular coordinates of line `i`'s connection points on the
//! lower-id / higher-id rect's facing edge, `s_ij` is +1 when
//! `pA_j < pB_i` (the departure block first, "ddaa"), −1 when
//! `pB_j < pA_i` (the arrival block first, "aadd"), 0 when the two
//! lines' connection points interleave — an interleaved arrangement
//! leaves the order free (either order keeps the travel from crossing).
//!
//! The router keeps that order with a **per-rect-pair state** — for each
//! rect pair, the turn coordinate and the connection-point coordinates
//! of the pair's last-routed line: each new line compares its own
//! connection points against the pair's last line, derives the
//! arrangement sign `s`, and orders its turn candidates by the effective
//! key direction `orient * s` (the key-rank order of [`Grid::turn_coord`]):
//! the new turn comes out on the side of the pair's last turn the rule
//! demands, so the pair's turn lines stay ordered like their connection
//! points and their travel cannot cross. Enforcing the rule against the
//! pair's *last* line is enough: within a pair the connection points
//! come out in id order on both facing edges (the occupant lists sort
//! by the other endpoint's center coordinate — which ties within a
//! pair — then by id), the arrangement signs a single line sees against
//! one pair are one-sided (never both `+1` and `−1`), and the strict
//! order chains transitively: `sign(T_i - T_j) = orient * s_ij` for
//! every `i < j` of the pair follows from the adjacent rules.
//!
//! The per-pair rule orders the turns *within* a pair; it cannot see the
//! turns of lines of *different* pairs sharing a corridor — and a turn
//! coordinate shared by two lines is exactly what collapses that corridor:
//! two lines turning on one grid line collapse their coordinates into a
//! single ordering value, so a later line whose pair's rule demands a turn
//! on the far side of the shared coordinate has no room left — its
//! crossing becomes forced. The turn coordinates are therefore
//! **exclusive**: each line's turn travel is placed on a grid line no
//! other line turns on ([`Grid::turn_coords`]). Two lines whose travels
//! run through disjoint stretches of one shared coordinate are
//! occupancy-legal — but the shared coordinate costs them their ordering
//! room, and exclusivity keeps every line's room intact.
//!
//! # One line per grid crossing
//!
//! Lines must not *meet* on a grid crossing — a point where a vertical
//! and a horizontal routing grid line cross; only one line is allowed to
//! touch any such point. The routing grid makes that enforceable: a grid
//! crossing is a point `(x, y)` with `x` a vertical grid line and `y` a
//! horizontal one, and the grid keeps the set of crossings the routed
//! lines have touched ([`Grid::touched_crossings`]): every line's
//! resolved path records all the crossings it passes through, and a
//! line's turn travel is placed only where none of its crossings is
//! already owned ([`Grid::travel_touches_owned`]). A turn candidate whose
//! travel would touch an owned crossing is rejected like an occupancy
//! violation; a grid line the refinement inserts is a fresh coordinate,
//! so its crossings are unowned by definition. The forced touches — the
//! rows or columns through a line's connection points — are geometry:
//! they are recorded like any other touch, so later lines keep away from
//! them, but two lines whose connection points share a row or column run
//! through the same points no matter how the turns are placed (the
//! accepted forced-overlap class), and a coordinate a later line inserts
//! can sit on an earlier line's forced travel (the grid-growth residual)
//! — every *chosen* placement, though, keeps its crossings to itself.
//!
//! # Minimum stub, dashed fallback
//!
//! A line connects to each of its rectangles at 90° (the facing rule —
//! see *How a line is routed*), and its first 90° bend must sit a
//! minimum distance away from the connected edge: the travel from each
//! connection point to the line's first bend is at least [`MIN_STUB`]
//! units — no bend right at a rectangle's edge. The bend a line takes
//! is its turn line: for a V→V line the turn column must satisfy
//! `turn ∈ [lo + MIN_STUB, hi - MIN_STUB]`, `lo` / `hi` the two facing
//! edges' x's (an H→H line mirrors this with y) — the stub band is
//! non-empty only when the facing edges are at least `2 * MIN_STUB`
//! apart. The band is a hard constraint on the turn candidates (like
//! the occupancy and touch checks), and the turn-line insertion is
//! restricted to it.
//!
//! Grid routing is **impossible** in two cases, and in both the line
//! falls back to the straight segment between its two connection
//! points, with no bends, rendered **dashed** ([`LineShape::dashed`]):
//!
//! - the stub band is **empty** — the gap between the facing edges is
//!   less than `2 * MIN_STUB`, so no turn position can keep both ends'
//!   stubs at least [`MIN_STUB`] (this includes the degenerate gap, the
//!   two facing edges coinciding);
//! - the insert path **cannot place a new grid line**: either the
//!   pair's ordering key excludes every sub-gap midpoint (no placement
//!   on the side the order rule demands), or the chosen placement
//!   **collides with an existing grid line** within `EPS` — no fresh
//!   turn coordinate can be placed (rare near-coincident geometries).
//!
//! The dashed line does not follow the routing grid and is exempt from
//! the grid's invariants — it is not recorded in the occupancy or the
//! touched crossings, so it never affects other lines' routing.
//!
//! # How a line is routed
//!
//! Each line connects at a 90° angle to each of its endpoint rectangles:
//! the connection point sits on the edge of the rectangle that faces the
//! other rectangle's center (the dominant center-to-center axis; a tie
//! goes to x). When several lines share one rectangle's edge they are
//! spaced evenly along it — with `n` lines on the edge, the `i`-th
//! (ordered by the other endpoint's position along the edge, ties by
//! line id) sits at `i / (n + 1)` of the way from the edge's start, so
//! consecutive lines and both edge ends are `edge length / (n + 1)`
//! apart; a line alone on its edge lands in the middle.
//!
//! The travel between the two connection points is then fully resolved:
//! a V→V line is the polyline connection point → turn line → turn line
//! → connection point (the direct segment when the connection points
//! share a row or column within [`EPS`]; the straight dashed segment
//! when grid routing is impossible — the facing gap narrower than twice
//! the minimum stub, degenerate gaps included, or a colliding grid-line
//! insert, see *Minimum stub, dashed fallback*), and an H→H line
//! mirrors this.
//! The consumers — `svg::build_screen_svg` (the placed lines and the
//! Line tool's preview) and `ImageView::hit_line` (the Delete/Color
//! tool's line hit test) — only ever call `LineRouter::new(squares,
//! lines)` and then `shape_of`.

use std::collections::{HashMap, HashSet};

use eframe::egui;

use crate::model::{Line, Rectangle, DEFAULT_COLOR};

/// The tolerance with which two coordinates are treated as the same grid
/// line: connection points within `EPS` of each other share one grid
/// line — near-equal coordinates would otherwise produce degenerate
/// travel segments of near-zero length between two near-duplicate grid
/// lines.
const EPS: f32 = 1e-4;

/// The minimum stub distance (the minimum-stub rule — see the module
/// docs' *Minimum stub, dashed fallback*): the travel from each
/// connection point to the line's first 90° bend is at least this many
/// units, so no bend sits right at a rectangle's edge. The stub band of
/// a turn case — `[lo + MIN_STUB, hi - MIN_STUB]`, the facing edges'
/// coordinates along the turn axis — is non-empty only when the gap
/// between the facing edges is at least `2 * MIN_STUB` wide; a narrower
/// gap makes grid routing impossible and the line falls back to the
/// straight dashed segment.
const MIN_STUB: f32 = 5.0;

/// The two endpoints of a line and the rule that resolves them —
/// built once per pass over a document snapshot (`squares`, `lines`)
/// and then queried per line.
///
/// Contract: [`LineRouter::shape_of`] expects `line` to be one of
/// the `lines` passed to [`LineRouter::new`]; the Line tool's preview
/// goes through [`LineRouter::preview_shape`], which counts its
/// candidate in the spacing (it shows the slot the line will have once
/// placed). `shape_of` returns `None` if either endpoint rectangle is
/// missing from `squares`.
pub(crate) struct LineRouter {
    /// The resolved routes — (line id, shape), sorted by id: the line's
    /// on-screen points, first = the `from` connection point, last = the
    /// `to` connection point, middle = the bends (the dashed fallback
    /// lines carry `LineShape::dashed`). A line whose endpoint rectangle
    /// is missing from the snapshot has no route (its queries return
    /// `None`).
    routes: Vec<(u32, LineShape)>,
}

impl LineRouter {
    /// Build the per-edge occupant lists for `lines` over `squares`,
    /// resolve every line's connection points, build the routing grid
    /// from them (the seeding rule — see the module docs), and route
    /// every line: each line that touches a square lands exactly
    /// once per endpoint, on the edge the facing rule assigns to it for
    /// its role in the line (`from` or `to`); a line whose other
    /// endpoint is missing from `squares` is skipped (its endpoints
    /// resolve to `None`). Lines are routed in id order; each one's
    /// turn travel sees the occupancy the earlier lines left (grid
    /// stretches are exclusive — [`Grid`]), so no two lines ever share
    /// a location on a turn line, properly cross one, or meet on a grid
    /// crossing (at most one line per grid crossing — the module docs'
    /// *One line per grid crossing*); every line's first bend sits at
    /// least [`MIN_STUB`] from its connection points (the minimum-stub
    /// rule — the module docs' *Minimum stub, dashed fallback*), and a
    /// line whose facing edges leave a gap narrower than twice the stub
    /// falls back to the straight dashed segment.
    pub(crate) fn new(squares: &[Rectangle], lines: &[Line]) -> Self {
        let mut by_id: Vec<&Rectangle> = squares.iter().collect();
        by_id.sort_by_key(|a| a.id);

        // The per-edge occupant lists: for each square (by index), for
        // each of its four edges (0 = left, 1 = right, 2 = top, 3 =
        // bottom), the (key along the edge, line id) of the lines
        // landing on that edge, sorted by (key, id) — the key is the
        // other endpoint rectangle's center coordinate along the edge,
        // so the lines on an edge come out in the order their other
        // ends sit along it (ties by line id).
        let mut edges: Vec<[Vec<(f32, u32)>; 4]> = Vec::with_capacity(by_id.len());
        for a in &by_id {
            let mut list: [Vec<(f32, u32)>; 4] = Default::default();
            for line in lines {
                let other_id = if line.from == a.id {
                    line.to
                } else if line.to == a.id {
                    line.from
                } else {
                    continue;
                };
                // `by_id` is sorted by id — the O(log S) lookup of the
                // other endpoint's rectangle:
                let Ok(other_idx) = by_id.binary_search_by(|s| s.id.cmp(&other_id)) else {
                    continue;
                };
                let (edge, key) = facing_edge_and_key(a, by_id[other_idx]);
                list[edge].push((key, line.id));
            }
            for edge in list.iter_mut() {
                edge.sort_by(|x, y| x.0.total_cmp(&y.0).then(x.1.cmp(&y.1)));
            }
            edges.push(list);
        }

        // The connection points: for each line, the point on its `from`
        // rectangle's edge and the point on its `to` rectangle's edge —
        // the slot position of the line on each edge, `i / (n + 1)` of
        // the way along it (see the module docs). Indexed by the line's
        // position in `lines` (lines with a missing endpoint get `None`).
        let line_idx_of: HashMap<u32, usize> =
            lines.iter().enumerate().map(|(i, l)| (l.id, i)).collect();
        let mut connects: Vec<Option<((egui::Pos2, usize), (egui::Pos2, usize))>> =
            vec![None; lines.len()];
        for (a_idx, edges_of_sq) in edges.iter().enumerate() {
            let a = by_id[a_idx];
            for (edge, occupants) in edges_of_sq.iter().enumerate() {
                for (rank, (_key, line_id)) in occupants.iter().enumerate() {
                    let pos =
                        position_on_edge(a, edge, (rank + 1) as f32 / (occupants.len() + 1) as f32);
                    let Some(&line_idx) = line_idx_of.get(line_id) else {
                        continue;
                    };
                    // The line touches this edge once — as `from` or as
                    // `to`; record which role it plays here.
                    let slot = connects[line_idx]
                        .get_or_insert(((egui::pos2(0.0, 0.0), 0), (egui::pos2(0.0, 0.0), 0)));
                    if lines[line_idx].from == a.id {
                        slot.0 = (pos, edge);
                    } else {
                        slot.1 = (pos, edge);
                    }
                }
            }
        }

        // The routing grid, built from the connection points (the
        // seeding rule — a horizontal grid line at every connection
        // point's y on a vertical edge, a vertical grid line at every
        // connection point's x on a horizontal one). The turn lines the
        // routing needs are added by [`Grid::turn_coord`] as the lines
        // are routed.
        let mut grid = Grid::new();
        for ((from, from_edge), (to, to_edge)) in connects.iter().flatten() {
            grid.seed_connection_point(*from_edge, *from);
            grid.seed_connection_point(*to_edge, *to);
        }
        let mut routes: Vec<(u32, LineShape)> = Vec::with_capacity(lines.len());
        // The per-pair travel orientations (the module docs' *No overlap,
        // no crossing*): the orientation is a property of the two endpoint
        // rectangles, not of the line — computed once per rect pair:
        let mut orient_cache: HashMap<(u32, u32), f32> = HashMap::new();
        for (idx, line) in lines.iter().enumerate() {
            let Some(((from, from_edge), (to, to_edge))) = connects[idx] else {
                continue; // a missing endpoint rectangle — the line is skipped
            };
            // The line's rect-pair ordering inputs (the module docs): the
            // pair (ids, low first), the pair's travel orientation, and
            // the perpendicular coordinates of the line's connection
            // points on the lower-id / higher-id rectangle's facing edge:
            let pair = (line.from.min(line.to), line.from.max(line.to));
            let orient = *orient_cache.entry(pair).or_insert_with(|| pair_orient(&by_id, pair));
            let lo_point = if line.from == pair.0 { from } else { to };
            let hi_point = if line.from == pair.0 { to } else { from };
            let (p_a, p_b) = if from_edge <= 1 {
                (lo_point.y, hi_point.y)
            } else {
                (lo_point.x, hi_point.x)
            };
            let (points, dashed) = grid.route(from, to, from_edge, to_edge, pair, orient, p_a, p_b);
            routes.push((line.id, LineShape { points, dashed }));
        }
        routes.sort_by_key(|(id, _)| *id);
        Self { routes }
    }

    /// `line`'s on-screen points — the polyline the render and hit-test
    /// code draw (first point = the `from` connection, last = the `to`
    /// connection) — or `None` if either endpoint rectangle is missing
    /// from the snapshot.
    pub(crate) fn shape_of(&self, line: &Line) -> Option<LineShape> {
        let idx = self
            .routes
            .binary_search_by(|(id, _)| id.cmp(&line.id))
            .ok()
            .map(|i| &self.routes[i].1)?;
        Some(idx.clone())
    }

    /// The Line tool's preview shape: the route of a candidate line
    /// between the rectangles `from` / `to` that **counts itself in the
    /// spacing** — the candidate is appended to `lines` before the
    /// router is built (with the sentinel id `u32::MAX`: line ids count
    /// up from 1 — `AddState::next_line_id` — so the candidate cannot
    /// collide with a placed line's id in the sort order), so the
    /// preview shows the slot the line will have once placed. The
    /// candidate's color is irrelevant to the routing (`DEFAULT_COLOR`
    /// stands in). `None` if either endpoint rectangle is missing from
    /// `squares`.
    pub(crate) fn preview_shape(
        squares: &[Rectangle],
        lines: &[Line],
        from: u32,
        to: u32,
    ) -> Option<LineShape> {
        let candidate = Line {
            id: u32::MAX,
            from,
            to,
            color: DEFAULT_COLOR,
        };
        let mut all = lines.to_vec();
        all.push(candidate);
        Self::new(squares, &all).shape_of(&candidate)
    }
}

/// The edge of the line's rectangle `a` the line meets, and the other
/// rectangle `c`'s key along that edge — `c.center.y` on a vertical
/// edge, `c.center.x` on a horizontal one (the occupant ordering): the
/// edge facing `c`'s center along the **dominant** center-to-center
/// axis (left/right when the centers differ more along x — a tie goes
/// to x — top/bottom otherwise), so the segment leaving `a` is
/// perpendicular to it.
fn facing_edge_and_key(a: &Rectangle, c: &Rectangle) -> (usize, f32) {
    let dx = c.center.x - a.center.x;
    let dy = c.center.y - a.center.y;
    if dx.abs() >= dy.abs() {
        (if dx >= 0.0 { 1 } else { 0 }, c.center.y)
    } else {
        (if dy >= 0.0 { 3 } else { 2 }, c.center.x)
    }
}

/// The pair's travel orientation (the module docs' *No overlap, no
/// crossing*): the sign of the higher-id rectangle's facing-edge
/// coordinate minus the lower-id rectangle's, along the turn axis — the
/// direction a line from the lower-id to the higher-id rectangle
/// travels along that axis. ±1, except 0 when the two facing edges
/// coincide (the degenerate gap — the turn order is then free):
fn pair_orient(by_id: &[&Rectangle], pair: (u32, u32)) -> f32 {
    let find = |id: u32| by_id.binary_search_by(|s| s.id.cmp(&id)).map(|i| by_id[i]);
    let (Ok(lo), Ok(hi)) = (find(pair.0), find(pair.1)) else {
        return 0.0; // an endpoint rectangle is missing — the line is skipped
    };
    let (e_lo, _) = facing_edge_and_key(lo, hi);
    let (e_hi, _) = facing_edge_and_key(hi, lo);
    (edge_coord_along_turn_axis(hi, e_hi) - edge_coord_along_turn_axis(lo, e_lo)).signum()
}

/// A rectangle's facing-edge coordinate along the turn axis — the x of a
/// vertical edge (0 = left, 1 = right), the y of a horizontal one
/// (2 = top, 3 = bottom): the coordinate the pair's orientation
/// compares (see [`pair_orient`]):
fn edge_coord_along_turn_axis(a: &Rectangle, edge: usize) -> f32 {
    let p = position_on_edge(a, edge, 0.5);
    if edge <= 1 {
        p.x
    } else {
        p.y
    }
}

/// A point `fraction` of the way along a square's edge — `0.0` at the
/// edge's start (top for a vertical edge, left for a horizontal one),
/// `1.0` at its end — the slot position of a line on the edge (the
/// point-of-edge math of [`LineRouter::new`]):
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

/// The routing grid — two sorted, de-duplicated coordinate lists (the
/// vertical grid lines `xs` — constant x — and the horizontal ones
/// `ys` — constant y), seeded from the connection points, plus the
/// occupancy: the exclusive-resource bookkeeping that makes overlap and
/// proper crossing of *chosen* travel impossible. Every occupied
/// stretch of a grid line is marked used by the line that runs through
/// it; a line's turn travel is placed only where the occupancy says it
/// is free. The stretches are tracked as exact intervals per grid line,
/// keyed by the grid line's coordinate (not by an index — grid lines
/// are inserted while the lines are routed, and a coordinate key never
/// shifts): two lines can then never share a location on a turn line.
/// The grid crossings the routed lines have touched are tracked the same
/// way ([`Grid::touched_crossings`]): at most one line touches any of
/// them.
struct Grid {
    /// The vertical grid lines (constant x), sorted and de-duplicated
    /// within [`EPS`]: seeded from the connection points on horizontal
    /// rectangle edges (2 = top, 3 = bottom), grown by the turn-line
    /// refinement.
    xs: Vec<f32>,
    /// The horizontal grid lines (constant y), sorted and de-duplicated
    /// within [`EPS`]: seeded from the connection points on vertical
    /// rectangle edges (0 = left, 1 = right), grown by the turn-line
    /// refinement.
    ys: Vec<f32>,
    /// Occupied stretches — key `(axis, coord_bits)`: `axis` 0 = a
    /// vertical grid line (constant x = the coordinate), 1 = a
    /// horizontal one (constant y); `coord_bits` is the bit pattern of
    /// the grid line the coordinate belongs to — its cluster
    /// representative within [`EPS`] ([`Grid::grid_coord`]), so a
    /// stretch recorded at a raw connection-point coordinate is visible
    /// to the lookups at the grid line it clustered into. The value is
    /// the list of occupied stretches `(start, end)` in world
    /// coordinates along the grid line (a forced travel's whole span or
    /// a turn travel's span).
    stretches: HashMap<(u8, u32), Vec<(f32, f32)>>,
    /// The per-rect-pair ordering state — key `(lo_id, hi_id)` (the
    /// pair's two endpoint rectangle ids, low first): the value is the
    /// `(turn, p_a, p_b)` of the pair's most recently routed line — its
    /// turn coordinate and the perpendicular coordinates of its
    /// connection points on the lower-id / higher-id rectangle's facing
    /// edge. The state keeps each pair's turn lines ordered like their
    /// connection points (see the module docs' *No overlap, no
    /// crossing*): each new line of the pair compares its own connection
    /// points against the pair's last line, derives the arrangement
    /// sign and orders its turn candidates accordingly.
    pair_state: HashMap<(u32, u32), (f32, f32, f32)>,
    /// The turn coordinates of the routed lines — key `(axis, coord_bits)`
    /// (`axis` 0 = a vertical grid line, constant x; 1 = a horizontal one,
    /// constant y; `coord_bits` = the turn coordinate's bit pattern).
    /// **Exclusive**: each line's turn travel is placed on a grid line no
    /// other line turns on. Two lines sharing one turn coordinate is
    /// occupancy-legal while their travels along it are span-disjoint — but
    /// the shared coordinate collapses the ordering degrees of freedom the
    /// per-pair rule needs (see the module docs' *No overlap, no
    /// crossing*): a later line whose rule demands a turn on the far side
    /// of the shared coordinate then has no room, and its crossing becomes
    /// forced. Exclusive turn coordinates keep every line's ordering room
    /// intact.
    turn_coords: HashSet<(u8, u32)>,
    /// The grid crossings the routed lines have touched — key
    /// `(x_bits, y_bits)`: the bit patterns of a vertical grid line's x
    /// and a horizontal grid line's y, both at their cluster
    /// representatives within [`EPS`] ([`Grid::grid_coord`] — the same
    /// canonicalization the occupancy keys use). **At most one line per
    /// crossing** (the user requirement — the module docs' *One line per
    /// grid crossing*): every line's resolved path records the crossings
    /// it passes through ([`Grid::record_touches`]), and a line's turn
    /// travel is placed only where none of its crossings is already owned
    /// ([`Grid::travel_touches_owned`]).
    touched_crossings: HashSet<(u32, u32)>,
}

impl Grid {
    fn new() -> Self {
        Self {
            xs: Vec::new(),
            ys: Vec::new(),
            stretches: HashMap::new(),
            pair_state: HashMap::new(),
            turn_coords: HashSet::new(),
            touched_crossings: HashSet::new(),
        }
    }

    /// Seed the grid from a connection point (the seeding rule): a
    /// connection point on a *vertical* edge (0 = left, 1 = right) puts
    /// a horizontal grid line (constant y) at its y — the line's travel
    /// off that edge runs along it; a connection point on a *horizontal*
    /// edge (2 = top, 3 = bottom) puts a vertical grid line (constant
    /// x) at its x.
    fn seed_connection_point(&mut self, edge: usize, p: egui::Pos2) {
        if edge <= 1 {
            Self::insert_sorted(&mut self.ys, p.y);
        } else {
            Self::insert_sorted(&mut self.xs, p.x);
        }
    }

    /// Insert `v` into the sorted, de-duplicated coordinate list
    /// `coords`: a coordinate within [`EPS`] of an existing one *is*
    /// that grid line (the list keeps the first of each cluster), so
    /// near-duplicate connection points never produce a degenerate grid
    /// line pair.
    fn insert_sorted(coords: &mut Vec<f32>, v: f32) {
        let i = coords.partition_point(|c| *c < v);
        if i > 0 && (v - coords[i - 1]).abs() <= EPS {
            return; // the grid line already exists (just below)
        }
        if i < coords.len() && (coords[i] - v).abs() <= EPS {
            return; // the grid line already exists (just above)
        }
        coords.insert(i, v);
    }

    /// The grid-line coordinates on one axis: `axis` 0 = the vertical
    /// grid lines (constant x), 1 = the horizontal ones (constant y).
    fn grid_lines(&self, axis: u8) -> &[f32] {
        if axis == 0 {
            &self.xs
        } else {
            &self.ys
        }
    }

    /// The grid line `v` belongs to on `axis` — the cluster
    /// representative within [`EPS`] (`insert_sorted` keeps the first of
    /// each cluster). The occupancy and crossing bookkeeping keys at
    /// representatives: a stretch recorded at a connection-point
    /// coordinate that deduped into a cluster must be visible to the
    /// lookups at the cluster's grid line (`stretch_free` /
    /// `crosses_occupied` / `travel_touches_owned` query *grid-line*
    /// coordinates), or the two near-duplicate coordinates would hide
    /// each other's occupancy. Returns `v` itself when no grid line is
    /// within `EPS` (cannot happen for the seeded connection-point
    /// coordinates — seeding put them in the lists — but keeps the
    /// function total).
    fn grid_coord(&self, axis: u8, v: f32) -> f32 {
        let coords = self.grid_lines(axis);
        let i = coords.partition_point(|c| *c < v);
        if i > 0 && (v - coords[i - 1]).abs() <= EPS {
            return coords[i - 1];
        }
        if i < coords.len() && (coords[i] - v).abs() <= EPS {
            return coords[i];
        }
        v
    }

    /// Whether the stretch `[a, b]` (world coordinates, `a <= b`) along
    /// the grid line `coord` (axis `axis`) is free — no occupied
    /// stretch on that grid line overlaps it (stretch ends touching at
    /// a single point do not overlap).
    fn stretch_free(&self, axis: u8, coord: f32, a: f32, b: f32) -> bool {
        self.stretches
            .get(&(axis, coord.to_bits()))
            .is_none_or(|occupied| !occupied.iter().any(|&(o0, o1)| o0 < b && a < o1))
    }

    /// Whether a travel along the grid line `coord` (axis `axis`)
    /// spanning `span` properly crosses an occupied stretch: the travel
    /// crosses every perpendicular grid line whose coordinate lies
    /// strictly inside `span` — at a point another line's travel runs
    /// through, that would be a visible "+" crossing, so the travel is
    /// only free where none of those occupied stretches covers `coord`.
    fn crosses_occupied(&self, axis: u8, coord: f32, span: (f32, f32)) -> bool {
        let perp: u8 = 1 - axis;
        // The grid lines the travel crosses are the *other* axis's:
        self.grid_lines(perp)
            .iter()
            .copied()
            .any(|p| {
                p > span.0
                    && p < span.1
                    && self
                        .stretches
                        .get(&(perp, p.to_bits()))
                        .is_some_and(|occupied| occupied.iter().any(|&(o0, o1)| o0 < coord && coord < o1))
            })
    }

    /// Mark the stretch `[a, b]` along the grid line `coord` (axis
    /// `axis`) as used. The key is the grid line `coord` belongs to
    /// ([`Grid::grid_coord`] — the cluster representative within
    /// [`EPS`]), so a stretch recorded at a raw connection-point
    /// coordinate is visible to the lookups at the grid line it
    /// clustered into.
    fn occupy_stretch(&mut self, axis: u8, coord: f32, a: f32, b: f32) {
        let coord = self.grid_coord(axis, coord);
        self.stretches
            .entry((axis, coord.to_bits()))
            .or_default()
            .push((a.min(b), a.max(b)));
    }

    /// Whether a travel that would turn on the grid line `c` (axis
    /// `axis`) between the connection points `from` and `to` touches a
    /// grid crossing an earlier line already touched (the user
    /// requirement: at most one line per grid crossing — the module
    /// docs' *One line per grid crossing*). The travel's crossings: the
    /// two forced rows (V→V: the connection points' y's) or columns
    /// (H→H: the mirror image) through the connection points, from the
    /// connection point out to the turn line, crossed with the grid lines
    /// of the other axis, and the turn line's own travel span crossed
    /// with the perpendicular grid lines — endpoints included (a bend
    /// point is a crossing the travel touches):
    fn travel_touches_owned(&self, axis: u8, c: f32, from: egui::Pos2, to: egui::Pos2) -> bool {
        // Every key is looked up at its grid-line cluster representative
        // (`grid_coord`) — the same canonicalization `record_touches`
        // applied when recording — so a connection-point coordinate that
        // deduped into a cluster still finds its owned crossings:
        let c = self.grid_coord(axis, c);
        if axis == 0 {
            // V→V: the forced rows y = from.y / to.y run from the
            // connection points' x out to the turn column c, and the turn
            // column c runs between the rows:
            let from_y = self.grid_coord(1, from.y).to_bits();
            let to_y = self.grid_coord(1, to.y).to_bits();
            let dep = (from.x.min(c), from.x.max(c));
            let arr = (to.x.min(c), to.x.max(c));
            let span = (from.y.min(to.y), from.y.max(to.y));
            self.xs.iter().any(|&x| {
                (dep.0 <= x && x <= dep.1
                    && self.touched_crossings.contains(&(x.to_bits(), from_y)))
                    || (arr.0 <= x && x <= arr.1
                        && self.touched_crossings.contains(&(x.to_bits(), to_y)))
            }) || self.ys.iter().any(|&y| {
                span.0 <= y && y <= span.1 && self.touched_crossings.contains(&(c.to_bits(), y.to_bits()))
            })
        } else {
            // H→H (the mirror image): the forced columns x = from.x /
            // to.x run from the connection points' y out to the turn row
            // c, and the turn row c runs between the columns:
            let from_x = self.grid_coord(0, from.x).to_bits();
            let to_x = self.grid_coord(0, to.x).to_bits();
            let dep = (from.y.min(c), from.y.max(c));
            let arr = (to.y.min(c), to.y.max(c));
            let span = (from.x.min(to.x), from.x.max(to.x));
            self.ys.iter().any(|&y| {
                (dep.0 <= y && y <= dep.1
                    && self.touched_crossings.contains(&(from_x, y.to_bits())))
                    || (arr.0 <= y && y <= arr.1
                        && self.touched_crossings.contains(&(to_x, y.to_bits())))
            }) || self.xs.iter().any(|&x| {
                span.0 <= x && x <= span.1 && self.touched_crossings.contains(&(x.to_bits(), c.to_bits()))
            })
        }
    }

    /// Record the grid crossings the resolved polyline touches (the user
    /// requirement: at most one line per grid crossing — the module docs'
    /// *One line per grid crossing*): a horizontal segment at row `y`
    /// records the crossing `(x, y)` for every vertical grid line `x`
    /// within its span, a vertical segment at column `x` records `(x, y)`
    /// for every horizontal grid line `y` within its span (endpoints
    /// included — a bend point is a crossing the travel touches). The
    /// first line to touch a crossing owns it: later lines' turn travels
    /// keep away from it ([`Grid::travel_touches_owned`]). The forced
    /// touches — the rows or columns through a line's connection points —
    /// are geometry: recorded like any other touch, so later lines keep
    /// away from them too (the accepted forced-overlap class).
    fn record_touches(&mut self, points: &[egui::Pos2]) {
        for pair in points.windows(2) {
            let (a, b) = (pair[0], pair[1]);
            if (a.y - b.y).abs() <= EPS {
                // Horizontal segment at row a.y, x span [min, max]:
                let (x0, x1) = (a.x.min(b.x), a.x.max(b.x));
                // The row is keyed at its grid-line cluster representative
                // (`grid_coord` — the same canonicalization
                // `travel_touches_owned` applies when looking up):
                let row = self.grid_coord(1, a.y).to_bits();
                for &x in &self.xs {
                    if x0 <= x && x <= x1 {
                        self.touched_crossings.insert((x.to_bits(), row));
                    }
                }
            }
            if (a.x - b.x).abs() <= EPS {
                // Vertical segment at column a.x, y span [min, max]:
                let (y0, y1) = (a.y.min(b.y), a.y.max(b.y));
                // The column is keyed at its grid-line cluster representative
                // (`grid_coord` — the same canonicalization
                // `travel_touches_owned` applies when looking up):
                let col = self.grid_coord(0, a.x).to_bits();
                for &y in &self.ys {
                    if y0 <= y && y <= y1 {
                        self.touched_crossings.insert((col, y.to_bits()));
                    }
                }
            }
        }
    }

    /// Route one line: the polyline from its `from` connection point to
    /// its `to` connection point, following the grid (see the module
    /// docs) — or the straight dashed fallback when grid routing is
    /// impossible (the empty stub band, or a failed grid-line insert —
    /// the module docs' *Minimum stub, dashed fallback*). The facing
    /// rule gives both endpoints the same
    /// edge family (the rule is symmetric between the two rectangles),
    /// so the line is either V→V — both connection points on vertical
    /// edges, the travel a horizontal row, a vertical turn line, a
    /// horizontal row — or H→H (the mirror image). The occupancy grows
    /// monotonically as the lines are routed in id order: every travel
    /// stretch the line takes is recorded once its polyline is resolved,
    /// and so are the grid crossings its travel touches ([`Grid::
    /// record_touches`]): at most one line touches any grid crossing. The
    /// dashed fallback line is exempt — nothing is recorded for it.
    ///
    /// Returns the resolved points and whether the line is the dashed
    /// fallback.
    fn route(
        &mut self,
        from: egui::Pos2,
        to: egui::Pos2,
        from_edge: usize,
        to_edge: usize,
        pair: (u32, u32),
        orient: f32,
        p_a: f32,
        p_b: f32,
    ) -> (Vec<egui::Pos2>, bool) {
        // The facing rule is symmetric between the two rectangles — both
        // endpoints of a line always sit on edges of the same family (the
        // rule compares the same |dx| / |dy| for both ends), so the edge
        // family below is decided by `from_edge` alone:
        debug_assert_eq!(
            from_edge <= 1,
            to_edge <= 1,
            "the facing rule gives both endpoints of a line the same edge family"
        );
        // The direct case: the two connection points already share a row
        // or a column — the line is the segment between them (the
        // shortest path either way; it still touches both rectangles at
        // 90°). The tolerance is the grid's [`EPS`] — the same one
        // `insert_sorted` clusters grid lines within — so connection
        // points the grid already treats as one line route direct instead
        // of through the turn machinery (which would otherwise build a
        // polyline with a near-degenerate segment between the two
        // near-duplicate coordinates).
        if (from.x - to.x).abs() <= EPS || (from.y - to.y).abs() <= EPS {
            let points = vec![from, to];
            self.record_touches(&points);
            return (points, false);
        }
        // The turn coordinate's gap and the travel the line will run
        // along the turn line: a V→V line turns on a vertical grid line
        // (constant x) whose gap is the open interval between the two
        // facing edges' x's, its span the connection points' y range;
        // an H→H line mirrors this (the facing edges always face each
        // other — the facing rule gives the two endpoints edges of
        // opposite departure direction, except when the two rectangles'
        // centers coincide, which makes the gap degenerate).
        let (axis, lo, hi, span) = if from_edge <= 1 {
            (
                0u8,
                from.x.min(to.x),
                from.x.max(to.x),
                (from.y.min(to.y), from.y.max(to.y)),
            )
        } else {
            (
                1u8,
                from.y.min(to.y),
                from.y.max(to.y),
                (from.x.min(to.x), from.x.max(to.x)),
            )
        };
        // The minimum-stub rule (the module docs' *Minimum stub, dashed
        // fallback*): the travel from each connection point to the line's
        // first 90° bend must be at least `MIN_STUB` — the turn
        // coordinate must sit in the stub band `[lo + MIN_STUB, hi -
        // MIN_STUB]` (the connection points sit on the facing edges at
        // `lo` / `hi`, so a turn in the band keeps both ends' stubs at
        // least `MIN_STUB`). The band is empty exactly when the gap
        // between the facing edges is narrower than `2 * MIN_STUB` — no
        // turn position can satisfy the rule then, and grid routing is
        // impossible:
        let band_lo = lo + MIN_STUB;
        let band_hi = hi - MIN_STUB;
        if band_lo > band_hi {
            // The dashed fallback: the straight segment between the two
            // connection points — no bends, not grid-following. The line
            // is exempt from the grid's invariants: nothing is recorded
            // for it, so it never affects other lines' routing.
            return (vec![from, to], true);
        }
        // The pair's effective ordering key for this line (see the
        // module docs): None when the turn order is free (the pair's
        // first line, or an interleaved arrangement), Some((last_turn,
        // kd_eff)) otherwise — the pair's last turn coordinate and the
        // effective key direction the candidates are ordered by:
        let key = self.pair_order_key(pair, orient, p_a, p_b);
        let Some(turn) = self.turn_coord(axis, band_lo, band_hi, span, key, from, to) else {
            // The dashed fallback — grid routing failed: the only
            // `None`s left for `turn_coord` here (the empty stub band
            // was handled above) are the insert path's two failures —
            // the pair key excludes every sub-gap's midpoint (no
            // placement on the side the order rule demands), or the
            // chosen placement coincides with an existing grid line
            // within `EPS`. The straight segment between the two
            // connection points is what connects them then — but it is
            // generally *diagonal* (the direct case above already took
            // the axis-aligned ones), so it is flagged dashed like the
            // empty-band fallback: not grid-following, exempt from the
            // grid's invariants (nothing recorded — a diagonal segment
            // records no axis-aligned touches anyway), so it never
            // affects other lines' routing.
            return (vec![from, to], true);
        };
        // This line becomes the pair's ordering anchor — the next line
        // of the pair compares its own connection points against this
        // line's (the module docs): the pair's turn lines come out
        // ordered like their connection points, so their travel cannot
        // cross. The turn coordinate is this line's exclusive grid line —
        // no later line turns on it (`turn_coords`):
        self.pair_state.insert(pair, (turn, p_a, p_b));
        self.turn_coords.insert((axis, turn.to_bits()));
        // The turn travel and the forced travel (the row or column
        // through the connection points) — every stretch the line takes,
        // recorded for the lines routed after it:
        let (turn_a, turn_b) = span;
        self.occupy_stretch(axis, turn, turn_a, turn_b);
        let points = if axis == 0 {
            // V→V: the forced travel runs along the rows through the
            // connection points (from the edge out to the turn line):
            self.occupy_stretch(1, from.y, from.x.min(turn), from.x.max(turn));
            self.occupy_stretch(1, to.y, turn.min(to.x), turn.max(to.x));
            vec![from, egui::pos2(turn, from.y), egui::pos2(turn, to.y), to]
        } else {
            // H→H (the mirror image): the forced travel runs along the
            // columns through the connection points:
            self.occupy_stretch(0, from.x, from.y.min(turn), from.y.max(turn));
            self.occupy_stretch(0, to.x, turn.min(to.y), turn.max(to.y));
            vec![from, egui::pos2(from.x, turn), egui::pos2(to.x, turn), to]
        };
        // The grid crossings this line's travel touches — recorded for
        // the lines routed after it (at most one line per grid crossing,
        // see the module docs' *One line per grid crossing*):
        self.record_touches(&points);
        (points, false)
    }

    /// The pair's effective ordering key for the line being routed (the
    /// module docs' *No overlap, no crossing*): `None` when the turn
    /// order is free — the pair has no routed line yet, or this line's
    /// connection points interleave the pair's last line's on the facing
    /// edges (the arrangement sign `s` is 0) — otherwise `Some((k, kd))`:
    /// the pair's last turn coordinate `k` and the effective key
    /// direction `kd = orient * s`. The rule the key enforces: the
    /// crossing-free turn order of the pair's lines `i < j` (id =
    /// routing order) is `sign(T_i - T_j) = orient * s_ij`; the
    /// candidate order places each new turn on the side of the pair's
    /// last turn the rule demands (`sign(T_new - T_last) = -kd`), and
    /// the arrangement signs are one-sided, so the adjacent rules chain
    /// transitively to every pair of the pair's lines.
    fn pair_order_key(
        &self,
        pair: (u32, u32),
        orient: f32,
        p_a: f32,
        p_b: f32,
    ) -> Option<(f32, f32)> {
        let Some(&(last_turn, last_p_a, last_p_b)) = self.pair_state.get(&pair) else {
            return None; // the pair's first line — the order is free
        };
        // The arrangement sign `s` of this line against the pair's last
        // line (the module docs' rule): +1 when this line's departure
        // point on the lower-id rectangle sits before the last line's
        // arrival point on the higher-id one ("ddaa"), −1 when this
        // line's arrival point sits before the last line's departure
        // point ("aadd"), 0 when the two lines' connection points
        // interleave (the order is free):
        let s = if p_a < last_p_b {
            1.0
        } else if p_b < last_p_a {
            -1.0
        } else {
            0.0
        };
        let kd = orient * s;
        (kd != 0.0).then_some((last_turn, kd))
    }

    /// The turn coordinate for a line whose travel needs one: the
    /// minimum-stub rule restricts the turn line to the stub band `[band_lo,
    /// band_hi]` (the module docs' *Minimum stub, dashed fallback* — the
    /// travel from each connection point to the first 90° bend must be at
    /// least [`MIN_STUB`]), and `span` is the travel the line will run
    /// along the turn line (the coordinate range perpendicular to it).
    /// `key` is the pair's effective ordering key for this line (see
    /// [`Grid::pair_order_key`]): the pair's last turn coordinate and the
    /// effective key direction; `from` / `to` are the line's connection
    /// points (the touch check needs them — see
    /// [`Grid::travel_touches_owned`]). The placement prefers the grid
    /// lines in the band that the occupancy leaves free for this line's
    /// travel (no stretch overlap, no proper crossing) and whose travel
    /// touches no grid crossing an earlier line already touched (the
    /// one-line-per-crossing rule — the module docs' *One line per grid
    /// crossing*), ordered by the key — on the side of the key *opposite*
    /// the key direction first (the side the routing order moves to
    /// next; the closest to the key first), then the key's own grid line,
    /// then the ones along the key direction (the closest to the key
    /// first) — so the pair's turn lines stay ordered like their
    /// connection points, and their travel cannot cross; with no key (the
    /// order is free), the grid lines nearest the band's midpoint come
    /// first (ties by coordinate) — the most even placement first. When
    /// none can carry it, the grid gains a new line, placed evenly within
    /// the band. Returns `None` for an empty band (`band_hi <
    /// band_lo` — the minimum-stub rule cannot be met) or when the
    /// insert path finds no placement ([`Grid::insert_turn_coord`]: the
    /// pair key excludes every sub-gap, or the placement coincides with
    /// an existing grid line) — the caller resolves both with the
    /// dashed fallback.
    fn turn_coord(
        &mut self,
        axis: u8,
        band_lo: f32,
        band_hi: f32,
        span: (f32, f32),
        key: Option<(f32, f32)>,
        from: egui::Pos2,
        to: egui::Pos2,
    ) -> Option<f32> {
        if band_hi < band_lo {
            return None;
        }
        // The candidates: the grid lines on the turn axis inside the stub
        // band, ordered by the pair's effective ordering key (see the
        // module docs):
        let mid = (band_lo + band_hi) / 2.0;
        let mut candidates: Vec<f32> = self
            .grid_lines(axis)
            .iter()
            .copied()
            .filter(|&c| c >= band_lo && c <= band_hi)
            .collect();
        candidates.sort_by(|a, b| match key {
            None => (a - mid).abs().total_cmp(&(b - mid).abs()).then(a.total_cmp(b)),
            Some((k, kd)) => {
                let (ra, rb) = (Self::key_rank(*a, k, kd), Self::key_rank(*b, k, kd));
                ra.cmp(&rb).then_with(|| match ra {
                    // Opposite the key's travel direction (rank 0): the
                    // closest to the key first; same direction as it
                    // (rank 2): the closest to the key first; at the
                    // key (rank 1): the one grid line (de-duplicated
                    // within `EPS`). Within a rank the `kd * c` order
                    // is the coordinate order seen from the key's travel
                    // side — rank 0 descends in it (the closest below a
                    // `kd` = +1 key first), rank 2 ascends (±1
                    // multiplications are exact).
                    0 => (kd * b).total_cmp(&(kd * a)),
                    2 => (kd * a).total_cmp(&(kd * b)),
                    _ => std::cmp::Ordering::Equal,
                })
            }
        });
        // The first candidate the occupancy leaves free for this line's
        // travel — and that no other line turned on (the turn coordinates
        // are exclusive, see [`Grid::turn_coords`]) and whose travel
        // touches no grid crossing an earlier line already touched (at
        // most one line per grid crossing, see the module docs' *One line
        // per grid crossing*):
        for &c in &candidates {
            if !self.turn_coords.contains(&(axis, c.to_bits()))
                && self.stretch_free(axis, c, span.0, span.1)
                && !self.crosses_occupied(axis, c, span)
                && !self.travel_touches_owned(axis, c, from, to)
            {
                return Some(c);
            }
        }
        // No grid line in the band can carry the travel without overlap
        // or crossing — the grid gains one, evenly spaced within the
        // band:
        self.insert_turn_coord(axis, band_lo, band_hi, span, key)
    }

    /// The ordering rank of a candidate turn coordinate `c` relative to
    /// the last line's turn key `k`, seen from the key's travel direction
    /// `kd` (see the module docs): `0` = opposite the key's travel
    /// direction (a `kd` = +1 key: below the key; a `kd` = −1 key:
    /// above it) — the side the routing order moves to next, `1` = at
    /// the key (within [`EPS`]), `2` = along the key's travel direction
    /// — the ranks order the candidates opposite-key-first, then at-key,
    /// then along-key.
    fn key_rank(c: f32, k: f32, kd: f32) -> u8 {
        let d = kd * (c - k);
        if d.abs() <= EPS {
            1
        } else if d < 0.0 {
            0 // opposite the key's travel direction
        } else {
            2 // along the key's travel direction
        }
    }

    /// Add a grid line to the turn axis, placed evenly within the stub
    /// band `[band_lo, band_hi]` (the module docs' *Minimum stub, dashed
    /// fallback*): midway between the existing grid lines (the band's
    /// edges count as the outermost positions), the widest sub-gap
    /// first, ties to the left — so a run of lines sharing one band comes
    /// out evenly spread along it. When the last line's turn key `key`
    /// sits inside the band, only the sub-gaps whose midpoint is on the
    /// side of the key *opposite* its travel direction qualify (a `kd` =
    /// +1 key: at or below it; a `kd` = −1 key: at or above it — see
    /// the module docs): the new turn line continues the ordering the
    /// key started, so the turn lines never come out in an order their
    /// lines' travel would cross in. Among the qualifying sub-gaps, a
    /// placement whose travel does not cross an occupied stretch is
    /// preferred over one that does (the widest crossing-free sub-gap —
    /// the same feasibility the candidate loop applies to the seeded grid
    /// lines), so a new line only crosses another line's travel when no
    /// placement avoids it. Returns the new coordinate, or `None` when
    /// no sub-gap qualifies (the pair key excludes every midpoint) or
    /// the chosen placement coincides with an existing grid line (the
    /// caller then falls back to the dashed segment).
    fn insert_turn_coord(
        &mut self,
        axis: u8,
        band_lo: f32,
        band_hi: f32,
        span: (f32, f32),
        key: Option<(f32, f32)>,
    ) -> Option<f32> {
        // The positions: the band's edges plus the grid lines strictly
        // inside it, in order:
        let mut positions: Vec<f32> = self
            .grid_lines(axis)
            .iter()
            .copied()
            .filter(|&c| c > band_lo && c < band_hi)
            .collect();
        positions.push(band_hi);
        // The widest gap between consecutive positions (ties keep the
        // leftmost — the first widest in the scan), restricted to the
        // sub-gaps whose midpoint is on the side of the key opposite its
        // travel direction when the key sits inside the gap; among the
        // qualifying sub-gaps, the widest whose midpoint travel does not
        // cross an occupied stretch is preferred (ties keep the first in
        // the scan):
        let mut best: Option<(f32, f32)> = None;
        let mut best_free: Option<(f32, f32)> = None;
        let mut prev = band_lo;
        for &p in &positions {
            let qualifies = key.is_none_or(|(k, kd)| {
                !(k > band_lo && k < band_hi) || kd * ((p + prev) / 2.0 - k) <= 0.0
            });
            if qualifies {
                if best.is_none_or(|(b0, b1)| p - prev > b1 - b0) {
                    best = Some((prev, p));
                }
                let mid = (p + prev) / 2.0;
                if !self.crosses_occupied(axis, mid, span)
                    && best_free.is_none_or(|(b0, b1)| p - prev > b1 - b0)
                {
                    best_free = Some((prev, p));
                }
            }
            prev = p;
        }
        let (s, e) = best_free.or(best)?;
        let mid = (s + e) / 2.0;
        let coords = if axis == 0 {
            &mut self.xs
        } else {
            &mut self.ys
        };
        let before = coords.len();
        Self::insert_sorted(coords, mid);
        (coords.len() > before).then_some(mid)
    }
}

/// The on-screen shape of a line — the polyline its [`LineRouter`]
/// resolved: the connection points first and last, the 90° bends in
/// between (the travel follows the routing grid — see the module docs).
#[derive(Clone, Debug)]
pub(crate) struct LineShape {
    /// The line's points in order — first = the `from` connection,
    /// last = the `to` connection, middle = the bends.
    pub(crate) points: Vec<egui::Pos2>,
    /// Whether the line is the **dashed fallback** (the module docs' *Minimum
    /// stub, dashed fallback*): grid routing was impossible — either the
    /// gap between the two facing edges is narrower than twice the
    /// minimum stub (so no turn position can keep both ends' stubs at
    /// least [`MIN_STUB`]), or the insert path could not place a new
    /// grid line (the pair key excluded every sub-gap, or the placement
    /// collided with an existing grid line) — so the shape is the
    /// straight segment between the two connection points, with no
    /// bends, not following the grid. The renderer draws
    /// it dashed; the hit test treats it like any other line.
    pub(crate) dashed: bool,
}

#[cfg(test)]
#[path = "../test/routing_tests.rs"]
mod tests;