# AGENTS.md

egui/eframe app, split into modules under [gui-example/src/](gui-example/src/):
`main.rs` (entry point only: window options + `App::new`),
`app.rs` (the thin `App` shell composing the four domain classes and
routing Save/Load clicks, the active tool and the phantom-hold flag
between them),
`window.rs` (the `Window` class: window move/resize bands, band cursor,
Close/Minimize/Fullscreen, `WIN_*`/`RESIZE_*` consts),
`buttons.rs` (the `Buttons` class: Save/Load/tool buttons, active tool,
`button_row` geometry, `round_button`/`text_button`),
`image_view.rs` (the `ImageView` class: SVG texture render, zoom/pan,
square add/move/resize/delete, line connect/remove, `image_rect`,
`primary_really_held`),
`file_io.rs` (the `FileIo` class: Save/Load dialogs, file read/write,
saved-file format — the save flavor of the SVG build + the
`<metadata>` JSON schema and its parser — and the Save/Load feedback
labels),
`layout.rs` (window layout geometry: the shared button-row/image
margins, row height, row/image gap and bottom margin — the single
source of truth for the y 10–38 row and the y 48 image top),
`feedback.rs` (Save/Load feedback label),
`model.rs` (`Rectangle`/`Edges`/`Tool`/`Line`, hit-testing, resize math, `point_segment_distance`, domain consts),
`view.rs` (view/zoom/pan/aspect math), `svg.rs` (the on-screen SVG
build + the square and line render-style consts — stroke/fill hover
colors, `RX`, stroke widths, `PREVIEW_OPACITY`, `LINE_STROKE`/
`LINE_WIDTH`). Cross-module
helpers are `pub(crate)`. Unit tests live
in [gui-example/tests/unit/](gui-example/tests/unit/) as `<module>_tests.rs`,
pulled into the crate as `crate::<module>::tests` by a
`#[cfg(test)] #[path = "../tests/unit/<module>_tests.rs"] mod tests;`
declaration at the end of each source file — the crate is binary-only (no
lib target), so tests must stay in-crate to see `pub(crate)` items (a file
directly in `tests/` would be auto-detected by cargo as an integration test
crate that cannot compile against a binary). `model`'s test module is
`pub(crate)` so the other modules' tests can reuse its `sample_rectangle`
fixture. `tests/unit/*.rs` are not standalone compile targets: deleting or
renaming a declaration silently orphans the file.
Full docs: [gui-example/doc/README.md](gui-example/doc/README.md).

## Build & run

`RUSTUP_TOOLCHAIN` is broken on this machine — always run cargo as:

```sh
cd gui-example && env -u RUSTUP_TOOLCHAIN cargo build    # or: test, run
```

**Run the app with `--release`** — `env -u RUSTUP_TOOLCHAIN cargo run --release`.
The dev profile compiles resvg unoptimized, so every re-raster during a
drag/pan costs ≈46 ms (≈20 fps cap); the same pass takes ≈1.5 ms in release
(60+ fps). Measured 2026-11-21, this machine, 0–25 squares: dev 340² ≈ 21 ms,
680² ≈ 46 ms; release 340² ≈ 0.4 ms, 680² ≈ 1.5 ms. (This is why the old
2040 px texture "catastrophe" was 200 ms/pass and ~5 fps — dev-profile resvg.)

The `[profile.release]` in `Cargo.toml` (lto, strip, panic=abort) is
intentional for binary size — keep it.

## Do NOT regress (user-confirmed)

- Borderless **resizable** window (initial 508×464, minimum 480×160 via
  `with_min_inner_size` in `main`), rounded corners (`Rounding::same(24.0)`),
  true transparency (clear color `[0,0,0,0]`). Edge (8 px, `RESIZE_EDGE_PX`)
  and corner (16 px, `RESIZE_CORNER_PX`) resize bands are **claim-free**: a
  left press in a band (hit test `window_action_at`, unit-tested) sends a
  one-shot `ViewportCommand::BeginResize(dir)` on the press frame (native
  interactive resize — winit `drag_resize_window` → X11
  `_NET_WM_MOVERESIZE` / Wayland `xdg_toplevel.resize`, same WM mechanism as
  `StartDrag`); hovering a band (a plain position test, suppressed over the
  buttons) shows the matching `CursorIcon::Resize*` via `cursor_for_dir`.
  Each band's direction is resolved through the pure `resize_dir_at(panel,
  pos)` (corners beat edges; also unit-tested) — runtime and tests share
  that one source of truth for band geometry. **In full screen the bands
  are inert** (the caller skips `window_move_or_resize` and
  `update_band_cursor`): while full screen the window cannot be moved or
  resized (the WM owns the full-screen state), so a press at the screen
  edge must not start a `BeginResize` (it would also swallow the click
  instead of letting it reach the image) and the resize cursor must not
  appear — the cursor is left unchanged at the screen edges
  (user-reported bug). **Why claim-free:** the old
  claim-based trigger (`ui.interact(..., Sense::drag())` + `drag_started()`)
  left egui's interaction system stale after a native WM move/resize ended
  (the WM consumes the terminating release), so the *next* click was
  swallowed — the "must click once after a window drag/resize" bug. A raw
  primary-pointer trigger registers no claim, so nothing goes stale (the same
  reason square move/resize was never affected). Button row and image rect are
  width/height-adaptive: `button_row(width)` (5×64 px + 4×28 px, 10 px
  margins, equal gaps `(width − 20 − 432)/8` (shrinking to 3.5 px at
  the 480 px minimum — the 3 px safety clamp is unreachable below it);
  at 508 px: Save 10–74, Load 81–145, Add 152–216, Select 223–287,
  Delete 294–358, Line 365–393, Minimize 400–428, Fullscreen 435–463,
  Close 470–498) and
  `image_rect(w, h)` = the
  rect
  `(10, 48)–(w−10, h−8)` with each dimension floored at 10 px
  (488×408 at the default 508×464 window — the image follows the window's
  shape). Tests:
  `button_row_layout_at_508`,
  `button_row_stays_inside_and_ordered_at_any_width`,
  `image_rect_fits_the_window_with_margins`,
  `resize_dir_at_maps_edges_corners_and_interior`,
  `window_action_at_maps_buttons_bands_image_and_empty_space`.
- Whole-window drag is **claim-free** too: a left press in the empty space
  (in no button, in no band, not over the image — hit test
  `window_action_at`) sends a one-shot `ViewportCommand::StartDrag` on the
  press frame (skipped in full screen — the window cannot be moved
  either, see the resize-band bullet). `window_action_at` encodes the
  priority buttons > bands >
  image > window move (a press in both a band and a button is the button's —
  the buttons win the corner slivers that touch Save/Close, the same
  priority the old registration order gave them).
- Round close button inset ~10 px; × drawn as two line segments (never a
  glyph). Save button top-left (rfd dialog, default `squares.svg`,
  `Saved`/`Failed` feedback ~2.5 s; saves all squares and lines — no grid,
  transparent background; saved `viewBox` = current view, so squares
  outside it are clipped from the file; the saved file also carries a
  `<metadata>` element with the JSON reconstruction data — per rectangle
  `id`/`shape`/`x`/`y`/`width`/`height`/`rx`/`fill`/`stroke`/
  `stroke-width`, per line the `from`/`to` rectangle ids, plus `viewBox`
  and canvas size — so the image can be
  rebuilt from the file alone (`build_save_svg` + `svg_metadata` in the `file_io` module; consts `RX`/`STROKE_WIDTH` are the shared source for
  the rendered `<rect>`'s radius/outline; tested:
  `saved_svg_metadata_reconstructs_all_rectangles`; the on-screen build
  never carries it).
- **Load button (top row, right of Save):** button rects are the output
  of `button_row(panel.width())` — at the default 508 px width that is
  `Save 10–74, Load 81–145, Add 152–216, Select 223–287, Delete 294–358,
  Line 365–393, Minimize 400–428, Fullscreen 435–463, Close 470–498`
  (all y 10–38, 7 px gaps; the gaps shrink to 3.5 px at the minimum width
  — the formula's 3 px safety clamp is unreachable below it).
  `FileIo::load` opens a native open dialog (rfd `pick_file()`,
  cancel = no-op), reads the file, and parses the `<metadata>` JSON via
  `parse_saved_svg` (all in the `file_io` module: helpers
  `metadata_text`, `MetaDoc`/`MetaRect`/`MetaLine` serde structs,
  `color_from_hex`; deps `serde`/`serde_json`). The loaded image
  **replaces** the current one: the old squares and lines are discarded, ids
  reassigned `1..n` in document order, `next_id = n + 1`, the saved lines
  remapped onto the new ids (orphan/self/duplicate lines dropped), the
  saved
  `viewBox` is restored (size clamped to `MIN_VIEW`–`MAX_VIEW`, then
  `clamp_view`-ed into the placeable region, then re-fitted to the image
  aspect on the next frame — see the aspect-invariant bullet below), any
  in-flight drag/hint and the Line tool's pending endpoint / preview are
  dropped, `content_dirty` set. Files without a
  parseable `<metadata>` element are rejected with `Failed` feedback +
  hover reason (`FileIo`'s `load_feedback`, same pattern as its
  `save_feedback`, ~2.5 s). Tests: `load_roundtrip_restores_squares_and_view`,
  `load_rejects_files_without_usable_metadata`,
  `load_empty_metadata_yields_no_squares`,
  `load_clamps_an_out_of_range_saved_view`,
  `color_from_hex_parses_short_and_long_forms`,
  `load_roundtrip_restores_lines_between_squares`,
  `parse_saved_svg_remaps_dedupes_and_drops_invalid_lines`.
- **Fullscreen toggle (top row, immediately left of Close):** a 28 px
  round button, its icon a small landscape rounded-rect outline (a
  "screen") drawn as a shape — never a glyph (the same idiom as the
  Close ×). Clicking it toggles **real** full screen: it sends the
  native `ViewportCommand::Fullscreen` with the opposite of the current
  state (user-requested — replaced the earlier resize-based approach).
  The winit backend maps that to a borderless-fullscreen enter/leave:
  **on** = the window covers the current monitor, **off** = the window
  returns to its remembered size *and* position (winit restores the
  position itself). The state is read from `viewport().fullscreen`
  (`Window::is_full_screen`) — the real window state the backend reports
  every frame — which drives the button's solid "selected" state (the
  `active` flag) and hover text ("Exit full screen" while active); there
  is no App-side state copy to keep in sync. The old resize-based exit
  (sending `InnerSize` back) was ignored by the window manager — the
  "can't exit full screen" bug this fixed. While in full screen the
  window-level interactions are inert: no window move/resize bands (no
  resize cursor at the screen edges, no `BeginResize`/`StartDrag` on
  press) and the Add/Delete/Line crosshair covers the whole image — see the
  resize-band bullet above.
- **Minimize button (top row, between Line and Fullscreen):** a 28 px
  round button, its icon a short horizontal line slightly below center
  (the standard minimize glyph) drawn as one line segment — never a text
  glyph (the same idiom as the Close ×). Clicking it sends the native
  `ViewportCommand::Minimized(true)`: the window manager iconifies the
  window; restoring is the WM's job (e.g. the taskbar) — the app cannot
  un-minimize itself, so the button is one-way (no `active` state).
- **Image below the button row (user-confirmed):** the image
  (`image_rect(width, height)`, 488×408 px at the default 508×464 window;
  rectangular — it follows the window's shape) starts 10 px below the
  buttons (top edge y 48) and must **not** overlap the top-row buttons
  (Save / Load / Add / Select / Delete / Line / Minimize / Fullscreen / Close at
  y 10–38);
  it keeps an 8 px bottom margin at the default size.
- **Dynamic SVG image, SVG-only squares (user-requested, stated twice):**
  the image starts empty (grid lines on a transparent background — the grid
  is a screen aid only and is **not** saved); squares are added with the
  **Add** tool (top row, between Load and Select — see the tool-model
  bullet below); squares are drawn **only** as `<rect>`
  elements inside the dynamically built SVG string
  (`build_screen_svg` → resvg texture via
  `egui_extras::image::load_svg_bytes_with_size`) — *no egui widgets and
  no painter shapes may be added to draw the rectangles*. Lines (the
  **Line** tool) are drawn the same way — as `<line>` elements inside the
  same SVG string (placed lines below the squares, the dashed preview on
  top). Interaction
  with squares is a raw primary-pointer hit-test (center vs. outline-band
  edge test against `interact_pos()`) with grab-and-hold semantics — no
  egui claims either.
- **Tool model — Add / Select / Delete / Line (user-requested):** `enum Tool {
  Select, Add, Delete, Line }` + `Buttons::tool` (default `Tool::Select`). The
  top-row **Add**, **Select**, **Delete** and **Line** buttons are *tool* buttons:
  the active one renders
  in a solid "selected" state (accent background, brighter on hover, white
  label) via the `active` flag of `round_button`; inactive keeps the usual
  gray/light-blue hover styling. While **Add** is active, a left click on
  the image places a new square **centered at the cursor position** (the
  cursor's screen point converted to SVG units at the current view;
  `update_add` — raw `primary_pressed()` one-shot over the image rect,
  claim-free like the drag — random side 16–42 + palette color; the square
  is a new `<rect>` inside the SVG, never an egui widget/painter shape).
  Before the click, a **placement preview** guides the position: while
  the pointer is over the image and no button is held, the `ImageView`
  `preview` state holds the ghost of the square the click would place (centered on the
  cursor, side `next_square_side` — the exact size the click will place:
  pre-rolled from the 16–42 range, consumed and re-rolled by
  `add_square_at` — the click's own palette color via
  `next_square_color`);
  `build_screen_svg` draws it as a 50%-opacity (`PREVIEW_OPACITY`) dashed
  `<rect>` *inside the SVG*, after the squares (on top) — `Rectangle`
  derives `PartialEq` so the ghost is change-detected (a change sets
  `content_dirty` — one re-raster, the hover-hint idiom), the ghost is
  hidden while the button is *really* held (the commit frame and real
  holds — the pure gate `primary_really_held`, unit-tested in
  `image_view_tests.rs`; the *phantom* hold left when the WM eats the
  terminating release of a native move/resize we started is not a real
  hold — the `Window`'s `grab_release_lost` flag is set by
  `Window::move_or_resize` and cleared by the gate once the down state
  recovers or a fresh press
  lands over the image — a press that cannot have initiated the native
  op — so the ghost is not dead after a window drag/resize) and cleared
  when the tool switches away, and `build_save_svg` takes no preview
  (never saved). While **Delete** is active, a left click on the image removes the
  highlighted (frontmost) square under the cursor — the hover hint is the
  same SVG screen aid as the Select tool (the `ImageView` `hint` state),
  so the user sees
  which square a click would remove; `update_delete` — raw
  `primary_pressed()` one-shot over the image rect, claim-free, the same
  raw-pointer idiom as `update_add` (a click on empty image space is a
  no-op; the hint is cleared after a successful delete). While **Line** is
  active, a left click on the image connects two rectangles with a line:
  the first click makes the clicked rectangle the **pending endpoint**
  (highlighted with the center-hover fill — the SVG build's `pending`
  state, a screen aid that is never saved); while the pointer hovers a
  *different* rectangle, a **dashed preview** of the line the next click
  would commit is drawn center-to-center on top (`PREVIEW_OPACITY`); a
  second click on that other rectangle **commits** the line — its
  endpoints are the two rectangles' **ids** (`model::Line { id, from, to
  }`), resolved to their centers at render time, so moving a rectangle
  later moves its lines. A click on the pending rectangle again, or on
  empty image space, **cancels**; the pending endpoint and the preview
  are screen aids like the Add tool's ghost (cleared when the tool
  switches away, never saved); the same unordered pair is never added
  twice (`Line::same_pair` dedupe in `Document::add_line`). A click on an
  already placed line (within `LINE_HIT_PX` = 3 px of its on-screen
  segment, in empty space — the rectangles are hit-tested first)
  **removes** it, and deleting a rectangle removes all its lines
  (`Document::remove_lines_for_rect`); placed lines render as `<line>`
  elements below the squares (`LINE_STROKE` @ `LINE_WIDTH`).
  `update_line` — raw `primary_pressed()` one-shot over the image rect,
  claim-free, the same raw-pointer idiom as `update_add`. The cursor over
  the image is a crosshair while **Add**, **Delete** or **Line** is active (plain
  position test, suppressed over the buttons and the resize bands — in
  full screen the bands are inert, so the crosshair covers the whole
  image: the `bands_active` flag of `update_tool_cursor`). While
  **Select** is active, the
  left mouse has the existing move/resize behavior —
  `update_square_drag` returns early (dropping any in-flight grab/hint) in
  the Add and Delete tools. Double-click view-reset is **gated to the Select tool**
  (in the Add tool a double-click would place two squares instead; in the
  Delete tool the first click already removed the square under the cursor).
- **Left-drag moves or resizes a square** (with the **Select** tool
  active; press hit-tests the frontmost
  square: its **center** grabs it for a move, its **outline band** (6 px,
  capped per axis at a quarter of its on-screen size) grabs it for a
  resize — anchored per axis at the side opposite the grab point
  (`anchor_and_dir`), width and height resized **independently** (the
  object becomes a rectangle; new objects start as squares), minimum
  width/height 4; **move and resize are limited to the visible image
  (the current view), not the 160×160 canvas** (a square larger than the
  view stays flush with the view edge; the resize limit is the opposite
  view edge); the grab follows the
  pointer for as long as the button is held; sets `content_dirty` → one
  re-raster per applied frame); **hover cues are
  screen aids only** (center hover → fill `#2563eb`, edge hover → one
  `<line>` per edge the pointer is near — a corner → both edges meeting
  at that corner — inset by the corner radius, stroke `#0f172a` @ 1.6,
  drawn on top of the rect, which keeps its default stroke `#475569` @ 0.8;
  both applied *inside the SVG* via the `ImageView`
  `hint` state;
  never drawn with egui, never saved — `build_save_svg` takes no hint; the
  re-raster happens only when the hint changes); **right-drag pans the
  whole image, limited to the placeable region** (raw secondary-pointer state, so it works starting over a
  square/button and continues while held; after each pan step,
  `clamp_view` keeps the view inside the placeable region
  `[WORLD_MIN, WORLD_MAX]²` — the `MAX_VIEW`×`MAX_VIEW` (640×640) square
  centered on the 160×160 canvas, i.e. `[-240, 400]²` — so the pan can
  never leave the region where squares can be placed (at maximum
  zoom-out the view is pinned to exactly that region, making panning a
  no-op); new consts `MIN_VIEW`/`MAX_VIEW`/`WORLD_MIN`/`WORLD_MAX`
  (in `model.rs`), free fn `clamp_view` in `view.rs` (unit-tested:
  `pan_and_zoom_are_limited_to_the_placeable_region`); the on-screen
  grid spans the
  whole visible view, so it stays visible wherever the view is); wheel =
  zoom (cursor-anchored, size clamped to `view_width_limits(a)` so
  **both** view dimensions stay inside `MIN_VIEW`–`MAX_VIEW` = 20–640,
  and `clamp_view` keeps the view inside the same placeable region);
  double-click = `reset_view(a)` — the whole 160×160 canvas, centered,
  at the image aspect (`0 0 160 160` for a square image), **Select tool
  only** (see the tool-model bullet above).
- **Aspect invariant — the image follows the window's shape
  (user-requested: the displayed image was always a square; adjust it to
  the window size):** the view always keeps the image area's aspect
  (`a = img_h / img_w`) → uniform scale, no distortion (squares stay
  square). `fit_view_aspect` enforces it at the top of
  `show_svg` whenever the image area's **size or shape** changed, or the
  view's aspect no longer matches the image (e.g. a freshly loaded
  view), using small size and aspect tolerances (naive inequalities
  would chase floating-point/sub-pixel noise): a resize preserves the
  **zoom level** (SVG units per pixel) — the view scales with the image
  size (`w' = w·(W'/W)`, `h' = w'·a`), center preserved — and on an
  already-fitted view it is a no-op. The caller passes the `ImageView`
  render state's `img_size` (previous frame's image size, stored and
  updated every frame; a degenerate old size means ratio 1). Then the width is clamped to
  `view_width_limits(a)` and `clamp_view`-ed into the placeable region
  (test `fit_view_aspect_keeps_the_zoom_level_across_resizes`).
  Helpers, all unit-tested: `view_width_limits(a) =
  (max(MIN_VIEW, MIN_VIEW/a), min(MAX_VIEW, MAX_VIEW/a))` — `a = 1`
  reproduces the legacy 20/640 exactly (test
  `view_width_limits_respect_both_dimensions`); `clampf` — a clamp that
  survives crossing bounds (aspect beyond 32:1, where `f32::clamp` panics
  in debug): the closer bound, `x` itself when exactly halfway (test
  `clampf_clamps_and_survives_crossing_bounds`); `reset_view(a)` (test
  `reset_view_shows_the_whole_canvas_centered`). The `ImageView` render
  state's `tex_size` is `egui::Vec2` (both raster dimensions); the raster is 2× the image size
  (both dimensions). The texture is re-rasterized when the view leaves
  the rendered region, when it zooms in past the raster's 2× headroom
  (`view_past_zoom_in_headroom` in `view.rs` — a deeper crop would
  upsample the texture and blur the image: the zoom-out → zoom-in bug),
  when the content/hint/preview changes, or when the raster size changes.
- Registration order per frame: only the canvas
  (`Sense::click_and_drag()` — hover-zoom + double-click reset, Select tool
  only) and the 9 buttons register egui claims. Window-drag, the resize bands, and the band
  hover cursor are **claim-free** — driven from raw primary-pointer state /
  plain position tests (like the square move/resize and the right-drag
  pan), so they register no claim and cannot go stale after a native WM
  move/resize. In full screen they are skipped entirely (bands inert —
  see the resize-band bullet). The buttons use `Sense::click_and_drag()` (a click-only
  widget over a drag-only one reports both → would start a window drag on
  click). The `window_action_at` hit test (not registration order) now
  encodes the priority: buttons > bands > image > window move.

## Gotchas (egui 0.29, learned the hard way)

- Y grows downward.
- Default font has no ✕ glyph — draw × manually.
- `Layout` has no `with_margin` — use `add_space` + shifted rects.
- SVG string literals containing hex colors must be raw strings —
  `r##"..."##` when they contain a `"#` sequence (`r#"..."#` terminates
  early at the first `"#`; this bit us in `build_svg`).
- `Color32::r/g/b` are *methods* in 0.29 (not fields); `to_hex()` returns
  an 8-digit RGBA string — format `#{:02x}{:02x}{:02x}` yourself.
- No `NativeOptions::clear_color` (override `eframe::App::clear_color`),
  no `Response::active()`, no `ViewportCommand::Move { delta }`.
- `Response::dragged()` is button-agnostic — use
  `dragged_by(PointerButton::Primary)` or raw `PointerState` secondary
  events to separate left-drag from right-drag.
- Claim-based drags are unreliable on dynamic content (learned the hard
  way): `Response::dragged()`/`dragged_by` only hold while the pointer
  stays inside the widget rect, and during a long re-raster the pointer
  flies past the rect between frames → the drag silently drops (square
  dragging at ~5 fps on a 2040 px resvg pass). Drive drags over dynamic
  content from raw `PointerState` (`pressed`/`released`/`interact_pos`/
  `delta`) with grab-and-hold state, as `update_square_drag` and
  `update_pan` do.
- `Sense::drag()` does not include click — use `Sense::click_and_drag()`
  where click *and* drag must be claimable.
- `BeginResize(dir)` (like `StartDrag`) must be sent on the press frame
  while the button is still held — it starts a native interactive resize.
  Send it from a **raw** `primary_pressed()` one-shot trigger (not
  `drag_started()` on a `Sense::drag()` claim): the claim variant leaves the
  egui interaction system stale after the native resize ends (the WM
  consumes the terminating release), swallowing the next click — the bug the
  "must click once after a window drag/resize" fix removed.
- **After a native window move/resize, the primary button stays stuck
  "held" in egui.** The terminating release is eaten by the window manager
  during the pointer grab and never reaches egui (the *same* release-loss as
  the claim-based bug above — it persists even with the raw trigger because
  *we* are the ones that start the grab). While that stale state lasts,
  `Response::hovered()` is false for **every** widget (egui treats a
  click/drag as active, so its `hovered` set is empty) — which silently
  kills the button hover highlight (`round_button`) **and** the wheel-zoom
  gate (`show_svg`), both of which were gated on `hovered()`. A single real
  left-click clears it (it delivers the missing release). **Fix: gate hover
  + zoom on `Response::contains_pointer()`** — a geometric hit test that
  stays true over the widget regardless of the active/drag state (the API
  egui's own docs point to for styling during drags) — and read the zoom
  anchor from `pointer.interact_pos()`, not `hover_pos()` (which needs
  `hovered()`). Do NOT revert these to `hovered()`, or hover + zoom die
  again after every window drag/resize until the next click.
- **Never display the texture upscaled (blur after zoom-out → zoom-in):**
  the rendered region lags the view — a zoom-out re-rasters at the large
  region, and zooming back in only crops it (UV sub-rect), so past a 2×
  zoom-in the display *upsamples* the texture and the image turns
  blurry. Re-raster when the region exceeds the raster's 2× factor
  (`RASTER_OVERSAMPLE`) the view in any dimension —
  `view_past_zoom_in_headroom` (view.rs, unit-tested) in `show_svg`'s
  `needs_render`.
- Widget priority = registration order (last = topmost) for the widgets that
  still register claims (canvas + buttons). Window-drag / bands / band
  cursor are claim-free, so their priority vs. the buttons is set by the
  `window_action_at` hit test (buttons win the shared corner slivers), not
  by registration order.
- Use `_f32` suffixes on float literals passed to f32 APIs.
- `egui::Rect` exposes `min`/`max` positions — no `min_x`/`max_x`
  fields; use `rect.min.x`, `rect.max.y`.

## Conventions

- Update [gui-example/doc/README.md](gui-example/doc/README.md) when
  behavior or the dependency set changes.
- `cargo test` covers the SVG builder **and the save/load metadata
  round-trip** — keep it green.
- After **each code change**, regenerate the class diagram: run
  `auto-uml --lang rust --code-block --destination doc/diagram.md --source-code src`
  from [gui-example/](gui-example/) (its paths are relative) so
  [gui-example/doc/diagram.md](gui-example/doc/diagram.md) stays in sync
  with the code.
