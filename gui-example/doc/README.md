# gui-example

A small Rust GUI demo with [eframe](https://github.com/emilk/egui) 0.29.
The whole app is one file: [src/main.rs](../src/main.rs)
(deps: `eframe` 0.29, `egui_extras` 0.29 with the `svg` feature, `rfd` 0.15
for the native file dialogs, `serde` + `serde_json` for parsing the
saved-file metadata).

Instead of a static artwork, the app renders a **dynamically generated SVG
image**: it starts empty (just grid lines on a transparent
background) and the user can
add squares with an **Add** button, and can save or load the whole image
(Save / Load buttons). Each square is a plain `<rect>` inside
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
- **Add button** in the top row (Save / Load / Add / Close), between Load
  and Close (same style as them): each click appends one square to the SVG image with a random position, side
  (16–42 SVG units), and color from a fixed 6-color palette. The square
  appears as a new `<rect>` inside the re-rasterized image (one resvg
  pass), never as an egui widget or painter shape.
- **Move & resize squares:** left-drag a square's **center** to move it;
  left-drag its **outline** (a 6 px band around the edge, per axis capped
  at a quarter of its on-screen size) to **resize** it — width and height
  change **independently** (a square becomes a rectangle and back),
  anchored at the side(s) opposite the grab point, growing or shrinking
  toward the pointer (minimum width/height 4 SVG units). A press grabs
  the frontmost square under the pointer and the grab follows the pointer
  for as long as the button is held (even if the pointer leaves the square
  or the image); release drops it. **Move and resize are limited to the
  visible image (the current view), not the 160×160 canvas:** zoomed or
  panned out, a square can be moved anywhere in the visible image, and a
  resize can grow until the opposite view edge (a square larger than the
  view stays flush with the view edge). Moving/resizing re-rasterizes the
  image on the following frame (the `<rect>` in the SVG changes).
- **Hover cues:** hovering a square's center highlights its **fill**
  (blue), hovering its outline highlights the **outline** (darker and
  thicker) — both applied *inside the SVG* (the hovered `<rect>` is
  restyled in place), telling the user what a left press will do (move vs.
  resize). The highlight is a screen aid only: it is **not** saved with
  the file.
- **Pan the image:** right-drag anywhere over the image moves the whole
  view (viewBox). **The pan is limited to the placeable region** — the
  640×640 SVG-unit square centered on the 160×160 canvas (`[-240, 400]²`):
  the view must stay entirely inside it at any zoom, so the image can
  never be dragged out of the region where squares can be placed. Zoomed
  out to 640 (maximum) the whole region is visible and panning is a
  no-op; zoomed in, the view can slide inside it. The grid pattern spans
  the whole visible image, so it stays visible wherever the view is.
  Left-drag on the plain background does nothing.
- **Save button** top-left (mirrors the close button): opens a native
  “Save as” dialog (`rfd`, default name `squares.svg`) and writes all
  squares — the on-screen grid is a screen aid only and is **not** saved —
  with the `viewBox` and raster size swapped to the current view, zoom/pan
  included (squares that lie outside the current view are therefore
  clipped from the saved file) — as an `.svg` file (transparent
  background). The saved file also carries a `<metadata>` element with a
  JSON document — every rectangle's position, size, shape and style,
  plus the `viewBox` and canvas size — enough to reconstruct the image
  from the file alone. The button briefly
  shows `Saved`/`Failed` (hover for the full message, e.g. the saved path),
  then reverts to `Save`.
- **Load button** in the top row, right of Save (same style as the other
  text buttons): opens a native “Open” dialog (`rfd`) and loads a saved
  SVG image — it extracts the `<metadata>` JSON that Save embeds and
  **replaces the current image** with it: the current squares are
  discarded, every rectangle comes back with its position, size and
  color, and the saved view (`viewBox`, clamped into the placeable
  region) is restored. Files without usable app metadata are rejected.
  The button briefly shows `Loaded`/`Failed` (hover for the full message,
  e.g. the file path or the parse error), then reverts to `Load`.
- **Zoom:** scroll wheel over the image, cursor-anchored, view size
  clamped to 20–640 SVG units; the view is kept inside the placeable
  region (the 640×640 square centered on the canvas, `[-240, 400]²`), so
  zooming can never push it out of the region where squares can be
  placed. **Double-click** resets the view to `0 0 160 160`.
- **Unit tests** (`cargo test`) cover the SVG builder (grid-only render,
  grid-free save, one `<rect>` per square, custom viewBox/raster size,
  hover-hint restyle, saved-file metadata — the JSON reconstruction data
  with every rectangle's position/size/style, saved-file metadata parsing
  — round-trip load, rejection of files without or with invalid metadata,
  out-of-range saved-view clamping, hex-color parsing) and the interaction math
  (zone hit-test, per-axis anchor, per-axis anchored resize) plus the
  view-inside check and the view clamp that keeps pan/zoom inside the
  placeable region (`[-240, 400]²`).

## Interaction model

egui's core interaction is **button-agnostic** (`PointerEvent::Pressed`
does not record which button started a drag), and widget priority is
registration order (last registered = topmost). The per-frame registration
order is therefore:

1. window-drag claim (whole panel, `Sense::drag()`),
2. canvas claim (image rect, `Sense::click_and_drag()` — blocks window-drag
   over the image; hover, zoom, double-click reset; left-drag on the
   background is a no-op),
3. Add, Save, Load, Close buttons (`Sense::click_and_drag()`, `clicked()`).

The squares register **no** claims at all: they are hit-tested against the
raw primary-pointer state (`update_square_drag`), exactly like the
right-drag pan (`update_pan`) uses the raw secondary-pointer state. Both
drags read `pressed`/`released` + `interact_pos()` + `delta()` from
`InputState::pointer`, so:

- a left press over a square grabs it (frontmost wins — later squares paint
  over earlier ones in the SVG): a press in the square's **center** grabs
  it for a **move** (follows the pointer delta), a press in its **outline
  band** grabs it for a **resize** (the anchored shape extends toward
  the pointer — see *Square move & resize (left-drag)* below); the grab
  follows the pointer for as long as the button is held (even if the
  pointer leaves the square or the image), and is dropped on release;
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
- **Buttons:** Save / Load / Add / Close are all `ui.interact` claims over
  fixed rects pinned to the panel `max_rect` (no layout space), drawn with
  the shared `round_button` helper (gray → light blue on hover;
  Save/Load/Add with a centered label, Close with two `line_segment`
  diagonals for the ×).
  They sit in the top row *above* the image (the image starts 10 px below
  them), and are registered after the window-drag claim, so a click on a
  button cannot fall through to a window drag.
- **Squares (SVG-only):** `struct Square { id, center, size, color }` in
  SVG units (the canvas is `0..160`; the visible view can extend beyond
  it — zoom/pan — and squares may live anywhere in the visible image);
  `size` is the (width, height) pair — new objects start as equal-sized
  squares inside the canvas. `build_svg` emits one
  `<rect x y width height rx="3" fill="#rrggbb" stroke="#475569"
  stroke-width="0.8"/>` per square after the grid background (render only
  — see the grid note below; later squares paint over earlier ones — SVG
  document order). The square's *screen* rect is computed as
  `img_rect.min + (sq.rect().min − view.min) × (img_width / view.w)` and
  used only for the left-press hit-test (`hit_zone` against
  `interact_pos()` — center vs. a 6 px outline band — no egui claim, no
  pixels, no layout space).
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
  dependency); `App::add_square` picks a side 16–42 (new objects are
  squares) and keeps the center clamped so the object stays inside the
  canvas.
- **Top-row buttons:** Save x 10–74, Load x 114–178, Add x 218–282
  (64×28), Close x 322–350 (28×28) — all y 10–38, 40 px gaps, in the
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
  (any pan or zoom), when the squares change (`content_dirty` — set by
  Add, by moving/resizing a square, or by a hover-hint change), when the
  raster size changes (window resize), after an error, or on the first
  frame — never otherwise per frame.
- **Pan (right-drag):** raw `PointerState` —
  `secondary_pressed()` + `interact_pos()` inside the image rect starts
  it, `secondary_released()` stops it, and while `panning` the delta is
  applied as `view.xy −= pointer.delta() / (img_width / view.w)`, after
  which `clamp_view` keeps the view inside the placeable region
  `[WORLD_MIN, WORLD_MAX]²` (the `MAX_VIEW`×`MAX_VIEW` = 640×640 square
  centered on the 160×160 canvas, i.e. `[-240, 400]²`): the pan can never
  leave the region where squares can be placed, and at maximum zoom-out
  the view is pinned to exactly that region (panning is a no-op).
  (The canvas claim cannot distinguish which button dragged —
  `Response::dragged()` is button-agnostic — so the pan reads the pointer
  state directly.)
- **Square move & resize (left-drag):** raw `PointerState` in
  `update_square_drag`. On `primary_pressed()`, `hit_zone` against
  `interact_pos()` (frontmost square first — reverse document order;
  band = 6 px, capped per axis at a quarter of the on-screen width/height)
  sets `App::dragged: Option<(u32, Zone)>`:
  - **center → move:** while the grab is held and the pointer moved,
    `sq.center += pointer.delta() / scale` (per axis kept inside the
    visible image — the current view; if the square is larger than the
    view on an axis it stays flush with that view edge);
  - **outline band → resize:** at grab time `anchor_and_dir` picks the
    anchor per axis (the side opposite the grab half) and `dir` the sign
    toward the grab side; each held frame `resize_square` rebuilds the
    active axis/axes as the anchored shape whose grabbed outline passes
    through the pointer (EdgeX: width = |dx|, EdgeY: height = |dy|,
    Corner: both), the inactive axis untouched, each clamped to
    `[MIN_SIDE = 4, view limit]` — the view limit is how far the anchor
    reaches toward the grab side within the current view — a square
    becomes a rectangle (or back), width and height independent.
  `primary_released()` drops the grab (after applying that frame's final
  state); `content_dirty = true` on every applied change → one re-raster.
  No egui claims are involved — the squares only exist as `<rect>`s in
  the SVG string.
- **Hover cues (screen aid only):** every frame, the frontmost square
  under the pointer — with its zone, or the grabbed square's id + zone
  while a drag is held — becomes `App::hint: Option<(u32, Zone)>`.
  `build_svg` restyles that one `<rect>` in place: center → fill
  `#2563eb`, outline → stroke `#0f172a` @ 1.6 (default: the square's own
  color, stroke `#475569` @ 0.8). Nothing is drawn with egui, and the
  re-raster happens **only** when the hint changes (a square or zone
  transition), not per frame. The save path passes `hint = None` — the
  cues are never saved.
- **Zoom:** `raw_scroll_delta.y` (wheel up → y > 0 → zoom in), the point
  under the cursor stays fixed, size clamped to 20–640, and
  `clamp_view` then keeps the view inside the placeable region
  `[-240, 400]²` (zooming out near a corner could otherwise push it
  outside). Every zoom re-rasterizes (the texture always covers exactly
  the view) — one ~1.5 ms pass in release (constant 2× raster).
- **Save:** `App::save_svg` builds the same SVG without the grid or the
  hover hint (squares only, transparent background — both are screen
  aids, so `with_grid = false` and `hint = None`), **with the
  reconstruction metadata** (`with_metadata = true`: a `<metadata>`
  element right after the `<svg>` tag holding the JSON document from
  `svg_metadata` — `id`/`shape`/`x`/`y`/`width`/`height`/`rx`/`fill`/
  `stroke`/`stroke-width` per rectangle, plus `viewBox` and canvas size),
  current `view` as `viewBox`, raster = 2 × on-screen side, and writes it
  with
  `std::fs::write`; the destination
  comes from
  `rfd::FileDialog::new().set_title("Save SVG image").set_file_name("squares.svg").save_file()`
  (`None` = user cancelled → nothing happens). Transient feedback lives in
  `App::save_feedback: Option<(f64, bool, String)>` (time, success,
  detail) and is compared against `InputState::time` — a plain `f64` in
  egui 0.29 (the `Option<f64>` at `data/input.rs:49` is
  `RawInput::time`). The dialog blocks the UI thread while open — standard
  for egui apps.
- **Load:** `App::load_svg` opens
  `rfd::FileDialog::new().set_title("Load SVG image").set_file_name("squares.svg").pick_file()`
  (`None` = cancelled → no-op), reads the file, and parses it with
  `parse_saved_svg`: `metadata_text` extracts the `<metadata>` element
  content (the JSON written by `svg_metadata`), which serde deserializes
  into `MetaDoc`/`MetaRect` — unknown fields (`format`, `version`,
  `generator`, `canvas`, and per rectangle `id`, `shape`, `rx`, `stroke`,
  `stroke-width`) are ignored; `fill` is parsed by `color_from_hex`
  (short and long hex forms, fallback `#ffd65a`), rectangles with
  width/height ≤ 0 are skipped. The result **replaces** the current
  image: `squares` rebuilt with ids `1..n` in document order (`next_id =
  n + 1`), `view` restored from the saved `viewBox` (fallback
  `0 0 160 160`), size clamped to `MIN_VIEW`–`MAX_VIEW` and then
  `clamp_view`-ed into the placeable region; any in-flight
  move/resize/hint is dropped and `content_dirty = true` (one re-raster).
  Files without a `<metadata>` element, with an empty one, or with
  invalid JSON are rejected with a human-readable error. Transient
  feedback lives in `App::load_feedback` (same pattern as
  `save_feedback`) — the button briefly shows `Loaded`/`Failed` (hover
  for the full message), then reverts to `Load`. The dialog blocks the
  UI thread while open — standard for egui apps.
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
