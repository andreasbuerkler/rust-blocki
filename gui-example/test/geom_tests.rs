//! Unit tests for the `geom` module — the code under test is
//! [src/geom.rs](../../src/geom.rs).
//!
//! This file is not compiled on its own: it is pulled into the
//! crate as `crate::geom::tests` by the `#[path]` declaration at
//! the end of `src/geom.rs`, so `use super::*;` below still
//! reaches the module's private items.

use super::*;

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
fn segment_distance_is_zero_for_segments_that_share_a_point() {
    let a = egui::pos2(0.0, 0.0);
    let b = egui::pos2(10.0, 0.0);
    // a proper crossing in both segments' interiors — the four-endpoint
    // minimum alone would report 5.0 here (every endpoint is 5 away from
    // the other segment); the shared point makes the distance 0:
    let crossing = egui::pos2(5.0, -5.0);
    let crossing2 = egui::pos2(5.0, 5.0);
    assert!(segment_distance(a, b, crossing, crossing2) < 1e-6);
    // an endpoint touch:
    assert!(segment_distance(a, b, b, egui::pos2(20.0, 0.0)) < 1e-6);
    // a collinear overlap:
    assert!(segment_distance(a, b, egui::pos2(5.0, 0.0), egui::pos2(15.0, 0.0)) < 1e-6);
    // …and a degenerate segment lying on the other:
    assert!(segment_distance(a, b, egui::pos2(5.0, 0.0), egui::pos2(5.0, 0.0)) < 1e-6);
}

#[test]
fn segment_distance_is_the_endpoint_minimum_for_disjoint_segments() {
    let a = egui::pos2(0.0, 0.0);
    let b = egui::pos2(10.0, 0.0);
    // parallel, 4 apart:
    assert!((segment_distance(a, b, egui::pos2(0.0, 4.0), egui::pos2(10.0, 4.0)) - 4.0).abs() < 1e-6);
    // disjoint diagonals — the closest pair is an endpoint pair:
    let d = segment_distance(a, b, egui::pos2(13.0, 4.0), egui::pos2(20.0, 4.0));
    assert!((d - 5.0).abs() < 1e-6, "got {d}");
    // a point segment beyond the endpoint of the other:
    let d = segment_distance(a, b, egui::pos2(13.0, 0.0), egui::pos2(13.0, 0.0));
    assert!((d - 3.0).abs() < 1e-6, "got {d}");
}
