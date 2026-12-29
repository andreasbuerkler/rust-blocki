//! The whole-document pass: [`route_all`] — the deterministic entry point —
//! quantizes and canonicalizes the scene, splits it into its line-connected
//! components ([`line_components`]) and runs the passes, the convergence
//! rounds, the acceptance ([`consider`]) and the repair
//! ([`super::repair_pass`]) **per component** ([`route_component`]).

use eframe::egui;

use super::RoutedLine;
use super::cache::{ComponentEntry, ComponentRouteCache};
use super::canonical::{
    NO_RECT_KEY, RectKey, canonical_orientations, key_cmp, line_key_cmp, quantize_squares, rect_geom_key,
};
use super::consts::EPS;
use super::geometry::path_length;
use super::obstacles::Obstacles;
use super::ports::{PortChoice, PortLayout};
use super::repair::repair_pass;
use super::route::route_line;
use super::rule15::{Rule15Bend, rule15_bends_of, rule15_departures_of};
use super::spacing::{respread_uneven_edges, rule12_holds};
use crate::model::{Line, Rectangle};

/// The maximum number of routing passes: the initial pass plus the
/// rule-12 re-spacing passes (each re-spacing moves the ports of the
/// unevenly spaced edges and re-routes everything against them). A
/// scene whose re-spacing keeps flip-flopping the edge choices is
/// caught earlier by the cycle detection in [`route_all`]; this cap is
/// the deterministic backstop for a pass sequence that never repeats
/// within the budget.
pub(crate) const MAX_ROUTING_PASSES: usize = 6;

/// The maximum number of convergence rounds of the cycle-breaking
/// step in [`route_all`]: each round canonicalises the current groups
/// and re-routes pinned to them; a round whose pinned output does not
/// hold rule 12 (a pinned line's canonical port was blocked) feeds its
/// own choices to the next round. Deterministic budget for a scene
/// whose canonical routing keeps knocking lines out.
pub(crate) const CONVERGENCE_ROUNDS: usize = 6;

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
/// The components share nothing but the obstacle set — not the passes,
/// not the convergence rounds, not the repair budget, not the
/// acceptance — so a component's result is exactly the one routing it
/// alone against those obstacles would give: deleting or moving a
/// far-away component never changes a component's routes (locality —
/// the routing of one cluster is a pure function of its own geometry
/// plus the geometry that physically binds it, rule 10).
///
/// The lines are routed one by one in the fixed order — shortest
/// center-to-center distance first, ties by line id — each against the
/// rectangles and the already-routed lines as obstacles (see
/// [`super::route_line`]); the result is returned **in the input order** of
/// `lines`. A line whose endpoint rectangle is missing from `squares`
/// comes back unroutable (the consumers skip it — there is no center to
/// draw the fallback to); an unroutable line is not an obstacle for the
/// others.
///
/// The routing runs in passes until the rule-12 spacing is stable (the
/// lines connected to one edge evenly spaced on it) — see
/// [`super::respread_uneven_edges`]. The re-spacing moves ports, which can
/// flip a line's cheapest edge and change the groups, so the iteration
/// can cycle without a fixed point. When a pass's edge choices repeat
/// an earlier pass's, the cycle is broken in rounds: the repeated
/// choice vector's groups are canonicalised and everything is re-routed
/// **pinned to that vector**, then **free** (the knocked-out lines
/// re-join on the re-spaced board, their own failed (line, rectangle,
/// edge) triples banned for them alone); the rounds repeat until one
/// holds rule 12 — bounded and deterministic. Every pass and every
/// round's output is a candidate for the returned result, ranked by
/// [`consider`]: rule-12 canonical spacing comes first (a canonical
/// result is never displaced by a non-canonical one); among canonical
/// results the dashed-line count beats the length; among the rest the
/// total path length ascending decides. When the best is still
/// imperfect — fully routed but non-canonical, or canonical but
/// dashing lines — the bounded [`super::repair_pass`] tries to surface
/// the fully-routed canonical arrangement the greedy passes missed. The
/// iteration is also capped at [`MAX_ROUTING_PASSES`], the rounds at
/// [`CONVERGENCE_ROUNDS`], the repair at [`super::REPAIR_BUDGET`]
/// (deterministic budgets).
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
            None => ComponentEntry::new(
                squares,
                &comp_lines,
                &frozen,
                route_component(squares, &comp_lines, &frozen),
            ),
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
/// [`route_all`] below the component split): the passes, the convergence
/// rounds, the repair and the acceptance run over the component's lines
/// alone — with **every** rectangle of the scene and the `frozen` routes
/// (the final routes of the components routed before this one) in the
/// obstacle set, so the other components' rects keep binding their
/// clearance zones and their routes keep detouring each other without
/// sharing any search state (the repair budget, the candidate boards and
/// the acceptance are component-local). Returns the results **in the
/// input order** of `lines`.
pub(crate) fn route_component(
    squares: &[Rectangle],
    lines: &[Line],
    frozen: &[(u32, Vec<egui::Pos2>)],
) -> Vec<RoutedLine> {
    let mut layout = PortLayout::new(squares, lines);
    // The best result seen across all passes and convergence rounds —
    // the rank of [`consider`] (deterministic: the first candidate of
    // a rank wins its ties).
    let mut best: Option<RouteBest> = None;
    // The best fully-routed result seen — the first repair pass's base:
    // its edge choices cover **every** line (a complete assignment to
    // re-pin from), even when `best` is a canonical result that dashed
    // some.
    let mut routed_best: Option<RouteBest> = None;
    // The choice vectors seen so far — the cycle detection below.
    let mut seen: Vec<Vec<(u32, usize, usize)>> = Vec::new();
    // The last pass's choices — the convergence-rounds epilogue (after
    // the loop) pins from them when the loop ended without cycling.
    let mut last_choices: Vec<PortChoice> = Vec::new();
    // Whether the convergence rounds ran (the cycle branch) — the
    // epilogue below only fires when they did not.
    let mut rounds_ran = false;
    // Whether any convergence round knocked a line out (banned its tried
    // edge pairs) — the dynamics hit a wall. The repair's deeper search
    // fires on this struggle (or an imperfect best), not on a clean
    // canonical settle (the work budget pins that).
    let mut banned_any = false;
    for pass in 0..MAX_ROUTING_PASSES {
        let (routed, choices) = route_pass(&layout, squares, lines, None, &[], &[], frozen);
        // The dashed-line retry: a pass whose greedy order walls a line
        // in (every combo sealed by the lines routed before it) dashes
        // it — re-run the pass with the dashed lines routed **first**,
        // before the walls exist, and cascade: each retry's own dashed
        // lines join the promoted front (bounded by the line count, the
        // promoted set only grows). The result with the fewest dashed
        // lines stands; ties keep the earlier pass (the geometry, not an
        // input, picked the promoted lines — rule 10).
        //
        // A retry that adds **no new id** to the promoted front is
        // skipped: [`route_pass`] is a pure function of its inputs and
        // the promote vector is its only changing one, so the re-run
        // would be bit-identical to the retry before it — the cascade
        // has converged onto a dashed set it cannot shrink (a stubborn
        // line whose dashed status survives every promotion), and the
        // remaining iterations would burn full passes for nothing (the
        // on-disk squares.svg scene's cascade spent ~10 identical
        // passes per main pass this way).
        let (routed, choices) = {
            let dashed_of = |rs: &[RoutedLine]| -> Vec<u32> {
                rs.iter()
                    .filter(|r| r.path.is_none())
                    .map(|r| r.id)
                    .collect()
            };
            let (mut best_routed, mut best_choices) = (routed, choices);
            let mut best_dashed = dashed_of(&best_routed).len();
            let mut last_routed = best_routed.clone();
            let mut promote: Vec<u32> = Vec::new();
            for _ in 0..lines.len() {
                let dashed = dashed_of(&last_routed);
                if dashed.is_empty() || best_dashed == 0 {
                    break;
                }
                let grown = {
                    let before = promote.len();
                    for id in dashed {
                        if !promote.contains(&id) {
                            promote.push(id);
                        }
                    }
                    promote.len() != before
                };
                if !grown {
                    // The dashed set is a subset of the promoted front:
                    // the previous retry ran with this exact promote
                    // vector, so this one would repeat it identically.
                    break;
                }
                let (retry, retry_choices) =
                    route_pass(&layout, squares, lines, None, &[], &promote, frozen);
                let retry_dashed = dashed_of(&retry).len();
                if retry_dashed < best_dashed {
                    best_routed = retry.clone();
                    best_choices = retry_choices;
                    best_dashed = retry_dashed;
                }
                last_routed = retry;
            }
            (best_routed, best_choices)
        };
        let canonical = rule12_holds(&layout, squares, lines, &choices);
        consider(&mut best, &mut routed_best, &routed, &choices, canonical, squares);
        last_choices = choices.clone();
        if pass + 1 == MAX_ROUTING_PASSES {
            // The cap stopped the iteration: the last pass may carry
            // non-canonical ports — the epilogue below still gives the
            // convergence rounds their chance.
            break;
        }
        let key: Vec<(u32, usize, usize)> = choices
            .iter()
            .map(|c| (c.line_id, c.from_edge, c.to_edge))
            .collect();
        if seen.contains(&key) {
            // The re-spacing iteration cycles (no fixed point): break
            // it in rounds — see [`convergence_rounds`].
            banned_any |= convergence_rounds(
                &mut layout,
                squares,
                lines,
                choices,
                &mut best,
                &mut routed_best,
                frozen,
            );
            rounds_ran = true;
            break;
        }
        seen.push(key);
        // Rule 12: re-space the unevenly spaced edges (if any) and
        // re-route — until a pass changes nothing.
        if !respread_uneven_edges(&mut layout, squares, lines, &choices) {
            break;
        }
    }
    // The convergence-rounds epilogue: the pass loop can end without
    // ever repeating a choice vector — the free dynamics **wander**
    // (or settle on a stable non-canonical fixed point) — so the cycle
    // detector never fires and the rounds never run, even though the
    // pinned dynamics may surface the canonical arrangement the
    // acceptance ranks above any non-canonical one (the jittered
    // squares.svg scene). When the best is not canonical and the rounds
    // did not run (the cycle branch above), they get their chance here,
    // pinned from the last pass's choices.
    if !rounds_ran && !best.as_ref().is_some_and(|b| b.canonical) {
        banned_any |= convergence_rounds(
            &mut layout,
            squares,
            lines,
            last_choices,
            &mut best,
            &mut routed_best,
            frozen,
        );
    }
    // The repair: the passes and the rounds route greedily, so a best can
    // stand that a fully-routed canonical arrangement exists which needs
    // **non-greedy** edge choices to reach. The bounded repair of
    // [`repair_pass`] re-pins the group-mates of the over-subscribed edges
    // of the best **fully-routed** candidate (its choices cover every line)
    // and hands its fully-routed canonical candidates to the same
    // acceptance.
    //
    // When it fires:
    // 1. The best is **imperfect** (non-canonical, or dashing a line) — the
    //    original case: the greedy pipeline could not reach a fully-routed
    //    canonical arrangement, and the repair's first such candidate ranks
    //    above any imperfect best (the repair settles on the
    //    closest-to-greedy one, as before).
    // 2. The best is canonical, but a convergence round **knocked a line
    //    out** (`banned_any` — the pinned/free dynamics hit a wall: a
    //    line's canonical port was sealed, it came back unroutable, and
    //    its tried edges were banned). That struggle is exactly what hides
    //    a **shorter** canonical arrangement behind a non-greedy re-pinning
    //    (the squares.svg scene: line 8's left-side wall-loop stands only
    //    because line 1 grabbed the contested corner first — no pass or
    //    round re-pins the pair, the repair does, and line 8 escapes to a
    //    short right-side route). The repair keeps trying re-pinnings
    //    until the accepted best is dep-free (the acceptance ranks
    //    canonical results by departures, then length).
    // 3. The best carries a **rule-15 departure** (`splits > 0` — the
    //    dep-aware trigger): the keeping-first dynamics settled on a
    //    picture where some coupled bend pair left its bundle, even
    //    though a fully-routed canonical **dep-free** arrangement may sit
    //    behind a non-greedy re-pinning the greedy passes never reach (the
    //    dep families: the clean-settle rule below used to block exactly
    //    this search). The repair explores while any departure remains and
    //    stops at the first dep-free best (or the budget's end). Its pair
    //    set covers the departing lines themselves, not just the
    //    endpoint-sharing groups — a departure couples lines that may share
    //    **no** (rectangle, edge) in the base (the saved scene's
    //    twins 1/8 couple on rect 3's bends while standing on different
    //    edges of it), and re-pinning only shared groups could never
    //    re-pin them away.
    //
    // A canonical best the dynamics settled on **cleanly** — no round ever
    // knocked a line out (`banned_any == false`, whether the free
    // respread reached a fixed point or cycled without excluding anyone) —
    // **and** carrying no departure gets no repair: the greedy search
    // succeeded, and the deeper search is reserved for the scenes that
    // signal they struggled (an imperfect best, a knocked-out line, or a
    // departure left standing). That keeps the clean-settle work cost down
    // — the work budget (`the_user_scene_routes_within_the_work_budget`)
    // pins it, so the deeper search must not run on a dep-free clean
    // settle (the user's saved-file scene settles that way: no repair, no
    // extra work).
    //
    // The base: the best fully-routed candidate's choices — cloned so the
    // borrow of `routed_best` ends before the repair takes it mutably (the
    // repair's candidates feed the same acceptance).
    let needs_repair = best
        .as_ref()
        .is_some_and(|b| b.unroutable > 0 || !b.canonical || b.splits > 0)
        || banned_any;
    if needs_repair {
        let base = routed_best.as_ref().map(|rb| rb.choices.clone());
        if let Some(base) = base {
            repair_pass(squares, lines, &base, &mut best, &mut routed_best, frozen, false);
        }
        // The dep-standing second pass: the departing pairs are read off
        // the accepted best's **picture**, but the first pass re-pins from
        // the length-ranked base — which can be a **different**
        // configuration, and re-pinning the departing pair from it may
        // reach no dep-free candidate at all (the (−17,−8) sweep scene:
        // from the base the dep pair (1,5) has no dep-free candidate among
        // all 255, while from the dep picture's own choices the same pair
        // reaches one at candidate 5 — the base's line-4 choice walls off
        // every dep-free arrangement). When a departure stands after the
        // first pass and the best is fully routed, the repair re-runs from
        // the dep picture's **own** choices — the configuration the dep
        // lives in — with the same bounded mechanism and its **own**
        // budget ([`REPAIR_BUDGET_DEP_PASS`]: the full re-pinning space
        // of one departing pair — C's dep-free re-pinning sits past rank
        // 64, the slice a shared budget leaves; only the scenes whose
        // departure stands after the first pass pay it, the clean settle
        // and the first-pass dep-free successes pay nothing). It runs
        // **dep-pairs only** ([`repair_pass`] with `dep_only`): the
        // second pass exists to remove the standing departure, and the
        // departing pairs are its direct lever — sharing the budget with
        // the endpoint-sharing pairs starves them (their slices shrink
        // to ~budget/(P+1) ≈ 7 each). Alone, the departing pairs divide
        // the whole dep-pass budget.
        let dep_base = best
            .as_ref()
            .filter(|b| b.unroutable == 0 && b.splits > 0)
            .map(|b| b.choices.clone());
        if let Some(base) = dep_base {
            repair_pass(squares, lines, &base, &mut best, &mut routed_best, frozen, true);
        }
    }
    best.map(|b| b.routes).expect("the pass loop ran at least once")
}

/// The convergence rounds: canonicalise the current groups and re-route
/// pinned to them. A pinned line whose canonical port is blocked comes
/// back unroutable and shrinks its group, so the rounds repeat (each
/// one re-spaces the shrunken groups and routes the dropped lines
/// free), bounded and deterministic. Every round's output is a candidate
/// for the best rank — a round that dashes lines never displaces a
/// fully-routed one. The rounds stop at the first canonical output
/// (rule 12 achieved); the repair epilogue of [`route_all`] still tries
/// to remove the dashed lines from the best result.
///
/// [`route_all`] runs them from two places: the pass loop's cycle
/// detection (the free dynamics repeat a choice vector — no fixed
/// point) and the epilogue after the loop (the free dynamics **wander**
/// without repeating, or settle on a non-canonical fixed point, and the
/// best is not canonical — the rounds get their chance anyway).
fn convergence_rounds(
    layout: &mut PortLayout,
    squares: &[Rectangle],
    lines: &[Line],
    pinned_choices: Vec<PortChoice>,
    best: &mut Option<RouteBest>,
    routed_best: &mut Option<RouteBest>,
    frozen: &[(u32, Vec<egui::Pos2>)],
) -> bool {
    let mut pinned_choices = pinned_choices;
    // The (line, rectangle, edge) triples a knocked-out line may not
    // exit from any more: the canonical placement of the pair it tried
    // is what knocked it out, so the free rounds send it somewhere
    // else instead of letting it re-join the same contested edge and
    // undo the exclusion. The triples are scoped to the knocked-out
    // line — the contested edges stay open to the other lines.
    let mut banned: Vec<(u32, u32, usize)> = Vec::new();
    for round in 0..CONVERGENCE_ROUNDS {
        respread_uneven_edges(layout, squares, lines, &pinned_choices);
        // Alternate pinned and free rounds: the pinned round holds the
        // groups on their canonical ports; a free round lets the lines
        // a pinned round knocked out (their canonical port was blocked)
        // re-join on the re-spaced board — the free round's re-spacing
        // then canonicalises the re-joined groups for the next pinned
        // round.
        let pins = (round % 2 == 0).then_some(pinned_choices.as_slice());
        let (routed, rchoices) = route_pass(layout, squares, lines, pins, &banned, &[], frozen);
        let canonical = rule12_holds(layout, squares, lines, &rchoices);
        consider(best, routed_best, &routed, &rchoices, canonical, squares);
        if canonical {
            // Rule 12 achieved: this round's output holds the canonical
            // spacing — stop the rounds (a later round would only re-run
            // the same dynamics). The repair epilogue still tries to
            // surface a fully-routed arrangement when this result dashes
            // lines.
            break;
        }
        if pins.is_some() {
            // Ban the knocked-out lines' tried edge pairs — for those
            // lines only.
            for c in &pinned_choices {
                if rchoices.iter().any(|r| r.line_id == c.line_id) {
                    continue;
                }
                if let Some(l) = lines.iter().find(|l| l.id == c.line_id) {
                    banned.push((c.line_id, l.from, c.from_edge));
                    banned.push((c.line_id, l.to, c.to_edge));
                }
            }
        }
        pinned_choices = rchoices;
    }
    // Whether any round knocked a line out (banned its tried edge pairs):
    // the pinned/free dynamics hit a wall — a line's canonical port was
    // sealed, so it came back unroutable and was excluded. That struggle
    // is the signal [`route_component`] uses to decide whether the bounded
    // repair runs its deeper search.
    !banned.is_empty()
}

/// The best routing result seen across the passes, the convergence
/// rounds and the repair of [`route_all`], with its rank key: rule-12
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
/// cycle-breaking pass of [`route_all`]),
/// every pinned line must connect through the given edge pair — the
/// rule-12 canonical ports the pin names — or it comes back unroutable.
/// `banned` lists the (line, rectangle, edge) triples no exit may use
/// (the convergence step's per-line exclusion of the knocked-out
/// lines' tried edges — a triple forbids **that line** from exiting
/// through the rectangle's edge, the edge stays open to the others).
/// Returns the results **in the input order** of `lines`, plus one
/// [`super::PortChoice`] per routable line (the port edges the route landed
/// on).
pub(crate) fn route_pass(
    layout: &PortLayout,
    squares: &[Rectangle],
    lines: &[Line],
    pins: Option<&[PortChoice]>,
    banned: &[(u32, u32, usize)],
    promote: &[u32],
    frozen: &[(u32, Vec<egui::Pos2>)],
) -> (Vec<RoutedLine>, Vec<PortChoice>) {
    #[cfg(test)]
    super::stats::note_pass();
    let mut by_id: Vec<&Rectangle> = squares.iter().collect();
    by_id.sort_by_key(|r| r.id);
    // The routing order: shortest center-to-center distance first, then
    // the lines' endpoint-rect geometry (the pure-geometry discriminator
    // — a relabeling of the line ids ties only true twins, rule 10),
    // then the line id (the deterministic priority the user confirmed).
    // The `promote` ids route **first** (before every other line, in the
    // same order among themselves): the retry of a pass that dashed
    // lines sends its knocked-out lines to the front, so they route
    // before the other lines wall them in (the geometry, not an input,
    // decides which lines those are — rule 10).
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
        usize::from(!promote.contains(&a.id))
            .cmp(&usize::from(!promote.contains(&b.id)))
            .then(
                dist_sq(a)
                    .total_cmp(&dist_sq(b))
                    .then(key_cmp(&rect_key(a.from), &rect_key(b.from)))
                    .then(key_cmp(&rect_key(a.to), &rect_key(b.to)))
                    .then(a.id.cmp(&b.id)),
            )
    });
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
    for line in order {
        // Safety: filtered by `ports_of` above.
        let ports = layout.ports_of(line.id).expect("filtered above");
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
