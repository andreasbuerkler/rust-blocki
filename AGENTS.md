# AGENTS.md

egui/eframe app in [gui-example/](gui-example/). The
[gui-example/doc/README.md](gui-example/doc/README.md) is the source of
truth: module map, feature spec, interaction model, build commands and
implementation notes. When this file and the README disagree, the README
wins — this file only keeps what an agent additionally needs: how to
work, the user-confirmed invariants, and the gotchas the README does
not list.

## Workflow

Plan before code — in this order:

1. **Plan first:** restate the goal in one line, read the relevant code
   and the README, and divide the task into ordered sub-steps. Settle
   the plan before writing code.
2. **Execute the sub-steps in order:** one after the other — finish a
   sub-step and verify it (build, `cargo test`, the relevant checks)
   before starting the next. Re-plan if reality diverges.
3. **Report:** what changed, how each sub-step was verified, what stays
   open — including decisions made that were not explicitly asked for.

A trivial one-line fix may skip the explicit plan; verification and the
report still apply.

## Build & run

Commands and rationale: [README → Build &
run](gui-example/doc/README.md#build--run). Short version: `cd
gui-example && env -u RUSTUP_TOOLCHAIN cargo <build|test|run>` (the
`RUSTUP_TOOLCHAIN` env var is broken on this machine), and **run the
app with `--release`** — dev-profile resvg is ~30× slower per re-raster
(measured numbers in the README). The `[profile.release]` in
[gui-example/Cargo.toml](gui-example/Cargo.toml) (lto, strip,
`panic=abort`) is intentional for binary size — keep it.

## Do NOT regress (user-confirmed)

These are user-confirmed requirements — do not change their behavior
without asking. Details, geometry, mechanisms and the test list live in
[README → Features](gui-example/doc/README.md#features),
[→ Interaction model](gui-example/doc/README.md#interaction-model) and
[→ Implementation notes](gui-example/doc/README.md#implementation-notes).

- **Window:** borderless, resizable (508×464 initial, 480×160 minimum),
  client-side rounded corners, true transparency; edge/corner resize
  bands and whole-window drag are **claim-free** (raw pointer state, no
  egui claims) and **inert in full screen** (no resize cursor at screen
  edges, no `BeginResize`/`StartDrag`); priority is buttons > bands >
  image > window move.
- **Top row:** Save / Load / Add / Select / Delete / Line / Minimize /
  Fullscreen / Close at y 10–38, width-adaptive (`button_row`); the
  icons are drawn as shapes, never glyphs; the active tool renders in a
  solid “selected” state.
- **Image area:** below the row (`image_rect`: 10 px sides, 48 px
  below the row, 8 px above the bottom, 10 px floor per dimension),
  follows the window's shape, never overlaps the buttons.
- **SVG-only rendering:** squares and lines are `<rect>`/`<line>` inside
  the built SVG rasterized into one texture — **no egui widgets or
  painter shapes** for them (stated twice by the user).
- **Tool model:** Add (cursor-centered placement + ghost preview),
  Select (default; move/resize), Delete (click removes the hinted
  frontmost square), Line (two clicks → center-to-center line, preview
  before commit, cancel by re-click or empty space, click a placed line
  in empty space to remove it, deleting a rectangle removes its lines,
  never duplicates a pair); crosshair over the image for Add/Delete/Line;
  double-click view-reset is **Select-only**; `update_square_drag`'s
  early return must **not** clear the Line tool's pending endpoint /
  preview (`update_line` owns those — the per-frame double-clear bug,
  regression-tested).
- **Limits:** move/resize are limited to the **visible view**, pan and
  zoom stay inside the placeable region `[-240, 400]²` (`clamp_view`),
  view size 20–640 on both dimensions (`view_width_limits`), and the
  texture is never upscaled (re-raster past the 2× headroom).
- **Aspect invariant:** the view always keeps the image area's aspect —
  uniform scale, squares stay square; window resizes preserve the zoom
  level.
- **Save/Load:** Save writes squares + lines + `<metadata>` JSON
  (reconstruction data), current view as `viewBox`, transparent
  background; grid, hover cues and previews are screen aids and are
  **never saved**; Load **replaces** the image (ids `1..n`, lines
  remapped/deduped, view clamped + aspect-refit) and rejects files
  without usable metadata.
- **Claims:** per frame only the canvas (Select-tool hover/zoom/
  double-click, `Sense::click_and_drag()`) and the 9 buttons register
  egui claims; hover + zoom gate on `contains_pointer()`, never
  `hovered()` (they must survive a native window move/resize).

## Gotchas (egui 0.29, learned the hard way)

API quirks the README also lists (raw strings for hex colors, `Color32`
methods, `Sense::drag`, button-agnostic `dragged()`, claims over dynamic
content, the stuck-held state after a native move/resize, never
upsampling the texture, widget priority = registration order) live in
[README → Implementation notes](gui-example/doc/README.md#implementation-notes)
and [→ Interaction model](gui-example/doc/README.md#interaction-model) —
check there first. The ones the README does not cover:

- `Layout` has no `with_margin` — use `add_space` + shifted rects.
- No `NativeOptions::clear_color` (override `eframe::App::clear_color`),
  no `Response::active()`, no `ViewportCommand::Move { delta }`.
- Use `_f32` suffixes on float literals passed to f32 APIs.
- `egui::Rect` exposes `min`/`max` positions — no `min_x`/`max_x`
  fields; use `rect.min.x`, `rect.max.y`.
- `tests/unit/*.rs` are **not** standalone compile targets: each is
  pulled into the crate by a `#[path]` declaration at the end of its
  `src/<module>.rs` — deleting or renaming that declaration silently
  orphans the test file (no compile error).

## Conventions

- Update [gui-example/doc/README.md](gui-example/doc/README.md) when
  behavior or the dependency set changes.
- `cargo test` covers the SVG builder **and the save/load metadata
  round-trip** — keep it green.
- After **each code change**, regenerate the class diagram: run
  `auto-uml --lang rust --code-block --destination doc/diagram.md
  --source-code src` from [gui-example/](gui-example/) (its paths are
  relative) so
  [gui-example/doc/diagram.md](gui-example/doc/diagram.md) stays in sync
  with the code.
