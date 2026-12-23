// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Geometry fixtures: bridging `.bench` [`Fixture`]s to `schematic_geometry`
//! for connectivity resolution, full scene construction (`bench_scenes`),
//! placement inspection (`bench_places`), coordinate shifting (`bench_shift`),
//! and `hooks_spec` geometry stripping (proposals/done/schematic_geometry.md,
//! Steps 7 & 9).

use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;

use buffa::{EnumValue, MessageField};
use circuit_rust_proto::ledare::{Package, Port as CircuitPort, module, port as circuit_port};
use schematic_geometry as sg;
use schematic_geometry::symbol_proto;

use crate::diagnostic::{At, Diagnostic, File};
use crate::elements;
use crate::model::{
    ConnectionRef, Element, Fixture, GridPoint, Label, LabelSide, Place, element, label, source,
    wire_step,
};
use crate::print::{canonical_expression, print_bench};
use crate::read::read_bench;
use crate::roles::{ElementKind, chained_input, driver_child, driver_ports, gate_named};
use crate::transient;

/// Axis along which [`shift_bench`] moves coordinates.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Axis {
    /// Horizontal (`x`) coordinates.
    X,
    /// Vertical (`y`) coordinates.
    Y,
}

fn element_kind(element: &Element) -> Option<ElementKind> {
    Some(match element.kind.as_ref()? {
        element::Kind::Dut(_) => ElementKind::Dut,
        element::Kind::VoltageSource(_) => ElementKind::VoltageSource,
        element::Kind::CurrentSource(_) => ElementKind::CurrentSource,
        element::Kind::Resistor(_) => ElementKind::Resistor,
        element::Kind::Capacitor(_) => ElementKind::Capacitor,
        element::Kind::Inductor(_) => ElementKind::Inductor,
        element::Kind::Driver(_) => ElementKind::Driver,
        element::Kind::Switch(_) => ElementKind::Switch,
        element::Kind::Vcvs(_) => ElementKind::Vcvs,
        element::Kind::Vccs(_) => ElementKind::Vccs,
    })
}

fn label_side_to_direction(side: EnumValue<LabelSide>) -> Option<sg::Direction> {
    match side.as_known() {
        Some(LabelSide::TOP) => Some(sg::Direction::Up),
        Some(LabelSide::BOTTOM) => Some(sg::Direction::Down),
        Some(LabelSide::LEFT) => Some(sg::Direction::Left),
        Some(LabelSide::RIGHT) => Some(sg::Direction::Right),
        Some(LabelSide::LABEL_SIDE_UNSPECIFIED) | None => None,
    }
}

fn place_to_span(place: &Place) -> Option<sg::SourceSpan> {
    (place.line > 0)
        .then(|| sg::SourceSpan::new(place.line, place.column, place.line, place.column))
}

fn port_direction(direction: circuit_port::Direction) -> sg::PortDirection {
    match direction {
        circuit_port::Direction::INPUT => sg::PortDirection::Input,
        circuit_port::Direction::OUTPUT => sg::PortDirection::Output,
        circuit_port::Direction::INOUT | circuit_port::Direction::DIRECTION_UNSPECIFIED => {
            sg::PortDirection::Inout
        }
    }
}

fn port_role(role: circuit_port::Role) -> sg::PortRole {
    match role {
        circuit_port::Role::SUPPLY => sg::PortRole::Supply,
        circuit_port::Role::GROUND => sg::PortRole::Ground,
        circuit_port::Role::BIAS => sg::PortRole::Bias,
        circuit_port::Role::CLOCK => sg::PortRole::Clock,
        circuit_port::Role::SIGNAL | circuit_port::Role::ROLE_UNSPECIFIED => sg::PortRole::Signal,
    }
}

fn circuit_port_specs(ports: &[CircuitPort]) -> Vec<sg::PortSpec> {
    ports
        .iter()
        .map(|port| {
            let dir = port
                .direction
                .as_known()
                .unwrap_or(circuit_port::Direction::INOUT);
            let role = port.role.as_known().unwrap_or(circuit_port::Role::SIGNAL);
            sg::PortSpec::new(port.name.clone(), port_direction(dir), port_role(role))
        })
        .collect()
}

/// Strips a trailing `_<12 lowercase hex>` content-hash suffix from a circuit
/// module name for cleaner scene labels (e.g. `inverter_a1b2c3d4e5f6` ->
/// `inverter`).
fn display_module_name(name: &str) -> &str {
    if name.len() > 13 {
        let split = name.len() - 13;
        let suffix = &name[split + 1..];
        if name.as_bytes()[split] == b'_'
            && suffix
                .bytes()
                .all(|b| b.is_ascii_digit() || matches!(b, b'a'..=b'f'))
        {
            return &name[..split];
        }
    }
    name
}

fn wire_inputs(fixture: &Fixture) -> Vec<sg::WireInput> {
    fixture
        .wires
        .iter()
        .map(|wire| sg::WireInput {
            net: wire.net.clone(),
            steps: wire
                .steps
                .iter()
                .filter_map(|step| match &step.kind {
                    Some(wire_step::Kind::Connection(connection)) => Some(sg::WireStep::Pin(
                        sg::PinRef::new(&connection.part, &connection.name),
                    )),
                    Some(wire_step::Kind::Point(pt)) => {
                        Some(sg::WireStep::Point(sg::GridPoint::new(pt.x, pt.y)))
                    }
                    Some(wire_step::Kind::TrackX(v)) => Some(sg::WireStep::Track(sg::Track::X(*v))),
                    Some(wire_step::Kind::TrackY(v)) => Some(sg::WireStep::Track(sg::Track::Y(*v))),
                    None => None,
                })
                .collect(),
            source: place_to_span(&wire.place),
        })
        .collect()
}

fn label_inputs(fixture: &Fixture) -> Vec<sg::LabelInput> {
    fixture
        .labels
        .iter()
        .filter_map(|label| {
            let at = match &label.at {
                Some(label::At::Connection(connection)) => {
                    sg::LabelAt::Pin(sg::PinRef::new(&connection.part, &connection.name))
                }
                Some(label::At::Point(pt)) => sg::LabelAt::Point(sg::GridPoint::new(pt.x, pt.y)),
                None => return None,
            };
            Some(sg::LabelInput {
                net: label.net.clone(),
                at,
                side: label_side_to_direction(label.side),
                source: place_to_span(&label.place),
            })
        })
        .collect()
}

/// Maps a `schematic_geometry` error entry back to its source [`Place`] in
/// `fixture`.
pub(crate) fn fixture_entry_place<'a>(
    entry: sg::EntryKind,
    fixture: &'a Fixture,
    message: &str,
) -> &'a Place {
    match entry {
        sg::EntryKind::Part(i) => fixture
            .elements
            .get(i)
            .map_or(&*fixture.place, |e| &*e.place),
        sg::EntryKind::Wire(i) => fixture.wires.get(i).map_or(&*fixture.place, |w| &*w.place),
        sg::EntryKind::Label(i) => match fixture.labels.get(i) {
            Some(lbl) if message.contains("takes no `side`") && lbl.side_place.is_set() => {
                &lbl.side_place
            }
            Some(lbl) => &lbl.place,
            None => &fixture.place,
        },
        sg::EntryKind::Port(_) | sg::EntryKind::Pair(_) | sg::EntryKind::Module => &fixture.place,
    }
}

/// Maps `errors` from `schematic_geometry` into bench [`Diagnostic`]s located
/// at their offending entries in `fixture`.
pub(crate) fn map_geometry_errors(
    errors: Vec<sg::GeometryError>,
    fixture: &Fixture,
) -> Vec<Diagnostic> {
    errors
        .into_iter()
        .map(|err| {
            let place = fixture_entry_place(err.entry, fixture, &err.message);
            Diagnostic::new(File::Bench, At::of(place), err.message)
        })
        .collect()
}

/// Validates fixture-level net rules on a geometry `fixture` given its resolved
/// `connection_nets`, the net of each connection:
/// - every net mentioned in `wires` or `labels` connects to at least one
///   element's connection (no floating wires or labels);
/// - no net (a connection's or wire/label-only) collides with SPICE's reserved
///   ground (`"gnd"` or `"0"`, case-insensitive) unless it is `fixture.ground`;
/// - no two distinct nets differ only in ASCII case (SPICE is case-insensitive);
/// - when `check_ground_present` is true, `fixture.ground` is one of the
///   nets of the fixture's connections.
pub(crate) fn validate_fixture_nets(
    fixture: &Fixture,
    connection_nets: &[(String, Vec<(String, String)>)],
    check_ground_present: bool,
) -> Vec<Diagnostic> {
    let mut errors = Vec::new();
    let mut connected: BTreeSet<&str> = BTreeSet::new();
    for (_, connections) in connection_nets {
        for (_, net) in connections {
            if !net.is_empty() {
                connected.insert(net.as_str());
            }
        }
    }

    let mut first_place: BTreeMap<&str, &Place> = BTreeMap::new();
    let mut mentioned_order: Vec<&str> = Vec::new();
    for wire in &fixture.wires {
        if !first_place.contains_key(wire.net.as_str()) {
            first_place.insert(wire.net.as_str(), &wire.place);
            mentioned_order.push(wire.net.as_str());
        }
    }
    for label in &fixture.labels {
        if !first_place.contains_key(label.net.as_str()) {
            first_place.insert(label.net.as_str(), &label.place);
            mentioned_order.push(label.net.as_str());
        }
    }

    // 1. Refuse floating nets (wires or labels that reach no connection).
    for &net in &mentioned_order {
        if !connected.contains(net) {
            let place = first_place.get(net).copied().unwrap_or(&fixture.place);
            errors.push(Diagnostic::new(
                File::Bench,
                At::of(place),
                format!(
                    "fixture {} has net `{net}` joining no element: connect it to one or remove it",
                    fixture.name
                ),
            ));
        }
    }

    let mut all_nets: Vec<&str> = mentioned_order;
    for &net in &connected {
        if !first_place.contains_key(net) {
            all_nets.push(net);
        }
    }

    // 2. Refuse SPICE reserved ground ("gnd" / "0") on any net (including
    //    wire/label-only nets) other than `fixture.ground`.
    let ground = fixture.ground.name.as_str();
    for &net in &all_nets {
        if net != ground {
            let lower = net.to_ascii_lowercase();
            if lower == "gnd" || lower == "0" {
                let place = first_place.get(net).copied().unwrap_or(&fixture.place);
                errors.push(Diagnostic::new(
                    File::Bench,
                    At::of(place),
                    format!(
                        "fixture {} has a net {net}, which SPICE reads as ground, and its ground is {ground}: name it otherwise",
                        fixture.name
                    ),
                ));
            }
        }
    }

    // 3. Refuse distinct net names that differ only in ASCII case.
    let mut by_lower: BTreeMap<String, &str> = BTreeMap::new();
    for &net in &all_nets {
        let lower = net.to_ascii_lowercase();
        if let Some(&first) = by_lower.get(&lower) {
            if first != net {
                let place = first_place.get(net).copied().unwrap_or(&fixture.place);
                errors.push(Diagnostic::new(
                    File::Bench,
                    At::of(place),
                    format!(
                        "fixture {} has nets `{first}` and `{net}`, which differ only in case and collide in SPICE: name them apart",
                        fixture.name
                    ),
                ));
            }
        } else {
            by_lower.insert(lower, net);
        }
    }

    // 4. Verify ground net exists among the connections' nets when requested.
    if check_ground_present && !connected.contains(ground) {
        errors.push(Diagnostic::new(
            File::Bench,
            At::of(&fixture.ground.place),
            format!(
                "fixture {} has no net {ground}: ground is one of its nets",
                fixture.name
            ),
        ));
    }

    errors
}

/// Resolves a geometry `fixture`'s connectivity against `dut_ports` and its
/// drivers' gates' ports (`gates`, as [`connectivity_input`] takes them)
/// through `schematic_geometry::resolve_connectivity` and validates all
/// fixture-level net rules (no floating nets, no reserved SPICE ground
/// collision, no case-only net collisions, and optionally that
/// `fixture.ground` is present).
pub fn resolve_geometry_fixture(
    fixture: &Fixture,
    dut_ports: &[String],
    gates: &dyn Fn(&str) -> Option<Vec<String>>,
    check_ground_present: bool,
) -> Result<sg::Connectivity, Vec<Diagnostic>> {
    let input = connectivity_input(fixture, dut_ports, gates);
    let conn =
        sg::resolve_connectivity(&input).map_err(|errs| map_geometry_errors(errs, fixture))?;
    let errors = validate_fixture_nets(fixture, &conn.pin_nets, check_ground_present);
    if !errors.is_empty() {
        return Err(errors);
    }
    Ok(conn)
}

/// The connections of `elem`, an element of `fixture`: the block under test's
/// `dut_ports`; a driver's, its gate's ports in a driver's order
/// (`driver_ports`), which `gates` gives by the gate's child's name, `""` the
/// block under test itself, or, where it knows none or they aren't a logic
/// gate's, which the checker and the runner refuse of the driver itself,
/// those that the fixture's wires and labels name of it; and an ideal
/// element's own.
fn element_connections(
    fixture: &Fixture,
    elem: &Element,
    dut_ports: &[String],
    gates: &dyn Fn(&str) -> Option<Vec<String>>,
) -> Vec<String> {
    match &elem.kind {
        Some(element::Kind::Dut(_)) => dut_ports.to_vec(),
        Some(element::Kind::Driver(driver)) => {
            let ports = driver_child(driver)
                .ok()
                .and_then(gates)
                .filter(|ports| gate_named(ports))
                .unwrap_or_else(|| infer_connections(fixture, &[&elem.name]));
            driver_ports(&ports)
        }
        // The connections that its kind names.
        Some(
            element::Kind::VoltageSource(_)
            | element::Kind::CurrentSource(_)
            | element::Kind::Resistor(_)
            | element::Kind::Capacitor(_)
            | element::Kind::Inductor(_)
            | element::Kind::Switch(_)
            | element::Kind::Vcvs(_)
            | element::Kind::Vccs(_),
        ) => element_kind(elem)
            .map(|kind| {
                kind.connections()
                    .iter()
                    .map(|p| (*p).to_string())
                    .collect()
            })
            .unwrap_or_default(),
        None => Vec::new(),
    }
}

/// Builds a [`sg::ConnectivityInput`] for a geometry `fixture` given the block
/// under test's `dut_ports` and `gates`, the ports of a driver's gate by its
/// child's name, `""` the block under test itself, or none where the caller
/// has no circuit of it, whose connections are then those that the fixture names.
pub fn connectivity_input(
    fixture: &Fixture,
    dut_ports: &[String],
    gates: &dyn Fn(&str) -> Option<Vec<String>>,
) -> sg::ConnectivityInput {
    let parts = fixture
        .elements
        .iter()
        .map(|elem| sg::ConnectivityPart {
            name: elem.name.clone(),
            pins: element_connections(fixture, elem, dut_ports, gates),
            source: place_to_span(&elem.place),
        })
        .collect();
    sg::ConnectivityInput {
        ports: Vec::new(),
        parts,
        wires: wire_inputs(fixture),
        labels: label_inputs(fixture),
        absent_parts: BTreeMap::new(),
        ground_net: Some(fixture.ground.name.clone()),
        check_nets_rule: false,
    }
}

/// Infers the block under test's connection names from `fixture`'s wires and labels
/// when no circuit schema is available (used by `hooks_spec`).
pub fn infer_dut_ports(fixture: &Fixture) -> Vec<String> {
    let dut_names: Vec<&str> = fixture
        .elements
        .iter()
        .filter(|e| matches!(element_kind(e), Some(ElementKind::Dut)))
        .map(|e| e.name.as_str())
        .collect();
    infer_connections(fixture, &dut_names)
}

/// The connections that `fixture`'s wires and labels name of the elements `names`,
/// sorted.
fn infer_connections(fixture: &Fixture, names: &[&str]) -> Vec<String> {
    let mut connections = BTreeSet::new();
    for wire in &fixture.wires {
        for step in &wire.steps {
            if let Some(wire_step::Kind::Connection(connection)) = &step.kind
                && names.contains(&connection.part.as_str())
            {
                connections.insert(connection.name.clone());
            }
        }
    }
    for label in &fixture.labels {
        if let Some(label::At::Connection(connection)) = &label.at
            && names.contains(&connection.part.as_str())
        {
            connections.insert(connection.name.clone());
        }
    }
    connections.into_iter().collect()
}

/// Rewrites `fixture` in place for `hooks_spec` so that layout coordinates,
/// orientations, wires and label ordering do not affect the derived hooks file:
/// every element is placed at `(0, 0)` with no flip/turn, `wires` is cleared,
/// and `labels` carries one label per `(element, connection)` in fixed
/// deterministic order.
pub fn strip_fixture_geometry(fixture: &mut Fixture) -> Result<(), Vec<Diagnostic>> {
    let dut_ports = infer_dut_ports(fixture);
    let conn = resolve_geometry_fixture(fixture, &dut_ports, &|_| None, true)?;
    // Each element's connections, a driver's those that the fixture names of it.
    let connections: Vec<Vec<String>> = fixture
        .elements
        .iter()
        .map(|elem| element_connections(fixture, elem, &dut_ports, &|_| None))
        .collect();

    let mut by_part: BTreeMap<&str, BTreeMap<&str, &str>> = BTreeMap::new();
    for (part_name, connections) in &conn.pin_nets {
        let entry = by_part.entry(part_name.as_str()).or_default();
        for (connection, net) in connections {
            entry.insert(connection.as_str(), net.as_str());
        }
    }

    let mut labels = Vec::new();
    for (elem, connection_names) in fixture.elements.iter_mut().zip(connections) {
        elem.at = MessageField::some(GridPoint {
            x: 0,
            y: 0,
            place: MessageField::none(),
            ..Default::default()
        });
        elem.flip = false;
        elem.turn = 0;
        elem.doc.clear();

        let block = crate::check::kind(elem).is_some_and(ElementKind::is_block);
        if let Some(connection_map) = by_part.get(elem.name.as_str()) {
            for name in connection_names {
                if let Some(&net) = connection_map.get(name.as_str()) {
                    labels.push(Label {
                        net: net.to_string(),
                        place: MessageField::none(),
                        at: Some(label::At::Connection(Box::new(ConnectionRef {
                            part: elem.name.clone(),
                            name,
                            place: MessageField::none(),
                            kind: crate::references::held(reference_kinds::Kind::connection(block)),
                            ..Default::default()
                        }))),
                        side: EnumValue::from(LabelSide::LABEL_SIDE_UNSPECIFIED),
                        side_place: MessageField::none(),
                        doc: String::new(),
                        ..Default::default()
                    });
                }
            }
        }
    }
    fixture.wires.clear();
    fixture.labels = labels;
    Ok(())
}

/// Built-in triangle symbol for `driver(...)` of a gate whose inputs are
/// `inputs`: its inputs down the left, `y` (right), `vdd` (top) and `vss`
/// (bottom), inside an outline marked `4×`, 6×6 or as tall as its inputs
/// need; the inputs named where there are several, to tell them apart, the
/// mark off the row of each name. Or
/// why there is none: an input whose name a symbol can't draw, `b[0]`.
pub fn driver_symbol(inputs: &[String]) -> Result<symbol_proto::Symbol, String> {
    let mut ports: Vec<sg::PortSpec> = inputs
        .iter()
        .map(|input| sg::PortSpec::new(input, sg::PortDirection::Input, sg::PortRole::Signal))
        .collect();
    ports.extend([
        sg::PortSpec::new("y", sg::PortDirection::Output, sg::PortRole::Signal),
        sg::PortSpec::new("vdd", sg::PortDirection::Inout, sg::PortRole::Supply),
        sg::PortSpec::new("vss", sg::PortDirection::Inout, sg::PortRole::Ground),
    ]);
    let mut names = BTreeMap::new();
    if let [input] = inputs {
        names.insert(input.clone(), String::new());
    }
    names.insert("y".to_string(), String::new());
    names.insert("vdd".to_string(), String::new());
    names.insert("vss".to_string(), String::new());
    let height = (2 * i32::try_from(inputs.len()).unwrap_or(i32::MAX / 4) + 2).max(6);
    let spec = sg::OutlineSpec {
        kind: sg::OutlineKind::Triangle,
        left: inputs.iter().cloned().map(Some).collect(),
        right: vec![Some("y".to_string())],
        top: vec![Some("vdd".to_string())],
        bottom: vec![Some("vss".to_string())],
        size: Some((6, height)),
        names,
        label: Some("4×".to_string()),
        art: None,
    };
    let mut symbol = sg::build_outline(&spec, &ports).map_err(|errors| {
        errors
            .into_iter()
            .map(|error| error.message)
            .collect::<Vec<_>>()
            .join("; ")
    })?;
    // An odd count of named inputs puts one on the middle row, where the
    // outline centres its mark: the mark stands a step below it, between
    // that input's name and the next, as two inputs' names stand a step
    // above and below it.
    if inputs.len() > 1 && inputs.len() % 2 == 1 {
        for text in symbol
            .texts
            .iter_mut()
            .filter(|text| text.css_class == "label")
        {
            text.y += 1.0;
        }
    }
    Ok(symbol)
}

/// Formats an element's written value expression(s) for display beside its
/// symbol in a fixture scene (`ScenePart.size_text`).
pub fn format_element_value(element: &Element) -> String {
    match &element.kind {
        Some(element::Kind::VoltageSource(src)) | Some(element::Kind::CurrentSource(src)) => {
            let mut text = canonical_expression(&src.dc);
            if let Some(ac) = src.ac.as_option() {
                let _ = write!(text, ", AC {}", canonical_expression(ac));
                if let Some(phase) = src.ac_phase.as_option() {
                    let _ = write!(text, " @ {}", canonical_expression(phase));
                }
            }
            match &src.transient {
                Some(source::Transient::Pulse(pulse)) => {
                    let [initial, pulsed] = transient::pulse_levels(pulse);
                    let _ = write!(
                        text,
                        ", pulse({}..{})",
                        canonical_expression(initial),
                        canonical_expression(pulsed)
                    );
                }
                Some(source::Transient::PiecewiseLinear(waveform)) => {
                    let _ = write!(text, ", piecewise_linear({} pts)", waveform.points.len());
                }
                None => {}
            }
            text
        }
        Some(element::Kind::Resistor(passive))
        | Some(element::Kind::Capacitor(passive))
        | Some(element::Kind::Inductor(passive)) => canonical_expression(&passive.value),
        Some(element::Kind::Vcvs(controlled)) | Some(element::Kind::Vccs(controlled)) => {
            canonical_expression(&controlled.value)
        }
        // Each value after its keyword, as the file writes them.
        Some(element::Kind::Switch(switch)) => elements::switch_values(switch)
            .into_iter()
            .map(|(value, written)| format!("{} {}", value.keyword, canonical_expression(written)))
            .collect::<Vec<_>>()
            .join(", "),
        Some(element::Kind::Dut(_)) | Some(element::Kind::Driver(_)) | None => String::new(),
    }
}

fn gate_module_name(package: &Package, child: &str) -> Result<String, String> {
    if child.is_empty() {
        return Ok(package.top.clone());
    }
    let top = package
        .modules
        .iter()
        .find(|m| m.name == package.top)
        .ok_or_else(|| format!("the block's package has no module {}", package.top))?;
    let instances = match &top.body {
        Some(module::Body::Netlist(netlist)) => netlist.instances.as_slice(),
        _ => &[],
    };
    instances
        .iter()
        .find(|inst| inst.name == child)
        .map(|inst| inst.module.clone())
        .ok_or_else(|| format!("the block under test places no child `{child}`"))
}

/// The names of the ports of `package`'s module `name`, in its order; none
/// of a module that it lacks.
fn module_ports(package: &Package, name: &str) -> Vec<String> {
    package
        .modules
        .iter()
        .find(|m| m.name == name)
        .map(|m| m.ports.iter().map(|p| p.name.clone()).collect())
        .unwrap_or_default()
}

/// `port`'s name, direction and role, by circuit.proto's names, `INPUT`
/// and `SIGNAL`, each `UNKNOWN` where its value is none that the proto
/// names: as a schema carries them (`Schema::with_port_kinds`), and as the
/// checker, the runner and a picture hold a driver's gate to them
/// (`chained_input`).
pub fn circuit_port_kind(port: &CircuitPort) -> (String, String, String) {
    let name = |known: Option<String>| known.unwrap_or_else(|| "UNKNOWN".to_string());
    (
        port.name.clone(),
        name(port.direction.as_known().map(|found| format!("{found:?}"))),
        name(port.role.as_known().map(|found| format!("{found:?}"))),
    )
}

/// The direction and role of each port of `package`'s module `name`, by
/// its name (`circuit_port_kind`); none of a module that it lacks.
fn module_port_kinds(package: &Package, name: &str) -> BTreeMap<String, (String, String)> {
    package
        .modules
        .iter()
        .find(|m| m.name == name)
        .map(|module| {
            module
                .ports
                .iter()
                .map(circuit_port_kind)
                .map(|(port, direction, role)| (port, (direction, role)))
                .collect()
        })
        .unwrap_or_default()
}

fn build_part_inputs(
    fixture: &Fixture,
    package: &Package,
    symbol: Option<&symbol_proto::Symbol>,
) -> Result<Vec<sg::PartInput>, Vec<Diagnostic>> {
    let top = package
        .modules
        .iter()
        .find(|m| m.name == package.top)
        .ok_or_else(|| {
            vec![Diagnostic::new(
                File::Bench,
                At::of(&fixture.place),
                format!("the block's package has no top module `{}`", package.top),
            )]
        })?;
    let dut_ports: Vec<String> = top.ports.iter().map(|p| p.name.clone()).collect();
    let dut_symbol = match symbol {
        Some(sym) => sym.clone(),
        None => sg::default_box(&circuit_port_specs(&top.ports)).map_err(|errs| {
            errs.into_iter()
                .map(|e| Diagnostic::new(File::Bench, At::of(&fixture.place), e.message))
                .collect::<Vec<_>>()
        })?,
    };
    let mut parts = Vec::with_capacity(fixture.elements.len());
    let mut errors = Vec::new();
    for elem in &fixture.elements {
        let at = elem
            .at
            .as_option()
            .map(|pt| sg::GridPoint::new(pt.x, pt.y))
            .unwrap_or_else(|| sg::GridPoint::new(0, 0));
        let source = place_to_span(&elem.place);
        let value_text = format_element_value(elem);
        match &elem.kind {
            Some(element::Kind::Dut(_)) => parts.push(sg::PartInput {
                name: elem.name.clone(),
                kind: sg::PartKind::Instance,
                symbol_id: Some(format!("dut:{}", display_module_name(&top.name))),
                symbol: Some(dut_symbol.clone()),
                expected_ports: Some(dut_ports.clone()),
                at,
                flip: elem.flip,
                turn: elem.turn,
                device_class: String::new(),
                size_text: String::new(),
                size_formula: String::new(),
                child_module: display_module_name(&top.name).to_string(),
                doc: elem.doc.clone(),
                source,
            }),
            Some(element::Kind::Driver(drv)) => {
                // A child is refused at its own place, its name.
                let place = drv
                    .child
                    .as_option()
                    .map_or(&elem.place, |child| &child.place);
                let gate_mod = match driver_child(drv)
                    .map_err(|why| format!("{}'s {why}", elem.name))
                    .and_then(|child| {
                        gate_module_name(package, child)
                            .map_err(|why| format!("{}: {why}", elem.name))
                    }) {
                    Ok(m) => m,
                    Err(why) => {
                        errors.push(Diagnostic::new(File::Bench, At::of(place), why));
                        continue;
                    }
                };
                let child = driver_child(drv).unwrap_or_default();
                // The gate as the checker and the runner hold it, by its
                // ports' names and, where its circuit states them, their
                // directions and roles (`chained_input`), so that a picture
                // draws no driver that they refuse.
                let ports = module_ports(package, &gate_mod);
                let kinds = module_port_kinds(package, &gate_mod);
                let (gate, owner) = if child.is_empty() {
                    (
                        "the block under test".to_string(),
                        "the block's".to_string(),
                    )
                } else {
                    (
                        format!("the block under test's child {child}"),
                        format!("{child}'s"),
                    )
                };
                if let Err(why) = chained_input(
                    &elem.name,
                    &gate,
                    &owner,
                    &ports,
                    &kinds,
                    drv.input.as_option().map(|input| input.name.as_str()),
                ) {
                    errors.push(Diagnostic::new(File::Bench, At::of(&elem.place), why));
                    continue;
                }
                // Its connections, the gate's ports, and its triangle, of the
                // gate's inputs: an inverter's is the symbol `bench:driver`.
                let connections = driver_ports(&ports);
                let inputs: Vec<String> = connections
                    .iter()
                    .filter(|connection| !["y", "vdd", "vss"].contains(&connection.as_str()))
                    .cloned()
                    .collect();
                let symbol = match driver_symbol(&inputs) {
                    Ok(symbol) => symbol,
                    Err(why) => {
                        errors.push(Diagnostic::new(
                            File::Bench,
                            At::of(&elem.place),
                            format!(
                                "{}'s triangle can't draw its gate's inputs: {why}",
                                elem.name
                            ),
                        ));
                        continue;
                    }
                };
                let symbol_id = if inputs == ["a"] {
                    "bench:driver".to_string()
                } else {
                    format!("bench:driver:{}", inputs.join(","))
                };
                parts.push(sg::PartInput {
                    name: elem.name.clone(),
                    kind: sg::PartKind::Instance,
                    symbol_id: Some(symbol_id),
                    symbol: Some(symbol),
                    expected_ports: Some(connections),
                    at,
                    flip: elem.flip,
                    turn: elem.turn,
                    device_class: String::new(),
                    size_text: String::new(),
                    size_formula: String::new(),
                    child_module: format!("4× {}", display_module_name(&gate_mod)),
                    doc: elem.doc.clone(),
                    source,
                });
            }
            Some(element::Kind::VoltageSource(_)) => parts.push(sg::PartInput {
                name: elem.name.clone(),
                kind: sg::PartKind::Device(sg::DeviceKind::Vsource),
                symbol_id: None,
                symbol: None,
                expected_ports: None,
                at,
                flip: elem.flip,
                turn: elem.turn,
                device_class: String::new(),
                size_text: value_text.clone(),
                size_formula: value_text,
                child_module: String::new(),
                doc: elem.doc.clone(),
                source,
            }),
            Some(element::Kind::CurrentSource(_)) => parts.push(sg::PartInput {
                name: elem.name.clone(),
                kind: sg::PartKind::Device(sg::DeviceKind::Isource),
                symbol_id: None,
                symbol: None,
                expected_ports: None,
                at,
                flip: elem.flip,
                turn: elem.turn,
                device_class: String::new(),
                size_text: value_text.clone(),
                size_formula: value_text,
                child_module: String::new(),
                doc: elem.doc.clone(),
                source,
            }),
            Some(element::Kind::Resistor(_)) => parts.push(sg::PartInput {
                name: elem.name.clone(),
                kind: sg::PartKind::Device(sg::DeviceKind::IdealResistor),
                symbol_id: None,
                symbol: None,
                expected_ports: None,
                at,
                flip: elem.flip,
                turn: elem.turn,
                device_class: String::new(),
                size_text: value_text.clone(),
                size_formula: value_text,
                child_module: String::new(),
                doc: elem.doc.clone(),
                source,
            }),
            Some(element::Kind::Capacitor(_)) => parts.push(sg::PartInput {
                name: elem.name.clone(),
                kind: sg::PartKind::Device(sg::DeviceKind::Capacitor),
                symbol_id: None,
                symbol: None,
                expected_ports: None,
                at,
                flip: elem.flip,
                turn: elem.turn,
                device_class: String::new(),
                size_text: value_text.clone(),
                size_formula: value_text,
                child_module: String::new(),
                doc: elem.doc.clone(),
                source,
            }),
            Some(element::Kind::Inductor(_)) => parts.push(sg::PartInput {
                name: elem.name.clone(),
                kind: sg::PartKind::Device(sg::DeviceKind::Inductor),
                symbol_id: None,
                symbol: None,
                expected_ports: None,
                at,
                flip: elem.flip,
                turn: elem.turn,
                device_class: String::new(),
                size_text: value_text.clone(),
                size_formula: value_text,
                child_module: String::new(),
                doc: elem.doc.clone(),
                source,
            }),
            Some(element::Kind::Switch(_)) => parts.push(sg::PartInput {
                name: elem.name.clone(),
                kind: sg::PartKind::Device(sg::DeviceKind::Switch),
                symbol_id: None,
                symbol: None,
                expected_ports: None,
                at,
                flip: elem.flip,
                turn: elem.turn,
                device_class: String::new(),
                size_text: value_text.clone(),
                size_formula: value_text,
                child_module: String::new(),
                doc: elem.doc.clone(),
                source,
            }),
            Some(element::Kind::Vcvs(_)) => parts.push(sg::PartInput {
                name: elem.name.clone(),
                kind: sg::PartKind::Device(sg::DeviceKind::Vcvs),
                symbol_id: None,
                symbol: None,
                expected_ports: None,
                at,
                flip: elem.flip,
                turn: elem.turn,
                device_class: String::new(),
                size_text: value_text.clone(),
                size_formula: value_text,
                child_module: String::new(),
                doc: elem.doc.clone(),
                source,
            }),
            Some(element::Kind::Vccs(_)) => parts.push(sg::PartInput {
                name: elem.name.clone(),
                kind: sg::PartKind::Device(sg::DeviceKind::Vccs),
                symbol_id: None,
                symbol: None,
                expected_ports: None,
                at,
                flip: elem.flip,
                turn: elem.turn,
                device_class: String::new(),
                size_text: value_text.clone(),
                size_formula: value_text,
                child_module: String::new(),
                doc: elem.doc.clone(),
                source,
            }),
            None => errors.push(Diagnostic::new(
                File::Bench,
                At::of(&elem.place),
                format!("element {} has no kind", elem.name),
            )),
        }
    }
    if !errors.is_empty() {
        return Err(errors);
    }
    Ok(parts)
}

/// Builds and validates `fixture`'s [`sg::Resolved`] scene against the block's
/// `package` and optional `symbol`.
pub fn fixture_scene(
    fixture: &Fixture,
    bench_path: &str,
    package: &Package,
    symbol: Option<&symbol_proto::Symbol>,
) -> Result<sg::Resolved, Vec<Diagnostic>> {
    let parts = build_part_inputs(fixture, package, symbol)?;
    let input = sg::SceneInput {
        module: fixture.name.clone(),
        source_path: bench_path.to_string(),
        doc: fixture.doc.clone(),
        ports: Vec::new(),
        parts,
        wires: wire_inputs(fixture),
        labels: label_inputs(fixture),
        pairs: Vec::new(),
        absent_parts: BTreeMap::new(),
        ground_net: Some(fixture.ground.name.clone()),
        check_nets_rule: false,
        sizes_in_um: false,
    };
    let resolved = sg::resolve(&input).map_err(|errs| map_geometry_errors(errs, fixture))?;
    let errors = validate_fixture_nets(fixture, &resolved.pin_nets, true);
    if !errors.is_empty() {
        return Err(errors);
    }
    Ok(resolved)
}

/// Formats a placement report (boxes, text rooms, pins, and wire bends) for
/// `fixture`. Works even when wires fail picture checks.
pub fn fixture_places(
    fixture: &Fixture,
    package: &Package,
    symbol: Option<&symbol_proto::Symbol>,
) -> Result<String, Vec<Diagnostic>> {
    let part_inputs = build_part_inputs(fixture, package, symbol)?;
    let wire_ins = wire_inputs(fixture);
    let label_ins = label_inputs(fixture);
    let resolved_parts = sg::scene_part_places(
        &[],
        &part_inputs,
        &wire_ins,
        &label_ins,
        Some(&fixture.ground.name),
    )
    .map_err(|errs| map_geometry_errors(errs, fixture))?;
    let wire_places = sg::resolve_wire_places(&resolved_parts, &[], &wire_ins);

    // Best-effort lookup of the connections' nets even if wires have picture errors.
    let mut connection_net_map: BTreeMap<(String, String), String> = BTreeMap::new();
    for label in &fixture.labels {
        if let Some(label::At::Connection(connection)) = &label.at {
            connection_net_map.insert(
                (connection.part.clone(), connection.name.clone()),
                label.net.clone(),
            );
        }
    }
    for wire in &fixture.wires {
        let last = wire.steps.len().saturating_sub(1);
        for (i, step) in wire.steps.iter().enumerate() {
            if (i == 0 || i == last)
                && let Some(wire_step::Kind::Connection(connection)) = &step.kind
            {
                connection_net_map
                    .entry((connection.part.clone(), connection.name.clone()))
                    .or_insert_with(|| wire.net.clone());
            }
        }
    }

    let mut out = String::new();
    let _ = writeln!(
        out,
        "fixture {} (ground {})",
        fixture.name, fixture.ground.name
    );
    let _ = writeln!(out, "elements:");
    for (part_place, part_in) in resolved_parts.iter().zip(&part_inputs) {
        let detail = match part_place.kind {
            sg::PartKind::Device(dk) => {
                if part_in.size_text.is_empty() {
                    dk.as_str().to_string()
                } else {
                    format!("{} {}", dk.as_str(), part_in.size_text)
                }
            }
            sg::PartKind::Instance => {
                if part_in.child_module.is_empty() {
                    "instance".to_string()
                } else {
                    format!("instance {}", part_in.child_module)
                }
            }
        };
        let _ = writeln!(
            out,
            "  {} ({detail}) at {} flip={} turn={} box {} text_room {}",
            part_place.name,
            part_place.transform.at,
            part_place.transform.flip,
            part_place.transform.turn.degrees(),
            part_place.box_world,
            part_place.text_room_world,
        );
        for pin in &part_place.pins {
            let net = connection_net_map
                .get(&(part_place.name.clone(), pin.name.clone()))
                .map_or("<unconnected>", String::as_str);
            let _ = writeln!(
                out,
                "    pin {} at {} dir {} net {net}",
                pin.name, pin.at, pin.direction
            );
        }
    }
    if !wire_places.is_empty() {
        let _ = writeln!(out, "wires:");
        for wp in &wire_places {
            match &wp.result {
                Ok(points) => {
                    let path = points
                        .iter()
                        .map(ToString::to_string)
                        .collect::<Vec<_>>()
                        .join(" -> ");
                    let _ = writeln!(out, "  wire {}: {path}", wp.net);
                }
                Err(err) => {
                    let _ = writeln!(out, "  wire {}: ERROR: {}", wp.net, err.message);
                }
            }
        }
    }
    Ok(out)
}

fn shift_coord(
    value: &mut i32,
    place: &Place,
    from: i32,
    by: i32,
    axis_name: &str,
    errors: &mut Vec<Diagnostic>,
) {
    if *value < from {
        return;
    }
    match value.checked_add(by) {
        Some(next) if next >= 0 => *value = next,
        Some(next) => errors.push(Diagnostic::new(
            File::Bench,
            At::of(place),
            format!(
                "shifting {axis_name}={} by {by} yields negative coordinate {next}",
                *value
            ),
        )),
        None => errors.push(Diagnostic::new(
            File::Bench,
            At::of(place),
            format!(
                "shifting {axis_name}={} by {by} overflows 32-bit coordinates",
                *value
            ),
        )),
    }
}

fn shift_point(pt: &mut GridPoint, axis: Axis, from: i32, by: i32, errors: &mut Vec<Diagnostic>) {
    let place = (*pt.place).clone();
    match axis {
        Axis::X => shift_coord(&mut pt.x, &place, from, by, "x", errors),
        Axis::Y => shift_coord(&mut pt.y, &place, from, by, "y", errors),
    }
}

/// Shifts page coordinates `>= from` along `axis` by `by` in one named geometry
/// fixture (when `fixture_filter` is `Some`) or in all geometry fixtures of
/// `text`, and prints the bench canonically.
pub fn shift_bench(
    text: &str,
    fixture_filter: Option<&str>,
    axis: Axis,
    from: i32,
    by: i32,
) -> Result<String, Vec<Diagnostic>> {
    let mut bench = read_bench(text)?;
    let mut errors = Vec::new();
    let mut shifted_any = false;

    if let Some(target) = fixture_filter {
        let Some(fixture) = bench.fixtures.iter_mut().find(|f| f.name == target) else {
            let available: Vec<&str> = bench.fixtures.iter().map(|f| f.name.as_str()).collect();
            return Err(vec![Diagnostic::new(
                File::Bench,
                None,
                format!(
                    "bench has no fixture `{target}` (its fixtures are {})",
                    if available.is_empty() {
                        "none".to_string()
                    } else {
                        available.join(", ")
                    }
                ),
            )]);
        };
        shift_fixture(fixture, axis, from, by, &mut errors);
        shifted_any = true;
    } else {
        for fixture in &mut bench.fixtures {
            shift_fixture(fixture, axis, from, by, &mut errors);
            shifted_any = true;
        }
    }

    if !shifted_any {
        return Err(vec![Diagnostic::new(
            File::Bench,
            None,
            "bench has no fixtures to shift",
        )]);
    }
    if !errors.is_empty() {
        return Err(errors);
    }
    let printed = print_bench(&bench);
    crate::format(&printed, File::Bench)
}

fn shift_fixture(
    fixture: &mut Fixture,
    axis: Axis,
    from: i32,
    by: i32,
    errors: &mut Vec<Diagnostic>,
) {
    for elem in &mut fixture.elements {
        if let Some(at) = elem.at.as_option_mut() {
            shift_point(at, axis, from, by, errors);
        }
    }
    for wire in &mut fixture.wires {
        for step in &mut wire.steps {
            let place = (*step.place).clone();
            match &mut step.kind {
                Some(wire_step::Kind::Point(pt)) => shift_point(pt, axis, from, by, errors),
                Some(wire_step::Kind::TrackX(v)) if axis == Axis::X => {
                    shift_coord(v, &place, from, by, "x", errors);
                }
                Some(wire_step::Kind::TrackY(v)) if axis == Axis::Y => {
                    shift_coord(v, &place, from, by, "y", errors);
                }
                Some(
                    wire_step::Kind::Connection(_)
                    | wire_step::Kind::TrackX(_)
                    | wire_step::Kind::TrackY(_),
                )
                | None => {}
            }
        }
    }
    for label in &mut fixture.labels {
        if let Some(label::At::Point(pt)) = &mut label.at {
            shift_point(pt, axis, from, by, errors);
        }
    }
}
