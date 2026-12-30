//! The A\* search over the candidate grid: the shortest (L1) feasible path
//! as a list of node points, over **(node, incoming direction)** states —
//! the direction state kills the collinear spikes, the Manhattan distance is
//! the admissible heuristic, the total-order heap key makes the expansion
//! deterministic. The cost packs the bend count into the length, the rule-15
//! bundle splits under it and the soft rule-3 violations under that; rule 15
//! is a hard constraint read per bend at its placement and for the goal-tip
//! bend at the terminus ([`rule15_terminus_verdict`]).

use std::cell::RefCell;

use eframe::egui;

use super::consts::{ASTAR_BEND_SCALE, ASTAR_SPLIT_WEIGHT, BEND_VIOLATION_WEIGHT, EPS, MIN_BEND_DIST};
use super::geometry::{DIRS, box_separated, hop_simple_walk, hop_stubs_clear, l1};
use super::grid::{Grid, Key};
use super::obstacles::Obstacles;
use super::rule15::{Rule15Bend, exits_share, rule15_bend_verdict, turn_sign};

/// The A\* scratch buffers, **pooled across searches**: the per-state
/// arrays (`g`, `parent`, `closed`, the cached walk-segment lists
/// `walks` and the walk-prefix bounding boxes `wbbox` — each
/// `4 × nodes` entries) are sized per grid and
/// re-initialized per call, and the grids of the successive combos differ
/// only slightly while the two keeping/weighted phases of one line
/// re-search the same grids — the pool keeps the allocations, so a search
/// resets the arrays in place (fills, no malloc/free churn) instead.
/// `walks` and `wbbox` are the buffers that need **no** reset: an entry
/// is written at its state's expansion and read only there (the hop tests
/// read the expanding state's own list — [`hop_simple_walk`] — and its
/// own prefix box), so a stale entry from an
/// earlier search is never read. The pool grows monotonically to the
/// largest grid a search needed; entries past the current grid are never
/// indexed. Thread-local (the router is single-threaded and the searches
/// never nest — a re-entrant borrow would panic, which cannot happen).
struct Scratch {
    /// The best cost per (node, direction) state.
    g: Vec<f32>,
    /// The parent state per state (the path reconstruction).
    parent: Vec<u32>,
    /// The closed-set flag per state.
    closed: Vec<bool>,
    /// The cached walk segments per expanded state.
    walks: Vec<Vec<(egui::Pos2, egui::Pos2)>>,
    /// The **prefix** walk-segment bounding box per expanded state
    /// (`[x0, y0, x1, y1]`) — the bbox of the walk segments the hop
    /// test's walk loop reads (`walks[st]` **excluding** its last, the
    /// adjacent one), computed at the state's expansion. `[NAN; 4]`
    /// marks a prefix with no segments (trivially clear). The
    /// prefilter of [`box_separated`]: a strictly disjoint box pair
    /// proves no tested segment can touch the hop. Written at a state's
    /// expansion, read only there (the [`Scratch`] docs) — never reset.
    wbbox: Vec<[f32; 4]>,
}

thread_local! {
    static SCRATCH: RefCell<Scratch> = const {
        RefCell::new(Scratch {
            g: Vec::new(),
            parent: Vec::new(),
            closed: Vec::new(),
            walks: Vec::new(),
            wbbox: Vec::new(),
        })
    };
}

/// Rule 15's verdict on the **goal-tip bend** — the verdict analogue of
/// [`super::rule15_bend_verdict`] for the terminus: `(feasible, splits)`. The
/// goal pop places the path's last bend (unless the arrival merges with
/// the last stub, then the path ends straight into the port): the tip
/// bend's after-run is the last stub, read off the bend point
/// immediately (the new rule reads every bend on its own); the pair loop
/// is the one [`super::rule15_bend_verdict`] runs — exempt pairs skipped, an
/// illegal after-bend distance rules the arrival out, a departure
/// (after-distance beyond every coupled spacing — outcome 2) counts as
/// a split. The keeping-first phase of [`super::route_line`] rejects the goal
/// on `splits > 0`; the weighted phase only needs `.0`. Every other
/// bend of the path was already checked when its hop placed it (the
/// placement check in [`astar`]), so the terminus reads only this one.
pub(crate) fn rule15_terminus_verdict(
    goal: egui::Pos2,
    d: usize,
    no_last: usize,
    q_exits: &[(u32, usize); 2],
    q_ports: &[egui::Pos2; 2],
    obs: &Obstacles<'_>,
) -> (bool, usize) {
    if d == no_last ^ 1 {
        return (true, 0); // the arrival merges with the last stub: no tip bend
    }
    let (din, dout) = (DIRS[d], DIRS[no_last ^ 1]);
    let tip = Rule15Bend {
        point: goal,
        horiz: din.1.abs() < EPS,
        sign: turn_sign(din, dout),
        exits: *q_exits,
        ports: *q_ports,
        din,
        dout,
        // The tip bend sits at the walk's far end: `along = len` (any
        // value past every real position) reads it **last** in a frame
        // out of `ports[0]`'s exit (`pos = along`) and **first** in a
        // frame out of `ports[1]`'s exit (`pos = len − along = 0`) —
        // the band clause's walk order, without the (unknown at the goal
        // pop) path length: every other bend's frame position lies
        // strictly between the two. The unit run vectors keep the band
        // read's overlap test inert here (the extents are ~1 long) —
        // the finished path's backstop re-checks the tip with the real
        // segments.
        along: f32::MAX / 4.0,
        len: f32::MAX / 4.0,
    };
    rule15_bend_verdict(&tip, obs.bends, &obs.edge_ports)
}

/// Rule 15 at the **terminus**: may the goal-tip bend stand (the
/// feasibility half of [`rule15_terminus_verdict`])? A no-tip-bend
/// arrival (the last stub's direction) is trivially feasible.
fn rule15_terminus_ok(
    goal: egui::Pos2,
    d: usize,
    no_last: usize,
    q_exits: &[(u32, usize); 2],
    q_ports: &[egui::Pos2; 2],
    obs: &Obstacles<'_>,
) -> bool {
    rule15_terminus_verdict(goal, d, no_last, q_exits, q_ports, obs).0
}

/// A\* from `start` to `goal` over `grid`, obstacles `obs`: the shortest
/// (L1) feasible path as the list of node points, or `None` when the
/// goal is unreachable.
///
/// The search runs over **(node, incoming direction)** states: the
/// state carries the incoming direction, so the expansion never takes
/// the hop back along the line it came in on (no spikes — a path may
/// hop down and back up in the same column, and the merged segment
/// would be shorter than the two hops suggest); `no_first` is applied
/// on the real first hop (the start states' directions are phantoms)
/// and `no_last` on the arrival at the goal (the same spike against
/// the rectangle connections). All hops are clear of the obstacles.
/// The Manhattan distance to the goal is the admissible + consistent
/// heuristic; the heap's total order (state ids include the direction)
/// makes the expansion fully deterministic.
///
/// The cost packs the bend count into the length (see
/// [`super::ASTAR_BEND_SCALE`]): among the equal-length routes the search
/// returns the one with the **fewest bends** (rule 13) — the bends it
/// counts include the two stub-tip corners (the first hop bends at the
/// first tip unless it continues the stub; the hop into the goal bends
/// at the goal's tip unless it merges with the last stub). Under the
/// bends the **bundle splits** are packed (see [`super::ASTAR_SPLIT_WEIGHT`]):
/// a placement that leaves the bundle (rule 15 outcome 2 — its
/// after-distance exceeds every coupled spacing, counted by
/// [`super::rule15_bend_verdict`]) adds the weight, so among the routes that
/// tie on length **and** bend count the one with the **fewest bundle
/// splits** wins — outcome 2 survives only when no bundle-keeping
/// route ties (rule 15's "mandatory" condition, the within-combo half).
/// Under the splits the **soft rule-3** bend-distance violations are
/// packed (see [`super::BEND_VIOLATION_WEIGHT`]): a hop shorter than
/// [`super::MIN_BEND_DIST`] that forms its own segment in the merged path — it
/// turns instead of continuing the run before it, and it does not merge
/// away with one of the two fixed stubs — adds the weight, so among the
/// routes that tie on length, bend count **and** splits the one with
/// fewer rule-3 violations wins. Rule 3 is never a hard constraint: no
/// hop is skipped for being short (rule 7 — the shortest path is the
/// top priority, the constraint only re-orders ties).
///
/// **Rule 15** is a hard constraint read **per bend on its own** — the
/// new rule applies to every bend, "independent of what the line does
/// afterwards": the hop that places a bend (it turns at `p`) checks the
/// bend against the routed lines' bend table right there
/// ([`super::rule15_bend_verdict`]) — the bend's after-run is the run leaving
/// it immediately, its offset the bend point's coordinate on the
/// perpendicular axis, known at the placement — and a violated spacing
/// rules the hop direction out entirely (the edge-pair combo then finds
/// no route and the line moves on to the next combo). The goal pop
/// checks the one bend the hops never placed — the **goal-tip bend**
/// ([`rule15_terminus_ok`]) — and [`super::route_combo`] re-checks the
/// finished merged path with [`super::path_rule15_ok`] as a backstop (it
/// catches the degenerate routes the placement checks never ran on,
/// the start == goal early return).
///
/// Residual: the goal-tip bend is placed at the goal pop, so its split
/// count is **not** in the cost — its feasibility is checked there
/// ([`rule15_terminus_ok`]) and its splits are compared by the
/// cross-combo fewest-split cascade of [`super::route_line`] (the within-combo
/// criterion cannot see a bend the search has not walked to yet). This
/// residual applies to the **weighted** phase (`no_splits == false`)
/// only: the keeping phase rejects every split placement — hop and
/// goal-tip alike — outright.
///
/// `no_splits` selects the **keeping-first phase** of [`super::route_line`]
/// (rule 15 outranks rule 7/13 — "the equal parallel spacing is never
/// relaxed to shorten a route"): every hop whose placement leaves a
/// bundle ([`super::rule15_bend_verdict`]'s splits) and every goal arrival
/// whose tip bend would ([`rule15_terminus_verdict`]) is **skipped** —
/// the search returns the shortest **0-split** route or `None` (the
/// departure is then mandatory: no bundle-keeping route exists for
/// this combo). With `no_splits == false` the search is the weighted
/// one above: the splits ride the cost ([`super::ASTAR_SPLIT_WEIGHT`]) as the
/// within-combo tie-break. The phase split is a **hard constraint**,
/// not a cost re-weighting: the f32 cost already blurs at ~1e6 scale
/// (`ASTAR_BEND_SCALE` 1000 over path lengths), so a split tier big
/// enough to dominate length and bends would have to sit ≥ 1e8 — where
/// the float noise eats the bend/violation tiers below it.
///
/// The per-state scratch buffers (`g`, `parent`, `closed`, `walks`) come
/// from the thread-local pool ([`Scratch`]) — grown to this grid's state
/// count and reset in place, the allocations reused across the successive
/// searches; the search itself is unchanged (the same fills, the same
/// order, the same result).
pub(crate) fn astar(
    grid: &Grid,
    start: usize,
    goal: usize,
    obs: &Obstacles<'_>,
    no_first: usize,
    no_last: usize,
    q_exits: &[(u32, usize); 2],
    q_ports: &[egui::Pos2; 2],
    no_splits: bool,
) -> Option<Vec<egui::Pos2>> {
    #[cfg(test)]
    super::stats::note_astar();
    #[cfg(test)]
    let _timer = super::time::Timer::new(super::time::Bucket::Astar);
    if start == goal {
        return Some(vec![grid.point_of(start)]);
    }
    // The scratch buffers come from the thread-local pool (see
    // [`Scratch`]): grown to this grid's state count, then reset in
    // place — the allocations are reused across the successive searches.
    SCRATCH.with(|cell| {
        let mut sc = cell.borrow_mut();
        let need = grid.passable.len() * 4;
        if sc.g.len() < need {
            sc.g.resize(need, f32::INFINITY);
            sc.parent.resize(need, u32::MAX);
            sc.closed.resize(need, false);
            sc.walks.resize(need, Vec::new());
            sc.wbbox.resize(need, [f32::NAN; 4]);
        }
        sc.g[..need].fill(f32::INFINITY);
        sc.parent[..need].fill(u32::MAX);
        sc.closed[..need].fill(false);
        // `walks` and `wbbox` are not reset — written at a state's
        // expansion, read only there (the [`Scratch`] docs).
        astar_search(
            grid, start, goal, obs, no_first, no_last, q_exits, q_ports, no_splits, &mut sc,
        )
    })
}

/// The search itself, over the pooled scratch buffers (see [`astar`]).
fn astar_search(
    grid: &Grid,
    start: usize,
    goal: usize,
    obs: &Obstacles<'_>,
    no_first: usize,
    no_last: usize,
    q_exits: &[(u32, usize); 2],
    q_ports: &[egui::Pos2; 2],
    no_splits: bool,
    sc: &mut Scratch,
) -> Option<Vec<egui::Pos2>> {
    let Scratch {
        g,
        parent,
        closed,
        walks,
        wbbox,
    } = sc;
    let mut heap = std::collections::BinaryHeap::new();
    // The candidate's same-bundle routed lines — rule 5's exemption: the
    // rule-5 minimum applies only between lines that do not belong to
    // the same bundle (their spacing is rule 15's bundle spacing, they
    // keep rule 4 only: no crossing, no touching). Computed once per
    // search; every hop's obstacle read passes it.
    let mates = obs.bundle_mates(q_exits);
    // The rule-15 table prefiltered to the bends **coupled** with the
    // candidate's exits: [`rule15_pair_spacings`] returns `None` (the
    // pair exempt) for every bend pair whose exits share no
    // `(rectangle, edge)` (the [`exits_share`] read), so a bend outside
    // this table can never change the verdict of a bend placed here —
    // filtering once per search (original table order kept; the verdict
    // is order-invariant anyway: `feasible` a conjunction, `splits` a
    // sum) cannot change any verdict. The goal-tip bend at the goal pops
    // still reads the **full** table ([`rule15_terminus_verdict`]).
    let coupled: Vec<Rule15Bend> = obs
        .bends
        .iter()
        .filter(|b| exits_share(q_exits, &b.exits))
        .cloned()
        .collect();
    // Rule 16 (the search half): the simplicity test of the candidate
    // hops — the two stubs (port → tip) as segments and the cached
    // walk-segment lists of the closed states (filled at the pop, the
    // parent chain fixed by then; the test reads the list, never the
    // chain, so no walk is reconstructed per hop).
    let stub_a_seg = [q_ports[0], grid.point_of(start)];
    let stub_b_seg = [grid.point_of(goal), q_ports[1]];
    let h = |id: usize| l1(grid.point_of(id), grid.point_of(goal)) * ASTAR_BEND_SCALE;
    // The stub lengths at the two ports: the rule-15 table's walk
    // position (`along`) reads from the **port** (the arc length from
    // `ports[0]`), while `g` measures from the start **tip** — the
    // placed bend's position adds the first stub, and the goal-side
    // frame's complement (`len − along`) the last one.
    let stub_a = l1(grid.point_of(start), q_ports[0]);
    let stub_b = l1(grid.point_of(goal), q_ports[1]);
    // The start states: the first hop in any direction but the one that
    // would spike back along the first stub.
    for d in 0..4 {
        if d == no_first {
            continue;
        }
        let s = start * 4 + d;
        g[s] = 0.0_f32;
        heap.push(std::cmp::Reverse(Key(h(start), h(start), s as u32)));
    }
    while let Some(std::cmp::Reverse(Key(_, _, st))) = heap.pop() {
        let st = st as usize;
        let (id, d) = (st / 4, st % 4);
        if closed[st] {
            continue;
        }
        if id == goal && d != no_last {
            // Rule 15 (the terminus): the goal pop places the path's
            // last bend — the goal-tip bend (its after-run is the last
            // stub, unless the arrival merges with it) — checked against
            // the routed lines' table here; every other bend was checked
            // when its hop placed it. The goal tip is a fixed node: an
            // arrival direction that violates the spacing is not
            // accepted; the search goes on with the other goal states
            // (the combo fails when none of them is valid). In the
            // keeping phase a tip bend that would **leave** a bundle
            // (splits > 0 — outcome 2) rules the arrival out too: the
            // route must not depart here.
            let terminus_ok = if no_splits {
                let (ok, splits) =
                    rule15_terminus_verdict(grid.point_of(id), d, no_last, q_exits, q_ports, obs);
                ok && splits == 0
            } else {
                rule15_terminus_ok(grid.point_of(id), d, no_last, q_exits, q_ports, obs)
            };
            if terminus_ok {
                // Reconstruct: walk the parent states back to the start.
                let mut path = vec![grid.point_of(id)];
                let mut cur = st;
                while g[cur] > 0.0 {
                    cur = parent[cur] as usize;
                    path.push(grid.point_of(cur / 4));
                }
                path.reverse();
                return Some(path);
            }
        }
        closed[st] = true;
        let p = grid.point_of(id);
        let first = g[st] == 0.0;
        // Rule 16 (the search half): cache this state's walk segments —
        // the parent chain back to the start state, the segments in
        // walk order. The chain is fixed once the state is closed (the
        // consistent heuristic never improves a closed state), so the
        // list is built **once per expansion** and every candidate hop
        // below reads it — no walk is reconstructed per hop. The last
        // entry ends at `p`, the hop's start point: the adjacency
        // exemption of [`hop_simple`] skips it.
        {
            let mut chain: Vec<egui::Pos2> = Vec::new();
            let mut cur = st;
            chain.push(grid.point_of(cur / 4));
            while g[cur] > 0.0 {
                cur = parent[cur] as usize;
                chain.push(grid.point_of(cur / 4));
            }
            chain.reverse();
            // The pooled entry: cleared and refilled in place, so the
            // inner allocation is reused across searches (the entry is
            // written here at the expansion and read only by this state's
            // hop tests — see the [`Scratch`] docs).
            let w = &mut walks[st];
            w.clear();
            w.extend(chain.windows(2).map(|w| (w[0], w[1])));
            // The prefix bbox for the walk-bbox prefilter of the hop
            // test: the segments [`hop_simple_walk`] tests — `walks[st]`
            // **excluding** its last (the adjacent one ending at `p`) —
            // are exactly the segments spanned by `chain[0..chain.len()
            // - 1]`. A prefix under two points has no tested segment
            // (the walk loop breaks at once — trivially clear): the
            // `[NAN; 4]` sentinel marks it. Written here at the
            // expansion, read only by this state's hop tests (the
            // [`Scratch`] docs) — never reset.
            let prefix = &chain[..chain.len() - 1];
            wbbox[st] = if prefix.len() < 2 {
                [f32::NAN; 4]
            } else {
                let mut bb = [
                    f32::INFINITY,
                    f32::INFINITY,
                    f32::NEG_INFINITY,
                    f32::NEG_INFINITY,
                ];
                for &pt in prefix {
                    bb[0] = bb[0].min(pt.x);
                    bb[1] = bb[1].min(pt.y);
                    bb[2] = bb[2].max(pt.x);
                    bb[3] = bb[3].max(pt.y);
                }
                bb
            };
            #[cfg(test)]
            super::stats::note_expansion(w.len());
        }
        let (xi, yi) = (id % grid.xs.len(), id / grid.xs.len());
        for (d2, &(dx, dy)) in DIRS.iter().enumerate() {
            // No hop back along the line the path came in on (the spike).
            if d2 == d ^ 1 {
                continue;
            }
            // The first hop must not spike back along the first stub:
            // the start states carry phantom incoming directions, so
            // `no_first` cannot ride on the `d ^ 1` rule — it is applied
            // here, on the real first hop (a start state's `g` is 0).
            if g[st] == 0.0 && d2 == no_first {
                continue;
            }
            // Rule 15 (the placement): this hop places a bend at `p`
            // when it turns — and the new rule reads every bend **on its
            // own**, through the run leaving it immediately: the bend's
            // after-run is the `d2` run from `p`, its offset the bend
            // point's coordinate on the perpendicular axis — known the
            // moment the bend is placed. The bend must keep a legal
            // after-bend distance against every coupled bend of the
            // routed lines; a violated spacing rules this hop direction
            // out entirely. The verdict ([`rule15_bend_verdict`]) also
            // counts the bundle splits the placement makes (outcome 2 —
            // the bend leaves the bundle): in the keeping phase
            // (`no_splits`) the split placement is ruled out like the
            // violated one, in the weighted phase it rides the cost
            // ([`ASTAR_SPLIT_WEIGHT`]) so the equal-length equal-bend
            // search prefers the bundle-keeping bend positions.
            let bends_here = if first {
                d2 != no_first ^ 1
            } else {
                d2 != d
            };
            let mut splits_here = 0usize;
            if bends_here {
                let din = if first { DIRS[no_first ^ 1] } else { DIRS[d] };
                let placed = Rule15Bend {
                    point: p,
                    horiz: din.1.abs() < EPS,
                    sign: turn_sign(din, DIRS[d2]),
                    exits: *q_exits,
                    ports: *q_ports,
                    din,
                    dout: DIRS[d2],
                    // The walk position (the table's convention — the
                    // arc length from `ports[0]`'s port): the first
                    // stub plus the walked distance. `len` — only the
                    // goal-side frame's complement reads it — is the
                    // walk's tightest lower bound (the stubs plus the
                    // straight-line remainder): exact when the rest of
                    // the walk is straight, and the band clause's walk
                    // order then reads the placed bend marginally early
                    // at worst. The unit run vectors keep the band
                    // read's overlap test to the bend's immediate
                    // neighbourhood. Both approximations are safe: the
                    // finished path's backstop ([`path_rule15_ok`])
                    // re-checks every bend with the real table.
                    along: stub_a + g[st],
                    len: stub_a + g[st] + stub_b + l1(p, grid.point_of(goal)),
                };
                let (ok, splits) = {
                    #[cfg(test)]
                    let _vt = super::time::Timer::new(super::time::Bucket::Rule15);
                    #[cfg(test)]
                    super::stats::note_rule15();
                    // The coupled-bend prefilter: only bends sharing an
                    // exit with the candidate can be non-exempt (see
                    // [`coupled`]) — the verdict is unchanged.
                    rule15_bend_verdict(&placed, &coupled, &obs.edge_ports)
                };
                if !ok || (no_splits && splits > 0) {
                    continue;
                }
                splits_here = splits;
            }
            // The last *passable* node `k` along the ray in direction d2
            // comes from the grid's run-length table ([`Grid::run_at`]):
            // precomputed once per grid with the reverse-order DP of
            // [`Grid::new`], it is exactly the `k` the old cell-by-cell
            // scan computed (the scan broke at the first out-of-bounds
            // or `!passable` node — the table's definition), read here
            // in O(1) instead of walking the ray. The first blocked node
            // blocks the whole ray beyond it (the hops are collinear and
            // would cross it).
            //
            // The obstacle test runs **once per ray**, not per node: a
            // prefix of a clear segment is clear (the distance to every
            // obstacle only grows when the segment shrinks — the
            // Euclidean rectangle clearance and the segment distances
            // alike), so the clear steps
            // of the ray form a prefix, and
            //
            // 1. the run-length table supplies the last *passable* node
            //    `k` (the grid nodes alone — no obstacle test),
            // 2. one `seg_clear` on the full hop `p → node(k)` settles
            //    the whole ray when it is clear,
            // 3. when it is not, a binary search over the monotone
            //    prefix finds the last **clear** step `m ≤ k`
            //    (`log2(k)` tests instead of `k`).
            //
            // The pushed states — and so the result — are exactly the
            // ones the per-node test pushed.
            let (nx_dir, ny_dir) = (dx as i64, dy as i64);
            let k = grid.run_at(id, d2) as i64; // the last passable step (0 = none)
            // The node of ray step `s` (the ray's origin is step 0).
            let node_at = |s: i64| -> Option<usize> {
                let nx = xi as i64 + nx_dir * s;
                let ny = yi as i64 + ny_dir * s;
                Some((ny as usize) * grid.xs.len() + (nx as usize))
            };
            // The full hop clear? (step 0 is the origin itself — the
            // empty hop, always clear.)
            let m = if k == 0 {
                0
            } else if obs.seg_clear(p, grid.point_of(node_at(k).unwrap()), &mates) {
                k
            } else {
                // Binary search the last clear step of the monotone
                // prefix [0, k]:
                let (mut lo, mut hi) = (0_i64, k);
                while lo < hi {
                    let mid = (lo + hi + 1) / 2;
                    if obs.seg_clear(p, grid.point_of(node_at(mid).unwrap()), &mates) {
                        lo = mid;
                    } else {
                        hi = mid - 1;
                    }
                }
                lo
            };
            let mut step = 1_i64;
            while step <= m {
                let nid = node_at(step).unwrap();
                let q = grid.point_of(nid);
                let len = l1(p, q);
                step += 1;
                let ns = nid * 4 + d2;
                if closed[ns] {
                    continue;
                }
                // Rule 16 (the search half): the hop must not cross or
                // touch the walk so far or either stub — a loop closing
                // on the line's own runs, or a T-touch on them, is
                // ruled out **at the placement**, so the search never
                // returns (nor spends its budget on) a non-simple path
                // and the combo keeps its simple shortest route instead
                // of losing the whole combo to the post-hoc validator.
                let simple = {
                    #[cfg(test)]
                    let _ht = super::time::Timer::new(super::time::Bucket::HopSimple);
                    #[cfg(test)]
                    super::stats::note_hop();
                    // The walk-bbox prefilter: `wbbox[st]` is the bbox of
                    // the walk segments [`hop_simple_walk`] tests (the
                    // prefix box, `[NAN; 4]` for an empty prefix —
                    // trivially clear). A strictly disjoint box pair
                    // ([`box_separated`], no epsilon) proves no tested
                    // segment can touch the hop — the loop is skipped;
                    // otherwise it runs exactly as before. The result is
                    // [`hop_simple`]'s: the prefix box is the union of
                    // every loop-tested segment's box, and a segment
                    // touching the hop implies its box overlaps the hop's
                    // box.
                    let hop_box = [p.x.min(q.x), p.y.min(q.y), p.x.max(q.x), p.y.max(q.y)];
                    let wb = wbbox[st];
                    let walk_clear = wb[0].is_nan() || box_separated(wb, hop_box);
                    (walk_clear || hop_simple_walk(&walks[st], p, q))
                        && hop_stubs_clear(p, q, stub_a_seg, stub_b_seg, first, nid == goal)
                };
                if !simple {
                    continue;
                }
                // The bends this hop adds (rule 13): the first hop
                // bends at the stub tip unless it continues the first
                // stub (collinear); every later hop bends at the node
                // unless it goes straight on; a hop into the goal bends
                // at the goal's tip unless it merges with the last
                // stub (packed into the cost — see [`ASTAR_BEND_SCALE`]).
                let bends = if g[st] == 0.0 {
                    usize::from(d2 != no_first ^ 1)
                } else {
                    usize::from(d2 != d)
                };
                let tip = if nid == goal {
                    usize::from(d2 != no_last ^ 1)
                } else {
                    0
                };
                // The soft rule-3 violation this hop adds: a hop
                // shorter than [`MIN_BEND_DIST`] that forms its own
                // segment in the merged path — it does not merge away
                // with the run before it (going straight on) and not
                // with one of the two fixed stubs (the first hop
                // continuing the first stub outward, the hop into the
                // goal continuing the last stub toward the port). Packed
                // under the bend count (see [`BEND_VIOLATION_WEIGHT`]) —
                // a tie-break only, never a hard constraint (rule 7:
                // the shortest path is never lengthened to fulfill
                // rule 3).
                let merges = if g[st] == 0.0 {
                    // The first hop: the phantom `d` is no run to merge
                    // with — it merges with the first stub only when it
                    // continues it outward.
                    d2 == no_first ^ 1
                } else {
                    d2 == d || (nid == goal && d2 == no_last ^ 1)
                };
                let violation = len < MIN_BEND_DIST - EPS && !merges;
                // The cascade order length ≫ bends ≫ splits ≫ violations:
                // the bend placement's bundle splits ([`ASTAR_SPLIT_WEIGHT`])
                // sit between the bend count and the rule-3 violations,
                // the within-combo half of rule 15's "mandatory" condition.
                let g_new = g[st] + len * ASTAR_BEND_SCALE
                    + (bends + tip) as f32
                    + splits_here as f32 * ASTAR_SPLIT_WEIGHT
                    + f32::from(violation) * BEND_VIOLATION_WEIGHT;
                if g_new < g[ns] - EPS {
                    g[ns] = g_new;
                    parent[ns] = st as u32;
                    heap.push(std::cmp::Reverse(Key(g_new + h(nid), h(nid), ns as u32)));
                }
            }
        }
    }
    None
}
