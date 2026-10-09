# gui-example — Documentation

A small Rust GUI demo built with [eframe](https://github.com/emilk/egui) (egui 0.29).
The whole application lives in a single file: [src/main.rs](../src/main.rs).

## Features

- **Borderless window** (360×430 px) with **client-side rounded corners** and
  true transparency — the area outside the rounded rectangle is see-through
  to the desktop.
- **Whole-window dragging:** empty space in the window acts as a drag handle
  (native `ViewportCommand::StartDrag`; works on X11 and KDE Wayland).
- **Round close button** in the top-right corner (inset ~10 px from the edge):
  - default: light gray circle with a near-white ×
  - hover: light blue with a white ×
  - click: closes the application
  - the × is drawn as two centered line segments (not a font glyph), so it is
    geometrically centered
- **Checkbox** with a label ("Enable feature")
- **Slider** (0..=100) with a status label that shows its current value
- **SVG image** defined as a plain Rust string constant (`SVG_SOURCE`) and
  rendered with `egui_extras::RetainedImage::from_svg_str`; the image area is
  non-draggable.

## Project layout

```
gui-example/
├── Cargo.toml
├── doc/
│   └── README.md      ← this file
└── src/
    └── main.rs        ← the entire app
```

## Dependencies

| Crate        | Version | Purpose                              |
|--------------|---------|--------------------------------------|
| `eframe`     | 0.29    | Window backend + egui                |
| `egui_extras`| 0.29    | SVG image support (`features = ["svg"]`) |

## Build & run

```sh
cd gui-example
cargo build
cargo run
```

> **Note (this machine):** the environment's `RUSTUP_TOOLCHAIN` variable is
> broken and breaks plain `cargo`. If the build fails with a toolchain error,
> use:
>
> ```sh
> env -u RUSTUP_TOOLCHAIN cargo build
> env -u RUSTUP_TOOLCHAIN cargo run
> ```

## Implementation notes

- **Transparency / rounded corners:** the OS window is created with
  `with_decorations(false)` and `with_transparent(true)`, and the app overrides
  `eframe::App::clear_color` to return `[0.0, 0.0, 0.0, 0.0]`. The dark
  rounded background is then painted client-side with
  `rect_filled(..., Rounding::same(24.0), ...)`.
- **Close button:** allocated with `allocate_exact_size` and shifted 10 px
  left (plus 10 px top space) to create the inset; hover/click come from
  `ui.interact` on the shifted rect.
- **egui quirks encountered:**
  - egui's default font has no ✕ glyph (renders as a tofu box) → draw the ×
    manually with two `line_segment` calls.
  - egui's Y axis grows **downward** (`c + vec2(-h, -h)` is the *top-left*).
  - `RetainedImage` does not implement `Widget` → use `image.show(ui)`.
  - `SVG_SOURCE` is a `r##"..."##` raw string; a single-`#` delimiter breaks
    the build because the SVG contains `"#4f9cff"`.
