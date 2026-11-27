//! Unit tests for the `render` module — the code under test is
//! [src/render.rs](../../src/render.rs).
//!
//! This file is not compiled on its own: it is pulled into the
//! crate as `crate::render::tests` by the `#[path]` declaration at
//! the end of `src/render.rs`, so `use super::*;` below still
//! reaches the module's private items.
//!
//! These tests pin the **pre-rolled placement side** contract:
//! `next_square_side` is the exact side the next Add click will place —
//! the placement preview shows it and `add_square_at` consumes it, then
//! rolls a fresh one (the same idiom as `next_square_color`, which the
//! preview also shows). `App::new` seeds the RNG from the system time,
//! so the tests use the private `App::from_seed` with a constant
//! (`eframe::CreationContext` has no public constructor, so the tests
//! cannot call `new`).

use super::*;

fn app() -> App {
    App::from_seed(0x9E37_79B9_7F4A_7C15_u64)
}

#[test]
fn the_initial_placement_side_is_inside_the_range() {
    // the first Add click's side is already rolled (so the preview can
    // show it before the first click) and lies in the placement range:
    let app = app();
    assert!(SQ_SIDE_MIN <= app.doc.next_square_side && app.doc.next_square_side <= SQ_SIDE_MAX);
}

#[test]
fn add_square_at_places_the_pre_rolled_side_and_rolls_the_next() {
    let mut app = app();
    // the placed square is exactly the size the preview showed:
    let side1 = app.doc.next_square_side;
    app.add_square_at(egui::pos2(50.0, 50.0));
    assert_eq!(app.doc.squares.len(), 1);
    assert_eq!(app.doc.squares[0].size, egui::vec2(side1, side1));
    // and a fresh in-range side is already rolled for the next
    // placement (and thus for the next preview):
    assert!(SQ_SIDE_MIN <= app.doc.next_square_side && app.doc.next_square_side <= SQ_SIDE_MAX);
    let side2 = app.doc.next_square_side;
    app.add_square_at(egui::pos2(60.0, 60.0));
    assert_eq!(app.doc.squares.len(), 2);
    assert_eq!(app.doc.squares[1].size, egui::vec2(side2, side2));
    assert!(SQ_SIDE_MIN <= app.doc.next_square_side && app.doc.next_square_side <= SQ_SIDE_MAX);
}
