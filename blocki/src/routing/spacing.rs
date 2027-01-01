//! The rule-12 re-spacing: the lines **connected** to one rectangle edge
//! are evenly spaced on it — [`respread_uneven_edges`] moves the unevenly
//! spaced groups to the canonical `(rank + 1) / (n + 1)` fractions and
//! [`rule12_holds`] checks the pass's output against them.
//! The canonical pipeline description lives in [`super`]'s header.

use super::consts::EPS;
use super::ports::{Port, PortChoice, PortLayout, fraction_along};
use crate::model::{Line, Rectangle};

/// The connected ports of one routing pass, grouped per (rectangle,
/// edge): one entry per endpoint of every routable line — (rectangle
/// id, edge index, line id, the port's fraction along the edge) —
/// sorted by (rectangle, edge, fraction, line id), so each edge's
/// connected ports form consecutive runs ordered along the edge
/// (deterministic). The grouping input of [`respread_uneven_edges`]
/// and [`rule12_holds`].
fn port_group_entries(
    layout: &PortLayout,
    squares: &[Rectangle],
    lines: &[Line],
    choices: &[PortChoice],
) -> Vec<(u32, usize, u32, f32)> {
    let mut rects: Vec<&Rectangle> = squares.iter().collect();
    rects.sort_by_key(|r| r.id);
    let mut entries: Vec<(u32, usize, u32, f32)> = Vec::new();
    for choice in choices {
        let Some(line) = lines.iter().find(|l| l.id == choice.line_id) else {
            continue;
        };
        let Some(ports) = layout.ports_of(choice.line_id) else {
            continue;
        };
        for (rect_id, is_from) in [(line.from, true), (line.to, false)] {
            let Some(rect) = rects.iter().find(|r| r.id == rect_id) else {
                continue;
            };
            let edge = if is_from {
                choice.from_edge
            } else {
                choice.to_edge
            };
            let point = if is_from {
                ports.from[edge].point
            } else {
                ports.to[edge].point
            };
            entries.push((
                rect_id,
                edge,
                choice.line_id,
                fraction_along(rect, edge, point),
            ));
        }
    }
    entries.sort_by(|a, b| {
        a.0.cmp(&b.0)
            .then(a.1.cmp(&b.1))
            .then(a.3.total_cmp(&b.3))
            .then(a.2.cmp(&b.2))
    });
    entries
}

/// Does the pass's port spacing hold rule 12 — does every (rectangle,
/// edge) group of connected ports sit on the canonical `(rank + 1) /
/// (n + 1)` fractions (within [`super::EPS`]; a lone connected line at the
/// edge midpoint)? The check the [`super::route_all`] loop applies to each
/// pass's output (same grouping as [`respread_uneven_edges`], so a
/// `false` here is exactly what the next re-spacing would move).
pub(crate) fn rule12_holds(
    layout: &PortLayout,
    squares: &[Rectangle],
    lines: &[Line],
    choices: &[PortChoice],
) -> bool {
    let entries = port_group_entries(layout, squares, lines, choices);
    let mut i = 0;
    while i < entries.len() {
        let mut j = i + 1;
        while j < entries.len() && (entries[j].0, entries[j].1) == (entries[i].0, entries[i].1) {
            j += 1;
        }
        let group = &entries[i..j];
        if !group_is_even(group) {
            return false;
        }
        i = j;
    }
    true
}

/// Is the edge group already on the canonical even spacing? Every rank
/// sits at the `(rank + 1) / (n + 1)` fraction along the edge (within
/// [`EPS`]) — equal gaps **and** equal end margins, so a lone connected
/// line (n = 1) sits at the edge midpoint.
fn group_is_even(group: &[(u32, usize, u32, f32)]) -> bool {
    let n = group.len();
    group
        .iter()
        .enumerate()
        .all(|(rank, entry)| (entry.3 - (rank + 1) as f32 / (n + 1) as f32).abs() < EPS)
}

/// The rule-12 pass: the lines **connected** to one rectangle edge must
/// be evenly spaced on it — canonically: `n` connected lines sit at the
/// `(rank + 1) / (n + 1)` fractions along the edge (equal gaps **and**
/// equal end margins — so an edge's ports always spread symmetrically,
/// and a lone connected line (n = 1) sits at the edge's midpoint).
/// [`super::PortLayout::new`] spaces the slots among all the lines that
/// *could* land on an edge, so an edge whose slots not every candidate
/// used comes out unevenly spaced for the lines actually connected to
/// it. This finds every group off the canonical fractions and re-spaces
/// it — the connected lines keep their order along the edge. Returns
/// `true` when at least one port moved (the caller re-routes).
pub(crate) fn respread_uneven_edges(
    layout: &mut PortLayout,
    squares: &[Rectangle],
    lines: &[Line],
    choices: &[PortChoice],
) -> bool {
    let mut rects: Vec<&Rectangle> = squares.iter().collect();
    rects.sort_by_key(|r| r.id);
    let entries = port_group_entries(layout, squares, lines, choices);
    // Re-space the groups off the canonical fractions (the canonical
    // even spacing, in the current order along each edge).
    let mut changed = false;
    let mut i = 0;
    while i < entries.len() {
        let (rect_id, edge, _, _) = entries[i];
        let mut j = i;
        while j < entries.len() && (entries[j].0, entries[j].1) == (rect_id, edge) {
            j += 1;
        }
        let group = &entries[i..j];
        // On the canonical fractions already? (see `group_is_even`)
        if !group_is_even(group) {
            let rect = *rects
                .iter()
                .find(|r| r.id == rect_id)
                .expect("the group key came from the rects");
            for (rank, entry) in group.iter().enumerate() {
                let fraction = (rank + 1) as f32 / (group.len() + 1) as f32;
                move_port(layout, lines, rect, edge, entry.2, fraction);
                changed = true;
            }
        }
        i = j;
    }
    changed
}

/// Move one line's candidate port on edge `edge` of rectangle `rect` to
/// `fraction` along the edge (the rule-12 re-spacing): the line's port
/// on `rect`'s edge is replaced wherever the layout resolved it — both
/// the `from` and the `to` side when the endpoints are the same
/// rectangle.
fn move_port(
    layout: &mut PortLayout,
    lines: &[Line],
    rect: &Rectangle,
    edge: usize,
    line_id: u32,
    fraction: f32,
) {
    let Some(line) = lines.iter().find(|l| l.id == line_id) else {
        return;
    };
    let Some(lp) = layout.by_line.iter_mut().find(|lp| lp.line_id == line_id) else {
        return;
    };
    let port = Port::new(rect, edge, fraction);
    if line.from == rect.id {
        lp.from[edge] = port;
    }
    if line.to == rect.id {
        lp.to[edge] = port;
    }
}
