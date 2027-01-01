//! The async bridge between the UI thread and the routing pipeline:
//! **one dedicated worker thread** runs [`route_all_cached`](super::route_all_cached)
//! while the UI keeps rendering and reacting. The routing is a pure,
//! deterministic function of the quantized geometry (rule 10 —
//! [REQUIREMENTS.md → Routing rules](../../doc/REQUIREMENTS.md)), so the
//! worker only needs **owned clones** of the scene (`squares` + `lines`)
//! and sends the routes back; the UI thread never blocks on the router
//! (it only polls with [`RoutingWorker::poll`] and sends with
//! [`RoutingWorker::send`], both non-blocking).
//!
//! The handshake is **stop-and-wait**: the UI sends a job only while no
//! job is in flight ([`RoutingState`](crate::image_view) tracks the flag
//! — at most one job runs at a time), and adopts a result when it
//! arrives. A result carries the job's **epoch** and **generation**:
//! - the **epoch** is bumped by a wholesale document replacement
//!   ([`ImageView::apply_load`](crate::image_view) — the ids changed
//!   under the in-flight job's feet), so a result for the pre-load
//!   document is discarded instead of being adopted;
//! - the **generation** counts the jobs sent (one per request — echoed
//!   back untouched, the debug/test identity of a result).
//!
//! While a re-route is in flight the UI keeps drawing the **last
//! finished** routes (stale-then-snap): a line whose route is not
//! available yet (added or deleted mid-flight) falls back to
//! [`RoutedLine::unroutable`] — the rule-11 dashed center-to-center
//! drawing — until its route arrives.
//!
//! The **per-component route cache** ([`ComponentRouteCache`](super::ComponentRouteCache) —
//! the incremental drag-speedup mechanism) **lives on the worker
//! thread**, persisting across jobs exactly as the `ImageView`'s copy
//! persisted across frames: the worker is the single thread that runs
//! the driver, so the reuse stays sequential and exact.
//!
//! **Repaint:** the worker holds an optional `egui::Context` clone (the
//! app passes it when it spawns the worker — the context is
//! `Clone + Send + Sync`) and calls [`request_repaint`](egui::Context::request_repaint)
//! after every result, so an adopted route is rasterized even when no
//! further input event would wake the event loop. The unit tests pass
//! `None` — the worker's own plumbing needs no `Context`, keeping the
//! repo's no-`Context` convention.
//!
//! **Shutdown:** dropping the [`RoutingWorker`] handle drops the job
//! sender — the worker's `recv` loop ends and the thread exits (the
//! result sender goes with it; the UI's next [`RoutingPoll`] reports
//! [`RoutingPoll::Dead`]). **Disconnect:** a dead worker (a panic
//! unwound it — the release profile's `panic = "abort"` turns it into a
//! process abort, as a panic on the UI thread always was) is respawned
//! by the UI's pump, never silently downgraded to blocking routing.
//!
//! The run-scoped memos ([`COMBO_MEMO` / `GRID_MEMO`](super::route))
//! are `thread_local!` — the worker gets its own, cleared per run
//! exactly as the UI thread's was: a second routing thread is safe by
//! construction (no shared state; the routing stays bit-identical —
//! pinned by `the_worker_result_is_bit_identical_to_a_synchronous_route`).

use std::sync::mpsc;

use eframe::egui;

use super::RoutedLine;
use super::cache::{ComponentRouteCache, RouteKey};
use super::pipeline::route_all_cached;
use crate::model::{Line, Rectangle};

/// One routing request: an owned snapshot of the scene to route
/// ([`route_all_cached`](super::route_all_cached) is a pure function of
/// it), with its identity — the **epoch** (the document version the job
/// was sent for; a mismatching result is stale — see the module docs)
/// and the **generation** (the job counter), and the quantized-geometry
/// [`RouteKey`] the UI computed for the miss check (echoed back in the
/// [`RoutingResult`] — the worker never recomputes it).
pub(crate) struct RoutingJob {
    /// The document epoch the job was sent for (bumped by
    /// `apply_load`; a result with another epoch is discarded).
    pub(crate) epoch: u64,
    /// The job generation (the UI's request counter — echoed back).
    pub(crate) generation: u64,
    /// The quantized-geometry key of the snapshot (the UI's miss-check
    /// key — carried through to the result, no second quantization).
    pub(crate) key: RouteKey,
    /// The scene's squares (an owned clone — the document keeps living
    /// on the UI thread).
    pub(crate) squares: Vec<Rectangle>,
    /// The scene's lines (an owned clone — colors included; the router
    /// never reads them, rule 10).
    pub(crate) lines: Vec<Line>,
}

/// One routing result: the routes the worker computed for a
/// [`RoutingJob`], in the job's line order, with the job's identity
/// (epoch + generation) and the carried-through [`RouteKey`].
pub(crate) struct RoutingResult {
    /// The epoch of the job this result answers (the UI discards a
    /// result whose epoch is stale — see the module docs).
    pub(crate) epoch: u64,
    /// The generation of the job this result answers (echoed). Read by
    /// the unit tests only — the stop-and-wait protocol needs the epoch
    /// alone (at most one job is in flight, so the generation is
    /// diagnostic identity, not a freshness signal).
    #[allow(dead_code)]
    pub(crate) generation: u64,
    /// The quantized-geometry key the routes were computed for (the
    /// job's key, echoed).
    pub(crate) key: RouteKey,
    /// The routes (one per job line, in its order — the
    /// `route_all_cached` result).
    pub(crate) routed: Vec<RoutedLine>,
}

/// The outcome of one non-blocking result poll
/// ([`RoutingWorker::poll`]).
pub(crate) enum RoutingPoll {
    /// A result arrived (the worker finished a job).
    Result(RoutingResult),
    /// No result ready yet — the worker is still routing (the common
    /// state while a job is in flight).
    Empty,
    /// The worker thread is gone (it panicked or exited) and no further
    /// result will ever arrive — the UI respawns it (the pump), never
    /// silently downgrading to blocking routing.
    Dead,
}

/// The routing worker handle (the UI side): a job sender and a result
/// receiver over the one dedicated worker thread. Cheap to hold; the
/// thread itself is detached (dropping the handle ends it — see the
/// module docs).
pub(crate) struct RoutingWorker {
    /// The job channel's sender (unbounded — `send` never blocks; the
    /// UI's stop-and-wait flag keeps the queue at one job).
    tx_jobs: mpsc::Sender<RoutingJob>,
    /// The result channel's receiver (polled non-blocking).
    rx_results: mpsc::Receiver<RoutingResult>,
}

impl RoutingWorker {
    /// Spawn the worker thread: it loops on the job channel — receive a
    /// job, run [`route_all_cached`] against **its own** persistent
    /// [`ComponentRouteCache`] (the incremental reuse survives across
    /// jobs, exactly as the `ImageView`'s copy survived across frames),
    /// send the result back, and — when a `repaint` context was given —
    /// [`request_repaint`](egui::Context::request_repaint) so the UI
    /// picks the result up even without a further input event. The loop
    /// ends when the job channel closes (this handle is dropped) or a
    /// result send fails (the UI dropped the handle).
    ///
    /// `repaint`: the `egui::Context` clone for the repaint wake-up —
    /// `None` in the unit tests (the no-`Context` convention).
    ///
    /// Test: `the_worker_result_is_bit_identical_to_a_synchronous_route`.
    pub(crate) fn spawn(repaint: Option<egui::Context>) -> Self {
        let (tx_jobs, rx_jobs) = mpsc::channel::<RoutingJob>();
        let (tx_results, rx_results) = mpsc::channel::<RoutingResult>();
        std::thread::Builder::new()
            .name("blocki-routing".to_owned())
            .spawn(move || {
                // The per-component cache lives on this thread — the
                // worker is the single thread that runs the driver, so
                // the incremental reuse stays sequential and exact.
                let mut cache = ComponentRouteCache::new();
                while let Ok(job) = rx_jobs.recv() {
                    let routed = route_all_cached(&job.squares, &job.lines, &mut cache);
                    let result = RoutingResult {
                        epoch: job.epoch,
                        generation: job.generation,
                        key: job.key,
                        routed,
                    };
                    // A failed send means the UI dropped the handle —
                    // end the loop (the thread exits).
                    if tx_results.send(result).is_err() {
                        break;
                    }
                    // Wake the event loop so the adopted routes are
                    // rasterized even without a further input event.
                    if let Some(ctx) = &repaint {
                        ctx.request_repaint();
                    }
                }
            })
            .expect("the routing worker thread must spawn");
        Self {
            tx_jobs,
            rx_results,
        }
    }

    /// Send a job (non-blocking — the channel is unbounded and the
    /// UI's stop-and-wait flag keeps at most one job queued). An `Err`
    /// means the worker thread is gone — the caller respawns it (the
    /// pump).
    pub(crate) fn send(&self, job: RoutingJob) -> Result<(), mpsc::SendError<RoutingJob>> {
        self.tx_jobs.send(job)
    }

    /// Poll for a finished result **without blocking** (the UI thread's
    /// only result access — the whole point of the worker).
    pub(crate) fn poll(&self) -> RoutingPoll {
        match self.rx_results.try_recv() {
            Ok(result) => RoutingPoll::Result(result),
            Err(mpsc::TryRecvError::Empty) => RoutingPoll::Empty,
            Err(mpsc::TryRecvError::Disconnected) => RoutingPoll::Dead,
        }
    }

    /// The blocking result receive — **test-only** (the production path
    /// never blocks; see [`RoutingWorker::poll`]).
    #[cfg(test)]
    pub(crate) fn recv(&self) -> RoutingResult {
        self.rx_results
            .recv()
            .expect("the worker sends exactly one result per job")
    }
}

#[cfg(test)]
#[path = "../../test/routing_worker_tests.rs"]
mod tests;
