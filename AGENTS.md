# AGENTS.md

One-file egui/eframe app: [gui-example/src/main.rs](gui-example/src/main.rs).
Full docs: [gui-example/doc/README.md](gui-example/doc/README.md).

## Build & run

`RUSTUP_TOOLCHAIN` is broken on this machine — always run cargo as:

```sh
cd gui-example && env -u RUSTUP_TOOLCHAIN cargo build    # or: run, test, build --release
```

The `[profile.release]` in `Cargo.toml` (lto, strip, panic=abort) is
intentional for binary size — keep it.

## Do NOT regress (user-confirmed)

- Borderless 360×396 window, rounded corners (`Rounding::same(24.0)`), true
  transparency (clear color `[0,0,0,0]`).
- Whole-window drag: `ui.interact(max_rect, Sense::drag())` +
  `ViewportCommand::StartDrag`; registered **first** each frame.
- Round close button inset ~10 px; × drawn as two line segments (never a
  glyph). Save button top-left (rfd dialog, default `squares.svg`,
  `Saved`/`Failed` feedback ~2.5 s).
- **Image below the button row (user-confirmed):** the 340 px image starts
  10 px below the buttons (top edge y 48, bottom y 388) and must **not**
  overlap the top-row buttons (Save / Add / Close at y 10–38).
- **Dynamic SVG image, SVG-only squares (user-requested, stated twice):**
  the image starts empty (gradient background only); the **Add** button
  (top row, between Save and Close) appends squares; squares are drawn **only** as `<rect>`
  elements inside the dynamically built SVG string
  (`build_svg` → resvg texture via
  `egui_extras::image::load_svg_bytes_with_size`) — *no egui widgets and
  no painter shapes may be added to draw the rectangles*. Interaction
  with squares is via invisible `ui.interact` claims over their screen
  rects only.
- **Left-drag moves a square** (clamped to the 160×160 canvas; sets
  `content_dirty` → one re-raster per move frame); **right-drag pans the
  whole image** (raw secondary-pointer state, so it works starting over a
  square/button and continues while held); wheel = zoom (cursor-anchored,
  clamped 20–640 units); double-click = reset to `0 0 160 160`.
- Registration order per frame: window-drag → canvas
  (`Sense::click_and_drag()`) → squares → Add → Save → Close. The buttons
  use `Sense::click_and_drag()` (a click-only widget over a drag-only one
  reports both → would start a window drag on click).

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
- `Sense::drag()` does not include click — use `Sense::click_and_drag()`
  where click *and* drag must be claimable.
- Widget priority = registration order (last = topmost) — see the order
  in "Do NOT regress".
- Use `_f32` suffixes on float literals passed to f32 APIs.

## Conventions

- Update [gui-example/doc/README.md](gui-example/doc/README.md) when
  behavior or the dependency set changes.
- `cargo test` covers the SVG builder — keep it green.
