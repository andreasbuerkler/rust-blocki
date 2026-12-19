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
| [src/app.rs](../src/app.rs) | the thin `App` shell composing the four domain classes and routing Save/Load clicks, the active tool and the phantom-hold state between them |
| [src/window.rs](../src/window.rs) | the `Window` class: window move/resize bands, band cursor, Close/Minimize/Fullscreen buttons, `WIN_*`/`RESIZE_*` consts |
| [src/buttons.rs](../src/buttons.rs) | the `Buttons` class: Save/Load/tool buttons, active tool, the Color tool's selected color and its 9-color dropdown (`color_menu`/`color_menu_rect`), `button_rows` two-row geometry, `round_button` (the `*_icon` draws live in `icons`), the row-1 center file-name label (`file_name_label` — `"{name} — {version}",` the format version always fully visible), and the `Tooltips` collector (the button hover texts — geometric gate, drawn last, on top) |
| [src/document.rs](../src/document.rs) | the `Document` class: the squares, the lines between them, the view, and the id machinery (`AddState`: the next square/line ids) + `reroute` (the router's plan runs at the top of every `show_svg`) |
| [src/image_view/mod.rs](../src/image_view/mod.rs) | the `ImageView` class (over the `Document`): the render state (the SVG texture + its screen-aid content), view manipulation (zoom/pan, the double-click reset), the IO bridge (`save_inputs`, `apply_load`), `image_rect`, the per-frame tool-input bundle (`ToolFrame` + `ColorTool`), and the `tools` submodule |
| [src/image_view/tools.rs](../src/image_view/tools.rs) | the `ImageView` tool interactions: the 12 left-click methods (the `update_square_drag`/`update_add`/`update_delete`/`update_line`/`update_color` updates and their grab/hint/drag helpers, the `clear_*` cleanups, `update_tool_cursor`), as methods on `ImageView` |
| [src/input.rs](../src/input.rs) | the shared pointer-input layer: `PointerFrame` (the per-frame pointer snapshot), the pure `primary_really_held` gate (real hold vs. phantom hold), and `GrabRelease` (the `Window`'s phantom-hold state after a native move/resize) |
| [src/file_io.rs](../src/file_io.rs) | the `FileIo` class: the native Save/Load dialogs, `std::fs` read/write, the saved-file format (the save flavor of the SVG build plus the strict `<metadata>` JSON schema and its parser — version-gated by `FILE_FORMAT_VERSION` (bump with every saved-format change), `file_format_version_string`, `check_version`) and the Save/Load feedback status |
| [src/layout.rs](../src/layout.rs) | window layout geometry: the shared button-rows/image margins, row height, row gaps and bottom margin — the single source of truth for the y 10–38 / y 48–76 button rows and the y 86 image top |
| [src/feedback.rs](../src/feedback.rs) | the shared Save/Load feedback status shown next to the icon buttons: `Feedback` + the `FEEDBACK_SECS` timeout |
| [src/icons.rs](../src/icons.rs) | the ten button icon draws: a simple shape picture of each function (row 2 in `buttons`, row 1 in `window`), each matching `round_button`'s draw arguments (the Add and Color draws take the selected color while their tool is active, the button foreground otherwise) |
| [src/model.rs](../src/model.rs) | shapes, tools, hit-testing, resize math, domain consts |
| [src/view.rs](../src/view.rs) | view/zoom/pan/aspect math |
| [src/svg.rs](../src/svg.rs) | the on-screen SVG build (`build_screen_svg` with the `ScreenAids` screen-aid bundle on top of the shared `build_svg` builder) + the square render-style consts + `outline_color` (the fill-derived square outline — 30% darker per channel, lighter where darkening is impossible) |
| [src/topology.rs](../src/topology.rs) | the routing **topology** planner — the polynomial part of the connection-graph formulation in *Shortest Non-Crossing Walks in the Plane* (Erickson & Nayyeri): `plan` builds the connection graph (node per rectangle, arc per line) with each node's rotation system in the counterclockwise angular order of the directions to the other centers (ties by line id, reversed at the `to` endpoint so collinear bundles embed planar), decides **planarity** by face-tracing the dart permutation and checking the Euler count `F = 2 − V + E` per component, **repairs** a non-planar graph greedily (dash the first line whose removal restores planarity, else the most-connected line — deterministic), assigns every line's **exit edges** (`exit_edge` — the edge the center-to-center segment leaves through; ties go to the vertical edge), exposes the rotation's **slot angle** (`slot_angle`) and the connection points' **boundary order** (`slot_projection` — where the center lines cross each edge; the bottom edge reverses the raw angular order) |
| [src/slotplan.rs](../src/slotplan.rs) | the **slot planning** (the virtual-line approach — [CONCEPT_VIRTUAL_LINE_ROUTING.md](CONCEPT_VIRTUAL_LINE_ROUTING.md)): the continuous planning phase between the topology plan and the grid routing. `rail` (the line through a rectangle's center, perpendicular to the center-to-center segment, clipped to the base rect, `t ∈ [−1, 1]`), `clamp_slots` (the fan init — the endpoints sharing a rail line spread in rotation order around the center line's crossing, each inside its **stable window** (the `t`s where the derivation still exits through the center line's edge — a **placement heuristic**, not an invariant), iterated against the partners' actual slots: a member takes the **linearized mapping** while the fan band lands inside the members' windows, otherwise the **true exit map** (the boundary coordinate at which the slot's ray to the partner leaves through that edge — `f(0) = c` exactly; a corner exit or a collapsed window → the **coincident slot** at `t = 0`); then the **free sweep** — a real segment–segment crossing moves the slot to the midpoint of its nearest conflict-free rail interval (`nearest_free`, the critical parameters of the rotational sweep; the slot may slide anywhere on its rail — no window constraint); no free interval → the escapes: displace a touching foreign line's nearer slot (every touching line in id order), then swing the segment from its own other end; fully overlapping temporary lines (a bundle on its center line) are not a conflict; line-id order throughout → order independence; when the sweep converges the two **placement refinements** run — `restore_edge_crossings` (the **edge-drift restore**: an end whose crossing drifted off the **center line's** exit edge, `topology::exit_edge` against the partner center, moves to the nearest conflict-free `t` — the exact corner-rays scan `stable_intervals` — whose crossing lands strictly inside that edge) and `nudge_corners` (the **corner nudge**: an end whose crossing lands exactly at a corner moves minimally — a delta ladder, +side first — so the crossing falls strictly inside the corner's edge with **fewer connection points**; a tie keeps the exit tie rule's edge); each refinement is per-line **all-or-nothing** with rollback; the clamp escalates through a fixed list of fan strategies — (linearized, true-exit-map) × (full, half, quarter bands) — keeping the first plan that resolves), and `derive` (the clamped slots → the router's `(from_edge, to_edge)` + per-endpoint order keys — the temporary lines' boundary crossings, which **are** the edges: there is no reference-edge invariant; `None` = planning failure → the caller falls back **whole-document** to the topology's exit edges + `slot_projection` order) |
| [src/router.rs](../src/router.rs) | the line-routing engine: the `RoutingGrid` (the byte arrays of grid-line segments and crossing occupancy over the placeable region at `GRID_STEP = 5`, rectangles inflated by `CLEARANCE`), the A\* least-bend search with the corridor-line preference and the **stub guard** (state `(crossing, direction)`, cost `bends × 10^10 + off-corridor distance × 10^5 + stub-guard hits × 2 × 10^5 + steps` — the off-corridor penalty weighs each step's distance from the corridor line, so a forced detour hugs it as closely as the occupancy allows; the stub guard (`stub_guard` — every other grid-riding line's stub crossings, weight 2, and the crossings one step outboard of them, weight 1: the cells a route leaves and arrives through): the weight-2 stub crossings are a **hard block** in `find_path` (stepping onto one would wall the neighbour line in — dashed; the search's own start/goal stubs the only carve-out), while the weight-1 outboard crossings charge `STUB_GUARD_PENALTY` above the corridor preference, so a riser never sits on a neighbour's stub mouth to hug its corridor column, and below a bend, deterministic tie-break, ray-aware Manhattan heuristic — a state whose goal is off its forward ray pays at least one more bend, an admissible bound that prunes the states no optimal route can use), the corridor lines (`corridor_targets` — the lines crossing the same **track band** (the union of the gaps sharing a (rectangle, edge) endpoint — the band's line count fixes the required track spacing, the connection spacing `L/(n+1)` of the band's shortest facing edge) stacked and centered in the band; the stack assignment (routing order, reversed, and on a shared edge the stub nesting and its reverse) chosen by a per-band simulation), the equal-spacing connection-point distribution in the **slot planning's derived order** (`slot_groups` — the temporary lines' boundary crossings, `slot_projection` as the fallback; several lines on an edge: equal gaps, the edge extended to a grid multiple), the automatic rectangle extension (`effective_sizes`), `route_all` (the whole pipeline: the `topology::plan` assignment + the `slotplan` clamp/derive (`assignments` — for the active lines the derived crossings **are** the edges and the order, unconditionally; the topology's exit edges and the `slot_projection` order remain only for the dashed/inactive lines and as the whole-document fallback when the planning fails) → the extension → the connection points → the corridors → the **routing order** (`routing_order` — each corridor gap's lines routed together in the gap's canonical order, the least-free line of a gap first (the bends of its route in the empty grid — the freedom pass never splits a gap), then the slot order within the gap — refined by the **slot-direction search** (`best_order`: each multi-line gap's run reversed or not, every combination a full simulated pass — corridors re-simulated per candidate — the one routing the most lines solid wins, ties keeping the base order, cut short at the first all-solid plan and capped at `SLOT_DIRECTION_SEARCH_GAPS = 6` gaps; a function of the geometry alone, so the plan is order independent) → the A\* pass — topologically dashed lines skip the search and take the dashed `fallback_points` directly, as do grid-unroutable lines — and, only where a line went dashed, the **track-assignment repair** (`trackplan::predict` over a fresh grid, kept only where it routes strictly fewer lines dashed); memoized on the exact `(squares, lines)` input in a thread-local entry for the two most recent documents — the app queries it far more often than the document changes) |
| [src/trackplan.rs](../src/trackplan.rs) | the predictive **bend placement** (the track assignment — the repair layer of [PLAN_TRACK_ASSIGNMENT.md](PLAN_TRACK_ASSIGNMENT.md) for the layouts the greedy A\* search cannot route solid, the reported squares.svg v0.3.4): `predict` places the gap lines' bends **without any search** in two **all-or-nothing** passes over a fresh grid — pass 1 **corridor-aimed** (each line takes the free candidate track nearest its corridor line, `GapLine::ideal`), pass 2 **outward-nesting** (tracks in the gap's slot order from the canonical edge — the feasible order for dense shared edges) — each candidate skipped when another line's **stub mouth** (`StubMouth`) lies within the leg span or an allocated track's leg span overlaps (tracks shared only across disjoint spans), each polyline built directly and **validated** against the grid before its crossings are committed (`commit`); a pass leaving any gap line unplaced is discarded whole; a pure function of the geometry (processing order: canonical end, slot coordinate, line id as the collinear tie-break) → order independence |

**Dependencies:** `eframe` 0.29, `egui_extras` 0.29 (with the `svg`
feature), `rfd` 0.15 (native file dialogs), `serde` + `serde_json`
(saved-file metadata).

**Tests:** one `<module>_tests.rs` per module in
[test/](../test/), pulled into the crate as
`crate::<module>::tests` by a `#[path]` declaration at the end of each
`src/<module>.rs` (the why and the gotcha are in [Testing](#testing)).

## Build & run

```sh
cd gui-example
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
of the squares, never saved — and the Line tool (the placed line
rendered in its own color below the squares as the grid-routed
polyline — topology-assigned edges, least bends, 5-unit clearance, no shared
crossings, the lines keeping their connection spacing between their
bend legs; dashed corridor-Z fallback
when unroutable), lines sharing one edge
landing on equally spaced grid slots, a line with a missing endpoint
skipped, the pending-endpoint highlight + dashed preview in the
selected color));
saved-file
metadata (the JSON reconstruction data with every rectangle's
position/size/style + every line's endpoints and color, plus the
format `version`) and its parsing (round-trip load — including each
line's color —, the stored `version` pinned to `0.3.7`, the version
gate (a file from a different version — `0.0.9`/`0.1.0`/`0.2.5`/`1.0.0`
— or with a malformed one —
non-numeric components, an extra component, a missing field, a numeric
value — is rejected), orphan/self lines dropped on load (several lines
between the same pair kept), a line with a missing endpoint id rejecting
the file, an unparseable `fill` or line `color` rejecting the file,
rejection of files without or with invalid metadata, malformed rectangle entries skipped
with ids kept contiguous 1..n, out-of-range saved-view clamping,
hex-color parsing); the document's Add placement (the fixed 25×25
square snapped to the routing grid, carrying the color `add_square_at`
was given — `snap_to_grid`) and the line bookkeeping: `add_line` allows
several lines between the same pair and rejects self-loops,
`set_line_color` recolors the target line only and reports unknown
ids, `remove_line` removes exactly one
line by id, `remove_lines_for_rect` drops exactly the attached lines,
`square` resolves ids to their rectangles); the topology
(`topology_tests.rs`: the exit edges of the center-to-center segments
— facing edges for equal-sized rectangles, the genuinely closer edge
for elongated ones, ties to the vertical edge —, the planarity decision
by face-traced rotation system + Euler check (the triangle and K4
embeddings planar, K3,3 and a single arc's face trace, the collinear
bundle's reversed tie-break staying planar), the greedy repair (the
geometric K3,3 dashing two lines — a 2-connected component keeps its
Euler characteristic under one removal — deterministically, the
undashed remainder planar), several lines between one pair staying
solid, the slot projection ordering the boundary crossings — bottom-edge reversal and the left-edge branch cut); the slot planning
(`slotplan_tests.rs`: the rails (perpendicular to the center line, inside the base rect, degenerate pairs filtered upstream),
the segment-touch predicate (transversal crossing, parallel, collinear overlap, endpoint touch, out-of-span),
the clamp sweep (the bundle slots resolving to conflict-free temporary lines, the displacement and swing
escapes, the coincident slot at a corner exit, the lone member at `t = 0` = the center line, the
active-mask handling, the planning failure → `None`), the elongated squares.svg layout (the false-positive
coincident-fan regression — clamp, derive and order independence; the edge-drift restore putting every end back on the center line's exit edge), the corner nudge (the fewer-connection-points choice, the tie keeping the exit tie rule's edge, the all-or-nothing rollback when the target is unreachable), the derivation (the crossings **are** the edges and the order keys; inactive lines keeping the topology's assignment) and the
order independence of the whole plan under line-id permutations); the router
(`router_tests.rs`: the least-bend grid route between the
topology-assigned edges
with its perpendicular one-step stub, the clearance detour around a
blocking rectangle (the U-shape's 4 bends hugging the keep-out
boundary), the connection points equally spaced — the
several-lines-on-an-edge extension to a `5·(n+1)` grid multiple and
its revert, the automatic extension when an edge overflows its
capacity and its revert, two routed lines never touching a common grid
crossing, the corridor lines centered and stacked at the connection
spacing — the diagonal pair's Z through the snapped middle column,
the two lines between a pair landing on the centered corridor columns
(the reported squares.svg regressions, short, long and offset
corridors, both stack directions) —, the distance-weighted detour
(the worst line's riser at the closest feasible column to its
corridor; the reported squares.svg's risers packing around the stack
at the connection spacing, the whole plan the brute-force optimum),
two lines detouring around a blocker on opposite sides (the corridor
simulation handing them the gap's two sides, the extension staying —
the topology never moves a line off its facing edges), the reported
squares.svg routing every line solid (the bottom-edge boundary order:
the 1→2 bundle in the left slots where its center lines exit, the 3→2
bundle right of it — the angular order reversed this and dashed both
3→2 lines behind the corridor row), the reported squares.svg v5's
all-solid plan (an all-solid plan existed on bend counts alone, but
the 1↔2 riser tie-broke onto its corridor column x = 45 — straight
through the 3↔1 upper line's approach cell and the 3↔1 lower line's
stub mouth — and the 3↔1 upper descent onto x = 40, onto the lower
line's stub crossing; the stub guard moves the riser off the corridor
column, the descent follows and the lower line runs underneath at its
own column), the reported squares.svg's elongated layout's
all-solid plan (the false-positive coincident fan — the group-level
test mapped rect 1's pair's band through the linearized slot map,
pinned it to the rectangle's center and deadlocked the sweep; the
per-member true-exit-map placement, the generalized escapes and the
strategy escalation resolve it), the reported squares.svg v4's
all-solid plan (rect 2 moved above the row and extended — the 3→1
upper line's every free route bending 4 times, so the freedom pass
used to sort it behind its own slot neighbour and out of the gap's
block, whose neighbour's run then walled its stub pocket in; the gap
contiguity keeps the block together and the search flips it), the
reported squares.svg v2's
all-solid order-independent plan (the slot-direction search flipping
the 1↔2 gap — the 2→1 line on the keep-out boundary row above rect 3,
the 1→2 line one row beyond; the id order dashed 4 of the 6 and the
base order's 5 solid + 1 dashed turned out not to be the optimum —
the plan all-solid under every line-id permutation), the reported
squares.svg v3's all-solid plan (the search flipping the 3↔1 gap —
both 3→1 lines over rect 2's keep-out, dropping into the pocket
between the two keep-outs instead of the upper line's boundary-row
run walling the lower line's stub in), the
deterministic dashed fallbacks — a blocked stub → the direct
connection, an unaligned pair → the corridor Z —, the stub-crossing
**hard block** (the checked-in row's line 5 pushed off the x=115 column onto the shared stub crossing), off-grid
rectangles falling back, lines without a shape skipped, the effective
sizes extending only the overflowing edges, the checked-in squares.svg row
baseline — the slot planning improving it: the 2→3 upper line solid over the
top, the 1↔2 upper line straight, 2 of 6 lines dashed, the reported
squares.svg v0.3.4's baseline — the all-solid plan under the
**band-based corridor spacing** (rect 2's right edge carrying both the
1↔2 and the 2↔3 pair: one stack of four tracks at the spacing 5, columns
65/70/75/80, instead of two colliding per-gap stacks) and its
order-independence under line-id permutations — every permutation
all-solid with the same set of routed polylines), the reported
squares.svg v0.3.5's baseline — the band fix that made the 3→2 line solid
where the per-gap spacing walled it out (all 6 lines solid, 2 bends
each, tracks 80/85/90/95 in the stubs' nesting on rect 3's shared left
edge) and its order-independence the same way); the track assignment
(`trackplan_tests.rs`: the reported layout's nested tracks 60/65/70/75 +
95/105/110/120 in the slot order — pass 2's outward nesting, the
corridor-aimed pass 1 not covering the band), the prediction's
order-independence under a reversed input, disjoint leg spans sharing
a track (both lines on their corridor column), a straight line
predicted without a track, the blocked band falling through to the
search (the all-or-nothing discard), the stub-mouth exclusion skipping
the walling track); the Add tool's "really held" ghost
gate (`primary_really_held`: a real hold hides the ghost on the commit frame,
the phantom hold left by the WM's eaten release after a native move/resize
does not, and the phantom ends on a recovered down state or a fresh press
over the image); the interaction math (edge hit-test, per-axis anchor,
per-axis anchored resize) plus the view-inside check, the `needs_rebuild`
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
`resize_dir_at` maps edges/corners/interior); the Line tool's model math
(`point_segment_distance` including the degenerate zero-length segment);
and the Delete tool's line-removal hit test
(`hit_line` hits a placed line's on-screen shape — the routed
polyline's segments, or the dashed fallback's — within `LINE_HIT_PX`
and misses beyond it), the Delete tool's line hover hint (the hovered placed line
keeps its own color — the shared hover highlight hugs its shape: a
50%-opaque stroke around its segments, 5 px past the endpoints, drawn
after the squares — while the other lines keep
theirs and the save path never carries the highlight), and the
hint-clearing invariant (the
`update_delete` and `update_color` early returns both clear the hint,
each only while the other owner is also inactive;
`clear_non_select_state` must not — no spurious per-frame re-raster); the Color tool (`set_square_color` and `set_line_color` recolor the target only and report unknown ids, `COLOR_CHOICES` are the 9 specified distinct colors and `DEFAULT_COLOR` (Platinum) is one of them, `color_menu_rect` is below, centered and clamped, and `update_color`'s click routing — press recolors the rectangle under the cursor, a placed line under the cursor in empty space, and nothing over the open dropdown; the line hint is set on hover and cleared off-line — is driven through a headless `egui::Context` via `color_frame` in `test/tools_tests.rs`, the documented exception to the repo's no-`Context` convention); the row-1 file-name label
(`file_name_of` shows the last path component — componentless paths like
`..` fall back to the display form; `file_label_max_width` keeps the
label clear of the window controls, clamped to 60 px; `current_file`
starts `None`, so a fresh session shows `"not saved"` (the label always
appends the format version — `"not saved — 0.3.7"`); `truncate_to_width`,
`file_name_label` and the `Tooltips` draw are egui-font-dependent and
untested by the repo's no-`Context` convention).

The no-`Context` convention above is deliberate: the repo's tests must
not construct an `egui::Context`. There are two documented exceptions,
both in `test/tools_tests.rs`: the Color tool's click-routing tests,
which drive `update_color` through a headless
`egui::Context` (`Context::default()` + `let _ = ctx.run(RawInput::default(),
|ctx| …)` + `CentralPanel::default().show(ctx, |ui| …)` — the same
vehicle as egui's own `__run_test_ui`), and the Delete tool's
per-frame hint regression test, which drives the **full** `show_texture`
tool sequence (`update_square_drag`/`update_add`/`update_delete`/
`update_line`/`update_color`) the same way (the `delete_frame` helper).
They exist because the line-recolor routing (rectangle vs. line vs.
dropdown) and the cross-tool hint-clearing order are otherwise
uncovered. To revert to the strict convention, delete those tests plus
the `color_frame`, `delete_frame` and `two_rects_and_a_line` helpers —
everything else in the file still holds.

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

## Conventions

- Keep the documentation in sync with the code: behavior changes go to
  [FEATURES.md](FEATURES.md), requirement/invariant changes go to
  [REQUIREMENTS.md](REQUIREMENTS.md), and implementation/build/gotcha
  changes go to this file (dependency-set changes are noted here).
- Keep `cargo test` green — it covers the SVG builder and the save/load
  metadata round-trip.
- Bump `FILE_FORMAT_VERSION` in
  [src/file_io.rs](../src/file_io.rs) (major, minor, patch) with
  **every change** — the patch component on every change that does not
  warrant a major or minor bump (a major or minor bump only when
  warranted, e.g. a saved-file format change) — and update the
  version-pinned tests (`file_io_tests.rs`, `image_view_tests.rs`). The
  version gate in `check_version` makes files saved by any other version
  unloadable immediately, so the bump is part of the change, not an
  afterthought.
- After **each code change**, regenerate the class diagram: run
  `auto-uml --lang rust --code-block --destination doc/DIAGRAM.md
  --source-code src` from [gui-example/](../) (its paths are relative) so
  [DIAGRAM.md](DIAGRAM.md) stays in sync with the code.
