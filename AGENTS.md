# AGENTS.md

One-file egui/eframe app: [gui-example/src/main.rs](gui-example/src/main.rs).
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

- Borderless 360×396 window, rounded corners (`Rounding::same(24.0)`), true
  transparency (clear color `[0,0,0,0]`).
- Whole-window drag: `ui.interact(max_rect, Sense::drag())` +
  `ViewportCommand::StartDrag`; registered **first** each frame.
- Round close button inset ~10 px; × drawn as two line segments (never a
  glyph). Save button top-left (rfd dialog, default `squares.svg`,
  `Saved`/`Failed` feedback ~2.5 s; saves all squares only — no grid,
  transparent background; saved `viewBox` = current view, so squares
  outside it are clipped from the file; the saved file also carries a
  `<metadata>` element with the JSON reconstruction data — per rectangle
  `id`/`shape`/`x`/`y`/`width`/`height`/`rx`/`fill`/`stroke`/
  `stroke-width`, plus `viewBox` and canvas size — so the image can be
  rebuilt from the file alone (`build_svg(..., with_metadata)` +
  `svg_metadata`; consts `RX`/`STROKE_WIDTH` are the shared source for
  the rendered `<rect>`'s radius/outline; tested:
  `saved_svg_metadata_reconstructs_all_rectangles`; the on-screen build
  never carries it).
- **Load button (top row, right of Save):** row layout is
  `Save 10–74, Load 114–178, Add 218–282, Close 322–350` (all y 10–38,
  40 px gaps). `App::load_svg` opens a native open dialog (rfd
  `pick_file()`, cancel = no-op), reads the file, and parses the
  `<metadata>` JSON via `parse_saved_svg` (helpers `metadata_text`,
  `MetaDoc`/`MetaRect` serde structs, `color_from_hex`; deps
  `serde`/`serde_json`). The loaded image **replaces** the current one:
  the old squares are discarded, ids reassigned `1..n` in document
  order, `next_id = n + 1`, the saved `viewBox` is restored (size clamped
  to `MIN_VIEW`–`MAX_VIEW`, then `clamp_view`-ed into the placeable
  region), any in-flight drag/hint is dropped, `content_dirty` set. Files
  without a parseable `<metadata>` element are rejected with `Failed`
  feedback + hover reason (`App::load_feedback`, same pattern as
  `save_feedback`, ~2.5 s). Tests: `load_roundtrip_restores_squares_and_view`,
  `load_rejects_files_without_usable_metadata`,
  `load_empty_metadata_yields_no_squares`,
  `load_clamps_an_out_of_range_saved_view`,
  `color_from_hex_parses_short_and_long_forms`.
- **Image below the button row (user-confirmed):** the 340 px image starts
  10 px below the buttons (top edge y 48, bottom y 388) and must **not**
  overlap the top-row buttons (Save / Load / Add / Close at y 10–38).
- **Dynamic SVG image, SVG-only squares (user-requested, stated twice):**
  the image starts empty (grid lines on a transparent background — the grid
  is a screen aid only and is **not** saved); the **Add** button
  (top row, between Load and Close) appends squares; squares are drawn **only** as `<rect>`
  elements inside the dynamically built SVG string
  (`build_svg` → resvg texture via
  `egui_extras::image::load_svg_bytes_with_size`) — *no egui widgets and
  no painter shapes may be added to draw the rectangles*. Interaction
  with squares is a raw primary-pointer hit-test (center vs. outline-band
  zone test against `interact_pos()`) with grab-and-hold semantics — no
  egui claims either.
- **Left-drag moves or resizes a square** (press hit-tests the frontmost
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
  screen aids only** (center hover → fill `#2563eb`, outline hover →
  stroke `#0f172a` @ 1.6, restyled *inside the SVG* via `App::hint`;
  never drawn with egui, never saved — save passes `hint = None`; the
  re-raster happens only when the hint changes); **right-drag pans the
  whole image, limited to the placeable region** (raw secondary-pointer state, so it works starting over a
  square/button and continues while held; after each pan step,
  `clamp_view` keeps the view inside the placeable region
  `[WORLD_MIN, WORLD_MAX]²` — the `MAX_VIEW`×`MAX_VIEW` (640×640) square
  centered on the 160×160 canvas, i.e. `[-240, 400]²` — so the pan can
  never leave the region where squares can be placed (at maximum
  zoom-out the view is pinned to exactly that region, making panning a
  no-op); new consts `MIN_VIEW`/`MAX_VIEW`/`WORLD_MIN`/`WORLD_MAX`
  (top of `main.rs`), free fn `clamp_view` (unit-tested:
  `pan_and_zoom_are_limited_to_the_placeable_region`); the on-screen
  grid spans the
  whole visible view, so it stays visible wherever the view is); wheel =
  zoom (cursor-anchored, size clamped to `MIN_VIEW`–`MAX_VIEW` = 20–640,
  and `clamp_view` keeps the view inside the same placeable region);
  double-click = reset to
  `0 0 160 160` (inside the region, so no clamping needed).
- Registration order per frame: window-drag → canvas
  (`Sense::click_and_drag()`) → Add → Save → Load → Close. Squares register no
  claims at all — they are driven from raw primary-pointer state (like the
  right-drag pan). The buttons use `Sense::click_and_drag()` (a click-only
  widget over a drag-only one reports both → would start a window drag on
  click).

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
- Widget priority = registration order (last = topmost) — see the order
  in "Do NOT regress".
- Use `_f32` suffixes on float literals passed to f32 APIs.
- `egui::Rect` exposes `min`/`max` positions — no `min_x`/`max_x`
  fields; use `rect.min.x`, `rect.max.y`.

## Conventions

- Update [gui-example/doc/README.md](gui-example/doc/README.md) when
  behavior or the dependency set changes.
- `cargo test` covers the SVG builder **and the save/load metadata
  round-trip** — keep it green.
