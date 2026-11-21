# gui-example

A small Rust GUI demo with [eframe](https://github.com/emilk/egui) 0.29.
The whole app is one file: [src/main.rs](../src/main.rs)
(deps: `eframe` 0.29, `egui_extras` 0.29 with the `svg` feature, `rfd` 0.15
for the native save dialog).

## Features

- **Borderless window** (360×396 px) with client-side rounded corners and
  true transparency.
- **Whole-window dragging** from empty space (native
  `ViewportCommand::StartDrag`; works on X11 and KDE Wayland).
- **Round close button** top-right (inset ~10 px): gray → light blue on
  hover, click closes; the × is drawn as two line segments (not a glyph).
- **Save button** top-left (mirrors the close button): opens a native
  “Save as” dialog (`rfd`, default name `smiley.svg`) and writes the
  *currently shown view* — i.e. `SVG_SOURCE` with the `viewBox` and raster
  size swapped to the current view, zoom/pan included — as an `.svg` file.
  The button briefly shows `Saved`/`Failed` (hover for the full message,
  e.g. the saved path), then reverts to `Save`.
- **SVG image** from the `SVG_SOURCE` string constant, displayed at full
  window width minus a 10 px gap on each side (rasterized at 2× for
  crispness over a region around the view), with a **dynamic viewBox**:
  - drag = pan (GPU-side UV crop over the textured region — no per-frame
    re-rasterization), wheel = zoom (cursor-anchored, clamped 20–640 SVG
    units), double-click = reset to `0 0 160 160`
  - the image area claims `Sense::click_and_drag()` *after* the window-drag
    claim, so it wins there; the rest of the window is still draggable

## Build & run

```sh
cd gui-example
env -u RUSTUP_TOOLCHAIN cargo run               # RUSTUP_TOOLCHAIN is broken on this machine — always unset it
env -u RUSTUP_TOOLCHAIN cargo build --release   # size-optimized profile (~9 MB vs ~220 MB debug)
```

## Implementation notes

- **Transparency / rounded corners:** `with_decorations(false)` +
  `with_transparent(true)`, `eframe::App::clear_color` → `[0,0,0,0]`; the
  dark rounded background is painted client-side with
  `rect_filled(..., Rounding::same(24.0), ...)`.
- **Close button:** rect pinned to the panel's full `max_rect`
  (`[max.x−38, min.y+10]`–`[max.x−10, min.y+38]`, i.e. 28×28 with a 10 px
  top/right inset); hover/click via `ui.interact` on that rect. Deliberately
  *not* a `with_layout` child: a child ui starts at the parent's *current*
  layout cursor (egui 0.29 `new_child` defaults the child's `max_rect` to
  the parent's remaining space), so the Save button added before it would
  have pushed the close button down. Pinning it to the panel rect keeps it
  in the corner no matter what is added above, and `ui.interact` takes no
  layout space, so the SVG below is unaffected.
- **Save button:** top-left, allocated in a `with_layout(Align::LEFT)`
  child (10 px space + 10 px shift); safe because it is the first widget in
  the layout, so the child starts at the panel's top-left. `App::save_svg`
  builds the SVG string with the existing
  `svg_with_viewbox(self.view, 2 × side)` helper (same convention as the
  on-screen image: window width − 20 px, rasterized at 2×) and writes it
  with `std::fs::write`; the destination comes from
  `rfd::FileDialog::new().set_title(…).set_file_name("smiley.svg").save_file()`
  (`None` = user cancelled → nothing happens). Transient feedback lives in
  `App::save_feedback: Option<(f64, bool, String)>` (time, success, detail)
  and is compared against `InputState::time` — a plain `f64` in egui 0.29
  (the `Option<f64>` at `data/input.rs:49` is `RawInput::time`). The dialog
  blocks the UI thread while open — standard for egui apps.
- **Sizing:** `side = panel width − 20 px` (10 px gap to the window
  border). The SVG region is rasterized at `2 × side × MARGIN_FACTOR` px
  (`MARGIN_FACTOR = 3`, so 2040 px at the default window width — resvg
  renders at the SVG `width`/`height`), so the image stays crisp at any
  zoom. The raster size is constant for a given window size.
- **Dynamic viewBox (sliding-window texture):** state is `App::view: [f32; 4]`
  (x, y, w, h) plus `App::rendered: [f32; 4]` (region the texture covers),
  `svg_texture: Option<TextureHandle>`, and `tex_size: f32`.
  `svg_with_viewbox` swaps the `viewBox` attribute and the raster
  `width`/`height`; the region rendered is `view × MARGIN_FACTOR` centered
  on the view center. The texture is re-rasterized (one resvg pass, ~13 ms,
  via `egui_extras::image::load_svg_bytes_with_size` +
  `ctx.load_texture`) **only** when the view leaves the rendered region
  (≈ 340 px of pan headroom per direction at the default size), on zoom
  (size change), after an error, or on window resize — never per frame.
  Pan: `Response::dragged()` + `PointerState::delta()`
  (points per SVG unit = `rect.width() / view.w`) changes only the
  `egui::Image::uv(...)` window over the texture. Zoom: `raw_scroll_delta.y`
  (wheel up → y > 0 → zoom in), the point under the cursor stays fixed,
  size clamped to 20–640. Drawing: `egui::Image::new(&TextureHandle)` +
  `.fit_to_exact_size(side × side)` + `.uv(view sub-rect)` — egui UV and SVG
  both grow downward, so the mapping is direct (no flip).
- **egui 0.29 quirks:**
  - default font has no ✕ glyph → draw the × with two `line_segment` calls;
  - Y grows **downward** (`c + vec2(-h, -h)` is the top-left);
  - `Image::new(source)` takes the source only (size comes from
    `SizedTexture`); set the display size with `.fit_to_exact_size(…)` and
    crop with `.uv(…)`;
  - `TextureHandle` (owned) is not `Into<SizedTexture>` — pass the reference
    (`&handle`); `ctx.load_texture` takes `TextureOptions` (e.g.
    `TextureOptions::LINEAR`), not a bare `TextureFilter`;
  - `SVG_SOURCE` must stay `r##"..."##` (contains `"#4f9cff"`);
  - `Sense::drag()` does not include clicks → use `Sense::click_and_drag()`
    for pan + double-click.
