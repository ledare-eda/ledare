// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Statement, connectivity and picture validation for schematics
//! (proposals/done/schematic_geometry.md, "The checks").

use std::collections::{BTreeMap, BTreeSet};

use schematic_words::{Name, Net, extracted_device_name};
use symbol_rust_proto::ledare::schematic as symbol_proto;

use crate::coords::{Direction, GridBox, GridPoint, Transform, Turn};
use crate::input::{
    Connectivity, ConnectivityInput, ConnectivityPort, DeviceKind, EntryKind, GeometryError,
    LabelAt, LabelInput, PartKind, PartPlace, PinPlace, PinRef, PortAt, PortDirection, PortInput,
    PortRole, SceneInput, SourceSpan, WireInput, WireStep, default_bulk_nets,
    implicit_bulk_part_indices, part_places_with_implicit,
};
use crate::symbols::{flag_symbol, flag_symbol_id};
use crate::wire::{ResolvedWire, Segment, resolve_wire_steps};

/// How a resolved label is drawn.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum ResolvedLabelKind {
    Net,
    Supply,
    Ground,
}

/// A resolved label ready for style checks and `Scene` emission.
#[derive(Clone, Debug)]
pub(crate) struct ResolvedLabel {
    pub label_idx: usize,
    pub net: String,
    pub at: GridPoint,
    pub kind: ResolvedLabelKind,
    pub side: Direction,
    pub pin: Option<PinRef>,
    pub pin_dir: Option<Direction>,
    pub stub_from: Option<GridPoint>,
    pub elbow: bool,
    /// True when this `Part.b` label is suppressed by Option 3 (implicit
    /// default-rail bulk on a 3-terminal MOSFET): still marks its pin for
    /// multi-piece net checks, but is omitted from `Scene.labels` and visual
    /// style notes.
    pub implicit: bool,
    pub source: Option<SourceSpan>,
}

/// A resolved port flag ready for clearance checks, style checks, and `Scene`
/// emission.
#[derive(Clone, Debug)]
pub(crate) struct ResolvedFlag {
    pub port_idx: usize,
    pub port: String,
    pub direction: PortDirection,
    pub symbol_id: String,
    pub at: GridPoint,
    pub facing: Direction,
    pub box_world: GridBox,
    pub pin: Option<PinRef>,
    pub attached_part: Option<usize>,
    pub stub_from: Option<GridPoint>,
    pub source: Option<SourceSpan>,
}

/// A resolved junction dot where >= 3 wire segments of one net meet.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct ResolvedJunction {
    pub net: String,
    pub at: GridPoint,
    pub degree: u32,
}

/// Complete checked intermediate representation of a schematic picture.
pub(crate) struct CheckedScene<'a> {
    pub input: &'a SceneInput,
    pub parts: Vec<PartPlace>,
    pub part_index: BTreeMap<String, usize>,
    pub pin_nets: Vec<Vec<(String, String)>>,
    pub wires: Vec<ResolvedWire>,
    pub labels: Vec<ResolvedLabel>,
    pub flags: Vec<ResolvedFlag>,
    pub junctions: Vec<ResolvedJunction>,
    pub port_roles: BTreeMap<String, PortRole>,
    pub used_symbols: BTreeMap<String, symbol_proto::Symbol>,
    /// Default PMOS bulk rail name if at least one PMOS part hid its bulk.
    pub implicit_pmos_bulk: Option<String>,
    /// Default NMOS bulk rail name if at least one NMOS part hid its bulk.
    pub implicit_nmos_bulk: Option<String>,
    /// Default ground rail name if at least one PDK resistor hid its body.
    pub implicit_resistor_body: Option<String>,
}

/// Turn that rotates a base right-facing flag symbol to face `facing`.
fn flag_turn(facing: Direction) -> Turn {
    match facing {
        Direction::Right => Turn::D0,
        Direction::Up => Turn::D90,
        Direction::Left => Turn::D180,
        Direction::Down => Turn::D270,
    }
}

/// Computes the world bounding box of a flag placed at `at` facing `facing`,
/// returning `None` if it overflows `i32` grid coordinates.
fn flag_world_box(direction: PortDirection, at: GridPoint, facing: Direction) -> Option<GridBox> {
    let base = flag_symbol(direction);
    let base_box = base
        .r#box
        .as_option()
        .map(GridBox::from_proto)
        .unwrap_or_else(|| GridBox::new(0, -1, 2, 1));
    Transform::new(at, false, flag_turn(facing)).apply_box(base_box)
}

/// Registers a symbol id into `used_symbols`, refusing any conflicting
/// definition for an already-registered id.
fn register_symbol(
    used_symbols: &mut BTreeMap<String, symbol_proto::Symbol>,
    id: &str,
    sym: &symbol_proto::Symbol,
    entry: EntryKind,
    source: Option<SourceSpan>,
    context: &str,
    errors: &mut Vec<GeometryError>,
) {
    if let Some(existing) = used_symbols.get(id) {
        if existing != sym {
            errors.push(GeometryError::new(
                entry,
                source,
                format!("{context} uses symbol id `{id}` with a different symbol definition"),
            ));
        }
    } else {
        used_symbols.insert(id.to_string(), sym.clone());
    }
}

/// Whether `net_name` has the exact two-identifier pin form `<Name>.<Name>`
/// (e.g. `M1.d`), as opposed to legacy dotted bus/hierarchical net names such
/// as `bus[0].tap` or `a.b.c`.
fn is_pin_form_net_name(net_name: &str) -> bool {
    let Some((part, pin)) = net_name.split_once('.') else {
        return false;
    };
    Name::part(part).is_ok() && Name::port(pin).is_ok()
}

/// Borrowed electrical part description shared between connectivity-only
/// resolution and full scene resolution.
struct StatementPart<'a> {
    name: &'a str,
    pins: Vec<&'a str>,
    source: Option<SourceSpan>,
}

/// Output of the shared statement & connectivity resolver.
struct StatementResolution {
    part_index: BTreeMap<String, usize>,
    pin_nets: Vec<Vec<(String, String)>>,
    net_pins: BTreeMap<String, Vec<PinRef>>,
    port_roles: BTreeMap<String, PortRole>,
    port_points: BTreeMap<String, GridPoint>,
    port_wire_ends: BTreeMap<usize, Vec<(usize, bool)>>,
    label_nets_present: BTreeSet<String>,
    wire_stmt_ok: Vec<bool>,
}

/// Shared statement & connectivity resolver called by both
/// [`check_connectivity`] and [`check_scene`].
#[allow(clippy::too_many_arguments)]
fn resolve_statements(
    ports: &[PortInput],
    parts: &[StatementPart<'_>],
    parts_ok: bool,
    wires: &[WireInput],
    labels: &[LabelInput],
    absent_parts: &BTreeMap<String, String>,
    ground_net: Option<&str>,
    check_nets_rule: bool,
    errors: &mut Vec<GeometryError>,
) -> StatementResolution {
    let mut part_index: BTreeMap<String, usize> = BTreeMap::new();
    let mut pin_lookup: BTreeMap<(&str, &str), (usize, usize)> = BTreeMap::new();
    for (idx, part) in parts.iter().enumerate() {
        part_index.insert(part.name.to_string(), idx);
        for (p_idx, &pin) in part.pins.iter().enumerate() {
            pin_lookup.insert((part.name, pin), (idx, p_idx));
        }
    }

    // 1. Validate ports.
    let mut port_index: BTreeMap<&str, usize> = BTreeMap::new();
    let mut port_roles: BTreeMap<String, PortRole> = BTreeMap::new();
    let mut port_points: BTreeMap<String, GridPoint> = BTreeMap::new();

    type PinClaim = (String, EntryKind, Option<SourceSpan>);
    let mut pin_claims: BTreeMap<(usize, usize), Vec<PinClaim>> = BTreeMap::new();

    for (idx, port) in ports.iter().enumerate() {
        let entry = EntryKind::Port(idx);
        if let Err(e) = Name::port(&port.name) {
            errors.push(GeometryError::new(entry, port.source, e.to_string()));
        }
        if port_index.insert(port.name.as_str(), idx).is_some() {
            errors.push(GeometryError::new(
                entry,
                port.source,
                format!("duplicate port `{}`", port.name),
            ));
        }
        port_roles.insert(port.name.clone(), port.role);

        match &port.at {
            Some(PortAt::Point(pt)) => {
                port_points.insert(port.name.clone(), *pt);
            }
            Some(PortAt::Pin(pin_ref)) if parts_ok => {
                match lookup_pin_or_error(
                    pin_ref,
                    &part_index,
                    parts,
                    &pin_lookup,
                    absent_parts,
                    entry,
                    port.source,
                    &format!("port `{}`", port.name),
                ) {
                    Ok(key) => {
                        pin_claims.entry(key).or_default().push((
                            port.name.clone(),
                            entry,
                            port.source,
                        ));
                    }
                    Err(e) => errors.push(e),
                }
            }
            Some(PortAt::Pin(_)) | None => {}
        }
    }

    // Track all named nets for validation and hints.
    let mut mentioned_nets: BTreeMap<String, (EntryKind, Option<SourceSpan>)> = BTreeMap::new();

    // 2. Validate labels' statements.
    let mut label_nets_present: BTreeSet<String> = BTreeSet::new();
    for (idx, label) in labels.iter().enumerate() {
        let entry = EntryKind::Label(idx);
        if let Err(e) = Net::new(&label.net) {
            errors.push(GeometryError::new(entry, label.source, e.to_string()));
        } else {
            mentioned_nets
                .entry(label.net.clone())
                .or_insert((entry, label.source));
        }
        label_nets_present.insert(label.net.clone());

        let kind = label_kind_of(&label.net, &port_roles, ground_net);
        if matches!(kind, ResolvedLabelKind::Supply | ResolvedLabelKind::Ground)
            && label.side.is_some()
        {
            errors.push(GeometryError::new(
                entry,
                label.source,
                format!(
                    "label for {} net `{}` takes no `side`: it is always drawn upright",
                    match kind {
                        ResolvedLabelKind::Supply => "supply",
                        ResolvedLabelKind::Ground => "ground",
                        ResolvedLabelKind::Net => unreachable!(),
                    },
                    label.net
                ),
            ));
        }

        if let LabelAt::Pin(pin_ref) = &label.at
            && parts_ok
        {
            match lookup_pin_or_error(
                pin_ref,
                &part_index,
                parts,
                &pin_lookup,
                absent_parts,
                entry,
                label.source,
                &format!("label for net `{}`", label.net),
            ) {
                Ok(key) => {
                    pin_claims.entry(key).or_default().push((
                        label.net.clone(),
                        entry,
                        label.source,
                    ));
                }
                Err(e) => errors.push(e),
            }
        }
    }

    // 3. Validate wires' statements.
    let mut port_wire_ends: BTreeMap<usize, Vec<(usize, bool)>> = BTreeMap::new();
    let mut wire_stmt_ok: Vec<bool> = Vec::with_capacity(wires.len());

    for (idx, wire) in wires.iter().enumerate() {
        let entry = EntryKind::Wire(idx);
        let mut stmt_ok = true;

        if let Err(e) = Net::new(&wire.net) {
            errors.push(GeometryError::new(entry, wire.source, e.to_string()));
            stmt_ok = false;
        } else {
            mentioned_nets
                .entry(wire.net.clone())
                .or_insert((entry, wire.source));
        }

        if wire.steps.len() < 2 {
            errors.push(GeometryError::new(
                entry,
                wire.source,
                format!(
                    "wire for net `{}` has {} step(s): a wire needs at least two steps",
                    wire.net,
                    wire.steps.len()
                ),
            ));
            wire_stmt_ok.push(false);
            continue;
        }

        let last_step_idx = wire.steps.len() - 1;
        let starts_on_track = matches!(wire.steps[0], WireStep::Track(_));
        for (step_idx, step) in wire.steps.iter().enumerate() {
            let is_end = step_idx == 0 || step_idx == last_step_idx;
            match step {
                WireStep::Pin(pin_ref) => {
                    if !is_end {
                        errors.push(GeometryError::new(
                            entry,
                            wire.source,
                            format!(
                                "wire for net `{}` places pin `{pin_ref}` in the middle of its steps: only tracks may appear between ends",
                                wire.net
                            ),
                        ));
                        stmt_ok = false;
                    } else if parts_ok {
                        match lookup_pin_or_error(
                            pin_ref,
                            &part_index,
                            parts,
                            &pin_lookup,
                            absent_parts,
                            entry,
                            wire.source,
                            &format!("wire for net `{}`", wire.net),
                        ) {
                            Ok(key) => {
                                if !starts_on_track {
                                    pin_claims.entry(key).or_default().push((
                                        wire.net.clone(),
                                        entry,
                                        wire.source,
                                    ));
                                }
                            }
                            Err(e) => {
                                errors.push(e);
                                stmt_ok = false;
                            }
                        }
                    }
                }
                WireStep::Port(port_name) => {
                    if !is_end {
                        errors.push(GeometryError::new(
                            entry,
                            wire.source,
                            format!(
                                "wire for net `{}` places `port(\"{port_name}\")` in the middle of its steps: a port flag may only be at the start or end",
                                wire.net
                            ),
                        ));
                        stmt_ok = false;
                        continue;
                    }
                    let Some(&p_idx) = port_index.get(port_name.as_str()) else {
                        errors.push(GeometryError::new(
                            entry,
                            wire.source,
                            format!(
                                "wire for net `{}` names `port(\"{port_name}\")`, which is no port of the module",
                                wire.net
                            ),
                        ));
                        stmt_ok = false;
                        continue;
                    };
                    if wire.net != *port_name {
                        errors.push(GeometryError::new(
                            entry,
                            wire.source,
                            format!(
                                "wire for net `{}` names `port(\"{port_name}\")`, which belongs to port `{port_name}`",
                                wire.net
                            ),
                        ));
                        stmt_ok = false;
                    }
                    match &ports[p_idx].at {
                        None => {
                            errors.push(GeometryError::new(
                                entry,
                                wire.source,
                                format!(
                                    "wire for net `{}` names `port(\"{port_name}\")`, but port `{port_name}` states no `at`",
                                    wire.net
                                ),
                            ));
                            stmt_ok = false;
                        }
                        Some(PortAt::Pin(pin_ref)) => {
                            errors.push(GeometryError::new(
                                entry,
                                wire.source,
                                format!(
                                    "wire for net `{}` names `port(\"{port_name}\")`, but port `{port_name}` is placed at pin `{pin_ref}` (not a point)",
                                    wire.net
                                ),
                            ));
                            stmt_ok = false;
                        }
                        Some(PortAt::Point(_)) => {
                            if !starts_on_track {
                                port_wire_ends
                                    .entry(p_idx)
                                    .or_default()
                                    .push((idx, step_idx == 0));
                            }
                        }
                    }
                }
                WireStep::Point(pt) => {
                    if !is_end {
                        errors.push(GeometryError::new(
                            entry,
                            wire.source,
                            format!(
                                "wire for net `{}` places point {pt} in the middle of its steps: only tracks may appear between ends",
                                wire.net
                            ),
                        ));
                        stmt_ok = false;
                    }
                }
                WireStep::Track(track) => {
                    if step_idx == 0 {
                        errors.push(GeometryError::new(
                            entry,
                            wire.source,
                            format!(
                                "wire for net `{}` cannot start on track `{track}`: start at a pin, port flag, or point",
                                wire.net
                            ),
                        ));
                        stmt_ok = false;
                    }
                }
            }
        }
        wire_stmt_ok.push(stmt_ok);
    }

    // Refuse multiple wire ends at the same port flag.
    for (&p_idx, ends) in &port_wire_ends {
        if ends.len() > 1 {
            let port = &ports[p_idx];
            let second_wire_idx = ends[1].0;
            errors.push(GeometryError::new(
                EntryKind::Wire(second_wire_idx),
                wires[second_wire_idx].source,
                format!(
                    "more than one wire ends at port flag `{}`: join the second wire onto the first wire instead",
                    port.name
                ),
            ));
        }
    }

    // 4. Connectivity: pin on 0 or 2+ nets, exact `<Name>.<Name>` pin-named
    //    net rule, and nets' rule.
    let mut pin_nets: Vec<Vec<(String, String)>> = Vec::with_capacity(parts.len());
    let mut net_pins_with_idx: BTreeMap<String, Vec<(String, String, usize)>> = BTreeMap::new();

    if parts_ok {
        for (p_idx, part) in parts.iter().enumerate() {
            let mut row = Vec::with_capacity(part.pins.len());
            for (pin_i, &pin_name) in part.pins.iter().enumerate() {
                let claims = pin_claims.get(&(p_idx, pin_i));
                match claims {
                    None => {
                        errors.push(GeometryError::new(
                            EntryKind::Part(p_idx),
                            part.source,
                            format!(
                                "pin `{pin_name}` of `{}` is on no net: connect it with a wire, a label, or a port flag",
                                part.name
                            ),
                        ));
                        row.push((pin_name.to_string(), String::new()));
                    }
                    Some(list) => {
                        let distinct: BTreeSet<&str> =
                            list.iter().map(|(n, _, _)| n.as_str()).collect();
                        if distinct.len() > 1 {
                            let names: Vec<String> =
                                distinct.iter().map(|n| format!("`{n}`")).collect();
                            let (_, entry, src) = list[1];
                            errors.push(GeometryError::new(
                                entry,
                                src,
                                format!(
                                    "pin `{}.{pin_name}` is placed on multiple nets ({})",
                                    part.name,
                                    names.join(", ")
                                ),
                            ));
                        }
                        let net_name = list[0].0.clone();
                        net_pins_with_idx
                            .entry(net_name.clone())
                            .or_default()
                            .push((part.name.to_string(), pin_name.to_string(), p_idx));
                        row.push((pin_name.to_string(), net_name));
                    }
                }
            }
            pin_nets.push(row);
        }

        // Exact `<Name>.<Name>` pin-named net form check.
        for (net_name, &(entry, src)) in &mentioned_nets {
            if is_pin_form_net_name(net_name) {
                let pins_on_net = net_pins_with_idx.get(net_name);
                let first_pin = pins_on_net.and_then(|pins| {
                    pins.iter()
                        .map(|(part, pin, _)| format!("{part}.{pin}"))
                        .min()
                });
                let named_pin_present = pins_on_net.is_some_and(|pins| {
                    pins.iter()
                        .any(|(part, pin, _)| format!("{part}.{pin}") == *net_name)
                });
                match first_pin {
                    Some(ref first) if first == net_name => {}
                    Some(first) if !named_pin_present => {
                        errors.push(GeometryError::new(
                            entry,
                            src,
                            format!(
                                "net `{net_name}` uses pin-name form, but that pin is not on the net (its alphabetically first pin is `{first}`)"
                            ),
                        ));
                    }
                    Some(first) => {
                        errors.push(GeometryError::new(
                            entry,
                            src,
                            format!(
                                "net `{net_name}` uses pin-name form, but its alphabetically first pin is `{first}`"
                            ),
                        ));
                    }
                    None => {
                        errors.push(GeometryError::new(
                            entry,
                            src,
                            format!(
                                "net `{net_name}` uses pin-name form, but that pin is not on the net"
                            ),
                        ));
                    }
                }
            }
        }

        // Nets' rule (enabled for `.schi`, disabled for `.bench` fixtures).
        if check_nets_rule {
            let all_known_nets: BTreeSet<&str> = net_pins_with_idx
                .keys()
                .map(String::as_str)
                .chain(port_index.keys().copied())
                .collect();

            for (net_name, pins) in &net_pins_with_idx {
                if !port_index.contains_key(net_name.as_str()) && pins.len() < 2 {
                    let (ref part, ref pin, p_idx) = pins[0];
                    let hint = nearest_net_hint(net_name, &all_known_nets);
                    errors.push(GeometryError::new(
                        EntryKind::Part(p_idx),
                        parts[p_idx].source,
                        format!(
                            "net `{net_name}` is on one pin, `{pin}` of `{part}`, and a net that is no port must be on two pins at least{hint}"
                        ),
                    ));
                }
            }

            // Also check any mentioned non-port net on 0 pins.
            for (net_name, &(entry, src)) in &mentioned_nets {
                if !port_index.contains_key(net_name.as_str())
                    && !net_pins_with_idx.contains_key(net_name)
                {
                    let hint = nearest_net_hint(net_name, &all_known_nets);
                    errors.push(GeometryError::new(
                        entry,
                        src,
                        format!(
                            "net `{net_name}` is on no pin, and a net that is no port must be on two pins at least{hint}"
                        ),
                    ));
                }
            }

            // Nets that differ only in case, which SPICE reads as one net,
            // at the later spelling's port, label or wire, or else its first
            // pin. A `.bench` fixture's are its format's to refuse
            // (ledare/spec/format/geometry.rs).
            let mut by_lower: BTreeMap<String, &str> = BTreeMap::new();
            for &net_name in &all_known_nets {
                let earlier = *by_lower
                    .entry(net_name.to_ascii_lowercase())
                    .or_insert(net_name);
                if earlier == net_name {
                    continue;
                }
                let (entry, src) = if let Some(&idx) = port_index.get(net_name) {
                    (EntryKind::Port(idx), ports[idx].source)
                } else if let Some(&stated) = mentioned_nets.get(net_name) {
                    stated
                } else {
                    let p_idx = net_pins_with_idx[net_name][0].2;
                    (EntryKind::Part(p_idx), parts[p_idx].source)
                };
                errors.push(GeometryError::new(
                    entry,
                    src,
                    format!(
                        "net `{net_name}` differs from net `{earlier}` only in case, which SPICE does not distinguish: name them apart"
                    ),
                ));
            }

            // Nets that begin with a name that the extraction gives a
            // device (decisions/schematics.md, "A manufacturable module's
            // net doesn't begin with a name that the extraction gives a
            // device"), at its port, label or wire, or else its first pin.
            for &net_name in &all_known_nets {
                let Some(why) = extracted_device_name(net_name) else {
                    continue;
                };
                let (entry, src) = if let Some(&idx) = port_index.get(net_name) {
                    (EntryKind::Port(idx), ports[idx].source)
                } else if let Some(&stated) = mentioned_nets.get(net_name) {
                    stated
                } else {
                    let p_idx = net_pins_with_idx[net_name][0].2;
                    (EntryKind::Part(p_idx), parts[p_idx].source)
                };
                errors.push(GeometryError::new(
                    entry,
                    src,
                    format!("net `{net_name}` {why}; rename it"),
                ));
            }

            for (idx, port) in ports.iter().enumerate() {
                let entry = EntryKind::Port(idx);
                let pins = net_pins_with_idx.get(&port.name);
                let pin_count = pins.map_or(0, Vec::len);
                if port.no_connect && pin_count > 0 {
                    let pin_list: Vec<String> = pins
                        .unwrap()
                        .iter()
                        .map(|(part, pin, _)| format!("`{part}.{pin}`"))
                        .collect();
                    errors.push(GeometryError::new(
                        entry,
                        port.source,
                        format!(
                            "port `{}` is `no_connect = True`, but {} connected to it",
                            port.name,
                            pin_list.join(", ")
                        ),
                    ));
                } else if !port.no_connect && pin_count == 0 {
                    errors.push(GeometryError::new(
                        entry,
                        port.source,
                        format!(
                            "port `{}` is on no pin: connect it or mark `no_connect = True`",
                            port.name
                        ),
                    ));
                }
            }
        }
    }

    let net_pins: BTreeMap<String, Vec<PinRef>> = net_pins_with_idx
        .into_iter()
        .map(|(net, pins)| {
            (
                net,
                pins.into_iter()
                    .map(|(part, pin, _)| PinRef::new(part, pin))
                    .collect(),
            )
        })
        .collect();

    StatementResolution {
        part_index,
        pin_nets,
        net_pins,
        port_roles,
        port_points,
        port_wire_ends,
        label_nets_present,
        wire_stmt_ok,
    }
}

/// Each of `parts`, by its name and source, whose name differs from an
/// earlier part's only in case, which SPICE reads as one name. Its errors
/// leave the parts resolved, as each pin is still found by its exact name,
/// so that the nets' errors come in the same build.
fn part_case_clashes<'a>(
    parts: impl IntoIterator<Item = (&'a str, Option<SourceSpan>)>,
) -> Vec<GeometryError> {
    let mut first: BTreeMap<String, &str> = BTreeMap::new();
    let mut errors = Vec::new();
    for (idx, (name, source)) in parts.into_iter().enumerate() {
        let earlier = *first.entry(name.to_ascii_lowercase()).or_insert(name);
        if earlier != name {
            errors.push(GeometryError::new(
                EntryKind::Part(idx),
                source,
                format!(
                    "part `{name}` differs from part `{earlier}` only in case, which SPICE does not distinguish: name them apart"
                ),
            ));
        }
    }
    errors
}

/// Validates and resolves electrical connectivity from statements and pin
/// tables alone, without requiring symbols, transforms, or picture checks.
pub(crate) fn check_connectivity(
    input: &ConnectivityInput,
) -> Result<Connectivity, Vec<GeometryError>> {
    let mut errors: Vec<GeometryError> = Vec::new();
    let mut seen_parts: BTreeSet<&str> = BTreeSet::new();
    let mut stmt_parts: Vec<StatementPart<'_>> = Vec::with_capacity(input.parts.len());

    for (idx, part) in input.parts.iter().enumerate() {
        let entry = EntryKind::Part(idx);
        if let Err(err) = Name::part(&part.name) {
            errors.push(GeometryError::new(entry, part.source, err.to_string()));
        }
        if !seen_parts.insert(part.name.as_str()) {
            errors.push(GeometryError::new(
                entry,
                part.source,
                format!("duplicate part name `{}`", part.name),
            ));
        }
        let mut seen_pins: BTreeSet<&str> = BTreeSet::new();
        for pin in &part.pins {
            if let Err(err) = Name::port(pin) {
                errors.push(GeometryError::new(
                    entry,
                    part.source,
                    format!("part `{}` has invalid pin name: {err}", part.name),
                ));
            }
            if !seen_pins.insert(pin.as_str()) {
                errors.push(GeometryError::new(
                    entry,
                    part.source,
                    format!("part `{}` names pin `{pin}` more than once", part.name),
                ));
            }
        }
        stmt_parts.push(StatementPart {
            name: part.name.as_str(),
            pins: part.pins.iter().map(String::as_str).collect(),
            source: part.source,
        });
    }

    let parts_ok = errors.is_empty();
    errors.extend(part_case_clashes(
        input
            .parts
            .iter()
            .map(|part| (part.name.as_str(), part.source)),
    ));
    let stmts = resolve_statements(
        &input.ports,
        &stmt_parts,
        parts_ok,
        &input.wires,
        &input.labels,
        &input.absent_parts,
        input.ground_net.as_deref(),
        input.check_nets_rule,
        &mut errors,
    );

    if !errors.is_empty() {
        return Err(errors);
    }

    let pin_nets = input
        .parts
        .iter()
        .zip(stmts.pin_nets)
        .map(|(part, row)| (part.name.clone(), row))
        .collect();
    let ports = input
        .ports
        .iter()
        .map(|p| ConnectivityPort {
            name: p.name.clone(),
            direction: p.direction,
            role: p.role,
            no_connect: p.no_connect,
        })
        .collect();

    Ok(Connectivity {
        pin_nets,
        nets: stmts.net_pins,
        ports,
    })
}

/// Runs all statement, wire-chaining, connectivity, and picture checks on
/// `input`.
pub(crate) fn check_scene(input: &SceneInput) -> Result<CheckedScene<'_>, Vec<GeometryError>> {
    let mut errors: Vec<GeometryError> = Vec::new();

    // -----------------------------------------------------------------------
    // 1. Identify implicit-bulk MOSFETs, validate parts, and resolve places.
    // -----------------------------------------------------------------------
    let (default_pmos_bulk, default_nmos_bulk) =
        default_bulk_nets(&input.ports, input.ground_net.as_deref());
    let implicit_parts = implicit_bulk_part_indices(
        &input.ports,
        &input.parts,
        &input.wires,
        &input.labels,
        input.ground_net.as_deref(),
    );
    let parts = match part_places_with_implicit(&input.parts, &implicit_parts) {
        Ok(p) => p,
        Err(errs) => {
            errors.extend(errs);
            Vec::new()
        }
    };
    let parts_ok = parts.len() == input.parts.len();
    errors.extend(part_case_clashes(
        input
            .parts
            .iter()
            .map(|part| (part.name.as_str(), part.source)),
    ));

    let mut pin_lookup: BTreeMap<(&str, &str), (usize, usize)> = BTreeMap::new();
    let mut used_symbols: BTreeMap<String, symbol_proto::Symbol> = BTreeMap::new();
    let mut stmt_parts: Vec<StatementPart<'_>> = Vec::with_capacity(parts.len());

    for (idx, part) in parts.iter().enumerate() {
        for (p_idx, pin) in part.pins.iter().enumerate() {
            pin_lookup.insert((part.name.as_str(), pin.name.as_str()), (idx, p_idx));
        }
        if part.box_world.reaches_negative() {
            errors.push(GeometryError::new(
                EntryKind::Part(idx),
                input.parts[idx].source,
                format!(
                    "part `{}` symbol box {} reaches a negative coordinate",
                    part.name, part.box_world
                ),
            ));
        }
        register_symbol(
            &mut used_symbols,
            &part.symbol_id,
            &part.symbol,
            EntryKind::Part(idx),
            input.parts[idx].source,
            &format!("part `{}`", part.name),
            &mut errors,
        );
        stmt_parts.push(StatementPart {
            name: part.name.as_str(),
            pins: part.pins.iter().map(|p| p.name.as_str()).collect(),
            source: input.parts[idx].source,
        });
    }

    // -----------------------------------------------------------------------
    // 2. Run the shared statement and connectivity resolver.
    // -----------------------------------------------------------------------
    let stmts = resolve_statements(
        &input.ports,
        &stmt_parts,
        parts_ok,
        &input.wires,
        &input.labels,
        &input.absent_parts,
        input.ground_net.as_deref(),
        input.check_nets_rule,
        &mut errors,
    );

    // -----------------------------------------------------------------------
    // 3. Picture-level coordinate checks on ports and labels, and port
    //    visibility rule (flag or label required on non-no_connect ports).
    // -----------------------------------------------------------------------
    for (idx, port) in input.ports.iter().enumerate() {
        let entry = EntryKind::Port(idx);
        if let Some(PortAt::Point(pt)) = &port.at
            && (pt.x < 0 || pt.y < 0)
        {
            errors.push(GeometryError::new(
                entry,
                port.source,
                format!("port `{}` has negative coordinate {pt}", port.name),
            ));
        }
        if !port.no_connect
            && port.at.is_none()
            && !stmts.label_nets_present.contains(port.name.as_str())
        {
            errors.push(GeometryError::new(
                entry,
                port.source,
                format!(
                    "port `{}` has neither a flag (`at = ...`) nor a label of its net",
                    port.name
                ),
            ));
        }
    }

    for (idx, label) in input.labels.iter().enumerate() {
        if let LabelAt::Point(pt) = &label.at
            && (pt.x < 0 || pt.y < 0)
        {
            errors.push(GeometryError::new(
                EntryKind::Label(idx),
                label.source,
                format!("label for net `{}` has negative coordinate {pt}", label.net),
            ));
        }
    }

    // -----------------------------------------------------------------------
    // 4. Resolve wire tracks into concrete bend points and segments.
    // -----------------------------------------------------------------------
    let mut resolved_wires: Vec<ResolvedWire> = Vec::new();
    let mut any_wire_failed = false;

    for (idx, wire) in input.wires.iter().enumerate() {
        if !stmts.wire_stmt_ok[idx] || !parts_ok {
            any_wire_failed = true;
            continue;
        }
        match resolve_wire_steps(
            idx,
            &wire.net,
            &wire.steps,
            |pin_ref| {
                let &(p_idx, pin_i) =
                    pin_lookup.get(&(pin_ref.part.as_str(), pin_ref.pin.as_str()))?;
                let part = &parts[p_idx];
                let pin = &part.pins[pin_i];
                let is_mosfet = matches!(
                    part.kind,
                    PartKind::Device(DeviceKind::Nmos | DeviceKind::Pmos)
                );
                Some((pin.at, pin.direction, is_mosfet))
            },
            |port_name| stmts.port_points.get(port_name).copied(),
            wire.source,
        ) {
            Ok(rw) => resolved_wires.push(rw),
            Err(e) => {
                errors.push(e);
                any_wire_failed = true;
            }
        }
    }

    // If parts or wire chaining failed, stop before geometry picture checks to
    // avoid noisy cascading diagnostics from unplaced parts or unresolved wires.
    if !parts_ok || any_wire_failed {
        return Err(errors);
    }

    let part_index = stmts.part_index;
    let pin_nets = stmts.pin_nets;
    let port_roles = stmts.port_roles;
    let port_wire_ends = stmts.port_wire_ends;

    // Index resolved wires by wire_idx.
    let wire_by_idx: BTreeMap<usize, usize> = resolved_wires
        .iter()
        .enumerate()
        .map(|(pos, rw)| (rw.wire_idx, pos))
        .collect();

    // -----------------------------------------------------------------------
    // 5. Resolve port flags (facing, world box, interior-pin stub).
    // -----------------------------------------------------------------------
    let mut resolved_flags: Vec<ResolvedFlag> = Vec::new();
    for (idx, port) in input.ports.iter().enumerate() {
        let entry = EntryKind::Port(idx);
        match &port.at {
            None => {}
            Some(PortAt::Point(pt)) => {
                let ends = port_wire_ends.get(&idx).map(Vec::as_slice).unwrap_or(&[]);
                if ends.is_empty() {
                    errors.push(GeometryError::new(
                        entry,
                        port.source,
                        format!("port flag `{}` at {pt} is reached by no wire", port.name),
                    ));
                    continue;
                }
                if ends.len() > 1 {
                    // Already reported above.
                    continue;
                }
                let (w_idx, is_start) = ends[0];
                let rw = &resolved_wires[wire_by_idx[&w_idx]];
                let facing = flag_facing_from_wire(rw, is_start);
                let Some(box_world) = flag_world_box(port.direction, *pt, facing) else {
                    errors.push(GeometryError::new(
                        entry,
                        port.source,
                        format!(
                            "port flag `{}` box overflows i32 grid coordinates at {pt}",
                            port.name
                        ),
                    ));
                    continue;
                };
                if box_world.reaches_negative() {
                    errors.push(GeometryError::new(
                        entry,
                        port.source,
                        format!(
                            "port flag `{}` box {box_world} reaches a negative coordinate",
                            port.name
                        ),
                    ));
                }
                let sym_id = flag_symbol_id(port.direction).to_string();
                let flag_sym = flag_symbol(port.direction);
                register_symbol(
                    &mut used_symbols,
                    &sym_id,
                    &flag_sym,
                    entry,
                    port.source,
                    &format!("port flag `{}`", port.name),
                    &mut errors,
                );
                resolved_flags.push(ResolvedFlag {
                    port_idx: idx,
                    port: port.name.clone(),
                    direction: port.direction,
                    symbol_id: sym_id,
                    at: *pt,
                    facing,
                    box_world,
                    pin: None,
                    attached_part: None,
                    stub_from: None,
                    source: port.source,
                });
            }
            Some(PortAt::Pin(pin_ref)) => {
                let Some(&(p_idx, pin_i)) =
                    pin_lookup.get(&(pin_ref.part.as_str(), pin_ref.pin.as_str()))
                else {
                    continue;
                };
                let pin = &parts[p_idx].pins[pin_i];
                let (at, stub_from) = if pin.inside_box {
                    (pin.box_edge, Some(pin.at))
                } else {
                    (pin.at, None)
                };
                let facing = pin.direction;
                let Some(box_world) = flag_world_box(port.direction, at, facing) else {
                    errors.push(GeometryError::new(
                        entry,
                        port.source,
                        format!(
                            "port flag `{}` box overflows i32 grid coordinates at {at}",
                            port.name
                        ),
                    ));
                    continue;
                };
                if box_world.reaches_negative() {
                    errors.push(GeometryError::new(
                        entry,
                        port.source,
                        format!(
                            "port flag `{}` box {box_world} reaches a negative coordinate",
                            port.name
                        ),
                    ));
                }
                let sym_id = flag_symbol_id(port.direction).to_string();
                let flag_sym = flag_symbol(port.direction);
                register_symbol(
                    &mut used_symbols,
                    &sym_id,
                    &flag_sym,
                    entry,
                    port.source,
                    &format!("port flag `{}`", port.name),
                    &mut errors,
                );
                resolved_flags.push(ResolvedFlag {
                    port_idx: idx,
                    port: port.name.clone(),
                    direction: port.direction,
                    symbol_id: sym_id,
                    at,
                    facing,
                    box_world,
                    pin: Some(pin_ref.clone()),
                    attached_part: Some(p_idx),
                    stub_from,
                    source: port.source,
                });
            }
        }
    }

    // -----------------------------------------------------------------------
    // 7. Resolve labels (place, stub, elbow, side) and check labels on wires.
    // -----------------------------------------------------------------------
    let mut resolved_labels: Vec<ResolvedLabel> = Vec::with_capacity(input.labels.len());
    for (idx, label) in input.labels.iter().enumerate() {
        let entry = EntryKind::Label(idx);
        let kind = label_kind_of(&label.net, &port_roles, input.ground_net.as_deref());
        match &label.at {
            LabelAt::Pin(pin_ref) => {
                let Some(&(p_idx, pin_i)) =
                    pin_lookup.get(&(pin_ref.part.as_str(), pin_ref.pin.as_str()))
                else {
                    continue;
                };
                let pin = &parts[p_idx].pins[pin_i];
                let (at, stub_from) = if pin.inside_box {
                    (pin.box_edge, Some(pin.at))
                } else {
                    (pin.at, None)
                };
                let implicit_pin = match parts[p_idx].kind {
                    PartKind::Device(DeviceKind::Nmos | DeviceKind::Pmos) => "b",
                    PartKind::Device(DeviceKind::Resistor) => "body",
                    _ => "",
                };
                let implicit = !implicit_pin.is_empty()
                    && pin_ref.pin == implicit_pin
                    && implicit_parts.contains(&p_idx);
                let (side, elbow) = match kind {
                    ResolvedLabelKind::Supply => (Direction::Up, pin.direction.is_horizontal()),
                    ResolvedLabelKind::Ground => (Direction::Down, pin.direction.is_horizontal()),
                    ResolvedLabelKind::Net => (label.side.unwrap_or(pin.direction), false),
                };
                resolved_labels.push(ResolvedLabel {
                    label_idx: idx,
                    net: label.net.clone(),
                    at,
                    kind,
                    side,
                    pin: Some(pin_ref.clone()),
                    pin_dir: Some(pin.direction),
                    stub_from,
                    elbow,
                    implicit,
                    source: label.source,
                });
            }
            LabelAt::Point(pt) => {
                for part in &parts {
                    if part.box_world.strictly_contains(*pt) {
                        errors.push(GeometryError::new(
                            entry,
                            label.source,
                            format!(
                                "label for net `{}` at {pt} stands inside symbol `{}`'s box {}",
                                label.net, part.name, part.box_world
                            ),
                        ));
                    }
                }
                let on_wire = resolved_wires.iter().any(|w| {
                    w.net == label.net && w.segments.iter().any(|s| s.contains_point(*pt))
                });
                if !on_wire {
                    let near = nearest_thing_of_net(
                        &label.net,
                        *pt,
                        None,
                        &resolved_wires,
                        &parts,
                        &pin_nets,
                        &resolved_flags,
                    );
                    errors.push(GeometryError::new(
                        entry,
                        label.source,
                        format!(
                            "label for net `{}` at {pt} is not on any wire of `{}`{near}",
                            label.net, label.net
                        ),
                    ));
                }
                let side = match kind {
                    ResolvedLabelKind::Supply => Direction::Up,
                    ResolvedLabelKind::Ground => Direction::Down,
                    ResolvedLabelKind::Net => label.side.unwrap_or_else(|| {
                        default_point_label_side(&label.net, *pt, &resolved_wires)
                    }),
                };
                resolved_labels.push(ResolvedLabel {
                    label_idx: idx,
                    net: label.net.clone(),
                    at: *pt,
                    kind,
                    side,
                    pin: None,
                    pin_dir: None,
                    stub_from: None,
                    elbow: false,
                    implicit: false,
                    source: label.source,
                });
            }
        }
    }

    // -----------------------------------------------------------------------
    // 8. Picture geometry checks.
    // -----------------------------------------------------------------------

    // 8a. Symbol-to-symbol clearance (parts & flags, including text_room).
    check_symbol_clearances(input, &parts, &resolved_flags, &mut errors);

    // 8b. Wire vs symbol boxes (parts & flags).
    for rw in &resolved_wires {
        check_wire_vs_boxes(rw, &parts, &part_index, &resolved_flags, &mut errors);
    }

    // 8c. Cross-net touches (wire-wire, wire-pin/label/flag, pin/label/flag-pin/label/flag).
    check_cross_net_touches(
        &resolved_wires,
        &parts,
        &pin_nets,
        &resolved_labels,
        &resolved_flags,
        &mut errors,
    );

    // 8d. Same-net stretch overlaps across wires.
    for i in 0..resolved_wires.len() {
        for j in (i + 1)..resolved_wires.len() {
            let w1 = &resolved_wires[i];
            let w2 = &resolved_wires[j];
            if w1.net != w2.net {
                continue;
            }
            for s1 in &w1.segments {
                for s2 in &w2.segments {
                    if s1.collinear_overlap(*s2) {
                        errors.push(GeometryError::new(
                            EntryKind::Wire(w2.wire_idx),
                            w2.source,
                            format!(
                                "wire for net `{}` overlaps another wire of `{}` over the same stretch ({s1} and {s2})",
                                w2.net, w2.net
                            ),
                        ));
                    }
                }
            }
        }
    }

    // 8e. Loose ends on wires.
    check_loose_ends(
        &resolved_wires,
        &parts,
        &pin_nets,
        &resolved_labels,
        &resolved_flags,
        &mut errors,
    );

    // 8f. Disconnected net pieces without a label or port flag on each piece.
    check_net_pieces(
        &resolved_wires,
        &parts,
        &pin_nets,
        &resolved_labels,
        &resolved_flags,
        &mut errors,
    );

    if !errors.is_empty() {
        return Err(errors);
    }

    // -----------------------------------------------------------------------
    // 9. Compute junction dots (degree >= 3, including pins where 2+ wires
    //    meet a pin's inward stem).
    // -----------------------------------------------------------------------
    let junctions = compute_junctions(&resolved_wires, &parts, &pin_nets);

    let mut any_pmos_implicit = false;
    let mut any_nmos_implicit = false;
    let mut any_resistor_implicit = false;
    for &p_idx in &implicit_parts {
        if let Some(part) = parts.get(p_idx) {
            match part.kind {
                PartKind::Device(DeviceKind::Pmos) => any_pmos_implicit = true,
                PartKind::Device(DeviceKind::Nmos) => any_nmos_implicit = true,
                PartKind::Device(DeviceKind::Resistor) => any_resistor_implicit = true,
                _ => {}
            }
        }
    }
    let implicit_pmos_bulk = any_pmos_implicit
        .then(|| default_pmos_bulk.map(str::to_string))
        .flatten();
    let implicit_nmos_bulk = any_nmos_implicit
        .then(|| default_nmos_bulk.map(str::to_string))
        .flatten();
    let implicit_resistor_body = any_resistor_implicit
        .then(|| default_nmos_bulk.map(str::to_string))
        .flatten();

    Ok(CheckedScene {
        input,
        parts,
        part_index,
        pin_nets,
        wires: resolved_wires,
        labels: resolved_labels,
        flags: resolved_flags,
        junctions,
        port_roles,
        used_symbols,
        implicit_pmos_bulk,
        implicit_nmos_bulk,
        implicit_resistor_body,
    })
}

impl CheckedScene<'_> {
    /// Checks whether replacing `self.wires[wire_pos]` with `candidate_steps`
    /// still passes every wire-chaining and picture check (used by the
    /// `REDUNDANT_TRACK` style note).
    pub(crate) fn wire_replacement_passes_checks(
        &self,
        wire_pos: usize,
        candidate_steps: &[WireStep],
    ) -> bool {
        let orig = &self.wires[wire_pos];
        let mut pin_lookup: BTreeMap<(&str, &str), (&PinPlace, bool)> = BTreeMap::new();
        for part in &self.parts {
            let is_mosfet = matches!(
                part.kind,
                PartKind::Device(DeviceKind::Nmos | DeviceKind::Pmos)
            );
            for pin in &part.pins {
                pin_lookup.insert((part.name.as_str(), pin.name.as_str()), (pin, is_mosfet));
            }
        }
        let port_points: BTreeMap<&str, GridPoint> = self
            .input
            .ports
            .iter()
            .filter_map(|p| match p.at {
                Some(PortAt::Point(pt)) => Some((p.name.as_str(), pt)),
                _ => None,
            })
            .collect();

        let Ok(candidate) = resolve_wire_steps(
            orig.wire_idx,
            &orig.net,
            candidate_steps,
            |pin_ref| {
                let &(pin, is_mosfet) =
                    pin_lookup.get(&(pin_ref.part.as_str(), pin_ref.pin.as_str()))?;
                Some((pin.at, pin.direction, is_mosfet))
            },
            |port_name| port_points.get(port_name).copied(),
            orig.source,
        ) else {
            return false;
        };

        // Build updated flag list in case this wire connects to a port flag
        // and changes its facing direction.
        let mut flags = self.flags.clone();
        for flag in &mut flags {
            let is_start = candidate.start_port.as_deref() == Some(flag.port.as_str());
            let is_end = candidate.end_port.as_deref() == Some(flag.port.as_str());
            if is_start || is_end {
                let facing = flag_facing_from_wire(&candidate, is_start);
                let Some(box_world) = flag_world_box(flag.direction, flag.at, facing) else {
                    return false;
                };
                if box_world.reaches_negative() {
                    return false;
                }
                flag.facing = facing;
                flag.box_world = box_world;
            }
        }

        // Build updated wire list.
        let mut wires = self.wires.clone();
        wires[wire_pos] = candidate;

        // Re-run picture checks (clearance if flags moved, wire vs boxes,
        // cross-net touches, same-net overlaps, point labels, loose ends,
        // net pieces).
        let mut errs = Vec::new();
        check_symbol_clearances(self.input, &self.parts, &flags, &mut errs);
        if !errs.is_empty() {
            return false;
        }
        for rw in &wires {
            check_wire_vs_boxes(rw, &self.parts, &self.part_index, &flags, &mut errs);
            if !errs.is_empty() {
                return false;
            }
        }
        check_cross_net_touches(
            &wires,
            &self.parts,
            &self.pin_nets,
            &self.labels,
            &flags,
            &mut errs,
        );
        if !errs.is_empty() {
            return false;
        }
        let cand = &wires[wire_pos];
        for (i, other) in wires.iter().enumerate() {
            if i == wire_pos || other.net != cand.net {
                continue;
            }
            for s1 in &cand.segments {
                for s2 in &other.segments {
                    if s1.collinear_overlap(*s2) {
                        return false;
                    }
                }
            }
        }
        // Verify point labels on this net still sit on a wire of this net.
        for label in &self.labels {
            if label.net == cand.net && label.pin.is_none() {
                let on_wire = wires.iter().any(|w| {
                    w.net == label.net && w.segments.iter().any(|s| s.contains_point(label.at))
                });
                if !on_wire {
                    return false;
                }
            }
        }
        check_loose_ends(
            &wires,
            &self.parts,
            &self.pin_nets,
            &self.labels,
            &flags,
            &mut errs,
        );
        if !errs.is_empty() {
            return false;
        }
        check_net_pieces(
            &wires,
            &self.parts,
            &self.pin_nets,
            &self.labels,
            &flags,
            &mut errs,
        );
        errs.is_empty()
    }
}

fn flag_facing_from_wire(rw: &ResolvedWire, is_start: bool) -> Direction {
    if is_start {
        let wire_dir = Direction::between(rw.points[0], rw.points[1]).expect("valid segment");
        wire_dir.opposite()
    } else {
        let n = rw.points.len();
        Direction::between(rw.points[n - 2], rw.points[n - 1]).expect("valid segment")
    }
}

fn label_kind_of(
    net: &str,
    port_roles: &BTreeMap<String, PortRole>,
    ground_net: Option<&str>,
) -> ResolvedLabelKind {
    if let Some(role) = port_roles.get(net) {
        match role {
            PortRole::Supply => return ResolvedLabelKind::Supply,
            PortRole::Ground => return ResolvedLabelKind::Ground,
            PortRole::Signal | PortRole::Bias | PortRole::Clock => {}
        }
    }
    if ground_net == Some(net) {
        return ResolvedLabelKind::Ground;
    }
    ResolvedLabelKind::Net
}

fn default_point_label_side(net: &str, pt: GridPoint, wires: &[ResolvedWire]) -> Direction {
    let dirs = outgoing_dirs_at(net, pt, wires);
    if dirs.len() == 1 {
        return dirs[0].opposite();
    }
    let has_horiz = dirs.iter().any(|d| d.is_horizontal());
    let has_vert = dirs.iter().any(|d| d.is_vertical());
    if has_vert && !has_horiz {
        Direction::Right
    } else {
        Direction::Up
    }
}

/// All distinct outgoing wire directions at `pt` among segments of `net`.
pub(crate) fn outgoing_dirs_at(net: &str, pt: GridPoint, wires: &[ResolvedWire]) -> Vec<Direction> {
    let mut left = false;
    let mut right = false;
    let mut up = false;
    let mut down = false;
    for w in wires {
        if w.net != net {
            continue;
        }
        for s in &w.segments {
            if s.is_horizontal() && s.a.y == pt.y {
                if s.a.x < pt.x && pt.x <= s.b.x {
                    left = true;
                }
                if s.a.x <= pt.x && pt.x < s.b.x {
                    right = true;
                }
            } else if !s.is_horizontal() && s.a.x == pt.x {
                if s.a.y < pt.y && pt.y <= s.b.y {
                    up = true;
                }
                if s.a.y <= pt.y && pt.y < s.b.y {
                    down = true;
                }
            }
        }
    }
    let mut out = Vec::new();
    if left {
        out.push(Direction::Left);
    }
    if right {
        out.push(Direction::Right);
    }
    if up {
        out.push(Direction::Up);
    }
    if down {
        out.push(Direction::Down);
    }
    out
}

#[allow(clippy::too_many_arguments)]
fn lookup_pin_or_error(
    pin_ref: &PinRef,
    part_index: &BTreeMap<String, usize>,
    parts: &[StatementPart<'_>],
    pin_lookup: &BTreeMap<(&str, &str), (usize, usize)>,
    absent_parts: &BTreeMap<String, String>,
    entry: EntryKind,
    source: Option<SourceSpan>,
    context: &str,
) -> Result<(usize, usize), GeometryError> {
    if let Some(&key) = pin_lookup.get(&(pin_ref.part.as_str(), pin_ref.pin.as_str())) {
        return Ok(key);
    }
    if let Some(when_expr) = absent_parts.get(&pin_ref.part) {
        return Err(GeometryError::new(
            entry,
            source,
            format!(
                "{context} names `{pin_ref}`, whose part `{}` does not exist in this variant, as its `when`, `{when_expr}`, fails",
                pin_ref.part
            ),
        ));
    }
    if let Some(&p_idx) = part_index.get(&pin_ref.part) {
        let valid: Vec<String> = parts[p_idx].pins.iter().map(|p| format!("`{p}`")).collect();
        Err(GeometryError::new(
            entry,
            source,
            format!(
                "{context} names `{pin_ref}`, but `{}` has no pin `{}` (its pins are {})",
                pin_ref.part,
                pin_ref.pin,
                valid.join(", ")
            ),
        ))
    } else {
        Err(GeometryError::new(
            entry,
            source,
            format!(
                "{context} names `{pin_ref}`, but `{}` is no part of the module",
                pin_ref.part
            ),
        ))
    }
}

fn check_symbol_clearances(
    input: &SceneInput,
    parts: &[PartPlace],
    flags: &[ResolvedFlag],
    errors: &mut Vec<GeometryError>,
) {
    // Part vs Part: neither boxes nor text rooms may touch or overlap.
    for i in 0..parts.len() {
        for j in (i + 1)..parts.len() {
            let a = &parts[i];
            let b = &parts[j];
            if a.box_world.touches_or_overlaps(b.box_world) {
                errors.push(GeometryError::new(
                    EntryKind::Part(j),
                    input.parts[j].source,
                    format!(
                        "parts `{}` ({}) and `{}` ({}) overlap or stand too close",
                        a.name, a.box_world, b.name, b.box_world
                    ),
                ));
            } else if a.box_world.touches_or_overlaps(b.text_room_world)
                || a.text_room_world.touches_or_overlaps(b.box_world)
                || a.text_room_world.touches_or_overlaps(b.text_room_world)
            {
                errors.push(GeometryError::new(
                    EntryKind::Part(j),
                    input.parts[j].source,
                    format!(
                        "parts `{}` (box {}, text room {}) and `{}` (box {}, text room {}) overlap or stand too close",
                        a.name,
                        a.box_world,
                        a.text_room_world,
                        b.name,
                        b.box_world,
                        b.text_room_world
                    ),
                ));
            }
        }
    }

    // Flag vs Part.
    for flag in flags {
        for (p_idx, part) in parts.iter().enumerate() {
            if flag.attached_part == Some(p_idx) {
                if flag.box_world.interiors_overlap(part.box_world) {
                    errors.push(GeometryError::new(
                        EntryKind::Port(flag.port_idx),
                        flag.source,
                        format!(
                            "port flag `{}` ({}) overlaps part `{}` ({})",
                            flag.port, flag.box_world, part.name, part.box_world
                        ),
                    ));
                } else if flag.box_world.touches_or_overlaps(part.text_room_world) {
                    errors.push(GeometryError::new(
                        EntryKind::Port(flag.port_idx),
                        flag.source,
                        format!(
                            "port flag `{}` ({}) overlaps or touches its attached part `{}`'s text room {}",
                            flag.port, flag.box_world, part.name, part.text_room_world
                        ),
                    ));
                }
            } else if flag.box_world.touches_or_overlaps(part.box_world)
                || flag.box_world.touches_or_overlaps(part.text_room_world)
            {
                errors.push(GeometryError::new(
                    EntryKind::Port(flag.port_idx),
                    flag.source,
                    format!(
                        "port flag `{}` ({}) overlaps or stands too close to part `{}` (box {}, text room {})",
                        flag.port, flag.box_world, part.name, part.box_world, part.text_room_world
                    ),
                ));
            }
        }
    }

    // Flag vs Flag.
    for i in 0..flags.len() {
        for j in (i + 1)..flags.len() {
            let a = &flags[i];
            let b = &flags[j];
            if a.box_world.interiors_overlap(b.box_world) {
                errors.push(GeometryError::new(
                    EntryKind::Port(b.port_idx),
                    b.source,
                    format!(
                        "port flags `{}` ({}) and `{}` ({}) overlap",
                        a.port, a.box_world, b.port, b.box_world
                    ),
                ));
            } else if a.box_world.touches_or_overlaps(b.box_world) {
                // Parallel flags along adjacent outline pins (2 steps apart)
                // share only their perpendicular side edge; any other touch
                // (e.g. head-to-head or orthogonal) is too close.
                let same_axis = a.facing.is_horizontal() == b.facing.is_horizontal();
                let side_touch_only = if a.facing.is_horizontal() {
                    a.box_world.max_y == b.box_world.min_y || b.box_world.max_y == a.box_world.min_y
                } else {
                    a.box_world.max_x == b.box_world.min_x || b.box_world.max_x == a.box_world.min_x
                };
                if !(same_axis && side_touch_only) {
                    errors.push(GeometryError::new(
                        EntryKind::Port(b.port_idx),
                        b.source,
                        format!(
                            "port flags `{}` ({}) and `{}` ({}) stand too close",
                            a.port, a.box_world, b.port, b.box_world
                        ),
                    ));
                }
            }
        }
    }
}

fn check_wire_vs_boxes(
    rw: &ResolvedWire,
    parts: &[PartPlace],
    part_index: &BTreeMap<String, usize>,
    flags: &[ResolvedFlag],
    errors: &mut Vec<GeometryError>,
) {
    let last_seg = rw.segments.len() - 1;

    // Resolve allowed pin-ray sub-segments on start/end parts.
    let start_allowed = rw.start_pin.as_ref().and_then(|pr| {
        let &p_idx = part_index.get(&pr.part)?;
        let pin = parts[p_idx].pins.iter().find(|p| p.name == pr.pin)?;
        Some((p_idx, ordered_pair(pin.at, pin.box_edge), pin.inside_box))
    });
    let end_allowed = rw.end_pin.as_ref().and_then(|pr| {
        let &p_idx = part_index.get(&pr.part)?;
        let pin = parts[p_idx].pins.iter().find(|p| p.name == pr.pin)?;
        Some((p_idx, ordered_pair(pin.at, pin.box_edge), pin.inside_box))
    });

    // Allow a tight 2-segment same-part MOSFET bulk-to-source/drain perimeter
    // hook `[at_a, corner, at_b]` when both segments lie strictly on the
    // boundary of `part.box_world` and never enter its interior.
    let same_part_perimeter_hook = match (&rw.start_pin, &rw.end_pin) {
        (Some(sp), Some(ep))
            if sp.part == ep.part
                && rw.segments.len() == 2
                && matches!(
                    (sp.pin.as_str(), ep.pin.as_str()),
                    ("b", "s" | "d") | ("s" | "d", "b")
                ) =>
        {
            part_index.get(&sp.part).copied().filter(|&p_idx| {
                let part = &parts[p_idx];
                matches!(
                    part.kind,
                    PartKind::Device(DeviceKind::Nmos | DeviceKind::Pmos)
                ) && rw.segments.iter().all(|s| {
                    !part.box_world.segment_enters_interior(s.a, s.b)
                        && part.box_world.on_edge(s.a)
                        && part.box_world.on_edge(s.b)
                })
            })
        }
        _ => None,
    };

    for (seg_idx, &seg) in rw.segments.iter().enumerate() {
        for (p_idx, part) in parts.iter().enumerate() {
            let Some((lo, hi)) = part.box_world.segment_intersection(seg.a, seg.b) else {
                continue;
            };
            let allowed_hook = same_part_perimeter_hook == Some(p_idx);
            let allowed_start = seg_idx == 0
                && start_allowed.is_some_and(|(idx, ray, inside)| {
                    idx == p_idx
                        && (lo, hi) == ray
                        && (!inside
                            || rw.segments.len() == 1
                            || !part.box_world.contains(rw.points[1]))
                });
            let allowed_end = seg_idx == last_seg
                && end_allowed.is_some_and(|(idx, ray, inside)| {
                    let prev_pt = rw.points[rw.points.len() - 2];
                    idx == p_idx
                        && (lo, hi) == ray
                        && (!inside || rw.segments.len() == 1 || !part.box_world.contains(prev_pt))
                });
            if !(allowed_hook || allowed_start || allowed_end) {
                errors.push(GeometryError::new(
                    EntryKind::Wire(rw.wire_idx),
                    rw.source,
                    format!(
                        "wire for net `{}` ({seg}) touches symbol `{}`'s box {} at {}..{}",
                        rw.net, part.name, part.box_world, lo, hi
                    ),
                ));
            }
        }

        for flag in flags {
            let Some((lo, hi)) = flag.box_world.segment_intersection(seg.a, seg.b) else {
                continue;
            };
            let touches_only_attach = lo == hi && lo == flag.at;
            let allowed_start = seg_idx == 0
                && rw.start_port.as_deref() == Some(flag.port.as_str())
                && touches_only_attach;
            let allowed_end = seg_idx == last_seg
                && rw.end_port.as_deref() == Some(flag.port.as_str())
                && touches_only_attach;
            if !(allowed_start || allowed_end) {
                errors.push(GeometryError::new(
                    EntryKind::Wire(rw.wire_idx),
                    rw.source,
                    format!(
                        "wire for net `{}` ({seg}) touches port flag `{}`'s box {} at {}..{}",
                        rw.net, flag.port, flag.box_world, lo, hi
                    ),
                ));
            }
        }
    }
}

fn ordered_pair(a: GridPoint, b: GridPoint) -> (GridPoint, GridPoint) {
    if a <= b { (a, b) } else { (b, a) }
}

fn check_cross_net_touches(
    wires: &[ResolvedWire],
    parts: &[PartPlace],
    pin_nets: &[Vec<(String, String)>],
    labels: &[ResolvedLabel],
    flags: &[ResolvedFlag],
    errors: &mut Vec<GeometryError>,
) {
    // Wire vs wire of different nets.
    for i in 0..wires.len() {
        for j in (i + 1)..wires.len() {
            let w1 = &wires[i];
            let w2 = &wires[j];
            if w1.net == w2.net {
                continue;
            }
            for &s1 in &w1.segments {
                for &s2 in &w2.segments {
                    if let Some(pt) = s1.collinear_touch_point(s2) {
                        errors.push(GeometryError::new(
                            EntryKind::Wire(w2.wire_idx),
                            w2.source,
                            format!(
                                "wire for net `{}` touches wire for net `{}` at {pt}",
                                w2.net, w1.net
                            ),
                        ));
                    } else if let Some((pt, strictly_interior)) = s1.perpendicular_intersection(s2)
                        && !strictly_interior
                    {
                        errors.push(GeometryError::new(
                            EntryKind::Wire(w2.wire_idx),
                            w2.source,
                            format!(
                                "wire for net `{}` touches wire for net `{}` at {pt} (only interior crossings are allowed between different nets)",
                                w2.net, w1.net
                            ),
                        ));
                    }
                }
            }
        }
    }

    // Collect all point-like items (pins, labels, flags) with their nets.
    struct NetPoint {
        net: String,
        at: GridPoint,
        desc: String,
        entry: EntryKind,
        source: Option<SourceSpan>,
    }
    let mut net_points: Vec<NetPoint> = Vec::new();
    for (p_idx, part) in parts.iter().enumerate() {
        for (pin_i, pin) in part.pins.iter().enumerate() {
            let net = &pin_nets[p_idx][pin_i].1;
            if net.is_empty() {
                continue;
            }
            net_points.push(NetPoint {
                net: net.clone(),
                at: pin.at,
                desc: format!("pin `{}.{}`", part.name, pin.name),
                entry: EntryKind::Part(p_idx),
                source: None,
            });
        }
    }
    for label in labels {
        if label.implicit {
            continue;
        }
        net_points.push(NetPoint {
            net: label.net.clone(),
            at: label.at,
            desc: format!("label `{}`", label.net),
            entry: EntryKind::Label(label.label_idx),
            source: label.source,
        });
    }
    for flag in flags {
        net_points.push(NetPoint {
            net: flag.port.clone(),
            at: flag.at,
            desc: format!("port flag `{}`", flag.port),
            entry: EntryKind::Port(flag.port_idx),
            source: flag.source,
        });
    }

    // Wire of net N1 running over pin/label/flag of net N2.
    for w in wires {
        for np in &net_points {
            if np.net == w.net {
                continue;
            }
            if w.segments.iter().any(|s| s.contains_point(np.at)) {
                errors.push(GeometryError::new(
                    EntryKind::Wire(w.wire_idx),
                    w.source,
                    format!(
                        "wire for net `{}` runs over {} of net `{}` at {}",
                        w.net, np.desc, np.net, np.at
                    ),
                ));
            }
        }
    }

    // Pin/label/flag of net N1 at same point as pin/label/flag of net N2.
    for i in 0..net_points.len() {
        for j in (i + 1)..net_points.len() {
            if net_points[i].net != net_points[j].net && net_points[i].at == net_points[j].at {
                errors.push(GeometryError::new(
                    net_points[j].entry,
                    net_points[j].source,
                    format!(
                        "{} of net `{}` touches {} of net `{}` at {}",
                        net_points[j].desc,
                        net_points[j].net,
                        net_points[i].desc,
                        net_points[i].net,
                        net_points[j].at
                    ),
                ));
            }
        }
    }
}

fn check_loose_ends(
    wires: &[ResolvedWire],
    parts: &[PartPlace],
    pin_nets: &[Vec<(String, String)>],
    labels: &[ResolvedLabel],
    flags: &[ResolvedFlag],
    errors: &mut Vec<GeometryError>,
) {
    for (w_pos, w) in wires.iter().enumerate() {
        let mut check_end = |pt: GridPoint| {
            let on_other_wire = wires.iter().enumerate().any(|(other_pos, other)| {
                other_pos != w_pos
                    && other.net == w.net
                    && other.segments.iter().any(|s| s.contains_point(pt))
            });
            let on_label = labels
                .iter()
                .any(|l| !l.implicit && l.net == w.net && l.at == pt);
            let on_flag = flags.iter().any(|f| f.port == w.net && f.at == pt);
            if !on_other_wire && !on_label && !on_flag {
                let near =
                    nearest_thing_of_net(&w.net, pt, Some(w_pos), wires, parts, pin_nets, flags);
                errors.push(GeometryError::new(
                    EntryKind::Wire(w.wire_idx),
                    w.source,
                    format!(
                        "loose end of wire for net `{}` at {pt}: not on any other wire, label, or flag of `{}`{near}",
                        w.net, w.net
                    ),
                ));
            }
        };

        if w.start_pin.is_none() && w.start_port.is_none() {
            check_end(w.points[0]);
        }
        if w.end_pin.is_none() && w.end_port.is_none() {
            let last_pt = *w.points.last().expect("at least 2 points");
            check_end(last_pt);
        }
    }
}

fn nearest_thing_of_net(
    net: &str,
    pt: GridPoint,
    exclude_wire_pos: Option<usize>,
    wires: &[ResolvedWire],
    parts: &[PartPlace],
    pin_nets: &[Vec<(String, String)>],
    flags: &[ResolvedFlag],
) -> String {
    let mut best: Option<(i64, String)> = None;
    let mut consider = |dist: i64, desc: String| {
        if best.as_ref().is_none_or(|(d, _)| dist < *d) {
            best = Some((dist, desc));
        }
    };

    for (pos, w) in wires.iter().enumerate() {
        if Some(pos) == exclude_wire_pos || w.net != net {
            continue;
        }
        for s in &w.segments {
            consider(s.distance_to_point(pt), format!("wire segment {s}"));
        }
    }
    for (p_idx, part) in parts.iter().enumerate() {
        for (pin_i, pin) in part.pins.iter().enumerate() {
            if pin_nets[p_idx][pin_i].1 == net {
                consider(
                    pin.at.manhattan(pt),
                    format!("pin `{}.{}` at {}", part.name, pin.name, pin.at),
                );
            }
        }
    }
    for flag in flags {
        if flag.port == net {
            consider(
                flag.at.manhattan(pt),
                format!("port flag `{}` at {}", flag.port, flag.at),
            );
        }
    }
    match best {
        Some((dist, desc)) => format!("; nearest thing of `{net}` is {desc} (distance {dist})"),
        None => String::new(),
    }
}

/// Disjoint-set union helper for net connectivity components.
struct UnionFind {
    parent: Vec<usize>,
}

impl UnionFind {
    fn new(n: usize) -> Self {
        Self {
            parent: (0..n).collect(),
        }
    }

    fn find(&mut self, mut x: usize) -> usize {
        while self.parent[x] != x {
            self.parent[x] = self.parent[self.parent[x]];
            x = self.parent[x];
        }
        x
    }

    fn union(&mut self, a: usize, b: usize) {
        let ra = self.find(a);
        let rb = self.find(b);
        if ra != rb {
            self.parent[ra] = rb;
        }
    }
}

fn check_net_pieces(
    wires: &[ResolvedWire],
    parts: &[PartPlace],
    pin_nets: &[Vec<(String, String)>],
    labels: &[ResolvedLabel],
    flags: &[ResolvedFlag],
    errors: &mut Vec<GeometryError>,
) {
    // Collect all nets present in wires, pins, labels, or flags.
    let mut nets: BTreeSet<&str> = BTreeSet::new();
    for w in wires {
        nets.insert(w.net.as_str());
    }
    for row in pin_nets {
        for (_, net) in row {
            if !net.is_empty() {
                nets.insert(net.as_str());
            }
        }
    }
    for l in labels {
        nets.insert(l.net.as_str());
    }
    for f in flags {
        nets.insert(f.port.as_str());
    }

    for net in nets {
        // Assign node IDs for items of this net:
        // [0..nw) wires
        // [nw..nw+np) pins
        // [nw+np..nw+np+nl) labels
        // [nw+np+nl..nw+np+nl+nf) flags
        let net_wires: Vec<&ResolvedWire> = wires.iter().filter(|w| w.net == net).collect();
        let mut net_pins_list: Vec<(PinRef, usize)> = Vec::new();
        for (p_idx, part) in parts.iter().enumerate() {
            for (pin_i, pin) in part.pins.iter().enumerate() {
                if pin_nets[p_idx][pin_i].1 == net {
                    net_pins_list.push((PinRef::new(&part.name, &pin.name), p_idx));
                }
            }
        }
        let net_labels: Vec<&ResolvedLabel> = labels.iter().filter(|l| l.net == net).collect();
        let net_flags: Vec<&ResolvedFlag> = flags.iter().filter(|f| f.port == net).collect();

        let nw = net_wires.len();
        let np = net_pins_list.len();
        let nl = net_labels.len();
        let nf = net_flags.len();
        let total = nw + np + nl + nf;
        if total <= 1 {
            continue;
        }

        let mut uf = UnionFind::new(total);

        let pin_node_of = |pr: &PinRef| -> Option<usize> {
            net_pins_list
                .iter()
                .position(|(p, _)| p == pr)
                .map(|i| nw + i)
        };

        // Wire-wire connections (any shared point, including crossing).
        for i in 0..nw {
            for j in (i + 1)..nw {
                let connected = net_wires[i].segments.iter().any(|s1| {
                    net_wires[j]
                        .segments
                        .iter()
                        .any(|s2| s1.intersects_any(*s2))
                });
                if connected {
                    uf.union(i, j);
                }
            }
        }

        // Wire-pin and wire-flag connections.
        for (wi, w) in net_wires.iter().enumerate() {
            if let Some(ref pr) = w.start_pin
                && let Some(pn) = pin_node_of(pr)
            {
                uf.union(wi, pn);
            }
            if let Some(ref pr) = w.end_pin
                && let Some(pn) = pin_node_of(pr)
            {
                uf.union(wi, pn);
            }
            if let Some(ref port_name) = w.start_port
                && let Some(fi) = net_flags.iter().position(|f| &f.port == port_name)
            {
                uf.union(wi, nw + np + nl + fi);
            }
            if let Some(ref port_name) = w.end_port
                && let Some(fi) = net_flags.iter().position(|f| &f.port == port_name)
            {
                uf.union(wi, nw + np + nl + fi);
            }
        }

        // Label connections (to pin or wire).
        for (li, l) in net_labels.iter().enumerate() {
            let l_node = nw + np + li;
            if let Some(ref pr) = l.pin {
                if let Some(pn) = pin_node_of(pr) {
                    uf.union(l_node, pn);
                }
            } else {
                for (wi, w) in net_wires.iter().enumerate() {
                    if w.segments.iter().any(|s| s.contains_point(l.at)) {
                        uf.union(l_node, wi);
                    }
                }
            }
        }

        // Pin-attached flag connections.
        for (fi, f) in net_flags.iter().enumerate() {
            let f_node = nw + np + nl + fi;
            if let Some(ref pr) = f.pin
                && let Some(pn) = pin_node_of(pr)
            {
                uf.union(f_node, pn);
            }
        }

        // Group nodes by component root.
        let mut comp_has_mark: BTreeMap<usize, bool> = BTreeMap::new();
        let mut comp_rep: BTreeMap<usize, (EntryKind, Option<SourceSpan>, String)> =
            BTreeMap::new();
        for node in 0..total {
            let root = uf.find(node);
            let is_mark = node >= nw + np;
            let entry_mark = comp_has_mark.entry(root).or_insert(false);
            if is_mark {
                *entry_mark = true;
            }
            comp_rep.entry(root).or_insert_with(|| {
                if node < nw {
                    let w = net_wires[node];
                    (
                        EntryKind::Wire(w.wire_idx),
                        w.source,
                        format!("wire starting at {}", w.points[0]),
                    )
                } else if node < nw + np {
                    let (ref pr, p_idx) = net_pins_list[node - nw];
                    (EntryKind::Part(p_idx), None, format!("pin `{pr}`"))
                } else if node < nw + np + nl {
                    let l = net_labels[node - nw - np];
                    (
                        EntryKind::Label(l.label_idx),
                        l.source,
                        format!("label at {}", l.at),
                    )
                } else {
                    let f = net_flags[node - nw - np - nl];
                    (
                        EntryKind::Port(f.port_idx),
                        f.source,
                        format!("port flag `{}`", f.port),
                    )
                }
            });
        }

        if comp_has_mark.len() > 1 {
            for (root, has_mark) in comp_has_mark {
                if !has_mark {
                    let (entry, src, desc) = &comp_rep[&root];
                    errors.push(GeometryError::new(
                        *entry,
                        *src,
                        format!(
                            "net `{net}` is drawn in multiple pieces, and the piece containing {desc} has neither a label nor a port flag"
                        ),
                    ));
                }
            }
        }
    }
}

const DIR_LEFT: u8 = 1 << 0;
const DIR_RIGHT: u8 = 1 << 1;
const DIR_UP: u8 = 1 << 2;
const DIR_DOWN: u8 = 1 << 3;

fn dir_bit(dir: Direction) -> u8 {
    match dir {
        Direction::Left => DIR_LEFT,
        Direction::Right => DIR_RIGHT,
        Direction::Up => DIR_UP,
        Direction::Down => DIR_DOWN,
    }
}

/// Computes all junction dots (points where 3 or more cardinal directions of
/// one net meet) in a single pass over horizontal/vertical segment
/// intersections and pin junctions using a per-point cardinal-direction
/// bitmask.
///
/// Each pin whose net has at least one wire touching `pin.at` also contributes
/// its inward stem direction (`pin.direction.opposite()`), so a single wire
/// entering a pin has degree 2 (no dot) while two or more wires meeting at a
/// pin (such as a vertical wire plus a tight same-part bulk hook at `M1.s`)
/// have degree >= 3 and receive a clean junction dot at `pin.at`.
fn compute_junctions(
    wires: &[ResolvedWire],
    parts: &[PartPlace],
    pin_nets: &[Vec<(String, String)>],
) -> Vec<ResolvedJunction> {
    let mut by_net: BTreeMap<&str, (Vec<Segment>, Vec<Segment>)> = BTreeMap::new();
    for w in wires {
        let entry = by_net.entry(w.net.as_str()).or_default();
        for &seg in &w.segments {
            if seg.is_horizontal() {
                entry.0.push(seg);
            } else {
                entry.1.push(seg);
            }
        }
    }

    let mut pins_by_net: BTreeMap<&str, Vec<(GridPoint, Direction)>> = BTreeMap::new();
    for (p_idx, part) in parts.iter().enumerate() {
        for (pin_i, pin) in part.pins.iter().enumerate() {
            let net = pin_nets[p_idx][pin_i].1.as_str();
            if !net.is_empty() {
                pins_by_net
                    .entry(net)
                    .or_default()
                    .push((pin.at, pin.direction));
            }
        }
    }

    let mut junctions = Vec::new();
    for (net, (h_segs, v_segs)) in by_net {
        // Any wire-only point with degree >= 3 must have at least one
        // horizontal and one vertical segment meeting at it. Accumulate
        // outgoing cardinal bits directly from each intersecting (h, v) pair.
        let mut dirs: BTreeMap<GridPoint, u8> = BTreeMap::new();
        for &h in &h_segs {
            for &v in &v_segs {
                if h.a.x <= v.a.x && v.a.x <= h.b.x && v.a.y <= h.a.y && h.a.y <= v.b.y {
                    let pt = GridPoint::new(v.a.x, h.a.y);
                    let mask = dirs.entry(pt).or_insert(0);
                    if h.a.x < pt.x {
                        *mask |= DIR_LEFT;
                    }
                    if pt.x < h.b.x {
                        *mask |= DIR_RIGHT;
                    }
                    if v.a.y < pt.y {
                        *mask |= DIR_UP;
                    }
                    if pt.y < v.b.y {
                        *mask |= DIR_DOWN;
                    }
                }
            }
        }

        // Fold each pin's inward direction into `dirs[pin.at]` whenever at
        // least one wire of `net` touches `pin.at` (including two collinear
        // wires meeting a perpendicular pin stem).
        if let Some(net_pins) = pins_by_net.get(net) {
            for &(pin_at, pin_dir) in net_pins {
                let mut seg_mask = 0u8;
                for &h in &h_segs {
                    if h.a.y == pin_at.y && h.a.x <= pin_at.x && pin_at.x <= h.b.x {
                        if h.a.x < pin_at.x {
                            seg_mask |= DIR_LEFT;
                        }
                        if pin_at.x < h.b.x {
                            seg_mask |= DIR_RIGHT;
                        }
                    }
                }
                for &v in &v_segs {
                    if v.a.x == pin_at.x && v.a.y <= pin_at.y && pin_at.y <= v.b.y {
                        if v.a.y < pin_at.y {
                            seg_mask |= DIR_UP;
                        }
                        if pin_at.y < v.b.y {
                            seg_mask |= DIR_DOWN;
                        }
                    }
                }
                if seg_mask != 0 {
                    *dirs.entry(pin_at).or_insert(0) |= seg_mask | dir_bit(pin_dir.opposite());
                }
            }
        }

        for (pt, mask) in dirs {
            let degree = mask.count_ones();
            if degree >= 3 {
                junctions.push(ResolvedJunction {
                    net: net.to_string(),
                    at: pt,
                    degree,
                });
            }
        }
    }
    junctions
}

fn edits(a: &str, b: &str) -> usize {
    let b: Vec<char> = b.chars().collect();
    let mut prev: Vec<usize> = (0..=b.len()).collect();
    for (i, ca) in a.chars().enumerate() {
        let mut curr = vec![i + 1];
        for (j, cb) in b.iter().enumerate() {
            let sub = prev[j] + usize::from(ca != *cb);
            curr.push(sub.min(prev[j + 1] + 1).min(curr[j] + 1));
        }
        prev = curr;
    }
    prev[b.len()]
}

fn nearest_net_hint(net: &str, known: &BTreeSet<&str>) -> String {
    let near = known
        .iter()
        .copied()
        .filter(|&other| other != net)
        .map(|other| (edits(net, other), other))
        .filter(|(d, _)| *d <= 2)
        .min()
        .map(|(_, other)| other);
    match near {
        Some(other) => format!("; the nearest net is `{other}`"),
        None => String::new(),
    }
}
