//! The whole-document pass: [`route_all`] — the deterministic entry point —
//! quantizes and canonicalizes the scene, splits it into its line-connected
//! components ([`line_components`]) and runs the rip-up pipeline (the
//! undo-and-swap free phase, the canonicalization rounds and the
//! dep-removal repair tail — [`super::ripup`]) with the acceptance
//! ([`consider`]) **per component** ([`route_component`]).

use eframe::egui;

use super::{RipupReport, RoutedLine};
use super::cache::{ComponentEntry, ComponentRouteCache};
use super::canonical::{
    NO_RECT_KEY, RectKey, canonical_orientations, key_cmp, line_key_cmp, quantize_squares, rect_geom_key,
};
use super::consts::EPS;
use super::geometry::path_length;
use super::obstacles::Obstacles;
use super::ports::{PortChoice, PortLayout};
use super::route::{clear_combo_memo, route_line};
use super::rule15::{Rule15Bend, rule15_bends_of, rule15_departures_of};
use crate::model::{Line, Rectangle};

/// Route every line of the document: the deterministic entry point the
/// app consumes (the SVG build, the line hit tests and the Line tool's
/// preview all go through it).
///
/// The lines are routed **per line-connected component** (the rects a
/// chain of lines links — [`line_components`]): each component runs the
/// whole pipeline below alone ([`route_component`]), with every
/// rectangle of the scene and the final routes of the components routed
/// before it (the shortest connection first — the frozen-obstacle order
/// mirrors the global shortest-first semantics) in its obstacle set.
/// The components share nothing but the obstacle set — not the rip-up
/// budget, not the candidate boards, not the acceptance — so a
/// component's result is exactly the one routing it alone against those
/// obstacles would give: deleting or moving a far-away component never
/// changes a component's routes (locality — the routing of one cluster
/// is a pure function of its own geometry plus the geometry that
/// physically binds it, rule 10).
///
/// The lines start in the canonical geometry order — shortest
/// center-to-center distance first, then the endpoint-rect geometry
/// keys, then the line id — and the rip-up loop may permute it (the
/// **learned order**); each line routes against the rectangles and the
/// lines routed before it as obstacles (see [`super::route_line`]); the
/// result is returned **in the input order** of `lines`. A line whose
/// endpoint rectangle is missing from `squares` comes back unroutable
/// (the consumers skip it — there is no center to draw the fallback to);
/// an unroutable line is not an obstacle for the others.
///
/// Per component, [`route_component`] delegates to the rip-up pipeline
/// ([`super::ripup`]): a **free phase** routes the lines one by one in
/// the canonical geometry order, resolving every conflict (an unroutable
/// line or a rule-15 departure) with the **undo-and-swap** — the blocker
/// identified within [`super::BLOCKER_PROBE_CAP`] probes, the routing
/// undone down to it, the pair swapped in the order, routing resumed
/// (the swap budget [`super::ripup_cap`] — 4 per line, floor 4). A
/// **canonicalization phase** (only when the best is non-canonical or
/// dep-carrying) re-spaces the last completed free pass's choices
/// ([`super::respread_uneven_edges`]) and re-runs the free phase from
/// the learned order — bounded at [`super::MAX_CANON_ROUNDS`], with
/// **pinned rounds** ([`super::MAX_CONVERGENCE_ROUNDS`], plus an
/// epilogue) taking over when the choice vectors cycle. Every completed
/// pass and every round's output is a candidate for the returned
/// result, ranked by [`consider`]: rule-12 canonical spacing comes
/// first (a canonical result is never displaced by a non-canonical
/// one); among canonical results the dashed-line count beats the
/// length, then the rule-15 departure count; among the rest the total
/// path length ascending decides. When the best still struggles —
/// dashed lines, a non-canonical picture or a standing rule-15
/// departure — the bounded [`super::repair_pass`] (the dep-removal
/// tail) tries to surface the fully-routed canonical arrangement the
/// dynamics missed. Every budget is deterministic ([`super::ripup_cap`],
/// [`super::MAX_CANON_ROUNDS`], [`super::MAX_CONVERGENCE_ROUNDS`],
/// [`super::REPAIR_BUDGET`]).
pub(crate) fn route_all(squares: &[Rectangle], lines: &[Line]) -> Vec<RoutedLine> {
    route_all_impl(squares, lines, None)
}

/// [`route_all`] with the per-component route cache
/// ([`ComponentRouteCache`]): a component whose **effective inputs** —
/// the quantized scene rects (every rect binds its clearance zone for
/// every route), the component's own lines and the frozen routes of the
/// components routed before it — are bit-identical to a cached entry
/// reuses its routes with **zero router work**; every other component
/// runs exactly as in [`route_all`]. The result is bit-identical either
/// way: `route_component` is a pure function of its inputs, and the
/// cached and the plain paths share **one implementation**
/// ([`route_all_impl`] — the component split, the frozen-obstacle
/// semantics and the ordering logic exist only there). The cache is
/// rebuilt per run (one entry per current component — an entry that
/// matched nothing is dropped, so it never grows with the drag history).
/// Each entry also carries the component's **learned order** (the order
/// the rip-up free phase converged on — metadata: a warm hit is
/// provably the same routing a cold run would do, and the order never
/// enters the reuse condition; see `cache.rs`).
pub(crate) fn route_all_cached(
    squares: &[Rectangle],
    lines: &[Line],
    cache: &mut ComponentRouteCache,
) -> Vec<RoutedLine> {
    route_all_impl(squares, lines, Some(cache))
}

/// The shared implementation of [`route_all`] (cache `None` — every
/// component routes, no reuse) and [`route_all_cached`] (cache `Some` —
/// see there). The body below is the whole document pass: the
/// quantization, the canonicalization, the component split and the
/// per-component pipeline with the frozen-obstacle semantics — the one
/// copy both paths run.
fn route_all_impl(
    squares: &[Rectangle],
    lines: &[Line],
    mut cache: Option<&mut ComponentRouteCache>,
) -> Vec<RoutedLine> {
    // The run-scoped combo memo (`route::ComboKey`): cleared at
    // the start of every run, so no run ever accumulates entries across
    // scenes/drags (the memo's key is exact — the clearing only bounds
    // the memory).
    clear_combo_memo();
    // Quantize to the file format's grid precision first (see
    // [`quantize_squares`]): the display routes the scene the save file
    // describes, and a drag's sub-precision f32 accumulation can never
    // flip the routing into another basin. The loaded scenes are fixed
    // points of the quantization, so the reloaded picture is identical.
    let squares = quantize_squares(squares);
    let squares = squares.as_slice();
    // Rule 10: the canonical orientations — the routing below never
    // sees the input's line directions (see [`canonical_orientations`]).
    // The output keeps the canonical orientation: a routed path's first
    // point is the canonical `from` port (the picture — the drawn
    // segments — is the same route whichever end the input named `from`).
    let lines = canonical_orientations(squares, lines);
    let lines = lines.as_slice();
    // Locality: the lines split into their line-connected components —
    // the rects a chain of lines links ([`line_components`]) — and each
    // component runs the whole pipeline below **alone**
    // ([`route_component`]): its own passes, convergence rounds, repair
    // budget and acceptance. The components share nothing but the
    // obstacle set — every rectangle of the scene binds its clearance
    // zone for every route (rules 1 and 2), and each component routes
    // against the **final routes of the components routed before it**
    // (frozen line obstacles — the crossing-line detour semantics, the
    // shortest connection first): a component's result is exactly the
    // one routing it alone against those obstacles would give. Deleting
    // or moving a far-away component therefore never changes a
    // component's routes (the squares.svg red cluster influenced the
    // blue one through the shared repair budget and the all-lines
    // candidate boards — that dependency is gone by construction).
    let mut out: Vec<Option<RoutedLine>> = vec![None; lines.len()];
    // The previous components' final routes — the frozen line obstacles
    // of the components routed after them (an unroutable line has no
    // path and stays no obstacle — rule 11).
    let mut frozen: Vec<(u32, Vec<egui::Pos2>)> = Vec::new();
    // The component cache's pool: the previous run's entries (the cached
    // path — the plain [`route_all`] passes no cache and starts empty).
    // Each component claims its entry below; the pool is rebuilt per run
    // and handed back (see [`route_all_cached`]).
    let mut pool: Vec<ComponentEntry> = Vec::new();
    if let Some(cache) = cache.as_deref_mut() {
        pool = std::mem::take(&mut cache.entries);
    }
    // The entries of this run — one per component, reused or fresh.
    let mut rebuilt: Vec<ComponentEntry> = Vec::new();
    for comp in line_components(squares, lines) {
        let comp_lines: Vec<Line> = comp.iter().map(|&i| lines[i]).collect();
        // The cache lookup: the component's effective inputs — the full
        // quantized scene rects, the component's own lines and the
        // frozen routes of the components routed before it —
        // bit-identical to a cached entry's? [`route_component`] is a
        // pure function of them, so the cached routes are exact (the
        // whole result stays bit-identical to a fresh [`route_all`]) and
        // the component costs zero router work. A miss (any input
        // changed — e.g. a rect moved across the quantization grid,
        // which renumbers the grid coordinates of **every** component's
        // search) runs the component and records a fresh entry.
        let entry = match pool
            .iter()
            .position(|e| e.matches(squares, &comp_lines, &frozen))
        {
            Some(pos) => pool.swap_remove(pos),
            None => {
                // The fresh run — one call for both paths, the report
                // variant: the component's routes plus the **learned
                // order** (the order the rip-up free phase converged on).
                // The cached path carries the order into the entry as
                // metadata — a warm hit is then provably the same routing
                // a cold run would do; the plain path (no cache — nothing
                // is recorded, its rebuilt pool is dropped) simply drops
                // it.
                let report = route_component_with_report(squares, &comp_lines, &frozen);
                let order = if cache.is_some() { report.order } else { Vec::new() };
                ComponentEntry::new(squares, &comp_lines, &frozen, report.routes, order)
            }
        };
        // `entry.routes` are in the component's input order — the
        // scatter back to the global input order is positional.
        for (pos, &gi) in comp.iter().enumerate() {
            out[gi] = Some(entry.routes[pos].clone());
        }
        // The frozen contribution: the component's routable routes bind
        // the clearance of the components routed after it (the reuse and
        // the fresh path extend it identically — from the routes).
        for r in &entry.routes {
            if let Some(path) = &r.path {
                frozen.push((r.id, path.clone()));
            }
        }
        rebuilt.push(entry);
    }
    if let Some(cache) = cache {
        cache.entries = rebuilt;
    }
    out.into_iter()
        .map(|r| r.expect("every line is routed by its component"))
        .collect()
}

/// The line-connected components of the scene: the rects a chain of
/// lines links, with every line attached to the component of its
/// (existing) endpoint rects. Returns the line **indices** (into the
/// input `lines`) per component, ascending within a component, the
/// components ordered by their **routing key** — the same geometry-first
/// discriminator the line order of [`route_pass`] uses, read per
/// component: the smallest center-to-center distance of the component's
/// lines first (the component holding the globally shortest connection
/// routes first — the frozen-obstacle order mirrors the global
/// shortest-first semantics), then the component's geometry-first line
/// key, then the line id (the last resort among true twins, rule 10). A
/// line with one missing endpoint rect joins the existing one's
/// component; a line whose endpoint rects are **both** missing forms a
/// singleton component (it routes unroutable wherever it sits — the
/// component carries no rect at all, and its distance key is maximal,
/// so it routes last). Every input line lands in exactly one component.
pub(crate) fn line_components(squares: &[Rectangle], lines: &[Line]) -> Vec<Vec<usize>> {
    // Union-find over the rects the lines touch: a line links its
    // endpoint rects. The line ids and the colors never enter (rule 10).
    let mut parent: std::collections::HashMap<u32, u32> = std::collections::HashMap::new();
    for l in lines {
        for id in [l.from, l.to] {
            if squares.iter().any(|r| r.id == id) {
                parent.entry(id).or_insert(id);
            }
        }
    }
    fn find(parent: &mut std::collections::HashMap<u32, u32>, id: u32) -> u32 {
        let mut root = id;
        while parent[&root] != root {
            root = parent[&root];
        }
        let mut cur = id;
        while cur != root {
            let next = parent[&cur];
            parent.insert(cur, root);
            cur = next;
        }
        root
    }
    for l in lines {
        let (fa, fb) = (
            squares.iter().any(|r| r.id == l.from),
            squares.iter().any(|r| r.id == l.to),
        );
        if fa && fb {
            let (ra, rb) = (find(&mut parent, l.from), find(&mut parent, l.to));
            if ra != rb {
                // The smaller id becomes the root — deterministic.
                let (lo, hi) = if ra < rb { (ra, rb) } else { (rb, ra) };
                parent.insert(hi, lo);
            }
        }
    }
    // The components: the line indices per rect root, plus one singleton
    // per line whose endpoint rects are both missing.
    let mut comps: std::collections::HashMap<u32, Vec<usize>> = std::collections::HashMap::new();
    let mut singletons: Vec<Vec<usize>> = Vec::new();
    for (i, l) in lines.iter().enumerate() {
        let (fa, fb) = (
            squares.iter().any(|r| r.id == l.from),
            squares.iter().any(|r| r.id == l.to),
        );
        match (fa, fb) {
            (true, _) => comps.entry(find(&mut parent, l.from)).or_default().push(i),
            (false, true) => comps.entry(find(&mut parent, l.to)).or_default().push(i),
            (false, false) => singletons.push(vec![i]),
        }
    }
    let mut list: Vec<Vec<usize>> = comps.into_values().collect();
    list.extend(singletons);
    // The routing key per component (see the doc): the smallest
    // center-to-center distance of the component's lines (a line with a
    // missing endpoint rect contributes the maximal distance), then the
    // component's geometry-first line key, then the smallest line id.
    let center_of = |id: u32| squares.iter().find(|r| r.id == id).map(|r| r.center);
    let dist_sq_of = |l: &Line| match (center_of(l.from), center_of(l.to)) {
        (Some(p), Some(q)) => (p.x - q.x).powi(2) + (p.y - q.y).powi(2),
        _ => f32::MAX,
    };
    let rect_key = |id: u32| -> RectKey {
        squares
            .iter()
            .find(|r| r.id == id)
            .map_or(NO_RECT_KEY, rect_geom_key)
    };
    let line_gk = |l: &Line| (rect_key(l.from), rect_key(l.to));
    let key_of = |comp: &Vec<usize>| -> (f32, (RectKey, RectKey), u32) {
        let ls: Vec<&Line> = comp.iter().map(|&i| &lines[i]).collect();
        let min_dist = ls.iter().map(|l| dist_sq_of(l)).fold(f32::MAX, f32::min);
        let min_gk = ls
            .iter()
            .map(|l| line_gk(l))
            .min_by(line_key_cmp)
            .unwrap_or((NO_RECT_KEY, NO_RECT_KEY));
        let min_id = ls.iter().map(|l| l.id).min().unwrap_or(u32::MAX);
        (min_dist, min_gk, min_id)
    };
    list.sort_by(|a, b| {
        let (ka, kb) = (key_of(a), key_of(b));
        ka.0
            .total_cmp(&kb.0)
            .then(line_key_cmp(&ka.1, &kb.1))
            .then(ka.2.cmp(&kb.2))
    });
    list
}

/// The routing pipeline for one line-connected component (the body of
/// [`route_all`] below the component split): a thin delegation to the
/// rip-up-and-reroute loop ([`super::route_component_ripup`], via
/// [`route_component_with_report`]) — the
/// component's lines run through the rip-up conflict loop, the
/// canonicalization phase and the dep-removal repair tail **alone**,
/// with **every** rectangle of the scene and the `frozen` routes (the
/// final routes of the components routed before this one) in the
/// obstacle set, so the other components' rects keep binding their
/// clearance zones and their routes keep detouring each other without
/// sharing any search state (the rip-up budget, the candidate boards and
/// the acceptance are component-local). Returns the results **in the
/// input order** of `lines`. Read by the unit tests only — the driver
/// ([`route_all_impl`]) calls [`route_component_with_report`] directly
/// for every fresh component, so the routes-only wrapper carries the
/// allow below.
#[allow(dead_code)]
pub(crate) fn route_component(
    squares: &[Rectangle],
    lines: &[Line],
    frozen: &[(u32, Vec<egui::Pos2>)],
) -> Vec<RoutedLine> {
    route_component_with_report(squares, lines, frozen).routes
}

/// [`route_component`] with the rip-up report ([`RipupReport`]): the
/// same pure function of the inputs, returning the routes **and** the
/// bookkeeping the per-component cache stores — the **learned order**
/// the free phase converged on (the cache carries it next to the
/// routes, so a warm hit is provably the same routing a cold run would
/// do). The driver ([`route_all_impl`]) calls this for every fresh
/// component — the cached path records the learned order into the
/// entry; [`route_component`] is the routes-only thin wrapper on top
/// (the tests' read). The driver's only report read is `order`; the
/// report's other fields are the tests' (see [`RipupReport`]).
pub(crate) fn route_component_with_report(
    squares: &[Rectangle],
    lines: &[Line],
    frozen: &[(u32, Vec<egui::Pos2>)],
) -> RipupReport {
    super::ripup::route_component_ripup_with_report(squares, lines, frozen)
}

/// The base routing order shared by [`route_pass`] and the rip-up
/// loop's free phase ([`super::ripup`]'s `base_order`): lines without
/// ports (a missing endpoint rectangle — the same contract both filter
/// on) stay out; the rest are ordered shortest center-to-center
/// distance first, then the lines' endpoint-rect geometry keys (the
/// pure-geometry discriminator — a relabeling of the line ids ties only
/// true twins, rule 10), then the line id (the deterministic priority
/// the user confirmed, and the last-resort twin tie-break).
pub(crate) fn base_order_of(
    layout: &PortLayout,
    squares: &[Rectangle],
    lines: &[Line],
) -> Vec<u32> {
    let mut by_id: Vec<&Rectangle> = squares.iter().collect();
    by_id.sort_by_key(|r| r.id);
    let dist_sq = |l: &Line| match (find_center(&by_id, l.from), find_center(&by_id, l.to)) {
        (Some(p), Some(q)) => (p.x - q.x).powi(2) + (p.y - q.y).powi(2),
        _ => f32::MAX,
    };
    let rect_key = |id: u32| -> RectKey {
        by_id
            .binary_search_by(|r| r.id.cmp(&id))
            .map(|i| rect_geom_key(by_id[i]))
            .unwrap_or(NO_RECT_KEY)
    };
    let mut order: Vec<&Line> = lines
        .iter()
        .filter(|l| layout.ports_of(l.id).is_some())
        .collect();
    order.sort_by(|a, b| {
        dist_sq(a)
            .total_cmp(&dist_sq(b))
            .then(key_cmp(&rect_key(a.from), &rect_key(b.from)))
            .then(key_cmp(&rect_key(a.to), &rect_key(b.to)))
            .then(a.id.cmp(&b.id))
    });
    order.into_iter().map(|l| l.id).collect()
}

/// The best routing result seen across the rip-up loop's completed
/// passes, the canonicalization rounds and the repair of [`route_all`],
/// with its rank key: rule-12
/// canonical spacing first, then — among canonical results — the
/// dashed-line count and the rule-15 departure count ascending; among
/// the rest the total path length ascending decides (see [`consider`]).
pub(crate) struct RouteBest {
    /// The number of dashed (unroutable) lines.
    pub(crate) unroutable: u32,
    /// Whether the result's port spacing holds rule 12.
    pub(crate) canonical: bool,
    /// The result's rule-15 departure count ([`super::rule15_departures_of`]) —
    /// the coupled bend pairs whose after-distance left their bundle's
    /// widest spacing (outcome 2). The rank's third key (among canonical
    /// results) and the repair's dep-aware trigger read it.
    pub(crate) splits: usize,
    /// The total path length of the routed lines.
    pub(crate) length: f32,
    /// The routed results (in the input order of the lines).
    pub(crate) routes: Vec<RoutedLine>,
    /// The routable lines' chosen port edges (the repair's base
    /// assignment — complete when `unroutable == 0`).
    pub(crate) choices: Vec<PortChoice>,
}

/// Take `routed` (with its `choices`) as a candidate for `best` (and,
/// when fully routed, for `routed_best`): it replaces the current best
/// only on a **strict** improvement of the rank — so the first candidate
/// of a rank wins its ties and the whole selection is deterministic.
/// The rank, in order:
/// 1. **Rule 12's canonical spacing comes first** — a canonical result
///    is never displaced by a non-canonical one, however many lines the
///    non-canonical one routes: the dashed fallback is the last resort,
///    but so is uneven port spacing (the contested-bundle scenes dash
///    lines rather than accept uneven ports).
/// 2. **Among canonical results, the dashed-line count** — fewer
///    unroutable lines wins even against a shorter route (the
///    squares.svg fixture: the fully-routed canonical arrangement beats
///    a shorter canonical one that dashes a line).
/// 3. **Among canonical results of equal dashed count, the rule-15
///    departure count** — fewer departures wins even against a shorter
///    route (the keeping-first router's picture: a bundle-keeping route
///    that is longer or bend-heavier than a departing one beats it —
///    rule 15 outranks rule 7/13 at the acceptance, mirroring the
///    keeping-first phases of [`super::route_line`]). The key sits
///    behind the canonical ones (a non-canonical result's departures
///    never rank — it is already the last resort) and is read on the
///    true count ([`super::rule15_departures_of`]), which the dep-aware repair
///    trigger of [`route_component`] uses even for a non-canonical best.
/// 4. **Among the rest, the total length** — the deterministic last
///    resort (within the [`super::EPS`] tie band).
///
/// `routed_best` takes the fully-routed candidates ranked by length alone
/// — the first repair pass's base: its edge choices cover **every** line
/// (a complete assignment to re-pin from), even when `best` is a
/// canonical result that dashed some of them. Ranking `routed_best` by
/// length alone is deliberate: it is a working configuration, not an
/// output picture — its departures are none of its business (the
/// candidates it seeds are re-ranked by the acceptance above). When a
/// departure **stands** after that pass and the best is fully routed,
/// [`route_component`] re-runs the repair from the best's **own**
/// choices — the dep picture's configuration (see the second pass there:
/// the length-ranked base can wall off every dep-free re-pinning).
pub(crate) fn consider(
    best: &mut Option<RouteBest>,
    routed_best: &mut Option<RouteBest>,
    routed: &[RoutedLine],
    choices: &[PortChoice],
    canonical: bool,
    squares: &[Rectangle],
) -> bool {
    let unroutable = routed.iter().filter(|r| r.path.is_none()).count() as u32;
    let length: f32 = routed
        .iter()
        .filter_map(|r| r.path.as_ref())
        .map(|p| path_length(p))
        .sum();
    let splits = rule15_departures_of(routed, squares);
    let rank = rank_of(canonical, unroutable, splits);
    let better = match best.as_ref() {
        None => true,
        Some(b) => {
            let brank = rank_of(b.canonical, b.unroutable, b.splits);
            rank < brank || (rank == brank && length < b.length - EPS)
        }
    };
    if better {
        *best = Some(RouteBest {
            unroutable,
            canonical,
            splits,
            length,
            routes: routed.to_vec(),
            choices: choices.to_vec(),
        });
    }
    if unroutable == 0 {
        let better_routed = match routed_best.as_ref() {
            None => true,
            Some(rb) => length < rb.length - EPS,
        };
        if better_routed {
            *routed_best = Some(RouteBest {
                unroutable,
                canonical,
                splits,
                length,
                routes: routed.to_vec(),
                choices: choices.to_vec(),
            });
        }
    }
    // Whether the candidate replaced `best` — the repair's stop signal
    // (with the dep-aware extension: a candidate that improves the best
    // to a **dep-free** picture ends the search; one that leaves
    // departures standing — or does not improve at all — leaves the
    // repair to keep trying within the budget).
    better
}

/// The acceptance rank of a candidate result (see [`consider`]):
/// canonical first, then — among the canonical ones only — the dashed
/// count and the departure count.
fn rank_of(canonical: bool, unroutable: u32, splits: usize) -> (u8, u32, usize) {
    (
        u8::from(!canonical),
        if canonical { unroutable } else { 0 },
        if canonical { splits } else { 0 },
    )
}

/// One full routing pass over the document with the given port layout
/// and optional edge pins: the lines routed shortest-direct-distance
/// first, each against the rectangles and the already-routed lines as
/// obstacles. `frozen` seeds the obstacle set with the final routes of
/// the line-disconnected components routed before this pass's component
/// in [`route_all`] — they bind their clearance like routed lines (the
/// detour semantics) without being re-routed here. With `pins` (the
/// repair's re-pinning assignment — [`super::repair_pass`] re-routes a
/// candidate pinned to its pairs' new edge pairs),
/// every pinned line must connect through the given edge pair — the
/// edges the pin names — or it comes back unroutable.
/// `banned` lists the (line, rectangle, edge) triples no exit may use
/// (a triple forbids **that line** from exiting through the rectangle's
/// edge, the edge stays open to the others — the per-line exclusion of
/// the knocked-out lines' tried edges the pinned convergence rounds
/// apply; [`super::ripup`] threads it through [`super::route_line`]
/// directly, the repair passes none).
/// Returns the results **in the input order** of `lines`, plus one
/// [`super::PortChoice`] per routable line (the port edges the route landed
/// on).
pub(crate) fn route_pass(
    layout: &PortLayout,
    squares: &[Rectangle],
    lines: &[Line],
    pins: Option<&[PortChoice]>,
    banned: &[(u32, u32, usize)],
    frozen: &[(u32, Vec<egui::Pos2>)],
) -> (Vec<RoutedLine>, Vec<PortChoice>) {
    #[cfg(test)]
    super::stats::note_pass();
    // The routing order (the one shared with the rip-up free phase —
    // [`base_order_of`]): shortest center-to-center distance first, then
    // the lines' endpoint-rect geometry (the pure-geometry discriminator
    // — a relabeling of the line ids ties only true twins, rule 10),
    // then the line id (the deterministic priority the user confirmed).
    let order = base_order_of(layout, squares, lines);
    // The frozen routes (the final routes of the components routed
    // before this one in [`route_all`]) seed the obstacle set: they bind
    // their clearance like any routed line (the crossing-line detours),
    // without being re-routed here. Their bends never join the rule-15
    // table — a bundle is a pair of lines sharing a (rectangle, edge),
    // and the frozen routes share no rectangle with this component's
    // lines (the components are line-disconnected), so no bundle pairs
    // with them exist.
    let mut routed_obs: Vec<(u32, Vec<egui::Pos2>)> = frozen.to_vec();
    // The rule-15 bend table: every routed line's bends, appended as the
    // lines route (the table the A* bend checks read).
    let mut rule15_table: Vec<Rule15Bend> = Vec::new();
    let mut results: Vec<RoutedLine> = Vec::with_capacity(order.len());
    let mut choices: Vec<PortChoice> = Vec::new();
    for id in order {
        let line = lines
            .iter()
            .find(|l| l.id == id)
            .expect("the base order is built from the lines");
        // Safety: [`base_order_of`] filters the lines without ports.
        let ports = layout.ports_of(id).expect("filtered there");
        let obs = Obstacles::new(squares, &routed_obs, &rule15_table, frozen.len());
        // The cycle-breaking pin: the edge pair the line must connect
        // through (None in the ordinary passes).
        let pin = pins.and_then(|ps| {
            ps.iter()
                .find(|c| c.line_id == line.id)
                .map(|c| (c.from_edge, c.to_edge))
        });
        let routed = route_line(line, ports, &obs, pin, banned);
        if let Some((path, from_edge, to_edge)) = routed {
            choices.push(PortChoice {
                line_id: line.id,
                from_edge,
                to_edge,
            });
            rule15_table.extend(rule15_bends_of(&path, squares));
            routed_obs.push((line.id, path.clone()));
            results.push(RoutedLine {
                id: line.id,
                path: Some(path),
            });
        } else {
            results.push(RoutedLine::unroutable(line.id));
        }
    }
    // Return in the input order of `lines`.
    (
        lines
            .iter()
            .map(|l| {
                results
                    .iter()
                    .find(|r| r.id == l.id)
                    .cloned()
                    .unwrap_or_else(|| RoutedLine::unroutable(l.id))
            })
            .collect(),
        choices,
    )
}

/// The center of the rectangle with `id` in the sorted `by_id`, or
/// `None` if it is missing.
pub(crate) fn find_center(by_id: &[&Rectangle], id: u32) -> Option<egui::Pos2> {
    by_id.iter().find(|r| r.id == id).map(|r| r.center)
}
