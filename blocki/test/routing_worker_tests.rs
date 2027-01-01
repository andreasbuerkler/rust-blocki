//! Unit tests for the async routing bridge — the code under test is
//! [src/routing/worker.rs](../../src/routing/worker.rs).
//!
//! This file is not compiled on its own: it is pulled into the crate as
//! `crate::routing::worker::tests` by the `#[path]` declaration at the
//! end of `src/routing/worker.rs`, so `use super::*;` below still
//! reaches the module's private items.
//!
//! The worker's own thread plumbing needs no `egui::Context` (the
//! repaint signal is an `Option` — the tests pass `None`, keeping the
//! repo's no-`Context` convention). The scenes are the repo's
//! quantization fixed point (2-decimal geometry — see the gotcha in
//! DEVELOPERS.md), so the worker's routing is directly comparable to
//! the synchronous one.

use super::*;

use crate::model::{Line, Rectangle};
use crate::routing::route_key;

/// A small ring scene (four rects on a square, five lines — one
/// crossing the middle): enough geometry for the router to do real
/// work, small enough to route in well under a millisecond.
fn scene() -> (Vec<Rectangle>, Vec<Line>) {
    let squares = vec![
        Rectangle {
            id: 1,
            center: egui::pos2(40.0, 40.0),
            size: egui::vec2(20.0, 20.0),
            color: egui::Color32::WHITE,
        },
        Rectangle {
            id: 2,
            center: egui::pos2(120.0, 40.0),
            size: egui::vec2(20.0, 20.0),
            color: egui::Color32::WHITE,
        },
        Rectangle {
            id: 3,
            center: egui::pos2(120.0, 120.0),
            size: egui::vec2(20.0, 20.0),
            color: egui::Color32::WHITE,
        },
        Rectangle {
            id: 4,
            center: egui::pos2(40.0, 120.0),
            size: egui::vec2(20.0, 20.0),
            color: egui::Color32::WHITE,
        },
    ];
    let lines = vec![
        Line {
            id: 1,
            from: 1,
            to: 2,
            color: egui::Color32::WHITE,
        },
        Line {
            id: 2,
            from: 2,
            to: 3,
            color: egui::Color32::WHITE,
        },
        Line {
            id: 3,
            from: 3,
            to: 4,
            color: egui::Color32::WHITE,
        },
        Line {
            id: 4,
            from: 4,
            to: 1,
            color: egui::Color32::WHITE,
        },
        Line {
            id: 5,
            from: 1,
            to: 3,
            color: egui::Color32::WHITE,
        },
    ];
    (squares, lines)
}

/// The worker's routing is **bit-identical** to the synchronous
/// `route_all_cached` on the same input (the anti-drift guard extended
/// to the worker: the routing is a pure function of the geometry — the
/// thread only changes *where* it runs, never *what* it computes), and
/// the job's identity (epoch, generation, key) is echoed back untouched.
#[test]
fn the_worker_result_is_bit_identical_to_a_synchronous_route() {
    let (squares, lines) = scene();
    let mut cache = ComponentRouteCache::new();
    let sync = route_all_cached(&squares, &lines, &mut cache);
    assert!(!sync.is_empty(), "the fixture must have lines to route");
    assert!(
        sync.iter().any(|r| r.path.is_some()),
        "the fixture must route at least one line"
    );

    let worker = RoutingWorker::spawn(None);
    worker
        .send(RoutingJob {
            epoch: 7,
            generation: 42,
            key: route_key(&squares, &lines),
            squares: squares.clone(),
            lines: lines.clone(),
        })
        .expect("a fresh worker accepts jobs");
    let result = worker.recv();
    assert_eq!(result.epoch, 7, "the epoch is echoed back");
    assert_eq!(result.generation, 42, "the generation is echoed back");
    assert_eq!(
        result.key,
        route_key(&squares, &lines),
        "the key is echoed back"
    );
    assert_eq!(
        result.routed, sync,
        "the worker's routing must be bit-identical to the synchronous one"
    );
}

/// The worker processes sequential jobs **in order** and gives each one
/// the right result (the job queue is FIFO; the results keep their
/// generations).
#[test]
fn the_worker_processes_sequential_jobs_in_order() {
    let (squares, lines) = scene();
    let mut cache = ComponentRouteCache::new();
    let expected = route_all_cached(&squares, &lines, &mut cache);

    let worker = RoutingWorker::spawn(None);
    for generation in 0..3_u64 {
        worker
            .send(RoutingJob {
                epoch: 0,
                generation,
                key: route_key(&squares, &lines),
                squares: squares.clone(),
                lines: lines.clone(),
            })
            .expect("a fresh worker accepts jobs");
    }
    for generation in 0..3_u64 {
        let result = worker.recv();
        assert_eq!(
            result.generation, generation,
            "the results arrive in job order"
        );
        assert_eq!(
            result.routed, expected,
            "every job routes the scene (the worker's cache persists across jobs)"
        );
    }
}

/// An empty scene routes to no lines (the startup state — the worker
/// must not choke on an empty document).
#[test]
fn an_empty_scene_routes_to_no_lines() {
    let worker = RoutingWorker::spawn(None);
    worker
        .send(RoutingJob {
            epoch: 0,
            generation: 0,
            key: route_key(&[], &[]),
            squares: Vec::new(),
            lines: Vec::new(),
        })
        .expect("a fresh worker accepts jobs");
    let result = worker.recv();
    assert!(result.routed.is_empty());
}
