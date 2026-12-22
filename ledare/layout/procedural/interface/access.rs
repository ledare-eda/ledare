// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! A port's access expressions, resolved once the script has run: each leaf's
//! physical source, claimed once for its port, and the exports that it writes
//! into the routing graph.

use std::collections::{BTreeMap, BTreeSet};

use buffa::EnumValue;
use expansion_rust_proto::ledare::stick::{
    AuthoredAccessLeaf, AuthoredChildSite, AuthoredRail, AuthoredSegments, authored_access_leaf,
};
use graph_rust_proto::ledare::routing::Export;
use physical_interface_rust_proto::ledare::Axis as ProtoAxis;
use procedural_host::{Diagnostic, Place};
use rows::declarations::Pins;

use super::bound_u32;
use super::declared::ScriptAccessLeaf;
use super::placed::{PlacedSiteValue, site_value_from_contact};
use crate::host::Inputs;
use crate::recorder::Recorder;
use crate::things::{Kind as ThingKind, Thing, Way};

pub(super) fn segment_orientation(thing: &Thing) -> ProtoAxis {
    match &thing.kind {
        ThingKind::Segment(seg) => match seg.way {
            Way::Left | Way::Right => ProtoAxis::AXIS_HORIZONTAL,
            Way::Up | Way::Down => ProtoAxis::AXIS_VERTICAL,
        },
        _ => ProtoAxis::AXIS_UNSPECIFIED,
    }
}

/// Tracks physical sources already exported for one port so repeated or
/// overlapping `union(...)` operands and sites are rejected instead of
/// emitting duplicate `Graph.exports` polygons.
#[derive(Default)]
pub(super) struct PortExportTracker {
    pub(super) segments: BTreeMap<String, String>,
    pub(super) rails: BTreeMap<String, String>,
    pub(super) pin_nodes: BTreeMap<String, String>,
    pub(super) pin_sources: BTreeMap<String, String>,
    pub(super) child_sites: BTreeMap<String, String>,
    /// When true, resolve access leaves without claiming export uniqueness or
    /// emitting `Graph.exports` / synthetic rail pins (used for `continuable`
    /// `along` references).
    pub(super) suppress_exports: bool,
}

impl PortExportTracker {
    fn claim_segments(
        &mut self,
        port_name: &str,
        desc: &str,
        segs: &[String],
        place: &Place,
        errors: &mut Vec<Diagnostic>,
    ) -> bool {
        if self.suppress_exports {
            return true;
        }
        for seg in segs {
            if let Some(first) = self.segments.get(seg) {
                errors.push(Diagnostic::at(
                    place,
                    format!(
                        "port {port_name:?} exports segment `{seg}` more than once ({desc} \
                         overlaps earlier {first})"
                    ),
                ));
                return false;
            }
        }
        for seg in segs {
            self.segments.insert(seg.clone(), desc.to_string());
        }
        true
    }
}

pub(super) fn resolve_pin_set_single_site(
    inputs: &Inputs,
    recorder: &Recorder,
    set: &Pins,
    expected_net: Option<&str>,
    place: &Place,
    errors: &mut Vec<Diagnostic>,
) -> Option<PlacedSiteValue> {
    if let Some(port_name) = expected_net
        && set.net != port_name
    {
        errors.push(Diagnostic::at(
            place,
            format!(
                "`contact_set({:?}, {:?}, ...)` is on net {:?}, not port {port_name:?}",
                set.row, set.net, set.net
            ),
        ));
        return None;
    }
    let Some(placed) = recorder.placed.as_ref() else {
        errors.push(Diagnostic::at(
            place,
            format!(
                "`contact_set({:?}, {:?}, ...)` requires `place_rows` to have been called",
                set.row, set.net
            ),
        ));
        return None;
    };
    let resolved = match crate::rows::resolve_pin_set_contacts(
        &placed.rows,
        &recorder.rows,
        inputs.module(),
        set,
    ) {
        Ok(v) => v,
        Err(msg) => {
            errors.push(Diagnostic::at(place, msg));
            return None;
        }
    };
    let Some((row, contacts)) = resolved else {
        errors.push(Diagnostic::at(
            place,
            format!("`contact_set`: row {:?} was not placed", set.row),
        ));
        return None;
    };
    match contacts.as_slice() {
        [only] => Some(site_value_from_contact(row, only)),
        [] => {
            let mut avail: Vec<String> = row
                .contacts
                .iter()
                .filter(|c| c.shape.as_option().is_some_and(|s| s.net == set.net))
                .map(|c| {
                    if c.site_key.is_empty() {
                        c.name.clone()
                    } else {
                        format!("{:?}", c.site_key)
                    }
                })
                .collect();
            avail.sort();
            avail.dedup();
            let avail_hint = if avail.is_empty() {
                String::new()
            } else {
                format!(" (available sites on {:?}: {})", set.net, avail.join(", "))
            };
            errors.push(Diagnostic::at(
                place,
                format!(
                    "`contact_set({:?}, {:?}, ...)` matched 0 sites (must select exactly one \
                     site){avail_hint}",
                    set.row, set.net
                ),
            ));
            None
        }
        many => {
            let descs: Vec<String> = many
                .iter()
                .map(|c| {
                    if c.site_key.is_empty() {
                        c.name.clone()
                    } else {
                        format!("{:?}", c.site_key)
                    }
                })
                .collect();
            errors.push(Diagnostic::at(
                place,
                format!(
                    "`contact_set({:?}, {:?}, ...)` matched {} sites ({}): narrow it to a single \
                     site with `only_sites = [...]`, `without_sites = [...]`, or `only = [...]`",
                    set.row,
                    set.net,
                    many.len(),
                    descs.join(", ")
                ),
            ));
            None
        }
    }
}

pub(super) fn resolve_access_leaf(
    inputs: &Inputs,
    port_name: &str,
    leaf: &ScriptAccessLeaf,
    recorder: &mut Recorder,
    run_members: &BTreeMap<String, Vec<String>>,
    tracker: &mut PortExportTracker,
    errors: &mut Vec<Diagnostic>,
) -> Option<AuthoredAccessLeaf> {
    match leaf {
        ScriptAccessLeaf::Segment {
            thing,
            expand_whole_run,
            place,
        } => {
            let orient = segment_orientation(thing);
            let label = if *expand_whole_run {
                format!("run({})", thing.name)
            } else {
                thing.name.clone()
            };
            let covered: Vec<String> = if *expand_whole_run {
                run_members
                    .get(&thing.name)
                    .cloned()
                    .unwrap_or_else(|| vec![thing.name.clone()])
            } else {
                vec![thing.name.clone()]
            };
            if !tracker.claim_segments(port_name, &label, &covered, place, errors) {
                return None;
            }
            if !tracker.suppress_exports {
                recorder.routing.graph.exports.push(Export {
                    net: port_name.to_string(),
                    segment: thing.name.clone(),
                    run: *expand_whole_run,
                    ..Default::default()
                });
            }
            Some(AuthoredAccessLeaf {
                label,
                start: bound_u32(place.call.start),
                end: bound_u32(place.call.end),
                kind: Some(authored_access_leaf::Kind::Segments(Box::new(
                    AuthoredSegments {
                        segments: vec![thing.name.clone()],
                        expand_whole_run: *expand_whole_run,
                        straight_orientation: EnumValue::from(orient),
                        ..Default::default()
                    },
                ))),
                ..Default::default()
            })
        }
        ScriptAccessLeaf::Rail { row, place } => {
            let Some(placed) = recorder.placed.as_ref() else {
                errors.push(Diagnostic::at(
                    place,
                    format!("rail `{row}` cannot be exported before `place_rows`"),
                ));
                return None;
            };
            let Some(placed_row) = placed.rows.rows.iter().find(|r| r.name == *row) else {
                errors.push(Diagnostic::at(
                    place,
                    format!("rail `{row}` was not placed"),
                ));
                return None;
            };
            let Some(rail_contact) = placed_row.rail.as_option() else {
                errors.push(Diagnostic::at(
                    place,
                    format!("row `{row}` has no placed rail contact"),
                ));
                return None;
            };
            let rail_net = rail_contact
                .shape
                .as_option()
                .map_or("", |s| s.net.as_str());
            if rail_net != port_name {
                errors.push(Diagnostic::at(
                    place,
                    format!("rail `{row}` carries net {rail_net:?}, not port {port_name:?}"),
                ));
                return None;
            }
            let desc = format!("rail `{row}`");
            let rail_pin_source = rail_contact.name.clone();
            let shape = rail_contact.shape.as_option().cloned().unwrap_or_default();
            let rect = shape.rect.as_option().cloned().unwrap_or_default();
            let rail_layer = shape.layer.clone();
            // Collect written segments continuing this rail from either legacy
            // `segment(..., continues = True)` chains or explicit
            // `terminal(..., continues = True)` requests on this rail source,
            // normalizing via/junction aliases identically to lowering.
            let extra_segments = {
                use graph_rust_proto::ledare::routing::segment::Direction;
                use graph_rust_proto::ledare::routing::{Node, node};

                let graph = &recorder.routing.graph;
                let aliases = straight_runs::node_aliases(&graph.nodes);
                let mut nodes_by_name: BTreeMap<&str, &Node> = BTreeMap::new();
                let mut rail_endpoints: BTreeSet<String> = BTreeSet::new();
                let mut explicit_rail_pins: Vec<&str> = Vec::new();
                let mut pin_layers: BTreeMap<&str, &str> = BTreeMap::new();
                for thing in &recorder.routing.things {
                    if let ThingKind::Terminal(t) = &thing.kind {
                        pin_layers.insert(thing.name.as_str(), t.layer.as_str());
                    }
                }
                for n in &graph.nodes {
                    if let Some(name) = straight_runs::node_name(n) {
                        nodes_by_name.insert(name, n);
                    }
                    if let Some(node::Kind::Pin(p)) = &n.kind
                        && p.source == rail_pin_source
                    {
                        rail_endpoints
                            .insert(straight_runs::alias_of(&aliases, &p.name).to_string());
                        if p.continues {
                            explicit_rail_pins.push(p.name.as_str());
                        }
                    }
                }
                let mut extra: Vec<String> = Vec::new();
                let mut changed = true;
                while changed {
                    changed = false;
                    for seg in &graph.segments {
                        if !seg.continues {
                            continue;
                        }
                        let start_root = straight_runs::alias_of(&aliases, &seg.start);
                        if rail_endpoints.contains(start_root) {
                            if !extra.contains(&seg.name) {
                                extra.push(seg.name.clone());
                                changed = true;
                            }
                            let end_root = straight_runs::alias_of(&aliases, &seg.end).to_string();
                            if rail_endpoints.insert(end_root) {
                                changed = true;
                            }
                        }
                    }
                }
                for pin_name in explicit_rail_pins {
                    let pin_root = straight_runs::alias_of(&aliases, pin_name);
                    for seg in &graph.segments {
                        if seg.layer != rail_layer {
                            continue;
                        }
                        let Some((dir, _)) = straight_runs::depart_from(seg, pin_root, |name| {
                            straight_runs::alias_of(&aliases, name)
                        }) else {
                            continue;
                        };
                        if !matches!(dir, Direction::LEFT | Direction::RIGHT) {
                            continue;
                        }
                        match straight_runs::trace_collinear_continuation(
                            &graph.segments,
                            seg,
                            dir,
                            pin_root,
                            &rail_layer,
                            |name| nodes_by_name.get(name).copied(),
                            |name| straight_runs::alias_of(&aliases, name),
                            |name| pin_layers.get(name).copied() == Some(rail_layer.as_str()),
                        ) {
                            Ok(trace) => {
                                for seg_name in trace.segments {
                                    if !extra.contains(&seg_name) {
                                        extra.push(seg_name);
                                    }
                                }
                            }
                            Err(_) => {
                                if !extra.contains(&seg.name) {
                                    extra.push(seg.name.clone());
                                }
                            }
                        }
                    }
                }
                extra
            };
            if !tracker.suppress_exports {
                if let Some(first) = tracker.rails.get(row) {
                    errors.push(Diagnostic::at(
                        place,
                        format!(
                            "port {port_name:?} exports {desc} more than once (overlaps earlier \
                             {first})"
                        ),
                    ));
                    return None;
                }
                if let Some(first) = tracker.pin_sources.get(&rail_pin_source) {
                    errors.push(Diagnostic::at(
                        place,
                        format!(
                            "port {port_name:?} exports {desc} which overlaps earlier terminal \
                             {first}"
                        ),
                    ));
                    return None;
                }
                // Verify no extension segment overlaps an earlier export before
                // mutating the routing graph or tracker.
                for seg in &extra_segments {
                    if let Some(first) = tracker.segments.get(seg) {
                        errors.push(Diagnostic::at(
                            place,
                            format!(
                                "port {port_name:?} exports {desc} whose continuation segment \
                                 `{seg}` overlaps earlier {first}"
                            ),
                        ));
                        return None;
                    }
                }
                // Ensure a pin node exists on the rail so lowering exports its physical pin.
                // Reuse an existing plain rail-pin terminal only if its identity matches; never
                // collide with an unrelated routing object or a continuation-requesting terminal.
                let existing = recorder
                    .routing
                    .things
                    .iter()
                    .find(|thing| {
                        matches!(
                            &thing.kind,
                            ThingKind::Terminal(t)
                                if t.source == rail_pin_source
                                    && t.net == shape.net
                                    && t.layer == shape.layer
                                    && t.rect == rect
                                    && matches!(t.area, crate::things::Area::Off)
                                    && !t.cell
                                    && !t.continues
                        )
                    })
                    .cloned();
                if let Some(existing) = &existing
                    && let Some(first) = tracker.pin_nodes.get(&existing.name)
                {
                    errors.push(Diagnostic::at(
                        place,
                        format!(
                            "port {port_name:?} exports {desc} which overlaps earlier terminal \
                             {first}"
                        ),
                    ));
                    return None;
                }
                let pin_name = if let Some(existing) = existing {
                    recorder.routing.write(std::slice::from_ref(&existing));
                    existing.name.clone()
                } else {
                    let mut candidate = format!("{row}.rail.pin");
                    if recorder.routing.named(&candidate).is_some() {
                        let mut suffix = 1usize;
                        loop {
                            let next = format!("{row}.rail.pin.{suffix}");
                            if recorder.routing.named(&next).is_none() {
                                candidate = next;
                                break;
                            }
                            suffix += 1;
                        }
                    }
                    let t = recorder.routing.make(
                        candidate.clone(),
                        place,
                        format!("the rail pin of `{row}`"),
                        ThingKind::Terminal(crate::things::Terminal {
                            source: rail_pin_source,
                            area: crate::things::Area::Off,
                            net: shape.net,
                            layer: shape.layer,
                            rect,
                            cell: false,
                            site_key: String::new(),
                            optional_site: false,
                            site_region: None,
                            continues: false,
                        }),
                    );
                    recorder.routing.write(std::slice::from_ref(&t));
                    candidate
                };
                tracker.rails.insert(row.clone(), desc.clone());
                tracker.pin_nodes.insert(pin_name.clone(), desc.clone());
                tracker
                    .pin_sources
                    .insert(rail_contact.name.clone(), desc.clone());
                for seg in &extra_segments {
                    tracker.segments.insert(seg.clone(), desc.clone());
                }
                if extra_segments.is_empty() {
                    recorder.routing.graph.exports.push(Export {
                        net: port_name.to_string(),
                        segment: pin_name,
                        run: false,
                        ..Default::default()
                    });
                } else {
                    let mut parts: Vec<String> = extra_segments[1..].to_vec();
                    parts.push(pin_name);
                    recorder.routing.graph.exports.push(Export {
                        net: port_name.to_string(),
                        segment: extra_segments[0].clone(),
                        run: false,
                        parts,
                        ..Default::default()
                    });
                }
            }
            Some(AuthoredAccessLeaf {
                label: desc,
                start: bound_u32(place.call.start),
                end: bound_u32(place.call.end),
                kind: Some(authored_access_leaf::Kind::Rail(Box::new(AuthoredRail {
                    row: row.clone(),
                    extra_segments,
                    ..Default::default()
                }))),
                ..Default::default()
            })
        }
        ScriptAccessLeaf::ChildSite { site, place } => {
            if site.net != port_name {
                errors.push(Diagnostic::at(
                    place,
                    format!(
                        "{site} connects to net {:?}, not port {port_name:?}",
                        site.net
                    ),
                ));
                return None;
            }
            let label = format!("{site}");
            if !tracker.suppress_exports {
                if let Some(first) = tracker.child_sites.get(&site.contact) {
                    errors.push(Diagnostic::at(
                        place,
                        format!(
                            "port {port_name:?} exports child site {label} more than once (overlaps \
                             earlier {first})"
                        ),
                    ));
                    return None;
                }
                tracker
                    .child_sites
                    .insert(site.contact.clone(), label.clone());
            }
            Some(AuthoredAccessLeaf {
                label,
                start: bound_u32(place.call.start),
                end: bound_u32(place.call.end),
                kind: Some(authored_access_leaf::Kind::ChildSite(Box::new(
                    AuthoredChildSite {
                        contact: site.contact.clone(),
                        row: site.row.clone(),
                        instance: site.instance.clone(),
                        child_port: site.port.clone(),
                        child_site_key: site.site_key.clone(),
                        ..Default::default()
                    },
                ))),
                ..Default::default()
            })
        }
        ScriptAccessLeaf::PinSet { set, place } => {
            let site =
                resolve_pin_set_single_site(inputs, recorder, set, Some(port_name), place, errors)?;
            let label = format!("{site}");
            if !tracker.suppress_exports {
                if let Some(first) = tracker.child_sites.get(&site.contact) {
                    errors.push(Diagnostic::at(
                        place,
                        format!(
                            "port {port_name:?} exports child site {label} more than once (overlaps \
                             earlier {first})"
                        ),
                    ));
                    return None;
                }
                tracker
                    .child_sites
                    .insert(site.contact.clone(), label.clone());
            }
            Some(AuthoredAccessLeaf {
                label,
                start: bound_u32(place.call.start),
                end: bound_u32(place.call.end),
                kind: Some(authored_access_leaf::Kind::ChildSite(Box::new(
                    AuthoredChildSite {
                        contact: site.contact,
                        row: site.row,
                        instance: site.instance,
                        child_port: site.port,
                        child_site_key: site.site_key,
                        ..Default::default()
                    },
                ))),
                ..Default::default()
            })
        }
        ScriptAccessLeaf::PinNode { thing, place } => {
            if let ThingKind::Terminal(term) = &thing.kind {
                if term.net != port_name {
                    errors.push(Diagnostic::at(
                        place,
                        format!(
                            "terminal `{}` is on net {:?}, not port {port_name:?}",
                            thing.name, term.net
                        ),
                    ));
                    return None;
                }
                if term.cell {
                    // Cell-pin terminal: locate its placed contact so it copies cleanly as ChildSite.
                    if let Some(placed) = recorder.placed.as_ref() {
                        for row in &placed.rows.rows {
                            if let Some(c) = row.contacts.iter().find(|c| c.name == term.source) {
                                if !tracker.suppress_exports {
                                    if let Some(first) = tracker.child_sites.get(&c.name) {
                                        errors.push(Diagnostic::at(
                                            place,
                                            format!(
                                                "port {port_name:?} exports child site `{}` more \
                                                 than once (overlaps earlier {first})",
                                                thing.name
                                            ),
                                        ));
                                        return None;
                                    }
                                    tracker
                                        .child_sites
                                        .insert(c.name.clone(), thing.name.clone());
                                    recorder.exported.insert(thing.index);
                                }
                                return Some(AuthoredAccessLeaf {
                                    label: thing.name.clone(),
                                    start: bound_u32(place.call.start),
                                    end: bound_u32(place.call.end),
                                    kind: Some(authored_access_leaf::Kind::ChildSite(Box::new(
                                        AuthoredChildSite {
                                            contact: c.name.clone(),
                                            row: row.name.clone(),
                                            instance: c.device.clone(),
                                            child_port: c.terminal.clone(),
                                            child_site_key: c.site_key.clone(),
                                            ..Default::default()
                                        },
                                    ))),
                                    ..Default::default()
                                });
                            }
                        }
                    }
                }
                if !tracker.suppress_exports {
                    if let Some(first) = tracker.pin_nodes.get(&thing.name) {
                        errors.push(Diagnostic::at(
                            place,
                            format!(
                                "port {port_name:?} exports terminal `{}` more than once (overlaps \
                                 earlier {first})",
                                thing.name
                            ),
                        ));
                        return None;
                    }
                    if !term.source.is_empty()
                        && let Some(first) = tracker.pin_sources.get(&term.source)
                    {
                        errors.push(Diagnostic::at(
                            place,
                            format!(
                                "port {port_name:?} exports terminal `{}` on `{}` which overlaps \
                                 earlier {first}",
                                thing.name, term.source
                            ),
                        ));
                        return None;
                    }
                    tracker
                        .pin_nodes
                        .insert(thing.name.clone(), thing.name.clone());
                    if !term.source.is_empty() {
                        tracker
                            .pin_sources
                            .insert(term.source.clone(), thing.name.clone());
                    }
                    recorder.exported.insert(thing.index);
                }
            } else if !tracker.suppress_exports {
                if let Some(first) = tracker.pin_nodes.get(&thing.name) {
                    errors.push(Diagnostic::at(
                        place,
                        format!(
                            "port {port_name:?} exports `{}` more than once (overlaps earlier \
                             {first})",
                            thing.name
                        ),
                    ));
                    return None;
                }
                tracker
                    .pin_nodes
                    .insert(thing.name.clone(), thing.name.clone());
            }
            if !tracker.suppress_exports {
                recorder.routing.graph.exports.push(Export {
                    net: port_name.to_string(),
                    segment: thing.name.clone(),
                    run: false,
                    ..Default::default()
                });
            }
            Some(AuthoredAccessLeaf {
                label: thing.name.clone(),
                start: bound_u32(place.call.start),
                end: bound_u32(place.call.end),
                kind: Some(authored_access_leaf::Kind::PinNode(thing.name.clone())),
                ..Default::default()
            })
        }
    }
}

#[cfg(test)]
#[path = "access_tests.rs"]
mod tests;
