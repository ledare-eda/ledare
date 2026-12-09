// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The lowering's trace (trace.proto), what a request's lowering did, event
//! by event, which `lower --trace` writes and the metric's replay reads
//! (replay.rs): where a request's events go as they happen (`Events`), and
//! the lowering's values as trace.proto's messages: a pass's footprints and
//! its constraints as assembled (`assembled`), what its discovery found
//! (`discovered`), what it drew (`drawn`), and each metric built, each of
//! its calls and each call of the native solver, which a solver that
//! records them writes as they happen ([`Recorder`]). Each repeated field
//! holds its sequence in the lowering's order, a set sorted, a mapping in
//! its order of insertion. A footprint's edge, or a value, past 64 bits is
//! written in decimal (`Expression.wide`, `Term.wide`). A conflict's
//! failure is written as its fields, with no message, which the caller's
//! side renders from them (metric.py's `Conflict.describe`). The recorder
//! also adds up the CP-SAT work of every native call, by the pass that it
//! is made in and by its kind ([`Recorder::pass`], [`Recorder::work`]),
//! which a drawing and a decision report.

use std::cell::RefCell;
use std::collections::BTreeSet;
use std::fmt;
use std::rc::Rc;
use std::sync::Arc;

use constraints::Constraints;
use graph_rust_proto::ledare::routing::SpatialOrder;
use metric::{Call, Called, Conflict, Error, Limits, Model, Native, Parts, Row, Solver, Traced};
use placing::{Expr, Footprint};
use results::{Clusters, Crossing, CutChoice, Found, PassWork, Work};
use shapes::Shape;
use trace_rust_proto::ledare::routing as trace;
use trace_rust_proto::ledare::routing::__buffa::oneof::event::Kind;
use trace_rust_proto::ledare::routing::__buffa::oneof::{anchored, conflict_call, minimum, solve};
use trace_rust_proto::ledare::routing::failure;
use work::{Call as NativeCall, Pass, spend};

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

/// A row of the metric solve as the trace holds it: its terms, bounds,
/// reason, names, unit and source, each term's axis and edge, and its
/// enforcement literal, an empty variable where it has none.
pub fn row(row: &Row) -> trace::Row {
    let (enforcement_variable, enforcement_negated) = row
        .enforcement
        .clone()
        .unwrap_or_else(|| (String::new(), false));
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
        enforcement_variable,
        enforcement_negated,
        ..Default::default()
    }
}

/// An edge of a footprint: its variable and its offset, in its sint64
/// where it fits 64 bits, else in decimal (`Expression.wide`).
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

/// `value` in a sint64 where it fits 64 bits, else 0 and it in decimal, as
/// a crossing's band is written (`Crossing.wide_y0`).
fn narrow_or_wide(value: i128) -> (i64, String) {
    match i64::try_from(value) {
        Ok(narrow) => (narrow, String::new()),
        Err(_) => (0, value.to_string()),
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
/// `pinned` gives them, in the order in which its constructor was given
/// them; its differences, in their order; its rows other than differences;
/// its objective, extent and ties; and its variables, sorted.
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

/// A value that the Constraints give back, exact, as a term: in its
/// coefficient where it fits 64 bits, else in decimal (`Term.wide`).
pub fn value(variable: &str, value: i128) -> trace::Term {
    match i64::try_from(value) {
        Ok(coefficient) => trace::Term {
            variable: variable.into(),
            coefficient,
            ..Default::default()
        },
        Err(_) => trace::Term {
            variable: variable.into(),
            wide: value.to_string(),
            ..Default::default()
        },
    }
}

/// A conflict as the trace holds it: its rows, grid, factors in decimal,
/// the count of the solve's rows, why the narrowing stopped, whether it
/// contradicts only on the grid or chooses, and what its narrowing kept of
/// each level of parts.
pub fn conflict(conflict: &Conflict) -> trace::Conflict {
    let mut message = trace::Conflict {
        rows: conflict.rows.iter().map(row).collect(),
        grid: conflict.grid,
        of: conflict.of,
        stopped: conflict.stopped.clone(),
        off_grid: conflict.off_grid,
        chooses: conflict.chooses,
        parts: conflict
            .parts
            .iter()
            .map(|kept| trace::KeptParts {
                kept: kept.kept.clone(),
                needed: kept.needed,
                ..Default::default()
            })
            .collect(),
        ..Default::default()
    };
    if let Some(factors) = &conflict.factors {
        message.factors.get_or_insert_default().factors =
            factors.iter().map(|f| f.to_string()).collect();
    }
    message
}

/// What a call of the metric failed with: its kind, its message, but a
/// conflict's and a work limit's, which their fields render (left empty,
/// the work in the native calls' events); for a constraint's
/// error (`Error::Constraint`), its kind where it holds no conflict, the
/// constraint's reason, its lead and its conflict; for an unanchored or a
/// box-dependent one, its names.
pub fn failure(error: &Error) -> trace::Failure {
    let kind = match error {
        Error::Constraint { .. } => failure::Kind::CONSTRAINT,
        Error::Unanchored(_) => failure::Kind::UNANCHORED,
        Error::BoxDependent(_) => failure::Kind::BOX_DEPENDENT,
        Error::OutOfBudget(_) => failure::Kind::OUT_OF_BUDGET,
        Error::WorkLimit(_) => failure::Kind::WORK_LIMIT,
        Error::Fault(_) => failure::Kind::FAULT,
        Error::Refused(_) => failure::Kind::LAYOUT,
    };
    let mut message = trace::Failure {
        kind: buffa::EnumValue::Known(kind),
        message: error.message().unwrap_or_default(),
        ..Default::default()
    };
    match error {
        Error::Constraint {
            held,
            reason,
            conflict: found,
        } => {
            message.held = held.map(|h| h.name().to_string()).unwrap_or_default();
            message.reason = reason.clone();
            // The metric's errors lead with the default, and hold no notes.
            message.lead = "conflict".into();
            if let Some(found) = found {
                *message.conflict.get_or_insert_default() = conflict(found);
            }
        }
        Error::Unanchored(names) | Error::BoxDependent(names) => message.names = names.clone(),
        _ => {}
    }
    message
}

/// An outcome of the native solver by its name, as the trace holds it.
pub fn outcome_name(outcome: cpsat::Outcome) -> &'static str {
    match outcome {
        cpsat::Outcome::Optimal => "OPTIMAL",
        cpsat::Outcome::Infeasible => "INFEASIBLE",
        cpsat::Outcome::Unanchored => "UNANCHORED",
        cpsat::Outcome::WorkLimit => "WORK_LIMIT",
        cpsat::Outcome::Budget => "BUDGET",
        cpsat::Outcome::ConflictLimit => "CONFLICT_LIMIT",
    }
}

/// A call of the native solver as the trace's `native` event holds it, of
/// the trace's `place`th metric, none where the request has built none.
pub fn native(place: Option<u32>, call: &Call) -> trace::Native {
    trace::Native {
        metric: place,
        entry: call.entry.to_string(),
        arrays: call.arrays.iter().map(|a| a.to_vec()).collect(),
        budget: call.budget.to_bits(),
        error: call.error.clone(),
        outcome: call
            .outcome
            .map(outcome_name)
            .unwrap_or_default()
            .to_string(),
        level: call.level,
        objective: call.objective,
        optima: call.optima.clone(),
        point: call.point.map(|p| p.to_vec()).unwrap_or_default(),
        rows: call.rows.clone(),
        kept_starts: kept_starts(&call.kept),
        kept: call.kept.iter().flatten().copied().collect(),
        needed: call.needed.clone(),
        work: call.work.to_bits(),
        conflicts: call.conflicts,
        solves: call.solves,
        ..Default::default()
    }
}

/// Where each level of `kept` starts among them all, and where the last
/// ends, as cpsat_c.h's result holds them; none of no levels.
pub fn kept_starts(kept: &[Vec<i32>]) -> Vec<i64> {
    if kept.is_empty() {
        return Vec::new();
    }
    let mut starts = vec![0];
    let mut at = 0i64;
    for level in kept {
        at += i64::try_from(level.len()).expect("a count of 64 bits");
        starts.push(at);
    }
    starts
}

/// A metric's `model` event: its variables, its rows, its grid, its
/// choices, sorted, its determined variables, the work that it carries in
/// and its limits.
pub fn model(model: &Model<'_>) -> trace::Event {
    let message = trace::Model {
        variables: model.names.to_vec(),
        rows: model.rows.iter().map(row).collect(),
        grid: model.grid,
        choices: model.choices.iter().cloned().collect(),
        determined: model
            .determined
            .iter()
            .map(|(before, after)| trace::Determined {
                before: before.clone(),
                after: after.clone(),
                ..Default::default()
            })
            .collect(),
        work: model.work.to_bits(),
        limits: buffa::MessageField::some(limits(&model.limits)),
        parts: model
            .parts
            .map(|parts| {
                parts
                    .levels
                    .iter()
                    .map(|level| trace::PartLevel {
                        parts: level
                            .iter()
                            .map(|part| trace::Part {
                                name: part.name.clone(),
                                members: part.members.clone(),
                                ..Default::default()
                            })
                            .collect(),
                        ..Default::default()
                    })
                    .collect()
            })
            .unwrap_or_default(),
        ..Default::default()
    };
    trace::Event {
        kind: Some(Kind::Model(Box::new(message))),
        ..Default::default()
    }
}

/// A metric's limits as the trace holds them: the bits of each solve's work
/// limit and of the budget, the conflicts, the workers (0 where 1), and the
/// bits of a narrowing's solve's work limit.
pub fn limits(limits: &Limits) -> trace::Limits {
    trace::Limits {
        work: limits.work.to_bits(),
        conflicts: limits.conflicts,
        budget: limits.budget.to_bits(),
        workers: if limits.workers > 1 {
            limits.workers
        } else {
            0
        },
        narrow: limits.narrow.to_bits(),
        ..Default::default()
    }
}

/// `given` as the trace's terms (`Terms`), which a field holds where a
/// mapping may be absent (None) rather than empty.
fn terms_message(given: &[(String, i64)]) -> trace::Terms {
    trace::Terms {
        terms: terms(given.iter().map(|(n, k)| (n, k))),
        ..Default::default()
    }
}

/// A call of the trace's `place`th metric as its event: each argument, and
/// what it gave or its failure.
pub fn called(place: u32, call: &Called<'_>) -> trace::Event {
    let kind = match *call {
        Called::Solve {
            objective,
            extent,
            ties,
            rest,
            narrow,
            levels,
            preference,
            result,
        } => {
            let mut message = trace::Solve {
                metric: place,
                objective: terms(objective.iter().map(|(n, k)| (n, k))),
                ties: ties.to_vec(),
                rest,
                narrow,
                levels: levels
                    .iter()
                    .map(|(name, given)| trace::Level {
                        name: name.clone(),
                        terms: terms(given.iter().map(|(n, k)| (n, k))),
                        ..Default::default()
                    })
                    .collect(),
                result: Some(match result {
                    Ok(values) => solve::Result::Values(Box::new(terms_message(values))),
                    Err(error) => solve::Result::Failure(Box::new(failure(error))),
                }),
                ..Default::default()
            };
            if let Some(extent) = extent {
                *message.extent.get_or_insert_default() = terms_message(extent);
            }
            if let Some(preference) = preference {
                *message.preference.get_or_insert_default() = terms_message(preference);
            }
            Kind::Solve(Box::new(message))
        }
        Called::Minimum {
            terms: given,
            result,
        } => Kind::Minimum(Box::new(trace::Minimum {
            metric: place,
            terms: terms(given.iter().map(|(n, k)| (n, k))),
            result: Some(match result {
                Ok(least) => minimum::Result::Least(*least),
                Err(error) => minimum::Result::Failure(Box::new(failure(error))),
            }),
            ..Default::default()
        })),
        Called::Anchored { values, result } => Kind::Anchored(Box::new(trace::Anchored {
            metric: place,
            values: values.iter().map(|(n, v)| value(n, *v)).collect(),
            result: Some(match result {
                Ok(held) => anchored::Result::Anchored(*held),
                Err(error) => anchored::Result::Failure(Box::new(failure(error))),
            }),
            ..Default::default()
        })),
        Called::Conflict { result } => Kind::Conflict(Box::new(trace::ConflictCall {
            metric: place,
            result: Some(match result {
                Ok(found) => conflict_call::Result::Conflict(Box::new(conflict(found))),
                Err(error) => conflict_call::Result::Failure(Box::new(failure(error))),
            }),
            ..Default::default()
        })),
    };
    trace::Event {
        kind: Some(kind),
        ..Default::default()
    }
}

/// The arrays' rule as the trace holds it: its pairs, each's vias sorted,
/// sorted; its layers' gaps in their order; its tight vias, sorted; and the
/// vias held apart from cuts drawn before the routing, in their order,
/// each's holders sorted.
pub fn clusters(clusters: &Clusters) -> trace::Clusters {
    trace::Clusters {
        pairs: clusters
            .pairs
            .iter()
            .map(|(layer, vias)| trace::ClusterPair {
                layer: layer.clone(),
                vias: vias.iter().cloned().collect(),
                ..Default::default()
            })
            .collect(),
        gaps: clusters
            .gaps
            .iter()
            .map(|(layer, &(space, past))| trace::ClusterGap {
                layer: layer.clone(),
                space,
                // A pass refuses its selection's gap past 64 bits before
                // the discovery holds it (`array_rule::gaps_held`), and a
                // drawing's decision holds it in 64.
                past: i64::try_from(past).expect("a gap held in 64 bits"),
                ..Default::default()
            })
            .collect(),
        tight: clusters
            .tight
            .iter()
            .map(|(via, layer)| trace::ViaLayer {
                via: via.clone(),
                layer: layer.clone(),
                ..Default::default()
            })
            .collect(),
        before: clusters
            .before
            .iter()
            .map(|((via, layer), before)| trace::ClusterBefore {
                via: via.clone(),
                layer: layer.clone(),
                holders: before.holders.iter().cloned().collect(),
                crowded: before.crowded,
                ..Default::default()
            })
            .collect(),
        ..Default::default()
    }
}

/// A pass's `discovered` event, as its one solve takes it (assembly's
/// `orders_opened`): each of `choices`' vias, sorted; the
/// shapes that cross a matched band (`crossed`), sorted; the arrays'
/// selection and the orders' candidates that it `found`, each absent where
/// it found none; and the orders that a picture leaves open, as the solve
/// takes them: those `stated`, and each pair's relations by their binaries
/// (`order_choices`).
pub fn discovered(
    choices: &[CutChoice],
    crossed: &BTreeSet<Crossing>,
    found: &Found,
    stated: &[SpatialOrder],
    order_choices: &[Vec<(String, SpatialOrder)>],
) -> trace::Event {
    let mut message = trace::Discovered {
        groups: choices
            .iter()
            .map(|c| {
                let mut vias: Vec<String> = c.members.iter().map(|(v, _)| v.clone()).collect();
                vias.sort();
                trace::Group {
                    vias,
                    ..Default::default()
                }
            })
            .collect(),
        crossings: crossed
            .iter()
            .map(|c| {
                // Each of the band's bottom and top where it fits 64 bits,
                // else in decimal (`Crossing.wide_y0`, `wide_y1`).
                let (y0, wide_y0) = narrow_or_wide(c.band.y0);
                let (y1, wide_y1) = narrow_or_wide(c.band.y1);
                trace::Crossing {
                    owner: c.owner.clone(),
                    layer: c.layer.clone(),
                    statement: c.band.statement.clone(),
                    row: c.band.row.clone(),
                    y0,
                    y1,
                    frame: c.band.frame.clone(),
                    wide_y0,
                    wide_y1,
                    ..Default::default()
                }
            })
            .collect(),
        stated: stated.to_vec(),
        choices: order_choices
            .iter()
            .map(|options| trace::OrderChoice {
                options: options
                    .iter()
                    .map(|(binary, order)| trace::OrderOption {
                        binary: binary.clone(),
                        order: buffa::MessageField::some(order.clone()),
                        ..Default::default()
                    })
                    .collect(),
                ..Default::default()
            })
            .collect(),
        ..Default::default()
    };
    if let Some(found) = &found.clusters {
        message.clusters = buffa::MessageField::some(clusters(found));
    }
    if let Some(candidates) = &found.candidates {
        message.candidates = buffa::MessageField::some(trace::Candidates {
            forced: candidates.forced.clone(),
            pairs: candidates
                .pairs
                .iter()
                .map(|p| trace::Orders {
                    orders: p.clone(),
                    ..Default::default()
                })
                .collect(),
            ..Default::default()
        });
    }
    trace::Event {
        kind: Some(Kind::Discovered(Box::new(message))),
        ..Default::default()
    }
}

/// What a [`Recorder`]'s clones share: where the request's events go, how
/// many metrics it has built, and the work of each pass that has begun, in
/// the order that they began.
struct Shared<'e> {
    events: &'e mut dyn Events,
    models: u32,
    passes: Vec<PassWork>,
}

/// A solver that writes, as they happen, the events of the metrics that it
/// serves: each metric built, numbered as built ([`Solver::built`]), each
/// of its calls ([`Solver::called`]), and each of its calls of the native
/// solver, which `inner` answers, of the metric whose solver it is, else of
/// the one built last. Its clones, which a `Constraints` gives each metric,
/// share where the events go, with whatever else the request writes there
/// ([`Recorder::event`]), so that they are in the order in which they
/// happen. It is the solver of a request's passes, so it holds the
/// request's limits, which each metric that it serves takes
/// ([`Solver::limits`]); and through its clones it sees every native call
/// that the request makes, so it adds up their work, by the pass that each
/// is made in ([`Recorder::pass`]) and by its kind ([`Recorder::work`]):
/// a metric's that a pass throws away counts as one whose work carries on.
pub struct Recorder<'e, S = Native> {
    inner: Traced<S>,
    shared: Rc<RefCell<Shared<'e>>>,
    place: Option<u32>,
    limits: Limits,
    /// The request's parts, which each metric that it serves narrows a
    /// conflict by first ([`Solver::parts`]); none where it gives none.
    parts: Option<Arc<Parts>>,
}

impl<'e, S> Recorder<'e, S> {
    /// A recorder whose events go to `events`, the native calls answered by
    /// `inner`, at a build's limits.
    pub fn new(inner: S, events: &'e mut dyn Events) -> Self {
        Recorder::limited(inner, Limits::DEFAULT, events)
    }

    /// A recorder, as `new` makes one, whose metrics are held to `limits`.
    pub fn limited(inner: S, limits: Limits, events: &'e mut dyn Events) -> Self {
        Recorder {
            inner: Traced {
                inner,
                calls: Vec::new(),
            },
            shared: Rc::new(RefCell::new(Shared {
                events,
                models: 0,
                passes: Vec::new(),
            })),
            place: None,
            limits,
            parts: None,
        }
    }

    /// `self`, whose metrics narrow a conflict by `parts` first, where the
    /// request gives any (lowering.proto's `Parts`).
    pub fn parted(mut self, parts: &Parts) -> Self {
        self.parts = (!parts.is_empty()).then(|| Arc::new(parts.clone()));
        self
    }

    /// A recorder of `self`'s solver and limits whose events go to `events`
    /// and whose work is its own (`apart`): for a lowering that the request
    /// makes beside its passes, as a failure's that it explains, which its
    /// trace and its work leave out.
    pub fn apart<'f>(&self, events: &'f mut dyn Events) -> Recorder<'f, S>
    where
        S: Clone,
    {
        Recorder {
            parts: self.parts.clone(),
            ..Recorder::limited(self.inner.inner.clone(), self.limits, events)
        }
    }

    /// `event` written where the request's events go, after those so far.
    pub fn event(&self, event: trace::Event) {
        self.shared.borrow_mut().events.event(event);
    }

    /// The native calls from now on counted as `pass`'s, after the passes
    /// that began before it, until the next begins; a call before any pass
    /// begins counts in none.
    pub fn pass(&self, pass: Pass) {
        self.shared.borrow_mut().passes.push(PassWork {
            pass,
            spent: Vec::new(),
            units: 0.0,
        });
    }

    /// The work of the passes that have begun (`work`), in the order that
    /// they began, a pass that made no call among them: of each, what each
    /// kind of call that it made spent, each kind once, in `Call`'s order,
    /// and its units in all, each call's added in their order; and their
    /// units in all, each pass's added in their order.
    pub fn work(&self) -> Work {
        Work::of(self.shared.borrow().passes.clone())
    }

    /// The native calls' metric: its own, else the one built last; none
    /// where none was built.
    fn native_place(&self) -> Option<u32> {
        let models = self.shared.borrow().models;
        self.place.or(models.checked_sub(1))
    }

    /// The native call that `inner` recorded, of the kind `kind`: its work
    /// added to the pass's that began last, and it written as its event.
    fn native_called(&mut self, kind: NativeCall) {
        if let Some(call) = self.inner.calls.pop() {
            if let Some(pass) = self.shared.borrow_mut().passes.last_mut() {
                spend(&mut pass.spent, kind, call.work);
                pass.units += call.work;
            }
            let event = trace::Event {
                kind: Some(Kind::Native(Box::new(native(self.native_place(), &call)))),
                ..Default::default()
            };
            self.event(event);
        }
    }
}

impl<S: Clone> Clone for Recorder<'_, S> {
    fn clone(&self) -> Self {
        Recorder {
            inner: Traced {
                inner: self.inner.inner.clone(),
                calls: Vec::new(),
            },
            shared: Rc::clone(&self.shared),
            place: self.place,
            limits: self.limits,
            parts: self.parts.clone(),
        }
    }
}

impl<S> fmt::Debug for Recorder<'_, S> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Recorder")
            .field("place", &self.place)
            .finish_non_exhaustive()
    }
}

impl<S: Solver> Solver for Recorder<'_, S> {
    fn minimize(
        &mut self,
        rows: &cpsat::Rows<'_>,
        objective: &cpsat::Objective<'_>,
        hint: &[i64],
        budget: f64,
        limits: cpsat::SolveLimits,
    ) -> Result<cpsat::Solution, cpsat::Fault> {
        let found = self.inner.minimize(rows, objective, hint, budget, limits);
        // A least of no terms asks only for a point: the metric's `anchored`
        // asks for one, where `minimum` asks the least of its terms, which
        // the lowering never asks of none (`Constraints::bound` asks it of
        // two variables).
        self.native_called(if objective.columns.is_empty() {
            NativeCall::Anchored
        } else {
            NativeCall::Minimum
        });
        found
    }

    fn solve(
        &mut self,
        rows: &cpsat::Rows<'_>,
        levels: &cpsat::Levels<'_>,
        budget: f64,
        limits: cpsat::SolveLimits,
    ) -> Result<cpsat::Solved, cpsat::Fault> {
        let found = self.inner.solve(rows, levels, budget, limits);
        self.native_called(NativeCall::Solve);
        found
    }

    fn narrow(
        &mut self,
        rows: &cpsat::Rows<'_>,
        budget: f64,
        limits: cpsat::SolveLimits,
    ) -> Result<cpsat::Conflict, cpsat::Fault> {
        let found = self.inner.narrow(rows, budget, limits);
        self.native_called(NativeCall::Narrow);
        found
    }

    fn narrow_by(
        &mut self,
        rows: &cpsat::Rows<'_>,
        parts: &cpsat::Parts<'_>,
        budget: f64,
        limits: cpsat::SolveLimits,
    ) -> Result<cpsat::Conflict, cpsat::Fault> {
        let found = self.inner.narrow_by(rows, parts, budget, limits);
        self.native_called(NativeCall::Narrow);
        found
    }

    fn limits(&self) -> Limits {
        self.limits
    }

    fn parts(&self) -> Option<Arc<Parts>> {
        self.parts.clone()
    }

    fn built(&mut self, built: &Model<'_>) {
        let place = {
            let mut shared = self.shared.borrow_mut();
            let place = shared.models;
            shared.models += 1;
            place
        };
        self.place = Some(place);
        self.event(model(built));
    }

    fn called(&mut self, call: &Called<'_>) {
        if let Some(place) = self.place {
            self.event(called(place, call));
        }
    }
}

/// A pass's `drawn` event: what it drew, each shape with its owner, in
/// their order (assembly's `realized`).
pub fn drawn(drawn: &[(String, Shape)]) -> trace::Event {
    let message = trace::Drawn {
        shapes: drawn
            .iter()
            .map(|(owner, shape)| trace::OwnedShape {
                owner: owner.clone(),
                layer: shape.layer.clone(),
                net: shape.net.clone(),
                x0: shape.rect.x0,
                y0: shape.rect.y0,
                x1: shape.rect.x1,
                y1: shape.rect.y1,
                ..Default::default()
            })
            .collect(),
        ..Default::default()
    };
    trace::Event {
        kind: Some(Kind::Drawn(Box::new(message))),
        ..Default::default()
    }
}

#[cfg(test)]
#[path = "traces_tests.rs"]
mod tests;
