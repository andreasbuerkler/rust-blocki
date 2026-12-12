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
| [src/document.rs](../src/document.rs) | the `Document` class: the squares, the lines between them, the view, and the **Add** roll machinery (`AddState`: the next square/line ids, the pre-rolled placement side, the xorshift64* RNG) |
| [src/image_view/mod.rs](../src/image_view/mod.rs) | the `ImageView` class (over the `Document`): the render state (the SVG texture + its screen-aid content), view manipulation (zoom/pan, the double-click reset), the IO bridge (`save_inputs`, `apply_load`), `image_rect`, the per-frame tool-input bundle (`ToolFrame` + `ColorTool`), and the `tools` submodule |
| [src/image_view/tools.rs](../src/image_view/tools.rs) | the `ImageView` tool interactions: the 12 left-click methods (the `update_square_drag`/`update_add`/`update_delete`/`update_line`/`update_color` updates and their grab/hint/drag helpers, the `clear_*` cleanups, `update_tool_cursor`), as methods on `ImageView` |
| [src/input.rs](../src/input.rs) | the shared pointer-input layer: `PointerFrame` (the per-frame pointer snapshot), the pure `primary_really_held` gate (real hold vs. phantom hold), and `GrabRelease` (the `Window`'s phantom-hold state after a native move/resize) |
| [src/file_io.rs](../src/file_io.rs) | the `FileIo` class: the native Save/Load dialogs, `std::fs` read/write, the saved-file format (the save flavor of the SVG build plus the strict `<metadata>` JSON schema and its parser — version-gated by `FILE_FORMAT_VERSION` (bump with every saved-format change), `file_format_version_string`, `check_version`) and the Save/Load feedback status |
| [src/layout.rs](../src/layout.rs) | window layout geometry: the shared button-rows/image margins, row height, row gaps and bottom margin — the single source of truth for the y 10–38 / y 48–76 button rows and the y 86 image top |
| [src/feedback.rs](../src/feedback.rs) | the shared Save/Load feedback status shown next to the icon buttons: `Feedback` + the `FEEDBACK_SECS` timeout |
| [src/icons.rs](../src/icons.rs) | the ten button icon draws: a simple shape picture of each function (row 2 in `buttons`, row 1 in `window`), each matching `round_button`'s draw arguments (the Add and Color draws take the selected color while their tool is active, the button foreground otherwise) |
| [src/model.rs](../src/model.rs) | shapes (`Rectangle`, `Line`), tools (`Tool`, `DragState`), hit-testing (`hit_edges`, `frontmost_hit`), resize math (`anchor_and_dir`, `resize_square`), domain consts |
| [src/routing.rs](../src/routing.rs) | the line routing: the `LineRouter` class (the one class consumers use — built once per pass, queried per line), the routing grid derived from the connection points (the `Grid`: the coordinate lists seeded from the connection points + the occupancy — grid-line stretches as exclusive resources — + the per-rect-pair ordering state that keeps each pair's turn lines ordered the way its connection-point arrangement demands + the exclusive turn coordinates — no two lines turn on the same grid line + the grid-crossing ownership — at most one line touches any grid crossing: the touched-crossings set every line's resolved path records, and the candidate check that keeps a line's turn travel off crossings an earlier line already touched + the minimum stub — `MIN_STUB = 5.0`: the stub band `[lo + 5, hi − 5]` (the facing edges' coordinates along the turn axis) hard-filters the turn candidates and the insert path, so each end's first 90° bend sits ≥ 5 from its edge; a facing gap narrower than 2 × MIN_STUB makes grid routing impossible — as does an insert path that cannot place a new grid line — and the line falls back to the straight dashed segment — `LineShape::dashed`), the resolved `LineShape` (its `dashed` flag marks the fallback), and the per-line routing (the facing-edge connection points, the even edge spacing, the turn-line refinement) |
| [src/geom.rs](../src/geom.rs) | the generic 2-D geometry primitive (point-segment distance) the tool hit-tests build on — no domain types |
| [src/view.rs](../src/view.rs) | view/zoom/pan/aspect math |
| [src/svg.rs](../src/svg.rs) | the on-screen SVG build (`build_screen_svg` with the `ScreenAids` screen-aid bundle on top of the shared `build_svg` builder) + the square render-style consts + `outline_color` (the fill-derived square outline — 30% darker per channel, lighter where darkening is impossible) + `DASH_PATTERN` (the single source of truth for every dashed `stroke-dasharray` — the router's dashed fallback line, the Add ghost, the Line-tool preview) |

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
of the squares, never saved — and the Line tool (the placed line rendered
in its own color below the squares, following the routing grid derived
from the connection points — the connection points on each end's facing
edge, every travel segment on a grid line, no two lines sharing a
location or crossing (`LineRouter`); lines sharing one edge spaced evenly along it —
`i / (n + 1)` slots ordered by the other endpoint's position along the
edge), a
line with a missing endpoint skipped, the
pending-endpoint highlight + dashed preview in the selected color));
saved-file
metadata (the JSON reconstruction data with every rectangle's
position/size/style + every line's endpoints and color, plus the
format `version`) and its parsing (round-trip load — including each
line's color —, the stored `version` pinned to `0.2.23`, the version
gate (a file from a different major.minor — `0.0.9`/`0.1.0`/`1.0.0` —
is rejected while a different patch of the same major.minor loads, and a
malformed version —
non-numeric components, an extra component, a missing field, a numeric
value — is rejected), orphan/self lines dropped on load (several lines
between the same pair kept), a line with a missing endpoint id rejecting
the file, an unparseable `fill` or line `color` rejecting the file,
rejection of files without or with invalid metadata, malformed rectangle
entries (non-positive or non-finite size/center) skipped
with ids kept contiguous 1..n, out-of-range saved-view clamping,
hex-color parsing); the document's Add roll (the pre-rolled placement side
— the placed square is exactly the size the preview showed, a fresh side is
rolled for the next placement — and it carries the color `add_square_at`
was given — and the line bookkeeping: `add_line` allows
several lines between the same pair and rejects self-loops,
`set_line_color` recolors the target line only and reports unknown
ids, `remove_line` removes exactly one
line by id, `remove_lines_for_rect` drops exactly the attached lines,
`square` resolves ids to their rectangles); the Add tool's "really held" ghost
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
`resize_dir_at` maps edges/corners/interior); the line routing
(`test/routing_tests.rs` pins the grid router's contract: the
facing-edge connection points, the even edge spacing — `i / (n + 1)`
slots ordered by the other endpoint's position along the edge — the
preview candidate counting itself, a line with a missing endpoint
skipped, the travel following the routing grid (every bend shares a
coordinate with a connection point, every segment axis-aligned), the
exclusive-occupancy model, the minimum-stub rule (each end's first bend
≥ `MIN_STUB` = 5 from its edge) and the dashed fallback (grid routing
impossible: a pair whose facing gap is narrower than 2 × MIN_STUB —
degenerate gaps included — or an insert path that cannot place a new
grid line, all routes as one straight dashed segment), and the
per-pair ordering rule (`sign(T_i −
T_j) = orient · s_ij` for two lines `i < j` of one rect pair — the aadd
arrangement orders the turns ascending, antiparallel ddaa descending,
interleaved connection points leave the order free, a mixed group stays
ordered, and a random-document sweep finds no same-pair crossings): the
squares.svg repro (three rectangles, five lines, shared edges), the
two-rectangle squares.svg repro (two lines between two rectangles) and
the user's current squares.svg repro (three rectangles, four lines — two
parallel + an antiparallel pair through one corridor) pin that no two
lines share a location, cross, or meet on a grid crossing);
and the Delete tool's line-removal hit test
(`hit_line` hits a placed line's on-screen shape — the straight
segment, or the segments around its 90° bend(s) — within `LINE_HIT_PX`
and misses beyond it, including the straight chord's midpoint off a
bent line), the Delete tool's line hover hint (the hovered placed line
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
appends the format version — `"not saved — 0.2.23"`); `truncate_to_width`,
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
  warrant a major or minor bump (a major or minor bump only for changes
  that affect the saved file, e.g. its schema) — and update the
  version-pinned tests (`file_io_tests.rs`, `image_view_tests.rs`). The
  version gate in `check_version` compares only the major and minor
  components, so the patch is a pure change counter that does not affect
  which files load: a major or minor bump makes files from other
  major.minor versions unloadable immediately (the bump is part of the
  change, not an afterthought), while a patch bump keeps every file of
  the same major.minor loadable.
- After **each code change**, regenerate the class diagram: run
  `auto-uml --lang rust --code-block --destination doc/DIAGRAM.md
  --source-code src` from [gui-example/](../) (its paths are relative) so
  [DIAGRAM.md](DIAGRAM.md) stays in sync with the code.
