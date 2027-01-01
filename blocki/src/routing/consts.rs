//! The router's shared constants: the clearances (rules 5/6/14), the stub
//! length, the comparison tolerance and the A\* cost scales (the bend /
//! bundle-split / rule-3-violation tiers — the cascade order length ≫ bends ≫
//! splits ≫ violations).
//! The canonical pipeline description lives in [`super`]'s header.

/// The minimum clearance a routed line keeps to every **other line**
/// (rule 5, SVG units): a path may not come closer than this to any
/// already-routed line, and may never cross or overlap one. The minimum
/// applies only between lines that do **not** belong to the same bundle
/// (the user's clarification): same-bundle mates keep rule 15's bundle
/// spacing — and rule 4's no-crossing/no-touching only
/// ([`super::clearance_to`]).
pub(crate) const LINE_CLEARANCE: f32 = 5.0;

/// The minimum clearance a routed line keeps to every **rectangle
/// edge** (rule 6, SVG units): a path may not come closer than this to
/// any rectangle — the rect plus its clearance zone, read as a
/// **Euclidean distance** ([`super::seg_near_rect`]/[`super::point_near_rect`]), not
/// as an inflated box — and may never cross an edge. The one exception
/// is the connecting stub leaving a port on the rectangle's own edge
/// (rule 1 — the line must touch that edge). Rule 14 uses the same
/// distance for bends: no bend sits within this much of any rectangle
/// edge.
pub(crate) const RECT_CLEARANCE: f32 = 5.0;

/// The minimum distance between two bends (rule 3, SVG units) —
/// **soft**: per rule 7 a route is never lengthened to fulfill it, so
/// the constraint only breaks ties between otherwise equal routes (see
/// [`BEND_VIOLATION_WEIGHT`] and the A\* cost).
pub(crate) const MIN_BEND_DIST: f32 = 5.0;

/// The length of a line's **stub**: the fixed first (and last) segment
/// from the port on the rectangle's edge, straight out along the edge
/// normal, to the first grid node (the stub tip). Rule 14 fixes the
/// stub at the rule's minimum distance — 5 units, [`RECT_CLEARANCE`],
/// and not more: a longer stub (the former [`RECT_CLEARANCE`] +
/// [`LINE_CLEARANCE`] = 10) is a violation, not a margin. The tip sits
/// exactly on the rectangle's clearance boundary, so a bend right at
/// the tip keeps exactly the required 5 units — legal under the
/// "at least this much" reading ([`EPS`]).
pub(crate) const STUB: f32 = RECT_CLEARANCE;

/// Tolerance for the clearance comparisons: a distance of exactly the
/// required clearance (two parallel stubs in adjacent slots, a segment
/// grazing a rectangle's clearance zone, a bend [`RECT_CLEARANCE`] from
/// an edge) counts as *clear* — the rule is "at least this much", and
/// float arithmetic must not reject the exactly-allowed case.
pub(crate) const EPS: f32 = 1e-3;

/// The A\* cost packs the bend count into the path length: the cost is
/// `length * ASTAR_BEND_SCALE + bends`, so a bend outweighs any length
/// difference below `1 / ASTAR_BEND_SCALE` — far outside the float
/// noise of equal-length staircases, well inside the router's tie band
/// — while the length still dominates any real difference (rule 13's
/// fewest bends never beat a meaningfully shorter path). The scale
/// must exceed the largest possible bend count with room for the
/// length noise (a path bends at most a few dozen times; the noise
/// stays under ~0.1 scaled units).
pub(crate) const ASTAR_BEND_SCALE: f32 = 1000.0;

/// The tie-break weight of a rule-3 violation in the A\* cost (rule 3
/// is soft — rule 7): every hop shorter than [`MIN_BEND_DIST`] that
/// forms its own segment adds this much, so among the routes that tie
/// on length **and** bend count the one with fewer rule-3 violations
/// wins — while the weight stays far below the bend weight (a bend
/// outweighs a hundred violations) and below any real length
/// difference, so a violation never lengths or complicates a route
/// (the constraint only re-orders ties).
pub(crate) const BEND_VIOLATION_WEIGHT: f32 = 0.01;

/// The A\* cost weight of one bundle split (rule 15's outcome-2 departure):
/// a split outweighs any realistic count of rule-3 violations (0.01 each)
/// and is outweighed by the bend count (1 each) — the cascade order
/// length ≫ bends ≫ splits ≫ violations. Ties at pathological counts fall
/// back to the deterministic heap order, as the existing scales do.
pub(crate) const ASTAR_SPLIT_WEIGHT: f32 = 0.1;
