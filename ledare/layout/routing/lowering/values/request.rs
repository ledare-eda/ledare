// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The lowering's requests as values: a first request (`Request`), its
//! schematic (`Circuit`) and what is drawn before the routing (`Placed`), a
//! drawing request (`Drawing`) and a room's request (`RoomRequest`), as
//! lowering.proto's messages hold them, with the rule by which a
//! request completes the orders that the graph leaves open (`Rule`); the
//! edge of a cell that it abuts at is the
//! crate `shapes`' (`Edge`, cell.py's). The PDK's descriptor, the
//! schematic's module and the graph are their messages, which the lowering
//! reads as they are; the statements are the crate `statements`' `Stated`,
//! and the native rows and the objects `lowered_rows`' records. Its
//! mappings keep their order of insertion (`exact::Ordered`), which their
//! messages keep and by which the lowering's errors name the first stale
//! pin or bad object (decisions/routing.md, "The lowering's
//! requests and its results, ... are messages ..."). The crate `messages`
//! decodes each from its message (lowering.proto's `Request`, `Drawing` and
//! `RoomRequest`), refusing what the records can't hold or the lowering
//! would read wrongly, as messages.py did.

use std::collections::{BTreeSet, HashSet};

use circuit_rust_proto::ledare::Module;
use conflicts::{Conflict, Parts};
use exact::Ordered;
use geometry::Rect;
use graph_rust_proto::ledare::routing::{Graph, SpatialOrder};
use lowered_rows::{Object, Rows};
use pdk_rust_proto::ledare::Pdk;
use results::{Crossing, Decision};
pub use shapes::Edge;
use shapes::Shape;
use statements::Stated;

/// The rule by which a request completes the orders that the graph leaves
/// open (`Rule`, decisions/routing.md, "Every layout
/// completes its orders in the lowering's solve, ..."): the IR's, every
/// relation that keeps two objects apart, none preferred, by line first; or
/// the IR's with each pair's relations reversed, under which
/// framework_tests's soundness test lowers the blocks' layouts.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Rule {
    Rule,
    Reversed,
}

impl Rule {
    /// The rule as request.py's `Rule` named it: "rule" or "reversed".
    pub fn name(self) -> &'static str {
        match self {
            Rule::Rule => "rule",
            Rule::Reversed => "reversed",
        }
    }
}

/// The schematic that a request draws (`Circuit`): its name; its module,
/// whose netlist gives the nets in their order and the devices and intents
/// that the statements read, and whose ports the lowering checks its exports
/// against; and whether it draws a subcell's own drawing, a cut of the
/// block's circuit, whose statement of the same metal may name part of a
/// matched group (`cut`).
#[derive(Clone, Debug)]
pub struct Circuit {
    pub name: String,
    pub module: Module,
    pub cut: bool,
}

/// The transverse axis of a bound line (`BoundLine`): a vertical line fixes an
/// x coordinate (`X`), a horizontal line fixes a y coordinate (`Y`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum LineAxis {
    X,
    Y,
}

impl LineAxis {
    /// The axis as a single lowercase coordinate suffix ("x" or "y").
    pub fn name(self) -> &'static str {
        match self {
            LineAxis::X => "x",
            LineAxis::Y => "y",
        }
    }
}

/// A placed line (`PlacedLine`) whose exact coordinate in quarter nm is
/// `local_quarter_nm` plus `4 * row.offset` (for `Y`, when `row` is nonempty)
/// or `4 * frame.offset` (for `X`, when `frame` is nonempty, or `row`'s owning
/// frame when `frame` is empty, `Rows.frames` is nonempty, and `row` names a
/// framed row). `source_id` optionally identifies the originating occurrence
/// or landmark separately from the affine anchor so distinct coincident
/// landmarks remain distinct during duplicate validation.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct PlacedLine {
    pub row: String,
    pub frame: String,
    pub local_quarter_nm: i64,
    pub source_id: String,
}

/// One line term contributing to a single bound line or a bisector (`LineTerm`).
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum LineTerm {
    Segment(String),
    Node(String),
    RailRow(String),
    Placed(PlacedLine),
}

/// One physical source of a mirror symmetry axis (`MirrorSource`), matching
/// `ledare/layout/draw/strips.rs`.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum MirrorSource {
    FrameOrigin(String),
    RailRow(String),
    PassiveRows { upper: String, lower: String },
    Placed(PlacedLine),
    Correspondence(String),
}

/// What physical line a `BoundLine` binds to its requested coordinate.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum LineSource {
    Single(LineTerm),
    Midpoint {
        first: LineTerm,
        second: LineTerm,
    },
    Mirror {
        name: String,
        sources: Vec<MirrorSource>,
    },
}

/// A named line bound to an integer nm coordinate (`BoundLine`), compared in
/// exact quarter nm (`4 * at_nm`) without rounding.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BoundLine {
    pub label: String,
    pub axis: LineAxis,
    pub at_nm: i64,
    pub source: LineSource,
}

/// A horizontal axis that the solve stands on the grid (`GridAxis`): what
/// states it, `name`, and the pairs of native rows that it is midway between.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct GridAxis {
    pub name: String,
    pub midway: Vec<RowsMidway>,
}

/// Two native rows that are each other's images about an axis
/// (`RowsMidway`), and twice the axis's height less both rows' offsets as
/// placed, `twice_nm`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RowsMidway {
    pub upper: String,
    pub lower: String,
    pub twice_nm: i64,
}

/// Sum of absolute local quarter-nm offsets (rounded up to whole nm) carried by
/// `PlacedLine` terms inside `line.source`, returning `None` on 128-bit overflow.
fn bound_line_local_nm(line: &BoundLine) -> Option<i128> {
    let placed_nm = |q: i64| -> Option<i128> {
        let mag = i128::from(q).abs();
        mag.checked_add(3).map(|v| v / 4)
    };
    let term_nm = |term: &LineTerm| -> Option<i128> {
        match term {
            LineTerm::Placed(p) => placed_nm(p.local_quarter_nm),
            _ => Some(0),
        }
    };
    match &line.source {
        LineSource::Single(t) => term_nm(t),
        LineSource::Midpoint { first, second } => term_nm(first)?.checked_add(term_nm(second)?),
        LineSource::Mirror { sources, .. } => {
            let mut total = 0_i128;
            for src in sources {
                if let MirrorSource::Placed(p) = src {
                    total = total.checked_add(placed_nm(p.local_quarter_nm)?)?;
                }
            }
            Some(total)
        }
    }
}

/// Conservative upper bound on any single coordinate magnitude in nm when
/// `bound_lines` is nonempty, accounting for initial geometry (`base_big_nm`,
/// `farthest_nm`), placed row/frame gap margins and offsets, bound-line target
/// coordinates (`2 * |at_nm|`), `PlacedLine` local offsets, equal-gap row/frame
/// multiplicity, and midpoint/mirror/correspondence reflection chaining.
/// Returns `None` on 128-bit overflow.
fn bound_lines_reach_nm(
    base_big_nm: i128,
    farthest_nm: i128,
    bound_lines: &[BoundLine],
    placed: Option<&Rows>,
    correspondences: usize,
) -> Option<i128> {
    let mut max_edge = farthest_nm.max(0);
    if let Some(rows) = placed {
        for r in &rows.rows {
            max_edge = max_edge.max(i128::from(r.offset).abs());
            for edge in [r.envelope.x0, r.envelope.y0, r.envelope.x1, r.envelope.y1] {
                max_edge = max_edge.max(i128::from(edge).abs());
            }
        }
        for f in &rows.frames {
            max_edge = max_edge.max(i128::from(f.offset).abs());
            for edge in [
                f.envelope.x0,
                f.envelope.y0,
                f.envelope.x1,
                f.envelope.y1,
                f.extent.x0,
                f.extent.y0,
                f.extent.x1,
                f.extent.y1,
            ] {
                max_edge = max_edge.max(i128::from(edge).abs());
            }
        }
    }
    let extra_nm = placed.map_or(0_i128, Rows::reach_margin).max(0);
    let base_nm = base_big_nm.checked_add(max_edge)?.checked_add(extra_nm)?;
    let mut bound_sum = 0_i128;
    let mut reflection_steps = correspondences;
    for line in bound_lines {
        let target_2x = i128::from(line.at_nm).abs().checked_mul(2)?;
        let local_nm = bound_line_local_nm(line)?;
        bound_sum = bound_sum.checked_add(target_2x)?.checked_add(local_nm)?;
        if matches!(
            line.source,
            LineSource::Midpoint { .. } | LineSource::Mirror { .. }
        ) {
            reflection_steps = reflection_steps.checked_add(1)?;
        }
    }
    let row_mult = placed.map_or(1_i128, |r| {
        i128::try_from(r.rows.len().max(r.frames.len()).max(1)).unwrap_or(1)
    });
    let mut cur = base_nm.checked_add(bound_sum)?.checked_mul(row_mult)?;
    for _ in 0..reflection_steps {
        cur = cur.checked_mul(3)?;
    }
    Some(cur)
}

/// Conservative single-coordinate reach in grid steps for site-local private
/// variable LP bounds (`site_decide::reach_of`). Preserves exact geometry-only
/// reach when `bound_lines` is empty, and returns `None` when a safe bound
/// cannot be established within half of CP-SAT's coordinate box (`2^30` grid
/// steps), signaling callers to use the enforced-zero fallback.
pub fn bound_lines_reach_units(
    base_big_nm: i128,
    farthest_nm: i128,
    bound_lines: &[BoundLine],
    placed: Option<&Rows>,
    correspondences: usize,
    grid: i64,
) -> Option<i128> {
    if bound_lines.is_empty() {
        let extra_nm = placed.map_or(0_i128, Rows::reach_margin).max(0);
        let span = base_big_nm
            .saturating_add(farthest_nm.max(0))
            .saturating_add(extra_nm);
        return Some(-exact::floor_div_wide(-span, i128::from(grid)));
    }
    let cur = bound_lines_reach_nm(
        base_big_nm,
        farthest_nm,
        bound_lines,
        placed,
        correspondences,
    )?;
    let units = -exact::floor_div_wide(-cur, i128::from(grid));
    // Half of CP-SAT's coordinate box (`kBox = 1 << 31`); past this, a drawing
    // is already box-dependent, so fall back to enforced-zero rather than
    // adding a tighter cap.
    const MAX_SAFE_REACH: i128 = 1i128 << 30;
    (units <= MAX_SAFE_REACH).then_some(units)
}

/// Conservative big-M coordinate-difference bound in nm for conditional
/// order, side, keep-off, latch-up, and frame-spacing rows (`open_orders`,
/// `via_rows`, `row_places`, `keep_off`). Returns `base_big_nm` unchanged when
/// `bound_lines` is empty; when nonempty, accounts for bound-line displacement
/// (`2 * reach_nm`) up to `3 * kBox` grid steps (vacuous over CP-SAT's entire
/// `[-kBox, kBox]` box for any `units <= kBox`, while keeping row activity well
/// below `kMostActivity = 2^62`).
pub fn bound_lines_big_nm(
    base_big_nm: i128,
    farthest_nm: i128,
    bound_lines: &[BoundLine],
    placed: Option<&Rows>,
    correspondences: usize,
    grid: i64,
) -> i128 {
    if bound_lines.is_empty() {
        return base_big_nm;
    }
    const MAX_BIG_UNITS: i128 = 3i128 << 31;
    let safe_cap = MAX_BIG_UNITS
        .checked_mul(i128::from(grid))
        .unwrap_or(i128::from(i64::MAX / 4))
        .min(i128::from(i64::MAX / 4));
    match bound_lines_reach_nm(
        base_big_nm,
        farthest_nm,
        bound_lines,
        placed,
        correspondences,
    )
    .and_then(|reach_nm| reach_nm.checked_mul(2))
    {
        Some(diff_nm) if diff_nm <= safe_cap => diff_nm.max(base_big_nm),
        _ => safe_cap.max(base_big_nm),
    }
}

/// What is drawn before the routing that a request draws (`Placed`): every
/// shape drawn so far and their extent, None where nothing is; the edges at
/// which the cell abuts its neighbours; the terminals of the matched passives,
/// each once, a set; whether the cell is finished; the native rows, None where
/// there are none; any bound line positions (`bound_lines`); and a subcell's
/// axis that the solve stands on the grid (`grid_axis`).
#[derive(Clone, Debug)]
pub struct Placed {
    pub shapes: Vec<Shape>,
    pub extent: Option<Rect>,
    pub abutting: BTreeSet<Edge>,
    pub matched_terminals: HashSet<Shape>,
    pub frozen: bool,
    pub native_rows: Option<Rows>,
    pub bound_lines: Vec<BoundLine>,
    pub grid_axis: Option<GridAxis>,
}

/// What the lowering's first request reads (`Request`, `passes::first`):
/// the rules, the PDK's descriptor, from which it builds its `Tech`; the
/// circuit; the techniques stated of the layout; what is drawn before the
/// routing; the graph, with the pins that it lands on and the objects that
/// it keeps its shapes from, None where the request gives none; whether the
/// gaps that the layout pins may widen in the room of a conflict (`widen`),
/// which its caller reads; the rule by which it completes the orders
/// that the graph leaves open (`completion`); and the parts of the drawing
/// that a conflict's narrowing drops whole before rows (`parts`), none
/// where the request gives none.
#[derive(Clone, Debug)]
pub struct Request {
    pub rules: Pdk,
    pub circuit: Circuit,
    pub stated: Vec<Stated>,
    pub placed: Placed,
    pub graph: Graph,
    pub pins: Ordered<String, Shape>,
    pub objects: Option<Ordered<String, Object>>,
    pub widen: bool,
    pub completion: Rule,
    pub parts: Parts,
}

/// The lowering's drawing request (`Drawing`, `passes::drawing`): the first
/// request whole, its decision, and the native rows that the caller placed
/// at the decision's gaps, with the shapes drawn so far as the rows stand
/// there and their extent, which placing the rows again changes.
#[derive(Clone, Debug)]
pub struct Drawing {
    pub first: Request,
    pub decision: Decision,
    pub native_rows: Rows,
    pub shapes: Vec<Shape>,
    pub extent: Option<Rect>,
}

/// The room's request (`RoomRequest`, `passes::room_of`): the failed first
/// request, its conflict, the orders that it stated of those that a picture
/// leaves open, and the shapes that its discovery found to cross a matched
/// band.
#[derive(Clone, Debug)]
pub struct RoomRequest {
    pub request: Request,
    pub conflict: Conflict,
    pub orders: Vec<SpatialOrder>,
    pub crossings: BTreeSet<Crossing>,
}
