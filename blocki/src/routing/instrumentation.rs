//! Test-only instrumentation for the router: the `time` timing buckets
//! and the `stats` work counters. Extracted from the routing `mod.rs`
//! to keep the module face small — `mod.rs` re-exports both modules, so
//! every `super::stats::…` / `super::time::…` call site in the routing
//! modules and every `crate::routing::{stats, time}` path in the tests
//! keep resolving unchanged. The whole file is test-only: it is
//! declared `#[cfg(test)]`, and every instrumentation point in the
//! router is `#[cfg(test)]` too, so production builds compile all of
//! this away.
//! The canonical pipeline description lives in [`super`]'s header.

/// Test-only timing buckets: where the routing's wall-clock goes, in
/// nanoseconds, per named hot spot. Thread-local, reset/get like
/// [`stats`]; the `#[ignore]`d drag-timing harness in `routing_tests.rs`
/// prints them. Production builds compile all of this away (every
/// instrumentation point is `#[cfg(test)]`). The buckets **nest** by
/// design (a [`RouteLine`] total contains the grid/A\*/validation
/// buckets below it) — the harness reports them as-is.
#[cfg(test)]
pub(crate) mod time {
    use std::cell::Cell;
    use std::time::Instant;

    /// The instrumented hot spots (the names the harness prints).
    #[derive(Clone, Copy, PartialEq, Eq)]
    pub(crate) enum Bucket {
        /// [`Grid::new`](super::grid::Grid::new) — the per-combo grid
        /// build with its per-node passability loop.
        GridNew,
        /// The A\* search body ([`astar`](super::astar::astar)).
        Astar,
        /// [`Obstacles::new`](super::obstacles::Obstacles::new) — the
        /// per-line segment flattening + edge-ports build.
        ObstaclesNew,
        /// [`prefix_state`](super::ripup::prefix_state) — the probe
        /// path's from-scratch prefix rebuild.
        PrefixState,
        /// The finished-path validation (`path_valid` +
        /// `path_rule15_ok`, the centering gate's re-checks included).
        Validate,
        /// [`Obstacles::seg_clear`] — the per-ray obstacle test.
        SegClear,
        /// [`Obstacles::point_clear`] — the grid's per-node passability
        /// (inside [`Bucket::GridNew`]).
        PointClear,
        /// The rule-15 verdict calls inside A\* (bend placement +
        /// terminus).
        Rule15,
        /// The A\* hop simplicity test calls (rule 16 — the inline
        /// `hop_simple_walk` + `hop_stubs_clear` composition).
        HopSimple,
        /// [`route_line`](super::route::route_line) total (nests the
        /// buckets above).
        RouteLine,
    }

    const N: usize = 10;
    const IDX: [Bucket; N] = [
        Bucket::GridNew,
        Bucket::Astar,
        Bucket::ObstaclesNew,
        Bucket::PrefixState,
        Bucket::Validate,
        Bucket::SegClear,
        Bucket::PointClear,
        Bucket::Rule15,
        Bucket::HopSimple,
        Bucket::RouteLine,
    ];

    thread_local! {
        static NS: [Cell<u128>; N] = const {
            [
                Cell::new(0),
                Cell::new(0),
                Cell::new(0),
                Cell::new(0),
                Cell::new(0),
                Cell::new(0),
                Cell::new(0),
                Cell::new(0),
                Cell::new(0),
                Cell::new(0),
            ]
        };
    }

    fn idx(b: Bucket) -> usize {
        IDX.iter().position(|&x| x == b).expect("known bucket")
    }

    /// Reset all buckets (the start of a timing run).
    pub(crate) fn reset() {
        NS.with(|ns| {
            for c in ns {
                c.set(0);
            }
        });
    }

    /// The accumulated nanoseconds per bucket, in [`Bucket`] order.
    pub(crate) fn get() -> [u128; N] {
        NS.with(|ns| {
            let mut out = [0_u128; N];
            for (i, c) in ns.iter().enumerate() {
                out[i] = c.get();
            }
            out
        })
    }

    /// A stop-watch adding its elapsed time to its bucket on drop.
    pub(crate) struct Timer {
        bucket: Bucket,
        start: Instant,
    }

    impl Timer {
        pub(crate) fn new(bucket: Bucket) -> Self {
            Self {
                bucket,
                start: Instant::now(),
            }
        }
    }

    impl Drop for Timer {
        fn drop(&mut self) {
            let elapsed = self.start.elapsed().as_nanos();
            NS.with(|cells| cells[idx(self.bucket)].set(cells[idx(self.bucket)].get() + elapsed));
        }
    }
}

/// Test-only work counters: how much routing work a call costs, in
/// calls (not microseconds — deterministic, no wall-clock flakiness).
/// Thread-local, so parallel tests never mix their counts; the budget
/// regression test in `routing_tests.rs` resets, runs one `route_all`
/// and asserts the work stays within the bound. The production build
/// compiles all of this away.
#[cfg(test)]
pub(crate) mod stats {
    use std::cell::Cell;
    use std::cell::RefCell;
    use std::collections::HashSet;

    thread_local! {
        /// The forward-pass calls since the last [`stats::reset`].
        static PASSES: Cell<u64> = const { Cell::new(0) };
        /// The [`route_line`] calls since the last [`stats::reset`].
        static LINES: Cell<u64> = const { Cell::new(0) };
        /// The A\* searches since the last [`stats::reset`].
        static ASTARS: Cell<u64> = const { Cell::new(0) };
        /// The [`route_combo`](super::route::route_combo) calls.
        static COMBOS: Cell<u64> = const { Cell::new(0) };
        /// The combo calls whose input fingerprint was already seen in
        /// this run (the memoization opportunity — an estimate: the
        /// fingerprint is a hash, collisions would overcount).
        static COMBO_REPEATS: Cell<u64> = const { Cell::new(0) };
        /// The [`Grid::new`](super::grid::Grid::new) builds.
        static GRID_BUILDS: Cell<u64> = const { Cell::new(0) };
        /// The grid nodes built (xs × ys per grid).
        static GRID_NODES: Cell<u64> = const { Cell::new(0) };
        /// The weighted (phase-2) `route_combos` calls.
        static PHASE2: Cell<u64> = const { Cell::new(0) };
        /// The A\* state expansions (pops past the closed check).
        static EXPANSIONS: Cell<u64> = const { Cell::new(0) };
        /// The walk segments built by the per-expansion chain walks.
        static WALK_SEGS: Cell<u64> = const { Cell::new(0) };
        /// The combo input fingerprints seen since the last reset.
        static FINGERS: RefCell<HashSet<u64>> = RefCell::new(HashSet::new());
        /// The `seg_clear` calls.
        static SEGCLEARS: Cell<u64> = const { Cell::new(0) };
        /// The `point_clear` calls.
        static POINTCLEARS: Cell<u64> = const { Cell::new(0) };
        /// The rule-15 verdict calls inside A\*.
        static RULE15S: Cell<u64> = const { Cell::new(0) };
        /// The A\* hop simplicity test calls.
        static HOPS: Cell<u64> = const { Cell::new(0) };
    }

    /// Reset all counters (the start of a budget test).
    pub(crate) fn reset() {
        PASSES.with(|c| c.set(0));
        LINES.with(|c| c.set(0));
        ASTARS.with(|c| c.set(0));
        COMBOS.with(|c| c.set(0));
        COMBO_REPEATS.with(|c| c.set(0));
        GRID_BUILDS.with(|c| c.set(0));
        GRID_NODES.with(|c| c.set(0));
        PHASE2.with(|c| c.set(0));
        EXPANSIONS.with(|c| c.set(0));
        WALK_SEGS.with(|c| c.set(0));
        SEGCLEARS.with(|c| c.set(0));
        POINTCLEARS.with(|c| c.set(0));
        RULE15S.with(|c| c.set(0));
        HOPS.with(|c| c.set(0));
        FINGERS.with(|f| f.borrow_mut().clear());
    }

    /// The current counts: `(forward pass, route_line, astar)` calls.
    pub(crate) fn get() -> (u64, u64, u64) {
        (
            PASSES.with(|c| c.get()),
            LINES.with(|c| c.get()),
            ASTARS.with(|c| c.get()),
        )
    }

    pub(crate) fn note_pass() {
        PASSES.with(|c| c.set(c.get() + 1));
    }

    pub(crate) fn note_line() {
        LINES.with(|c| c.set(c.get() + 1));
    }

    pub(crate) fn note_astar() {
        ASTARS.with(|c| c.set(c.get() + 1));
    }

    /// The measurement counters: `(combos, combo_repeats, grid_builds,
    /// grid_nodes, phase2, expansions, walk_segs, seg_clears,
    /// point_clears, rule15s, hops)`.
    pub(crate) fn get_extra() -> [u64; 11] {
        [
            COMBOS.with(|c| c.get()),
            COMBO_REPEATS.with(|c| c.get()),
            GRID_BUILDS.with(|c| c.get()),
            GRID_NODES.with(|c| c.get()),
            PHASE2.with(|c| c.get()),
            EXPANSIONS.with(|c| c.get()),
            WALK_SEGS.with(|c| c.get()),
            SEGCLEARS.with(|c| c.get()),
            POINTCLEARS.with(|c| c.get()),
            RULE15S.with(|c| c.get()),
            HOPS.with(|c| c.get()),
        ]
    }

    /// Note one `seg_clear` / `point_clear` / rule-15 verdict /
    /// hop-test call (the fine-grained A\* breakdown).
    pub(crate) fn note_seg_clear() {
        SEGCLEARS.with(|c| c.set(c.get() + 1));
    }
    pub(crate) fn note_point_clear() {
        POINTCLEARS.with(|c| c.set(c.get() + 1));
    }
    pub(crate) fn note_rule15() {
        RULE15S.with(|c| c.set(c.get() + 1));
    }
    pub(crate) fn note_hop() {
        HOPS.with(|c| c.set(c.get() + 1));
    }

    /// Note one `route_combo` call with its input fingerprint (the
    /// repeat estimate).
    pub(crate) fn note_combo(fingerprint: u64) {
        COMBOS.with(|c| c.set(c.get() + 1));
        let repeated = FINGERS.with(|f| !f.borrow_mut().insert(fingerprint));
        if repeated {
            COMBO_REPEATS.with(|c| c.set(c.get() + 1));
        }
    }

    /// Note one `Grid::new` build with its node count.
    pub(crate) fn note_grid(nodes: usize) {
        GRID_BUILDS.with(|c| c.set(c.get() + 1));
        GRID_NODES.with(|c| c.set(c.get() + nodes as u64));
    }

    /// Note one weighted (phase-2) `route_combos` call.
    pub(crate) fn note_phase2() {
        PHASE2.with(|c| c.set(c.get() + 1));
    }

    /// Note one A\* state expansion with its walk length.
    pub(crate) fn note_expansion(walk_segs: usize) {
        EXPANSIONS.with(|c| c.set(c.get() + 1));
        WALK_SEGS.with(|c| c.set(c.get() + walk_segs as u64));
    }
}
