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
| [src/app.rs](../src/app.rs) | the thin `App` shell composing the four domain classes and routing Save/Load clicks, the Ctrl-C/Ctrl-V/Escape clipboard keys — the pure `clipboard_keys` detection (the layered egui-winit clipboard-shortcut handling — see the Gotchas — read before the panel closure — there are no text widgets anywhere, so they are consumed globally and the system clipboard is untouched), the active tool and the phantom-hold state between them |
| [src/window.rs](../src/window.rs) | the `Window` class: window move/resize bands, band cursor, Close/Minimize/Fullscreen buttons, `WIN_*`/`RESIZE_*` consts |
| [src/buttons.rs](../src/buttons.rs) | the `Buttons` class: Save/Load/tool buttons, active tool, the Color tool's selected color and its 9-color dropdown (`color_menu`/`color_menu_rect`), `button_rows` two-row geometry, `round_button` (the `*_icon` draws live in `icons`), the row-1 center file-name label (`file_name_label` — `"{name} — {version}",` the format version always fully visible), and the `Tooltips` collector (the button hover texts — geometric gate, drawn last, on top) |
| [src/document.rs](../src/document.rs) | the `Document` class: the squares, the lines between them, the view, the **Add** roll machinery (`AddState`: the next square/line ids, the pre-rolled placement side, the xorshift64* RNG) and the group machinery of the selection feature: the **clipboard** (`Clipboard` — the copied group, `ghost_rects`/`bbox_center` — the paste ghost anchored bbox-center-on-cursor — with `clipboard_for` (only the lines with both endpoints selected), `paste` (fresh ids, remapped lines, the pasted group as the new selection), `remove_group` and `set_selection_color`) |
| [src/image_view/mod.rs](../src/image_view/mod.rs) | the `ImageView` class (over the `Document`): the render state (the SVG texture + its screen-aid content), the **route cache** (`RouteCache` + `routed_lines` — the `route_all` result keyed on the **quantized** document geometry (`routing::RouteKey` — the rects' geometry and the lines' (id, from, to) pairs, no colors — rule 10: a pure recolor and a sub-quantization drag move keep the hit; a grid-crossing change re-routes once, incrementally: the `ComponentRouteCache` reuses the components whose effective inputs — the quantized scene rects, the component's lines, the frozen routes — are bit-identical): the hover hit tests and the re-raster share one routing per geometry, not one per frame — a pure view change never re-routes), view manipulation (zoom/pan, the double-click reset), the IO bridge (`save_inputs`, `apply_load` — which clears the selection and cancels paste mode, the clipboard surviving), `image_rect`, the per-frame tool-input bundle (`ToolFrame` + `ColorTool`), the interaction state's selection/marquee/clipboard/paste fields (`Selection`/`MarqueeDrag`/`Clipboard`), the marquee's screen→SVG mapping (`marquee_svg_rect`) and the `show_texture` paste-mode branch (while armed, `update_paste` replaces the marquee, the five tool updates and the double-click reset — pan/zoom stay live), and the `tools` submodule |
| [src/image_view/tools.rs](../src/image_view/tools.rs) | the `ImageView` tool interactions: the five tool updates (`update_square_drag` — the group-aware center grab — / `update_add` / `update_delete` — the group delete — / `update_line` / `update_color` — the group recolor —), the **marquee** (`update_marquee` — the rubber-band group selection of Select/Delete/Color) and **paste mode** (`update_paste` — the ghost + the commit click) plus the key-driven clipboard trio (`copy_selection`/`paste_arm`/`cancel_paste`), their grab/hint/drag/delete helpers (`move_group`, `delete_selected_group`, `drop_from_selection`, `marquee_selection`, `line_svg_points`, …), the `clear_*` cleanups and `update_tool_cursor`, as methods on `ImageView`; `hit_line` consumes the route cache's routes (no per-frame re-route) |
| [src/input.rs](../src/input.rs) | the shared pointer-input layer: `PointerFrame` (the per-frame pointer snapshot), the pure `primary_really_held` gate (real hold vs. phantom hold), and `GrabRelease` (the `Window`'s phantom-hold state after a native move/resize) |
| [src/file_io.rs](../src/file_io.rs) | the `FileIo` class: the native Save/Load dialogs, `std::fs` read/write, the saved-file format (the save flavor of the SVG build plus the strict `<metadata>` JSON schema and its parser — version-gated by `FILE_FORMAT_VERSION` (the crate `version` in [Cargo.toml](../Cargo.toml) — the single source of truth, read at compile time via `env!("CARGO_PKG_VERSION")`; bump there: patch with every change, minor when the saved file changes, major on user request; load compares major.minor only), `file_format_version_string`, `check_version`, `round2` — the 2-decimal rounding, the single source of the format's precision, reused by `routing::quantize_squares`) and the Save/Load feedback status |
| [src/layout.rs](../src/layout.rs) | window layout geometry: the shared button-rows/image margins, row height, row gaps and bottom margin — the single source of truth for the y 10–38 / y 48–76 button rows and the y 86 image top |
| [src/feedback.rs](../src/feedback.rs) | the shared Save/Load feedback status shown next to the icon buttons: `Feedback` + the `FEEDBACK_SECS` timeout |
| [src/icons.rs](../src/icons.rs) | the ten button icon draws: a simple shape picture of each function (row 2 in `buttons`, row 1 in `window`), each matching `round_button`'s draw arguments (the Add and Color draws take the selected color while their tool is active, the button foreground otherwise) |
| [src/model.rs](../src/model.rs) | shapes, tools, hit-testing, resize math, the group selection (`Selection`, `select_in_rect` — the fully-inside rule) and the marquee (`MarqueeDrag`, `MARQUEE_CLICK_THRESHOLD_PX`, `is_marquee_click`, `marquee_press_is_empty`), domain consts |
 | [src/routing/mod.rs](../src/routing/mod.rs) | the deterministic orthogonal (Manhattan) line router — one module per concern (`consts`, `canonical`, `ports`, `geometry`, `obstacles`, `rule15`, `grid`, `astar`, `route`, `centering`, `spacing`, `conflict`, `ripup`, `pipeline`, `repair`, `cache`; `mod.rs` holds `RoutedLine` + the test-only `stats` and re-exports the module's face, so `crate::routing::*` keeps its flat namespace): `PortLayout` (evenly spaced candidate ports on all four edges of both endpoint rectangles — among **all** lines touching the rectangle), `Obstacles` (the rects at `RECT_CLEARANCE` **Euclidean distance** — rule 6's clearance read as a distance, the rect plus its clearance zone, **not** as inflated boxes — + the already-routed polylines at `LINE_CLEARANCE` — rule 5's 5-unit minimum, **waived for the same-bundle mates** (the lines sharing a `(rectangle, edge)` exit keep rule 15's bundle spacing and rule 4's no-touching floor only, [`bundle_mates`]/[`clearance_to`], the user's clarification) + the routed bends' rule-15 table and the edge-ports table for the neighbouring scope, precomputed once per construction — the polylines flattened into segments with their AABBs: the per-node hop test prunes with the separating-axis gap — a gap ≥ the clearance on either axis proves the segments apart, the pruned pairs are exactly the clear ones — so the expensive segment-distance test only runs on the pairs that can matter; the rects tested per rect behind a separating-axis prefilter of the same kind, then the exact distance test `seg_near_rect` — a segment turning in a corner quadrant at Euclidean ≥ the clearance from the rect stays clear although its AABB sits inside the inflated box; the grid's per-node passability reads the same set — `point_clear`: the rects behind the Euclidean **clamp** read (`point_near_rect`: the distance from the point to the point clamped onto the rect — one clamp + sqrt instead of the inside test + four per-edge segment distances, the deep-inside case included at distance 0), the segments from a uniform-grid bucket index over their AABBs — a conservative superset of the segments the separating-axis prefilter would exact-test (the index only skips what the prefilter would skip anyway; every visited segment runs the identical test — output-identical; `seg_clear` deliberately stays a flat prefilter scan, measured faster at the typical segment counts), A\* over a sparse Hanan-style grid over **(node, incoming direction)** states — the direction state kills the collinear spikes (Manhattan heuristic, total-order tie-break — deterministic; the cost packs the bend count into the length, [`ASTAR_BEND_SCALE`], the **rule-15 bundle splits** under it, [`ASTAR_SPLIT_WEIGHT`], and the **soft rule-3** bend-distance violations under that, [`BEND_VIOLATION_WEIGHT`] — no hop is ever skipped for being short, rule 7: the shortest path is the top priority, so among the routes that tie on length **and** bend count the one with fewer bundle splits wins (rule 15's outcome 2 survives only when the keeping phase found no 0-split route at all) and among those the one with fewer rule-3 violations wins; the grid carries the **rule-15 pinned coordinates** — the perpendicular-axis coordinates at the routed bends' after-offsets ± the shared exits' port spacings (the strengthened verdict reads facings in the coupling frames, the pins are exactly the outcome-1 legal facing set) — so the corner routes the spacing enforces are reachable (rule 13); the ray scan tests the obstacles **once per ray**, not per node — a prefix of a clear segment is clear (the obstacle distances only grow when the segment shrinks), so the clear steps of a ray form a prefix: the grid precomputes the last passable step per (node, direction) in four reverse-order run-length sweeps (`Grid`'s `run` table — the same `k` a per-node walk finds), one `seg_clear` on the full hop settles a clear ray, and a blocked ray binary-searches the last clear step — the pushed states are exactly the per-node test's; rule 16 — the **simple path** — is enforced inside the search: each candidate hop is tested against the walked segments of the state's parent chain (`hop_simple` — a hop may never cross or touch the walk so far, its own stubs included), so no expanded state ever carries a self-crossing prefix; the per-state scratch arrays — the costs, the parents, the closed set and the cached walk lists — come from a **thread-local pool** reused across searches (the successive combos' grids differ slightly, the two keeping/weighted phases re-search the same grids): grown to the largest grid needed, reset in place per call (fills, no malloc churn), the walk lists never reset — written at a state's expansion, read only there), `path_valid` enforces the hard rules on the merged path (the clearances, rule 14 — no bend within `RECT_CLEARANCE` of any rectangle edge, and rule 16 — the path simple, `path_self_clear`: no two segments cross or touch except at their shared endpoint, the stubs included; the `route_combo` backstop and the centering slides inherit the gate), rule 15 (bundles: two or more lines sharing a `(rectangle, edge)` — a lone line is no bundle) is a hard constraint read on **every coupled neighbouring bend pair** by the strengthened v0.3.18 verdict: the pair is read in **every coupling frame** (each shared `(rectangle, edge)` where the two lines' ports are neighbours; the frame walks out of that exit — the reading is invariant under the stored walk direction) and the worst reading wins. Each frame reads a **facing distance**: the rule's own measurement — both after-runs parallel and the twins turning into the same frame direction, the perpendicular distance between them — or, for the staggered staircase, the **band read**: the earlier bend's frame after-run against the later bend's frame incoming run, parallel and overlapping over a positive length. The facing must stay at one of the pair's bundle spacings (the two lines' port distances on the shared `(rectangle, edge)`s where their ports are neighbours; after a bend the spacing may transfer to another connected bundle's, even a smaller one) — outcome 1, the bundle kept — or grow beyond every one of them (outcome 2, the lines leave the bundle, which survives only when no bundle-keeping route exists); a facing **compressed below the narrowest spacing — including the collinear case — is illegal** (the hard band rule), as is one strictly between two spacings, and the rule wins over rule 8's centering. The exemptions are read per facing, not blanket: non-parallel after-runs (rules 5/6 govern) and the frame degeneracy guard (the two bends' frame incoming runs essentially coincident — within the coincidence epsilon; the threshold was the line clearance until v0.3.29, but same-bundle lines may sit that close — rule 5 exempts them; read in the frame, the guard no longer hides a compression: the old picture's 0.63 pair has its frame incoming runs a full spacing apart, so the guard passes and the 0.63 facing is judged illegal). The departure count (`rule15_departures_of`) counts the outcome-2 **and** the illegal pairs — a conservative signal, so a picture the strengthened rule rejects never reads as dep-free. A\* checks each bend at the hop placing it (`rule15_bend_verdict` — a violated spacing rules the hop direction out entirely; the placement's bundle splits — the coupled pairs it leaves — ride the cost as the within-combo fewest-split criterion) and the goal-tip bend at the goal pop (`rule15_terminus_ok`), and the `route_combo` backstop re-checks the finished merged path with `path_rule15_ok` (own bends vs. the routed lines' table), the centering gate re-checks every candidate — the **keeping-first** [`route_line`] searches the 16 edge-pair combos with lower-bound pruning in two phases (each combo's search is **memoized run-scoped** on its exact inputs — the rects' geometry, the routed obstacles, the combo's port points: `Obstacles`' bends/edge-ports/exempt sets derive from exactly those, so the key is exact and the hit is bit-identical; the memo clears per `route_all_impl` run and only removes the identical-input re-searches the rip-up/canonicalization dynamics repeat — measured ~30% of the dense scene's combo searches): the keeping phase (`no_splits` — only 0-split routes are candidates, the bundle-keeping route winning even when it is longer or bend-heavier, rule 15 outranking rule 7/13) first, the weighted-split phase only when no keeping route exists (phase 1's failure is the "mandatory" proof), the centering **shaping** pass on the chosen shortest route (the bend slides so the halfway point of the total path length lands on a bend or a segment's midpoint; the slide never grows the route, keeps every segment at least `MIN_BEND_DIST` long and never slides into a bundle departure the route did not have (rule 15 wins over rule 8 — a departing slide is no candidate, the route stands uncentered); among the fewest-bend fewest-split fewest-violation tied routes the first centerable one wins; an uncenterable route stands as it is), the **rip-up loop** (the component router [`route_component`] delegates to — [`ripup`]; rule 11's recovery **and** the dep swap: a line that comes back unroutable or departs is a **conflict**; the blocker is identified within [`BLOCKER_PROBE_CAP`] probes — [`unroutable_blockers`]'s corridor scan over the top-4 combos' stub tips (LINE_CLEARANCE-inflated segments, separating-axis prefilter) / [`departing_partners`]'s coupled pairs, ranked geometry-first — and the winner R at order position j with the loser L at k>j triggers the **undo-and-swap**: the routing is undone in reverse down to R (R and everything after it become unrouted), R and L swap places in the order, routing resumes forward from j; a swap-pair-memory guard (a swapped pair never swaps again) prevents the ping-pong; pinned lines read blocker-less; the swap budget is `ripup_cap` (4 per line, floor 4)), the **canonicalization** phase (only when the best is non-canonical or dep-carrying — the rule-12 re-spacing as a bounded fixed point, [`MAX_CANON_ROUNDS`] rounds: the **last completed free pass's** choices are respread on a working-layout clone (`respread_uneven_edges` — the lines **connected** to one edge are evenly spaced on it: every uneven edge's connected ports move to the canonical `(rank + 1) / (n + 1)` fractions, order along the edge kept) and the free phase re-runs from the learned order); a repeating choice vector (the free dynamics cycle without a fixed point) hands over to the **pinned rounds** (`MAX_CONVERGENCE_ROUNDS`: lines pinned to the respread canonical edge pairs via `route_line`'s pin, the knocked-out lines' tried (line, rectangle, edge) triples banned for them alone — scoped to the knocked-out line, so the contested edges stay open to the others — the rounds stop at the first **canonical** output, a standing departure going to the tail, bounded, deterministic); the same rounds run as an **epilogue** when the loop ended without any repeat and the best is still imperfect, so the pinned dynamics still get their chance to surface the canonical arrangement the acceptance prefers; the **acceptance** (`consider`) ranks every pass's and round's output — rule-12 canonical spacing first, then among canonical results the dashed-line count, then the **rule-15 departure count** (`rule15_departures_of` — the keeping-first acceptance: among the equal canonical fully-routed pictures, fewer bundle departures outrank a shorter route, mirroring the keeping-first `route_line`), then the total length — and the bounded **dep-removal repair** (the rip-up loop's tail, [`repair_pass`], [`REPAIR_BUDGET`] candidates, the router's own trial-bound order) re-pins the group-mates of the over-subscribed edges of the best fully-routed configuration — and, since v0.3.19, the **departing lines themselves** (a rule-15 departure couples lines that may share no `(rectangle, edge)` in the base, so the group enumeration alone cannot re-pin them away) — with its [`REPAIR_BUDGET`] **sliced per pair** (the budget divided among the pairs not yet tried, unused slices carrying over; a single-pair repair keeps the whole budget — a pair whose dep-free re-pinning sits deep in its candidate order must not starve the pairs carrying one at the front: the saved scene's pair (5,8) had its first dep-free candidate at 77 while (4,8)/(4,5) carried one at 1) — it fires only when the rip-up dynamics struggled (the best is imperfect — dashed lines, non-canonical or carrying a **rule-15 departure** (`splits > 0` — the dep-aware trigger: a fully-routed canonical dep-free arrangement may sit behind a non-greedy re-pinning the dynamics never reach); the tail is kept because departure-driven swaps alone could not clear every departure — measured: fuzz scene 22), and its **dep-aware stop rule** keeps scanning while the accepted best still has departures (the first improving re-pinning in bound order may reduce the departures without clearing them, with the dep-free arrangement further along the candidate order — a candidate that improves the best but leaves a departure standing does not end the search; a best that is already dep-free only improves on length, so it stops at the first shorter canonical candidate exactly as before; when a departure still stands after that pass and the best is fully routed a **second pass** re-runs the repair from the dep picture's **own** choices — the configuration the dep lives in, since the first pass re-pins from the length-ranked fully-routed candidate, which can be a *different* configuration whose re-pinnings of the departing pair reach no dep-free candidate at all (the (−17,−8) sweep scene) — **dep-pairs only** (`dep_only`: the departing pairs as the second pass's sole pairs, on their own budget `REPAIR_BUDGET_DEP_PASS` covering the full 255-candidate re-pinning space of one pair, instead of a slice starved by the endpoint-sharing pairs — the budget-64 slice of ~7 falls below the rank of the dep-free re-pinings, family C's past rank 64 — only the dep-standing scenes pay it), and `route_all` (first quantizes the input geometry onto the file format's grid (`quantize_squares` — exactly the geometry a load rebuilds from the saved file, computed with the writer's/reader's own `file_io::round2` rounding, bit-identical to it: the display always routes the scene the save file describes, and a drag's sub-precision f32 accumulation can never flip the routing into another basin); then splits the scene into its line-connected **components** (`line_components` — the rects a chain of lines links) and runs the whole pipeline **per component** (`route_component`): the components share nothing but the obstacle set — every rect of the scene binds its clearance zone for every route, and the final routes of the components routed before bind theirs as **frozen line obstacles** that stay out of the grid's hug coordinates and the rule-15 table (they bind clearance and passability only, the crossing-line detours), so a far-away component can never renumber another's grid nodes or move its routes — the locality rule 10's purity demands (the squares.svg red cluster used to reach the blue one through the shared repair budget and the all-lines candidate boards); the same component loop is the **cacheable driver** (`route_all_impl` — the one implementation the plain and the cached paths run, the split/frozen/ordering logic existing only there): `route_all_cached` reuses a component's routes when its **effective inputs** — the quantized scene rects (every rect binds clearance for every route), the component's own lines and the frozen routes of the components routed before it — are bit-identical to the cached entry (`cache.rs`: `ComponentRouteCache`/`ComponentEntry`; `route_component` is a pure function of its inputs, so the reuse is exact and the result stays bit-identical to a fresh `route_all`; the reuse condition is deliberately the full input equality — the grid carries every rect's inflated edges in every component's search, so a rect move re-runs every component and the untouched-component reuse fires for the line-level changes; the pool is rebuilt per run, one entry per current component; the entry also carries the **learned order** the rip-up free phase converged on (metadata — a warm hit returns the cached routes untouched, and the stored order proves the hit is the same routing a cold run would do; nearest-neighbor order seeding across changed inputs is deliberately rejected — rule 10: a history-dependent seed would make identical geometries route differently)), and the same file's `RouteKey`/`route_key` (the quantized geometry only — no colors, rule 10: a recolor and a sub-quantization drag move keep the `ImageView` route cache) is the whole-scene key `ImageView::routed_lines` compares before touching the driver; the rip-up phases run per component (free/undo-and-swap, canonicalization, dep-removal tail); first canonicalising every line's direction — the canonical `from` is the endpoint rect that comes first in the canonical rect order, `canonical_orientations`/`rect_order`: the line ids, the input directions and the colors never reach the routing, rule 10 — and the output keeps the canonical orientation; lines start in the shortest-direct-distance order — center-to-center distance, then the endpoint rects' geometry, then the line id: a relabeling ties only true twins (the rip-up loop may permute it — the learned order) — returned in input order; `RoutedLine.path = None` marks an unroutable line, the dashed center-to-center fallback) |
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
"../../test/tools_tests.rs"]`). The crate is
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
the two-row layout at 508 px and stays ordered and inside the window at any width,
`resize_dir_at` maps edges/corners/interior); the routing module's invariants (rule 16 — the **simple path**, a route never crosses or touches itself, its own stubs included, enforced in the A\* search and in every validator: `assert_well_formed` carries the simplicity gate for every fixture and fuzz route, the picture-level invariance tests and both sweeps gate it too, and the old-looping regression subset — the corner placement's blue component, where the old router traced the 1×1 loop above rect 1 — routes fully and simply, line 5 on the 2-bend Z the looped route hid), the rule-15 strengthened verdict — every coupled neighbouring pair read in **every** coupling frame, the worst reading wins, direction-invariant (the rule's own example, after-distance 1 against a spacing of 2, is illegal; keeping a bundle spacing and leaving the bundle are legal; a transfer to a connected bundle's spacing is legal while strictly-between spacings are not; the band read compresses a staggered staircase — the earlier bend's frame after-run against the later bend's frame incoming run, overlapping, the facing inside the spacing: the compression rejected, the departure accepted with one split; the verdict counts the bundle splits beside the feasibility (`rule15_bend_verdict`: a kept spacing → 0 splits, a departure → 1, an illegal spacing → infeasible, the exempt pairs → neither); reversing every line's stored walk leaves every pair verdict, the departure count and the violation scan identical), the centering pass never slides into a bundle departure (rule 15 wins over rule 8 — the route stands uncentered rather than breaking the bundle's spacing), the rule-12 canonical port spacing across a deterministic 40-scene fuzz, the least-bends route on a **rule-15 pinned column and row** (the user's demo scene — the lines whose four-bend staircases the grid could not reach turn into the two-bend corners the spacing enforces), the soft rule-3 shortest-path-wins and the fewest-bends tie-break, the unroutable fallback, the squares.svg fixture — every line routed canonically, the bounded repair surfacing the fully-routed arrangement the rip-up dynamics missed — the determinism and the input-order invariance, the user's real `squares.svg` scene — six rects and eight lines with the two twin pairs: the deterministic **work budget** (the `routing::stats` call counters — `route_pass`/`route_line`/A\* per `route_all`, the regression guard of the routing performance work — re-recorded under the rip-up pipeline: 10/54/143) and the **golden routes** (the exact routed polylines as a string — an optimization must reproduce them exactly; the output keeps the canonical orientation — rule 10; re-recorded under the v0.3.18 strengthened verdict and again under the rip-up pipeline — each golden test's note carries the reason the picture changed), the user's `squares.svg` scenes as the regressions — the staircase-era placement (every line routable, `rule15_problem` clean — golden routes; the four-bend staircase stays pinned by shape: the saved staircase's same-direction bend is flagged in both walk directions — its after-run sits inside the bundle's spacing — while the two-bend corner stays legal) and the **saved** placement — rect 3 next to rect 1, the scene that exposed the sub-grid chaos (every line routable, the rule-12 canonical spacing clean, `rule15_problem` clean, golden routes; every rect's center jittered within the file format's rounding band — the drag's sub-precision accumulation — routes identically, and the quantization rebuilds the file round-trip's geometry exactly: the loaded scenes are its bit-identical fixed points, it is idempotent), the **on-disk** placement (v0.3.15 — rect 3 directly below rect 1: every line routable, `rule15_problem` and the rule-12 canonical spacing clean, golden routes — plus the direct **no-bundle-departure** pin: every coupled bend pair's after-distance stays within the pair's widest spacing — the rule-15 outcome-2 regression the split cost and the centering split gate remove), the **current on-disk** placement (the dense 13-line file — six rects and thirteen twin-heavy lines forming **one** line-connected component, the drag-slowdown scene: the deterministic **work budget** — 71 `route_pass` / 1035 `route_line` / 1988 A\* per `route_all`, re-recorded under the rip-up pipeline (the former 85/1105/2339 measured the deleted greedy pass loop and its identical-retry skip of the dashed-line cascade) — and the **golden routes**, re-recorded under the rip-up pipeline: the picture changed (the undo-and-swap learned order replaces the greedy pass loop), so the golden no longer reproduces the on-disk file's stored polylines — line 13's dashed fallback is kept (the dashed-set parity)), the **corner** placement (v0.3.19 — rect 1 diagonally above rect 3: line 8's rule-15-legal shortest staircase turns inside rect 1's corner quadrant, the distance-semantics regression against the 55.85-long hairpin the box-based clearance tests used to force — every line routable, `rule15_problem` and the rule-12 canonical spacing clean, dep-free, golden routes), the contested-edge fuzz scene (a dense bundle on one edge — every line stays routable under the canonical orientation, the canonical spacing holds and `rule15_problem` is clean), the **keeping-first `route_line`** two-phase pin (a reproduced routing-time state: the dispatch takes the keeping phase's route whenever one exists — a line whose 0-split route is longer than its departing alternative keeps; a pinned pair whose keeping phase fails falls back to the weighted phase, routed and not dashed), the goal-tip bend verdict (`rule15_terminus_verdict` — a kept/departing/illegal tip, the merge case, the exempt pairs), the **error-class fixture** (rect 3 at the sweep position (-20,-2): the baseline's sheared staircase left the twins 1/5 departing at an after-distance of 11.358 — the keeping-first router keeps the pair, golden routes), and the **rect-3 placement sweep** — the fast reduced sample plus the full 2296-scene `#[ignore]`d acceptance, **every** scene routable, rule-12/15-clean, every route **simple** (rule 16) and departure-free (the I1 invariant; the changed goldens confined to the baseline-departure scenes and the two dep-intermediate ones — I2/I3) — re-verified dep-free under the rip-up pipeline (the full sweep passed after the switch), the **picture-level rule-10 invariance** (id relabelings, line-order shuffles, direction flips and recolorings leave the multiset of drawn segments unchanged); the `ImageView` **route cache** — the quantized-geometry key (`RouteKey` — no colors, rule 10: a pure recolor and a sub-quantization drag move keep the hit with zero routing work (`stats`); a grid-crossing change re-routes once), the re-route incremental per component (`ComponentRouteCache` — a component whose effective inputs are bit-identical to the cached entry reuses its routes with zero work **and the same learned order** (the entry carries the order as memoization metadata): `the_component_cache_carries_the_learned_order`/`the_component_cache_rebuilds_the_learned_order_on_a_miss`; `the_component_cache_reuses_an_untouched_component`; the drag's anti-drift guard pins the cached result bit-identical to a fresh `route_all` at every step: `the_route_cache_drag_steps_never_drift_from_a_fresh_route_all`), the **blocker analysis** (`unroutable_blockers`/`departing_partners` — the corridor wall, the far-line skip, the deterministic relabeling-invariant ranking, the departing line's coupled partners) and the **rip-up loop** (the rescue swap, the swap cap, the determinism and order invariance, the disk scene's single dash, the departure-driven swap, the canonicalization of the 40 fuzz scenes and the named fixtures, the bounded deterministic rounds, the no-worse-than-`route_all` parity and the 56-scene sweep-sample census)); the Line tool's model math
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
  judged: the A\* hop test (`hop_simple`), the `path_valid` backstop
  (`path_self_clear`) and the test gates (`assert_well_formed`, the
  sweeps).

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
