// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The lowering's results as their messages, as the program writes them
//! (decisions/routing.md, "The lowering's requests and its
//! results, ... are messages ..."): a decision, a conflict, a room and what
//! a drawing drew, with its objective's levels, its passes' work and its
//! choices' values, a failure, and the limits that a result names, each
//! written as messages.py's
//! `message_of` and `failure_of` write it: every field, a mapping's entries
//! in its order, a set's members sorted as lowering.proto says, None as a
//! message or an optional field left unset, and a message that is present
//! though empty set all the same. An order, which a result holds as its
//! message, is written again of its fields alone, as graph_messages.py
//! writes one (`order_message`). The requests, which the caller's side
//! writes and the program only reads, have none here.
//!
//! A conflict's factor of more than `DIGITS` digits is refused, before it
//! is written in decimal, in the words of messages.py's: past CPython's
//! limit, `str()` would raise, and the decoding takes no more digits.

use std::sync::OnceLock;

use buffa::{EnumValue, MessageField};
use cell_rust_proto::ledare::{NamedCut as NamedCutMessage, Rect as RectMessage};
use circuit_rust_proto::ledare::port;
use conflicts::{Conflict, DIGITS, Held, Row, SiteConflict};
use failures::{
    By, ConstraintFailure, CornerKind, Failure, InvalidKind, Lacking, Lead, OpenChoices,
    RefusedKind, Unproven,
};
use graph_rust_proto::ledare::routing::{
    AccessBound as AccessBoundMessage, SpatialOrder, access_bound,
};
use lowering_rust_proto::ledare::lowering;
use num_bigint::{BigInt, BigUint};
use placed::Gap;
use results::{
    AccessBound, BoundSide, Choices, Clusters, Crossing, CutChoice, DecidedBounds, DecidedLevels,
    Decision, Discovery, Drawn, Kept, Objective, Room, RoomMode, RuledOut, RuledOutPair, SideTaken,
    Way, Work,
};
use shapes::{Edge, Shape};
use statements_rust_proto::ledare as statement_messages;
use statements_rust_proto::ledare::__buffa::oneof::statement::Kind as StatementKind;
use work::{Call, Limit, Limited, Pass, Spent};

/// The limits that a request's solves were held to as their message
/// (`limits_message`): the deterministic time that one solve may take,
/// `work`, the conflicts that one solve may take, `conflicts`, the
/// deterministic time that a metric's solves may take in all, `budget`, and
/// the CP-SAT workers for branching solves, `workers` (left unset, 0, for 1
/// worker, a build's), as the crate `metric`'s `Limits` holds them, which
/// this crate takes apart, as it links no OR-Tools.
pub fn limits_message(work: f64, conflicts: i64, budget: f64, workers: i32) -> lowering::Limits {
    lowering::Limits {
        work,
        conflicts,
        budget,
        workers: if workers > 1 { workers } else { 0 },
        ..Default::default()
    }
}

/// `side`, as a drawing reports it and a decision carries it, as its
/// message (`_side_message`).
fn side_message(side: &SideTaken) -> lowering::SideTaken {
    lowering::SideTaken {
        via: side.via.clone(),
        layer: side.layer.clone(),
        other: side.other.clone(),
        relation: relation_number(side.relation),
        shape: side.shape,
        ..Default::default()
    }
}

/// `decision` as its message, as messages.py's `_decision_message` wrote it.
pub fn decision_message(decision: &Decision) -> lowering::Decision {
    lowering::Decision {
        chosen: decision
            .chosen
            .iter()
            .map(|(choice, &option)| lowering::Chosen {
                choice: choice.clone(),
                option,
                ..Default::default()
            })
            .collect(),
        row_offsets: decision
            .row_offsets
            .iter()
            .map(|(row, &offset)| lowering::RowOffset {
                row: row.clone(),
                offset,
                ..Default::default()
            })
            .collect(),
        frame_offsets: decision
            .frame_offsets
            .iter()
            .map(|(frame, &offset)| lowering::FrameOffset {
                frame: frame.clone(),
                offset,
                ..Default::default()
            })
            .collect(),
        gaps: decision.gaps.clone(),
        orders: decision.orders.iter().map(order_message).collect(),
        apart: decision.apart.clone(),
        clusters: MessageField::some(clusters_message(&decision.clusters)),
        crossings: crossings_message(&decision.crossings),
        choices: decision.choices.iter().map(choice_message).collect(),
        targets: decision
            .targets
            .iter()
            .map(|(via, cuts)| lowering::Target {
                via: via.clone(),
                cuts: cuts.iter().cloned().collect(),
                ..Default::default()
            })
            .collect(),
        stated: decision.stated.iter().cloned().collect(),
        discovery: MessageField::some(discovery_message(&decision.discovery)),
        work: MessageField::some(work_message(&decision.work)),
        levels: MessageField::some(levels_message(&decision.levels)),
        bounds: MessageField::some(bounds_message(&decision.bounds)),
        sides: decision
            .sides
            .iter()
            .map(|d| lowering::SideDecided {
                side: MessageField::some(side_message(&d.side)),
                open: d.open,
                ..Default::default()
            })
            .collect(),
        point: decision
            .point
            .iter()
            .map(|(variable, &value)| lowering::Coordinate {
                variable: variable.clone(),
                value,
                ..Default::default()
            })
            .collect(),
        site_choices: site_choices_message(decision.site_choices.iter()),
        ..Default::default()
    }
}

/// Each site's chosen alternative, `(site, alternative)` in their order, as
/// its message (`SiteChoice`).
fn site_choices_message<'a>(
    choices: impl Iterator<Item = (&'a String, &'a String)>,
) -> Vec<lowering::SiteChoice> {
    choices
        .map(|(site, alternative)| lowering::SiteChoice {
            site: site.clone(),
            alternative: alternative.clone(),
            ..Default::default()
        })
        .collect()
}

/// The bounds that a decide pass read, which its decision carries, as their
/// message (`_bounds_message`).
fn bounds_message(bounds: &DecidedBounds) -> lowering::DecidedBounds {
    lowering::DecidedBounds {
        landings: bounds
            .landings
            .iter()
            .map(|b| lowering::LandingBound {
                bound: MessageField::some(access_bound_message(&b.bound)),
                row: b.row.clone(),
                row_offset: b.row_offset,
                frame: b.frame.clone(),
                frame_offset: b.frame_offset,
                ..Default::default()
            })
            .collect(),
        rooms: bounds
            .rooms
            .iter()
            .map(|(owner, s)| lowering::Owned {
                owner: owner.clone(),
                shape: MessageField::some(shape_message(s)),
                ..Default::default()
            })
            .collect(),
        ..Default::default()
    }
}

/// A pass by its number (`_PASSES`).
fn pass_number(pass: Pass) -> EnumValue<lowering::Pass> {
    EnumValue::from(match pass {
        Pass::SingleCut => lowering::Pass::SINGLE_CUT,
        Pass::Decide => lowering::Pass::DECIDE,
        Pass::Draw => lowering::Pass::DRAW,
        Pass::Room => lowering::Pass::ROOM,
    })
}

/// A kind of native call by its number (`_CALLS`).
fn call_number(call: Call) -> EnumValue<lowering::spent::Call> {
    use lowering::spent::Call as C;
    EnumValue::from(match call {
        Call::Solve => C::SOLVE,
        Call::Minimum => C::MINIMUM,
        Call::Anchored => C::ANCHORED,
        Call::Narrow => C::NARROW,
    })
}

/// What each kind of call spent as its message, in its order.
fn spent_message(spent: &[Spent]) -> Vec<lowering::Spent> {
    spent
        .iter()
        .map(|s| lowering::Spent {
            call: call_number(s.call),
            calls: s.calls,
            units: s.units,
            ..Default::default()
        })
        .collect()
}

/// A request's work as its message (`_work_message`): each pass in its
/// order, each kind of call in its, and the units as they were added.
fn work_message(work: &Work) -> lowering::Work {
    lowering::Work {
        passes: work
            .passes
            .iter()
            .map(|p| lowering::PassWork {
                r#pass: pass_number(p.pass),
                spent: spent_message(&p.spent),
                units: p.units,
                ..Default::default()
            })
            .collect(),
        units: work.units,
        ..Default::default()
    }
}

/// The objective's levels as their message (`_objective_message`), a span
/// that is None left unset.
fn objective_message(objective: &Objective) -> lowering::Objective {
    lowering::Objective {
        connections_by_one_cut: objective.connections_by_one_cut,
        line_ends: objective.line_ends,
        box_height: objective.box_height,
        box_width: objective.box_width,
        wire_length: objective.wire_length,
        bounded_edges: objective.bounded_edges,
        choices_not_preferred: objective.choices_not_preferred,
        rows_between: objective.rows_between.clone(),
        ..Default::default()
    }
}

/// A decide pass's levels of the objective as their message
/// (`_levels_message`).
fn levels_message(levels: &DecidedLevels) -> lowering::DecidedLevels {
    lowering::DecidedLevels {
        wire_length: levels.wire_length,
        bounded_edges: levels.bounded_edges,
        ..Default::default()
    }
}

/// `conflict` as its message (`_conflict_message`), or the words in which
/// messages.py refuses a factor of more than `DIGITS` digits.
pub fn conflict_message(conflict: &Conflict) -> Result<lowering::Conflict, String> {
    let factors = match &conflict.factors {
        Some(factors) => MessageField::some(lowering::Factors {
            factors: factors
                .iter()
                .enumerate()
                .map(|(i, f)| factor_text(f, i))
                .collect::<Result<Vec<String>, String>>()?,
            ..Default::default()
        }),
        None => MessageField::none(),
    };
    Ok(lowering::Conflict {
        rows: conflict.rows.iter().map(row_message).collect(),
        grid: conflict.grid,
        factors,
        of: conflict.of,
        stopped: conflict.stopped.clone(),
        off_grid: conflict.off_grid,
        chooses: conflict.chooses,
        parts: conflict
            .parts
            .iter()
            .map(|kept| lowering::KeptParts {
                kept: kept.kept.clone(),
                needed: kept.needed,
                ..Default::default()
            })
            .collect(),
        sites: match &conflict.sites {
            Some(sites) => MessageField::some(site_conflict_message(sites)?),
            None => MessageField::none(),
        },
        ..Default::default()
    })
}

/// The sites that a conflict implicates as their message, each
/// alternative's conflict as `conflict_message` writes it.
fn site_conflict_message(sites: &SiteConflict) -> Result<lowering::SiteConflict, String> {
    Ok(lowering::SiteConflict {
        site: sites.site.clone(),
        sites: sites.sites.clone(),
        alternatives: sites
            .alternatives
            .iter()
            .map(|a| {
                Ok(lowering::AlternativeConflict {
                    alternative: a.alternative.clone(),
                    excluded: a.excluded.clone(),
                    conflict: match &a.conflict {
                        Some(c) => MessageField::some(conflict_message(c)?),
                        None => MessageField::none(),
                    },
                    ..Default::default()
                })
            })
            .collect::<Result<Vec<_>, String>>()?,
        ..Default::default()
    })
}

/// A factor in decimal, as `str` writes it, refused, before it is written,
/// where it has more than `DIGITS` digits, its magnitude at least
/// 10^`DIGITS` (`_factor_text`), so that no factor's decimal is made only
/// to be refused.
fn factor_text(factor: &BigInt, i: usize) -> Result<String, String> {
    static PAST: OnceLock<BigUint> = OnceLock::new();
    let past = PAST.get_or_init(|| BigUint::from(10u32).pow(DIGITS as u32));
    if factor.magnitude() >= past {
        return Err(format!(
            "a conflict's factor {i}: more than the {DIGITS} digits that a factor may have"
        ));
    }
    Ok(factor.to_string())
}

/// `room` as its message (`_room_message`), or the refusal of its
/// conflict's factor.
pub fn room_message(room: &Room) -> Result<lowering::Room, String> {
    Ok(lowering::Room {
        gaps: match &room.gaps {
            Some(gaps) => MessageField::some(lowering::RowGaps {
                gaps: gaps
                    .iter()
                    .map(|g| lowering::RowGap {
                        upper: g.upper.clone(),
                        lower: g.lower.clone(),
                        placed: g.placed,
                        least: g.least,
                        free: g.free,
                        frame: g.frame.clone(),
                        ..Default::default()
                    })
                    .collect(),
                ..Default::default()
            }),
            None => MessageField::none(),
        },
        of: room.of.clone(),
        conflict: match &room.conflict {
            Some(conflict) => MessageField::some(conflict_message(conflict)?),
            None => MessageField::none(),
        },
        frames: room
            .frames
            .iter()
            .map(|g| lowering::FrameGap {
                left: g.left.clone(),
                right: g.right.clone(),
                placed: g.placed,
                least: g.least,
                free: g.free,
                ..Default::default()
            })
            .collect(),
        framed: room.framed,
        undetermined: match &room.undetermined {
            Some(u) => MessageField::some(lowering::Undetermined {
                unanchored: match &u.names {
                    Some(names) => MessageField::some(names_message(names)),
                    None => MessageField::none(),
                },
                ..Default::default()
            }),
            None => MessageField::none(),
        },
        ..Default::default()
    })
}

/// What a drawing drew as its message (`_drawn_message`).
pub fn drawn_message(drawn: &Drawn) -> lowering::Drawn {
    lowering::Drawn {
        points: drawn
            .points
            .iter()
            .map(|(name, x, y)| lowering::DrawnPoint {
                name: name.clone(),
                x: *x,
                y: *y,
                ..Default::default()
            })
            .collect(),
        shapes: drawn
            .shapes
            .iter()
            .map(|(owner, s)| lowering::Owned {
                owner: owner.clone(),
                shape: MessageField::some(shape_message(s)),
                ..Default::default()
            })
            .collect(),
        end_rooms: drawn
            .end_rooms
            .iter()
            .map(|(owner, s)| lowering::Owned {
                owner: owner.clone(),
                shape: MessageField::some(shape_message(s)),
                ..Default::default()
            })
            .collect(),
        constraints: drawn.constraints,
        runs: drawn
            .runs
            .iter()
            .map(|(name, segments)| lowering::Run {
                name: name.clone(),
                segments: segments.clone(),
                ..Default::default()
            })
            .collect(),
        access_bounds: drawn
            .access_bounds
            .iter()
            .map(access_bound_message)
            .collect(),
        orders: drawn.orders.iter().map(order_message).collect(),
        pins: drawn
            .pins
            .iter()
            .map(|(net, s)| lowering::NetShape {
                net: net.clone(),
                shape: MessageField::some(shape_message(s)),
                ..Default::default()
            })
            .collect(),
        to_edges: drawn
            .to_edges
            .iter()
            .map(|(segment, side, s)| lowering::ToEdge {
                segment: segment.clone(),
                side: edge_number(*side),
                shape: MessageField::some(shape_message(s)),
                ..Default::default()
            })
            .collect(),
        meeting: drawn
            .meeting
            .iter()
            .map(|(side, s, exported)| lowering::Meeting {
                side: edge_number(*side),
                shape: MessageField::some(shape_message(s)),
                unexported: !*exported,
                ..Default::default()
            })
            .collect(),
        kept: drawn.kept.iter().map(kept_message).collect(),
        cuts_kept: drawn
            .cuts_kept
            .iter()
            .map(|(choice, why)| lowering::CutKept {
                choice: choice.clone(),
                why: why.clone(),
                ..Default::default()
            })
            .collect(),
        vias_found: drawn.vias_found.iter().cloned().collect(),
        named_cuts: drawn
            .named_cuts
            .iter()
            .map(|c| NamedCutMessage {
                via: c.via.clone(),
                cut: MessageField::some(shape_message(&c.cut)),
                ..Default::default()
            })
            .collect(),
        single_vias: drawn
            .single_vias
            .iter()
            .map(|c| NamedCutMessage {
                via: c.via.clone(),
                cut: MessageField::some(shape_message(&c.cut)),
                ..Default::default()
            })
            .collect(),
        orders_found: drawn.orders_found.iter().map(ordered_message).collect(),
        discovery: MessageField::some(discovery_message(&drawn.discovery)),
        objective: MessageField::some(objective_message(&drawn.objective)),
        decided: match &drawn.decided {
            Some(levels) => MessageField::some(levels_message(levels)),
            None => MessageField::none(),
        },
        decided_points: drawn
            .decided_points
            .iter()
            .map(|(name, x, y)| lowering::DrawnPoint {
                name: name.clone(),
                x: *x,
                y: *y,
                ..Default::default()
            })
            .collect(),
        work: MessageField::some(work_message(&drawn.work)),
        choices: MessageField::some(choices_message(&drawn.choices)),
        ..Default::default()
    }
}

/// A drawing's choices' values as their message (`_choices_message`): each
/// room's vias in its order, each via's cuts sorted, each order as `order`
/// states it, each side's relation as an order's statement numbers it, and
/// each gap's statement as the rows' message holds one. The drawing program
/// writes a result's choices so, as the Python's `Layout` holds their
/// values (draw/lowering.rs).
pub fn choices_message(choices: &Choices) -> lowering::Choices {
    use lowering::room_taken::Mode as M;
    lowering::Choices {
        rooms: choices
            .rooms
            .iter()
            .map(|r| lowering::RoomTaken {
                choice: r.choice.clone(),
                vias: r
                    .vias
                    .iter()
                    .map(|v| lowering::RoomVia {
                        via: v.via.clone(),
                        net: v.net.clone(),
                        cuts: v.cuts.iter().cloned().collect(),
                        ..Default::default()
                    })
                    .collect(),
                way: way_number(r.way),
                mode: EnumValue::from(match r.mode {
                    RoomMode::Auto => M::AUTO,
                    RoomMode::Stated => M::STATED,
                }),
                stated: r.stated,
                free: r.free.clone(),
                ..Default::default()
            })
            .collect(),
        orders: choices
            .orders
            .iter()
            .map(|o| lowering::OrderTaken {
                order: MessageField::some(ordered_fields(&o.order)),
                open: o.open,
                stated: o.stated,
                ..Default::default()
            })
            .collect(),
        sides: choices.sides.iter().map(side_message).collect(),
        gaps: choices
            .gaps
            .iter()
            .map(|g| lowering::GapTaken {
                upper: g.upper.clone(),
                lower: g.lower.clone(),
                frame: g.frame.clone(),
                nm: g.nm,
                stated: MessageField::some(gap_message(g.stated)),
                ..Default::default()
            })
            .collect(),
        frame_gaps: choices
            .frame_gaps
            .iter()
            .map(|g| lowering::FrameGapTaken {
                left: g.left.clone(),
                right: g.right.clone(),
                nm: g.nm,
                stated: MessageField::some(gap_message(g.stated)),
                ..Default::default()
            })
            .collect(),
        sites: site_choices_message(choices.sites.iter().map(|(s, a)| (s, a))),
        ..Default::default()
    }
}

/// A gap as the rows' message holds it (rows_messages.py's `gap_message`):
/// pinned at `nm`, or at least `at_least`.
fn gap_message(gap: Gap) -> placed_rust_proto::ledare::rows::Gap {
    use placed_rust_proto::ledare::rows::__buffa::oneof::gap::Gap as G;
    placed_rust_proto::ledare::rows::Gap {
        gap: Some(match gap {
            Gap::Pinned(nm) => G::Nm(nm),
            Gap::AtLeast(nm) => G::AtLeast(nm),
        }),
        ..Default::default()
    }
}

/// `failure` as its message (`failure_of`), or the refusal of its
/// conflict's factor.
pub fn failure_message(failure: &Failure) -> Result<lowering::Failure, String> {
    use lowering::__buffa::oneof::failure::Failure as F;
    use lowering::{invalid, refused};
    let which = match failure {
        Failure::Constraint(c) => F::Conflict(Box::new(constraint_message(c)?)),
        Failure::Unanchored(names) => F::Unanchored(Box::new(lowering::Unanchored {
            names: names.clone(),
            points: names
                .iter()
                .map(|n| {
                    let (point, axis) = conflicts::point_of(n);
                    lowering::Point {
                        point: point.to_string(),
                        axis: axis_number(axis),
                        ..Default::default()
                    }
                })
                .collect(),
            ..Default::default()
        })),
        Failure::BoxDependent(names) => F::BoxDependent(Box::new(names_message(names))),
        Failure::Unproven(u) => F::Unproven(Box::new(unproven_message(u))),
        Failure::WorkLimit {
            pass,
            limited,
            open,
        } => F::WorkLimit(Box::new(work_limit_message(*pass, limited, open.as_ref()))),
        Failure::Refused { kind, text } => F::Refused(Box::new(lowering::Refused {
            kind: EnumValue::from(match kind {
                RefusedKind::Request => refused::Kind::REQUEST,
                RefusedKind::Geometry => refused::Kind::GEOMETRY,
                RefusedKind::Fault => refused::Kind::FAULT,
            }),
            text: text.clone(),
            ..Default::default()
        })),
        Failure::Invalid { kind, text } => F::Invalid(Box::new(lowering::Invalid {
            kind: EnumValue::from(match kind {
                InvalidKind::CellError => invalid::Kind::CELL_ERROR,
                InvalidKind::TechError => invalid::Kind::TECH_ERROR,
            }),
            text: text.clone(),
            ..Default::default()
        })),
    };
    Ok(lowering::Failure {
        failure: Some(which),
        ..Default::default()
    })
}

/// A work limit as its message (`_work_limit_message`): whether it is the
/// budget's, of the limit that it met, which it holds beside it; what met
/// it; the limit, in its field of the oneof; the pass; what the calls
/// spent, in its order; and what the pass left open, where it holds it.
fn work_limit_message(
    pass: Pass,
    limited: &Limited,
    open: Option<&OpenChoices>,
) -> lowering::WorkLimit {
    use lowering::__buffa::oneof::work_limit::Limit as L;
    lowering::WorkLimit {
        out_of_budget: limited.out_of_budget(),
        what: limited.what.clone(),
        limit: Some(match limited.limit {
            Limit::Work(units) => L::Work(units),
            Limit::Conflicts(conflicts) => L::Conflicts(conflicts),
            Limit::Budget(units) => L::Budget(units),
        }),
        r#pass: pass_number(pass),
        spent: spent_message(&limited.spent),
        open: open.map_or_else(MessageField::none, |o| {
            MessageField::some(open_choices_message(o))
        }),
        ..Default::default()
    }
}

/// What a pass left open as its message (`_open_choices_message`): each
/// field as the record holds it, a kind by its word.
fn open_choices_message(open: &OpenChoices) -> lowering::OpenChoices {
    lowering::OpenChoices {
        rooms: open.rooms.clone(),
        order_kinds: open
            .order_kinds
            .iter()
            .map(|g| lowering::OrderKinds {
                first: g.first.name().into(),
                second: g.second.name().into(),
                pairs: g.pairs,
                relations: g.relations,
                ..Default::default()
            })
            .collect(),
        pairs: open
            .pairs
            .iter()
            .map(|p| lowering::OpenPair {
                items: p.items.clone(),
                relations: p.relations,
                ..Default::default()
            })
            .collect(),
        row_gaps: open.row_gaps,
        frame_gaps: open.frame_gaps,
        pad_sides: open.pad_sides,
        frame_sides: open.frame_sides,
        same_metal: open.same_metal,
        latch_up_steps: open.latch_up_steps,
        site_rects: open.site_rects,
        ..Default::default()
    }
}

/// A ConstraintError as its message (`_constraint_failure_message`).
fn constraint_message(c: &ConstraintFailure) -> Result<lowering::ConstraintFailure, String> {
    use lowering::constraint_failure::{Held as H, Lead as L};
    Ok(lowering::ConstraintFailure {
        held: c.held.map(|held| {
            EnumValue::from(match held {
                Held::Unheld => H::UNHELD,
                Held::ReflectionGrid => H::REFLECTION_GRID,
                Held::OwnImage => H::OWN_IMAGE,
                Held::OffGrid => H::OFF_GRID,
                Held::NotWhere => H::NOT_WHERE,
                Held::RunCycle => H::RUN_CYCLE,
            })
        }),
        conflict: match &c.conflict {
            Some(conflict) => MessageField::some(conflict_message(conflict)?),
            None => MessageField::none(),
        },
        reason: c.reason.clone(),
        lead: EnumValue::from(match c.lead {
            Lead::Conflict => L::CONFLICT,
            Lead::Rows => L::ROWS,
            Lead::Frames => L::FRAMES,
        }),
        notes: c.notes.clone(),
        orders: c.orders.iter().map(order_message).collect(),
        crossings: match &c.crossings {
            Some(crossings) => MessageField::some(lowering::Crossings {
                crossings: crossings_message(crossings),
                ..Default::default()
            }),
            None => MessageField::none(),
        },
        ..Default::default()
    })
}

/// An Unproven as its message (`_unproven_message`).
fn unproven_message(u: &Unproven) -> lowering::Unproven {
    use lowering::__buffa::oneof::unproven::Lacking as K;
    use lowering::{corner, unseparated};
    let lacking = match &u.lacking {
        Lacking::Corner(c) => K::Corner(Box::new(lowering::Corner {
            first: c.first.clone(),
            second: c.second.clone(),
            layer: c.layer.clone(),
            net: c.net.clone(),
            distance: c.distance,
            kind: EnumValue::from(match c.kind {
                CornerKind::Width => corner::Kind::WIDTH,
                CornerKind::Space => corner::Kind::SPACE,
            }),
            figure: c.figure,
            ..Default::default()
        })),
        Lacking::Unfilled(f) => K::Unfilled(Box::new(lowering::Unfilled {
            first: f.first.clone(),
            first_net: f.first_net.clone(),
            second: f.second.clone(),
            second_net: f.second_net.clone(),
            layer: f.layer.clone(),
            gap: f.gap,
            space: f.space,
            fill: f.fill,
            across: f.across,
            least: f.least,
            ..Default::default()
        })),
        Lacking::Unseparated(x) => K::Unseparated(Box::new(lowering::Unseparated {
            first: x.first.clone(),
            first_layer: x.first_layer.clone(),
            first_net: x.first_net.clone(),
            second: x.second.clone(),
            second_layer: x.second_layer.clone(),
            second_net: x.second_net.clone(),
            by: EnumValue::from(match x.by {
                By::None => unseparated::By::BY_NONE,
                By::TopPlate => unseparated::By::TOP_PLATE,
                By::BottomPlate => unseparated::By::BOTTOM_PLATE,
                By::Spacing => unseparated::By::SPACING,
                By::Array => unseparated::By::ARRAY,
            }),
            gap: x.gap,
            statement: x.statement.clone(),
            one_net: x.one_net,
            ..Default::default()
        })),
    };
    lowering::Unproven {
        lacks: u
            .lacks
            .iter()
            .map(|k| lowering::Lack {
                first: k.first.clone(),
                first_layer: k.first_layer.clone(),
                second: k.second.clone(),
                second_layer: k.second_layer.clone(),
                first_fill: k.first_fill.clone(),
                second_fill: k.second_fill.clone(),
                ruled_out: k.ruled_out,
                unseparated: k.unseparated,
                ..Default::default()
            })
            .collect(),
        others: u.others,
        lacking: Some(lacking),
        ruled_out: match &u.ruled_out {
            Some(r) => MessageField::some(ruled_out_message(r)),
            None => MessageField::none(),
        },
        ..Default::default()
    }
}

fn names_message(names: &[String]) -> lowering::Names {
    lowering::Names {
        names: names.to_vec(),
        ..Default::default()
    }
}

/// A row of a conflict as its message (`_row_message`), with the axis and
/// the edge of each term's variable, which its terms give.
fn row_message(row: &Row) -> lowering::ConflictRow {
    use lowering::conflict_row::Edge as E;
    lowering::ConflictRow {
        terms: row
            .terms
            .iter()
            .map(|(variable, coefficient)| lowering::Term {
                variable: variable.clone(),
                coefficient: *coefficient,
                ..Default::default()
            })
            .collect(),
        lower: row.lower,
        upper: row.upper,
        reason: row.reason.clone(),
        names: row.names.clone(),
        unit: row.unit.clone(),
        source: row.source.clone(),
        axes: row.axes().into_iter().map(axis_number).collect(),
        edges: row
            .edges()
            .into_iter()
            .map(|edge| {
                EnumValue::from(match edge {
                    "top" => E::TOP,
                    "bottom" => E::BOTTOM,
                    "left" => E::LEFT,
                    "right" => E::RIGHT,
                    _ => E::EDGE_NONE,
                })
            })
            .collect(),
        ..Default::default()
    }
}

/// The axis of a point's coordinate, "" for none (`_AXES`).
fn axis_number(axis: &str) -> EnumValue<lowering::conflict_row::Axis> {
    use lowering::conflict_row::Axis as A;
    EnumValue::from(match axis {
        "x" => A::X,
        "y" => A::Y,
        _ => A::AXIS_NONE,
    })
}

/// A decision's or a failure's crossings, sorted (`_crossings_message`):
/// a set's order is `_crossing_key`'s, their fields' in turn.
fn crossings_message<'a>(
    crossings: impl IntoIterator<Item = &'a Crossing>,
) -> Vec<lowering::Crossing> {
    let mut sorted: Vec<&Crossing> = crossings.into_iter().collect();
    sorted.sort();
    sorted
        .into_iter()
        .map(|c| lowering::Crossing {
            owner: c.owner.clone(),
            layer: c.layer.clone(),
            band: MessageField::some(lowering::Band {
                statement: c.band.statement.clone(),
                row: c.band.row.clone(),
                // Of 64 bits: a message that would take a band past them is
                // refused before it is made (`results::band_unheld`).
                y0: i64::try_from(c.band.y0).expect("a band of 64 bits, as refused past them"),
                y1: i64::try_from(c.band.y1).expect("a band of 64 bits, as refused past them"),
                frame: c.band.frame.clone(),
                ..Default::default()
            }),
            ..Default::default()
        })
        .collect()
}

/// The arrays' rule as its message (`_clusters_message`): its pairs by
/// layer and vias sorted, its gaps in their order, its tight vias sorted
/// and what it holds before, in its order, its holders sorted.
fn clusters_message(clusters: &Clusters) -> lowering::Clusters {
    lowering::Clusters {
        pairs: clusters
            .pairs
            .iter()
            .map(|(layer, vias)| lowering::ClusterPair {
                layer: layer.clone(),
                vias: vias.iter().cloned().collect(),
                ..Default::default()
            })
            .collect(),
        gaps: clusters
            .gaps
            .iter()
            .map(|(layer, &(space, past))| lowering::LayerGap {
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
            .map(|(via, layer)| lowering::ViaLayer {
                via: via.clone(),
                layer: layer.clone(),
                ..Default::default()
            })
            .collect(),
        before: clusters
            .before
            .iter()
            .map(|((via, layer), b)| lowering::HeldBefore {
                via: via.clone(),
                layer: layer.clone(),
                holders: b.holders.iter().cloned().collect(),
                crowded: b.crowded,
                ..Default::default()
            })
            .collect(),
        ..Default::default()
    }
}

/// A choice of cuts as its message (`_choice_message`): its members' cuts
/// sorted, and the ways that its options leave out by their numbers.
fn choice_message(choice: &CutChoice) -> lowering::CutChoice {
    let mut left_out: Vec<EnumValue<lowering::cut_choice::Way>> =
        choice.left_out.iter().map(|&w| way_number(w)).collect();
    left_out.sort_by_key(EnumValue::to_i32);
    lowering::CutChoice {
        name: choice.name.clone(),
        members: choice
            .members
            .iter()
            .map(|(via, cuts)| lowering::Member {
                via: via.clone(),
                cuts: cuts.iter().cloned().collect(),
                ..Default::default()
            })
            .collect(),
        options: choice
            .options
            .iter()
            .map(|option| lowering::CutOption {
                ways: option
                    .iter()
                    .map(|(cut, way)| lowering::CutWay {
                        cut: cut.clone(),
                        way: way_number(*way),
                        ..Default::default()
                    })
                    .collect(),
                ..Default::default()
            })
            .collect(),
        axis: choice.axis.clone(),
        line: choice.line.clone(),
        left_out,
        free: choice.free.clone(),
        ..Default::default()
    }
}

/// A way of a via's cuts by its number (`_WAYS`, `_CHOSEN`).
fn way_number(way: Way) -> EnumValue<lowering::cut_choice::Way> {
    use lowering::cut_choice::Way as W;
    EnumValue::from(match way {
        Way::X => W::X,
        Way::Y => W::Y,
        Way::One => W::ONE_CUT,
    })
}

/// What a lowering's discovery found as its message
/// (`_discovery_message`): each pass's selection and candidates where it
/// has them, a pass of neither an empty message.
fn discovery_message(discovery: &Discovery) -> lowering::Discovery {
    lowering::Discovery {
        groups: discovery
            .groups
            .iter()
            .map(|vias| lowering::Group {
                vias: vias.clone(),
                ..Default::default()
            })
            .collect(),
        passes: discovery
            .passes
            .iter()
            .map(|found| lowering::Found {
                clusters: match &found.clusters {
                    Some(c) => MessageField::some(clusters_message(c)),
                    None => MessageField::none(),
                },
                candidates: match &found.candidates {
                    Some(c) => MessageField::some(lowering::Candidates {
                        forced: c.forced.iter().map(order_message).collect(),
                        pairs: c
                            .pairs
                            .iter()
                            .map(|relations| lowering::Relations {
                                relations: relations.iter().map(order_message).collect(),
                                ..Default::default()
                            })
                            .collect(),
                        ruled_out: c.ruled_out.iter().map(ruled_out_pair_message).collect(),
                        ..Default::default()
                    }),
                    None => MessageField::none(),
                },
                r#pass: pass_number(found.pass),
                ..Default::default()
            })
            .collect(),
        ..Default::default()
    }
}

/// A pair whose every relation the differences ruled out as the candidates
/// report it, as its message (`_ruled_out_pair_message`).
fn ruled_out_pair_message(r: &RuledOutPair) -> lowering::RuledOutPair {
    lowering::RuledOutPair {
        items: r.items.clone(),
        relations: r.relations.iter().map(order_message).collect(),
        ..Default::default()
    }
}

/// A pair whose every relation the differences ruled out, with the rows
/// that rule out each, as its message (`_ruled_out_message`): each relation's conflict's factors are those
/// that the lowering made, each 1, or that the decoding of a failure held
/// to `DIGITS` digits, so that `conflict_message` refuses none of them.
pub fn ruled_out_message(r: &RuledOut) -> lowering::RuledOut {
    lowering::RuledOut {
        items: r.items.clone(),
        relations: r
            .relations
            .iter()
            .map(|ruled| lowering::Ruled {
                order: MessageField::some(order_message(&ruled.order)),
                conflict: MessageField::some(
                    conflict_message(&ruled.conflict)
                        .expect("a ruled-out relation's factors of at most DIGITS digits"),
                ),
                ..Default::default()
            })
            .collect(),
        ..Default::default()
    }
}

/// An order written again of its fields alone, as graph_messages.py writes
/// the order that it reads (`order_message` of `order_of_message`).
fn order_message(order: &SpatialOrder) -> SpatialOrder {
    SpatialOrder {
        direction: order.direction,
        items: order.items.clone(),
        name: order.name.clone(),
        layers: order.layers.clone(),
        own: order.own,
        label: order.label.clone(),
        meets: order.meets,
        ..Default::default()
    }
}

/// A shape as cell.proto's `Shape`, with its source (rows_messages.py's
/// `shape_message`).
fn shape_message(s: &Shape) -> cell_rust_proto::ledare::Shape {
    cell_rust_proto::ledare::Shape {
        layer: s.layer.clone(),
        net: s.net.clone(),
        rect: MessageField::some(RectMessage {
            x0: s.rect.x0,
            y0: s.rect.y0,
            x1: s.rect.x1,
            y1: s.rect.y1,
            ..Default::default()
        }),
        source: EnumValue::from(s.source),
        relaxed_strip: s.relaxed_strip,
        ..Default::default()
    }
}

/// An access's bound as its message (graph_messages.py's
/// `access_bound_message`).
fn access_bound_message(bound: &AccessBound) -> AccessBoundMessage {
    AccessBoundMessage {
        access: bound.access.clone(),
        obstacle: MessageField::some(shape_message(&bound.obstacle)),
        side: EnumValue::from(match bound.side {
            BoundSide::Above => access_bound::Side::ABOVE,
            BoundSide::Below => access_bound::Side::BELOW,
            BoundSide::Left => access_bound::Side::LEFT,
            BoundSide::Right => access_bound::Side::RIGHT,
        }),
        limit: bound.limit,
        ..Default::default()
    }
}

/// The cell's edge by its number, a port's (`_SIDES`).
fn edge_number(edge: Edge) -> EnumValue<port::Edge> {
    EnumValue::from(match edge {
        Edge::Top => port::Edge::TOP,
        Edge::Bottom => port::Edge::BOTTOM,
        Edge::Left => port::Edge::LEFT,
        Edge::Right => port::Edge::RIGHT,
    })
}

/// A kept statement as its message (statements_messages.py's
/// `message_of`).
fn kept_message(kept: &Kept) -> statement_messages::Statement {
    use statement_messages::same_metal::Coverage as C;
    let kind = match kept {
        Kept::Spaced(s) => StatementKind::Spaced(Box::new(statement_messages::Spaced {
            a: s.a.clone(),
            b: s.b.clone(),
            times: s.times,
            ..Default::default()
        })),
        Kept::Widened(w) => StatementKind::Widened(Box::new(statement_messages::Widened {
            nets: w.nets.clone(),
            nm: w.nm,
            layers: w.layers.clone(),
            ..Default::default()
        })),
        Kept::SameMetal(m) => StatementKind::SameMetal(Box::new(statement_messages::SameMetal {
            members: m.members.clone(),
            coverage: EnumValue::from(match m.coverage {
                statements::Coverage::Nothing => C::NONE,
                statements::Coverage::Equal => C::EQUAL,
            }),
            ..Default::default()
        })),
    };
    statement_messages::Statement {
        kind: Some(kind),
        ..Default::default()
    }
}

/// An order found as its statement's message.
fn ordered_message(o: &statements::Ordered) -> statement_messages::Statement {
    statement_messages::Statement {
        kind: Some(StatementKind::Ordered(Box::new(ordered_fields(o)))),
        ..Default::default()
    }
}

/// An order as its statement's message holds its fields
/// (statements.proto's `Ordered`), which `ordered_message` wraps.
fn ordered_fields(o: &statements::Ordered) -> statement_messages::Ordered {
    statement_messages::Ordered {
        first: o.first.clone(),
        second: o.second.clone(),
        relation: relation_number(o.relation),
        layers: o.layers.clone(),
        ..Default::default()
    }
}

/// An order's relation as its statement's message numbers it, which an
/// order and a pad's side hold (`ordered_fields`, `choices_message`).
fn relation_number(
    relation: statements::Relation,
) -> EnumValue<statement_messages::ordered::Relation> {
    use statement_messages::ordered::Relation as R;
    EnumValue::from(match relation {
        statements::Relation::LeftOf => R::LEFT_OF,
        statements::Relation::RightOf => R::RIGHT_OF,
        statements::Relation::Below => R::BELOW,
        statements::Relation::Above => R::ABOVE,
    })
}

#[cfg(test)]
#[path = "encoding_tests.rs"]
mod tests;
