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
