// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! What Stick's expansion holds of a landing that a script names, checked
//! where the script names it: two terminals that share one landing face
//! each other, as the expansion shares the upper one's via
//! (expansion/run.rs, `shared`), at the call of `access`, and so do two
//! that a reach joins on one via, at the call of `reach`; and once the
//! script has run, the track that a landing between two vias stands on, a
//! straight run of its bottom metal that joins them, by the lowering's own
//! rules, which it shares with the lowering in the crate `straight_runs`,
//! each failure at the call that made the landing. An access's envelope
//! shares its landing's track where the lowering's solve finds their
//! heights equal (graph_rows.rs, `access_lane`), which no rule apart from
//! the solve decides, so the lowering's refusal of it stands.

use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

use graph_rust_proto::ledare::routing::{Segment, node};
use placed_rust_proto::ledare::rows::contact::Kind as ContactKind;
use procedural_host::{Call, Diagnostic};

use crate::host::Inputs;
use crate::recorder::{Placed, Recorder};
use crate::stating::thing_nets;
use crate::things::{Kind, On, Routing, Thing, Way};

/// The kind and the row of the rows' contact `source` of `placed`: a
/// transistor's contact or gate strap, else None.
fn contact_of<'p>(placed: &'p Placed, source: &str) -> Option<(ContactKind, &'p str)> {
    placed.rows.rows.iter().find_map(|row| {
        let contact = row.contacts.iter().find(|c| c.name == source)?;
        match contact.kind.as_known() {
            Some(kind @ (ContactKind::SD | ContactKind::GATE)) => Some((kind, row.name.as_str())),
            _ => None,
        }
    })
}

/// Why `terminal`, leaving it on `side`, and `other`, leaving it on
/// `other_side`, don't face each other as two rows' joins that a via
/// joins do, where `placed` places them (`facing`): one a contact, or a
/// gate strap, of a row, escaping up, and the other one of the same kind
/// and net of another row, escaping down, above it; and where `overlap`,
/// their windows overlapping across x, as Stick's expansion shares a via.
fn facing(
    placed: &Placed,
    (terminal, side): (&Thing, Way),
    (other, other_side): (&Thing, Way),
    overlap: bool,
) -> Option<String> {
    let (Kind::Terminal(this), Kind::Terminal(that)) = (&terminal.kind, &other.kind) else {
        return None;
    };
    let (Some((kind, row)), Some((other_kind, other_row))) = (
        contact_of(placed, &this.source),
        contact_of(placed, &that.source),
    ) else {
        return Some(format!(
            "`{}` and `{}` aren't both a row's contacts or gate straps",
            terminal.name, other.name
        ));
    };
    if kind != other_kind {
        return Some(format!(
            "`{}` is a {} and `{}` a {}",
            terminal.name,
            words(kind),
            other.name,
            words(other_kind)
        ));
    }
    if this.net != that.net {
        return Some(format!(
            "`{}` is on {:?} and `{}` on {:?}",
            terminal.name, this.net, other.name, that.net
        ));
    }
    if side == other_side {
        return Some(format!("both escape {}", side.word()));
    }
    if row == other_row {
        return Some(format!("both stand in the row `{row}`"));
    }
    let (upper, lower) = if side == Way::Down {
        (&this.rect, &that.rect)
    } else {
        (&that.rect, &this.rect)
    };
    if upper.y0 < lower.y1 {
        return Some(
            "the one that escapes down doesn't stand above the one that escapes up".to_string(),
        );
    }
    if overlap && !(upper.x0 < lower.x1 && lower.x0 < upper.x1) {
        return Some("their windows don't overlap across x".to_string());
    }
    None
}

/// The accesses of `routing` that land on `landing`, and the reach that
/// does, if one does.
fn landed(routing: &Routing, landing: &Thing) -> (Vec<Arc<Thing>>, Option<Arc<Thing>>) {
    let on = |t: &Arc<Thing>| match &t.kind {
        Kind::Access(a) => a.landing.index == landing.index,
        Kind::Reach(r) => r.landing.index == landing.index,
        _ => false,
    };
    let (mut accesses, mut reach) = (Vec::new(), None);
    for t in routing.things.iter().filter(|t| on(t)) {
        if matches!(t.kind, Kind::Reach(_)) {
            reach.get_or_insert_with(|| t.clone());
        } else {
            accesses.push(t.clone());
        }
    }
    (accesses, reach)
}

/// Refuses `terminal`'s access named `name`, leaving it on `side`, onto
/// `landing`, a via that other accesses of `routing` land on already,
/// unless they are one and the two terminals face each other, as Stick's
/// expansion shares a via: one a contact, or a gate strap, of a row,
/// escaping up, and the other one of the same kind and net of another row,
/// escaping down, above it, their windows overlapping across x; and onto a
/// via that a reach lands on, whose joint takes the keeping terminal's
/// access and the reach alone.
pub(crate) fn check_shared(
    call: &Call,
    routing: &Routing,
    placed: Option<&Placed>,
    (name, terminal, side): (&str, &Thing, Way),
    landing: &Thing,
) -> starlark::Result<()> {
    let (others, reach) = landed(routing, landing);
    if let Some(reach) = reach {
        return Err(call.fail(format!(
            "`landing` is the via `{}`, which the reach `{}` lands on: a reach's joint takes the \
             access that its via lands and the reach alone",
            landing.name, reach.name
        )));
    }
    let [other] = &others[..] else {
        if others.is_empty() {
            return Ok(());
        }
        return Err(call.fail(format!(
            "`landing` is the via `{}`, which {} accesses land on already: two terminals that \
             face each other share a landing, as Stick's expansion shares one",
            landing.name,
            others.len()
        )));
    };
    let Kind::Access(first) = &other.kind else {
        return Ok(());
    };
    let Some(placed) = placed else {
        return Ok(());
    };
    match facing(placed, (terminal, side), (&first.terminal, first.side), true) {
        None => Ok(()),
        Some(why) => Err(call.fail(format!(
            "the access `{name}` lands on the via `{}`, which the access `{}` of `{}` lands on: two \
             terminals share a landing where they face each other, as Stick's expansion shares \
             the upper one's via, a row's contact or gate strap escaping down and the one of the \
             same kind and net of the row below escaping up, their windows overlapping across x; \
             {why}",
            landing.name, other.name, first.terminal.name
        ))),
    }
}

/// Checks that the reach named `name`, leaving `terminal` on `side`, and
/// the access named `kept_name`, leaving `kept_terminal` on `kept_side`,
/// sharing the via named `landing_name`, face each other as two rows' joins
/// that a reach joins (`facing`) and that each escape leaves its contact
/// the way that the rows place its native escape (`Contact.up`). Called
/// both by `reach` (`check_reach`) and by `image` for every copied reach.
pub(crate) fn check_reach_escapes(
    call: &Call,
    placed: Option<&Placed>,
    (name, terminal, side): (&str, &Thing, Way),
    (kept_name, kept_terminal, kept_side): (&str, &Thing, Way),
    landing_name: &str,
) -> starlark::Result<()> {
    let Some(placed) = placed else {
        return Ok(());
    };
    if let Some(why) = facing(placed, (terminal, side), (kept_terminal, kept_side), false) {
        return Err(call.fail(format!(
            "the reach `{name}` lands on the via `{landing_name}`, which the access `{kept_name}` \
             of `{}` lands on: a terminal reaches another's via where the two face each other, a \
             row's contact or gate strap escaping down and the one of the same kind and net of the \
             row below escaping up; {why}",
            kept_terminal.name
        )));
    }
    // Each escape leaves its contact the way that the rows place its native
    // escape (placed.proto's `Contact.up`), as Stick's expansion leaves a
    // row's join that a construction's reach takes.
    for (what, escaping, way) in [
        (format!("the reach `{name}`"), terminal, side),
        (
            format!("the access `{kept_name}`"),
            kept_terminal,
            kept_side,
        ),
    ] {
        if let Some(native) = native_way(placed, escaping)
            && native != way
        {
            return Err(call.fail(format!(
                "{what} leaves `{}` {}, whose native escape the rows place {}: a reach's \
                 joint takes two escapes, each leaving its contact the way that its native \
                 escape does",
                escaping.name,
                way.word(),
                native.word()
            )));
        }
    }
    Ok(())
}

/// The access that lands on `landing`, which `terminal`'s reach named
/// `name`, leaving it on `side`, lands on too (`check_reach`): refused
/// unless one access lands on it already and no reach does, and the two
/// terminals face each other as two rows' joins that one via joins do
/// (`facing`), wherever across their windows stand: one a contact, or a
/// gate strap, of a row, escaping up, and the other one of the same kind
/// and net of another row, escaping down, above it, as the construction
/// catalogue's reaches join them; and each escape, the reach's and the
/// access's, leaves its contact the way that the rows place its native
/// escape.
pub(crate) fn check_reach(
    call: &Call,
    routing: &Routing,
    placed: Option<&Placed>,
    (name, terminal, side): (&str, &Thing, Way),
    landing: &Thing,
) -> starlark::Result<Arc<Thing>> {
    let (others, reach) = landed(routing, landing);
    if let Some(reach) = reach {
        return Err(call.fail(format!(
            "`landing` is the via `{}`, which the reach `{}` lands on already: a reach's joint \
             takes the access that its via lands and the reach alone",
            landing.name, reach.name
        )));
    }
    let [other] = &others[..] else {
        return Err(call.fail(format!(
            "`landing` is the via `{}`, which {} accesses land on: a reach lands on the via of \
             the one access of the terminal that it faces",
            landing.name,
            others.len()
        )));
    };
    let Kind::Access(first) = &other.kind else {
        return Err(crate::routing::fault(
            call,
            "an access's thing holds no access",
        ));
    };
    check_reach_escapes(
        call,
        placed,
        (name, terminal, side),
        (&other.name, &first.terminal, first.side),
        &landing.name,
    )?;
    Ok(other.clone())
}

/// The way that the rows of `placed` place the native escape of the
/// contact that `terminal` stands at (placed.proto's `Contact.up`), up or
/// down; None where it is no terminal at a contact that has one.
fn native_way(placed: &Placed, terminal: &Thing) -> Option<Way> {
    let Kind::Terminal(at) = &terminal.kind else {
        return None;
    };
    placed.rows.rows.iter().find_map(|row| {
        let contact = row.contacts.iter().find(|c| c.name == at.source)?;
        contact.up.map(|up| if up { Way::Up } else { Way::Down })
    })
}

/// A row's contact's kind in a refusal's words.
fn words(kind: ContactKind) -> &'static str {
    if kind == ContactKind::GATE {
        "gate strap"
    } else {
        "contact"
    }
}

/// The graph's segments of `routing` as the lowering finds their runs:
/// first normalizing `continues` segments to the transverse width of the rail
/// terminal they continue (matching `proofs::continuing`), then sizing each
/// segment of a net that a `width` statement of the graph sizes on its metal
/// by `straight_runs::stated_width`.
fn sized(inputs: &Inputs, routing: &Routing) -> Vec<Segment> {
    let metals = &inputs.tech().pdk().layout.metals;
    let nets = thing_nets(routing);
    let net_of: BTreeMap<&str, &BTreeSet<String>> = routing
        .things
        .iter()
        .filter(|t| matches!(t.kind, Kind::Segment(_)))
        .map(|t| (t.name.as_str(), &nets[t.index]))
        .collect();
    let graph = &routing.graph;
    let mut terminal_rects: BTreeMap<&str, &cell_rust_proto::ledare::Rect> = BTreeMap::new();
    for thing in &routing.things {
        if let Kind::Terminal(t) = &thing.kind {
            terminal_rects.insert(thing.name.as_str(), &t.rect);
        }
    }
    let mut continued_width: BTreeMap<&str, i64> = BTreeMap::new();
    let mut end_widths: BTreeMap<&str, i64> = BTreeMap::new();
    let mut changed = true;
    while changed {
        changed = false;
        for seg in &graph.segments {
            if !seg.continues || continued_width.contains_key(seg.name.as_str()) {
                continue;
            }
            let horiz = matches!(
                seg.direction.as_known(),
                Some(
                    graph_rust_proto::ledare::routing::segment::Direction::LEFT
                        | graph_rust_proto::ledare::routing::segment::Direction::RIGHT
                )
            );
            let across = if let Some(rect) = terminal_rects.get(seg.start.as_str()) {
                Some(if horiz {
                    rect.y1 - rect.y0
                } else {
                    rect.x1 - rect.x0
                })
            } else {
                end_widths.get(seg.start.as_str()).copied()
            };
            if let Some(w) = across.filter(|&w| w > 0) {
                continued_width.insert(seg.name.as_str(), w);
                end_widths.insert(seg.end.as_str(), w);
                changed = true;
            }
        }
    }
    graph
        .segments
        .iter()
        .map(|segment| {
            let base_width = if segment.width == 0 {
                continued_width
                    .get(segment.name.as_str())
                    .copied()
                    .unwrap_or(0)
            } else {
                segment.width
            };
            let stated = net_of.get(segment.name.as_str()).and_then(|nets| {
                graph.widths.iter().find_map(|width| {
                    nets.iter()
                        .any(|net| width.nets.contains(net))
                        .then(|| straight_runs::stated_width(width, &segment.layer, metals))
                        .flatten()
                })
            });
            let width = stated.unwrap_or(base_width);
            if width != segment.width {
                Segment {
                    width,
                    ..segment.clone()
                }
            } else {
                segment.clone()
            }
        })
        .collect()
}

/// Map each segment name in `routing.graph` to the ordered list of segment
/// names belonging to its straight run under lowering's run-chaining rules.
pub(crate) fn straight_run_members(
    inputs: &Inputs,
    routing: &Routing,
) -> BTreeMap<String, Vec<String>> {
    let mut alias: BTreeMap<String, String> = BTreeMap::new();
    for n in &routing.graph.nodes {
        let (name, point) = match &n.kind {
            Some(node::Kind::Via(v)) => (
                v.name.clone(),
                v.at.clone()
                    .filter(|at| !at.is_empty())
                    .unwrap_or_else(|| v.name.clone()),
            ),
            Some(node::Kind::Pin(p)) => (p.name.clone(), p.name.clone()),
            Some(node::Kind::Junction(j)) => (j.name.clone(), j.name.clone()),
            Some(node::Kind::Boundary(b)) => (b.name.clone(), b.name.clone()),
            None => continue,
        };
        alias.insert(name, point);
    }
    let segments = sized(inputs, routing);
    let Ok(runs) = straight_runs::chained(&segments, |name| alias.get(name).map(String::as_str))
    else {
        return BTreeMap::new();
    };
    let mut members: BTreeMap<String, Vec<String>> = BTreeMap::new();
    for run in runs {
        let names: Vec<String> = run.iter().map(|s| s.name.clone()).collect();
        for name in &names {
            members.insert(name.clone(), names.clone());
        }
    }
    members
}

/// Every failure of the landings' tracks that `recorder`'s script made, at
/// the call that made each: a landing between two vias that no straight
/// run of its bottom metal joins, found by the lowering's own rules
/// (`straight_runs::chained`, `straight_runs::track`) on the graph as the
/// lowering reads it, its segments sized ([`sized`]) and each via at a node
/// that node's point, in the lowering's words. Segments that chain in a
/// cycle are the lowering's to refuse.
pub(crate) fn check(inputs: &Inputs, recorder: &Recorder) -> Vec<Diagnostic> {
    let routing = &recorder.routing;
    let mut alias: BTreeMap<String, String> = BTreeMap::new();
    for n in &routing.graph.nodes {
        let (name, point) = match &n.kind {
            Some(node::Kind::Via(v)) => (
                v.name.clone(),
                v.at.clone()
                    .filter(|at| !at.is_empty())
                    .unwrap_or_else(|| v.name.clone()),
            ),
            Some(node::Kind::Pin(p)) => (p.name.clone(), p.name.clone()),
            Some(node::Kind::Junction(j)) => (j.name.clone(), j.name.clone()),
            Some(node::Kind::Boundary(b)) => (b.name.clone(), b.name.clone()),
            None => continue,
        };
        alias.insert(name, point);
    }
    let segments = sized(inputs, routing);
    let Ok(runs) = straight_runs::chained(&segments, |name| alias.get(name).map(String::as_str))
    else {
        return Vec::new();
    };
    let mut failures = Vec::new();
    for thing in routing.things.iter().filter(|t| routing.holds(t)) {
        let Kind::Via(v) = &thing.kind else {
            continue;
        };
        let Some(On::Between(first, second)) = &v.on else {
            continue;
        };
        let found = straight_runs::track(
            &thing.name,
            &v.bottom,
            (&first.name, &second.name),
            &runs,
            // Every name that a track reads is a node's, which the alias
            // names.
            |name| alias.get(name).map_or("", String::as_str),
        );
        if let Err(words) = found {
            failures.push(Diagnostic::at(
                &thing.place,
                format!(
                    "{words}, which the lowering refuses: join `{}` and `{}` by segments on {} \
                     of one width, right or left, end to end",
                    first.name, second.name, v.bottom
                ),
            ));
        }
    }
    failures
}

#[cfg(test)]
#[path = "landings_tests.rs"]
mod tests;
