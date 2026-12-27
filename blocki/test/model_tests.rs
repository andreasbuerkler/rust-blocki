//! Unit tests for the `model` module — the code under test is
//! [src/model.rs](../../src/model.rs).
//!
//! This file is not compiled on its own: it is pulled into the
//! crate as `crate::model::tests` by the `#[path]` declaration at
//! the end of `src/model.rs`, so `use super::*;` below still
//! reaches the module's private items.

use super::*;

pub(crate) fn sample_rectangle(id: u32) -> Rectangle {
    Rectangle {
        id,
        center: egui::pos2(80.0, 80.0),
        size: egui::vec2(20.0, 20.0),
        color: egui::Color32::from_rgb(255, 122, 89),
    }
}

#[test]
fn hit_edges_center_edge() {
    let rect = egui::Rect::from_min_max(egui::pos2(100.0, 100.0), egui::pos2(140.0, 140.0));
    let band = egui::vec2(6.0_f32, 6.0_f32);
    // outside the square → no edges at all:
    assert_eq!(hit_edges(rect, egui::pos2(99.0, 120.0), band), None);
    assert_eq!(hit_edges(rect, egui::pos2(141.0, 120.0), band), None);
    // inside, away from the edges → center (move):
    assert_eq!(
        hit_edges(rect, egui::pos2(120.0, 120.0), band),
        Some(Edges::NONE)
    );
    assert_eq!(
        hit_edges(rect, egui::pos2(115.0, 120.0), band),
        Some(Edges::NONE)
    );
    // an edge band → resize that edge:
    assert_eq!(
        hit_edges(rect, egui::pos2(101.0, 120.0), band),
        Some(Edges {
            left: true,
            ..Edges::NONE
        })
    ); // left
    assert_eq!(
        hit_edges(rect, egui::pos2(139.0, 120.0), band),
        Some(Edges {
            right: true,
            ..Edges::NONE
        })
    ); // right
    assert_eq!(
        hit_edges(rect, egui::pos2(120.0, 101.0), band),
        Some(Edges {
            top: true,
            ..Edges::NONE
        })
    ); // top
    assert_eq!(
        hit_edges(rect, egui::pos2(120.0, 139.0), band),
        Some(Edges {
            bottom: true,
            ..Edges::NONE
        })
    ); // bottom
    // the band boundary itself counts as the edge:
    assert_eq!(
        hit_edges(rect, egui::pos2(106.0, 120.0), band),
        Some(Edges {
            left: true,
            ..Edges::NONE
        })
    );
    // a corner is both of its edges:
    assert_eq!(
        hit_edges(rect, egui::pos2(101.0, 101.0), band),
        Some(Edges {
            left: true,
            top: true,
            ..Edges::NONE
        })
    );
    assert_eq!(
        hit_edges(rect, egui::pos2(139.0, 139.0), band),
        Some(Edges {
            right: true,
            bottom: true,
            ..Edges::NONE
        })
    );
    // a 40×20 rectangle: the band caps per axis (6 px left/right,
    // 5 px top/bottom) — a point within 6 px horizontally but 5+ px
    // vertically is still the left/right edge:
    let rrect = egui::Rect::from_min_max(egui::pos2(100.0, 110.0), egui::pos2(140.0, 130.0));
    let rband = egui::vec2(6.0_f32, 5.0_f32);
    assert_eq!(
        hit_edges(rrect, egui::pos2(120.0, 120.0), rband),
        Some(Edges::NONE)
    );
    assert_eq!(
        hit_edges(rrect, egui::pos2(105.5, 120.0), rband),
        Some(Edges {
            left: true,
            ..Edges::NONE
        })
    );
    assert_eq!(
        hit_edges(rrect, egui::pos2(134.5, 120.0), rband),
        Some(Edges {
            right: true,
            ..Edges::NONE
        })
    );
    assert_eq!(
        hit_edges(rrect, egui::pos2(120.0, 115.0), rband),
        Some(Edges {
            top: true,
            ..Edges::NONE
        })
    );
    assert_eq!(
        hit_edges(rrect, egui::pos2(120.0, 125.0), rband),
        Some(Edges {
            bottom: true,
            ..Edges::NONE
        })
    );
    assert_eq!(
        hit_edges(rrect, egui::pos2(105.5, 115.0), rband),
        Some(Edges {
            left: true,
            top: true,
            ..Edges::NONE
        })
    );
}

#[test]
fn frontmost_hit_picks_the_topmost_square_and_edges() {
    // view = the 160×160 canvas over the default 408×408 image
    // (2.55 px per SVG unit):
    let view = egui::Rect::from_min_size(
        egui::pos2(0.0_f32, 0.0_f32),
        egui::vec2(160.0_f32, 160.0_f32),
    );
    let img = egui::Rect::from_min_max(egui::pos2(10.0, 48.0), egui::pos2(418.0, 456.0));
    // sq1 (center 80,80, 20×20) → screen (188.5,226.5)–(239.5,277.5),
    // outline band 6 px (51·0.25 > 6):
    let sq1 = sample_rectangle(1);
    assert_eq!(
        frontmost_hit(view, &[sq1], egui::pos2(214.0, 252.0), img),
        Some(RectangleHint {
            id: 1,
            edges: Edges::NONE
        })
    );
    assert_eq!(
        frontmost_hit(view, &[sq1], egui::pos2(192.0, 252.0), img),
        Some(RectangleHint {
            id: 1,
            edges: Edges {
                left: true,
                ..Edges::NONE
            }
        })
    );
    assert_eq!(
        frontmost_hit(view, &[sq1], egui::pos2(214.0, 230.0), img),
        Some(RectangleHint {
            id: 1,
            edges: Edges {
                top: true,
                ..Edges::NONE
            }
        })
    );
    assert_eq!(
        frontmost_hit(view, &[sq1], egui::pos2(192.0, 230.0), img),
        Some(RectangleHint {
            id: 1,
            edges: Edges {
                left: true,
                top: true,
                ..Edges::NONE
            }
        })
    );
    // outside the square → no hit at all:
    assert_eq!(
        frontmost_hit(view, &[sq1], egui::pos2(250.0, 252.0), img),
        None
    );
    // a small square (center 40,40, 8×8) → screen (101.8,139.8)–
    // (122.2,160.2): the band is capped at ¼ of its on-screen size
    // (5.1 px, not 6), so (107.0,150.0) is still the center — without
    // the cap it would be the left outline band:
    let small = Rectangle {
        id: 2,
        center: egui::pos2(40.0, 40.0),
        size: egui::vec2(8.0, 8.0),
        color: egui::Color32::from_rgb(94, 225, 145),
    };
    assert_eq!(
        frontmost_hit(view, &[small], egui::pos2(107.0, 150.0), img),
        Some(RectangleHint {
            id: 2,
            edges: Edges::NONE
        })
    );
    assert_eq!(
        frontmost_hit(view, &[small], egui::pos2(104.0, 150.0), img),
        Some(RectangleHint {
            id: 2,
            edges: Edges {
                left: true,
                ..Edges::NONE
            }
        })
    );
    // two overlapping squares (sq3 painted over sq1): the frontmost
    // (last in document order) one wins wherever both cover the
    // pointer, and it is the only one hit where they do not — sq3
    // (center 90,90, 20×20) → screen (214,252)–(265,303):
    let sq3 = Rectangle {
        id: 3,
        center: egui::pos2(90.0, 90.0),
        size: egui::vec2(20.0, 20.0),
        color: egui::Color32::from_rgb(125, 185, 255),
    };
    let both = [sq1, sq3];
    // (230,260) is inside both → the frontmost sq3 is reported (its
    // own edges):
    assert_eq!(
        frontmost_hit(view, &both, egui::pos2(230.0, 260.0), img),
        Some(RectangleHint {
            id: 3,
            edges: Edges::NONE
        })
    );
    // (260,260) is only over sq3, near its right edge:
    assert_eq!(
        frontmost_hit(view, &both, egui::pos2(260.0, 260.0), img),
        Some(RectangleHint {
            id: 3,
            edges: Edges {
                right: true,
                ..Edges::NONE
            }
        })
    );
    // (200,250) is only over sq1 (sq3 does not cover it):
    assert_eq!(
        frontmost_hit(view, &both, egui::pos2(200.0, 250.0), img),
        Some(RectangleHint {
            id: 1,
            edges: Edges::NONE
        })
    );
}

#[test]
fn frontmost_hit_ignores_positions_outside_the_image_rect() {
    // A square bigger than the current view projects past the image
    // rect — its on-screen rect then also covers the button row and
    // the margins. View (0,0) 20×20 over the 40×40 image (2 px per
    // SVG unit); a 20×20 square centered at (0,0) → SVG rect
    // (−10,−10)–(10,10) → screen (−10,28)–(30,68), reaching up into
    // the button-row band (y < 48):
    let view =
        egui::Rect::from_min_size(egui::pos2(0.0_f32, 0.0_f32), egui::vec2(20.0_f32, 20.0_f32));
    let img = egui::Rect::from_min_max(egui::pos2(10.0, 48.0), egui::pos2(50.0, 88.0));
    let big = Rectangle {
        id: 1,
        center: egui::pos2(0.0, 0.0),
        size: egui::vec2(20.0, 20.0),
        color: egui::Color32::from_rgb(255, 122, 89),
    };
    // (15, 30): over the button-row band, inside the square's
    // on-screen rect, outside the image rect → no hit (without the
    // guard it would be a top-edge resize grab):
    assert_eq!(
        frontmost_hit(view, &[big], egui::pos2(15.0, 30.0), img),
        None
    );
    // (15, 50): inside the image rect and the square → hits:
    assert_eq!(
        frontmost_hit(view, &[big], egui::pos2(15.0, 50.0), img),
        Some(RectangleHint {
            id: 1,
            edges: Edges::NONE
        })
    );
}

#[test]
fn screen_to_svg_maps_the_image_into_the_view() {
    // f32 rounding: compare with a tolerance, not `assert_eq`:
    let near = |a: egui::Pos2, b: egui::Pos2| a.distance(b) < 1e-3_f32;
    // A 408×408 image over the 160×160 canvas (scale
    // 160/408): the image corners and center map to the view corners
    // and center:
    let view = egui::Rect::from_min_size(
        egui::pos2(0.0_f32, 0.0_f32),
        egui::vec2(160.0_f32, 160.0_f32),
    );
    let img = egui::Rect::from_min_max(egui::pos2(10.0, 48.0), egui::pos2(418.0, 456.0));
    assert!(near(
        screen_to_svg(view, img, egui::pos2(10.0, 48.0)),
        egui::pos2(0.0, 0.0)
    ));
    assert!(near(
        screen_to_svg(view, img, egui::pos2(418.0, 456.0)),
        egui::pos2(160.0, 160.0)
    ));
    assert!(near(
        screen_to_svg(view, img, egui::pos2(214.0, 252.0)),
        egui::pos2(80.0, 80.0)
    ));
    // A panned/zoomed view over a 200×200 image at the origin (2 px
    // per SVG unit): the screen center of the image maps into the
    // middle of the view:
    let view = egui::Rect::from_min_size(
        egui::pos2(10.0_f32, 20.0_f32),
        egui::vec2(80.0_f32, 80.0_f32),
    );
    let img = egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(200.0, 200.0));
    assert!(near(
        screen_to_svg(view, img, egui::pos2(100.0, 100.0)),
        egui::pos2(50.0, 60.0)
    ));
    // The inverse of `sq_screen_rect`: the screen center of a square
    // maps back to its SVG center:
    let view = egui::Rect::from_min_size(
        egui::pos2(5.0_f32, 8.0_f32),
        egui::vec2(100.0_f32, 50.0_f32),
    );
    let img = egui::Rect::from_min_max(egui::pos2(10.0, 10.0), egui::pos2(410.0, 210.0));
    let sq = sample_rectangle(1); // center (80,80)
    assert!(near(
        screen_to_svg(view, img, sq_screen_rect(view, &sq, img).center()),
        egui::pos2(80.0, 80.0)
    ));
}

#[test]
fn anchor_and_dir_pick() {
    let sq = sample_rectangle(1); // center (80,80), 20×20 → x 70..90, y 70..90
    // grab on the left edge → the right side stays fixed (dir −1);
    // the grab point is on the center line vertically → the bottom
    // side (min_y, dir +1):
    let (anchor, dir) = anchor_and_dir(&sq, egui::pos2(72.0, 80.0));
    assert_eq!(anchor, egui::pos2(90.0, 70.0));
    assert_eq!(dir, egui::vec2(-1.0, 1.0));
    // grab on the top edge → the bottom side stays fixed (dir −1):
    let (anchor, dir) = anchor_and_dir(&sq, egui::pos2(80.0, 72.0));
    assert_eq!(anchor, egui::pos2(70.0, 90.0));
    assert_eq!(dir, egui::vec2(1.0, -1.0));
    // grab on the bottom-left corner → the top-right side stays fixed:
    let (anchor, dir) = anchor_and_dir(&sq, egui::pos2(71.0, 89.0));
    assert_eq!(anchor, egui::pos2(90.0, 70.0));
    assert_eq!(dir, egui::vec2(-1.0, 1.0));
    // grab on the top-right corner → the bottom-left side stays fixed:
    let (anchor, dir) = anchor_and_dir(&sq, egui::pos2(89.0, 71.0));
    assert_eq!(anchor, egui::pos2(70.0, 90.0));
    assert_eq!(dir, egui::vec2(1.0, -1.0));
}

#[test]
fn resize_square_edge_and_corner() {
    let mut sq = sample_rectangle(1); // center (80,80), 20×20 → x 70..90, y 70..90
    // left edge (the right side x=90 stays fixed, dir −1), grow to x=50:
    // the width becomes 40, the height stays 20:
    resize_square(
        &mut sq,
        egui::pos2(90.0, 70.0),
        egui::vec2(-1.0, 1.0),
        Edges {
            left: true,
            ..Edges::NONE
        },
        egui::pos2(50.0, 80.0),
        egui::Rect::from_min_size(egui::pos2(0.0, 0.0), egui::vec2(160.0, 160.0)),
    );
    assert_eq!(sq.center, egui::pos2(70.0, 80.0));
    assert_eq!(sq.size, egui::vec2(40.0, 20.0));
    // shrinking is clamped to MIN_SIDE (width only — an edge drag
    // leaves the other axis untouched):
    resize_square(
        &mut sq,
        egui::pos2(90.0, 70.0),
        egui::vec2(-1.0, 1.0),
        Edges {
            left: true,
            ..Edges::NONE
        },
        egui::pos2(88.0, 80.0),
        egui::Rect::from_min_size(egui::pos2(0.0, 0.0), egui::vec2(160.0, 160.0)),
    );
    assert_eq!(sq.center, egui::pos2(88.0, 80.0));
    assert_eq!(sq.size, egui::vec2(MIN_SIDE, 20.0));
    // top edge of a fresh square (the bottom side y=90 stays fixed,
    // dir −1), grow upward to y=40: the height becomes 50, the width
    // stays 20 — an edge drag resizes one axis only:
    let mut sq = sample_rectangle(2);
    resize_square(
        &mut sq,
        egui::pos2(70.0, 90.0),
        egui::vec2(1.0, -1.0),
        Edges {
            top: true,
            ..Edges::NONE
        },
        egui::pos2(80.0, 40.0),
        egui::Rect::from_min_size(egui::pos2(0.0, 0.0), egui::vec2(160.0, 160.0)),
    );
    assert_eq!(sq.center, egui::pos2(80.0, 65.0));
    assert_eq!(sq.size, egui::vec2(20.0, 50.0));
    // a corner grab resizes both axes independently (a square becomes
    // a rectangle): anchor at the bottom-right corner (90,90),
    // dir (−1,−1), grab to (60,50):
    let mut sq = sample_rectangle(3);
    resize_square(
        &mut sq,
        egui::pos2(90.0, 90.0),
        egui::vec2(-1.0, -1.0),
        Edges {
            left: true,
            top: true,
            ..Edges::NONE
        },
        egui::pos2(60.0, 50.0),
        egui::Rect::from_min_size(egui::pos2(0.0, 0.0), egui::vec2(160.0, 160.0)),
    );
    assert_eq!(sq.center, egui::pos2(75.0, 70.0));
    assert_eq!(sq.size, egui::vec2(30.0, 40.0));
    // the view edge limits the growth (view = the 160×160 canvas
    // here; bottom edge y=110, dir +1):
    let mut sq = Rectangle {
        id: 4,
        center: egui::pos2(80.0, 100.0),
        size: egui::vec2(20.0, 20.0),
        color: egui::Color32::from_rgb(255, 122, 89),
    };
    resize_square(
        &mut sq,
        egui::pos2(70.0, 110.0),
        egui::vec2(1.0, 1.0),
        Edges {
            bottom: true,
            ..Edges::NONE
        },
        egui::pos2(80.0, 300.0),
        egui::Rect::from_min_size(egui::pos2(0.0, 0.0), egui::vec2(160.0, 160.0)),
    );
    assert_eq!(sq.center, egui::pos2(80.0, 135.0));
    assert_eq!(sq.size, egui::vec2(20.0, 50.0));
    // extending away from the canvas is limited by the anchor itself
    // (left edge x=80, anchor at x=100, dir −1):
    let mut sq = Rectangle {
        id: 5,
        center: egui::pos2(90.0, 80.0),
        size: egui::vec2(20.0, 20.0),
        color: egui::Color32::from_rgb(255, 122, 89),
    };
    resize_square(
        &mut sq,
        egui::pos2(100.0, 70.0),
        egui::vec2(-1.0, 1.0),
        Edges {
            left: true,
            ..Edges::NONE
        },
        egui::pos2(20.0, 80.0),
        egui::Rect::from_min_size(egui::pos2(0.0, 0.0), egui::vec2(160.0, 160.0)),
    );
    assert_eq!(sq.center, egui::pos2(60.0, 80.0));
    assert_eq!(sq.size, egui::vec2(80.0, 20.0));
    // zoomed-out view (640×640): the limit follows the view, not the
    // 160×160 canvas. Rectangle at (300,300), 20×20 → x 290..310;
    // right-edge grab → anchor at the left side (290), dir +1, grab
    // to x = 500 → width 210 (the old canvas limit would have been
    // 160 − 290 < 0 and broken this):
    let mut sq = Rectangle {
        id: 6,
        center: egui::pos2(300.0, 300.0),
        size: egui::vec2(20.0, 20.0),
        color: egui::Color32::from_rgb(255, 122, 89),
    };
    resize_square(
        &mut sq,
        egui::pos2(290.0, 290.0),
        egui::vec2(1.0, 1.0),
        Edges {
            right: true,
            ..Edges::NONE
        },
        egui::pos2(500.0, 300.0),
        egui::Rect::from_min_size(egui::pos2(0.0, 0.0), egui::vec2(640.0, 640.0)),
    );
    assert_eq!(sq.center, egui::pos2(395.0, 300.0));
    assert_eq!(sq.size, egui::vec2(210.0, 20.0));
    // and the growth is capped at the opposite view edge (grab to
    // x = 700 → width capped at 640 − 290 = 350, flush with the
    // edge):
    resize_square(
        &mut sq,
        egui::pos2(290.0, 290.0),
        egui::vec2(1.0, 1.0),
        Edges {
            right: true,
            ..Edges::NONE
        },
        egui::pos2(700.0, 300.0),
        egui::Rect::from_min_size(egui::pos2(0.0, 0.0), egui::vec2(640.0, 640.0)),
    );
    assert_eq!(sq.center, egui::pos2(465.0, 300.0));
    assert_eq!(sq.size, egui::vec2(350.0, 20.0));
}

#[test]
fn resize_keeps_min_side_when_the_view_edge_is_closer() {
    // Reachable state: a MIN_SIDE×MIN_SIDE square whose top-left
    // corner (10, 70) sits just outside the view's top-left corner
    // (11, 71) — the view was panned/zoomed past the square. A
    // corner grab from inside the view (11, 71) then has both
    // limits below MIN_SIDE (14 − 11 = 3, 74 − 71 = 3): the old
    // code let both sides shrink to 3, below MIN_SIDE. A side must
    // never end up under the minimum — the square keeps its
    // MIN_SIDE×MIN_SIDE size, anchored at the opposite corner (14, 74).
    let mut sq = Rectangle {
        id: 1,
        center: egui::pos2(12.0, 72.0),
        size: egui::vec2(4.0, 4.0),
        color: egui::Color32::from_rgb(255, 122, 89),
    };
    // the grab (11, 71) is in the top-left quadrant of the square →
    // anchor at the bottom-right corner, dir (−1, −1):
    let (anchor, dir) = anchor_and_dir(&sq, egui::pos2(11.0, 71.0));
    assert_eq!(anchor, egui::pos2(14.0, 74.0));
    assert_eq!(dir, egui::vec2(-1.0, -1.0));
    resize_square(
        &mut sq,
        anchor,
        dir,
        Edges {
            left: true,
            top: true,
            ..Edges::NONE
        },
        egui::pos2(11.0, 71.0),
        egui::Rect::from_min_size(egui::pos2(11.0, 71.0), egui::vec2(100.0, 100.0)),
    );
    assert_eq!(sq.size, egui::vec2(MIN_SIDE, MIN_SIDE));
    // the anchored (bottom-right) corner stays put:
    assert_eq!(sq.rect().max, egui::pos2(14.0, 74.0));
}

#[test]
fn point_segment_distance_is_the_shortest_distance_to_the_segment() {
    let a = egui::pos2(0.0, 0.0);
    let b = egui::pos2(10.0, 0.0);
    // a point whose perpendicular foot lies on the segment → the
    // perpendicular distance:
    assert!((point_segment_distance(egui::pos2(5.0, 4.0), a, b) - 4.0).abs() < 1e-6);
    // a point beyond an endpoint → the distance to the nearer endpoint
    // ((13, 4) is 5 from (10, 0); (−3, 4) is 5 from (0, 0)):
    assert!((point_segment_distance(egui::pos2(13.0, 4.0), a, b) - 5.0).abs() < 1e-6);
    assert!((point_segment_distance(egui::pos2(-3.0, 4.0), a, b) - 5.0).abs() < 1e-6);
    // an endpoint is distance zero:
    assert!(point_segment_distance(b, a, b) < 1e-6);
    // a degenerate segment (a == b) → the distance to that point:
    assert!((point_segment_distance(egui::pos2(5.0, 6.0), a, a) - (61.0_f32).sqrt()).abs() < 1e-6);
}

#[test]
fn color_choices_are_the_nine_specified_colors() {
    // The Color tool offers exactly the 9 specified colors, in the
    // specified order…
    assert_eq!(
        COLOR_CHOICES,
        [
            egui::Color32::from_rgb(0xEB, 0xEB, 0xEB), // Platinum
            egui::Color32::from_rgb(0xFF, 0xEF, 0xAD), // Vanilla Custard
            egui::Color32::from_rgb(0xCF, 0xBA, 0xE1), // Thistle
            egui::Color32::from_rgb(0x98, 0xCB, 0xB4), // Muted Teal
            egui::Color32::from_rgb(0x9C, 0xAF, 0xB7), // Cool Steel
            egui::Color32::from_rgb(0x58, 0xB7, 0xDA), // Sky Surge
            egui::Color32::from_rgb(0xE5, 0x8F, 0x65), // Tangerine Dream
            egui::Color32::from_rgb(0xD1, 0x7B, 0x88), // Old Rose
            egui::Color32::from_rgb(0x1F, 0x1F, 0x1F), // Carbon Black
        ]
    );
    // …all distinct:
    for (i, a) in COLOR_CHOICES.iter().enumerate() {
        for b in COLOR_CHOICES.iter().skip(i + 1) {
            assert_ne!(a, b, "COLOR_CHOICES must be 9 distinct colors");
        }
    }
}

#[test]
fn default_color_is_platinum_and_selectable() {
    // Platinum (0xEBEBEB) is the default selected color…
    assert_eq!(DEFAULT_COLOR, egui::Color32::from_rgb(0xEB, 0xEB, 0xEB));
    // …and it must be one of the selectable choices:
    assert!(
        COLOR_CHOICES.contains(&DEFAULT_COLOR),
        "DEFAULT_COLOR must be one of COLOR_CHOICES"
    );
}

#[test]
fn selection_membership_helpers() {
    // The default selection is empty — nothing selected, nothing
    // contained:
    let empty = Selection::default();
    assert!(empty.is_empty());
    assert!(!empty.has_rect(1));
    assert!(!empty.has_line(1));
    // A selection with both kinds: the per-kind tests answer for
    // their own kind only — a target id is one of the two kinds,
    // never both, so the group actions read `has_rect`/`has_line`
    // separately:
    let sel = Selection {
        rects: vec![1, 3],
        lines: vec![2],
    };
    assert!(!sel.is_empty());
    assert!(sel.has_rect(1));
    assert!(sel.has_rect(3));
    assert!(!sel.has_rect(2)); // a line id is not a rect id…
    assert!(sel.has_line(2));
    assert!(!sel.has_line(1)); // …and a rect id is not a line id.
}

#[test]
fn drag_state_hints_move_on_the_first_id_and_resize_on_its_edges() {
    // A move highlights the center (no edges) of the **grabbed square**
    // — `ids[0]`, the first moved id — even when the grab carries a
    // group:
    assert_eq!(
        DragState::Move {
            ids: vec![5, 7, 9]
        }
        .hint(),
        RectangleHint {
            id: 5,
            edges: Edges::NONE
        }
    );
    // A single-square move (the only kind today) behaves exactly as
    // before the group generalization:
    assert_eq!(
        DragState::Move { ids: vec![5] }.hint(),
        RectangleHint {
            id: 5,
            edges: Edges::NONE
        }
    );
    // A resize highlights the grabbed edges of its square:
    let edges = Edges {
        left: true,
        ..Edges::NONE
    };
    assert_eq!(
        DragState::Resize {
            id: 3,
            edges,
            anchor: egui::pos2(0.0, 0.0),
            dir: egui::vec2(1.0, 1.0),
        }
        .hint(),
        RectangleHint { id: 3, edges }
    );
}

#[test]
fn select_in_rect_selects_only_fully_inside_squares() {
    // Marquee (50,50)–(100,100):
    let marquee = egui::Rect::from_min_max(egui::pos2(50.0, 50.0), egui::pos2(100.0, 100.0));
    // …the sample square (70,70)–(90,90) lies fully inside…
    let inside = sample_rectangle(1);
    // …a square exactly flush with two marquee edges (min.x == the
    // marquee's min.x, max.y == its max.y) is fully inside too — the
    // containment is inclusive…
    let flush = Rectangle {
        id: 2,
        center: egui::pos2(60.0, 90.0),
        size: egui::vec2(20.0, 20.0),
        color: egui::Color32::from_rgb(255, 122, 89),
    }; // rect (50,80)–(70,100)
    // …a square overlapping one marquee edge is not…
    let partial = Rectangle {
        id: 3,
        center: egui::pos2(105.0, 80.0),
        size: egui::vec2(20.0, 20.0),
        color: egui::Color32::from_rgb(255, 122, 89),
    }; // rect (95,70)–(115,90): max.x = 115 > 100
    // …and a square beyond the marquee is not either:
    let outside = Rectangle {
        id: 4,
        center: egui::pos2(150.0, 150.0),
        size: egui::vec2(20.0, 20.0),
        color: egui::Color32::from_rgb(255, 122, 89),
    }; // rect (140,140)–(160,160)
    let sel = select_in_rect(marquee, &[inside, flush, partial, outside], &[], |_| None);
    assert_eq!(sel.rects, vec![1, 2]);
    assert!(sel.lines.is_empty());
}

#[test]
fn select_in_rect_normalizes_the_marquee() {
    // A rubber-band drag may run in any direction: the inverted
    // marquee (min/max swapped) yields the same selection as the
    // ordered one — the function normalizes inside.
    let sq = sample_rectangle(1); // rect (70,70)–(90,90)
    let ordered = egui::Rect::from_min_max(egui::pos2(50.0, 50.0), egui::pos2(100.0, 100.0));
    let inverted = egui::Rect::from_min_max(egui::pos2(100.0, 100.0), egui::pos2(50.0, 50.0));
    assert_eq!(
        select_in_rect(ordered, &[sq], &[], |_| None),
        select_in_rect(inverted, &[sq], &[], |_| None)
    );
    // …and the inverted marquee still selects the fully-inside square:
    assert_eq!(select_in_rect(inverted, &[sq], &[], |_| None).rects, vec![1]);
}

#[test]
fn select_in_rect_selects_lines_by_all_their_points() {
    let marquee = egui::Rect::from_min_max(egui::pos2(50.0, 50.0), egui::pos2(100.0, 100.0));
    let line = |id: u32| Line {
        id,
        from: 0,
        to: 0,
        color: DEFAULT_COLOR,
    };
    let lines = [line(1), line(2), line(3)];
    // line 1: all points inside (a routed polyline)…
    let all_inside = vec![
        egui::pos2(60.0, 60.0),
        egui::pos2(80.0, 75.0),
        egui::pos2(95.0, 90.0),
    ];
    // line 2: one point outside the marquee (y = 120 > max.y = 100)…
    let one_outside = vec![egui::pos2(60.0, 60.0), egui::pos2(80.0, 120.0)];
    // line 3: points unavailable (the caller has no geometry for it).
    let sel = select_in_rect(marquee, &[], &lines, |id| match id {
        1 => Some(all_inside.clone()),
        2 => Some(one_outside.clone()),
        _ => None,
    });
    assert_eq!(sel.lines, vec![1]);
    assert!(sel.rects.is_empty());
    // A point exactly flush with a marquee edge counts as inside:
    let flush = vec![egui::pos2(50.0, 50.0), egui::pos2(100.0, 100.0)];
    let sel = select_in_rect(marquee, &[], &lines, |id| {
        if id == 1 {
            Some(flush.clone())
        } else {
            None
        }
    });
    assert_eq!(sel.lines, vec![1]);
}
