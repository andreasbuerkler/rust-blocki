//! Rule 15: the parallel-line spacing survives a same-direction bend —
//! the bend table ([`Rule15Bend`]), the coupling frames ([`rule15_frame_of`])
//! the pair verdicts read in, the verdicts themselves
//! ([`rule15_pair_verdict`] / [`rule15_bend_verdict`]), the departure counts
//! and the coupling table the acceptance and the repair read.
//! The canonical pipeline description lives in [`super`]'s header.

use eframe::egui;

use super::RoutedLine;
use super::consts::EPS;
use super::geometry::{l1, path_length};
use super::obstacles::Obstacles;
use crate::model::Rectangle;

/// The rule-15 coupling table's entries: a `(rectangle, edge)` scope's
/// id and its neighbour line-ports' along-edge coordinates (the same
/// table [`Obstacles`] carries) — every bend's pair verdict reads its
/// `(rectangle, edge)` scope's spacings from here.
pub(crate) type EdgePort = ((u32, usize), Vec<f32>);

/// The edge-ports table of a set of routed polylines: every line's two
/// ports (`poly[0]` and its last point) entered under the `(rectangle,
/// edge)` exit its port sits on, with the along-edge coordinates — the
/// table [`Obstacles::edge_ports`] carries and [`rule15_coupling_table`]
/// builds.
pub(super) fn edge_ports_of<'a>(
    polys: impl Iterator<Item = &'a [egui::Pos2]>,
    rects: &[Rectangle],
) -> Vec<EdgePort> {
    let mut edge_ports: Vec<EdgePort> = Vec::new();
    for poly in polys {
        for port in [poly[0], poly[poly.len() - 1]] {
            if let Some(exit) = exit_of(port, rects) {
                match edge_ports.iter_mut().find(|(k, _)| *k == exit) {
                    Some((_, v)) => v.push(port_coord_on(exit.1, port)),
                    None => edge_ports.push((exit, vec![port_coord_on(exit.1, port)])),
                }
            }
        }
    }
    edge_ports
}

/// The turn direction of a 90° bend: the sign of the cross product of the
/// incoming unit axis `u` and the outgoing unit axis `v` (+1 one rotational
/// way, −1 the other — screen coordinates, y growing downward). Two bends
/// turn in the **same direction** when their signs are equal.
pub(crate) fn turn_sign(u: (f32, f32), v: (f32, f32)) -> f32 {
    let c = u.0 * v.1 - u.1 * v.0;
    if c > 0.0 {
        1.0
    } else {
        -1.0
    }
}

/// One bend of a routed polyline, precomputed for the rule-15 check: the
/// bend point, the incoming run's axis and the turn direction. Rule 15
/// reads every bend **on its own** (the new rule: "it applies to every
/// bend, independent of what the line does afterwards — a step is just
/// two bends, each checked on its own"): the bend's **after-run** is the
/// run leaving the bend point immediately — its supporting coordinate
/// ([`after_offset_of`]) is the bend point's coordinate on the
/// perpendicular axis, known the moment the bend is placed (no closure
/// reading). The walk direction is the line's **canonical orientation**
/// (rule 10 — [`super::canonical_orientations`]): every routed path, the bend
/// table and the checks all read the same orientation, so the picture
/// and the rule-15 verdict agree. Built once per routed line (the
/// obstacle set only grows), so the rule-15 checks read a flat table
/// instead of re-walking every routed polyline.
#[derive(Clone)]
pub(crate) struct Rule15Bend {
    /// The bend point (the polyline's interior vertex).
    pub(crate) point: egui::Pos2,
    /// The incoming run's axis: true = horizontal.
    pub(crate) horiz: bool,
    /// The turn direction: the sign of the incoming × outgoing cross.
    pub(crate) sign: f32,
    /// The two `(rectangle, edge)` stubs this bend's line **exits or
    /// arrives** at — the rule-15 bundle scope. Two bends are only
    /// compared when their lines share a `(rectangle, edge)` **and**
    /// their ports are neighbours on it (rule 15's options apply per
    /// **neighboring pair**). The "no exit" sentinel `(u32::MAX,
    /// usize::MAX)` shares with nothing but an identical sentinel (a
    /// degenerate line whose endpoint rectangle is missing — it is then
    /// only ever exempt).
    pub(crate) exits: [(u32, usize); 2],
    /// The line's two **ports** (the polyline's endpoints) — the bundle
    /// spacings of a compared pair are read off the two lines' ports on
    /// their shared `(rectangle, edge)`s (rule 15: the bundle spacing is
    /// the port spacing on the shared edge, rule 12; the connected
    /// bundles' spacings are the pair's port spacings on the other
    /// shared edges — the transfer targets).
    pub(crate) ports: [egui::Pos2; 2],
    /// The **stored walk**'s incoming and outgoing unit axis vectors at
    /// the bend — the two runs the bend turns between, as directions
    /// (the polyline's walk order). The rule-15 coupling reads every
    /// bend in a **shape-based frame** (the walk out of the pair's shared
    /// `(rectangle, edge)` — [`rule15_frame_of`]): reversing the stored
    /// walk maps `(din, dout) → (−dout, −din)`, so the frame's turn sign
    /// and run axes are derived from these two — never off the polyline's
    /// stored direction alone (rule 15: the bundle and every distance are
    /// read off the finished shape, never off the walk direction).
    pub(crate) din: (f32, f32),
    /// The outgoing unit axis vector (see [`Rule15Bend::din`]).
    pub(crate) dout: (f32, f32),
    /// The bend's arc-length position along the stored walk from
    /// `ports[0]` (`ports[1]` minus this is the distance from the other
    /// end). The frame's walk order reads it: in the frame out of a shared
    /// `(rectangle, edge)`, the bend whose port sits at `exits[0]` keeps
    /// the distance, the one at `exits[1]` takes the complement — which
    /// bend of the pair bends **first** decides the band clause's ordered
    /// reading (the earlier bend's after-run against the later bend's
    /// incoming run). Equal positions = the twins bend together (a step's
    /// two runs side by side) — neither is first, the band clause skips.
    pub(crate) along: f32,
    /// The polyline's total length (see [`Rule15Bend::along`]).
    pub(crate) len: f32,
}

/// The supporting coordinate of a bend's **after-run** — the run leaving
/// the bend point immediately (the x of the bend point when the
/// after-run is vertical, its y when horizontal). Rule 15 measures the
/// after-bend distance between two lines' parallel after-runs — "the x
/// difference for vertical runs, the y difference for horizontal runs"
/// — each bend on its own.
pub(crate) fn after_offset_of(b: &Rule15Bend) -> f32 {
    if b.horiz {
        b.point.x
    } else {
        b.point.y
    }
}

/// The `(rectangle, edge)` exit a polyline endpoint sits at: the port
/// point lies exactly on one rectangle's edge — the rule-15 bundle scope
/// of the line (the user's re-scope: rule 15 applies to line segments
/// sharing a rectangle edge). `None` when the point is on no edge (a
/// degenerate line whose endpoint rectangle is missing).
pub(crate) fn exit_of(p: egui::Pos2, squares: &[Rectangle]) -> Option<(u32, usize)> {
    for r in squares {
        let rect = r.rect();
        // The four edges, as [`Port::new`] places them: 0 left (min x),
        // 1 right (max x), 2 bottom (max y), 3 top (min y).
        let on = [
            (p.x - rect.min.x).abs() < EPS && (rect.min.y - EPS..=rect.max.y + EPS).contains(&p.y),
            (p.x - rect.max.x).abs() < EPS && (rect.min.y - EPS..=rect.max.y + EPS).contains(&p.y),
            (p.y - rect.max.y).abs() < EPS && (rect.min.x - EPS..=rect.max.x + EPS).contains(&p.x),
            (p.y - rect.min.y).abs() < EPS && (rect.min.x - EPS..=rect.max.x + EPS).contains(&p.x),
        ];
        if let Some(edge) = on.iter().position(|&b| b) {
            return Some((r.id, edge));
        }
    }
    None
}

/// The "no exit" sentinel — a degenerate line's bends share with nothing
/// but an identical sentinel (so they are only ever checked against
/// themselves, never against another line).
pub(crate) const NO_EXIT: (u32, usize) = (u32::MAX, usize::MAX);

/// Do the two lines' exit sets share a `(rectangle, edge)` — the rule-15
/// bundle test? (The sentinels match only each other.)
pub(crate) fn exits_share(a: &[(u32, usize); 2], b: &[(u32, usize); 2]) -> bool {
    a.iter().any(|x| b.contains(x))
}

/// The rule-15 bend table of one routed polyline: every interior vertex
/// (a bend — the merged path's segments are pairwise non-collinear) with
/// its stored walk's incoming/outgoing runs, its turn direction, the
/// line's two `(rectangle, edge)` exits and ports (the bundle scope and
/// the bundle spacings' anchor), and its walk position (the frame's
/// walk order). The table stores the **stored walk** only — the rule-15
/// coupling reads every bend in a **shape-based frame** (the walk out of
/// the compared pair's shared `(rectangle, edge)` — [`rule15_frame_of`]),
/// derived from `din`/`dout`/`along`, so the verdict never depends on
/// which way the line happens to be stored (rule 15: "read off the
/// finished shape, never off the walk direction"). Built once per routed
/// line (the obstacle set only grows), so the rule-15 checks read a flat
/// table instead of re-walking every routed polyline.
pub(crate) fn rule15_bends_of(poly: &[egui::Pos2], squares: &[Rectangle]) -> Vec<Rule15Bend> {
    let exits = [
        exit_of(poly[0], squares).unwrap_or(NO_EXIT),
        exit_of(poly[poly.len() - 1], squares).unwrap_or(NO_EXIT),
    ];
    let ports = [poly[0], poly[poly.len() - 1]];
    let len = path_length(poly);
    let mut along = 0.0;
    let mut out: Vec<Rule15Bend> = Vec::new();
    for w in poly.windows(3) {
        let (a, e, b) = (w[0], w[1], w[2]);
        along += l1(a, e);
        let din = (e.x - a.x, e.y - a.y);
        let dout = (b.x - e.x, b.y - e.y);
        out.push(Rule15Bend {
            point: e,
            horiz: din.1.abs() < EPS,
            sign: turn_sign(din, dout),
            exits,
            ports,
            din,
            dout,
            along,
            len,
        });
    }
    out
}

/// The along-edge coordinate of a port sitting on a `(rectangle, edge)`:
/// the y on the vertical edges (0 left, 1 right), the x on the
/// horizontal ones (2 bottom, 3 top) — the coordinate rule 12's even
/// spacing and rule 15's bundle spacing read along an edge.
pub(crate) fn port_coord_on(edge: usize, p: egui::Pos2) -> f32 {
    if edge <= 1 {
        p.y
    } else {
        p.x
    }
}

/// The port of a line on one of its exits: the endpoint sitting on
/// `exit` — `None` when the line has no port there (the exit is the
/// sentinel, or neither endpoint sits on it).
fn port_on_exit(
    exit: (u32, usize),
    exits: &[(u32, usize); 2],
    ports: &[egui::Pos2; 2],
) -> Option<egui::Pos2> {
    exits
        .iter()
        .position(|&e| e == exit)
        .map(|i| ports[i])
}

/// Are the two ports **neighbours** on their `(rectangle, edge)` — does
/// no other line's port on the edge sit strictly between them? Rule
/// 15's options apply per **neighboring pair**; the distances of
/// non-neighboring members are not checked on their own (they follow
/// from the equal neighboring gaps, rule 12). `routed` are the routed
/// lines' port coordinates on the edge (the table of
/// [`super::Obstacles::edge_ports`]) — the candidate's own port is checked
/// against them.
fn neighbours_on(ca: f32, cb: f32, routed: &[f32]) -> bool {
    let (lo, hi) = (ca.min(cb), ca.max(cb));
    !routed.iter().any(|&c| c > lo + EPS && c < hi - EPS)
}

/// The axis a stored run takes when read in a coupling frame: `true` =
/// horizontal. `orient` is the frame's walk orientation of the bend's
/// stored walk (+1 — the stored walk already leaves the shared
/// `(rectangle, edge)`; −1 — it ends there and the frame reads it
/// reversed): reversing maps `(din, dout) → (−dout, −din)`, so the
/// frame's incoming run is the stored **outgoing** run's axis — the
/// frame's axes swap with the orientation (rule 15: the runs are read
/// off the finished shape, never off the walk direction).
fn rule15_frame_axis(horiz: bool, orient: f32) -> bool {
    if orient > 0.0 {
        horiz
    } else {
        !horiz
    }
}

/// One bend of a coupled pair as the pair's **coupling frame** reads it:
/// the walk out of the pair's shared `(rectangle, edge)` (the exit the
/// two lines' ports neighbour on). `orient` is the bend's stored-walk
/// orientation in the frame (+1 — its port on the exit sits at
/// `exits[0]`, the stored walk leaves the exit; −1 — it ends there), and
/// `pos` the bend's frame walk position (the arc length from the exit
/// port). Every run the strengthened verdict reads — the turn sign, the
/// incoming/after axes and their supporting coordinates — is derived
/// here, so the picture's verdict never depends on the stored direction
/// (rule 15: "read off the finished shape, never off the walk
/// direction").
pub(crate) struct Rule15FrameBend {
    /// The bend point.
    point: egui::Pos2,
    /// The frame's turn sign: `orient * sign` — reversing the walk maps
    /// `(din, dout) → (−dout, −din)`, whose cross is the negated one.
    sign: f32,
    /// The frame's incoming run's axis: true = horizontal.
    in_horiz: bool,
    /// The frame's after-run's axis: true = horizontal (perpendicular to
    /// the incoming run — a 90° bend).
    out_horiz: bool,
    /// The frame's after-run's supporting coordinate — the bend point's
    /// coordinate on the axis perpendicular to the incoming run (the
    /// after-run leaves the bend point immediately).
    after_offset: f32,
    /// The frame's incoming run's supporting coordinate — the bend
    /// point's coordinate on the axis perpendicular to the **after**-run
    /// (the run the bend arrives on: the band clause's twin-side read).
    in_offset: f32,
    /// The bend's frame walk position (the arc length from the exit
    /// port) — the band clause's walk order.
    pos: f32,
    /// The bend's stored-walk orientation in the frame (+1 — the stored
    /// walk leaves the shared exit; −1 — the frame reads it reversed):
    /// the band clause's overlap test reads the **frame** runs off the
    /// stored ones — a reversed line's frame after-run is its stored
    /// **incoming** segment (and its frame incoming-run the stored
    /// outgoing one).
    orient: f32,
    /// The stored walk's raw run vectors at the bend (the segment
    /// geometry — orientation-invariant: reversing the walk swaps and
    /// negates them, the segments they span are the same). The band
    /// clause's overlap test reads the two runs' extents off these.
    din: (f32, f32),
    /// The outgoing run vector (see [`Rule15FrameBend::din`]).
    dout: (f32, f32),
}

/// Read one bend in the coupling frame out of the shared `(rectangle,
/// edge)` `exit`: `exit_at` is the index (`0`/`1`) at which the bend's
/// line carries the shared exit in its `exits` (the port [`port_on_exit`]
/// found sits there).
fn rule15_frame_of(b: &Rule15Bend, exit_at: usize) -> Rule15FrameBend {
    let orient = if exit_at == 0 { 1.0 } else { -1.0 };
    let in_horiz = rule15_frame_axis(b.horiz, orient);
    let out_horiz = !in_horiz;
    Rule15FrameBend {
        point: b.point,
        sign: orient * b.sign,
        in_horiz,
        out_horiz,
        // The after-run is perpendicular to the incoming one: horizontal
        // after ⇒ its supporting coordinate is the point's y, vertical ⇒
        // its x (and the incoming run's the other one).
        after_offset: if out_horiz { b.point.y } else { b.point.x },
        in_offset: if in_horiz { b.point.y } else { b.point.x },
        pos: if exit_at == 0 { b.along } else { b.len - b.along },
        orient,
        din: b.din,
        dout: b.dout,
    }
}

/// The port coordinates on the shared exit `ka` of a coupled pair:
/// `Some((ca, cb))` when both lines have a port on `ka` and the two
/// ports are **neighbours** on that edge (the neighbouring scope —
/// [`neighbours_on`]); `None` when either port is missing or the pair
/// is not neighbouring there (the pair is read nowhere on this frame).
fn shared_exit_port_coords(
    ka: (u32, usize),
    q: &Rule15Bend,
    b: &Rule15Bend,
    edge_ports: &[EdgePort],
) -> Option<(f32, f32)> {
    let (Some(pa), Some(pb)) = (
        port_on_exit(ka, &q.exits, &q.ports),
        port_on_exit(ka, &b.exits, &b.ports),
    ) else {
        return None;
    };
    let (ca, cb) = (port_coord_on(ka.1, pa), port_coord_on(ka.1, pb));
    let routed = edge_ports
        .iter()
        .find(|(k, _)| *k == ka)
        .map(|(_, v)| v.as_slice())
        .unwrap_or_default();
    if !neighbours_on(ca, cb, routed) {
        return None; // not a neighboring pair on this edge
    }
    Some((ca, cb))
}

/// The rule-15 reading of one bend pair: `Some(spacings)` when the two
/// bends' lines are **neighbouring** members of a shared
/// `(rectangle, edge)` bundle — `spacings` are the pair's port spacings
/// on the shared `(rectangle, edge)`s where their ports are neighbours:
/// the bundle spacing (outcome 1's anchor — the distance the bends
/// keep, rule 12's port spacing on the shared edge) and the **connected
/// bundles'** spacings (the transfer targets — the spacings the pair's
/// lines form at their other ends, which the spacing may change to
/// after a bend, *even a smaller one*). `None` for every exempt pair:
/// no shared `(rectangle, edge)` (no bundle), a same-line or degenerate
/// pair (a bundle consists of at least two lines — a lone line is no
/// bundle), and the pair not neighboring on any shared edge.
///
/// The strengthened rule judges **every** coupled neighbouring pair by
/// the outcomes 1/2 ([`rule15_pair_verdict`]) — the blanket
/// same-direction requirement is gone (rule 15: "if one line of the
/// bundle bends in a different direction, the other lines keep the
/// parallel routing" — the bending line leaves the bundle, which the
/// facing verdict reads). What stays exempt is read per facing
/// ([`rule15_facing`]): the non-parallel after-runs (REQUIREMENTS —
/// "when the two lines' after-runs are not parallel ... no spacing is
/// required between them — rules 5/6 govern their distance") and the
/// degenerate guard ([`rule15_pair_verdict`]).
fn rule15_pair_spacings(
    q: &Rule15Bend,
    b: &Rule15Bend,
    edge_ports: &[EdgePort],
) -> Option<Vec<f32>> {
    // A pair of bends of the same line (or a degenerate twin on the
    // same ports): a lone line is no bundle — exempt.
    if q.exits == b.exits && q.ports == b.ports {
        return None;
    }
    // The bundle scope: rule 15 only applies to lines sharing a
    // (rectangle, edge) — lines that exit or arrive at ports on the
    // same edge of the same rectangle.
    if !exits_share(&q.exits, &b.exits) {
        return None;
    }
    // The shared (rectangle, edge)s where the pair's ports are
    // neighbors: their port spacings are the bundle spacings the
    // after-bend distance may take.
    let mut spacings: Vec<f32> = Vec::new();
    for i in 0..2 {
        let ka = q.exits[i];
        if ka == NO_EXIT {
            continue;
        }
        for j in 0..2 {
            if b.exits[j] != ka {
                continue;
            }
            let Some((ca, cb)) = shared_exit_port_coords(ka, q, b, edge_ports) else {
                continue;
            };
            let s = (ca - cb).abs();
            if !spacings.iter().any(|&x| (x - s).abs() < EPS) {
                spacings.push(s);
            }
        }
    }
    (!spacings.is_empty()).then_some(spacings)
}

/// The **facing distance** the strengthened rule-15 reads between two
/// frame bends of a coupled pair — `Some(facing)` when the two runs the
/// pair reads are parallel and **face each other**, `None` — exempt, no
/// spacing required. Two reads, the rule's own measurement first:
///
/// 1. **The after-bend distance** (the rule's example): both
///    after-runs parallel **and** the twins turning into the same frame
///    direction — the after-runs' perpendicular distance (the x
///    difference for vertical runs, the y difference for horizontal
///    ones). The read is symmetric; the walk order does not enter.
/// 2. **The band read** (the staggered staircase): the **earlier**
///    bend's after-run against the **later** bend's incoming run — the
///    twin's run it has not left yet — parallel and **overlapping**
///    along their axis over a positive length: the earlier line has
///    already turned where the later one still runs parallel beside it,
///    so the facing *is* the distance the two lines run at (the
///    staircase compression). The runs must overlap: parallel runs
///    whose supporting lines face but whose segments do not run side by
///    side (a step's two disjoint runs, diverging risers) are not this
///    read — rules 5/6 govern their distance (REQUIREMENTS — "when the
///    two lines' after-runs are not parallel ... no spacing is required
///    between them"). Equal walk positions — the twins bend together, a
///    step's two runs side by side — are not this read either: neither
///    bend is first.
///
/// Exempt (`None`): non-parallel runs of either read (the twins bending
/// into different frame directions with non-parallel after-runs — the
/// rule's "if one line of the bundle bends in a different direction, the
/// other lines keep the parallel routing" — nothing faces), and the
/// non-overlapping band pairs.
pub(crate) fn rule15_facing(q: &Rule15FrameBend, b: &Rule15FrameBend) -> Option<f32> {
    // 1. The after-bend distance: both after-runs parallel and the
    //    twins turning the same way — the rule's own measurement, read
    //    between the two parallel after-runs' supporting coordinates.
    if q.out_horiz == b.out_horiz && q.sign == b.sign {
        return Some((q.after_offset - b.after_offset).abs());
    }
    // 2. The band read: the earlier bend's after-run against the later
    //    bend's incoming run — ordered by the frame walk position.
    let (e, l) = if q.pos <= b.pos { (q, b) } else { (b, q) };
    if e.pos >= l.pos {
        return None; // the twins bend together — neither is first
    }
    if e.out_horiz != l.in_horiz {
        return None; // the runs not parallel
    }
    // The overlap of the two runs along their axis — the **frame**
    // segments: the earlier bend's frame after-run leaves it away from
    // the shared exit (the stored outgoing run when the stored walk
    // leaves the exit, `orient > 0` — spanning `point → point + dout`;
    // the stored incoming run when it ends there, `orient < 0` —
    // spanning `point − din → point`), the later bend's frame incoming
    // run arrives from the exit side (the mirror read).
    let (ea, eb) = if e.out_horiz {
        let far = if e.orient > 0.0 {
            e.point.x + e.dout.0
        } else {
            e.point.x - e.din.0
        };
        (e.point.x, far)
    } else {
        let far = if e.orient > 0.0 {
            e.point.y + e.dout.1
        } else {
            e.point.y - e.din.1
        };
        (e.point.y, far)
    };
    let (la, lb) = if e.out_horiz {
        let far = if l.orient > 0.0 {
            l.point.x - l.din.0
        } else {
            l.point.x + l.dout.0
        };
        (far, l.point.x)
    } else {
        let far = if l.orient > 0.0 {
            l.point.y - l.din.1
        } else {
            l.point.y + l.dout.1
        };
        (far, l.point.y)
    };
    let (elo, ehi) = (ea.min(eb), ea.max(eb));
    let (llo, lhi) = (la.min(lb), la.max(lb));
    if ehi.min(lhi) - elo.max(llo) <= EPS {
        return None; // not running side by side — rules 5/6 govern
    }
    // The facing: the perpendicular distance of the two parallel
    // supporting lines — the earlier's after-run's against the later's
    // incoming run's supporting coordinate.
    Some((e.after_offset - l.in_offset).abs())
}

/// The strengthened rule-15 verdict on one facing of a coupled pair in
/// one coupling frame: `(feasible, splits)` — the band rule's readings
/// of the facing distance:
///
/// - **facing < the narrowest spacing** — **infeasible** (the hard band
///   rule): the two lines run closer than one bundle spacing where their
///   runs face — the bundle is compressed. Rule 15 has priority over
///   rule 7 ("the equal parallel spacing is never relaxed to shorten a
///   route"), so the placement is ruled out outright.
/// - **facing == one of the spacings** — outcome 1, the bundle kept (or
///   the connected-bundle **transfer** — the spacings carry the transfer
///   targets, *even a smaller one*).
/// - **facing > the widest spacing** — outcome 2, the pair **departs**
///   (leaves the bundle — legal only when the bend is mandatory for the
///   shortest connection, which the router enforces: the A\* placement
///   check counts the departures and packs them into the cost
///   ([`super::ASTAR_SPLIT_WEIGHT`]), and [`super::route_line`]'s fewest-split cascade
///   compares them across combos).
///
/// Anything strictly between two spacings is illegal: a distance smaller
/// than one bundle spacing without being one of them (the rule's
/// "a distance smaller than one bundle spacing — including 0 — is
/// illegal", the connected-bundle transfer being the only exception,
/// already carried by the spacings).
fn rule15_frame_verdict(facing: f32, spacings: &[f32]) -> (bool, usize) {
    let narrowest = spacings.iter().cloned().fold(f32::MAX, f32::min);
    let widest = spacings.iter().cloned().fold(f32::MIN, f32::max);
    if facing < narrowest - EPS {
        (false, 0) // the band rule: compressed below one spacing
    } else if spacings.iter().any(|&s| (facing - s).abs() <= EPS) {
        (true, 0) // outcome 1: kept (or the transfer)
    } else if facing > widest + EPS {
        (true, 1) // outcome 2: departed
    } else {
        (false, 0) // between two spacings: illegal
    }
}

/// The strengthened rule-15 verdict of one bend pair — `Some((feasible,
/// splits))` for every **coupled neighbouring pair** ([`rule15_pair_spacings`]),
/// `None` for the exempt ones. The pair is read in **every** coupling
/// frame — each shared `(rectangle, edge)` where the two lines' ports are
/// neighbours (the walk out of that exit, [`rule15_frame_of`]) — and the
/// **worst** reading wins: infeasible if any frame reads the pair
/// compressed below one spacing (the hard band rule), a split if any
/// frame reads it departed (outcome 2 — counted once per pair, however
/// many frames couple).
///
/// The degenerate guard is read **in the frame**: the two bends' frame
/// incoming runs **essentially coincident** (same orientation, offsets
/// within [`super::EPS`]) stay exempt — "keeping" the spacing would then
/// force the two bends to coincide, an unsatisfiable reading. The
/// threshold is the coincidence epsilon, **not** the line clearance:
/// under the clarified rule 5 (the minimum applies only between lines
/// that do not belong to the same bundle), same-bundle lines may sit
/// arbitrarily close — their spacing is rule 15's bundle spacing — so
/// "closer than the line clearance" no longer characterizes staggered,
/// non-bundled segments; a clearance-sized threshold would exempt
/// exactly the dense bundles this rule governs. Read in the frame (not
/// the stored walk), the guard is direction-invariant like everything
/// else — and it no longer hides a compression: the saved picture's 0.63
/// pair (lines 4/1 at rect 3's top) has its frame incoming runs a full
/// spacing apart, so the guard passes and the 0.63 facing is judged
/// (illegal — the stored-walk read had the guard firing on the 0.63
/// incoming-run separation and exempting the pair).
pub(crate) fn rule15_pair_verdict(
    q: &Rule15Bend,
    b: &Rule15Bend,
    edge_ports: &[EdgePort],
) -> Option<(bool, usize)> {
    let spacings = rule15_pair_spacings(q, b, edge_ports)?;
    let mut feasible = true;
    let mut splits = 0usize;
    for i in 0..2 {
        let ka = q.exits[i];
        if ka == NO_EXIT {
            continue;
        }
        let Some(j) = b.exits.iter().position(|&e| e == ka) else {
            continue;
        };
        // The frame out of `ka`: only where the pair's ports are
        // neighbours (the neighbouring scope — [`rule15_pair_spacings`]
        // verified at least one such frame exists).
        if shared_exit_port_coords(ka, q, b, edge_ports).is_none() {
            continue;
        }
        let (qa, ba) = (rule15_frame_of(q, i), rule15_frame_of(b, j));
        // The degenerate guard, read in the frame: the two bends' frame
        // incoming runs essentially coincident — exempt (see the
        // function docs: the threshold is the coincidence epsilon, not
        // the line clearance — same-bundle lines may sit that close).
        if qa.in_horiz == ba.in_horiz
            && (qa.in_offset - ba.in_offset).abs() < EPS
        {
            continue;
        }
        let Some(facing) = rule15_facing(&qa, &ba) else {
            continue; // exempt read — no spacing required
        };
        let (ok, sp) = rule15_frame_verdict(facing, &spacings);
        feasible &= ok;
        splits = splits.max(sp); // counted once per pair
    }
    Some((feasible, splits))
}

/// Rule 15's verdict on a bend being placed: `(feasible, splits)`.
/// `feasible` — no coupled bend pair read illegal in any coupling frame
/// ([`rule15_pair_verdict`]: the facing compressed below one spacing —
/// the hard band rule — or strictly between two spacings). `splits` —
/// the coupled pairs the bend **leaves** (outcome 2 — a facing beyond
/// every bundle spacing in some frame), counted once per pair. The search
/// minimises splits among the equal-length equal-bend routes: rule 15's
/// "mandatory" condition — a split survives only when no bundle-keeping
/// route ties on length (the cross-combo cascade of [`super::route_line`] still
/// enforces the exact ordering; the cost is the within-combo criterion).
pub(crate) fn rule15_bend_verdict(
    q: &Rule15Bend,
    bends: &[Rule15Bend],
    edge_ports: &[EdgePort],
) -> (bool, usize) {
    let mut feasible = true;
    let mut splits = 0usize;
    for b in bends {
        let Some((ok, sp)) = rule15_pair_verdict(q, b, edge_ports) else {
            continue; // exempt pair
        };
        if !ok {
            feasible = false; // keep iterating for the split count
        }
        splits += sp;
    }
    (feasible, splits)
}

/// The rule-15 **departure scan** of a whole routed picture: one build of
/// the coupling table ([`rule15_coupling_table`]) and one pass over every
/// coupled bend pair ([`rule15_pair_verdict`]) accumulating both
/// picture-level readings — the count half ([`rule15_departures_of`]) and
/// the pair half ([`rule15_departing_line_pairs`]):
///
/// - the **departure count** — the number of coupled bend pairs the
///   strengthened rule reads as **outcome 2** — a facing beyond the pair's
///   widest bundle spacing in some coupling frame, the lines have
///   *departed* from their bundle — **or** as illegal (the hard band rule:
///   a facing compressed below one spacing): the conservative signal, so a
///   picture the strengthened rule rejects never reads as dep-free (the
///   sweep's departure metric; the per-bend read of [`rule15_bend_verdict`]
///   counted the same pairs against the bend's own line);
/// - the **departing line pairs** — for every departing bend pair, the two
///   lines whose bends depart — sorted within the pair, deduplicated (a
///   pair with several departing bends appears once), and deterministic
///   (sorted by (ia, ib)). A line's bends departing against **itself** are
///   dropped: the repair re-pins pairs of **distinct** lines (its candidate
///   machinery re-pins two lines' edge pairs), and a same-line departure is
///   the line's own geometry, not a re-pinning target — hence the count
///   includes the same-line departures and the pair list excludes them.
///
/// The acceptance's splits key and the repair's dep-aware trigger read the
/// count: fewer departures rank above more among the equal canonical,
/// fully-routed pictures, and a settled best with any departure left sends
/// the repair looking for the keeping arrangement. The repair's
/// reachability extension reads the pairs ([`super::repair_pass`]): a
/// departure couples lines that may share **no** (rectangle, edge) in the
/// base, so the endpoint-sharing enumeration alone cannot re-pin them away.
fn rule15_departure_scan(routed: &[RoutedLine], squares: &[Rectangle]) -> (usize, Vec<(u32, u32)>) {
    let (all, edge_ports) = rule15_coupling_table(routed, squares);
    let mut count = 0usize;
    let mut pairs: Vec<(u32, u32)> = Vec::new();
    for (i, (ia, q)) in all.iter().enumerate() {
        for (ib, b) in all.iter().skip(i + 1) {
            let Some((ok, sp)) = rule15_pair_verdict(q, b, &edge_ports) else {
                continue; // exempt pair — never departs
            };
            if !ok || sp > 0 {
                // outcome 2 (or the hard band rule): counted
                count += 1;
                if ia != ib {
                    // distinct-line pair, normalized and deduplicated
                    let pair = ((*ia).min(*ib), (*ia).max(*ib));
                    if !pairs.contains(&pair) {
                        pairs.push(pair);
                    }
                }
            }
        }
    }
    pairs.sort();
    (count, pairs)
}

/// The rule-15 **departure count** of a whole routed picture: the count
/// half of [`rule15_departure_scan`] (the departing line pairs the repair
/// reads come from the same scan's other half).
pub(crate) fn rule15_departures_of(routed: &[RoutedLine], squares: &[Rectangle]) -> usize {
    rule15_departure_scan(routed, squares).0
}

/// The rule-15 **coupling table** of a routed picture: every bend of every
/// routed line with its line's id, plus the routed lines' ports per
/// (rectangle, edge) — the neighbouring scope (the same table
/// [`super::Obstacles`] builds). [`rule15_departure_scan`] reads it.
fn rule15_coupling_table(
    routed: &[RoutedLine],
    squares: &[Rectangle],
) -> (Vec<(u32, Rule15Bend)>, Vec<EdgePort>) {
    // Every bend of every routed line, with its line's id.
    let mut all: Vec<(u32, Rule15Bend)> = Vec::new();
    for r in routed {
        if let Some(path) = r.path.as_ref() {
            all.extend(rule15_bends_of(path, squares).into_iter().map(|b| (r.id, b)));
        }
    }
    // The routed lines' ports per (rectangle, edge) — the rule-15
    // neighbouring scope (the same table [`Obstacles`] builds).
    let edge_ports = edge_ports_of(routed.iter().filter_map(|r| r.path.as_deref()), squares);
    (all, edge_ports)
}

/// The **line pairs** carrying a rule-15 departure in `routed`: the pair
/// half of [`rule15_departure_scan`] — for every departing bend pair, the
/// two lines whose bends depart, same-line departures dropped, sorted and
/// deduplicated (the departure count the acceptance reads comes from the
/// same scan's other half). The repair's reachability extension reads it
/// ([`super::repair_pass`]).
pub(crate) fn rule15_departing_line_pairs(routed: &[RoutedLine], squares: &[Rectangle]) -> Vec<(u32, u32)> {
    rule15_departure_scan(routed, squares).1
}

/// Rule 15: may the bend `q` stand against the routed lines' bend table
/// — every **coupled** bend pair ([`rule15_pair_verdict`]) keeps a legal
/// facing ([`rule15_frame_verdict`]: never compressed below one bundle
/// spacing, never strictly between two)? Read per bend on its own — the
/// new rule applies to *every* bend, independent of what the line does
/// afterwards. The feasibility half of [`rule15_bend_verdict`]; the
/// verdict's split count is packed into the A\* cost
/// ([`super::ASTAR_SPLIT_WEIGHT`]).
pub(crate) fn rule15_bend_ok(
    q: &Rule15Bend,
    bends: &[Rule15Bend],
    edge_ports: &[EdgePort],
) -> bool {
    rule15_bend_verdict(q, bends, edge_ports).0
}

/// The port spacings of two lines on the `(rectangle, edge)`s they
/// share: for every shared `(rectangle, edge)`, the distance between
/// the two lines' ports on it (rule 12's port spacing — the bundle
/// spacing's anchor). The grid's pinned coordinates read them
/// ([`super::Grid::new`]); the real check ([`rule15_pair_spacings`]) adds the
/// neighbouring scope and the axis/turn guards on top.
pub(crate) fn exit_port_spacings(
    exits_a: &[(u32, usize); 2],
    ports_a: &[egui::Pos2; 2],
    exits_b: &[(u32, usize); 2],
    ports_b: &[egui::Pos2; 2],
) -> Vec<f32> {
    let mut out: Vec<f32> = Vec::new();
    for i in 0..2 {
        let ka = exits_a[i];
        if ka == NO_EXIT {
            continue;
        }
        for j in 0..2 {
            if exits_b[j] != ka {
                continue;
            }
            let s =
                (port_coord_on(ka.1, ports_a[i]) - port_coord_on(ka.1, ports_b[j])).abs();
            if !out.iter().any(|&x| (x - s).abs() < EPS) {
                out.push(s);
            }
        }
    }
    out
}

/// The number of **bundle splits** of a candidate path: its coupled bend
/// pairs ([`rule15_pair_verdict`]) whose facing exceeds every bundle
/// spacing in some coupling frame — the line **leaves the bundle** there
/// (outcome 2: "the distance between the two lines after the bend is
/// more than one bundle spacing"). Leaving is legal only when the bend is
/// mandatory for the shortest-distance connection — [`super::route_line`]'s
/// cascade makes it so: among the equal-length equal-bend candidates the
/// one with the **fewest splits** wins ("lines shall be kept in the
/// bundle"), so a split survives only when no bundle-keeping route ties
/// on length.
pub(crate) fn rule15_splits_of(path: &[egui::Pos2], obs: &Obstacles<'_>) -> usize {
    rule15_bends_of(path, obs.rects)
        .iter()
        .map(|q| {
            obs.bends
                .iter()
                .filter(|b| {
                    rule15_pair_verdict(q, b, &obs.edge_ports)
                        .is_some_and(|(_, sp)| sp > 0)
                })
                .count()
        })
        .sum()
}

/// Rule 15 for a **complete** path: every bend of `path` — every interior
/// point, the stub tips included — keeps a legal after-bend distance
/// against every **coupled** bend of the routed lines ([`rule15_bend_ok`]:
/// neighbouring bundle members bending into the same direction, read off
/// the two lines' ports on their shared `(rectangle, edge)`s). The new
/// rule has no closure reading and no separate squeeze clause: every bend
/// is checked on its own, its after-run the run leaving it immediately —
/// the check the search already ran at the bend's placement, re-read here
/// off the finished shape (the backstop of [`super::route_combo`], and the gate
/// of the centering pass, whose slides move bends).
pub(crate) fn path_rule15_ok(path: &[egui::Pos2], obs: &Obstacles<'_>) -> bool {
    rule15_bends_of(path, obs.rects)
        .iter()
        .all(|q| rule15_bend_ok(q, obs.bends, &obs.edge_ports))
}
