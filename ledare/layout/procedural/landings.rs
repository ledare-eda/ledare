// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! What Stick's expansion holds of a landing that a script names, checked
//! where the script names it: two route points that share one landing face
//! each other, as the expansion shares the upper one's via
//! (expansion/run/facing.rs, `shared_vias`), at the call of `access`, and so
//! do two that a reach joins on one via, at the call of `reach`; and once the
//! script has run, the track that a landing between two vias stands on, a
//! straight run of its bottom metal that joins them, by the lowering's own
//! rules, which it shares with the lowering in the crate `straight_runs`,
//! each failure at the call that made the landing. An access's envelope
//! shares its landing's track where the lowering's solve finds their
//! heights equal (graph_rows.rs, `access_lane`), which no rule apart from
//! the solve decides, so the lowering's refusal of it stands.

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::sync::Arc;

use graph_rust_proto::ledare::routing::segment::Direction;
use graph_rust_proto::ledare::routing::{Node, Segment, node};
use physical_interface_rust_proto::ledare::Axis as ProtoAxis;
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
/// unless they are one and the two route points face each other, as Stick's
/// expansion shares a via: one a contact, or a gate strap, of a row,
/// escaping up, and the other one of the same kind and net of another row,
/// escaping down, above it, their windows overlapping across x; and onto a
/// via that a reach lands on, whose joint takes the keeping route point's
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
            "`landing` is the via `{}`, which {} accesses land on already: two route points that \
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
             route points share a landing where they face each other, as Stick's expansion shares \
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
             of `{}` lands on: a route point reaches another's via where the two face each other, a \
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
/// route points face each other as two rows' joins that one via joins do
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
             the one access of the route point that it faces",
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
/// down; None where it is no route point at a contact that has one.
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

/// Resolves segment widths implied by explicit `Pin.continues` and legacy
/// `Segment.continues` requests in `routing.graph`, matching lowering's
/// continuation width propagation (`proofs::continuing`) so `straight_runs`
/// groups runs identically to lowering before lowering runs.
fn continuation_widths(
    routing: &Routing,
    placed: Option<&Placed>,
    aliases: &BTreeMap<String, String>,
) -> HashMap<String, i64> {
    let Some(placed) = placed else {
        return HashMap::new();
    };
    let graph = &routing.graph;
    let mut nodes_by_name: HashMap<&str, &Node> = HashMap::new();
    for n in &graph.nodes {
        if let Some(name) = straight_runs::node_name(n) {
            nodes_by_name.insert(name, n);
        }
    }
    // Index continuation offers (`(layer, width_across, upright)`) and pin layers.
    let mut explicit_offers: HashMap<&str, (&str, i64, bool)> = HashMap::new();
    let mut legacy_rails: HashMap<&str, (&str, i64, bool)> = HashMap::new();
    let mut source_layer: HashMap<&str, &str> = HashMap::new();
    for p in &placed.rows.pins {
        if let Some(shape) = p.shape.as_option() {
            source_layer.insert(p.name.as_str(), shape.layer.as_str());
        }
    }
    for row in &placed.rows.rows {
        for c in row.contacts.iter().chain(row.rail.as_option()) {
            let Some(shape) = c.shape.as_option() else {
                continue;
            };
            source_layer.insert(c.name.as_str(), shape.layer.as_str());
            if c.checked_site {
                if c.site_mating_ends.iter().any(|e| e.continuable)
                    && let Some(rect) = c.site_designated_rect.as_option()
                {
                    let upright = match c.site_designated_orientation.as_known() {
                        Some(ProtoAxis::AXIS_VERTICAL) => true,
                        Some(ProtoAxis::AXIS_HORIZONTAL) => false,
                        _ => continue,
                    };
                    let across = if upright {
                        rect.x1 - rect.x0
                    } else {
                        rect.y1 - rect.y0
                    };
                    if across > 0 {
                        explicit_offers
                            .insert(c.name.as_str(), (shape.layer.as_str(), across, upright));
                    }
                }
            } else {
                let is_row_rail = row.rail.as_option().is_some_and(|r| r.name == c.name);
                if is_row_rail || c.kind.as_known() == Some(ContactKind::RAIL) {
                    let upright = !is_row_rail && c.upright;
                    if let Some(rect) = shape.rect.as_option() {
                        let across = if upright {
                            rect.x1 - rect.x0
                        } else {
                            rect.y1 - rect.y0
                        };
                        if across > 0 {
                            let info = (shape.layer.as_str(), across, upright);
                            explicit_offers.insert(c.name.as_str(), info);
                            legacy_rails.insert(c.name.as_str(), info);
                        }
                    }
                }
            }
        }
    }
    let mut pin_layers: HashMap<&str, &str> = HashMap::new();
    for n in &graph.nodes {
        if let Some(node::Kind::Pin(p)) = &n.kind
            && let Some(&layer) = source_layer.get(p.source.as_str())
        {
            pin_layers.insert(p.name.as_str(), layer);
        }
    }

    let mut widths: HashMap<String, i64> = HashMap::new();

    // 1. Explicit `Pin.continues == true` straight-path width propagation.
    for n in &graph.nodes {
        let Some(node::Kind::Pin(pin)) = &n.kind else {
            continue;
        };
        if !pin.continues {
            continue;
        }
        let Some(&(offer_layer, across, upright)) = explicit_offers.get(pin.source.as_str()) else {
            continue;
        };
        let pin_root = straight_runs::alias_of(aliases, &pin.name);
        let incident: Vec<(&Segment, Direction)> = graph
            .segments
            .iter()
            .filter(|s| s.layer == offer_layer)
            .filter_map(|s| {
                straight_runs::depart_from(s, pin_root, |name| {
                    straight_runs::alias_of(aliases, name)
                })
                .map(|(dir, _)| (s, dir))
            })
            .collect();
        let [(first_seg, out_dir)] = incident.as_slice() else {
            continue;
        };
        let seg_upright = matches!(out_dir, Direction::UP | Direction::DOWN);
        if seg_upright != upright {
            continue;
        }
        if let Ok(trace) = straight_runs::trace_collinear_continuation(
            &graph.segments,
            first_seg,
            *out_dir,
            pin_root,
            offer_layer,
            |name| nodes_by_name.get(name).copied(),
            |name| straight_runs::alias_of(aliases, name),
            |name| pin_layers.get(name).copied() == Some(offer_layer),
        ) {
            for seg_name in trace.segments {
                widths.entry(seg_name).or_insert(across);
            }
        }
    }

    // 2. Legacy `Segment.continues == true` chain propagation.
    let mut legacy_ends: HashMap<&str, (Direction, &str, i64)> = HashMap::new();
    let mut legacy_done: BTreeSet<&str> = BTreeSet::new();
    for s in graph.segments.iter().filter(|s| s.continues) {
        let Some(node::Kind::Pin(pin)) = nodes_by_name
            .get(s.start.as_str())
            .and_then(|n| n.kind.as_ref())
        else {
            continue;
        };
        let Some(&(rail_layer, across, upright)) = legacy_rails.get(pin.source.as_str()) else {
            continue;
        };
        let Some(dir) = s.direction.as_known() else {
            continue;
        };
        let seg_upright = matches!(dir, Direction::UP | Direction::DOWN);
        if s.layer != rail_layer || seg_upright != upright {
            continue;
        }
        widths.entry(s.name.clone()).or_insert(across);
        legacy_done.insert(s.name.as_str());
        legacy_ends.insert(
            straight_runs::alias_of(aliases, &s.end),
            (dir, rail_layer, across),
        );
    }
    let mut changed = true;
    while changed {
        changed = false;
        for s in graph.segments.iter().filter(|s| s.continues) {
            if legacy_done.contains(s.name.as_str()) {
                continue;
            }
            let start_root = straight_runs::alias_of(aliases, &s.start);
            let Some(&(dir, layer, across)) = legacy_ends.get(start_root) else {
                continue;
            };
            if s.layer != layer || s.direction.as_known() != Some(dir) {
                continue;
            }
            widths.entry(s.name.clone()).or_insert(across);
            legacy_done.insert(s.name.as_str());
            legacy_ends.insert(
                straight_runs::alias_of(aliases, &s.end),
                (dir, layer, across),
            );
            changed = true;
        }
    }

    widths
}

/// The graph's segments of `routing` as the lowering finds their runs:
/// each continued segment sized to its resolved continuation width, and each
/// segment of a net that a `width` statement of the graph sizes on its metal
/// that wide, by the lowering's own rule (`straight_runs::stated_width`),
/// its net found through what it joins ([`thing_nets`]).
fn sized(
    inputs: &Inputs,
    routing: &Routing,
    placed: Option<&Placed>,
    aliases: &BTreeMap<String, String>,
) -> Vec<Segment> {
    let metals = &inputs.tech().pdk().layout.metals;
    let cont_widths = continuation_widths(routing, placed, aliases);
    let nets = thing_nets(routing);
    let net_of: BTreeMap<&str, &BTreeSet<String>> = routing
        .things
        .iter()
        .filter(|t| matches!(t.kind, Kind::Segment(_)))
        .map(|t| (t.name.as_str(), &nets[t.index]))
        .collect();
    let graph = &routing.graph;
    graph
        .segments
        .iter()
        .map(|segment| {
            let stated = net_of.get(segment.name.as_str()).and_then(|nets| {
                graph.widths.iter().find_map(|w| {
                    nets.iter()
                        .any(|net| w.nets.contains(net))
                        .then(|| straight_runs::stated_width(w, &segment.layer, metals))
                        .flatten()
                })
            });
            let width = stated.unwrap_or_else(|| {
                if segment.width != 0 {
                    segment.width
                } else {
                    cont_widths.get(&segment.name).copied().unwrap_or(0)
                }
            });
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

/// Map each segment name in `recorder.routing.graph` to the ordered list of
/// segment names belonging to its straight run under lowering's run-chaining
/// rules (including resolved continuation widths and canonical via aliasing).
pub(crate) fn straight_run_members(
    inputs: &Inputs,
    recorder: &Recorder,
) -> BTreeMap<String, Vec<String>> {
    let routing = &recorder.routing;
    let alias = straight_runs::node_aliases(&routing.graph.nodes);
    let segments = sized(inputs, routing, recorder.placed.as_ref(), &alias);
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
    let alias = straight_runs::node_aliases(&routing.graph.nodes);
    let segments = sized(inputs, routing, recorder.placed.as_ref(), &alias);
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
