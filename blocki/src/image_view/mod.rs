//! The SVG image domain: the `ImageView` class — the render state (the
//! resvg texture and the rebuild bookkeeping), the view manipulation
//! (right-drag pan, wheel zoom, double-click reset, the aspect fit on
//! window resizes) and the save/load bridge for the `FileIo` class —
//! over the document from the [`crate::document`] module (the squares,
//! the lines between them, the view, the Add roll). The left-click tool
//! interactions (the Select / Add / Delete / Line / Color handling and
//! the tool cursors) live in the [`tools`] submodule, as methods on the
//! same `ImageView` state.
//!
//! The active tool is *not* owned here: the `Buttons` class owns it and
//! the app shell passes it to the interaction methods each frame. The
//! phantom-hold state is owned by the `Window` class (set by
//! `Window::move_or_resize`); `ImageView::update_add` reads and clears
//! it via the `ghost_gate` gate in the [`crate::input`] module.
//!
//! Also the image-geometry helper `image_rect`, the wheel-zoom speed
//! `ZOOM_SPEED`, and the per-frame tool-input bundle `ToolFrame` (the
//! tool-side counterpart of the pointer-side snapshot [`PointerFrame`]
//! — both are built by the app shell each frame). The Add-tool ghost
//! gate `primary_really_held` and the phantom-hold state `GrabRelease`
//! live in the [`crate::input`] module (shared with the window domain).
//!
//! **Routing runs on its own thread:** the whole-document routing
//! ([`crate::routing::route_all_cached`]) executes on a dedicated worker
//! thread ([`crate::routing::worker`]) so the UI keeps rendering and
//! reacting while a re-route is in flight — [`Self::pump_routing`]
//! (called at the top of [`Self::show_svg`]) adopts the finished results
//! and requests the current geometry, and [`Self::routed_lines`] hands
//! out the **last finished** routes, id-aligned to the document's lines
//! (a line whose route is not available yet draws the rule-11 dashed
//! fallback). The unit tests never spawn the worker and keep the
//! synchronous path — the same `route_all_cached`, bit-identical.

use eframe::egui;

use crate::document::{Clipboard, Document};
use crate::input::{GrabRelease, PointerFrame};
use crate::layout::{BOTTOM_MARGIN, IMAGE_TOP, MARGIN};
use crate::model::{
    DragState, HoverInfo, Line, MarqueeDrag, Rectangle, RectangleHint, Selection, Tool,
    screen_to_svg,
};
use crate::routing::{
    ComponentRouteCache, RouteKey, RoutedLine, RoutingJob, RoutingPoll, RoutingResult,
    RoutingWorker,
};
use crate::svg::{ScreenAids, build_screen_svg};
use crate::view::{
    RASTER_OVERSAMPLE, clamp_view, clampf, fit_view_aspect, needs_rebuild, needs_refit, reset_view,
    view_width_limits,
};

mod tools;

/// Wheel-zoom speed (per scroll pixel): the view is scaled by
/// `(-ZOOM_SPEED * scroll.y).exp()` (the zoom block in `show_svg`).
const ZOOM_SPEED: f32 = 0.001_f32;

/// The **Color** tool's per-frame input (the app shell builds it from
/// the `Buttons` state each frame): the color a click on a rectangle or
/// a placed line applies, and — while the Color button's dropdown is
/// open — its rect, which `update_color` excludes from its hit test (a
/// pointer over the open dropdown is not on the canvas).
#[derive(Clone, Copy)]
pub(crate) struct ColorTool {
    /// The color the **Color** tool's click applies — and the color the
    /// **Add** tool gives to each new square and the **Line** tool to
    /// each new line (one selected color, used by all three tools).
    pub color: egui::Color32,
    /// The open dropdown's rect (while it is open) — `None` while it is
    /// closed.
    pub menu: Option<egui::Rect>,
}

/// The per-frame tool input for the canvas (the app shell builds it
/// from the `Buttons` / `Window` state each frame): the active tool and
/// the **Color** tool's input ([`ColorTool`], owned by the `Buttons`
/// class), and the **Add** tool's phantom-hold state (owned by the
/// `Window` class). The tool-side counterpart of [`PointerFrame`], the
/// pointer-side snapshot from egui — bundling the three keeps
/// `show_svg` / `show_texture` on a narrow parameter list.
pub(crate) struct ToolFrame<'a> {
    /// The active tool (owned by the `Buttons` class).
    pub tool: Tool,
    /// The **Add** tool's phantom-hold state (owned by the `Window`
    /// class) — `update_add` reads and clears it via the `ghost_gate`
    /// gate in the [`crate::input`] module.
    pub grab: &'a mut GrabRelease,
    /// The **Color** tool's input (see [`ColorTool`]).
    pub color_tool: ColorTool,
}

// Texture raster strategy. Raster pass cost (resvg, measured 2026-11-21
// on this machine, 0–25 squares): dev profile 340² ≈ 21 ms, 680² ≈ 46 ms;
// release profile 340² ≈ 0.4 ms, 680² ≈ 1.5 ms. Run the app with
// `cargo run --release` — the unoptimized dev-profile resvg caps drags at
// ~20 fps, while release stays at 60+ fps even with a re-raster per frame.
//
// The texture always covers exactly the current view (no pan margin) and
// is rasterized at 2× the image side (896×816 px at the default window — a
// 2× supersample, one ~1.5 ms pass in release) in every state: at rest,
// while a square is being dragged, and while the image is panned.
// Rasterizing at a different scale during motion made the thin grid lines
// render ~2× fainter (0.35 units = 1.49 texture px at 2× vs 0.74 px at
// 1×), so the image visibly changed while dragging — a constant 2× keeps
// it identical in all states. The old 3×-margin 2040 px texture cost
// 200 ms per re-raster in the dev profile: the square drag ran at ~5 fps
// and kept dropping.

/// The render state: the rasterized SVG texture and the bookkeeping
/// that decides when it must be rebuilt.
struct RenderState {
    /// Region of the SVG (top-left + size) that the current texture covers
    /// — always exactly the view at the moment of the last rasterization.
    rendered: egui::Rect,
    /// Raster pixel size of the current texture (width, height): always
    /// 2× the image size (same appearance at rest and while
    /// dragging/panning); (0, 0) until the first successful render.
    tex_size: egui::Vec2,
    /// Image-area size (px) of the previous frame (`image_rect`): the
    /// caller of `fit_view_aspect` compares it with the current size so a
    /// window resize keeps the zoom level (SVG units per pixel)
    /// constant; `(0, 0)` before the first frame.
    img_size: egui::Vec2,
    /// Rasterized SVG (a window into the artwork around `rendered`). Owned so
    /// the GPU texture outlives the frame; rebuilt when the view leaves
    /// `rendered`, when it zooms in past the raster's 2× headroom (the
    /// texture would otherwise be displayed upscaled — blurry), a square is
    /// added/moved/resized, or the hover highlight changed
    /// (`content_dirty`), or the window size changes.
    svg_texture: Option<egui::TextureHandle>,
    /// Last SVG render error (if any).
    svg_error: Option<String>,
    /// `true` after a square was added, moved, or resized, or the hover
    /// highlight or the Add-tool placement preview changed: the SVG
    /// content changed, so the texture must be re-rasterized on the next
    /// frame.
    content_dirty: bool,
}

/// The route cache: the last [`crate::routing::route_all`]
/// result together with the **quantized geometry** key it was computed
/// for ([`RouteKey`] — the rects' quantized geometry and the lines'
/// (id, from, to) endpoint pairs; the colors are never read — rule 10).
/// The routing is a pure function of that geometry, so a cache hit is
/// exact — the hover hit tests and the re-raster reuse one routing per
/// document geometry instead of re-routing per frame (the router is the
/// expensive part of a frame on dense documents). A pure recolor keeps
/// the hit (the routing never reads the colors — the user-approved
/// behavior change), and a drag's sub-quantization move keeps it too
/// (the key is the **quantized** geometry — `route_all` quantizes its
/// input the same way, so the routes a re-route would produce are the
/// cached ones). A quantized-geometry change (a drag move across the
/// 0.01 grid, an add, a delete, a resize, a load) fails the key equality
/// and re-routes — incrementally: the [`ComponentRouteCache`] hands the
/// routing driver the components whose effective inputs (the quantized
/// scene rects, the component's own lines, the frozen routes of the
/// components routed before it) are bit-identical to the last run, so a
/// change localized to one component's lines re-runs that component
/// alone; a pure view change (pan, zoom, hover) keeps the hit.
///
/// **Where the routing runs:** on the app's frames the driver executes
/// on the dedicated worker thread ([`crate::routing::worker`]) — the
/// cache here then only holds the **last adopted** result (`key` +
/// `routed`; the worker owns the incremental `components` cache on its
/// own thread). The unit tests never spawn the worker and route
/// synchronously through this struct (the unchanged path — the same
/// `route_all_cached`, bit-identical).
struct RouteCache {
    /// The quantized-geometry key the cached routes were computed for
    /// (`None` before the first routing).
    key: Option<RouteKey>,
    /// The cached routes (one per document line, in its order).
    routed: Vec<RoutedLine>,
    /// The per-component cache the routing driver reuses on a key miss
    /// (see [`crate::routing::route_all_cached`]): one entry per
    /// line-connected component of the last run — its effective inputs
    /// plus the routes they produced. The routing module fills it (the
    /// driver and the plain `route_all` share one implementation); this
    /// struct only owns the instance. **The synchronous (test) path's
    /// cache** — the async path's driver runs on the worker thread and
    /// owns its own instance there (the reuse stays sequential and
    /// exact either way).
    components: ComponentRouteCache,
}

/// The async routing bookkeeping (the bridge to the routing worker
/// thread — see [`crate::routing::worker`]): the worker handle (`None`
/// in the unit tests and until the app shell's first frame spawns it
/// with the egui context — [`ImageView::ensure_routing_worker`] — the
/// synchronous path then), the **epoch** (bumped by
/// [`ImageView::apply_load`] — a wholesale document replacement: a
/// result for the pre-load document is stale and discarded), the
/// **generation** counter (one per job sent — echoed back in the
/// result), the stop-and-wait **in-flight** flag (at most one job runs
/// at a time — the UI requests the then-current geometry whenever the
/// adopted routes are stale and the worker is idle), and the
/// `egui::Context` clone the worker was spawned with (a dead worker is
/// respawned with it).
struct RoutingState {
    /// The worker handle (see above).
    worker: Option<RoutingWorker>,
    /// The document epoch (see above).
    epoch: u64,
    /// The next job's generation.
    next_generation: u64,
    /// Whether a job is in flight (the stop-and-wait gate).
    in_flight: bool,
    /// The repaint context for the worker (its wake-up signal — see
    /// [`crate::routing::worker`]).
    repaint: Option<egui::Context>,
}

impl RoutingState {
    /// The initial state: no worker (the synchronous path), epoch 0.
    fn new() -> Self {
        Self {
            worker: None,
            epoch: 0,
            next_generation: 0,
            in_flight: false,
            repaint: None,
        }
    }
}

/// The interaction state: the live pointer state — an in-flight pan,
/// square drag or marquee drag, the group selection, the hover hint,
/// the Add-tool placement preview, the Delete tool's hovered-line hint,
/// the Line tool's pending endpoint + dashed preview, and the
/// clipboard / paste-mode state (the copied group and the ghost
/// following the cursor while paste mode is armed).
/// (The active tool belongs to the `Buttons` class and the phantom-hold
/// state to the `Window` class.)
struct InteractionState {
    /// Right-drag panning of the whole image in progress. Kept while the
    /// button is held (even if the pointer leaves the image), like egui's
    /// drag capture; cleared when the button is released.
    panning: bool,
    /// Left-drag interaction with a square in progress: [`DragState::Move`]
    /// — the square is being moved (grabbed at its center; `ids` carries
    /// the moved ids, `ids[0]` the grabbed square);
    /// [`DragState::Resize`] — it is being resized (grabbed at its edges —
    /// a corner grabs both of its edges — with the fixed anchor and
    /// per-axis direction). Driven from raw
    /// primary-pointer state (like `panning` for the right button); held
    /// while the button is held, cleared on release.
    drag_state: Option<DragState>,
    /// The group selection: the ids of the selected rectangles and
    /// lines, built by the marquee on release (see `update_marquee`)
    /// and replaced by a center press on an unselected square (the
    /// Select tool's grab — a click on an unselected square makes it
    /// the selection). **Persists across tool switches** — you may
    /// select with one of the three marquee tools and act with
    /// another: the three tools act on the whole selection when their
    /// press target is in it (group move / group delete / group
    /// recolor). Cleared by a plain (no-movement) click on empty
    /// space, by the group delete (the whole selection is gone), and
    /// by `apply_load`. Passed to
    /// [`crate::svg::build_screen_svg`] as a screen aid (every selected
    /// square/line gets the shared hover highlight).
    selection: Selection,
    /// The in-flight marquee (rubber band) drag — screen coordinates, so
    /// a view change mid-drag keeps the band under the pointer (see
    /// [`MarqueeDrag`]). `None` when no drag is in progress. Active only
    /// for the three marquee tools (Select, Delete, Color): a switch to
    /// Add or Line clears it (the [`Self::selection`] persists). Driven
    /// from raw primary-pointer state (like `drag_state`); held while
    /// the button is held, resolved on release.
    marquee: Option<MarqueeDrag>,
    /// Hover highlight (screen aid): the frontmost square under the
    /// pointer with the edges the pointer is near — or the square being
    /// dragged with its edges — `None` when the pointer is not over a
    /// square. The Delete and Color tools reuse it for their target
    /// (the frontmost square under the pointer, no edges): they re-set
    /// it on their active path, because the Select tool's non-Select
    /// cleanup (`update_square_drag`'s early return) clears it every
    /// frame. Passed to [`crate::svg::build_screen_svg`], which draws the shared
    /// hover highlight *inside the SVG* — a 50%-opaque `#808080` rect,
    /// expanded by 5 screen pixels, with 5-px rounded corners (the
    /// `HOVER_HIGHLIGHT*` consts), on
    /// top of the hovered square (center) or of each selected edge
    /// (edge/corner — one bar per edge): nothing is drawn with egui,
    /// and the saved file (the `file_io` module's `build_save_svg`)
    /// never carries a hint.
    hint: Option<RectangleHint>,
    /// Delete- and Color-tool (screen aid): the id of the placed line
    /// the cursor is over (in empty image space — no square under the
    /// pointer). Drawn by [`crate::svg::build_screen_svg`] with the
    /// shared hover highlight **along the line itself** — a transparent
    /// round-capped `#808080` `<line>` at 50% opacity, widened by the
    /// same `HOVER_HIGHLIGHT_MARGIN_PX` margin (5 screen px) on each
    /// side, so the user sees which line a left
    /// press would remove (Delete) or recolor (Color).
    /// Co-owned by `update_delete` and `update_color` (the same idiom as
    /// the shared `hint` above): each is set on its tool's active path
    /// (every frame, while the pointer is inside the image) and cleared
    /// in its own early return when both owner tools are inactive (both
    /// early returns run every frame — see `show_texture` — the same
    /// invariant as the Add tool's ghost and the Line tool's aids;
    /// `clear_non_select_state` must not touch it, because that cleanup
    /// also runs every frame while the Delete or the Color tool is
    /// active), and in `apply_load` (the ids changed). Never saved (the
    /// `file_io` module's `build_save_svg` takes no line hint).
    line_hint: Option<u32>,
    /// Placement preview (screen aid): the ghost of the square a click
    /// with the **Add** tool would place — centered on the cursor, side
    /// `next_square_side` (the exact size the click will place —
    /// pre-rolled, consumed and re-rolled by `add_square_at`), the
    /// **Color** tool's selected color (the same one the click will
    /// apply); `None`
    /// when the Add tool is inactive, the pointer is off the image, or
    /// the button is really held (the commit frame and real holds — the
    /// phantom hold left by the eaten release of a native move/resize is
    /// not one; see the `Window`'s `grab_release` state).
    /// Passed to [`crate::svg::build_screen_svg`], which draws it
    /// *inside the SVG* as a 50%-opacity (`PREVIEW_OPACITY`) dashed
    /// `<rect>` after the squares (on top): nothing is drawn with egui,
    /// and the saved file (the `file_io` module's `build_save_svg`) never
    /// carries a preview.
    preview: Option<Rectangle>,
    /// Line tool (screen aid): the pending first endpoint — the id of
    /// the rectangle the first click selected (`None` while no line is
    /// being started). Filled with the pending-endpoint highlight
    /// (`FILL_PENDING`) by [`crate::svg::build_screen_svg`], so the user
    /// sees which rectangle the line would start from.
    line_pending: Option<u32>,
    /// Line tool (screen aid): the dashed preview — the `(pending,
    /// hovered, color)` of the line the next click would commit (the
    /// color is the one that line will get — the **Color** tool's
    /// selected color), or `None` (no pending endpoint, or the pointer
    /// is not over a *different* rectangle). Drawn *inside the SVG* as
    /// dashed `<polyline>` in that color along the candidate's routed
    /// route (the `routing` module — the dashed center-to-center
    /// `<line>` fallback when unroutable), on top of everything (see
    /// `build_screen_svg`); never saved (the `file_io` module's
    /// `build_save_svg` takes no pending endpoint or preview line).
    line_preview: Option<(u32, u32, egui::Color32)>,
    /// The **Ctrl-C** clipboard (see [`Clipboard`]): the deep copy of the
    /// last copied group — the selected rectangles and the lines whose
    /// both endpoint rectangles were selected. `None` until the first
    /// copy (`copy_selection` / `paste_arm`). **Persists across
    /// tool switches, pastes and loads** (the clipboard data is
    /// id-independent — a paste always re-issues fresh ids via
    /// [`Document::paste`] — so `apply_load` keeps it), for further
    /// pastes of the same group.
    clipboard: Option<Clipboard>,
    /// Paste mode armed (**Ctrl-V** — `paste_arm`): the clipboard's
    /// squares ghost at the cursor (see [`Self::paste_ghost`]) and a
    /// left click on the image commits the paste
    /// (`update_paste`, driven by `show_texture` — while armed, the
    /// paste interaction replaces the whole tool sequence, and only
    /// the pan/zoom stay live). Cleared by the commit click, by
    /// `cancel_paste` (the Escape key), and by `apply_load` — the ids
    /// changed under the armed group's feet; the clipboard itself
    /// survives the load.
    pasting: bool,
    /// Paste ghost (screen aid): the clipboard's copied rects anchored
    /// **bbox-center-on-cursor** ([`Clipboard::ghost_rects`], maintained
    /// by `update_paste` every frame while [`Self::pasting`] — `None`
    /// when the pointer is off the image), with the provisional id `0`
    /// (the same idiom as the Add tool's `preview`). Passed to
    /// [`crate::svg::build_screen_svg`], which draws one translucent
    /// (`PREVIEW_OPACITY`) rect per ghost square after the squares (on
    /// top); never saved.
    paste_ghost: Option<Vec<Rectangle>>,
}

/// The SVG image: the document being edited (`doc`), its rasterized
/// texture and rebuild bookkeeping (`render`), and the live pointer
/// state (`interaction`).
///
/// The active tool is owned by the `Buttons` class (passed in per
/// frame); the phantom-hold state is owned by the `Window` class
/// (threaded through `update_add` as [`crate::input::GrabRelease`]).
pub struct ImageView {
    /// The document being edited: squares, lines, view, the next-Add
    /// roll, RNG.
    doc: Document,
    /// The rasterized SVG texture and when it must be rebuilt.
    render: RenderState,
    /// The live pointer state (pan, drag, hint, preview).
    interaction: InteractionState,
    /// The hover readout (see [`HoverInfo`]): the element under the
    /// cursor and its SVG position — recomputed every frame in
    /// `show_texture` (whatever the active tool), drawn by the shell
    /// right of the Delete button (`crate::buttons::hover_label`);
    /// `None` when the pointer is off the image (or while the raster
    /// failed — the texture-less branch of `show_svg` clears it).
    hover_readout: Option<HoverInfo>,
    /// The cached routes of the placed lines (see [`RouteCache`]).
    routes: RouteCache,
    /// The async routing bookkeeping (see [`RoutingState`]): the worker
    /// thread handle, the epoch/generation counters, the stop-and-wait
    /// flag and the repaint context.
    routing: RoutingState,
}

impl ImageView {
    /// Construct the image view from a fixed RNG seed: the app shell
    /// seeds from the system time (so "Add" differs between runs); the
    /// unit tests use a constant. The document starts empty with the
    /// first Add click's side already rolled (`Document::new`), so the
    /// placement preview can show it before the first click.
    pub fn from_seed(seed: u64) -> Self {
        Self {
            doc: Document::new(seed),
            render: RenderState {
                rendered: egui::Rect::NOTHING,
                tex_size: egui::vec2(0.0_f32, 0.0_f32),
                img_size: egui::vec2(0.0_f32, 0.0_f32),
                svg_texture: None,
                svg_error: None,
                content_dirty: false,
            },
            interaction: InteractionState {
                panning: false,
                drag_state: None,
                selection: Selection::default(),
                marquee: None,
                hint: None,
                line_hint: None,
                preview: None,
                line_pending: None,
                line_preview: None,
                clipboard: None,
                pasting: false,
                paste_ghost: None,
            },
            hover_readout: None,
            routes: RouteCache {
                key: None,
                routed: Vec::new(),
                components: ComponentRouteCache::new(),
            },
            routing: RoutingState::new(),
        }
    }

    /// The hover readout (the [`HoverInfo`] field of the same name):
    /// the element under the cursor and its SVG position — what the
    /// shell draws right of the Delete button
    /// (`crate::buttons::hover_label`); `None` when the pointer is off
    /// the image (the label then draws nothing).
    pub fn hover_readout(&self) -> Option<HoverInfo> {
        self.hover_readout
    }

    /// The placed lines' routes — the [`crate::routing::route_all`]
    /// result for the current geometry, cached (see [`RouteCache`]): a
    /// frame whose **quantized** document geometry did not change
    /// reuses the last routing without touching the router — a pure
    /// recolor (rule 10: the routing never reads the colors) and a
    /// sub-quantization drag move (the key quantizes the geometry the
    /// way `route_all` does) both keep the hit. The owned clone keeps
    /// the callers free of borrow entanglement (the vectors are small —
    /// a handful of lines with a few points each).
    ///
    /// **Two paths** (see [`RoutingState`]):
    /// - **Async (the app's frames — a worker exists):** never blocks —
    ///   the **last finished** routes, id-aligned to the document's
    ///   lines ([`Self::adopted_routes`]): while a re-route is in flight
    ///   the picture keeps the previous routing (stale-then-snap), and
    ///   a line whose route is not available yet (added or deleted
    ///   mid-flight) draws the rule-11 dashed fallback until its route
    ///   arrives. The pump ([`Self::pump_routing`], called at the top of
    ///   [`Self::show_svg`]) keeps the worker fed.
    /// - **Sync (the unit tests — no worker):** routes right here
    ///   (unchanged — the same `route_all_cached` with this struct's
    ///   `components` cache, bit-identical to the worker's output; the
    ///   `stats`-based cache tests read the test thread's counters).
    pub(crate) fn routed_lines(&mut self) -> Vec<RoutedLine> {
        if self.routing.worker.is_some() {
            return self.adopted_routes();
        }
        let key = crate::routing::route_key(&self.doc.squares, &self.doc.lines);
        if self.routes.key.as_ref() != Some(&key) {
            // The key miss re-routes — incrementally: the driver reuses
            // the components whose effective inputs are bit-identical to
            // the last run (see [`RouteCache::components`]).
            self.routes.routed = crate::routing::route_all_cached(
                &self.doc.squares,
                &self.doc.lines,
                &mut self.routes.components,
            );
            self.routes.key = Some(key);
        }
        self.routes.routed.clone()
    }

    /// The adopted routes **id-aligned** to the document's lines (the
    /// async path's read — see [`Self::routed_lines`]): one route per
    /// line, in the document's line order. The adopted result was
    /// computed for the geometry of its job, which the document may have
    /// moved past since — a line whose id has a route keeps it (the
    /// stale-then-snap drawing: the route is geometrically stale while a
    /// re-route is in flight), and a line **without** a route (added or
    /// re-numbered mid-flight) comes back [`RoutedLine::unroutable`] —
    /// the rule-11 dashed center-to-center fallback — until the worker's
    /// next result covers it. (A matching [`RouteKey`] implies an
    /// identical line set — the key carries the (id, from, to) pairs —
    /// so in steady state the alignment is the identity.)
    fn adopted_routes(&self) -> Vec<RoutedLine> {
        let by_id: std::collections::HashMap<u32, &RoutedLine> =
            self.routes.routed.iter().map(|r| (r.id, r)).collect();
        self.doc
            .lines
            .iter()
            .map(|line| match by_id.get(&line.id) {
                Some(routed) => (*routed).clone(),
                None => RoutedLine::unroutable(line.id),
            })
            .collect()
    }

    /// Spawn the routing worker thread if it is not running yet (the app
    /// shell calls this every frame with the egui context — the worker
    /// needs the context clone for its repaint wake-up, see
    /// [`crate::routing::worker`]). The unit tests never call it and keep
    /// the synchronous path. A dead worker (the pump's
    /// [`RoutingPoll::Dead`]) is dropped here and respawned with the
    /// stored context — the UI never silently downgrades to blocking
    /// routing.
    pub(crate) fn ensure_routing_worker(&mut self, ctx: &egui::Context) {
        if self.routing.worker.is_some() {
            return;
        }
        self.routing.repaint = Some(ctx.clone());
        self.routing.worker = Some(RoutingWorker::spawn(self.routing.repaint.clone()));
    }

    /// The per-frame routing pump (the async bridge — see
    /// [`crate::routing::worker`]): **adopt** the finished worker
    /// results (a result whose epoch is stale — a load replaced the
    /// document while its job was in flight — is discarded; a dead
    /// worker is respawned), then **request** a routing of the current
    /// geometry when the adopted routes are stale and no job is in
    /// flight (stop-and-wait: at most one job runs at a time — the
    /// channel is unbounded and the UI never blocks; the request carries
    /// owned clones of the scene). Never touches the router directly —
    /// the routing runs on its own thread, so this is O(lines) per frame
    /// whatever the document's density.
    fn pump_routing(&mut self) {
        // 1. Poll for finished results (non-blocking; the worker is busy
        //    routing while a job is in flight — `Empty` is the common
        //    outcome).
        let mut adopted: Option<RoutingResult> = None;
        let mut dead = false;
        match self.routing.worker.as_ref() {
            Some(worker) => loop {
                match worker.poll() {
                    RoutingPoll::Result(result) => {
                        // The worker finished the job — free the slot
                        // whatever the epoch (a stale result is dropped
                        // below, not adopted).
                        self.routing.in_flight = false;
                        if result.epoch == self.routing.epoch {
                            adopted = Some(result);
                        }
                    }
                    RoutingPoll::Empty => break,
                    RoutingPoll::Dead => {
                        dead = true;
                        break;
                    }
                }
            },
            // No worker (the tests / before the first frame): the
            // synchronous path owns the routing — nothing to pump.
            None => return,
        }
        if dead {
            // The worker thread is gone (a panic unwound it — the
            // release profile's `panic = "abort"` turns it into a
            // process abort, as a panic on the UI thread always was):
            // respawn with the stored context — never downgrade to
            // blocking routing. (`ensure_routing_worker` is the
            // fallback when no context is stored — it runs every frame.)
            self.routing.worker = None;
            self.routing.in_flight = false;
            if let Some(ctx) = self.routing.repaint.clone() {
                self.routing.worker = Some(RoutingWorker::spawn(Some(ctx)));
            }
        }
        // 2. Adopt the result (the last one for the current epoch): the
        //    picture's routes change, so the texture must be re-rasterized
        //    — `content_dirty` fires the re-raster this very frame
        //    (`show_svg` calls the pump before `reraster_if_needed`).
        if let Some(result) = adopted {
            let changed = self.routes.key.as_ref() != Some(&result.key);
            self.routes.key = Some(result.key);
            self.routes.routed = result.routed;
            if changed {
                self.render.content_dirty = true;
            }
        }
        // 3. Request the current geometry when the adopted routes are
        //    stale and the worker is idle (stop-and-wait).
        if self.routing.in_flight {
            return;
        }
        let Some(worker) = self.routing.worker.as_ref() else {
            // Dead with no context to respawn with — `ensure_routing_worker`
            // (every frame) picks it up.
            return;
        };
        let key = crate::routing::route_key(&self.doc.squares, &self.doc.lines);
        if self.routes.key.as_ref() == Some(&key) {
            return;
        }
        let job = RoutingJob {
            epoch: self.routing.epoch,
            generation: self.routing.next_generation,
            key,
            squares: self.doc.squares.clone(),
            lines: self.doc.lines.clone(),
        };
        self.routing.next_generation += 1;
        if worker.send(job).is_ok() {
            self.routing.in_flight = true;
        }
    }

    /// Show the dynamically generated SVG image, below the two top button
    /// rows (row 1, top right: Minimize / Fullscreen / Close; row 2:
    /// Save / Load / Add / Line / Color / Select / Delete):
    ///
    /// - **left-drag** on a square's *center* moves that square; on its
    ///   *outline band* resizes it (a square is a `<rect>` inside the SVG —
    ///   nothing is drawn with the egui painter). Hovering the center
    ///   highlights the square's fill, hovering the outline band highlights
    ///   its outline — both inside the SVG — so the user sees what a left
    ///   press will do
    /// - **right-drag** over the image pans the whole image (the viewBox),
    ///   limited to the placeable region — the `MAX_VIEW`×`MAX_VIEW` square
    ///   centered on the canvas (`[WORLD_MIN, WORLD_MAX]²`); zoomed out to
    ///   `MAX_VIEW` the whole region is visible and panning is a no-op
    /// - **scroll wheel** over the image zooms (cursor-anchored; the zoom
    ///   limits are applied per image aspect — `view_width_limits` — so
    ///   width *and* height stay inside `MIN_VIEW`..=`MAX_VIEW` SVG
    ///   units, view kept inside the placeable region)
    /// - **double-click** resets the view to the whole 160×160 canvas at
    ///   the image's aspect (`reset_view`; exactly `0 0 160 160` for a
    ///   square image)
    ///
    /// Rendering: the texture always covers exactly the current view and
    /// is rasterized at 2× the image size (a 2× supersample, one ~1.5 ms
    /// resvg pass in release; ~46 ms in the unoptimized dev profile — run
    /// `cargo run --release` for smooth drags) in every state — at rest
    /// and while a square is being
    /// dragged/resized or the image is panned — so the image looks exactly
    /// the same while dragging as at rest. The texture is rebuilt when the
    /// view *leaves* the rendered region (a zoom-out, or a pan past its
    /// edge), a square is added/moved/resized, or the hover highlight
    /// changed (`content_dirty`), or the window size changes. Zooming
    /// *in* or panning within the rendered region does not re-raster,
    /// either: the UV sub-rect below crops the existing texture to the
    /// view — still sharp while that crop is a downsample (a zoom-in of at
    /// most `RASTER_OVERSAMPLE`×, the raster's headroom). Past that
    /// headroom the display would upsample the texture and the image turns
    /// blurry (the classic zoom-out → zoom-in blur: the zoom-out
    /// re-rasterized at the large region, and zooming back in then
    /// upsamples it), so a view more than 2× inside the rendered region
    /// triggers one re-raster at its own size, restoring the full 2×
    /// supersample (`view_past_zoom_in_headroom`).
    ///
    /// `tool_frame` is the per-frame tool input (see [`ToolFrame`]):
    /// the active tool (owned by the `Buttons` class) — the
    /// tool-driven square handling below reads it; the `Window`'s
    /// phantom-hold state, threaded through to `update_add` (which
    /// reads and clears it via the `ghost_gate` gate in the
    /// [`crate::input`] module); and the **Color** tool's input (the
    /// selected color and the open dropdown's rect — `None` while it is
    /// closed; see [`ColorTool`]) — `update_color` excludes a pointer
    /// over the open dropdown (the swatch claims are registered after
    /// the canvas claim, but the tool updates are claim-free),
    /// `update_add` colors the new square (and its preview) with the
    /// selected color, and `update_line` gives each new line (and its
    /// preview) the selected color.
    pub fn show_svg(&mut self, ui: &mut egui::Ui, img: egui::Rect, tool_frame: ToolFrame<'_>) {
        // The async routing pump (see `pump_routing`): adopt the finished
        // worker results — a fresh routing re-rasterizes this very frame
        // (the pump runs before `reraster_if_needed`) — and request a
        // routing of the current geometry when the adopted routes are
        // stale. Never blocks: the routing runs on its own thread, so
        // the UI keeps rendering and reacting while it works.
        self.pump_routing();

        // The two top button rows (row 1, top right: Minimize / Fullscreen /
        // Close; row 2: Save / Load / Add / Line / Color / Select / Delete)
        // span
        // y 10–76, so
        // the image starts 10 px below them (y 86) and never overlaps the
        // buttons. The image is rectangular and follows the window's
        // shape (`image_rect`): at the default 508×464 window it is
        // 488×370 and ends at y 456, 8 px above the bottom border, all
        // four corners inside the rounded window. The rect is computed once
        // in `App::update` (the same one the window-drag / resize-band hit
        // tests use) and passed in, so rendering and hit-testing share one
        // source of truth.
        let aspect = self.fit_view(img);

        // Skip the button rows' space: the image starts `IMAGE_TOP` (y 86)
        // below the top of the panel — the two rows (y 10–76) plus the
        // 10 px gap (the same geometry `image_rect` places the rect at).
        ui.add_space(IMAGE_TOP);
        // The texture covers exactly the current view and is always
        // rasterized at 2× the image size (both dimensions) (a 2×
        // supersample, one ~1.5 ms pass in release) — the same in every
        // state, so the image looks identical while dragging or panning
        // as at rest (a 1× raster during motion made the thin grid lines
        // render ~2× fainter and shimmer).
        let raster = egui::vec2(
            img.width() * RASTER_OVERSAMPLE,
            img.height() * RASTER_OVERSAMPLE,
        );
        self.reraster_if_needed(ui, raster, img);

        // The handle is cloned out before the layout closure so the
        // closure body can take `&mut self` without overlapping the
        // borrow of `self.render.svg_texture` (the handle is cheap to clone —
        // epaint's refcounted texture).
        let texture = self.render.svg_texture.clone();
        ui.with_layout(
            egui::Layout::top_down(egui::Align::Center),
            |ui| match texture {
                Some(texture) => self.show_texture(ui, texture, img, aspect, tool_frame),
                None => {
                    // No canvas this frame — `show_texture` never ran,
                    // so the hover readout would be stale: clear it
                    // (the label draws nothing until the raster works
                    // again).
                    self.hover_readout = None;
                    ui.colored_label(
                        egui::Color32::RED,
                        format!("SVG error: {}", self.render.svg_error.as_deref().unwrap_or_default()),
                    );
                }
            },
        );
    }

    /// Enforce the aspect invariant (uniform scale, no distortion): the
    /// view keeps the image area's aspect ratio. Re-fit when the window's
    /// size or shape changed (or a loaded view has a foreign aspect); any
    /// resize keeps the zoom level — SVG units per pixel — constant (the
    /// view scales with the image size, `self.render.img_size` being the
    /// previous frame's size). The 0.5 px size and 0.1 % aspect
    /// tolerances keep this a no-op on ordinary frames. Returns the
    /// image's aspect (`view_h / view_w`).
    fn fit_view(&mut self, img: egui::Rect) -> f32 {
        let aspect = img.height() / img.width(); // invariant: = view_h / view_w
        if needs_refit(self.doc.view, aspect, self.render.img_size, img.size()) {
            self.doc.view =
                fit_view_aspect(self.doc.view, aspect, self.render.img_size, img.size());
        }
        self.render.img_size = img.size();
        aspect
    }

    /// Re-rasterize the SVG texture when the view *left* the rendered
    /// region (a zoom-out, or a pan past its edge), when it zoomed *in*
    /// past the raster's 2× headroom (displaying the region's 2× raster
    /// cropped to the view would upsample it — the zoom-out → zoom-in
    /// blur), when the SVG content changed (a square added/moved, the
    /// hover hint changed — `content_dirty`), when the raster size
    /// changed (window resize), or on the first frame / after an error.
    ///
    /// `img_rect` is the image area's rect for the screen→SVG mapping of
    /// the held marquee (the `ScreenAids` marquee is an SVG-units rect —
    /// see [`Self::marquee_svg_rect`]); the selection is passed as-is
    /// (ids only).
    fn reraster_if_needed(&mut self, ui: &mut egui::Ui, raster: egui::Vec2, img_rect: egui::Rect) {
        let region = self.doc.view;
        // The pure geometry condition is `needs_rebuild` (unit-tested in
        // `view_tests.rs`). The `svg_texture.is_none()` disjunct stays
        // here: it is the first frame and the retry after a failed raster
        // (the failed texture was dropped) — it depends on the texture's
        // existence, not on the geometry.
        let needs_render = self.render.svg_texture.is_none()
            || needs_rebuild(
                self.render.rendered,
                self.doc.view,
                self.render.tex_size,
                raster,
                self.render.content_dirty,
            );
        if needs_render {
            // Free the old GPU texture before uploading the new one.
            self.render.svg_texture = None;
            let aids = ScreenAids {
                hint: self.interaction.hint,
                line_hint: self.interaction.line_hint,
                preview: self.interaction.preview,
                pending: self.interaction.line_pending,
                preview_line: self.interaction.line_preview,
                // The group-selection aids: the selection (always — its
                // ids draw the shared highlight on every selected
                // square/line) and the held marquee as an SVG-units
                // rect (see `marquee_svg_rect`). The paste ghost
                // (maintained by `update_paste` while paste mode is
                // armed — one translucent rect per ghost square).
                selection: self.interaction.selection.clone(),
                marquee: self.marquee_svg_rect(img_rect),
                paste_ghost: self.interaction.paste_ghost.clone(),
            };
            // The cached routes (one routing per document geometry —
            // see `routed_lines`), shared with the hover hit tests:
            let routed = self.routed_lines();
            let svg = build_screen_svg(&self.doc.squares, &self.doc.lines, region, raster, aids, Some(&routed)); // grid + hover hints + add preview + line pending/preview, no metadata
            let size_hint = egui::SizeHint::Size(raster.x as u32, raster.y as u32);
            match egui_extras::image::load_svg_bytes_with_size(svg.as_bytes(), Some(size_hint)) {
                Ok(image) => {
                    let handle =
                        ui.ctx()
                            .load_texture("squares", image, egui::TextureOptions::LINEAR);
                    self.render.rendered = region;
                    self.render.tex_size = raster;
                    self.render.svg_texture = Some(handle);
                    self.render.content_dirty = false;
                    self.render.svg_error = None;
                }
                Err(err) => {
                    self.render.svg_error = Some(err);
                }
            }
        }
    }

    /// The held marquee as an **SVG-units** rect (the [`ScreenAids`]
    /// marquee), or `None` when no drag is in progress (see
    /// [`Self::marquee_band`]).
    fn marquee_svg_rect(&self, img_rect: egui::Rect) -> Option<egui::Rect> {
        self.interaction
            .marquee
            .map(|m| self.marquee_band(m, img_rect))
    }

    /// The marquee band as an **SVG-units** rect: both screen corners
    /// mapped with [`screen_to_svg`] at the current view (the drag is
    /// stored in screen coordinates, so a view change mid-drag keeps the
    /// band under the pointer); `Rect::from_min_max` normalizes the
    /// corner order (a drag may run in any direction). Shared by the
    /// screen aid ([`Self::marquee_svg_rect`]) and the release selection
    /// (`update_marquee` in `tools`).
    fn marquee_band(&self, m: MarqueeDrag, img_rect: egui::Rect) -> egui::Rect {
        egui::Rect::from_min_max(
            screen_to_svg(self.doc.view, img_rect, m.start),
            screen_to_svg(self.doc.view, img_rect, m.current),
        )
    }

    /// Show the rasterized texture at the image size (rectangular,
    /// following the window's shape — see `image_rect`), cropped to the
    /// current view, and run the per-frame interaction on the canvas:
    /// right-drag pan, wheel zoom, double-click reset, and the
    /// tool-driven square handling.
    fn show_texture(
        &mut self,
        ui: &mut egui::Ui,
        texture: egui::TextureHandle,
        img: egui::Rect,
        aspect: f32,
        tool_frame: ToolFrame<'_>,
    ) {
        let ToolFrame {
            tool,
            grab,
            color_tool,
        } = tool_frame;
        // The visible view is a sub-rect of the rendered region.
        // egui UV (0,0) = top-left, (1,1) = bottom-right, and both
        // egui and SVG grow downward, so the mapping is direct.
        let u0 = (self.doc.view.min.x - self.render.rendered.min.x) / self.render.rendered.width();
        let v0 = (self.doc.view.min.y - self.render.rendered.min.y) / self.render.rendered.height();
        let u1 = (self.doc.view.max.x - self.render.rendered.min.x) / self.render.rendered.width();
        let v1 = (self.doc.view.max.y - self.render.rendered.min.y) / self.render.rendered.height();
        let uv_rect = egui::Rect::from_min_max(egui::pos2(u0, v0), egui::pos2(u1, v1));

        let img_response = ui.add(
            egui::Image::new(&texture)
                .fit_to_exact_size(img.size())
                .uv(uv_rect),
        );
        let img_rect = img_response.rect;

        // Claim the image area with a click-and-drag interaction
        // *before* the buttons (so they win over it). Window-drag
        // is claim-free (raw pointer), so this registration
        // position does not arbitrate it — over the image the
        // `window_action_at` hit test loses the window move —
        // but the claim provides hover, zoom, and double-click;
        // moving squares (left-drag) and panning (right-drag)
        // are driven from raw pointer state below.
        let canvas = ui.interact(
            img_rect,
            egui::Id::new("svg_image_area"),
            egui::Sense::click_and_drag(),
        );

        // Pan the whole image: right-drag (see `update_pan`).
        self.update_pan(ui, img_rect);

        // Wheel zoom (see `update_zoom`).
        self.update_zoom(ui, &canvas, img_rect, aspect);

        // The hover readout (see `update_hover_readout`): the element
        // under the cursor and its SVG position — the text the shell
        // draws right of the Delete button. Runs every frame whatever
        // the tool **and** the paste mode (both branches below keep it
        // live — the pointer is just as meaningful while a paste is
        // armed).
        self.update_hover_readout(ui, img_rect, color_tool.menu);

        // **Paste mode** (Ctrl-V armed — see `InteractionState::pasting`
        // and `update_paste`): while armed, the paste interaction owns
        // the frame **instead of** the tool sequence below — the marquee
        // and the five tool updates and the double-click view reset are
        // all skipped (the commit click must not also run a tool action
        // — with the Add tool active it would place a second square),
        // and `update_paste` maintains the ghost and consumes the commit
        // click. The pan and the zoom above stay live (a right-drag pan
        // or a wheel zoom during paste mode just re-anchors the ghost —
        // `update_paste` recomputes it from the pointer and the current
        // view every frame).
        if self.interaction.pasting {
            self.update_paste(ui, img_rect);
        } else {
            // Double-click view reset (see `reset_view_on_double_click`).
            self.reset_view_on_double_click(&canvas, aspect, tool);

            // The marquee (rubber band, Select/Delete/Color tools): a left
            // press on EMPTY image space starts it, the release builds the
            // group selection (see `update_marquee`). It runs **before** the
            // five tool updates below: its empty-space test is the exact
            // complement of the Delete/Color press actions (a square or a
            // line under the cursor), and running it first means that test
            // sees the same document the tools will act on — run after
            // `update_delete`, a press that deleted the square under the
            // cursor would read as empty (the square is gone) and start a
            // marquee on the very press that acted.
            self.update_marquee(ui, img_rect, tool, color_tool.menu);

            // Squares (left mouse): the Select tool moves them
            // (center) or resizes them (outline band) and
            // highlights them on hover (see `update_square_drag`);
            // the Add tool places a new square at the cursor
            // position (see `update_add`); the Delete tool removes
            // the highlighted (frontmost) square under the cursor
            // (or a placed line in empty image space — see
            // `update_delete`); the Line tool only adds lines between
            // two rectangles (see `update_line`); the Color tool
            // recolors the highlighted (frontmost) rectangle under
            // the cursor — or a placed line in empty image space —
            // to the selected color (see `update_color`)
            // — it runs last, so the Select tool's non-Select cleanup
            // (the `hint` clear in `update_square_drag`'s early
            // return) happens before it sets the shared hint.
            self.update_square_drag(ui, img_rect, tool);
            self.update_add(ui, img_rect, tool, grab, color_tool.color);
            self.update_delete(ui, img_rect, tool);
            self.update_line(ui, img_rect, tool, color_tool.color);
            self.update_color(ui, img_rect, tool, color_tool);
        }
    }

    /// Wheel-zoom over the image: scrolling scales the view about the
    /// cursor (triggers one re-raster, since the zoom changed). Gated on
    /// `contains_pointer` (a geometric hit test), not `hovered` — see
    /// `round_button`: after a native window move/resize the primary
    /// button is stuck "held", so `hovered` goes dead and would silently
    /// disable wheel-zoom until the next real click.
    fn update_zoom(
        &mut self,
        ui: &mut egui::Ui,
        canvas: &egui::Response,
        img_rect: egui::Rect,
        aspect: f32,
    ) {
        if !canvas.contains_pointer() {
            return;
        }
        let scroll = ui.input(|i| i.raw_scroll_delta);
        if scroll.y == 0.0_f32 {
            return;
        }
        // Wheel up (scroll.y > 0) zooms in (smaller view).
        let zoom = (-ZOOM_SPEED * scroll.y).exp();
        // Anchor on the raw pointer position, which is available even
        // while the primary button is stuck "held" (`canvas.hover_pos()`
        // needs `hovered()`).
        let anchor = ui
            .input(|i| i.pointer.interact_pos())
            .unwrap_or(img_rect.center());
        // The SVG point under the cursor must stay under it:
        let anchor_view = screen_to_svg(self.doc.view, img_rect, anchor);
        // The zoom limits are per image aspect, so that *both* view
        // dimensions stay inside MIN_VIEW..=MAX_VIEW (see
        // `view_width_limits`):
        let (min_w, max_w) = view_width_limits(aspect);
        let new_w = clampf(self.doc.view.width() * zoom, min_w, max_w);
        let new_h = new_w * aspect;
        self.doc.view = egui::Rect::from_min_size(
            egui::pos2(
                anchor_view.x - (anchor.x - img_rect.min.x) * (new_w / img_rect.width()),
                anchor_view.y - (anchor.y - img_rect.min.y) * (new_h / img_rect.height()),
            ),
            egui::vec2(new_w, new_h),
        );
        // Zooming about the cursor may push the view outside the placeable
        // region (e.g. zooming out near a corner); keep it inside
        // [WORLD_MIN, WORLD_MAX]² (see `clamp_view`).
        self.doc.view = clamp_view(self.doc.view);
    }

    /// Reset the view to the whole 160×160 canvas on a double-click
    /// (`reset_view`; exactly `0 0 160 160` for a square image) — Select
    /// tool only: in the Add tool a double-click would place two squares,
    /// so it must not also reset the view (and in the Delete tool the
    /// first click already removed the square under the cursor).
    fn reset_view_on_double_click(&mut self, canvas: &egui::Response, aspect: f32, tool: Tool) {
        if tool == Tool::Select && canvas.double_clicked() {
            self.doc.view = reset_view(aspect);
        }
    }

    /// Pan the whole image with the **right** mouse button.
    ///
    /// egui's core interaction system does not distinguish which button
    /// started a drag (`PointerEvent::Pressed` ignores the button), so the
    /// canvas claim above cannot tell a right-drag from a left one. The pan
    /// is therefore driven directly from the pointer state: it starts when
    /// the secondary button is pressed over the image area and keeps going
    /// while it is held (even if the pointer leaves the image, like egui's
    /// drag capture), stopping when the button is released.
    /// Left-drag is reserved for moving the squares.
    ///
    /// The pan is limited to the placeable region: after each step the view
    /// is clamped to stay inside `[WORLD_MIN, WORLD_MAX]²` (the
    /// `MAX_VIEW`×`MAX_VIEW` square centered on the canvas, see
    /// [`crate::view::clamp_view`]), so the image can never be dragged out of the region
    /// where squares can be placed — at maximum zoom-out the whole region is
    /// visible and panning is a no-op.
    pub fn update_pan(&mut self, ui: &mut egui::Ui, img_rect: egui::Rect) {
        let frame = PointerFrame::snapshot(ui);
        if frame.secondary_pressed && frame.pos.is_some_and(|p| img_rect.contains(p)) {
            self.interaction.panning = true;
        }
        if frame.secondary_released {
            self.interaction.panning = false;
        }
        if self.interaction.panning {
            // Points per SVG unit at the current zoom; move the viewBox
            // against the pointer.
            let scale = img_rect.width() / self.doc.view.width();
            self.doc.view = self
                .doc
                .view
                .translate(egui::vec2(-frame.delta.x / scale, -frame.delta.y / scale));
            // The pan is limited to the placeable region (see `clamp_view`).
            self.doc.view = clamp_view(self.doc.view);
        }
    }

    /// The save inputs for the `FileIo` class (`FileIo::save`): the
    /// document — the squares, the lines between them, and the current
    /// view — plus the raster
    /// size (`tex_size`, always 2× the image rect, set by `show_svg`),
    /// so the saved file uses exactly the same raster convention as the
    /// screen.
    pub(crate) fn save_inputs(&self) -> (&Document, egui::Vec2) {
        (&self.doc, self.render.tex_size)
    }

    /// The adopted routes for the save path (`FileIo::save`): `Some`
    /// only when the cached routing matches the **current** geometry
    /// (the steady state — the worker caught up after the last edit), so
    /// the saved file's polylines ride the worker's result with **zero
    /// routing work** on the save; `None` when the routes are stale or
    /// absent — the save then builds its own routing (the synchronous
    /// fallback, the pre-async behavior).
    pub(crate) fn save_routes(&self) -> Option<Vec<RoutedLine>> {
        let key = crate::routing::route_key(&self.doc.squares, &self.doc.lines);
        if self.routes.key.as_ref() != Some(&key) {
            return None;
        }
        // A matching key implies an identical line set (the key carries
        // the (id, from, to) pairs) — the alignment is the identity; the
        // same helper keeps the save and the screen reads consistent.
        Some(self.adopted_routes())
    }

    /// Apply a loaded image (for the `FileIo` class, `FileIo::load`):
    /// replace the current squares and lines with `squares` and `lines`
    /// (ids already reassigned `1..n` in document order by the parser)
    /// and restore the saved `view`; drop any in-flight interaction —
    /// an in-flight drag, a right-drag pan, a held marquee, and the Line
    /// tool's pending endpoint / preview — the group selection (the ids
    /// changed), and the stale hover hint and the Delete tool's line
    /// hint (the ids changed); **cancel paste mode** (the armed ghost
    /// follows the ids the load just re-numbered — but the **clipboard
    /// itself survives**: its data is id-independent, `Document::paste`
    /// always re-issues fresh ids, so the copied group can still be
    /// pasted into the loaded image);
    /// mark the content dirty so the texture is rebuilt on the next
    /// frame.
    pub(crate) fn apply_load(
        &mut self,
        squares: Vec<Rectangle>,
        lines: Vec<Line>,
        view: egui::Rect,
    ) {
        self.doc.squares = squares;
        self.doc.lines = lines;
        self.doc.view = view;
        self.doc.add.next_id = self.doc.squares.len() as u32 + 1;
        self.doc.add.next_line_id = self.doc.lines.len() as u32 + 1;
        self.interaction.drag_state = None;
        self.interaction.panning = false;
        self.interaction.selection = Selection::default();
        self.interaction.marquee = None;
        self.interaction.hint = None;
        self.interaction.line_hint = None;
        self.interaction.line_pending = None;
        self.interaction.line_preview = None;
        // Paste mode is cancelled (its ghost went with the stale ids);
        // the clipboard is kept — id-independent data (see above).
        self.interaction.pasting = false;
        self.interaction.paste_ghost = None;
        // The async routing: the ids changed under any in-flight job's
        // feet — bump the epoch (the pre-load job's result is discarded
        // when it arrives instead of being adopted — the fresh ids
        // 1..n could otherwise collide with the old ones) and drop the
        // adopted routes (they describe the pre-load document): the
        // loaded picture draws the dashed fallback until the next pump
        // requests — and the worker delivers — its first routing.
        self.routing.epoch += 1;
        self.routes.key = None;
        self.routes.routed = Vec::new();
        self.render.content_dirty = true;
    }
}

/// On-screen rect (px) of the SVG image for a window of the given size:
/// `MARGIN` (10 px) on the left and right, below the two button rows
/// (`IMAGE_TOP` = y 86), and `BOTTOM_MARGIN` (8 px) above the bottom
/// border — `(10, 86)` to `(width − 10, height − 8)`, with each
/// dimension floored at 10 px. The image is therefore *rectangular* —
/// it follows the window's shape (no more square). At the default
/// 508×464 window it is 488×370 (bottom edge y 456, all four corners
/// inside the rounded window).
pub(crate) fn image_rect(width: f32, height: f32) -> egui::Rect {
    const MIN_SIZE: f32 = 10.0_f32;
    let w = (width - 2.0_f32 * MARGIN).max(MIN_SIZE);
    let h = (height - IMAGE_TOP - BOTTOM_MARGIN).max(MIN_SIZE);
    egui::Rect::from_min_max(
        egui::pos2(MARGIN, IMAGE_TOP),
        egui::pos2(MARGIN + w, IMAGE_TOP + h),
    )
}

// `pub(crate)` so `tools`' tests can reuse the `image()` fixture
// defined in the test file (the `sample_rectangle` pattern in `model`).
#[cfg(test)]
#[path = "../../test/image_view_tests.rs"]
pub(crate) mod tests;
