//! The route cache's state: the [`RouteKey`] the [`super::route_all`]
//! result is cached under (the **quantized geometry only** — rule 10:
//! the routing never reads the colors, and the quantization absorbs a
//! drag's sub-precision f32 accumulation) and — since the per-component
//! reuse — the [`ComponentRouteCache`] the routing driver fills: one
//! entry per line-connected component, its **effective inputs** (the
//! quantized scene rects, the component's own lines, the frozen routes
//! of the components routed before it) plus the routes they produced.
//! The cached path and the plain [`super::route_all`] path share **one
//! implementation** ([`super::route_all_impl`]): the driver looks each
//! component's inputs up here and reuses the entry when all three are
//! bit-identical — `route_component` is a pure function of its inputs,
//! so the reuse is exact and the result stays bit-identical to a fresh
//! [`super::route_all`].
//!
//! The entry also carries the **learned order** the rip-up free phase
//! converged on ([`super::RipupReport::order`]) — metadata, never a
//! reuse input: a hit returns the cached routes untouched, and the
//! stored order is the same one a cold run over the same inputs
//! learns. The reuse is therefore **exact memoization** — bit-identical
//! effective inputs give bit-identical routes *and* the same learned
//! order — and deliberately **not** a learning accelerator across
//! changed inputs: nearest-neighbor order seeding is **not** done (rule
//! 10: the routes must stay a pure function of the geometry — a
//! history-dependent seed would make identical geometries route
//! differently and break the drag anti-drift guard).

use eframe::egui;

use super::canonical::quantize_squares;
use super::RoutedLine;
use crate::model::{Line, Rectangle};

/// The [`super::route_all`] result's cache key: the **quantized geometry
/// only** — every rect's geometry (id, center, size — **not** the color)
/// and every line as an (id, from, to) endpoint pair (**not** the
/// color), each in the document's order.
///
/// Rule 10 (REQUIREMENTS.md): the routing never reads the colors — every
/// diagram with the same placement and connections looks the same — so a
/// pure recolor keeps the cache (the user-approved behavior change: the
/// old key compared the whole `squares`/`lines` vectors field-by-field
/// and over-invalidated on a recolor on purpose). The geometry is
/// quantized onto the file format's 2-decimal grid first
/// ([`quantize_squares`] — exactly the geometry a load rebuilds from the
/// saved file, and exactly what [`super::route_all`] quantizes its input
/// with), so a drag's sub-precision f32 accumulation (a move below the
/// 0.01 grid) keeps the cache too: a re-route would quantize the moved
/// rect back onto the same grid points and produce the cached routes.
///
/// The line **directions** stay in the key (the conservative choice):
/// rule 10 makes dropping them correct as well —
/// [`super::canonical_orientations`] erases the input direction before
/// routing — but the app never rewrites a line's `from`/`to` after
/// creation (the paste remap keeps the roles), so keeping them costs
/// nothing in practice and keeps the key a superset of what the routing
/// reads.
#[derive(Clone, PartialEq, Debug)]
pub(crate) struct RouteKey {
    /// The quantized rect geometry per rect, in the document's order:
    /// (id, center, size) — the color is never read (rule 10).
    rects: Vec<(u32, egui::Pos2, egui::Vec2)>,
    /// The lines per line, in the document's order: (id, from, to) — the
    /// color is never read (rule 10); the direction stays in the key
    /// (conservative — see above).
    lines: Vec<(u32, u32, u32)>,
}

/// The [`RouteKey`] of a scene: the quantized geometry the router reads
/// ([`super::route_all`] quantizes exactly this way —
/// [`quantize_squares`]). Cheap per call (a handful of rects: one
/// [`round2`](crate::file_io::round2) per edge plus the two small key
/// vectors), so `ImageView::routed_lines` can afford it every frame.
pub(crate) fn route_key(squares: &[Rectangle], lines: &[Line]) -> RouteKey {
    let squares = quantize_squares(squares);
    RouteKey {
        rects: squares
            .iter()
            .map(|r| (r.id, r.center, r.size))
            .collect(),
        lines: lines.iter().map(|l| (l.id, l.from, l.to)).collect(),
    }
}

/// The per-component route cache: one [`ComponentEntry`] per
/// line-connected component of the last routed scene — the component's
/// **effective inputs** (the quantized scene rects — every rect of the
/// scene binds its clearance zone for every route — the component's own
/// lines, and the frozen routes of the components routed before it)
/// plus the routes [`super::route_component`] produced for them and
/// the **learned order** the run converged on.
///
/// The cached path and the plain [`super::route_all`] path share **one
/// implementation** ([`super::route_all_impl`]): the driver looks each
/// component's inputs up here and reuses the entry when all three are
/// bit-identical — `route_component` is a pure function of its inputs,
/// so the reuse is exact and the whole result stays bit-identical to a
/// fresh [`super::route_all`] (the anti-drift guard: the drag test in
/// `image_view_tests.rs` compares the incrementally cached result
/// against a fresh `route_all` at every drag step). The pool is
/// **rebuilt per run** — one entry per current component, an entry that
/// matched nothing is dropped — so the cache never grows with the drag
/// history. Carrying the learned order changes none of that (the
/// pool-rebuilt-per-run property stays — the cache never grows with
/// the drag history) and never enters the reuse condition.
///
/// The entry also carries the **learned order** (the rip-up free
/// phase's converged line order — [`super::RipupReport::order`]):
/// metadata that makes a warm hit provably the same routing a cold run
/// would do — bit-identical inputs ⇒ bit-identical routes *and* the
/// same learned order. Seeding a reroute's order from the nearest
/// cached entry across **changed** inputs is deliberately rejected
/// (rule 10: the routes must stay a pure function of the geometry — a
/// history-dependent seed would make identical geometries route
/// differently and break the anti-drift guard above).
///
/// The reuse condition is deliberately the **full** input equality: the
/// grid carries every scene rect's inflated edges as candidate
/// coordinates in every component's search (only the frozen routes stay
/// out of the hug coordinates — see `grid.rs`), so a rect moving even
/// far away can in principle renumber another component's nodes and
/// flip its tie-breaks — "this component is unaffected by that rect" is
/// not provable without re-running it. A component is reused only when
/// `route_component` would be handed bit-identical inputs.
#[derive(Default)]
pub(crate) struct ComponentRouteCache {
    /// The entries of the last run, in the routing order (the routing
    /// driver — `pipeline::route_all_impl`, the one implementation both
    /// the plain and the cached paths run — fills it).
    pub(super) entries: Vec<ComponentEntry>,
}

impl ComponentRouteCache {
    /// The empty cache (the first routing fills it).
    pub(crate) fn new() -> Self {
        Self::default()
    }
}

/// One component's cached result: its effective inputs, the routes
/// they produced and the **learned order** the rip-up free phase
/// converged on (see [`ComponentRouteCache`]).
pub(super) struct ComponentEntry {
    /// The quantized scene rects' geometry the component was routed
    /// against — the full set, every rect binding its clearance zone for
    /// every route: (id, center, size) per rect, in the scene's order.
    /// The colors are never read (rule 10 — pinned by
    /// `the_picture_is_invariant_under_colors`).
    rects: Vec<(u32, egui::Pos2, egui::Vec2)>,
    /// The component's own lines (canonical orientation — what
    /// `route_component` reads): (id, from, to) per line, in the
    /// component's order. The colors are never read (rule 10).
    lines: Vec<(u32, u32, u32)>,
    /// The frozen routes of the components routed before it (the
    /// crossing-line detour obstacles).
    frozen: Vec<(u32, Vec<egui::Pos2>)>,
    /// The routes `route_component` produced (in the input order of
    /// `lines`) — the driver scatters them back to the global input
    /// order and extends the frozen obstacles from them.
    pub(super) routes: Vec<RoutedLine>,
    /// The **learned order** the component's rip-up free phase
    /// converged on (line ids — the [`super::RipupReport::order`] of
    /// the run that recorded the entry, the base order when no swap
    /// ran). Metadata only: [`ComponentEntry::matches`] never reads it
    /// (the reuse condition is the full input equality, unchanged) and
    /// a hit returns the cached routes untouched — the order records
    /// that a warm hit is the same routing a cold run would do. Read
    /// by the tests only (the production entry carries it as the
    /// memoization record).
    #[allow(dead_code)]
    pub(super) order: Vec<u32>,
}

impl ComponentEntry {
    /// The entry for `route_component`'s run over `lines` (the
    /// component's lines, canonical orientation) against the `rects`
    /// (the quantized scene) and `frozen`, with the routes the run
    /// produced and its **learned order** (the [`super::RipupReport`]
    /// the component router returned — the metadata a warm hit keeps
    /// proving it is the same routing a cold run would do).
    pub(super) fn new(
        rects: &[Rectangle],
        lines: &[Line],
        frozen: &[(u32, Vec<egui::Pos2>)],
        routes: Vec<RoutedLine>,
        order: Vec<u32>,
    ) -> Self {
        Self {
            rects: rects.iter().map(|r| (r.id, r.center, r.size)).collect(),
            lines: lines.iter().map(|l| (l.id, l.from, l.to)).collect(),
            frozen: frozen.to_vec(),
            routes,
            order,
        }
    }

    /// Whether re-running `route_component` on the current inputs would
    /// give the cached routes: all three effective inputs are
    /// bit-identical to the entry's — `route_component` is a pure
    /// function of them, so the reuse is exact. The rects and the lines
    /// compare as the geometry the routing reads (id/center/size and
    /// id/from/to — the colors are never read, rule 10); the frozen
    /// routes compare in full (they are pure geometry).
    pub(super) fn matches(
        &self,
        rects: &[Rectangle],
        lines: &[Line],
        frozen: &[(u32, Vec<egui::Pos2>)],
    ) -> bool {
        self.rects.len() == rects.len()
            && self
                .rects
                .iter()
                .zip(rects.iter())
                .all(|((id, center, size), r)| *id == r.id && *center == r.center && *size == r.size)
            && self.lines.len() == lines.len()
            && self
                .lines
                .iter()
                .zip(lines.iter())
                .all(|((id, from, to), l)| *id == l.id && *from == l.from && *to == l.to)
            && self.frozen.as_slice() == frozen
    }
}