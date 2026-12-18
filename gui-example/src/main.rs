//! The Squares app — entry point only: sets up the native window options
//! and hands control to the app shell ([`app::App`]).
//!
//! The app itself lives in the domain modules:
//! [`app`] (shell + frame loop), [`window`] (window move/resize +
//! window controls), [`buttons`] (top-row buttons + active tool),
//! [`document`] (the document being edited), [`image_view`] (the SVG
//! image), [`file_io`] (file I/O), plus the shared [`icons`], [`input`],
//! [`model`], [`view`], [`svg`], [`layout`] and [`feedback`] modules.

use eframe::egui;

mod app;
mod buttons;
mod document;
mod feedback;
mod file_io;
mod icons;
mod image_view;
mod input;
mod layout;
mod model;
mod router;
mod slotplan;
mod svg;
mod topology;
mod trackplan;
mod view;
mod window;

use crate::window::{WIN_MIN_HEIGHT, WIN_MIN_WIDTH};

fn main() -> eframe::Result<()> {
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_decorations(false) // borderless window (no title bar)
            .with_transparent(true) // transparent pixels for the rounded corners
            .with_inner_size([508.0, 464.0])
            .with_min_inner_size([WIN_MIN_WIDTH, WIN_MIN_HEIGHT]), // WM-enforced lower bound during the edge-resize
        ..Default::default()
    };
    eframe::run_native(
        "Squares",
        options,
        Box::new(|cc| Ok(Box::new(app::App::new(cc)))),
    )
}
