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

struct App {
    /// State of the checkbox.
    enabled: bool,
    /// Value of the slider (0.0 ..= 100.0).
    volume: f32,
}

impl App {
    fn new(cc: &eframe::CreationContext<'_>) -> Self {
        // Install the egui_extras image loaders (PNG/JPEG/SVG/...) once.
        egui_extras::install_image_loaders(&cc.egui_ctx);

        Self {
            enabled: true,
            volume: 50.0,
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

            // Round × button in the top-right corner (important for a borderless window!)
            // The × is drawn as two centered line segments instead of a text glyph,
            // so it is *geometrically* centered regardless of font metrics.
            ui.with_layout(egui::Layout::top_down(egui::Align::RIGHT), |ui| {
                // Keep the button a few pixels away from the window corner:
                ui.add_space(10.0);
                let rect = ui
                    .allocate_exact_size(egui::vec2(38.0, 28.0), egui::Sense::click())
                    .0;
                // Shift 10 px to the left so the button itself is 28 px wide:
                let rect = egui::Rect::from_min_max(rect.min + egui::vec2(0.0, 0.0), rect.max - egui::vec2(10.0, 0.0));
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
            });

            // Checkbox with a label
            ui.checkbox(&mut self.enabled, "Enable feature");

            ui.add_space(12.0);

            // Slider with a label and live value display
            ui.label(format!("Volume: {:.1}", self.volume));
            ui.add(egui::Slider::new(&mut self.volume, 0.0..=100.0).text("volume"));

            ui.add_space(12.0);

            // Small status line that reacts to both controls
            if self.enabled {
                ui.colored_label(egui::Color32::GREEN, "Feature is ON");
            } else {
                ui.colored_label(egui::Color32::RED, "Feature is OFF");
            }

            ui.add_space(12.0);

            // SVG image (non-draggable; the rest of the window still is)
            self.show_svg(ui);
        });
    }
}

impl App {
    /// Show the SVG image stored in the string variable, centered in the panel.
    ///
    /// `RetainedImage::from_svg_str` renders the SVG string (via resvg) into a
    /// texture. `RetainedImage` is the SVG loader in egui_extras 0.29 (deprecated
    /// in favor of `egui::Image` starting with 0.30, not available here).
    fn show_svg(&self, ui: &mut egui::Ui) {
        #[allow(deprecated)]
        let svg_result = egui_extras::RetainedImage::from_svg_str("smiley", SVG_SOURCE);

        match svg_result {
            Ok(image) => {
                ui.with_layout(egui::Layout::top_down(egui::Align::Center), |ui| {
                    let img_response = {
                        #[allow(deprecated)]
                        image.show(ui)
                    };
                    // Make the image non-draggable: claim its rect with a click
                    // interaction *after* the window-drag interaction, so it wins
                    // priority in this area and dragging starts only elsewhere.
                    ui.interact(
                        img_response.rect,
                        egui::Id::new("svg_image_area"),
                        egui::Sense::click(),
                    );
                });
            }
            Err(err) => {
                ui.colored_label(egui::Color32::RED, format!("SVG error: {err}"));
            }
        }
    }
}

fn main() -> eframe::Result<()> {
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_decorations(false) // borderless window (no title bar)
            .with_transparent(true) // transparent pixels for the rounded corners
            .with_inner_size([360.0, 430.0]),
        ..Default::default()
    };
    eframe::run_native(
        "Checkbox + Label + Slider",
        options,
        Box::new(|cc| Ok(Box::new(App::new(cc)))),
    )
}
