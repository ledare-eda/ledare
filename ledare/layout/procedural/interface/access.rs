// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! A port's access expressions, resolved once the script has run: each leaf's
//! physical source, claimed once for its port, and the exports that it writes
//! into the routing graph.

use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

use buffa::EnumValue;
use cell_rust_proto::ledare::Rect;
use expansion_rust_proto::ledare::stick::{
    AuthoredAccessLeaf, AuthoredChildSite, AuthoredRail, AuthoredSegments, authored_access_leaf,
};
use graph_rust_proto::ledare::routing::segment::Direction;
use graph_rust_proto::ledare::routing::{Export, Node, node};
use physical_interface_rust_proto::ledare::Axis as ProtoAxis;
use procedural_host::{Diagnostic, Place};
use rows::declarations::Pins;

use super::declared::ScriptAccessLeaf;
use super::placed::{PlacedSiteValue, site_value_from_contact};
use super::{Scope, bound_u32};
use crate::host::Inputs;
use crate::recorder::Recorder;
use crate::things::{Area, Kind as ThingKind, Terminal, Thing, Way};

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
    port: String,
    segments: BTreeMap<String, String>,
    rails: BTreeMap<String, String>,
    pin_nodes: BTreeMap<String, String>,
    pin_sources: BTreeMap<String, String>,
    child_sites: BTreeMap<String, String>,
    /// When true, resolve access leaves without claiming export uniqueness or
    /// emitting `Graph.exports` / synthetic rail pins (used for `along`
    /// references).
    suppress_exports: bool,
}

impl PortExportTracker {
    /// The tracker of `port`, of which nothing is exported yet.
    pub(super) fn new(port: &str) -> Self {
        PortExportTracker {
            port: port.to_string(),
            ..Default::default()
        }
    }

    /// A tracker by which an `along` reference on `port` is resolved, which
    /// exports nothing.
    pub(super) fn without_exports(port: &str) -> Self {
        PortExportTracker {
            suppress_exports: true,
            ..Self::new(port)
        }
    }

    fn claim_segments(
        &mut self,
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
                        "port {:?} exports segment `{seg}` more than once ({desc} overlaps earlier \
                         {first})",
                        self.port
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

    /// Claims the child's site at `contact` under `label`, which an error on
    /// this claim writes as `shown`.
    fn claim_child_site(
        &mut self,
        contact: &str,
        label: &str,
        shown: &str,
        place: &Place,
        errors: &mut Vec<Diagnostic>,
    ) -> bool {
        if self.suppress_exports {
            return true;
        }
        if let Some(first) = self.child_sites.get(contact) {
            errors.push(Diagnostic::at(
                place,
                format!(
                    "port {:?} exports child site {shown} more than once (overlaps earlier {first})",
                    self.port
                ),
            ));
            return false;
        }
        self.child_sites
            .insert(contact.to_string(), label.to_string());
        true
    }

    /// Claims the pin node `name`, which an error on this claim writes as
    /// `shown`, and what it is a route point of, `source`, unless that is "".
    fn claim_pin_node(
        &mut self,
        name: &str,
        shown: &str,
        source: &str,
        place: &Place,
        errors: &mut Vec<Diagnostic>,
    ) -> bool {
        if self.suppress_exports {
            return true;
        }
        if let Some(first) = self.pin_nodes.get(name) {
            errors.push(Diagnostic::at(
                place,
                format!(
                    "port {:?} exports {shown} more than once (overlaps earlier {first})",
                    self.port
                ),
            ));
            return false;
        }
        if !source.is_empty()
            && let Some(first) = self.pin_sources.get(source)
        {
            errors.push(Diagnostic::at(
                place,
                format!(
                    "port {:?} exports {shown} on `{source}` which overlaps earlier {first}",
                    self.port
                ),
            ));
            return false;
        }
        self.pin_nodes.insert(name.to_string(), name.to_string());
        if !source.is_empty() {
            self.pin_sources
                .insert(source.to_string(), name.to_string());
        }
        true
    }

    /// Refuses `rail` where the port exports it, its pin or one of the
    /// segments that continue it already. `existing_pin` is the route point that
    /// would be reused as the rail's pin.
    fn check_rail(
        &self,
        rail: &RailPin,
        extra_segments: &[String],
        existing_pin: Option<&str>,
    ) -> Result<(), String> {
        let (port_name, desc) = (&self.port, rail.desc());
        if let Some(first) = self.rails.get(&rail.row) {
            return Err(format!(
                "port {port_name:?} exports {desc} more than once (overlaps earlier {first})"
            ));
        }
        if let Some(first) = self.pin_sources.get(&rail.source) {
            return Err(format!(
                "port {port_name:?} exports {desc} which overlaps earlier route point {first}"
            ));
        }
        for seg in extra_segments {
            if let Some(first) = self.segments.get(seg) {
                return Err(format!(
                    "port {port_name:?} exports {desc} whose continuation segment `{seg}` overlaps \
                     earlier {first}"
                ));
            }
        }
        if let Some(first) = existing_pin.and_then(|name| self.pin_nodes.get(name)) {
            return Err(format!(
                "port {port_name:?} exports {desc} which overlaps earlier route point {first}"
            ));
        }
        Ok(())
    }

    /// Claims `rail`, its pin and the segments that continue it, which
    /// `check_rail` has let through.
    fn claim_rail(&mut self, rail: &RailPin, pin_name: &str, extra_segments: &[String]) {
        let desc = rail.desc();
        self.rails.insert(rail.row.clone(), desc.clone());
        self.pin_nodes.insert(pin_name.to_string(), desc.clone());
        self.pin_sources.insert(rail.source.clone(), desc.clone());
        for seg in extra_segments {
            self.segments.insert(seg.clone(), desc.clone());
        }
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
                "`contact_set({}, net({:?}), ...)` is on net {:?}, not port {port_name:?}",
                set.row, set.net, set.net
            ),
        ));
        return None;
    }
    let Some(placed) = recorder.placed.as_ref() else {
        errors.push(Diagnostic::at(
            place,
            format!(
                "`contact_set({}, net({:?}), ...)` requires `place_rows` to have been called",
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
                    "`contact_set({}, net({:?}), ...)` matched 0 sites (must select exactly one \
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
                    "`contact_set({}, net({:?}), ...)` matched {} sites ({}): narrow it to a single \
                     site with `key = \"...\"` or `only = [...]`",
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

/// `kind`, as the leaf called `label` of the access expression at `place`.
pub(super) fn authored_leaf(
    label: String,
    place: &Place,
    kind: authored_access_leaf::Kind,
) -> AuthoredAccessLeaf {
    AuthoredAccessLeaf {
        label,
        start: bound_u32(place.call.start),
        end: bound_u32(place.call.end),
        kind: Some(kind),
        ..Default::default()
    }
}

/// Resolves one leaf of an access expression on the tracker's port, claims
/// what it exports and writes the export into the routing graph.
pub(super) fn resolve_access_leaf(
    scope: Scope<'_>,
    recorder: &mut Recorder,
    leaf: &ScriptAccessLeaf,
    tracker: &mut PortExportTracker,
    errors: &mut Vec<Diagnostic>,
) -> Option<AuthoredAccessLeaf> {
    match leaf {
        ScriptAccessLeaf::Segment {
            thing,
            expand_whole_run,
            place,
        } => segment_leaf(
            scope,
            recorder,
            thing,
            *expand_whole_run,
            place,
            tracker,
            errors,
        ),
        ScriptAccessLeaf::Rail { row, place } => rail_leaf(recorder, row, place, tracker, errors),
        ScriptAccessLeaf::ChildSite { site, place } => {
            if site.net != tracker.port {
                errors.push(Diagnostic::at(
                    place,
                    format!(
                        "{site} connects to net {:?}, not port {:?}",
                        site.net, tracker.port
                    ),
                ));
                return None;
            }
            child_site_leaf(site, place, tracker, errors)
        }
        ScriptAccessLeaf::PinSet { set, place } => {
            let site = resolve_pin_set_single_site(
                scope.inputs,
                recorder,
                set,
                Some(&tracker.port),
                place,
                errors,
            )?;
            child_site_leaf(&site, place, tracker, errors)
        }
        ScriptAccessLeaf::PinNode { thing, place } => {
            pin_node_leaf(recorder, thing, place, tracker, errors)
        }
    }
}

/// The leaf of a drawn segment, or of the whole straight run that holds it.
fn segment_leaf(
    scope: Scope<'_>,
    recorder: &mut Recorder,
    thing: &Thing,
    expand_whole_run: bool,
    place: &Place,
    tracker: &mut PortExportTracker,
    errors: &mut Vec<Diagnostic>,
) -> Option<AuthoredAccessLeaf> {
    let orient = segment_orientation(thing);
    let label = if expand_whole_run {
        format!("run({})", thing.name)
    } else {
        thing.name.clone()
    };
    let covered: Vec<String> = if expand_whole_run {
        scope
            .run_members
            .get(&thing.name)
            .cloned()
            .unwrap_or_else(|| vec![thing.name.clone()])
    } else {
        vec![thing.name.clone()]
    };
    if !tracker.claim_segments(&label, &covered, place, errors) {
        return None;
    }
    if !tracker.suppress_exports {
        recorder.routing.graph.exports.push(Export {
            net: tracker.port.clone(),
            segment: thing.name.clone(),
            run: expand_whole_run,
            ..Default::default()
        });
    }
    let segments = AuthoredSegments {
        segments: vec![thing.name.clone()],
        expand_whole_run,
        straight_orientation: EnumValue::from(orient),
        ..Default::default()
    };
    Some(authored_leaf(
        label,
        place,
        authored_access_leaf::Kind::Segments(Box::new(segments)),
    ))
}

/// The leaf of a placed child's site on the tracker's port.
fn child_site_leaf(
    site: &PlacedSiteValue,
    place: &Place,
    tracker: &mut PortExportTracker,
    errors: &mut Vec<Diagnostic>,
) -> Option<AuthoredAccessLeaf> {
    let label = format!("{site}");
    if !tracker.claim_child_site(&site.contact, &label, &label, place, errors) {
        return None;
    }
    let child_site = AuthoredChildSite {
        contact: site.contact.clone(),
        row: site.row.clone(),
        instance: site.instance.clone(),
        child_port: site.port.clone(),
        child_site_key: site.site_key.clone(),
        ..Default::default()
    };
    Some(authored_leaf(
        label,
        place,
        authored_access_leaf::Kind::ChildSite(Box::new(child_site)),
    ))
}

/// The leaf of a route point, or of another node of the routing graph. A
/// route point of a cell's pin is the leaf of that pin's site instead.
fn pin_node_leaf(
    recorder: &mut Recorder,
    thing: &Thing,
    place: &Place,
    tracker: &mut PortExportTracker,
    errors: &mut Vec<Diagnostic>,
) -> Option<AuthoredAccessLeaf> {
    if let ThingKind::Terminal(term) = &thing.kind {
        if term.net != tracker.port {
            errors.push(Diagnostic::at(
                place,
                format!(
                    "route point `{}` is on net {:?}, not port {:?}",
                    thing.name, term.net, tracker.port
                ),
            ));
            return None;
        }
        // Cell-pin route point: locate its placed contact so it copies cleanly as ChildSite.
        if term.cell
            && let Some(site) = placed_contact_site(recorder, &term.source)
        {
            let shown = format!("`{}`", thing.name);
            if !tracker.claim_child_site(&site.contact, &thing.name, &shown, place, errors) {
                return None;
            }
            if !tracker.suppress_exports {
                recorder.exported.insert(thing.index);
            }
            return Some(authored_leaf(
                thing.name.clone(),
                place,
                authored_access_leaf::Kind::ChildSite(Box::new(site)),
            ));
        }
        let shown = format!("route point `{}`", thing.name);
        if !tracker.claim_pin_node(&thing.name, &shown, &term.source, place, errors) {
            return None;
        }
        if !tracker.suppress_exports {
            recorder.exported.insert(thing.index);
        }
    } else {
        let shown = format!("`{}`", thing.name);
        if !tracker.claim_pin_node(&thing.name, &shown, "", place, errors) {
            return None;
        }
    }
    if !tracker.suppress_exports {
        recorder.routing.graph.exports.push(Export {
            net: tracker.port.clone(),
            segment: thing.name.clone(),
            run: false,
            ..Default::default()
        });
    }
    Some(authored_leaf(
        thing.name.clone(),
        place,
        authored_access_leaf::Kind::PinNode(thing.name.clone()),
    ))
}

/// The child's site whose placed contact is called `contact`, if a row holds
/// one.
fn placed_contact_site(recorder: &Recorder, contact: &str) -> Option<AuthoredChildSite> {
    let placed = recorder.placed.as_ref()?;
    placed.rows.rows.iter().find_map(|row| {
        let c = row.contacts.iter().find(|c| c.name == contact)?;
        Some(AuthoredChildSite {
            contact: c.name.clone(),
            row: row.name.clone(),
            instance: c.device.clone(),
            child_port: c.terminal.clone(),
            child_site_key: c.site_key.clone(),
            ..Default::default()
        })
    })
}

/// A placed rail's contact, which the lowering exports by a pin on it.
struct RailPin {
    row: String,
    source: String,
    net: String,
    layer: String,
    rect: Rect,
}

impl RailPin {
    /// The rail as errors and labels write it.
    fn desc(&self) -> String {
        format!("rail `{}`", self.row)
    }
}

/// The leaf of a tap rail, with the segments that continue it.
fn rail_leaf(
    recorder: &mut Recorder,
    row: &str,
    place: &Place,
    tracker: &mut PortExportTracker,
    errors: &mut Vec<Diagnostic>,
) -> Option<AuthoredAccessLeaf> {
    let rail = match placed_rail(recorder, row, &tracker.port) {
        Ok(rail) => rail,
        Err(message) => {
            errors.push(Diagnostic::at(place, message));
            return None;
        }
    };
    let extra_segments = rail_continuations(recorder, &rail);
    if !tracker.suppress_exports
        && let Err(message) = export_rail(recorder, &rail, &extra_segments, place, tracker)
    {
        errors.push(Diagnostic::at(place, message));
        return None;
    }
    let authored = AuthoredRail {
        row: rail.row.clone(),
        extra_segments,
        ..Default::default()
    };
    Some(authored_leaf(
        rail.desc(),
        place,
        authored_access_leaf::Kind::Rail(Box::new(authored)),
    ))
}

/// The placed rail of `row`, which must be on `port_name`'s net.
fn placed_rail(recorder: &Recorder, row: &str, port_name: &str) -> Result<RailPin, String> {
    let Some(placed) = recorder.placed.as_ref() else {
        return Err(format!(
            "rail `{row}` cannot be exported before `place_rows`"
        ));
    };
    let Some(placed_row) = placed.rows.rows.iter().find(|r| r.name == *row) else {
        return Err(format!("rail `{row}` was not placed"));
    };
    let Some(rail_contact) = placed_row.rail.as_option() else {
        return Err(format!("row `{row}` has no placed rail contact"));
    };
    let shape = rail_contact.shape.as_option().cloned().unwrap_or_default();
    if shape.net != port_name {
        return Err(format!(
            "rail `{row}` carries net {:?}, not port {port_name:?}",
            shape.net
        ));
    }
    Ok(RailPin {
        row: row.to_string(),
        source: rail_contact.name.clone(),
        net: shape.net,
        layer: shape.layer,
        rect: shape.rect.as_option().cloned().unwrap_or_default(),
    })
}

/// Collect written segments continuing this rail from either legacy
/// `segment(..., continues = True)` chains or explicit
/// `route_point(..., continues = True)` requests on this rail source,
/// normalizing via/junction aliases identically to lowering.
fn rail_continuations(recorder: &Recorder, rail: &RailPin) -> Vec<String> {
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
            && p.source == rail.source
        {
            rail_endpoints.insert(straight_runs::alias_of(&aliases, &p.name).to_string());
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
            if seg.layer != rail.layer {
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
                &rail.layer,
                |name| nodes_by_name.get(name).copied(),
                |name| straight_runs::alias_of(&aliases, name),
                |name| pin_layers.get(name).copied() == Some(rail.layer.as_str()),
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
}

/// Exports `rail` with the segments that continue it, by a pin on the rail,
/// or says what of it the port exports already.
fn export_rail(
    recorder: &mut Recorder,
    rail: &RailPin,
    extra_segments: &[String],
    place: &Place,
    tracker: &mut PortExportTracker,
) -> Result<(), String> {
    let existing = plain_rail_pin(recorder, rail);
    // Verify that nothing overlaps an earlier export before mutating the
    // routing graph or tracker.
    tracker.check_rail(
        rail,
        extra_segments,
        existing.as_ref().map(|thing| thing.name.as_str()),
    )?;
    let pin_name = if let Some(existing) = existing {
        recorder.routing.write(std::slice::from_ref(&existing));
        existing.name.clone()
    } else {
        make_rail_pin(recorder, rail, place)
    };
    tracker.claim_rail(rail, &pin_name, extra_segments);
    let (segment, parts) = match extra_segments.split_first() {
        None => (pin_name, Vec::new()),
        Some((first, rest)) => {
            let mut parts = rest.to_vec();
            parts.push(pin_name);
            (first.clone(), parts)
        }
    };
    recorder.routing.graph.exports.push(Export {
        net: tracker.port.clone(),
        segment,
        run: false,
        parts,
        ..Default::default()
    });
    Ok(())
}

/// The plain route point on `rail` that can stand for its pin. A pin node must
/// exist on the rail so lowering exports its physical pin. Reuse an existing
/// plain rail-pin route point only if its identity matches; never collide with an
/// unrelated routing object or a continuation-requesting route point.
fn plain_rail_pin(recorder: &Recorder, rail: &RailPin) -> Option<Arc<Thing>> {
    recorder
        .routing
        .things
        .iter()
        .find(|thing| {
            matches!(
                &thing.kind,
                ThingKind::Terminal(t)
                    if t.source == rail.source
                        && t.net == rail.net
                        && t.layer == rail.layer
                        && t.rect == rail.rect
                        && matches!(t.area, Area::Off)
                        && !t.cell
                        && !t.continues
            )
        })
        .cloned()
}

/// Writes a pin node of its own on `rail`, under a name that nothing has yet,
/// and gives the name.
fn make_rail_pin(recorder: &mut Recorder, rail: &RailPin, place: &Place) -> String {
    let row = &rail.row;
    let mut candidate = format!("{row}.rail.pin");
    let mut suffix = 1usize;
    while recorder.routing.named(&candidate).is_some() {
        candidate = format!("{row}.rail.pin.{suffix}");
        suffix += 1;
    }
    let t = recorder.routing.make(
        candidate.clone(),
        place,
        format!("the rail pin of `{row}`"),
        ThingKind::Terminal(Terminal {
            source: rail.source.clone(),
            area: Area::Off,
            net: rail.net.clone(),
            layer: rail.layer.clone(),
            rect: rail.rect.clone(),
            cell: false,
            site_key: String::new(),
            optional_site: false,
            site_region: None,
            continues: false,
        }),
    );
    recorder.routing.write(std::slice::from_ref(&t));
    candidate
}

#[cfg(test)]
#[path = "access_tests.rs"]
mod tests;
