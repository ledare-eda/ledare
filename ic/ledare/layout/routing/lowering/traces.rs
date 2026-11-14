//! The Rust lowering's trace (proposals/lowering_in_rust.md, "Comparing"):
//! where a request's events go as they happen (`Events`), and the
//! lowering's values as trace.proto's messages, as tracing.py writes the
//! Python's, so that the two compare event by event: a pass's footprints
//! and its constraints as assembled (`assembled`). Each repeated field
//! holds the Python's sequence in its order, a set sorted, a mapping in its
//! order of insertion. A footprint's edge past 64 bits is written in
//! decimal (`Expression.wide`), as the Python's hook writes it.

use constraints::Constraints;
use metric::{Row, Solver};
use placing::{Expr, Footprint};
use trace_rust_proto::ledare::routing as trace;
use trace_rust_proto::ledare::routing::__buffa::oneof::event::Kind;

/// Where a request's events go, each as it happens, in order.
pub trait Events {
    fn event(&mut self, event: trace::Event);
}

/// No trace: each event dropped.
#[derive(Clone, Copy, Debug, Default)]
pub struct Untraced;

impl Events for Untraced {
    fn event(&mut self, _event: trace::Event) {}
}

/// Each event kept, in order.
impl Events for Vec<trace::Event> {
    fn event(&mut self, event: trace::Event) {
        self.push(event);
    }
}

/// Each of `terms` as a variable and its coefficient.
pub fn terms<'t>(terms: impl IntoIterator<Item = (&'t String, &'t i64)>) -> Vec<trace::Term> {
    terms
        .into_iter()
        .map(|(n, &k)| trace::Term {
            variable: n.clone(),
            coefficient: k,
            ..Default::default()
        })
        .collect()
}

/// A row of the metric solve as the trace holds it (`row_message`): its
/// terms, bounds, reason, names, unit and source, and each term's axis and
/// edge.
pub fn row(row: &Row) -> trace::Row {
    trace::Row {
        terms: terms(row.terms.iter().map(|(n, k)| (n, k))),
        lower: row.lower,
        upper: row.upper,
        reason: row.reason.clone(),
        names: row.names.clone(),
        unit: row.unit.clone(),
        source: row.source.clone(),
        axes: row.axes().iter().map(|a| a.to_string()).collect(),
        edges: row.edges().iter().map(|e| e.to_string()).collect(),
        ..Default::default()
    }
}

/// An edge of a footprint: its variable and its offset, in its sint64
/// where it fits 64 bits, else in decimal (`Expression.wide`), as the
/// Python's hook writes it.
fn expression(e: &Expr) -> trace::Expression {
    match i64::try_from(e.offset) {
        Ok(offset) => trace::Expression {
            variable: e.variable.clone(),
            offset,
            ..Default::default()
        },
        Err(_) => trace::Expression {
            variable: e.variable.clone(),
            wide: e.offset.to_string(),
            ..Default::default()
        },
    }
}

/// A footprint as the trace holds it: its owner, layer and net, each edge,
/// what it joins, sorted, and for a fill what it is of.
pub fn footprint(f: &Footprint) -> trace::Footprint {
    trace::Footprint {
        owner: f.owner.clone(),
        layer: f.layer.clone(),
        net: f.net.clone(),
        x0: buffa::MessageField::some(expression(&f.x0)),
        y0: buffa::MessageField::some(expression(&f.y0)),
        x1: buffa::MessageField::some(expression(&f.x1)),
        y1: buffa::MessageField::some(expression(&f.y1)),
        joins: f.joins.iter().cloned().collect(),
        of: f.of.clone(),
        ..Default::default()
    }
}

/// A Constraints as the trace holds it: its grid; its pinned variables, as
/// `pinned` gives them, in the order that the Python's dict keeps, which
/// its constructor was given; its differences, in their order; its rows
/// other than differences; its objective, extent and ties; and its
/// variables, sorted.
pub fn constraints<S: Solver + Clone>(
    constraints: &Constraints<S>,
    pinned: &[(String, i64)],
) -> trace::Constraints {
    trace::Constraints {
        grid: constraints.grid,
        pinned: terms(pinned.iter().map(|(n, k)| (n, k))),
        differences: constraints
            .edges
            .iter()
            .map(|e| trace::Difference {
                before: e.before.clone(),
                after: e.after.clone(),
                distance: e.distance,
                reason: e.reason.clone(),
                names: e.names.clone(),
                source: e.source.clone(),
                ..Default::default()
            })
            .collect(),
        sums: constraints.sums().iter().map(row).collect(),
        objective: terms(constraints.objective.iter()),
        extent: terms(constraints.extent.iter()),
        ties: constraints.ties.clone(),
        variables: constraints.variables.iter().cloned().collect(),
        ..Default::default()
    }
}

/// A pass's `assembled` event: its footprints and its constraints as
/// assembled, before its discovery (graph_footprints' `assembled`), the
/// constraints' pinned variables as `pinned` gives them.
pub fn assembled<S: Solver + Clone>(
    footprints: &[Footprint],
    constraints_: &Constraints<S>,
    pinned: &[(String, i64)],
) -> trace::Event {
    let assembled = trace::Assembled {
        footprints: footprints.iter().map(footprint).collect(),
        constraints: buffa::MessageField::some(constraints(constraints_, pinned)),
        ..Default::default()
    };
    trace::Event {
        kind: Some(Kind::Assembled(Box::new(assembled))),
        ..Default::default()
    }
}

#[cfg(test)]
#[path = "traces_tests.rs"]
mod tests;
