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
//!
//! And the group (selection) operations: `clipboard_for` copies only
//! the lines with **both** endpoints selected, `paste` re-adds a
//! clipboard with fresh ids (remapped line endpoints, translated
//! centers) and returns the new selection, `remove_group` removes the
//! selected rects + their attached lines + the selected line ids,
//! `set_selection_color` recolors the selection, and
//! `Clipboard::ghost_rects` anchors the group's bbox center on the
//! cursor.

use super::*;
use crate::model::tests::sample_rectangle;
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

/// The fixture pushes its rectangles directly into `squares` (the ids
/// are not handed out by `AddState`), so the real id invariant (the
/// next id is past every existing one, ids contiguous `1..n`) has to
/// be restored by hand for the group tests below — exactly what
/// `ImageView::apply_load` does after a load.
fn doc_with_three_rects_and_fresh_ids() -> Document {
    let mut doc = doc_with_three_rects();
    doc.add.next_id = 4;
    doc
}

#[test]
fn clipboard_copies_only_the_lines_with_both_endpoints_selected() {
    let mut doc = doc_with_three_rects();
    let base = egui::Color32::from_rgb(214, 214, 214);
    assert!(doc.add_line(1, 2, base)); // id 1 — both endpoints selected → copied
    assert!(doc.add_line(1, 3, base)); // id 2 — endpoint 3 unselected → not copied
    assert!(doc.add_line(2, 3, base)); // id 3 — endpoint 3 unselected → not copied
    // The selection order does not matter — the clipboard keeps the
    // document order:
    let sel = Selection {
        rects: vec![2, 1],
        lines: vec![1],
    };
    let clip = doc.clipboard_for(&sel);
    assert_eq!(
        clip.rects.iter().map(|s| s.id).collect::<Vec<_>>(),
        vec![1, 2]
    );
    assert_eq!(clip.lines.iter().map(|l| l.id).collect::<Vec<_>>(), vec![1]);
    // The clipboard holds **deep copies**: a later document change
    // does not reach into it…
    let original = doc.squares[0].color;
    let new = egui::Color32::from_rgb(80, 200, 220);
    assert!(doc.set_square_color(1, new));
    assert_ne!(clip.rects[0].color, doc.squares[0].color);
    assert_eq!(clip.rects[0].color, original);
    // …and a line whose endpoints are not both selected never joins
    // the group, even when its own id is selected:
    let sel = Selection {
        rects: vec![1],
        lines: vec![2], // line (1,3): endpoint 3 unselected → not copied
    };
    let clip = doc.clipboard_for(&sel);
    assert_eq!(clip.rects.iter().map(|s| s.id).collect::<Vec<_>>(), vec![1]);
    assert!(clip.lines.is_empty());
}

#[test]
fn paste_re_adds_the_group_with_fresh_ids_remapped_lines_and_a_new_selection() {
    let mut doc = doc_with_three_rects_and_fresh_ids();
    let base = egui::Color32::from_rgb(214, 214, 214);
    assert!(doc.add_line(1, 2, base)); // id 1
    assert!(doc.add_line(2, 3, base)); // id 2
    let clip = doc.clipboard_for(&Selection {
        rects: vec![1, 2],
        lines: vec![1],
    });
    // The paste translates by the offset, hands out fresh contiguous
    // ids from the Add state (advancing it), remaps the line endpoints
    // to the pasted rects — and returns the pasted group as the new
    // selection:
    let new_sel = doc.paste(&clip, egui::vec2(10.0, 20.0));
    assert_eq!(new_sel.rects, vec![4, 5]);
    assert_eq!(new_sel.lines, vec![3]);
    assert_eq!(doc.add.next_id, 6);
    assert_eq!(doc.add.next_line_id, 4);
    // The pasted rects are translated clones (size and color kept):
    let p4 = doc.squares.iter().find(|s| s.id == 4).unwrap();
    assert_eq!(p4.center, egui::pos2(90.0, 100.0)); // (80,80) + (10,20)
    assert_eq!(p4.size, egui::vec2(20.0, 20.0));
    assert_eq!(p4.color, doc.squares[0].color);
    // The pasted line points at the pasted rects (the clipboard's own
    // (1,2) remapped to (4,5)):
    let l3 = doc.lines.iter().find(|l| l.id == 3).unwrap();
    assert_eq!((l3.from, l3.to), (4, 5));
    assert_eq!(l3.color, base);
    // The original group is untouched, the document grew by the group:
    assert_eq!(doc.squares.len(), 5);
    assert_eq!(doc.lines.len(), 3);
    assert_eq!(doc.squares[0].center, egui::pos2(80.0, 80.0));
}

#[test]
fn paste_skips_clipboard_lines_with_dangling_endpoints() {
    // A hand-built clipboard (not from `clipboard_for`) whose line
    // references a rect that is not in the paste set: the line must
    // not appear — the paste enforces the self-containment invariant
    // even for a foreign clipboard.
    let mut doc = doc();
    let clip = Clipboard {
        rects: vec![sample_rectangle(7)],
        lines: vec![Line {
            id: 99,
            from: 7,
            to: 8, // 8 is not among the pasted rects
            color: egui::Color32::from_rgb(214, 214, 214),
        }],
    };
    let new_sel = doc.paste(&clip, egui::Vec2::ZERO);
    assert_eq!(doc.squares.len(), 1);
    assert!(doc.lines.is_empty());
    assert_eq!(new_sel.rects, vec![1]);
    assert!(new_sel.lines.is_empty());
}

#[test]
fn remove_group_removes_the_rects_their_attached_lines_and_the_given_line_ids() {
    let mut doc = doc_with_three_rects();
    let base = egui::Color32::from_rgb(214, 214, 214);
    assert!(doc.add_line(1, 2, base)); // id 1 — attached to the selected rect 1
    assert!(doc.add_line(2, 3, base)); // id 2 — its **id** is selected (neither endpoint is)
    assert!(doc.add_line(3, 2, base)); // id 3 — nothing selected → kept
    // The selection: rect 1 + line 2 (+ unknown ids 98/99, ignored):
    let sel = Selection {
        rects: vec![1, 99],
        lines: vec![2, 98],
    };
    doc.remove_group(&sel);
    // Rect 1 is gone, the others stay…
    assert_eq!(
        doc.squares.iter().map(|s| s.id).collect::<Vec<_>>(),
        vec![2, 3]
    );
    // …line 1 went with its attached rect, line 2 with its selected
    // id, line 3 (untouched by both paths) stays:
    assert_eq!(doc.lines.iter().map(|l| l.id).collect::<Vec<_>>(), vec![3]);
}

#[test]
fn set_selection_color_recolors_the_selection_only() {
    let mut doc = doc_with_three_rects();
    let base = egui::Color32::from_rgb(214, 214, 214);
    assert!(doc.add_line(1, 2, base)); // id 1
    assert!(doc.add_line(2, 3, base)); // id 2
    let untouched = doc.squares[1].color; // the fixture's rect color
    let new = egui::Color32::from_rgb(80, 200, 220);
    let sel = Selection {
        rects: vec![1, 3],
        lines: vec![2],
    };
    // 2 rects + 1 line changed…
    assert_eq!(doc.set_selection_color(&sel, new), 3);
    assert_eq!(doc.squares[0].color, new); // rect 1
    assert_eq!(doc.squares[2].color, new); // rect 3
    assert_eq!(doc.lines[1].color, new); // line 2
    // …the unselected rect 2 and line 1 keep their colors, and the
    // geometry/ids are untouched:
    assert_eq!(doc.squares[1].color, untouched);
    assert_eq!(doc.lines[0].color, base);
    assert_eq!(doc.squares[1].id, 2);
    assert_eq!(doc.squares[1].center, egui::pos2(80.0, 80.0));
    // …an empty selection (or unknown ids only) changes nothing:
    assert_eq!(doc.set_selection_color(&Selection::default(), new), 0);
    assert_eq!(doc.squares[1].color, untouched);
}

#[test]
fn ghost_rects_anchor_the_group_bbox_center_on_the_cursor() {
    // A two-rect group with different sizes: the bbox is not symmetric
    // around either center…
    let clip = Clipboard {
        rects: vec![
            Rectangle {
                id: 1,
                center: egui::pos2(0.0, 0.0),
                size: egui::vec2(20.0, 20.0),
                color: egui::Color32::from_rgb(255, 122, 89),
            }, // (−10,−10)–(10,10)
            Rectangle {
                id: 2,
                center: egui::pos2(40.0, 0.0),
                size: egui::vec2(10.0, 30.0),
                color: egui::Color32::from_rgb(94, 225, 145),
            }, // (35,−15)–(45,15)
        ],
        lines: vec![],
    };
    // bbox: x −10..45, y −15..15 → center (17.5, 0): the ghosts land
    // translated by (100, 50) − (17.5, 0) = (82.5, 50)…
    let ghosts = clip.ghost_rects(egui::pos2(100.0, 50.0));
    assert_eq!(ghosts.len(), 2);
    assert_eq!(ghosts[0].center, egui::pos2(82.5, 50.0));
    assert_eq!(ghosts[1].center, egui::pos2(122.5, 50.0));
    // …sizes and colors are kept, the ids are the provisional 0s (a
    // ghost is not a document square):
    assert_eq!(ghosts[0].size, egui::vec2(20.0, 20.0));
    assert_eq!(ghosts[1].size, egui::vec2(10.0, 30.0));
    assert_eq!(ghosts[1].color, egui::Color32::from_rgb(94, 225, 145));
    assert!(ghosts.iter().all(|g| g.id == 0));
    // …the ghosts' own bbox center lands exactly on the cursor:
    let mut min = egui::pos2(f32::MAX, f32::MAX);
    let mut max = egui::pos2(f32::MIN, f32::MIN);
    for g in &ghosts {
        let half = g.size / 2.0_f32;
        let lo = g.center - half;
        let hi = g.center + half;
        min.x = min.x.min(lo.x);
        min.y = min.y.min(lo.y);
        max.x = max.x.max(hi.x);
        max.y = max.y.max(hi.y);
    }
    let center = egui::pos2((min.x + max.x) / 2.0_f32, (min.y + max.y) / 2.0_f32);
    assert!((center.x - 100.0).abs() < 1e-3_f32 && (center.y - 50.0).abs() < 1e-3_f32);
    // The clipboard itself is untouched (the ghosts are clones)…
    assert_eq!(clip.rects[0].center, egui::pos2(0.0, 0.0));
    // …and an empty clipboard has no ghosts:
    let empty = Clipboard {
        rects: vec![],
        lines: vec![],
    };
    assert!(empty.ghost_rects(egui::pos2(0.0, 0.0)).is_empty());
}

/// The paste anchor math (`Clipboard::bbox_center` — the single anchor
/// the ghost and the commit share): the center of the group's bounding
/// box (the extremes of the copied rects' `center ± size/2` corners, not
/// the mean of the centers), or `None` for a clipboard without rects.
/// The commit's offset is `cursor − bbox_center`, so pasting with it
/// lands the group's bbox center exactly where the ghost showed it.
#[test]
fn the_clipboard_bbox_center_is_the_shared_paste_anchor() {
    // The same asymmetric two-rect group as the ghost test above:
    let clip = Clipboard {
        rects: vec![
            Rectangle {
                id: 1,
                center: egui::pos2(0.0, 0.0),
                size: egui::vec2(20.0, 20.0),
                color: egui::Color32::from_rgb(255, 122, 89),
            }, // (−10,−10)–(10,10)
            Rectangle {
                id: 2,
                center: egui::pos2(40.0, 0.0),
                size: egui::vec2(10.0, 30.0),
                color: egui::Color32::from_rgb(94, 225, 145),
            }, // (35,−15)–(45,15)
        ],
        lines: vec![],
    };
    // bbox: x −10..45, y −15..15 → center (17.5, 0) — the mean of the
    // two centers would be (20, 0): the bbox anchor is the correct one:
    assert_eq!(clip.bbox_center(), Some(egui::pos2(17.5, 0.0)));
    // A single-rect clipboard anchors on the rect's center; a
    // lines-only (rect-less) clipboard has no anchor:
    let single = Clipboard {
        rects: vec![clip.rects[0].clone()],
        lines: vec![],
    };
    assert_eq!(single.bbox_center(), Some(egui::pos2(0.0, 0.0)));
    let lines_only = Clipboard {
        rects: vec![],
        lines: vec![],
    };
    assert_eq!(lines_only.bbox_center(), None);
}
