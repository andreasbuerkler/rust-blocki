use eframe::egui;

/// Size of the SVG image space: the reset viewBox is `0 0 160 160`.
const IMG_SIZE: f32 = 160.0_f32;

/// A square drawn as a `<rect>` inside the dynamically generated SVG image.
///
/// The square is **not** an egui widget and **not** drawn with the egui
/// painter: it only exists in the SVG string (see [`build_svg`]), and its
/// pixels come from that string being rasterized (resvg) into the shared
/// texture. The app merely registers an invisible interaction claim over
/// the square's screen rect (no pixels, no layout space) so it can be
/// moved with the left mouse button.
struct Square {
    /// Stable id for the interaction claim.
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

/// The texture is rasterized for a region around the currently visible view:
/// `region = view × MARGIN_FACTOR`, centered on the view. Panning then only
/// moves a UV window over that texture (no re-rasterization per frame); the
/// texture is rebuilt (one resvg pass, ~13 ms) only when the view leaves the
/// rendered region, the zoom changes, the squares change, or the window is
/// resized. M=3 keeps the re-render hitch under a 60 Hz frame while giving
/// ~one window width of pan margin per side.
const MARGIN_FACTOR: f32 = 3.0_f32;

struct App {
    /// Current visible viewBox of the SVG: (x, y, width, height) in SVG
    /// units. Right-dragging over the image pans it, the scroll wheel zooms
    /// it, and a double-click resets it to the original `0 0 160 160`.
    view: [f32; 4],
    /// Region of the SVG (x, y, w, h) that the current texture covers.
    rendered: [f32; 4],
    /// Raster pixel size of the current texture (constant while the window
    /// size is constant); 0 until the first successful render.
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
            // current image (background + all squares, current viewBox) via a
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
    /// Rendering: the texture is rasterized once for a region
    /// (`MARGIN_FACTOR` × the current view, centered on it). Panning then only
    /// moves a UV window over that texture — no per-frame re-rasterization —
    /// and the texture is rebuilt (one resvg pass) only when the view leaves
    /// the rendered region, the zoom changes, the squares change
    /// (`content_dirty`), or the window is resized.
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
        // Rasterize at 2× the display size (keeps the image crisp at any zoom),
        // over the whole rendered region — a constant raster size regardless
        // of zoom.
        let raster = side * 2.0_f32 * MARGIN_FACTOR;

        // The texture covers a region around the current view center.
        let center_x = self.view[0] + self.view[2] / 2.0_f32;
        let center_y = self.view[1] + self.view[3] / 2.0_f32;
        let region_side = self.view[2] * MARGIN_FACTOR;
        let region = [
            center_x - region_side / 2.0_f32,
            center_y - region_side / 2.0_f32,
            region_side,
            region_side,
        ];

        // Re-rasterize only when the view is no longer inside the rendered
        // region, the SVG content changed (a square was added/moved), or on
        // the first frame / after an error / if the window size changed.
        let needs_render = self.svg_texture.is_none()
            || !view_inside(self.view, self.rendered)
            || (self.tex_size - raster).abs() > 0.5_f32
            || self.content_dirty;
        if needs_render {
            // Free the old GPU texture before uploading the new one.
            self.svg_texture = None;
            let svg = build_svg(&self.squares, region, raster);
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
                    // *before* the squares and the buttons (so they win over
                    // it). Left-drag on the plain background is a no-op:
                    // squares capture left-drag, the right button pans.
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

                    // Squares: left-drag moves them (see `update_squares`).
                    self.update_squares(ui, img_rect);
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
    /// started a drag (`PointerEvent::Pressed` ignores the button), and a
    /// right-drag starting over a square would be captured by the square's
    /// claim. So the pan is driven directly from the pointer state: it starts
    /// when the secondary button is pressed over the image area and keeps
    /// going while it is held (even if the pointer leaves the image, like
    /// egui's drag capture), stopping when the button is released.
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
    /// [`build_svg`]) — nothing is drawn with egui. Here we only register
    /// invisible interaction claims over their screen rects (no pixels, no
    /// layout space) and apply the drag delta in SVG units. Registered after
    /// the canvas claim, so a square wins the drag where it sits; the buttons
    /// (registered even later) win the click where they sit.
    fn update_squares(&mut self, ui: &mut egui::Ui, img_rect: egui::Rect) {
        let scale = img_rect.width() / self.view[2]; // points per SVG unit

        for sq in self.squares.iter_mut() {
            let sq_rect = egui::Rect::from_center_size(
                img_rect.left_top()
                    + egui::vec2(
                        (sq.center.x - sq.side / 2.0_f32 - self.view[0]) * scale,
                        (sq.center.y - sq.side / 2.0_f32 - self.view[1]) * scale,
                    ),
                egui::vec2(sq.side * scale, sq.side * scale),
            );
            let response =
                ui.interact(sq_rect, egui::Id::new(sq.id), egui::Sense::click_and_drag());
            if response.dragged_by(egui::PointerButton::Primary) {
                let delta = ui.input(|i| i.pointer.delta());
                sq.center += delta / scale;
                // Keep the square fully inside the 160×160 canvas.
                let half = sq.side / 2.0_f32;
                sq.center.x = sq.center.x.clamp(half, IMG_SIZE - half);
                sq.center.y = sq.center.y.clamp(half, IMG_SIZE - half);
                // The SVG content changed → re-rasterize on the next frame.
                self.content_dirty = true;
            }
        }
    }

    /// Save the current image (background + all squares, current `viewBox`)
    /// as an SVG file.
    ///
    /// The destination is picked in a native save dialog (rfd); the file is
    /// the same dynamically generated SVG the app renders, with the `viewBox`
    /// and raster size swapped to the current view, so it shows exactly what
    /// is on screen (zoom/pan included).
    /// The outcome is reported briefly on the Save button (`save_feedback`).
    fn save_svg(&mut self, ctx: &egui::Context) {
        let now = ctx.input(|i| i.time);

        // Same side as the on-screen image (window width − 20 px), rasterized
        // at 2× — the same convention as the displayed image.
        let side = (ctx.screen_rect().width() - 20.0_f32).max(10.0_f32);
        let pixel_size = (side * 2.0_f32) as u32;
        let svg = build_svg(&self.squares, self.view, pixel_size as f32);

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

/// Build the current SVG: the gradient background plus one `<rect>` per
/// square, with a custom `viewBox` (the region to rasterize) and raster size.
///
/// The squares are plain SVG elements — the app draws nothing itself; the
/// only pixels come from this string being rasterized by resvg.
fn build_svg(squares: &[Square], view: [f32; 4], pixel_size: f32) -> String {
    let mut svg = String::with_capacity(512 + 112 * squares.len());
    svg.push_str(&format!(
        r#"<svg xmlns="http://www.w3.org/2000/svg" width="{:.0}" height="{:.0}" viewBox="{:.2} {:.2} {:.2} {:.2}">"#,
        pixel_size, pixel_size, view[0], view[1], view[2], view[3]
    ));
    // The gradient stops contain a `"#` sequence, so this literal must stay
    // a raw string (a plain `"..."` or `r#"..."#` would terminate early).
    svg.push_str(
        r##"<defs><linearGradient id="bg" x1="0" y1="0" x2="1" y2="1"><stop offset="0" stop-color="#4f9cff"/><stop offset="1" stop-color="#8f5cff"/></linearGradient></defs>"##,
    );
    // Rounded gradient background — the "empty" canvas at startup:
    svg.push_str(r#"<rect x="8" y="8" width="144" height="144" rx="24" fill="url(#bg)"/>"#);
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
    fn empty_svg_has_background_only() {
        let svg = build_svg(&[], [0.0, 0.0, 160.0, 160.0], 1280.0);
        assert!(svg.starts_with(
            "<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"1280\" height=\"1280\" viewBox=\"0.00 0.00 160.00 160.00\">"
        ));
        assert!(svg.contains(r#"<rect x="8" y="8" width="144" height="144" rx="24" fill="url(#bg)"/>"#));
        assert!(svg.contains("stop-color=\"#4f9cff\""));
        assert!(!svg.contains("ff7a59")); // no square colors yet
        assert!(svg.ends_with("</svg>"));
    }

    #[test]
    fn svg_contains_one_rect_per_square() {
        let squares = [sample_square(1), sample_square(2)];
        let svg = build_svg(&squares, [10.0, 10.0, 100.0, 100.0], 640.0);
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
