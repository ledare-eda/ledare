// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The lowering's proofs: the graph's checks against its request
//! (`checked`), which the reading reads, each refusal in its own words and
//! the first that it meets; whether the relations prove two shapes apart
//! (`proven`, `separated`), which the accesses' bounds read; the joints of
//! each shape drawn before the routing (`native_joints`), which the
//! assembly finds once; and what the separation proof lacks (`lacks`),
//! what it takes as one conductor (`one_conductor`), the gaps that no fill
//! closes and the final check of the connections by one cut
//! (`check_single_cuts`), as decisions/routing.md, "The
//! separation proof holds whatever the solve prefers: ...", and "The
//! lowering fills the gap between two shapes of one net ...", hold them.
//! The graph is graph.proto's messages; its mappings keep their order of
//! insertion (`exact::Ordered`), by which a refusal names the first node or
//! object that it meets. How far a rail is across its length, which a
//! segment that continues it takes as its width, is exact past 64 bits
//! until the segment carries it, where one past them is refused, as no
//! message carries such a width.
//!
//! The checks of the graph are `checked`'s (checked.rs), with those of its
//! withins and distances (relations.rs), its copper groups
//! (copper_groups.rs), the cuts that contacts refuse (no_cuts.rs) and its
//! nets (nets.rs), and the segments that continue rails and strips
//! (continuing.rs). What is one conductor is read from the metal drawn
//! before the routing (joints.rs) and from the rails (conductor.rs). What
//! a drawing lacks (`lacks`, lacks.rs) is asked of the pairs that face each
//! other (facing.rs), of each pair's space (separation.rs), of a net's
//! merged metal against itself (merged_metal.rs) and of the spaces that
//! objects declare (declared.rs); and its connections by one cut are
//! checked last (single_cuts.rs). The two proofs that all of them ask,
//! `proven` and `separated`, are here, with what reads a node or a segment.

#[path = "proofs/checked.rs"]
mod checked;
#[path = "proofs/conductor.rs"]
mod conductor;
#[path = "proofs/continuing.rs"]
mod continuing;
#[path = "proofs/copper_groups.rs"]
mod copper_groups;
#[path = "proofs/declared.rs"]
mod declared;
#[path = "proofs/facing.rs"]
mod facing;
#[path = "proofs/joints.rs"]
mod joints;
#[path = "proofs/lacks.rs"]
mod lacks;
#[path = "proofs/merged_metal.rs"]
mod merged_metal;
#[path = "proofs/nets.rs"]
mod nets;
#[path = "proofs/no_cuts.rs"]
mod no_cuts;
#[path = "proofs/relations.rs"]
mod relations;
#[path = "proofs/separation.rs"]
mod separation;
#[path = "proofs/single_cuts.rs"]
mod single_cuts;

#[cfg(test)]
#[path = "proofs/testing.rs"]
mod testing;

use constraints::Constraints;
use exact::Ordered;
use geometry::Rect;
use graph_rust_proto::ledare::routing::__buffa::oneof::node::Kind;
use graph_rust_proto::ledare::routing::segment::Direction;
use graph_rust_proto::ledare::routing::{Graph, Node, Segment};
use metric::Solver;
use placing::{Expr, Footprint};

pub use checked::{Checked, checked};
pub use conductor::{
    ContinuedRuns, CoveredRails, HeldRails, RailEntry, RailSide, RailSides, continued_runs, held,
    holding, one_conductor, rail_sides,
};
pub use continuing::{ContinuationAnchor, Continued, continues_exported_source};
pub use declared::{Apart, apart_drawn, declared};
pub use facing::{ByLayer, facing, same_gds};
pub use joints::{
    native_joints, native_joints_with_regions, native_piece_joints,
    native_piece_joints_with_regions, object_joints, object_joints_with_regions, pin_pieces,
    pin_pieces_with_regions,
};
pub use lacks::{base_footprints, lacks, owned_rows};
pub use no_cuts::no_cuts_drawn;
pub use placing::um;
pub use separation::{At, Failed, Lacked, One, Separation, check_separation};
pub use single_cuts::check_single_cuts;

/// Why the graph doesn't hold together against its request: the
/// lowering's refusal, in its own words (a `LayoutError`), or the rules'
/// (a `TechError`, or an error of the rules' arithmetic, as a length past
/// 64 bits; the lowering's rules have a grid of more than 0, the crate
/// `passes`' `rules`).
#[derive(Clone, Debug, PartialEq)]
pub enum Error {
    Layout(String),
    Rules(tech::Error),
}

impl From<tech::Error> for Error {
    fn from(error: tech::Error) -> Error {
        Error::Rules(error)
    }
}

/// A node's name (`Node.name`). Panics where its kind is unset, which the
/// request's decoding refuses.
pub fn name(node: &Node) -> &str {
    match &node.kind {
        Some(Kind::Pin(pin)) => &pin.name,
        Some(Kind::Junction(junction)) => &junction.name,
        Some(Kind::Via(via)) => &via.name,
        Some(Kind::Boundary(boundary)) => &boundary.name,
        None => panic!("a node of no kind"),
    }
}

/// Whether `constraints` prove `low` at least `gap` past `high` (`proven`):
/// by the differences' longest path, else, with `metric`, by the last
/// solve's metric's minimum (`Constraints::proves`), which a point that
/// its minima stood at refutes without a solve. The metric's error where
/// its query raises one.
pub fn proven<S: Solver + Clone>(
    constraints: &mut Constraints<S>,
    low: &Expr,
    high: &Expr,
    gap: i128,
    metric: bool,
) -> Result<bool, metric::Error> {
    // Most proofs already follow from the cheaper difference-only closure.
    let need = high.offset - low.offset + gap;
    let distance = constraints.distance(&high.variable, &low.variable)?;
    if distance.is_some_and(|d| d >= need) {
        return Ok(true);
    }
    if !metric {
        return Ok(false);
    }
    constraints.proves(&high.variable, &low.variable, need)
}

/// Whether `constraints` prove `a` and `b` `space` apart, on one side of
/// the other (`separated`). A proof holds at every point that meets them,
/// so given their rectangles at one, `at`, as the solve chose it, only the
/// sides on which they are that far apart there are tried. Every cheap
/// proof is tried before any bound is solved for, each side in turn, left,
/// right, below and above, the first that holds ending the search.
pub fn separated<S: Solver + Clone>(
    constraints: &mut Constraints<S>,
    a: &Footprint,
    b: &Footprint,
    space: i128,
    at: Option<(&Rect, &Rect)>,
) -> Result<bool, metric::Error> {
    let all = [
        (&b.x0, &a.x1),
        (&a.x0, &b.x1),
        (&b.y0, &a.y1),
        (&a.y0, &b.y1),
    ];
    let mut directions: [(&Expr, &Expr); 4] = all;
    let count = if let Some((r, s)) = at {
        let gap = |high: i64, low: i64| i128::from(high) - i128::from(low);
        let apart = [
            gap(s.x0, r.x1),
            gap(r.x0, s.x1),
            gap(s.y0, r.y1),
            gap(r.y0, s.y1),
        ];
        let mut n = 0;
        for k in 0..4 {
            if apart[k] >= space {
                directions[n] = all[k];
                n += 1;
            }
        }
        n
    } else {
        4
    };
    let kept = &directions[..count];
    for metric in [false, true] {
        for &(low, high) in kept {
            if proven(constraints, low, high, space, metric)? {
                return Ok(true);
            }
        }
    }
    Ok(false)
}

/// Returns the underlying contact source name of `node_name` when `nodes` holds
/// a `Pin` node of that name, or `None` otherwise.
pub fn pin_source<'a>(nodes: &'a Ordered<String, Node>, node_name: &str) -> Option<&'a str> {
    match nodes.get(node_name).and_then(|n| n.kind.as_ref()) {
        Some(Kind::Pin(pin)) => Some(pin.source.as_str()),
        _ => None,
    }
}

/// Resolves an exported terminal name to its underlying contact source identity
/// via `nodes`, returning `pin.source` when `nodes` holds a `Pin` node with a
/// non-empty source or `terminal_name` itself otherwise.
pub fn terminal_source<'a>(nodes: &'a Ordered<String, Node>, terminal_name: &'a str) -> &'a str {
    pin_source(nodes, terminal_name)
        .filter(|source| !source.is_empty())
        .unwrap_or(terminal_name)
}

/// Maps every `Pin` node name in `graph` to its underlying contact source name
/// in graph declaration order.
pub fn pin_sources(graph: &Graph) -> Ordered<String, String> {
    let mut sources = Ordered::new();
    for n in &graph.nodes {
        if let Some(Kind::Pin(pin)) = &n.kind {
            sources.insert(pin.name.clone(), pin.source.clone());
        }
    }
    sources
}

/// A segment's direction as a word, as the refusals write it. Panics on
/// one that graph.proto doesn't know, which the request's decoding
/// refuses.
pub fn direction(segment: &Segment) -> &'static str {
    match segment.direction.as_known() {
        Some(Direction::RIGHT) => "right",
        Some(Direction::LEFT) => "left",
        Some(Direction::UP) => "up",
        Some(Direction::DOWN) => "down",
        _ => panic!("a segment of no direction"),
    }
}

#[cfg(test)]
#[path = "proofs_tests.rs"]
mod tests;
