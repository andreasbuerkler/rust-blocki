# Developer & agent instructions

How to work on this codebase. What the app **is and does** is described in
[FEATURES.md](FEATURES.md); what it **must satisfy** (user-confirmed
invariants and the hard constraints) is in [REQUIREMENTS.md](REQUIREMENTS.md).
The current class diagram is [DIAGRAM.md](DIAGRAM.md).

These three files together are the project documentation — keep them in sync
with the code (see [Conventions](#conventions)).

## Workflow

Plan before code — in this order:

1. **Plan first:** restate the goal in one line, read the relevant code and
   [FEATURES.md](FEATURES.md) / [REQUIREMENTS.md](REQUIREMENTS.md), and
   divide the task into ordered sub-steps. Settle the plan before writing
   code.
2. **Execute the sub-steps in order:** one after the other — finish a
   sub-step and verify it (build, `cargo test`, the relevant checks) before
   starting the next. Re-plan if reality diverges.
3. **Report:** what changed, how each sub-step was verified, what stays
   open — including decisions made that were not explicitly asked for.

A trivial one-line fix may skip the explicit plan; verification and the
report still apply.

## Project structure

A small Rust GUI demo with [eframe](https://github.com/emilk/egui) 0.29,
split into small modules:

| Module | Responsibility |
|---|---|
| [src/main.rs](../src/main.rs) | entry point only: window options + `App::new` |
| [src/app.rs](../src/app.rs) | the thin `App` shell composing the four domain classes, spawning the async routing worker on the first frame (`ensure_routing_worker` — the worker needs the egui context clone for its repaint wake-up; see `routing/worker.rs`), routing Save/Load clicks, the Ctrl-C/Ctrl-V/Escape clipboard keys — the pure `clipboard_keys` detection (the layered egui-winit clipboard-shortcut handling — see the Gotchas — read before the panel closure — there are no text widgets anywhere, so they are consumed globally and the system clipboard is untouched), the active tool and the phantom-hold state between them, and the row-2 hover readout wiring (`buttons::hover_label` draws the `ImageView`'s per-frame readout right of Delete) |
| [src/window.rs](../src/window.rs) | the `Window` class: window move/resize bands, band cursor, Close/Minimize/Fullscreen buttons, `WIN_*`/`RESIZE_*` consts |
| [src/buttons.rs](../src/buttons.rs) | the `Buttons` class: Save/Load/tool buttons, active tool, the Color tool's selected color and its 9-color dropdown (`color_menu`/`color_menu_rect`), `button_rows` two-row geometry, `round_button` (the `*_icon` draws live in `icons`), the row-1 center file-name label (`file_name_label` — `"{name} — {version}",` the format version always fully visible), the row-2 hover readout label (`hover_label`/`hover_label_text` — the cursor's SVG coordinates + the hovered rect/line id, right-aligned in the `HOVER_LABEL_WIDTH` strip `button_rows` reserves right of Delete), and the `Tooltips` collector (the button hover texts — geometric gate, drawn last, on top) |
| [src/document.rs](../src/document.rs) | the `Document` class: the squares, the lines between them, the view, the **Add** roll machinery (`AddState`: the next square/line ids, the pre-rolled placement side, the xorshift64* RNG) and the group machinery of the selection feature: the **clipboard** (`Clipboard` — the copied group, `ghost_rects`/`bbox_center` — the paste ghost anchored bbox-center-on-cursor — with `clipboard_for` (only the lines with both endpoints selected), `paste` (fresh ids, remapped lines, the pasted group as the new selection), `remove_group` and `set_selection_color`) |
| [src/image_view/mod.rs](../src/image_view/mod.rs) | the `ImageView` class (over the `Document`): the render state (the SVG texture + its screen-aid content), the **route cache** (`RouteCache` + `routed_lines` — the `route_all` result keyed on the **quantized** document geometry (`routing::RouteKey` — the rects' geometry and the lines' (id, from, to) pairs, no colors — rule 10: a pure recolor and a sub-quantization drag move keep the hit; a grid-crossing change re-routes once, incrementally: the `ComponentRouteCache` reuses the components whose effective inputs — the quantized scene rects, the component's lines, the frozen routes — are bit-identical): the hover hit tests and the re-raster share one routing per geometry, not one per frame — a pure view change never re-routes — and the **async routing** (`RoutingState` + `pump_routing` at the top of `show_svg`: the whole-document routing runs on the dedicated worker thread (`routing/worker.rs`) so the UI never blocks — the pump adopts the finished results (epoch/generation identity; a load bumps the epoch, a pre-load job's result is discarded) and requests the current geometry when the adopted routes are stale and the worker is idle — stop-and-wait; `routed_lines` hands out the **last finished** routes id-aligned to the document's lines — a line without a route yet draws the rule-11 dashed fallback until the worker's result covers it; the unit tests never spawn the worker and keep the synchronous path unchanged — the same `route_all_cached`, bit-identical), view manipulation (zoom/pan, the double-click reset), the IO bridge (`save_inputs`, `save_routes` — the save reuses the adopted routing only when its key matches the current geometry, else the save builds its own, `apply_load` — which clears the selection and cancels paste mode, the clipboard surviving, and bumps the routing epoch), `image_rect`, the per-frame tool-input bundle (`ToolFrame` + `ColorTool`), the interaction state's selection/marquee/clipboard/paste fields (`Selection`/`MarqueeDrag`/`Clipboard`), the marquee's screen→SVG mapping (`marquee_svg_rect`) and the `show_texture` paste-mode branch (while armed, `update_paste` replaces the marquee, the five tool updates and the double-click reset — pan/zoom stay live), the **hover readout** state (`hover_readout` + the getter — recomputed every frame in `show_texture` whatever the tool and the paste mode — `buttons::hover_label` draws it right of Delete; cleared on the texture-less branch), and the `tools` submodule |
| [src/image_view/tools.rs](../src/image_view/tools.rs) | the `ImageView` tool interactions: the five tool updates (`update_square_drag` — the group-aware center grab — / `update_add` / `update_delete` — the group delete — / `update_line` / `update_color` — the group recolor —), the **marquee** (`update_marquee` — the rubber-band group selection of Select/Delete/Color) and **paste mode** (`update_paste` — the ghost + the commit click) plus the key-driven clipboard trio (`copy_selection`/`paste_arm`/`cancel_paste`), their grab/hint/drag/delete helpers (`move_group`, `delete_selected_group`, `drop_from_selection`, `marquee_selection`, `line_svg_points`, …), the `clear_*` cleanups and `update_tool_cursor`, as methods on `ImageView`; `hit_line` consumes the route cache's routes (no per-frame re-route) through the pure `line_hit_at` the tool-independent **hover readout** (`update_hover_readout` — the pure `hover_readout_at`: the square-over-line precedence, the image-rect/menu gates, the SVG-coordinate mapping, the bare-coordinate read over empty image space — the text `buttons::hover_label` draws right of Delete) also rides |
| [src/input.rs](../src/input.rs) | the shared pointer-input layer: `PointerFrame` (the per-frame pointer snapshot), the pure `primary_really_held` gate (real hold vs. phantom hold), and `GrabRelease` (the `Window`'s phantom-hold state after a native move/resize) |
| [src/file_io.rs](../src/file_io.rs) | the `FileIo` class: the native Save/Load dialogs, `std::fs` read/write, the saved-file format (the save flavor of the SVG build plus the strict `<metadata>` JSON schema and its parser — version-gated by `FILE_FORMAT_VERSION` (the crate `version` in [Cargo.toml](../Cargo.toml) — the single source of truth, read at compile time via `env!("CARGO_PKG_VERSION")`; bump there: patch with every change, minor when the saved file changes, major on user request; load compares major.minor only), `file_format_version_string`, `check_version`, `round2` — the 2-decimal rounding, the single source of the format's precision, reused by `routing::quantize_squares`) and the Save/Load feedback status; the save rides the `ImageView`'s adopted routing when its key matches the current geometry — the async worker's result, zero routing work on the save — and builds its own when the routing is stale or absent (`ImageView::save_routes`) |
| [src/layout.rs](../src/layout.rs) | window layout geometry: the shared button-rows/image margins, row height, row gaps and bottom margin — the single source of truth for the y 10–38 / y 48–76 button rows and the y 86 image top |
| [src/feedback.rs](../src/feedback.rs) | the shared Save/Load feedback status shown next to the icon buttons: `Feedback` + the `FEEDBACK_SECS` timeout |
| [src/icons.rs](../src/icons.rs) | the ten button icon draws: a simple shape picture of each function (row 2 in `buttons`, row 1 in `window`), each matching `round_button`'s draw arguments (the Add and Color draws take the selected color while their tool is active, the button foreground otherwise) |
| [src/model.rs](../src/model.rs) | shapes, tools, hit-testing, resize math, the group selection (`Selection`, `select_in_rect` — the fully-inside rule) and the marquee (`MarqueeDrag`, `MARQUEE_CLICK_THRESHOLD_PX`, `is_marquee_click`, `marquee_press_is_empty`), domain consts |
| [src/routing/mod.rs](../src/routing/mod.rs) | the routing module's face — `RoutedLine` + the re-exports keeping `crate::routing::*` flat — and **its `//!` header holds the canonical description of the whole pipeline** (the phases, the acceptance, the repair, the known approximations); every submodule's header points back to it |
| [src/routing/pipeline.rs](../src/routing/pipeline.rs) | the whole-document driver: `route_all`/`route_all_cached` (quantize, canonicalize, split into `line_components`, run the pipeline per component in the shortest-connection-first order), `route_preview` (the Line tool's preview: the candidate routed **once** against the placed picture — the frozen-obstacle approximation), `route_component_with_report` (the thin delegate), `base_order_of` (the base order) and `consider` (the acceptance ranking) |
| [src/routing/ripup.rs](../src/routing/ripup.rs) | the rip-up run: `route_component_ripup_with_report` (the component router), `run_passes` (the one forward-pass loop the pipeline and the repair's zero-budget candidate passes ride on), the canonicalization dynamics, `RipupCtx` and `ripup_cap` |
| [src/routing/repair.rs](../src/routing/repair.rs) | the bounded dep-removal repair tail: `repair_pass` (the re-pinned candidate passes at a zero swap budget), `REPAIR_BUDGET`/`REPAIR_BUDGET_DEP_PASS`, the per-pair budget slices |
| [src/routing/cache.rs](../src/routing/cache.rs) | the route cache: `RouteKey`/`route_key` (the quantized-geometry-only whole-scene key) and `ComponentRouteCache`/`ComponentEntry` (the exact per-component memoization) |
| [src/routing/route.rs](../src/routing/route.rs) | the per-line routing: `route_line` (the keeping-first two-phase combo search, over the per-line grid memo — the keeping-first phases' duplicate grid builds resolve to one build), `route_combos`/`route_combo` (the deterministic trial order + the memoized combo), `path_valid` (the hard-rule validation) |
| [src/routing/astar.rs](../src/routing/astar.rs) | the A\* search over the candidate grid ((node, direction) states, the cost tiers, `rule15_terminus_verdict`) |
| [src/routing/grid.rs](../src/routing/grid.rs) | the sparse orthogonal candidate grid of one routing run (the bend coordinates + the per-node passability) |
| [src/routing/obstacles.rs](../src/routing/obstacles.rs) | the obstacle set one line routes against (the rects at `RECT_CLEARANCE` Euclidean distance, the routed polylines at `LINE_CLEARANCE`, the rule-15 bend table, the edge-ports table) |
| [src/routing/rule15.rs](../src/routing/rule15.rs) | the rule-15 verdicts: the bend table, the coupling frames, `rule15_pair_verdict`/`rule15_bend_verdict`, the departure counts |
| [src/routing/ports.rs](../src/routing/ports.rs) | the port layout: `PortLayout` (the candidate ports on every edge of both endpoint rectangles, evenly spaced along each shared edge) |
| [src/routing/canonical.rs](../src/routing/canonical.rs) | the canonical representation: `quantize_squares`, `canonical_orientations`, the geometry order keys |
| [src/routing/geometry.rs](../src/routing/geometry.rs) | the point/segment primitives and the obstacle tests (the clearances, the crossings, the rule-16 simplicity reads) |
| [src/routing/conflict.rs](../src/routing/conflict.rs) | the rip-up blocker analysis: `unroutable_blockers`, `departing_partners`, `BLOCKER_PROBE_CAP` |
| [src/routing/centering.rs](../src/routing/centering.rs) | the rule-8 centering pass: `center_bends` |
| [src/routing/spacing.rs](../src/routing/spacing.rs) | the rule-12 re-spacing: `respread_uneven_edges`, `rule12_holds` |
| [src/routing/consts.rs](../src/routing/consts.rs) | the router's shared constants (the clearances, the stub length, the A\* cost scales) |
| [src/routing/instrumentation.rs](../src/routing/instrumentation.rs) | test-only: the `stats` work counters and the `time` timing buckets |
| [src/routing/worker.rs](../src/routing/worker.rs) | the **async routing bridge**: `RoutingWorker` (one dedicated thread named `blocki-routing` — owns a persistent `ComponentRouteCache`, receives `RoutingJob`s over an mpsc channel, runs `route_all_cached`, sends back `RoutingResult` and wakes the UI via an `Option<egui::Context>` repaint clone), the job/result structs (the **epoch** + **generation** identity — a load bumps the epoch, stale results are discarded) and `RoutingPoll` (`Result`/`Empty`/`Dead` — the non-blocking UI-side poll; a dead worker is respawned, never downgraded to blocking routing) |
| [src/view.rs](../src/view.rs) | view/zoom/pan/aspect math |
| [src/svg.rs](../src/svg.rs) | the on-screen SVG build (`build_screen_svg` with the `ScreenAids` screen-aid bundle — the hover/line hints, the Add ghost, the Line pending/preview, the group **selection** highlight, the **paste ghosts** and the **marquee** — on top of the shared `build_svg` builder; the placed lines' routes are an optional argument — the screen path passes the `ImageView`'s cached `route_all` result, the save path and the tests route internally) + the square render-style consts (incl. the `MARQUEE_*` dash/gap/width consts) + `outline_color` (the fill-derived square outline — 30% darker per channel, lighter where darkening is impossible) |

**Dependencies:** `eframe` 0.29, `egui_extras` 0.29 (with the `svg`
feature), `rfd` 0.15 (native file dialogs), `serde` + `serde_json`
(saved-file metadata).

**Tests:** one `<module>_tests.rs` per module in
[test/](../test/), pulled into the crate as
`crate::<module>::tests` by a `#[path]` declaration at the end of each
`src/<module>.rs` (the why and the gotcha are in [Testing](#testing)).

## Build & run

```sh
cd blocki
env -u RUSTUP_TOOLCHAIN cargo run               # RUSTUP_TOOLCHAIN is broken on this machine — always unset it
env -u RUSTUP_TOOLCHAIN cargo build --release   # size-optimized profile (~9 MB vs ~220 MB debug)
env -u RUSTUP_TOOLCHAIN cargo test              # unit tests
```

**Run the app with `--release`.** Dev-profile resvg is ~30× slower per
re-raster (~46 ms vs ~1.5 ms per pass), so drags stutter in the
unoptimized build.

The `[profile.release]` in [Cargo.toml](../Cargo.toml) (lto, strip,
`panic=abort`) is intentional for binary size — keep it.

## Testing

`cargo test` runs the unit tests; keep them green (see
[Conventions](#conventions)).

They live in [test/](../test/) — one `<module>_tests.rs` per
module — pulled into the crate as `crate::<module>::tests` by a
`#[cfg(test)] #[path = "../test/<module>_tests.rs"] mod tests;`
declaration at the end of the corresponding `src/<module>.rs` (one level
deeper for the `image_view` module's files: `#[path =
"../../test/image_view_tests.rs"]` and `#[path =
"../../test/tools_tests.rs"]`, and for the routing module's `worker`
submodule: `src/routing/worker.rs` pulls in
`test/routing_worker_tests.rs` the same way). The crate is
binary-only with no lib target, so tests must stay in-crate to see
`pub(crate)` items. The folder is `test/` (singular) on purpose: cargo
auto-detects `tests/` (a file directly there would become a separate
integration test crate), so the `test/` files are compiled solely through
the `#[path]` declarations. `model`'s test module is declared `pub(crate)` so the
other modules' tests can reuse its `sample_rectangle` fixture.

**Gotcha:** deleting or renaming a `#[path]` declaration silently orphans
that test file — it stops being compiled into the crate with no error (see
[Gotchas](#gotchas-egui-029)).

**Coverage:** the SVG builder (grid-only render, grid-free save, one
`<rect>` per square with its fill-derived outline, the `outline_color`
derivation (30% darker per channel, lighter where darkening is impossible),
custom viewBox/raster size, the shared hover highlight (a 50%-opaque
`#808080` rect expanded 5 px in all directions, with 5-px rounded
corners — on top of the hovered square, or one bar per selected edge on
an edge hover), the Add-preview
ghost — 50%-opacity, on top
of the squares, never saved — the group-selection aids (the selection
highlight — the shared cue around every selected square and along every
selected line's routed points, the unroutable fallback segment included,
missing endpoints skipped — the dashed marquee band, the paste ghosts,
their draw order selection → ghosts → marquee, and the save build's
exclusion of all three (S2)) — and the Line tool (the placed line
rendered in its own color as the `routing` module's deterministic
orthogonal route below the squares — an unroutable line falls back to
the dashed center-to-center `<line>`, a line with a missing endpoint is
skipped, the pending-endpoint highlight + the routed dashed preview in
the selected color)); saved-file
metadata (the JSON reconstruction data with every rectangle's
position/size/style + every line's endpoints and color, plus the
format `version`) and its parsing (round-trip load — including each
line's color —, the stored `version` equal to the crate version
(Cargo.toml — the single source of truth), the version
gate (major and minor only: a file from a different major or minor —
the test derives the mismatching versions from the current one — is
rejected, a different patch of the same major.minor loads, and a malformed
one —
non-numeric components, an extra component, a missing field, a numeric
value — is rejected), orphan/self lines dropped on load (several lines
between the same pair kept), a line with a missing endpoint id rejecting
the file, an unparseable `fill` or line `color` rejecting the file,
rejection of files without or with invalid metadata, malformed rectangle entries skipped
with ids kept contiguous 1..n, out-of-range saved-view clamping,
hex-color parsing); the document's Add roll (the pre-rolled placement side
— the placed square is exactly the size the preview showed, a fresh side is
rolled for the next placement — and it carries the color `add_square_at`
was given — and the line bookkeeping: `add_line` allows
several lines between the same pair and rejects self-loops,
`set_line_color` recolors the target line only and reports unknown
ids, `remove_line` removes exactly one
line by id, `remove_lines_for_rect` drops exactly the attached lines,
`square` resolves ids to their rectangles, and the group machinery:
`clipboard_for` copies only the lines with both endpoints selected,
`paste` re-adds the group with fresh contiguous ids and remapped lines
(a dangling-endpoint clipboard line is skipped) and returns the pasted
group as the new selection, `remove_group` removes the selected rects,
their attached lines and the given line ids, `set_selection_color`
recolors the selection only, and `ghost_rects`/`bbox_center` anchor the
group's bounding-box center on the cursor); the Add tool's "really held" ghost
gate (`primary_really_held`: a real hold hides the ghost on the commit frame,
the phantom hold left by the WM's eaten release after a native move/resize
does not, and the phantom ends on a recovered down state or a fresh press
over the image); the interaction and selection math (edge hit-test, per-axis anchor,
per-axis anchored resize, `select_in_rect` — fully-inside rects and
lines-by-all-their-points over a normalized band — and the `Selection`
membership helpers) plus the view-inside check, the `needs_rebuild`
raster gate (fires when the view leaves the rendered region, zooms in past
the 2× headroom, the raster size changes by more than 0.5 px, or the content
is dirty — and stays quiet on idle frames), and the view clamp that keeps
pan/zoom inside the placeable region (`[-240, 400]²`); the image-area and view-aspect math
(`image_rect` fits the window with its margins, `clampf` survives crossing
zoom bounds, `view_width_limits` keeps both dimensions inside 20–640,
`fit_view_aspect` keeps the zoom level and the center across window resizes
and fits a foreign aspect without changing the zoom, `reset_view` shows the
whole canvas centered); the window-resize geometry (`button_rows` reproduces
the two-row layout at 508 px — the row-2 buttons plus the hover-readout
strip — and stays ordered and inside the window at any width,
`resize_dir_at` maps edges/corners/interior); the routing module's invariants (rule 16 — the **simple path**, a route never crosses or touches itself, its own stubs included, enforced in the A\* search and in every validator: `assert_well_formed` carries the simplicity gate for every fixture and fuzz route, the picture-level invariance tests and both sweeps gate it too, and the old-looping regression subset — the corner placement's blue component, where the old router traced the 1×1 loop above rect 1 — routes fully and simply, line 5 on the 2-bend Z the looped route hid), the rule-15 strengthened verdict — every coupled neighbouring pair read in **every** coupling frame, the worst reading wins, direction-invariant (the rule's own example, after-distance 1 against a spacing of 2, is illegal; keeping a bundle spacing and leaving the bundle are legal; a transfer to a connected bundle's spacing is legal while strictly-between spacings are not; the band read compresses a staggered staircase — the earlier bend's frame after-run against the later bend's frame incoming run, overlapping, the facing inside the spacing: the compression rejected, the departure accepted with one split; the verdict counts the bundle splits beside the feasibility (`rule15_bend_verdict`: a kept spacing → 0 splits, a departure → 1, an illegal spacing → infeasible, the exempt pairs → neither); reversing every line's stored walk leaves every pair verdict, the departure count and the violation scan identical), the centering pass never slides into a bundle departure (rule 15 wins over rule 8 — the route stands uncentered rather than breaking the bundle's spacing), the rule-12 canonical port spacing across a deterministic 40-scene fuzz, the least-bends route on a **rule-15 pinned column and row** (the user's demo scene — the lines whose four-bend staircases the grid could not reach turn into the two-bend corners the spacing enforces), the soft rule-3 shortest-path-wins and the fewest-bends tie-break, the unroutable fallback, the squares.svg fixture — every line routed canonically, the bounded repair surfacing the fully-routed arrangement the rip-up dynamics missed — the determinism and the input-order invariance, the user's real `squares.svg` scene — six rects and eight lines with the two twin pairs: the deterministic **work budget** (the `routing::stats` call counters — forward-pass/`route_line`/A\* per `route_all`, the regression guard of the routing performance work — re-recorded under the rip-up pipeline: 10/54/143) and the **golden routes** (the exact routed polylines as a string — an optimization must reproduce them exactly; the output keeps the canonical orientation — rule 10; re-recorded under the v0.3.18 strengthened verdict and again under the rip-up pipeline — each golden test's note carries the reason the picture changed), the user's `squares.svg` scenes as the regressions — the staircase-era placement (every line routable, `rule15_problem` clean — golden routes; the four-bend staircase stays pinned by shape: the saved staircase's same-direction bend is flagged in both walk directions — its after-run sits inside the bundle's spacing — while the two-bend corner stays legal) and the **saved** placement — rect 3 next to rect 1, the scene that exposed the sub-grid chaos (every line routable, the rule-12 canonical spacing clean, `rule15_problem` clean, golden routes; every rect's center jittered within the file format's rounding band — the drag's sub-precision accumulation — routes identically, and the quantization rebuilds the file round-trip's geometry exactly: the loaded scenes are its bit-identical fixed points, it is idempotent), the **on-disk** placement (v0.3.15 — rect 3 directly below rect 1: every line routable, `rule15_problem` and the rule-12 canonical spacing clean, golden routes — plus the direct **no-bundle-departure** pin: every coupled bend pair's after-distance stays within the pair's widest spacing — the rule-15 outcome-2 regression the split cost and the centering split gate remove), the **current on-disk** placement (the dense 13-line file — six rects and thirteen twin-heavy lines forming **one** line-connected component, the drag-slowdown scene: the deterministic **work budget** — 71 forward passes / 1035 `route_line` / 1988 A\* per `route_all`, re-recorded under the rip-up pipeline (the former 85/1105/2339 measured the deleted greedy pass loop and its identical-retry skip of the dashed-line cascade) — and the **golden routes**, re-recorded under the rip-up pipeline: the picture changed (the undo-and-swap learned order replaces the greedy pass loop), so the golden no longer reproduces the on-disk file's stored polylines — line 13's dashed fallback is kept (the dashed-set parity)), the **corner** placement (v0.3.19 — rect 1 diagonally above rect 3: line 8's rule-15-legal shortest staircase turns inside rect 1's corner quadrant, the distance-semantics regression against the 55.85-long hairpin the box-based clearance tests used to force — every line routable, `rule15_problem` and the rule-12 canonical spacing clean, dep-free, golden routes), the contested-edge fuzz scene (a dense bundle on one edge — every line stays routable under the canonical orientation, the canonical spacing holds and `rule15_problem` is clean), the **keeping-first `route_line`** two-phase pin (a reproduced routing-time state: the dispatch takes the keeping phase's route whenever one exists — a line whose 0-split route is longer than its departing alternative keeps; a pinned pair whose keeping phase fails falls back to the weighted phase, routed and not dashed), the goal-tip bend verdict (`rule15_terminus_verdict` — a kept/departing/illegal tip, the merge case, the exempt pairs), the **error-class fixture** (rect 3 centered (-26.365, 53.705), the sweep position (-20, -20) from the v0.3.16 base — the baseline's sheared staircase left the twins 1/5 departing at an after-distance of 11.358 — the keeping-first router keeps the pair, golden routes), and the **rect-3 placement sweep** — the fast reduced sample plus the full 2296-scene `#[ignore]`d acceptance, **every** scene routable, rule-12/15-clean, every route **simple** (rule 16) and departure-free (the I1 invariant; the changed goldens confined to the baseline-departure scenes and the two dep-intermediate ones — I2/I3) — re-verified dep-free under the rip-up pipeline (the full sweep passed after the switch), the **picture-level rule-10 invariance** (id relabelings, line-order shuffles, direction flips and recolorings leave the multiset of drawn segments unchanged); the `ImageView` **route cache** — the quantized-geometry key (`RouteKey` — no colors, rule 10: a pure recolor and a sub-quantization drag move keep the hit with zero routing work (`stats`); a grid-crossing change re-routes once), the re-route incremental per component (`ComponentRouteCache` — a component whose effective inputs are bit-identical to the cached entry reuses its routes with zero work **and the same learned order** (the entry carries the order as memoization metadata): `the_component_cache_carries_the_learned_order`/`the_component_cache_rebuilds_the_learned_order_on_a_miss`; `the_component_cache_reuses_an_untouched_component`; the drag's anti-drift guard pins the cached result bit-identical to a fresh `route_all` at every step: `the_route_cache_drag_steps_never_drift_from_a_fresh_route_all`), the **async routing bridge** (the worker's output is **bit-identical** to the synchronous `route_all_cached` on the same scene — the anti-drift guard extended to the thread; sequential jobs process in order; an empty scene routes to no lines; the pump adopts the worker's result with its key and marks the content dirty while the steady state — a matching key — requests no new job; a line added mid-flight keeps the existing route and draws the rule-11 dashed fallback until the next result covers it; `apply_load` bumps the epoch so a pre-load job's result is discarded and the loaded scene's routing follows; and the save path's reuse gate — `save_routes` is `Some` only when the adopted key matches the current geometry, `None` when stale or absent), the **blocker analysis** (`unroutable_blockers`/`departing_partners` — the corridor wall, the far-line skip, the deterministic relabeling-invariant ranking, the departing line's coupled partners) and the **rip-up loop** (the rescue swap, the swap cap, the determinism and order invariance, the disk scene's single dash, the departure-driven swap, the canonicalization of the 40 fuzz scenes and the named fixtures, the bounded deterministic rounds, the no-worse-than-`route_all` parity and the 56-scene sweep-sample census)), the **hover readout** — the pure `hover_readout_at` (the square-over-line precedence, the line hit within `LINE_HIT_PX`, the bare-coordinate read over empty image space — no element, just the coordinates — the image-rect and open-menu gates, the SVG-coordinate mapping under a zoomed view — `the_hover_readout_reads_the_square_then_the_line_under_the_cursor` / `the_hover_readout_gates_on_the_image_and_menu_and_maps_the_view`) and the label text (`hover_label_text` — the rect/line prefixes, the bare-coordinate form, the 2-decimal trailing-zero trim, the negative-zero normalization — `hover_label_text_formats_the_readout`); the Line tool's model math
(`point_segment_distance` including the degenerate zero-length segment);
and the Delete tool's line-removal hit test
(`hit_line` hits a placed line's on-screen routed polyline — segment by
segment — within `LINE_HIT_PX`
and misses beyond it; an unroutable line's fallback center-to-center
segment is hit-tested the same way), the Delete tool's line hover hint (the hovered
placed line keeps its own color — the shared hover highlight is drawn
along its routed points after the squares (a transparent round-capped
polyline widened by the same 5 px per side) — while the other lines keep
theirs and the save path never carries the highlight), and the
hint-clearing invariant (the
`update_delete` and `update_color` early returns both clear the hint,
each only while the other owner is also inactive;
`clear_non_select_state` must not — no spurious per-frame re-raster); the Color tool (`set_square_color` and `set_line_color` recolor the target only and report unknown ids, `COLOR_CHOICES` are the 9 specified distinct colors and `DEFAULT_COLOR` (Platinum) is one of them, `color_menu_rect` is below, centered and clamped, and `update_color`'s click routing — press recolors the rectangle under the cursor, a placed line under the cursor in empty space, and nothing over the open dropdown; the line hint is set on hover and cleared off-line — is driven through a headless `egui::Context` via `color_frame` in `test/tools_tests.rs`, the documented exception to the repo's no-`Context` convention); the marquee, the group actions and the paste mode — driven through the
full per-frame sequence via the `tool_frame`/`tool_frame_on` helpers
(`update_marquee` first, then the five tool updates, with the
`show_texture` paste branch — `update_paste` while armed): the marquee
release selects the fully-inside rects and lines (cross-checked against
the pure `select_in_rect`), a press on a square does not start it,
Delete starts it only on empty space, a tiny press-release clears the
selection, switching to Add clears the band but keeps the selection,
`apply_load` clears the selection, the 4-px both-axes click threshold
and the empty-space rule; the group actions (the whole selected group
moves rigidly — the bbox clamp, the overflowing axis unclamped, the
single-square clamp unchanged, an edge grab resizes only that square;
clicking a selected square or line deletes or recolors the whole
selection, an unselected target acts alone, the group recolor ignores
the open dropdown, a delete drops the removed ids from the selection);
and the paste mode (the copy stores the group, an empty selection copies
nothing, Ctrl-V copies the selection first and does nothing without
one, the ghost follows the cursor and drops off the image, the commit
click places the group with fresh ids and suppresses the Add tool, a
press outside the image does nothing, Escape and a load keep the
clipboard); the clipboard-shortcut key detection (`clipboard_keys`,
driven through a headless `egui::Context` via `keys_for` in
`test/app_tests.rs` — the fourth no-`Context` exception): the
`Event::Copy` / `Event::Paste` platform events are the keys, the raw
Ctrl-C / Ctrl-V **press** only with the command modifier, the raw
Ctrl-V **release** only with the command modifier (the
empty-system-clipboard hole), a plain C/V press or release is not, an
Escape press is, and a Ctrl+C release alone does not copy; the row-1 file-name label
(`file_name_of` shows the last path component — componentless paths like
`..` fall back to the display form; `file_label_max_width` keeps the
label clear of the window controls, clamped to 60 px; `current_file`
starts `None`, so a fresh session shows `"not saved"` (the label always
appends the format version — the crate version from Cargo.toml); `truncate_to_width`,
`file_name_label` and the `Tooltips` draw are egui-font-dependent and
untested by the repo's no-`Context` convention).

The no-`Context` convention above is deliberate: the repo's tests must
not construct an `egui::Context`. There are four documented exceptions —
three in `test/tools_tests.rs` and one in `test/app_tests.rs`: the
Color tool's click-routing tests,
which drive `update_color` through a headless
`egui::Context` (`Context::default()` + `let _ = ctx.run(RawInput::default(),
|ctx| …)` + `CentralPanel::default().show(ctx, |ui| …)` — the same
vehicle as egui's own `__run_test_ui`), the Delete tool's
per-frame hint regression test, which drives the **full** `show_texture`
tool sequence (`update_square_drag`/`update_add`/`update_delete`/
`update_line`/`update_color`) the same way (the `delete_frame` helper),
and the marquee / group-action / paste-mode tests, which drive the
**full** per-frame sequence — `update_marquee` first, then the five
tool updates, with the `show_texture` paste branch (`update_paste`
while armed) — through the `tool_frame`/`tool_frame_on` helpers
(`tool_frame_on` runs several frames on **one** context: egui computes
the pointer delta across frames within a context, so the group-move
drags need it — a fresh context per frame always reports zero delta).
They exist because the line-recolor routing (rectangle vs. line vs.
dropdown), the cross-tool hint-clearing order and the marquee/group/
paste interactions are otherwise uncovered. To revert to the strict
convention, delete those tests plus the `color_frame`, `delete_frame`,
`tool_frame`, `tool_frame_on`, `two_rects_and_a_line`, `test_color_tool`
and `test_img_rect` helpers — everything else in the file still holds.
The fourth exception is `test/app_tests.rs`: the `clipboard_keys`
clipboard-shortcut detection (the `keys_for` helper feeds `RawInput`
events through a headless context) — otherwise the egui-winit
interception layers are only exercised in the running app.

## Gotchas (egui 0.29)

Coding gotchas learned the hard way:

- `Layout` has no `with_margin` — use `add_space` + shifted rects.
- No `NativeOptions::clear_color` (override `eframe::App::clear_color`),
  no `Response::active()`, no `ViewportCommand::Move { delta }`.
- Use `_f32` suffixes on float literals passed to f32 APIs.
- `egui::Rect` exposes `min`/`max` positions — no `min_x`/`max_x` fields;
  use `rect.min.x`, `rect.max.y`.
- `test/*.rs` are **not** standalone compile targets: each is pulled
  into the crate by a `#[path]` declaration at the end of its
  `src/<module>.rs` — deleting or renaming that declaration silently orphans
  the test file (no compile error).
- `f32::signum` is **signbit-based** on this toolchain (it returns
  `1.0` for `-0.0`): never call it on a value that may be zero. The
  routing code avoids the hazard — `turn_sign` reads a bend's turn
  direction off an explicit cross-product comparison, and `unit_axis`
  guards with `EPS` before using `signum` (a zero-length segment
  returns `None`).
- `RoutedLine.path[0]` is the **canonical** `from` port (rule 10), not
  necessarily the input's `from` port: for a line the canonicalization
  flipped, the route comes out walked the other way (the drawn segments
  are the same). Test helpers and consumers must read the endpoints
  orientation-agnostically (whichever endpoint rect a port sits on).
- Test and sweep geometry must be a **quantization fixed point**:
  `route_all` quantizes the input onto the file format's 2-decimal grid
  (`quantize_squares`, computed with the reader's/`file_io::round2`
  rounding) and the router places its ports on the quantized edges —
  feeding it 3-decimal edges (or any geometry not invariant under
  `round2`) makes the far-end ports fall off the checker's edges and
  shifts the routing; the first departure sweep run was corrupted this
  way. Build the scenes from 2-decimal `rect_at` values and move a rect
  in 1.0 steps so every edge stays a 2-decimal value (centers
  `x̂ + ŵ/2.0`).

- The routing grid **hugs** the obstacles at the clearance offsets, so
  clearance-scale jogs are always representable — a path that leaves a
  port, turns and comes back across its own stub is a reachable
  candidate (the corner-placement scene's reported 1×1 loop was
  exactly such a zig — a 1-unit one under the old 1-unit line
  clearance; since v0.3.29 the line clearance is 5 units and the
  representable jog scale follows it). Neither the grid nor the cost
  function rules self-crossing paths out — **rule 16 is the only
  guard**, and it must be enforced everywhere a path is produced or
  judged: the A\* hop test (`hop_simple_walk` + `hop_stubs_clear`), the
  `path_valid` backstop
  (`path_self_clear`) and the test gates (`assert_well_formed`, the
  sweeps).

- **This repo is NOT rustfmt-clean** — never run `cargo fmt` on it: it
  reflows pre-existing code (import order, wrapping) and drowns the
  actual change in hundreds of unrelated diff lines. Match the
  surrounding style by hand; a change's diff should contain only the
  change.
- `gen` is a **reserved keyword** in the 2024 edition — never name a
  field or local `gen` (the async bridge's job counter is
  `generation`).
- `egui::Context` is `Send + Sync` — a clone can cross a thread
  boundary (the routing worker holds one for its `request_repaint()`
  wake-up). The worker's repaint signal is an `Option<Context>`, so
  the unit tests never construct one — the no-`Context` convention
  holds. The async bridge's tests spawn real threads and pump in a
  bounded spin (`pump_until` in `test/image_view_tests.rs`) — the
  worker's plumbing needs real time, the scenes are tiny (the routing
  settles in well under a millisecond).

egui 0.29 API specifics (where each is used: [FEATURES.md → Implementation
notes](FEATURES.md#implementation-notes)):

- the default font has no ✕ glyph → draw the × with two `line_segment`
  calls — the same rule holds for **every** button icon: they are all drawn
  as shapes (`line_segment`/`circle_filled`/`rect_stroke`), never text
  glyphs;
- Y grows **downward** (`c + vec2(-h, -h)` is the top-left);
- `Image::new(source)` takes the source only (size comes from
  `SizedTexture`); set the display size with `.fit_to_exact_size(…)` and
  crop with `.uv(…)`;
- `TextureHandle` (owned) is not `Into<SizedTexture>` — pass the reference
  (`&handle`); `ctx.load_texture` takes `TextureOptions` (e.g.
  `TextureOptions::LINEAR`), not a bare `TextureFilter`;
- SVG string literals containing hex colors must stay raw strings —
  `r##"..."##` if they include a `"#` sequence (e.g. `fill="#ff0000"`),
  since `r#"..."#` terminates at the first `"#`;
- `Color32::r/g/b` are *methods* in 0.29 (not fields), and
  `Color32::to_hex()` returns an 8-digit RGBA hex string — format
  `r()/g()/b()` yourself when a 6-digit `#rrggbb` is needed;
- `Sense::drag()` does not include clicks → use
  `Sense::click_and_drag()` where click *and* drag must be claimable;
- `Response::dragged()` is button-agnostic → test
  `dragged_by(PointerButton::Primary)` (or the raw secondary pointer state)
  to tell left-drag from right-drag;
- widget priority = registration order (last = topmost), and a click-only
  widget over a drag-only widget reports *both* → register window-drag
  first, then canvas, then buttons, and give the buttons `click_and_drag`;
- per-frame `Response::dragged()`/claims are unreliable for drags over
  dynamic content: the claim only holds while the pointer stays inside the
  rect, and during a long re-raster the pointer flies past it → the drag
  silently drops. Drive both the square drag and the pan from raw
  `PointerState` (`pressed`/`released`/`interact_pos`/`delta`) instead.
- `on_hover_text` is gated on `Response::hovered()`, which is **false for
  every widget while the phantom hold is stuck** (the WM-eaten release
  after a native window move/resize keeps `pointer.any_down()` true; egui
  force-clears `hovered` while any button is down, and no public API
  resets the pointer state). For hover texts use the `Tooltips` collector
  in `buttons.rs` (geometric `interact_pos()` gate, drawn in a final
  pass); for hover-dependent styling use `contains_pointer()` / the raw
  pointer state.
- The headless-`Ui` vehicle (the `color_frame`/`delete_frame` tests) speaks the 0.29
  event API: `Event::PointerMoved(Pos2)` (there is no `PointerMotion` in
  0.29) and `Event::PointerButton { pos, button, pressed, modifiers }`
  (`modifiers: Modifiers::default()` is required); `ctx.run` returns a
  must-use `FullOutput` → `let _ = ctx.run(…)`.

- **egui-winit swallows the Ctrl+C / Ctrl+V key presses** — the reason
  the app's clipboard shortcuts are **not** a plain `key_pressed` check
  (the "copy & paste doesn't work" bug): `egui_winit::State::
  on_keyboard_input` converts a Ctrl-held C / V / X key *press* into
  the platform events `Event::Copy` / `Event::Paste` / `Event::Cut`
  and `return`s — the raw `Event::Key { pressed: true }` never reaches
  the app, so `InputState::key_pressed(Key::C)` is **always false**
  for them (only the key *release* arrives as a raw `Event::Key`, with
  `pressed: false`). Two more traps on top: the conversion checks the
  *frame-level* modifier state (`RawInput::modifiers`, maintained from
  `ModifiersChanged`), so a modifier-lag press slips through as a raw
  press; and `Event::Paste` is pushed **only when the system clipboard
  is non-empty** — an empty system clipboard makes Ctrl+V produce no
  event at all (the app's own clipboard is independent of the system
  one). The fix (`app::clipboard_keys`, unit-tested in
  `test/app_tests.rs`): platform events first, then the raw press
  (the non-intercepted path), then the raw **release** with the
  command modifier (the empty-system-clipboard hole — the release
  always survives); keep any new shortcut detection layered the same
  way, or it will silently die on the platform-event path.

## Conventions

- Keep the documentation in sync with the code: behavior changes go to
  [FEATURES.md](FEATURES.md), requirement/invariant changes go to
  [REQUIREMENTS.md](REQUIREMENTS.md), and implementation/build/gotcha
  changes go to this file (dependency-set changes are noted here).
- Keep `cargo test` green — it covers the SVG builder and the save/load
  metadata round-trip.
- Bump the `version` field of [Cargo.toml](../Cargo.toml) with
  **every change** — the patch component on every change, the minor
  component when something in the saved file changes (e.g. the
  metadata schema), the major component only on user request. It is
  the **single source of truth** for the version: `FILE_FORMAT_VERSION`
  in [src/file_io.rs](../src/file_io.rs) reads it at compile time
  (`env!("CARGO_PKG_VERSION")`) and the tests derive their fixtures
  from it — there is no second definition to keep in sync, and the
  crate version tracks the file format version by construction. The
  version must stay exactly `major.minor.patch` (three numeric
  components). The version gate in `check_version` compares
  **major and minor only** (the patch is ignored), so a patch bump keeps
  every file loadable, while a minor or major bump makes files from the
  other version unloadable immediately — the bump is part of the change,
  not an afterthought.
- After **each code change**, regenerate the class diagram: run
  `auto-uml --lang rust --code-block --destination doc/DIAGRAM.md
  --source-code src` from [blocki/](../) (its paths are relative) so
  [DIAGRAM.md](DIAGRAM.md) stays in sync with the code.
