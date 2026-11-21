use eframe::egui;

/// Size of the SVG image space: the reset viewBox is `0 0 160 160`.
const IMG_SIZE: f32 = 160.0_f32;

/// A square drawn as a `<rect>` inside the dynamically generated SVG image.
///
/// The square is **not** an egui widget and **not** drawn with the egui
/// painter: it only exists in the SVG string (see [`build_svg`]), and its
/// pixels come from that string being rasterized (resvg) into the shared
/// texture. The app only hit-tests the square's screen rect (plain rect
/// containment — no egui interaction claim, no pixels, no layout space) so
/// it can be moved with the left mouse button.
struct Square {
    /// Stable id (identifies the square while it is being dragged).
    id: u32,
    /// Center in SVG units (image space `0..160`).
    center: egui::Pos2,
    /// Side length in SVG units.
    side: f32,
    color: egui::Color32,
}

impl Square {
    /// The square's rect in SVG units.
    fn rect(&self) -> egui::Rect {
        egui::Rect::from_center_size(self.center, egui::vec2(self.side, self.side))
    }
}

// Texture raster strategy. Raster pass cost (resvg, measured 2026-11-21
// on this machine, 0–25 squares): dev profile 340² ≈ 21 ms, 680² ≈ 46 ms;
// release profile 340² ≈ 0.4 ms, 680² ≈ 1.5 ms. Run the app with
// `cargo run --release` — the unoptimized dev-profile resvg caps drags at
// ~20 fps, while release stays at 60+ fps even with a re-raster per frame.
//
// The texture always covers exactly the current view (no pan margin) and
// is rasterized at 2× the image side (680 px at the default window — a
// 2× supersample, one ~1.5 ms pass in release) in every state: at rest,
// while a square is being dragged, and while the image is panned.
// Rasterizing at a different scale during motion made the thin grid lines
// render ~2× fainter (0.35 units = 1.49 texture px at 2× vs 0.74 px at
// 1×), so the image visibly changed while dragging — a constant 2× keeps
// it identical in all states. The old 3×-margin 2040 px texture cost
// 200 ms per re-raster in the dev profile: the square drag ran at ~5 fps
// and kept dropping.

struct App {
    /// Current visible viewBox of the SVG: (x, y, width, height) in SVG
    /// units. Right-dragging over the image pans it, the scroll wheel zooms
    /// it, and a double-click resets it to the original `0 0 160 160`.
    view: [f32; 4],
    /// Region of the SVG (x, y, w, h) that the current texture covers —
    /// always exactly the view at the moment of the last rasterization.
    rendered: [f32; 4],
    /// Raster pixel size of the current texture: always 2× the image side
    /// (same appearance at rest and while dragging/panning); 0 until the
    /// first successful render.
    tex_size: f32,
    /// Rasterized SVG (a window into the artwork around `rendered`). Owned so
    /// the GPU texture outlives the frame; rebuilt when the view leaves
    /// `rendered`, the zoom changes, a square is added/moved
    /// (`content_dirty`), or the window size changes.
    svg_texture: Option<egui::TextureHandle>,
    /// Last SVG render error (if any).
    svg_error: Option<String>,
    /// `true` after a square was added or moved: the SVG content changed, so
    /// the texture must be re-rasterized on the next frame.
    content_dirty: bool,
    /// Squares drawn inside the SVG (SVG units, image space `0..160`).
    /// Empty at startup — the image starts with just the background.
    squares: Vec<Square>,
    /// Id for the next square to add.
    next_id: u32,
    /// xorshift64* RNG state (no extra dependency): random position, size,
    /// and color when a square is added.
    rng: u64,
    /// Right-drag panning of the whole image in progress. Kept while the
    /// button is held (even if the pointer leaves the image), like egui's
    /// drag capture; cleared when the button is released.
    panning: bool,
    /// Left-drag movement of a square in progress: the id of the grabbed
    /// square. Driven from raw primary-pointer state (like `panning` for
    /// the right button); held while the button is held, cleared on release.
    dragged_sq: Option<u32>,
    /// Last save attempt: (time, success, detail message). Shown on the Save
    /// button for a couple of seconds, then the label reverts to "Save".
    save_feedback: Option<(f64, bool, String)>,
}

impl App {
    fn new(_cc: &eframe::CreationContext<'_>) -> Self {
        // Seed the RNG so "Add" differs between runs; keep it non-zero
        // (xorshift needs state != 0).
        let seed = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_secs() ^ (d.subsec_nanos() as u64))
            .unwrap_or(0x9E37_79B9_7F4A_7C15_u64)
            | 1_u64;
        Self {
            view: [0.0, 0.0, IMG_SIZE, IMG_SIZE],
            rendered: [0.0, 0.0, 0.0, 0.0],
            tex_size: 0.0,
            svg_texture: None,
            svg_error: None,
            content_dirty: false,
            squares: Vec::new(),
            next_id: 1,
            rng: seed,
            panning: false,
            dragged_sq: None,
            save_feedback: None,
        }
    }

    /// xorshift64*: next uniform float in `0.0 .. 1.0`.
    fn next_float(&mut self) -> f32 {
        let mut x = self.rng;
        x ^= x >> 12;
        x ^= x << 25;
        x ^= x >> 27;
        self.rng = x;
        let n = (x.wrapping_mul(0x2545_F491_4F6C_DD1D) >> 40) as u32;
        (n as f32) / (u32::MAX as f32)
    }

    /// Add a square with random position, size, and color, kept fully inside
    /// the 160×160 artwork. Marks the SVG content dirty so the texture is
    /// re-rasterized on the next frame (the square appears as a new `<rect>`
    /// inside the image — no egui widget is involved).
    fn add_square(&mut self) {
        // Fixed palette (egui 0.29's `Color32` has no HSV constructor):
        let palette: [egui::Color32; 6] = [
            egui::Color32::from_rgb(255, 214, 90),
            egui::Color32::from_rgb(94, 225, 145),
            egui::Color32::from_rgb(255, 122, 89),
            egui::Color32::from_rgb(125, 185, 255),
            egui::Color32::from_rgb(244, 114, 182),
            egui::Color32::from_rgb(235, 235, 245),
        ];
        let side = 16.0_f32 + 26.0_f32 * self.next_float(); // 16..42 SVG units
        let half = side / 2.0_f32;
        let min = half + 4.0; // stay a bit inside the canvas edge
        let max = IMG_SIZE - half - 4.0;
        let range = (max - min).max(0.0);
        let cx = min + range * self.next_float();
        let cy = min + range * self.next_float();
        self.squares.push(Square {
            id: self.next_id,
            center: egui::pos2(cx, cy),
            side,
            color: palette[(self.next_id as usize) % palette.len()],
        });
        self.next_id += 1;
        self.content_dirty = true;
    }
}

impl eframe::App for App {
    /// eframe's default clear color is nearly OPAQUE (rgba 12,12,12,180) — that is
    /// why the corners of the rounded window looked black. Clearing with alpha 0
    /// makes everything egui does not paint (the corners outside the rounded
    /// rectangle) truly see-through to the desktop.
    fn clear_color(&self, _visuals: &egui::Visuals) -> [f32; 4] {
        [0.0, 0.0, 0.0, 0.0]
    }

    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        // The Save label depends on `save_feedback` + the current time;
        // compute it before the panel closure (which borrows `self` mutably
        // for `show_svg` / `add_square`).
        let (save_label, save_hover) = {
            let now = ctx.input(|i| i.time);
            match &self.save_feedback {
                Some((t, ok, detail)) if now - *t < 2.5_f64 => (
                    if *ok { "Saved" } else { "Failed" }.to_owned(),
                    detail.clone(),
                ),
                _ => (
                    "Save".to_owned(),
                    "Save the current image as an SVG file".to_owned(),
                ),
            }
        };

        egui::CentralPanel::default()
            .frame(egui::Frame::none()) // transparent: we paint the background ourselves
            .show(ctx, |ui| {
            // Rounded window background: the OS window is transparent, so only
            // this rounded rect is visible and the four corners stay see-through.
            ui.painter().rect_filled(
                ui.max_rect().shrink2(egui::vec2(1.0, 1.0)),
                egui::Rounding::same(24.0),
                egui::Color32::from_gray(30),
            );

            let panel = ui.max_rect();

            // Whole window is draggable: claim a drag interaction over the full
            // area *first*. egui resolves click and drag separately, and in
            // each case the most recently registered widget containing the
            // pointer wins, so the widgets registered below (the image, the
            // squares, the buttons) take priority over their own rects: only a
            // left-drag starting in the remaining empty space moves the window
            // (native `start_dragging` API; works on X11 and KDE Wayland).
            let window_drag = ui.interact(
                panel,
                egui::Id::new("window_drag"),
                egui::Sense::drag(),
            );
            if window_drag.drag_started() {
                ctx.send_viewport_cmd(egui::ViewportCommand::StartDrag);
            }

            // The SVG image with its movable squares (positioned below the
            // top button row, so it does not overlap the buttons).
            self.show_svg(ui);

            // "Add" button (top row, between Save and Close, same style as
            // them): adds a square to the SVG image with a random position,
            // size, and color. Save spans x 10–74, Close x 322–350, so a
            // 64 px button centered in the gap between them is 166–230.
            let add_rect = egui::Rect::from_min_max(egui::pos2(166.0, 10.0), egui::pos2(230.0, 38.0));
            let add = round_button(ui, "add_button", add_rect, |p, c, fg| {
                p.text(
                    c,
                    egui::Align2::CENTER_CENTER,
                    "Add",
                    egui::FontId::proportional(14.0_f32),
                    fg,
                );
            });
            if add.clicked() {
                self.add_square();
            }
            add.on_hover_text("Add a square to the image");

            // "Save" button (top left, mirrors the close button): saves the
            // current image (all squares, no grid, current viewBox) via a
            // native save dialog (rfd).
            let save_rect = egui::Rect::from_min_max(egui::pos2(10.0, 10.0), egui::pos2(74.0, 38.0));
            let save = round_button(ui, "save_button", save_rect, |p, c, fg| {
                p.text(
                    c,
                    egui::Align2::CENTER_CENTER,
                    &save_label,
                    egui::FontId::proportional(14.0_f32),
                    fg,
                );
            });
            if save.clicked() {
                self.save_svg(ctx);
            }
            save.on_hover_text(save_hover);

            // Round × button in the top-right corner (important for a borderless
            // window!). The × is drawn as two centered line segments instead of
            // a text glyph, so it is *geometrically* centered regardless of
            // font metrics. The rect is pinned to the panel's full `max_rect`
            // (a `with_layout` child ui starts at the parent's *current* layout
            // cursor and would be pushed down by earlier widgets).
            let close_rect = egui::Rect::from_min_max(
                egui::pos2(panel.max.x - 38.0, panel.min.y + 10.0),
                egui::pos2(panel.max.x - 10.0, panel.min.y + 38.0),
            );
            let close = round_button(ui, "close_button", close_rect, |p, c, fg| {
                let half = 6.0; // half the × size
                let stroke = egui::Stroke::new(2.0_f32, fg);
                // Two diagonals of the × (egui Y grows downward):
                p.line_segment(
                    [c + egui::vec2(-half, -half), c + egui::vec2(half, half)],
                    stroke,
                );
                p.line_segment(
                    [c + egui::vec2(half, -half), c + egui::vec2(-half, half)],
                    stroke,
                );
            });
            if close.clicked() {
                ctx.send_viewport_cmd(egui::ViewportCommand::Close);
            }
            close.on_hover_text("Close");
        });
    }
}

/// Draw a round button (the style shared by Add / Save / Close) and return
/// its response.
///
/// The buttons are `ui.interact` claims over fixed rects — not layout
/// widgets — so nothing shifts when they are used. The sense is
/// click*and*drag (not click-only), so a drag starting on a button is
/// captured by the button itself and does not fall through to the
/// window-drag claim (a click-only widget on top of a drag-only widget would
/// report *both*: click to the button and drag to the window, which would
/// start a native window drag while trying to click the button).
fn round_button(
    ui: &mut egui::Ui,
    id: &str,
    rect: egui::Rect,
    draw: impl FnOnce(&egui::Painter, egui::Pos2, egui::Color32),
) -> egui::Response {
    let response = ui.interact(rect, egui::Id::new(id), egui::Sense::click_and_drag());
    let hovered = response.hovered();
    // Same palette as before: gray, light blue on hover.
    let bg = if hovered {
        egui::Color32::from_rgb(100, 160, 255)
    } else {
        egui::Color32::from_gray(70)
    };
    let fg = if hovered {
        egui::Color32::WHITE
    } else {
        egui::Color32::from_gray(230)
    };
    ui.painter().rect_filled(rect, egui::Rounding::same(99.0), bg); // fully round
    draw(ui.painter(), rect.center(), fg);
    response
}

impl App {
    /// Show the dynamically generated SVG image, below the top button row
    /// (Save / Add / Close):
    ///
    /// - **left-drag** on a square moves that square (a square is a `<rect>`
    ///   inside the SVG — nothing is drawn with the egui painter)
    /// - **right-drag** over the image pans the whole image (the viewBox)
    /// - **scroll wheel** over the image zooms (cursor-anchored, width and
    ///   height clamped to 20..=640 SVG units)
    /// - **double-click** resets the view to the original `0 0 160 160`
    ///
    /// Rendering: the texture always covers exactly the current view and
    /// is rasterized at 2× the image side (a 2× supersample, one ~1.5 ms
    /// resvg pass in release; ~46 ms in the unoptimized dev profile — run
    /// `cargo run --release` for smooth drags) in every state — at rest
    /// and while a square is being
    /// dragged or the image is panned — so the image looks exactly the
    /// same while dragging as at rest. The texture is rebuilt when the
    /// view changes (pan/zoom/reset), a square is added or moved
    /// (`content_dirty`), or the window size changes.
    fn show_svg(&mut self, ui: &mut egui::Ui) {
        // The top button row (Save / Add / Close) spans y 10–38, so the
        // image starts 10 px below it (y 48) and never overlaps the buttons.
        // At the fixed 360×396 window the 340 px image then ends at y 388,
        // 8 px above the bottom border, with all four corners inside the
        // window's rounded corners.
        ui.add_space(48.0_f32);
        // The SVG should reach the window border with a 10 px gap on each
        // side, so its on-screen side is the panel width minus 20 px.
        let side = (ui.max_rect().width() - 20.0_f32).max(10.0_f32);
        // The texture covers exactly the current view and is always
        // rasterized at 2× the image side (a 2× supersample, one ~1.5 ms
        // pass in release) — the same in every state, so the image looks
        // identical
        // while dragging or panning as at rest (a 1× raster during motion
        // made the thin grid lines render ~2× fainter and shimmer).
        let raster = side * 2.0_f32;
        let region = self.view;

        // Re-rasterize only when the view changed (pan/zoom/reset) since the
        // last raster, the SVG content changed (a square was added/moved),
        // the raster size changed (window resized), or on the first frame
        // / after an error.
        let needs_render = self.svg_texture.is_none()
            || !view_inside(self.view, self.rendered)
            || (self.tex_size - raster).abs() > 0.5_f32
            || self.content_dirty;
        if needs_render {
            // Free the old GPU texture before uploading the new one.
            self.svg_texture = None;
            let svg = build_svg(&self.squares, region, raster, true); // grid on-screen
            let size_hint = egui::SizeHint::Size(raster as u32, raster as u32);
            match egui_extras::image::load_svg_bytes_with_size(svg.as_bytes(), Some(size_hint)) {
                Ok(image) => {
                    let handle = ui
                        .ctx()
                        .load_texture("squares", image, egui::TextureOptions::LINEAR);
                    self.rendered = region;
                    self.tex_size = raster;
                    self.svg_texture = Some(handle);
                    self.content_dirty = false;
                    self.svg_error = None;
                }
                Err(err) => {
                    self.svg_error = Some(err);
                }
            }
        }

        ui.with_layout(egui::Layout::top_down(egui::Align::Center), |ui| {
            match self.svg_texture.as_ref() {
                Some(texture) => {
                    // The visible view is a sub-rect of the rendered region.
                    // egui UV (0,0) = top-left, (1,1) = bottom-right, and both
                    // egui and SVG grow downward, so the mapping is direct.
                    let u0 = (self.view[0] - self.rendered[0]) / self.rendered[2];
                    let v0 = (self.view[1] - self.rendered[1]) / self.rendered[3];
                    let u1 = (self.view[0] + self.view[2] - self.rendered[0]) / self.rendered[2];
                    let v1 = (self.view[1] + self.view[3] - self.rendered[1]) / self.rendered[3];
                    let uv_rect = egui::Rect::from_min_max(egui::pos2(u0, v0), egui::pos2(u1, v1));

                    // Show the texture at the full window width minus 10 px on
                    // each side (square, since the view stays square), cropped
                    // to the current view.
                    let img_response = ui.add(
                        egui::Image::new(texture)
                            .fit_to_exact_size(egui::vec2(side, side))
                            .uv(uv_rect),
                    );
                    let img_rect = img_response.rect;

                    // Claim the image area with a click-and-drag interaction
                    // *after* the window-drag claim (so it wins there) and
                    // *before* the buttons (so they win over it). This blocks
                    // window-drag over the image and provides hover, zoom,
                    // and double-click; moving squares (left-drag) and panning
                    // (right-drag) are driven from raw pointer state below.
                    let canvas = ui.interact(
                        img_rect,
                        egui::Id::new("svg_image_area"),
                        egui::Sense::click_and_drag(),
                    );

                    // Pan the whole image: right-drag (see `update_pan`).
                    self.update_pan(ui, img_rect);

                    // Zoom: scrolling over the image scales the view about the
                    // cursor (triggers one re-raster, since the zoom changed).
                    if canvas.hovered() {
                        let scroll = ui.input(|i| i.raw_scroll_delta);
                        if scroll.y != 0.0_f32 {
                            // Wheel up (scroll.y > 0) zooms in (smaller view).
                            let zoom = (-0.001_f32 * scroll.y).exp();
                            let scale_x = img_rect.width() / self.view[2];
                            let scale_y = img_rect.height() / self.view[3];
                            let anchor = canvas.hover_pos().unwrap_or(img_rect.center());
                            // The SVG point under the cursor must stay under it:
                            let anchor_view = egui::pos2(
                                self.view[0] + (anchor.x - img_rect.min.x) / scale_x,
                                self.view[1] + (anchor.y - img_rect.min.y) / scale_y,
                            );
                            let new_w = (self.view[2] * zoom).clamp(20.0_f32, 640.0_f32);
                            let new_h = (self.view[3] * zoom).clamp(20.0_f32, 640.0_f32);
                            self.view[0] =
                                anchor_view.x - (anchor.x - img_rect.min.x) * (new_w / img_rect.width());
                            self.view[1] =
                                anchor_view.y - (anchor.y - img_rect.min.y) * (new_h / img_rect.height());
                            self.view[2] = new_w;
                            self.view[3] = new_h;
                        }
                    }

                    // Reset: double-click restores the original view.
                    if canvas.double_clicked() {
                        self.view = [0.0, 0.0, IMG_SIZE, IMG_SIZE];
                    }

                    // Squares: left-drag moves them (see `update_square_drag`).
                    self.update_square_drag(ui, img_rect);
                }
                None => {
                    ui.colored_label(
                        egui::Color32::RED,
                        format!("SVG error: {}", self.svg_error.clone().unwrap_or_default()),
                    );
                }
            }
        });
    }

    /// Pan the whole image with the **right** mouse button.
    ///
    /// egui's core interaction system does not distinguish which button
    /// started a drag (`PointerEvent::Pressed` ignores the button), so the
    /// canvas claim above cannot tell a right-drag from a left one. The pan
    /// is therefore driven directly from the pointer state: it starts when
    /// the secondary button is pressed over the image area and keeps going
    /// while it is held (even if the pointer leaves the image, like egui's
    /// drag capture), stopping when the button is released.
    /// Left-drag is reserved for moving the squares.
    fn update_pan(&mut self, ui: &mut egui::Ui, img_rect: egui::Rect) {
        let (pressed, released, pos, delta) = ui.input(|i| {
            let p = &i.pointer;
            (
                p.secondary_pressed(),
                p.secondary_released(),
                p.interact_pos(),
                p.delta(),
            )
        });
        if pressed && pos.is_some_and(|p| img_rect.contains(p)) {
            self.panning = true;
        }
        if released {
            self.panning = false;
        }
        if self.panning {
            // Points per SVG unit at the current zoom; move the viewBox
            // against the pointer.
            let scale = img_rect.width() / self.view[2];
            self.view[0] -= delta.x / scale;
            self.view[1] -= delta.y / scale;
        }
    }

    /// Move the squares with a **left** mouse drag.
    ///
    /// The squares themselves are `<rect>`s inside the SVG (see
    /// [`build_svg`]) — nothing is drawn with egui. The drag is driven
    /// directly from the primary pointer state, exactly like the right-drag
    /// pan in [`update_pan`] (egui's per-frame interaction claims proved
    /// unreliable here — the drag kept dropping between frames):
    ///
    /// - on left press, a plain rect-containment hit test decides which
    ///   square is grabbed (frontmost first — later squares paint over
    ///   earlier ones in the SVG);
    /// - while the button is held, the grabbed square follows the pointer
    ///   delta (even if the pointer leaves the square or the image, like
    ///   egui's drag capture);
    /// - on release the grab is dropped (after applying this frame's final
    ///   delta).
    fn update_square_drag(&mut self, ui: &mut egui::Ui, img_rect: egui::Rect) {
        let (pressed, released, pos, delta) = ui.input(|i| {
            let p = &i.pointer;
            (
                p.primary_pressed(),
                p.primary_released(),
                p.interact_pos(),
                p.delta(),
            )
        });

        // A grabbed square follows the pointer delta (points per SVG unit at
        // the current zoom).
        if let Some(id) = self.dragged_sq
            && (delta.x != 0.0_f32 || delta.y != 0.0_f32)
            && let Some(sq) = self.squares.iter_mut().find(|s| s.id == id)
        {
            let scale = img_rect.width() / self.view[2]; // points per SVG unit
            sq.center += delta / scale;
            // Keep the square fully inside the 160×160 canvas.
            let half = sq.side / 2.0_f32;
            sq.center.x = sq.center.x.clamp(half, IMG_SIZE - half);
            sq.center.y = sq.center.y.clamp(half, IMG_SIZE - half);
            // The SVG content changed → re-rasterize on the next frame.
            self.content_dirty = true;
        }

        // Release drops the grab (after the final delta above was applied).
        if released {
            self.dragged_sq = None;
            return;
        }

        // A left press grabs the frontmost square under the pointer.
        if pressed && let Some(pos) = pos {
            let scale = img_rect.width() / self.view[2]; // points per SVG unit
            for sq in self.squares.iter().rev() {
                // The square's screen-space rect: its SVG top-left mapped
                // into the image rect at the current zoom. (Build it from
                // min/max — `from_center_size` with a top-left point as the
                // "center" would shift the hit rect up-left by half the
                // square.)
                let svg_rect = sq.rect();
                let min = img_rect.left_top()
                    + egui::vec2(
                        (svg_rect.min.x - self.view[0]) * scale,
                        (svg_rect.min.y - self.view[1]) * scale,
                    );
                let sq_rect = egui::Rect::from_min_max(
                    min,
                    min
                        + egui::vec2(svg_rect.width() * scale, svg_rect.height() * scale),
                );
                if sq_rect.contains(pos) {
                    self.dragged_sq = Some(sq.id);
                    break;
                }
            }
        }
    }

    /// Save the current image (all squares on a transparent background,
    /// current `viewBox`) as an SVG file.
    ///
    /// The destination is picked in a native save dialog (rfd); the file is
    /// the same dynamically generated SVG the app renders, minus the
    /// on-screen grid (the grid is a screen aid only), with the `viewBox`
    /// and raster size swapped to the current view, so it shows exactly what
    /// is on screen (zoom/pan included).
    /// The outcome is reported briefly on the Save button (`save_feedback`).
    fn save_svg(&mut self, ctx: &egui::Context) {
        let now = ctx.input(|i| i.time);

        // Same side as the on-screen image (window width − 20 px), rasterized
        // at 2× — the same convention as the displayed image.
        let side = (ctx.screen_rect().width() - 20.0_f32).max(10.0_f32);
        let pixel_size = (side * 2.0_f32) as u32;
        let svg = build_svg(&self.squares, self.view, pixel_size as f32, false); // no grid in the file

        // Native "Save as" dialog (blocks until the user picks a path or
        // cancels; `None` = cancelled → nothing to do).
        let path = match rfd::FileDialog::new()
            .set_title("Save SVG image")
            .set_file_name("squares.svg")
            .save_file()
        {
            Some(path) => path,
            None => return,
        };

        match std::fs::write(&path, svg) {
            Ok(()) => self.save_feedback =
                Some((now, true, format!("Saved to {}", path.display()))),
            Err(err) => self.save_feedback = Some((now, false, format!("Save failed: {err}"))),
        }
    }
}

/// Grid lines (graph paper) covering `view`: one line at every multiple of
/// `step`, spanning the full visible view.
///
/// Lines are aligned to the canvas grid (multiples of `step` in SVG space),
/// so the pattern is fixed in the artwork: it stays put and stays visible
/// no matter where the view pans.
fn grid_line_d(view: [f32; 4], step: f32) -> String {
    let (x0, y0) = (view[0], view[1]);
    let x1 = x0 + view[2];
    let y1 = y0 + view[3];
    let mut d = String::new();
    for k in (x0 / step).floor() as i64..=(x1 / step).floor() as i64 {
        let x = k as f32 * step;
        d.push_str(&format!("M{:.2} {:.2}L{:.2} {:.2}", x, y0, x, y1));
    }
    for k in (y0 / step).floor() as i64..=(y1 / step).floor() as i64 {
        let y = k as f32 * step;
        d.push_str(&format!("M{:.2} {:.2}L{:.2} {:.2}", x0, y, x1, y));
    }
    d
}

/// Build the current SVG: the optional grid background plus one `<rect>`
/// per square, with a custom `viewBox` (the region to rasterize) and raster
/// size.
///
/// The grid (when `with_grid`) spans the full `view` (see [`grid_line_d`]),
/// so it stays visible while the view pans; it has no base fill, so the
/// panel shows through. The saved file is built with `with_grid = false`
/// — just the squares on a transparent background.
///
/// The squares are plain SVG elements — the app draws nothing itself; the
/// only pixels come from this string being rasterized by resvg.
fn build_svg(squares: &[Square], view: [f32; 4], pixel_size: f32, with_grid: bool) -> String {
    let mut svg = String::with_capacity(1024 + 112 * squares.len());
    svg.push_str(&format!(
        r#"<svg xmlns="http://www.w3.org/2000/svg" width="{:.0}" height="{:.0}" viewBox="{:.2} {:.2} {:.2} {:.2}">"#,
        pixel_size, pixel_size, view[0], view[1], view[2], view[3]
    ));
    if with_grid {
        // Grid background (graph paper) — the "empty" canvas at startup:
        // minor lines every 10 units, major every 50. No base fill rect:
        // the transparent background lets the panel show through.
        //
        // The color literals contain a `"#` sequence, so they must stay
        // `r##"..."##` raw strings (a plain `"..."` or `r#"..."#` would
        // terminate early at the first `"#`).
        svg.push_str(&format!(
            r##"<path d="{}" fill="none" stroke="#334155" stroke-width="0.35"/>"##,
            grid_line_d(view, 10.0_f32)
        ));
        svg.push_str(&format!(
            r##"<path d="{}" fill="none" stroke="#475569" stroke-width="0.75"/>"##,
            grid_line_d(view, 50.0_f32)
        ));
    }
    // One <rect> per square (later squares paint over earlier ones — SVG
    // document order):
    for sq in squares {
        let r = sq.rect();
        svg.push_str(&format!(
            r##"<rect x="{:.2}" y="{:.2}" width="{:.2}" height="{:.2}" rx="3" fill="#{:02x}{:02x}{:02x}"/>"##,
            r.min.x,
            r.min.y,
            r.width(),
            r.height(),
            sq.color.r(),
            sq.color.g(),
            sq.color.b()
        ));
    }
    svg.push_str("</svg>");
    svg
}

/// `true` when `view` lies entirely inside `region` (both `[x, y, w, h]`).
fn view_inside(view: [f32; 4], region: [f32; 4]) -> bool {
    view[0] >= region[0]
        && view[1] >= region[1]
        && view[0] + view[2] <= region[0] + region[2]
        && view[1] + view[3] <= region[1] + region[3]
}

fn main() -> eframe::Result<()> {
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_decorations(false) // borderless window (no title bar)
            .with_transparent(true) // transparent pixels for the rounded corners
            .with_inner_size([360.0, 396.0]),
        ..Default::default()
    };
    eframe::run_native(
        "Squares",
        options,
        Box::new(|cc| Ok(Box::new(App::new(cc)))),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_square(id: u32) -> Square {
        Square {
            id,
            center: egui::pos2(80.0, 80.0),
            side: 20.0,
            color: egui::Color32::from_rgb(255, 122, 89),
        }
    }

    #[test]
    fn empty_svg_render_has_grid_only() {
        let svg = build_svg(&[], [0.0, 0.0, 160.0, 160.0], 1280.0, true);
        assert!(svg.starts_with(
            "<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"1280\" height=\"1280\" viewBox=\"0.00 0.00 160.00 160.00\">"
        ));
        // grid lines: minor every 10 units, major every 50 units:
        assert!(svg.contains("M10.00 0.00L10.00 160.00"));
        assert!(svg.contains("M50.00 0.00L50.00 160.00"));
        assert!(!svg.contains("ff7a59")); // no square colors yet
        assert!(svg.ends_with("</svg>"));
        // the grid extends beyond the 160×160 canvas, following the view:
        let svg = build_svg(&[], [200.0, 200.0, 100.0, 100.0], 640.0, true);
        assert!(svg.contains("M210.00 200.00L210.00 300.00"));
    }

    #[test]
    fn empty_svg_save_has_no_grid() {
        let svg = build_svg(&[], [0.0, 0.0, 160.0, 160.0], 1280.0, false);
        // no grid paths, no base fill — the saved file stays transparent:
        assert!(!svg.contains("<path"));
        assert!(!svg.contains("f8fafc"));
        assert!(svg.ends_with("</svg>"));
    }

    #[test]
    fn svg_contains_one_rect_per_square() {
        let squares = [sample_square(1), sample_square(2)];
        let svg = build_svg(&squares, [10.0, 10.0, 100.0, 100.0], 640.0, false);
        // 80-20/2 = 70, side 20, color #ff7a59:
        assert!(svg.contains(r##"<rect x="70.00" y="70.00" width="20.00" height="20.00" rx="3" fill="#ff7a59"/>"##));
        // Custom viewBox + raster size:
        assert!(svg.contains("viewBox=\"10.00 10.00 100.00 100.00\""));
        assert!(svg.contains("width=\"640\" height=\"640\""));
    }

    #[test]
    fn view_inside_checks() {
        assert!(view_inside([0.0, 0.0, 160.0, 160.0], [0.0, 0.0, 160.0, 160.0]));
        assert!(view_inside([40.0, 40.0, 80.0, 80.0], [0.0, 0.0, 160.0, 160.0]));
        assert!(!view_inside([10.0, 10.0, 180.0, 180.0], [0.0, 0.0, 160.0, 160.0]));
        assert!(!view_inside([-1.0, 0.0, 100.0, 100.0], [0.0, 0.0, 160.0, 160.0]));
    }
}
