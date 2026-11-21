# gui-example

A small Rust GUI demo with [eframe](https://github.com/emilk/egui) 0.29.
The whole app is one file: [src/main.rs](../src/main.rs)
(deps: `eframe` 0.29, `egui_extras` 0.29 with the `svg` feature, `rfd` 0.15
for the native save dialog).

Instead of a static artwork, the app renders a **dynamically generated SVG
image**: it starts empty (just grid lines on a transparent
background) and the user can
add squares with an **Add** button. Each square is a plain `<rect>` inside
the SVG string — the app draws **no** GUI elements or painter shapes for
them; the only pixels come from the SVG being rasterized (resvg) into the
shared texture.

## Features

- **Borderless window** (360×396 px) with client-side rounded corners and
  true transparency.
- **Whole-window dragging** from empty space (native
  `ViewportCommand::StartDrag`; works on X11 and KDE Wayland).
- **Round close button** top-right (inset ~10 px): gray → light blue on
  hover, click closes; the × is drawn as two line segments (not a glyph).
- **Add button** in the top row, between Save and Close (same style as
  them): each click appends one square to the SVG image with a random position, side
  (16–42 SVG units), and color from a fixed 6-color palette. The square
  appears as a new `<rect>` inside the re-rasterized image (one resvg
  pass), never as an egui widget or painter shape.
- **Move squares:** left-drag a square to move it; it stays fully inside
  the 160×160 canvas (clamped). A press grabs the frontmost square under
  the pointer and the grab follows the pointer for as long as the button
  is held (even if the pointer leaves the square or the image); release
  drops it. Moving re-rasterizes the image on the following frame (the
  `<rect>` position in the SVG changes).
- **Pan the image:** right-drag anywhere over the image moves the whole
  view (viewBox). The grid pattern spans the whole visible image, so it
  stays visible wherever the view is. Left-drag on the plain background
  does nothing.
- **Save button** top-left (mirrors the close button): opens a native
  “Save as” dialog (`rfd`, default name `squares.svg`) and writes all
  squares — the on-screen grid is a screen aid only and is **not** saved —
  with the `viewBox` and raster size swapped to the current view, zoom/pan
  included — as an `.svg` file (transparent background). The button briefly
  shows `Saved`/`Failed` (hover for the full message, e.g. the saved path),
  then reverts to `Save`.
- **Zoom:** scroll wheel over the image, cursor-anchored, view size
  clamped to 20–640 SVG units. **Double-click** resets the view to
  `0 0 160 160`.
- **Unit tests** (`cargo test`) cover the SVG builder (grid-only render,
  grid-free save, one `<rect>` per square, custom viewBox/raster size) and
  the view-inside check.

## Interaction model

egui's core interaction is **button-agnostic** (`PointerEvent::Pressed`
does not record which button started a drag), and widget priority is
registration order (last registered = topmost). The per-frame registration
order is therefore:

1. window-drag claim (whole panel, `Sense::drag()`),
2. canvas claim (image rect, `Sense::click_and_drag()` — blocks window-drag
   over the image; hover, zoom, double-click reset; left-drag on the
   background is a no-op),
3. Add, Save, Close buttons (`Sense::click_and_drag()`, `clicked()`).

The squares register **no** claims at all: they are hit-tested against the
raw primary-pointer state (`update_square_drag`), exactly like the
right-drag pan (`update_pan`) uses the raw secondary-pointer state. Both
drags read `pressed`/`released` + `interact_pos()` + `delta()` from
`InputState::pointer`, so:

- a left press over a square grabs it (frontmost wins — later squares paint
  over earlier ones in the SVG); the grab follows the pointer delta for as
  long as the button is held (even if the pointer leaves the square or the
  image), and is dropped on release;
- a right press over the image starts the pan; it continues while the
  button is held, even if the pointer leaves the image (drag-capture-like).

The buttons win the click where they sit (they are registered *after* the
window-drag claim, so a click cannot fall through to it).

The earlier design gave each square its own invisible `ui.interact` claim
and read `dragged_by(PointerButton::Primary)`; the per-frame claim
resolution kept dropping the drag (during a long re-raster the pointer
flies past the square's rect between frames), so square movement now uses
raw pointer state too.

Buttons use `Sense::click_and_drag()` (not `click()`): a click-only widget
on top of a drag-only widget reports **both** (click to the button *and*
drag to the window), which would start a native window drag while clicking
a button.

## Build & run

```sh
cd gui-example
env -u RUSTUP_TOOLCHAIN cargo run               # RUSTUP_TOOLCHAIN is broken on this machine — always unset it
env -u RUSTUP_TOOLCHAIN cargo build --release   # size-optimized profile (~9 MB vs ~220 MB debug)
env -u RUSTUP_TOOLCHAIN cargo test              # unit tests for the SVG builder
```

## Implementation notes

- **Transparency / rounded corners:** `with_decorations(false)` +
  `with_transparent(true)`, `eframe::App::clear_color` → `[0,0,0,0]`; the
  dark rounded background is painted client-side with
  `rect_filled(..., Rounding::same(24.0), ...)`.
- **Buttons:** Add / Save / Close are all `ui.interact` claims over fixed
  rects pinned to the panel `max_rect` (no layout space), drawn with the
  shared `round_button` helper (gray → light blue on hover; Add/Save with
  a centered label, Close with two `line_segment` diagonals for the ×).
  They sit in the top row *above* the image (the image starts 10 px below
  them), and are registered after the window-drag claim, so a click on a
  button cannot fall through to a window drag.
- **Squares (SVG-only):** `struct Square { id, center, side, color }` in
  SVG units (image space `0..160`). `build_svg` emits one
  `<rect x y width height rx="3" fill="#rrggbb"/>` per square after the
  grid background (render only — see the grid note below; later squares
  paint over earlier ones — SVG document order). The square's *screen* rect is computed as
  `img_rect.min + (sq.rect().min − view.min) × (img_width / view.w)` and
  used only for the left-drag hit-test (plain rect containment against
  `interact_pos()` — no egui claim, no pixels, no layout space).
- **Grid background (screen aid only):** the "empty" canvas is graph paper
  generated by `grid_line_d` — minor lines every 10 SVG units (stroke
  `#334155`, w 0.35), major every 50 (stroke `#475569`, w 0.75) — as two
  plain `<path>`s. The lines are aligned to the canvas grid (multiples of
  the step in SVG space) and span the full current view, so the pattern
  stays put and stays visible no matter where the view pans (negative view
  coordinates included). There is no base fill rect: the background is
  transparent and the panel shows through. The grid is emitted only for the
  on-screen render (`build_svg …, with_grid = true`); the saved file is
  built with `with_grid = false` (squares only).
- **Randomness:** a tiny xorshift64* RNG seeded from `SystemTime` (no
  dependency); `App::add_square` picks side 16–42 and keeps the center
  clamped so the square stays inside the canvas.
- **Add button:** top row between Save (x 10–74) and Close (x 322–350),
  rect 64×28 at x 166–230, y 10–38 — the same band as Save/Close, in the
  strip above the image (the image starts at y 48).
- **Sizing & position:** `side = panel width − 20 px` (10 px gap to the
  window border, so 340×340 px at the default window). The image starts
  10 px below the top button row (top edge y 48) and ends at y 388 —
  8 px above the bottom border — so it never overlaps the buttons. The
  SVG region rasterized is exactly the current view (no pan margin — resvg
  renders at the SVG `width`/`height`): always at `2 × side` px (680 px at
  the default window — a 2× supersample, one ~1.5 ms resvg pass in a
  release build; ~46 ms in the unoptimized dev profile, so **run
  `cargo run --release`** for smooth drags), in every state — at rest and
  while a square is being dragged or the image is panned — so the image
  (grid and squares) looks exactly the same while dragging as at rest.
  (The old `MARGIN_FACTOR = 3` — 2040 px, ~200 ms per pass in the dev
  profile — made square dragging stutter and drop.)
- **Dynamic viewBox (view-exact texture):** state is
  `App::view: [f32; 4]` (x, y, w, h) plus `App::rendered: [f32; 4]`
  (region the texture covers — always exactly the view at the moment of
  the last rasterization), `svg_texture: Option<TextureHandle>`, and
  `tex_size: f32`. `build_svg` sets the `viewBox` attribute and the raster
  `width`/`height`; the region rendered is the view itself. The texture is
  re-rasterized (one resvg pass — ~1.5 ms in release / ~46 ms in dev, at
  the constant 2× raster — via `egui_extras::image::load_svg_bytes_with_size` +
  `ctx.load_texture`) **only** when the view leaves the rendered region
  (any pan or zoom), when the squares change (`content_dirty` — set by Add
  and by moving a square), when the raster size changes (window resize),
  after an error, or on the first frame — never
  otherwise per frame.
- **Pan (right-drag):** raw `PointerState` —
  `secondary_pressed()` + `interact_pos()` inside the image rect starts
  it, `secondary_released()` stops it, and while `panning` the delta is
  applied as `view.xy −= pointer.delta() / (img_width / view.w)`.
  (The canvas claim cannot distinguish which button dragged —
  `Response::dragged()` is button-agnostic — so the pan reads the pointer
  state directly.)
- **Square move (left-drag):** raw `PointerState` in
  `update_square_drag` — on `primary_pressed()`, a rect-containment hit
  test against `interact_pos()` (frontmost square first — reverse document
  order) sets `App::dragged_sq: Option<u32>`; while the grab is held and
  the pointer moved, `sq.center += pointer.delta() / scale` (clamped to
  the canvas) and `content_dirty = true`; `primary_released()` drops the
  grab (after applying that frame's final delta). No egui claims are
  involved — the squares only exist as `<rect>`s in the SVG string.
- **Zoom:** `raw_scroll_delta.y` (wheel up → y > 0 → zoom in), the point
  under the cursor stays fixed, size clamped to 20–640. Every zoom
  re-rasterizes (the texture always covers exactly the view) — one ~1.5 ms
  pass in release (constant 2× raster).
- **Save:** `App::save_svg` builds the same SVG without the grid (squares
  only, transparent background — the grid is a screen aid, so
  `with_grid = false`), current `view` as `viewBox`, raster = 2 ×
  on-screen side, and writes it with `std::fs::write`; the destination
  comes from
  `rfd::FileDialog::new().set_title("Save SVG image").set_file_name("squares.svg").save_file()`
  (`None` = user cancelled → nothing happens). Transient feedback lives in
  `App::save_feedback: Option<(f64, bool, String)>` (time, success,
  detail) and is compared against `InputState::time` — a plain `f64` in
  egui 0.29 (the `Option<f64>` at `data/input.rs:49` is
  `RawInput::time`). The dialog blocks the UI thread while open — standard
  for egui apps.
- **Drawing:** `egui::Image::new(&TextureHandle)` +
  `.fit_to_exact_size(side × side)` + `.uv(view sub-rect)` — egui UV and
  SVG both grow downward, so the mapping is direct (no flip).
- **egui 0.29 quirks:**
  - default font has no ✕ glyph → draw the × with two `line_segment`
    calls;
  - Y grows **downward** (`c + vec2(-h, -h)` is the top-left);
  - `Image::new(source)` takes the source only (size comes from
    `SizedTexture`); set the display size with `.fit_to_exact_size(…)` and
    crop with `.uv(…)`;
  - `TextureHandle` (owned) is not `Into<SizedTexture>` — pass the
    reference (`&handle`); `ctx.load_texture` takes `TextureOptions` (e.g.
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
    `dragged_by(PointerButton::Primary)` (or the raw secondary pointer
    state) to tell left-drag from right-drag;
  - widget priority = registration order (last = topmost), and a
    click-only widget over a drag-only widget reports *both* → register
    window-drag first, then canvas, then buttons, and give the buttons
    `click_and_drag` (see *Interaction model* above);
  - per-frame `Response::dragged()`/claims are unreliable for drags over
    dynamic content: the claim only holds while the pointer stays inside
    the rect, and during a long re-raster the pointer flies past it → the
    drag silently drops. Drive both the square drag and the pan from raw
    `PointerState` (`pressed`/`released`/`interact_pos`/`delta`) instead.
