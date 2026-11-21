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
  transparent background).
- **Image below the button row (user-confirmed):** the 340 px image starts
  10 px below the buttons (top edge y 48, bottom y 388) and must **not**
  overlap the top-row buttons (Save / Add / Close at y 10–38).
- **Dynamic SVG image, SVG-only squares (user-requested, stated twice):**
  the image starts empty (grid lines on a transparent background — the grid
  is a screen aid only and is **not** saved); the **Add** button
  (top row, between Save and Close) appends squares; squares are drawn **only** as `<rect>`
  elements inside the dynamically built SVG string
  (`build_svg` → resvg texture via
  `egui_extras::image::load_svg_bytes_with_size`) — *no egui widgets and
  no painter shapes may be added to draw the rectangles*. Interaction
  with squares is a raw primary-pointer hit-test (rect containment against
  `interact_pos()`) with grab-and-hold semantics — no egui claims either.
- **Left-drag moves a square** (press hit-tests the frontmost square and
  grabs it; the grab follows the pointer for as long as the button is
  held; clamped to the 160×160 canvas; sets `content_dirty` → one re-raster
  per move frame); **right-drag pans the whole image** (raw
  secondary-pointer state, so it works starting over a square/button and
  continues while held; the on-screen grid spans the whole visible view, so
  it stays visible wherever the view is); wheel = zoom (cursor-anchored,
  clamped 20–640 units); double-click = reset to `0 0 160 160`.
- Registration order per frame: window-drag → canvas
  (`Sense::click_and_drag()`) → Add → Save → Close. Squares register no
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

## Conventions

- Update [gui-example/doc/README.md](gui-example/doc/README.md) when
  behavior or the dependency set changes.
- `cargo test` covers the SVG builder — keep it green.
