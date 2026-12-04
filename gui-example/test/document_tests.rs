//! Unit tests for the `document` module — the code under test is
//! [src/document.rs](../../src/document.rs).
//!
//! This file is not compiled on its own: it is pulled into the crate
//! as `crate::document::tests` by the `#[path]` declaration at the end
//! of `src/document.rs`, so `use super::*;` below still reaches the
//! module's private items.
//!
//! These tests pin the **pre-rolled placement side** contract:
//! `AddState::next_square_side` is the exact side the next Add click
//! will place — the placement preview shows it and
//! `Document::add_square_at` consumes it, then rolls a fresh one — and
//! that `add_square_at` places the color it is given (the **Color**
//! tool's selected color, threaded in by the caller).
//! `App::new` seeds the RNG from the system time, so the tests use
//! `Document::new` with a constant.
//!
//! And the line bookkeeping: `add_line` connects a pair (several lines
//! between the same pair are allowed, self-loops rejected) and gives
//! the new line the color it is given (the **Color** tool's currently
//! selected color), `remove_line` removes exactly one line by id,
//! `remove_lines_for_rect` drops exactly the lines attached to the
//! deleted rectangle, and `set_line_color` recolors exactly one line
//! by id — the line counterpart of `set_square_color`.

use super::*;
use crate::model::COLOR_CHOICES;

fn doc() -> Document {
    Document::new(0x9E37_79B9_7F4A_7C15_u64)
}

#[test]
fn the_initial_placement_side_is_inside_the_range() {
    // the first Add click's side is already rolled (so the preview can
    // show it before the first click) and lies in the placement range:
    let doc = doc();
    assert!(SQ_SIDE_MIN <= doc.add.next_square_side && doc.add.next_square_side <= SQ_SIDE_MAX);
}

#[test]
fn add_square_at_places_the_pre_rolled_side_and_rolls_the_next() {
    let mut doc = doc();
    // the placed square is exactly the size the preview showed and
    // carries the color it was given:
    let side1 = doc.add.next_square_side;
    doc.add_square_at(egui::pos2(50.0, 50.0), COLOR_CHOICES[6]); // Tangerine Dream
    assert_eq!(doc.squares.len(), 1);
    assert_eq!(doc.squares[0].size, egui::vec2(side1, side1));
    assert_eq!(doc.squares[0].color, COLOR_CHOICES[6]);
    // and a fresh in-range side is already rolled for the next
    // placement (and thus for the next preview):
    assert!(SQ_SIDE_MIN <= doc.add.next_square_side && doc.add.next_square_side <= SQ_SIDE_MAX);
    let side2 = doc.add.next_square_side;
    doc.add_square_at(egui::pos2(60.0, 60.0), COLOR_CHOICES[2]); // Thistle
    assert_eq!(doc.squares.len(), 2);
    assert_eq!(doc.squares[1].size, egui::vec2(side2, side2));
    assert_eq!(doc.squares[1].color, COLOR_CHOICES[2]);
    assert!(SQ_SIDE_MIN <= doc.add.next_square_side && doc.add.next_square_side <= SQ_SIDE_MAX);
}

/// A document with the three rectangles the line tests need (ids 1–3;
/// the centers only matter in that they exist — `add_line` and friends
/// work on ids alone).
fn doc_with_three_rects() -> Document {
    let mut doc = Document::new(42);
    for id in 1..=3 {
        doc.squares.push(Rectangle {
            id,
            center: egui::pos2(80.0, 80.0),
            size: egui::vec2(20.0, 20.0),
            color: egui::Color32::from_rgb(255, 122, 89),
        });
    }
    doc
}

#[test]
fn add_line_connects_a_pair_and_allows_multiple_lines_per_pair() {
    let mut doc = doc_with_three_rects();
    // a new pair connects and gets the next line id (and the color it
    // was given):
    assert!(doc.add_line(1, 2, egui::Color32::from_rgb(214, 214, 214)));
    assert_eq!(doc.lines.len(), 1);
    assert_eq!(
        doc.lines[0],
        Line {
            id: 1,
            from: 1,
            to: 2,
            color: egui::Color32::from_rgb(214, 214, 214)
        }
    );
    // a second line for the same pair (in either direction) is added,
    // not deduped — each gets its own slot on the shared edges at
    // render time…
    assert!(doc.add_line(2, 1, egui::Color32::from_rgb(214, 214, 214)));
    assert!(doc.add_line(1, 2, egui::Color32::from_rgb(214, 214, 214)));
    assert_eq!(doc.lines.len(), 3);
    assert_eq!(
        doc.lines[1],
        Line {
            id: 2,
            from: 2,
            to: 1,
            color: egui::Color32::from_rgb(214, 214, 214)
        }
    );
    assert_eq!(
        doc.lines[2],
        Line {
            id: 3,
            from: 1,
            to: 2,
            color: egui::Color32::from_rgb(214, 214, 214)
        }
    );
    // …a self-loop is a no-op…
    assert!(!doc.add_line(1, 1, egui::Color32::from_rgb(214, 214, 214)));
    assert_eq!(doc.lines.len(), 3);
    // …and another pair gets the next id:
    assert!(doc.add_line(2, 3, egui::Color32::from_rgb(214, 214, 214)));
    assert_eq!(doc.lines.len(), 4);
    assert_eq!(
        doc.lines[3],
        Line {
            id: 4,
            from: 2,
            to: 3,
            color: egui::Color32::from_rgb(214, 214, 214)
        }
    );
}

#[test]
fn remove_line_and_remove_lines_for_rect() {
    let mut doc = doc_with_three_rects();
    assert!(doc.add_line(1, 2, egui::Color32::from_rgb(214, 214, 214))); // id 1
    assert!(doc.add_line(1, 3, egui::Color32::from_rgb(214, 214, 214))); // id 2
    assert!(doc.add_line(2, 3, egui::Color32::from_rgb(214, 214, 214))); // id 3
    assert_eq!(doc.lines.len(), 3);
    // removing a line by id…
    assert!(doc.remove_line(1));
    assert_eq!(doc.lines.len(), 2);
    assert!(doc.lines.iter().all(|l| l.id != 1));
    // …removes it exactly once:
    assert!(!doc.remove_line(1));
    assert!(!doc.remove_line(99));
    // removing a rectangle drops exactly the lines attached to it:
    doc.remove_lines_for_rect(2); // drops (1, 2) and (2, 3)
    assert_eq!(
        doc.lines,
        vec![Line {
            id: 2,
            from: 1,
            to: 3,
            color: egui::Color32::from_rgb(214, 214, 214)
        }]
    );
    // a rectangle without (remaining) lines leaves the others alone:
    doc.remove_lines_for_rect(1);
    assert!(doc.lines.is_empty());
}

#[test]
fn set_square_color_recolors_the_target_only_and_reports_unknown_ids() {
    let mut doc = doc_with_three_rects();
    let before = doc.squares[0].color;
    let new = egui::Color32::from_rgb(80, 200, 220);
    assert_ne!(before, new);
    // The targeted rectangle changes color; the others do not…
    assert!(doc.set_square_color(2, new));
    assert_eq!(doc.squares[1].color, new);
    assert_eq!(doc.squares[0].color, before);
    assert_eq!(doc.squares[2].color, before);
    // …geometry and id are untouched…
    assert_eq!(doc.squares[1].id, 2);
    assert_eq!(doc.squares[1].center, egui::pos2(80.0, 80.0));
    assert_eq!(doc.squares[1].size, egui::vec2(20.0, 20.0));
    // …an unknown id is a reported no-op…
    assert!(!doc.set_square_color(99, new));
    // …and recoloring back to the original color works too (every
    // COLOR_CHOICES entry is equally paintable).
    assert!(doc.set_square_color(2, before));
    assert_eq!(doc.squares[1].color, before);
}

#[test]
fn set_line_color_recolors_the_target_only_and_reports_unknown_ids() {
    let mut doc = doc_with_three_rects();
    let base = egui::Color32::from_rgb(214, 214, 214);
    assert!(doc.add_line(1, 2, base)); // id 1
    assert!(doc.add_line(1, 3, base)); // id 2
    let new = egui::Color32::from_rgb(80, 200, 220);
    assert_ne!(base, new);
    // The targeted line changes color; the others do not…
    assert!(doc.set_line_color(1, new));
    assert_eq!(doc.lines[0].color, new);
    assert_eq!(doc.lines[1].color, base);
    // …endpoints and id are untouched…
    assert_eq!(doc.lines[0].id, 1);
    assert_eq!((doc.lines[0].from, doc.lines[0].to), (1, 2));
    // …an unknown id is a reported no-op…
    assert!(!doc.set_line_color(99, new));
    // …and recoloring back to the original color works too (every
    // COLOR_CHOICES entry is equally paintable).
    assert!(doc.set_line_color(1, base));
    assert_eq!(doc.lines[0].color, base);
}
