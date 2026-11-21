use eframe::egui;

/// An SVG image stored as a plain string variable (a simple smiley face).
const SVG_SOURCE: &str = r##"
<svg xmlns="http://www.w3.org/2000/svg" width="160" height="160" viewBox="0 0 160 160">
  <defs>
    <linearGradient id="bg" x1="0" y1="0" x2="1" y2="1">
      <stop offset="0" stop-color="#4f9cff"/>
      <stop offset="1" stop-color="#8f5cff"/>
    </linearGradient>
  </defs>
  <rect x="8" y="8" width="144" height="144" rx="24" fill="url(#bg)"/>
  <circle cx="60" cy="64" r="12" fill="white"/>
  <circle cx="100" cy="64" r="12" fill="white"/>
  <path d="M52 96 Q80 124 108 96" stroke="white" stroke-width="8" fill="none" stroke-linecap="round"/>
</svg>
"##;

/// The texture is rasterized for a region around the currently visible view:
/// `region = view × MARGIN_FACTOR`, centered on the view. Panning then only
/// moves a UV window over that texture (no re-rasterization per frame); the
/// texture is rebuilt (one resvg pass, ~13 ms) only when the view leaves the
/// rendered region or the zoom changes. M=3 keeps the re-render hitch under a
/// 60 Hz frame while giving ~one window width of pan margin per side.
const MARGIN_FACTOR: f32 = 3.0_f32;

struct App {
    /// Current visible viewBox of the smiley SVG: (x, y, width, height) in
    /// SVG units. Dragging over the image pans it, the scroll wheel zooms it,
    /// and a double-click resets it to the original `0 0 160 160`.
    view: [f32; 4],
    /// Region of the SVG (x, y, w, h) that the current texture covers.
    rendered: [f32; 4],
    /// Raster pixel size of the current texture (constant while the window
    /// size is constant); 0 until the first successful render.
    tex_size: f32,
    /// Rasterized SVG (a window into the artwork around `rendered`). Owned so
    /// the GPU texture outlives the frame; rebuilt when the view leaves
    /// `rendered` or the zoom changes.
    svg_texture: Option<egui::TextureHandle>,
    /// Last SVG render error (if any).
    svg_error: Option<String>,
    /// Last save attempt: (time, success, detail message). Shown on the Save
    /// button for a couple of seconds, then the label reverts to "Save".
    save_feedback: Option<(f64, bool, String)>,
}

impl App {
    fn new(_cc: &eframe::CreationContext<'_>) -> Self {
        Self {
            view: [0.0, 0.0, 160.0, 160.0],
            rendered: [0.0, 0.0, 0.0, 0.0],
            tex_size: 0.0,
            svg_texture: None,
            svg_error: None,
            save_feedback: None,
        }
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

            // Whole window is draggable: claim a drag interaction over the full
            // area first. Widgets added later take priority over their own
            // rect, so dragging empty space moves the window (native
            // `start_dragging` API; works on X11 and KDE Wayland).
            let response = ui.interact(
                ui.max_rect(),
                egui::Id::new("window_drag"),
                egui::Sense::drag(),
            );
            if response.drag_started() {
                ctx.send_viewport_cmd(egui::ViewportCommand::StartDrag);
            }

            // "Save" button in the top-left corner (mirrors the close button):
            // saves the currently shown view (its viewBox) as an .svg file via
            // a native save dialog (rfd).
            ui.with_layout(egui::Layout::top_down(egui::Align::LEFT), |ui| {
                // Keep the button a few pixels away from the window edge:
                ui.add_space(10.0);
                let rect = ui
                    .allocate_exact_size(egui::vec2(64.0, 28.0), egui::Sense::click())
                    .0;
                // Shift 10 px to the right so the button is 10 px from the edge:
                let rect = egui::Rect::from_min_max(rect.min + egui::vec2(10.0, 0.0), rect.max);
                let response = ui.interact(rect, egui::Id::new("save_button"), egui::Sense::click());

                let rounding = egui::Rounding::same(99.0); // fully round
                let hovered = response.hovered();
                // Same palette as the close button (lighter on hover, light blue):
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
                ui.painter().rect_filled(rect, rounding, bg);

                // Label: "Save", or brief "Saved"/"Failed" feedback after an
                // attempt (hover the button for the full message, e.g. the
                // saved path).
                let now = ui.input(|i| i.time);
                let (label, hover) = match &self.save_feedback {
                    Some((t, ok, detail)) if now - *t < 2.5_f64 => (
                        if *ok { "Saved" } else { "Failed" }.to_owned(),
                        detail.clone(),
                    ),
                    _ => (
                        "Save".to_owned(),
                        "Save the current view as an SVG file".to_owned(),
                    ),
                };
                ui.painter().text(
                    rect.center(),
                    egui::Align2::CENTER_CENTER,
                    label,
                    egui::FontId::proportional(14.0_f32),
                    fg,
                );

                if response.clicked() {
                    self.save_svg(ui.ctx());
                }
                response.on_hover_text(hover);
            });

            // Round × button in the top-right corner (important for a borderless window!)
            // The × is drawn as two centered line segments instead of a text glyph,
            // so it is *geometrically* centered regardless of font metrics.
            //
            // The rect is pinned to the panel's full `max_rect` instead of being
            // allocated in a `with_layout` child: a child ui starts at the
            // parent's *current* layout cursor (egui's `new_child` defaults the
            // child's max_rect to the parent's remaining space), so any widget
            // added before it — like the Save button — would silently push the
            // close button down. Pinned to the panel rect it stays in the corner
            // no matter what is added above it. `ui.interact` takes no layout
            // space, so the SVG below is not affected either.
            let panel = ui.max_rect();
            let rect = egui::Rect::from_min_max(
                egui::pos2(panel.max.x - 38.0, panel.min.y + 10.0),
                egui::pos2(panel.max.x - 10.0, panel.min.y + 38.0),
            );
            let response = ui.interact(rect, egui::Id::new("close_button"), egui::Sense::click());

            let rounding = egui::Rounding::same(99.0); // fully round
            let hovered = response.hovered();
            // Lighter default color, light blue on hover:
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

            ui.painter().rect_filled(rect, rounding, bg);

            let c = rect.center(); // exact center of the button
            let half = 6.0; // half the × size
            let stroke = egui::Stroke::new(2.0_f32, fg);
            // Explicit corner points (egui Y grows downward):
            let top_left = c + egui::vec2(-half, -half);
            let top_right = c + egui::vec2(half, -half);
            let bottom_left = c + egui::vec2(-half, half);
            let bottom_right = c + egui::vec2(half, half);
            // Two diagonals of the ×:
            ui.painter().line_segment([top_left, bottom_right], stroke);
            ui.painter().line_segment([top_right, bottom_left], stroke);

            if response.clicked() {
                ctx.send_viewport_cmd(egui::ViewportCommand::Close);
            }
            response.on_hover_text("Close");

            // SVG image: drag over it to pan the view, scroll wheel to zoom,
            // double-click to reset (dragging the rest of the window still works)
            self.show_svg(ui);
        });
    }
}

/// Build the smiley SVG with a custom `viewBox` and raster size.
///
/// `SVG_SOURCE` holds the original artwork (viewBox `0 0 160 160`, raster
/// `160×160`); we swap the `viewBox` attribute and the `width`/`height`
/// raster size, so the same string can be re-rendered for any region and
/// resolution without duplicating the SVG.
fn svg_with_viewbox(view: [f32; 4], pixel_size: f32) -> String {
    let viewbox = format!(
        "viewBox=\"{:.2} {:.2} {:.2} {:.2}\"",
        view[0], view[1], view[2], view[3]
    );
    let raster = format!("width=\"{:.0}\" height=\"{:.0}\"", pixel_size, pixel_size);
    SVG_SOURCE
        .replace("viewBox=\"0 0 160 160\"", &viewbox)
        .replace("width=\"160\" height=\"160\"", &raster)
}

/// `true` when `view` lies entirely inside `region` (both `[x, y, w, h]`).
fn view_inside(view: [f32; 4], region: [f32; 4]) -> bool {
    view[0] >= region[0]
        && view[1] >= region[1]
        && view[0] + view[2] <= region[0] + region[2]
        && view[1] + view[3] <= region[1] + region[3]
}

impl App {
    /// Show the SVG image stored in the string variable, centered in the panel,
    /// with a **dynamic viewBox**:
    ///
    /// - **drag** over the image to pan (changes the view origin)
    /// - **scroll wheel** over the image to zoom (changes the view size,
    ///   anchored at the cursor; width clamped to 20..=640 SVG units)
    /// - **double-click** to reset to the original `0 0 160 160`
    ///
    /// Rendering: the texture is rasterized once for a region
    /// (`MARGIN_FACTOR` × the current view, centered on it). Panning then only
    /// moves a UV window over that texture — no per-frame re-rasterization —
    /// and the texture is rebuilt (one resvg pass) only when the view leaves
    /// the rendered region or the zoom changes.
    fn show_svg(&mut self, ui: &mut egui::Ui) {
        // The SVG should reach the window border with a 10 px gap on each
        // side, so its on-screen side is the panel width minus 20 px.
        let side = (ui.max_rect().width() - 20.0_f32).max(10.0_f32);
        // Rasterize at 2× the display size per SVG unit (keeps the image crisp
        // at any zoom), over the whole rendered region — a constant raster
        // size regardless of zoom.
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
        // region (or on the first frame, after an error, or if the window
        // size changed).
        let needs_render = self.svg_texture.is_none()
            || !view_inside(self.view, self.rendered)
            || (self.tex_size - raster).abs() > 0.5_f32;
        if needs_render {
            // Free the old GPU texture before uploading the new one.
            self.svg_texture = None;
            let svg = svg_with_viewbox(region, raster);
            let size_hint = egui::SizeHint::Size(raster as u32, raster as u32);
            match egui_extras::image::load_svg_bytes_with_size(svg.as_bytes(), Some(size_hint)) {
                Ok(image) => {
                    let handle = ui
                        .ctx()
                        .load_texture("smiley", image, egui::TextureOptions::LINEAR);
                    self.rendered = region;
                    self.tex_size = raster;
                    self.svg_texture = Some(handle);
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

                    // Claim the image area with a click-and-drag interaction
                    // *after* the window-drag interaction, so it wins priority
                    // in this area: dragging over the image pans the view
                    // instead of moving the window (the rest of the window
                    // still drags as before).
                    let response = ui.interact(
                        img_response.rect,
                        egui::Id::new("svg_image_area"),
                        egui::Sense::click_and_drag(),
                    );

                    // Pan: dragging moves the view; only the UV window changes,
                    // the texture is reused until the view leaves `rendered`.
                    if response.dragged() {
                        let delta = ui.input(|i| i.pointer.delta()); // points moved this frame
                        let scale = img_response.rect.width() / self.view[2]; // points per SVG unit
                        self.view[0] -= delta.x / scale;
                        self.view[1] -= delta.y / scale;
                    }

                    // Zoom: scrolling over the image scales the view about the
                    // cursor (triggers one re-raster, since the zoom changed).
                    if response.hovered() {
                        let scroll = ui.input(|i| i.raw_scroll_delta);
                        if scroll.y != 0.0_f32 {
                            // Wheel up (scroll.y > 0) zooms in (smaller view).
                            let zoom = (-0.001_f32 * scroll.y).exp();
                            let rect = img_response.rect;
                            let scale_x = rect.width() / self.view[2];
                            let scale_y = rect.height() / self.view[3];
                            let anchor = response.hover_pos().unwrap_or(rect.center());
                            // The SVG point under the cursor must stay under it:
                            let anchor_view = egui::pos2(
                                self.view[0] + (anchor.x - rect.min.x) / scale_x,
                                self.view[1] + (anchor.y - rect.min.y) / scale_y,
                            );
                            let new_w = (self.view[2] * zoom).clamp(20.0_f32, 640.0_f32);
                            let new_h = (self.view[3] * zoom).clamp(20.0_f32, 640.0_f32);
                            self.view[0] =
                                anchor_view.x - (anchor.x - rect.min.x) * (new_w / rect.width());
                            self.view[1] =
                                anchor_view.y - (anchor.y - rect.min.y) * (new_h / rect.height());
                            self.view[2] = new_w;
                            self.view[3] = new_h;
                        }
                    }

                    // Reset: double-click restores the original view.
                    if response.double_clicked() {
                        self.view = [0.0, 0.0, 160.0, 160.0];
                    }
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

    /// Save the currently shown view (its `viewBox`) as an SVG file.
    ///
    /// The destination is picked in a native save dialog (rfd); the file is
    /// `SVG_SOURCE` with the `viewBox` and raster size swapped to the current
    /// view, so it shows exactly what is on screen (zoom/pan included).
    /// The outcome is reported briefly on the Save button (`save_feedback`).
    fn save_svg(&mut self, ctx: &egui::Context) {
        let now = ctx.input(|i| i.time);

        // Same side as the on-screen image (window width − 20 px), rasterized
        // at 2× — the same convention as the displayed image.
        let side = (ctx.screen_rect().width() - 20.0_f32).max(10.0_f32);
        let pixel_size = (side * 2.0_f32) as u32;
        let svg = svg_with_viewbox(self.view, pixel_size as f32);

        // Native "Save as" dialog (blocks until the user picks a path or
        // cancels; `None` = cancelled → nothing to do).
        let path = match rfd::FileDialog::new()
            .set_title("Save SVG image")
            .set_file_name("smiley.svg")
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

fn main() -> eframe::Result<()> {
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_decorations(false) // borderless window (no title bar)
            .with_transparent(true) // transparent pixels for the rounded corners
            .with_inner_size([360.0, 396.0]),
        ..Default::default()
    };
    eframe::run_native(
        "Smiley",
        options,
        Box::new(|cc| Ok(Box::new(App::new(cc)))),
    )
}
