//! Geometry fixtures: bridging `.bench` [`Fixture`]s to `schematic_geometry`
//! for connectivity resolution, full scene construction (`bench_scenes`),
//! placement inspection (`bench_places`), coordinate shifting (`bench_shift`),
//! ASCII-to-geometry conversion (`bench_convert`), and `hooks_spec` geometry
//! stripping (proposals/schematic_geometry.md, Step 7).

use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;

use buffa::{EnumValue, MessageField};
use circuit_rust_proto::ledare::{Package, Port as CircuitPort, module, port as circuit_port};
use schematic_geometry as sg;
use schematic_geometry::symbol_proto;
use schematic_parser::PinNames;

use crate::diagnostic::{At, Diagnostic, File};
use crate::model::{
    Element, Fixture, GridPoint, Label, LabelSide, PinRef, Place, element, label, source, wire_step,
};
use crate::print::{canonical_expression, print_bench};
use crate::read::read_bench;
use crate::roles::{DRIVER_PINS, ElementKind};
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
                    Some(wire_step::Kind::Pin(pin)) => {
                        Some(sg::WireStep::Pin(sg::PinRef::new(&pin.part, &pin.pin)))
                    }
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
                Some(label::At::Pin(pin)) => sg::LabelAt::Pin(sg::PinRef::new(&pin.part, &pin.pin)),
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
/// pin-bearing `pin_nets`:
/// - every net mentioned in `wires` or `labels` connects to at least one
///   element pin (no pinless floating wires or labels);
/// - no net (pin-connected or wire/label-only) collides with SPICE's reserved
///   ground (`"gnd"` or `"0"`, case-insensitive) unless it is `fixture.ground`;
/// - no two distinct nets differ only in ASCII case (SPICE is case-insensitive);
/// - when `check_ground_present` is true, `fixture.ground` is one of the
///   fixture's pin-connected nets.
pub(crate) fn validate_fixture_nets(
    fixture: &Fixture,
    pin_nets: &[(String, Vec<(String, String)>)],
    check_ground_present: bool,
) -> Vec<Diagnostic> {
    let mut errors = Vec::new();
    let mut pin_bearing: BTreeSet<&str> = BTreeSet::new();
    for (_, pins) in pin_nets {
        for (_, net) in pins {
            if !net.is_empty() {
                pin_bearing.insert(net.as_str());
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

    // 1. Refuse pinless nets (floating wires or labels connected to zero pins).
    for &net in &mentioned_order {
        if !pin_bearing.contains(net) {
            let place = first_place.get(net).copied().unwrap_or(&fixture.place);
            errors.push(Diagnostic::new(
                File::Bench,
                At::of(place),
                format!(
                    "fixture {} has net `{net}` on no element pin: connect it to a pin or remove it",
                    fixture.name
                ),
            ));
        }
    }

    let mut all_nets: Vec<&str> = mentioned_order;
    for &net in &pin_bearing {
        if !first_place.contains_key(net) {
            all_nets.push(net);
        }
    }

    // 2. Refuse SPICE reserved ground ("gnd" / "0") on any net (including
    //    pinless wire/label-only nets) other than `fixture.ground`.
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

    // 4. Verify ground net exists among pin-bearing nets when requested.
    if check_ground_present && !pin_bearing.contains(ground) {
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

/// Resolves a geometry `fixture`'s connectivity against `dut_ports` through
/// `schematic_geometry::resolve_connectivity` and validates all fixture-level
/// net rules (no pinless nets, no reserved SPICE ground collision, no
/// case-only net collisions, and optionally that `fixture.ground` is present).
pub fn resolve_geometry_fixture(
    fixture: &Fixture,
    dut_ports: &[String],
    check_ground_present: bool,
) -> Result<sg::Connectivity, Vec<Diagnostic>> {
    let input = connectivity_input(fixture, dut_ports);
    let conn =
        sg::resolve_connectivity(&input).map_err(|errs| map_geometry_errors(errs, fixture))?;
    let errors = validate_fixture_nets(fixture, &conn.pin_nets, check_ground_present);
    if !errors.is_empty() {
        return Err(errors);
    }
    Ok(conn)
}

/// Builds a [`sg::ConnectivityInput`] for a geometry `fixture` given the block
/// under test's `dut_ports`.
pub fn connectivity_input(fixture: &Fixture, dut_ports: &[String]) -> sg::ConnectivityInput {
    let parts = fixture
        .elements
        .iter()
        .map(|elem| {
            let pins = match element_kind(elem) {
                Some(ElementKind::Dut) => dut_ports.to_vec(),
                Some(other) => other.pins().iter().map(|p| (*p).to_string()).collect(),
                None => Vec::new(),
            };
            sg::ConnectivityPart {
                name: elem.name.clone(),
                pins,
                source: place_to_span(&elem.place),
            }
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

/// Infers the block under test's pin names from `fixture`'s wires and labels
/// when no circuit schema is available (used by `hooks_spec`).
pub fn infer_dut_ports(fixture: &Fixture) -> Vec<String> {
    let dut_names: BTreeSet<&str> = fixture
        .elements
        .iter()
        .filter(|e| matches!(element_kind(e), Some(ElementKind::Dut)))
        .map(|e| e.name.as_str())
        .collect();
    let mut pins = BTreeSet::new();
    for wire in &fixture.wires {
        for step in &wire.steps {
            if let Some(wire_step::Kind::Pin(pin)) = &step.kind
                && dut_names.contains(pin.part.as_str())
            {
                pins.insert(pin.pin.clone());
            }
        }
    }
    for label in &fixture.labels {
        if let Some(label::At::Pin(pin)) = &label.at
            && dut_names.contains(pin.part.as_str())
        {
            pins.insert(pin.pin.clone());
        }
    }
    pins.into_iter().collect()
}

/// Rewrites a geometry `fixture` in place for `hooks_spec` so that layout
/// coordinates, orientations, wires and label ordering do not affect the
/// derived hooks file: every element is placed at `(0, 0)` with no flip/turn,
/// `wires` is cleared, and `labels` carries one pin label per `(element, pin)`
/// in fixed deterministic order.
///
/// ASCII `drawing` fixtures are left untouched (except doc stripping handled by
/// the caller).
pub fn strip_fixture_geometry(fixture: &mut Fixture) -> Result<(), Vec<Diagnostic>> {
    if fixture.drawing.is_set() {
        return Ok(());
    }
    let dut_ports = infer_dut_ports(fixture);
    let conn = resolve_geometry_fixture(fixture, &dut_ports, true)?;

    let mut by_part: BTreeMap<&str, BTreeMap<&str, &str>> = BTreeMap::new();
    for (part_name, pins) in &conn.pin_nets {
        let entry = by_part.entry(part_name.as_str()).or_default();
        for (pin, net) in pins {
            entry.insert(pin.as_str(), net.as_str());
        }
    }

    let mut labels = Vec::new();
    for elem in &mut fixture.elements {
        elem.at = MessageField::some(GridPoint {
            x: 0,
            y: 0,
            place: MessageField::none(),
            ..Default::default()
        });
        elem.flip = false;
        elem.turn = 0;
        elem.doc.clear();

        let pin_names: Vec<String> = match element_kind(elem) {
            Some(ElementKind::Dut) => dut_ports.clone(),
            Some(other) => other.pins().iter().map(|p| (*p).to_string()).collect(),
            None => Vec::new(),
        };
        if let Some(pin_map) = by_part.get(elem.name.as_str()) {
            for pin in pin_names {
                if let Some(&net) = pin_map.get(pin.as_str()) {
                    labels.push(Label {
                        net: net.to_string(),
                        place: MessageField::none(),
                        at: Some(label::At::Pin(Box::new(PinRef {
                            part: elem.name.clone(),
                            pin,
                            place: MessageField::none(),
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

/// Built-in triangle symbol for `driver(...)`: pins `a` (left), `y` (right),
/// `vdd` (top), `vss` (bottom), inside a 6×6 outline marked `4×`.
pub fn driver_symbol() -> symbol_proto::Symbol {
    let ports = vec![
        sg::PortSpec::new("a", sg::PortDirection::Input, sg::PortRole::Signal),
        sg::PortSpec::new("y", sg::PortDirection::Output, sg::PortRole::Signal),
        sg::PortSpec::new("vdd", sg::PortDirection::Inout, sg::PortRole::Supply),
        sg::PortSpec::new("vss", sg::PortDirection::Inout, sg::PortRole::Ground),
    ];
    let mut names = BTreeMap::new();
    names.insert("a".to_string(), String::new());
    names.insert("y".to_string(), String::new());
    names.insert("vdd".to_string(), String::new());
    names.insert("vss".to_string(), String::new());
    let spec = sg::OutlineSpec {
        kind: sg::OutlineKind::Triangle,
        left: vec![Some("a".to_string())],
        right: vec![Some("y".to_string())],
        top: vec![Some("vdd".to_string())],
        bottom: vec![Some("vss".to_string())],
        size: Some((6, 6)),
        names,
        label: Some("4×".to_string()),
        art: None,
    };
    sg::build_outline(&spec, &ports).expect("built-in driver triangle symbol is valid")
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
                Some(source::Transient::Pwl(pwl)) => {
                    let _ = write!(text, ", pwl({} pts)", pwl.points.len());
                }
                None => {}
            }
            text
        }
        Some(element::Kind::Resistor(passive))
        | Some(element::Kind::Capacitor(passive))
        | Some(element::Kind::Inductor(passive)) => canonical_expression(&passive.value),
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
    let drv_symbol = driver_symbol();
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
                let child = drv.gate.as_option().map_or("", |g| g.child.as_str());
                let gate_mod = match gate_module_name(package, child) {
                    Ok(m) => m,
                    Err(why) => {
                        errors.push(Diagnostic::new(
                            File::Bench,
                            At::of(&elem.place),
                            format!("{}: {why}", elem.name),
                        ));
                        continue;
                    }
                };
                parts.push(sg::PartInput {
                    name: elem.name.clone(),
                    kind: sg::PartKind::Instance,
                    symbol_id: Some("bench:driver".to_string()),
                    symbol: Some(drv_symbol.clone()),
                    expected_ports: Some(DRIVER_PINS.iter().map(|p| (*p).to_string()).collect()),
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

/// Builds and validates a geometry `fixture`'s [`sg::Resolved`] scene against
/// the block's `package` and optional `symbol`.
pub fn fixture_scene(
    fixture: &Fixture,
    bench_path: &str,
    package: &Package,
    symbol: Option<&symbol_proto::Symbol>,
) -> Result<sg::Resolved, Vec<Diagnostic>> {
    if fixture.drawing.is_set() {
        return Err(vec![Diagnostic::new(
            File::Bench,
            At::of(&fixture.place),
            format!(
                "fixture {} uses legacy ASCII `drawing`, which has no geometry scene",
                fixture.name
            ),
        )]);
    }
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

/// Formats a placement report (boxes, text rooms, pins, and wire bends) for a
/// geometry `fixture`. Works even when wires fail picture checks.
pub fn fixture_places(
    fixture: &Fixture,
    package: &Package,
    symbol: Option<&symbol_proto::Symbol>,
) -> Result<String, Vec<Diagnostic>> {
    if fixture.drawing.is_set() {
        return Err(vec![Diagnostic::new(
            File::Bench,
            At::of(&fixture.place),
            format!(
                "fixture {} uses legacy ASCII `drawing`, which has no geometry places",
                fixture.name
            ),
        )]);
    }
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

    // Best-effort pin-to-net lookup even if wires have picture errors.
    let mut pin_net_map: BTreeMap<(String, String), String> = BTreeMap::new();
    for label in &fixture.labels {
        if let Some(label::At::Pin(pin)) = &label.at {
            pin_net_map.insert((pin.part.clone(), pin.pin.clone()), label.net.clone());
        }
    }
    for wire in &fixture.wires {
        let last = wire.steps.len().saturating_sub(1);
        for (i, step) in wire.steps.iter().enumerate() {
            if (i == 0 || i == last)
                && let Some(wire_step::Kind::Pin(pin)) = &step.kind
            {
                pin_net_map
                    .entry((pin.part.clone(), pin.pin.clone()))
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
            let net = pin_net_map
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
        if fixture.drawing.is_set() {
            return Err(vec![Diagnostic::new(
                File::Bench,
                At::of(&fixture.place),
                format!("fixture `{target}` uses legacy ASCII `drawing` and cannot be shifted"),
            )]);
        }
        shift_fixture(fixture, axis, from, by, &mut errors);
        shifted_any = true;
    } else {
        for fixture in &mut bench.fixtures {
            if fixture.drawing.is_unset() {
                shift_fixture(fixture, axis, from, by, &mut errors);
                shifted_any = true;
            }
        }
    }

    if !shifted_any {
        return Err(vec![Diagnostic::new(
            File::Bench,
            None,
            "bench has no geometry fixtures to shift",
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
                    wire_step::Kind::Pin(_)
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

fn footprint_of_symbol(sym: &symbol_proto::Symbol) -> sg::GridBox {
    let b = sym
        .r#box
        .as_option()
        .map(sg::GridBox::from_proto)
        .unwrap_or_else(|| sg::GridBox::new(-2, -2, 2, 2));
    let tr = sym
        .text_room
        .as_option()
        .map(sg::GridBox::from_proto)
        .unwrap_or(b);
    sg::GridBox::new(
        b.min_x.min(tr.min_x),
        b.min_y.min(tr.min_y),
        b.max_x.max(tr.max_x),
        b.max_y.max(tr.max_y),
    )
}

/// Picks the first unused valid geometry net identifier to replace legacy
/// SPICE `"0"` ground (`"gnd"`, `"vss"`, `"gnd_0"`, `"gnd_1"`, ...).
pub(crate) fn pick_ground_replacement(used_lower: &BTreeSet<String>) -> String {
    for candidate in ["gnd", "vss"] {
        if !used_lower.contains(candidate) {
            return candidate.to_string();
        }
    }
    for i in 0_u32.. {
        let candidate = format!("gnd_{i}");
        if !used_lower.contains(&candidate) {
            return candidate;
        }
    }
    unreachable!()
}

/// Converts every legacy ASCII `drawing` fixture in `text` into a valid
/// geometry fixture starting point: places every element at non-overlapping
/// non-negative grid coordinates derived from its ASCII position, connects
/// every pin via `label(net, at = "Elem.pin")`, normalizes legacy `ground = "0"`
/// to the first unused valid identifier, preserves formulas, parameters,
/// elements, measurements and docs, formats canonically, and validates the
/// resulting geometry connectivity before returning.
pub fn convert_bench(
    text: &str,
    dut_ports: Option<&[String]>,
    package: Option<&Package>,
    symbol: Option<&symbol_proto::Symbol>,
) -> Result<String, Vec<Diagnostic>> {
    let mut bench = read_bench(text)?;
    if !bench.fixtures.iter().any(|f| f.drawing.is_set()) {
        return Err(vec![Diagnostic::new(
            File::Bench,
            None,
            "bench has no ASCII `drawing` fixtures to convert (already in geometry form)",
        )]);
    }

    let pkg_top = match package {
        Some(pkg) => {
            if pkg.top.is_empty() {
                return Err(vec![Diagnostic::new(
                    File::Bench,
                    None,
                    "circuit package passed to bench_convert has an empty `top` module name",
                )]);
            }
            let Some(top) = pkg.modules.iter().find(|m| m.name == pkg.top) else {
                return Err(vec![Diagnostic::new(
                    File::Bench,
                    None,
                    format!(
                        "circuit package passed to bench_convert has no top module `{}`",
                        pkg.top
                    ),
                )]);
            };
            Some(top)
        }
        None => None,
    };
    let explicit_ports: Option<Vec<String>> = match (pkg_top, dut_ports) {
        (Some(top), _) => Some(top.ports.iter().map(|p| p.name.clone()).collect()),
        (None, Some(ports)) => Some(ports.to_vec()),
        (None, None) => None,
    };

    let drv_foot = footprint_of_symbol(&driver_symbol());
    let mut orig_places: BTreeMap<String, Place> = BTreeMap::new();
    let mut fixture_dut_ports: BTreeMap<String, Vec<String>> = BTreeMap::new();

    for fixture in &mut bench.fixtures {
        if fixture.drawing.is_unset() {
            orig_places.insert(fixture.name.clone(), (*fixture.place).clone());
            if let Some(ports) = &explicit_ports {
                fixture_dut_ports.insert(fixture.name.clone(), ports.clone());
            }
            continue;
        }
        orig_places.insert(fixture.name.clone(), (*fixture.drawing.place).clone());
        let drawing_text = file_drawing::lines(&fixture.drawing.text);
        let inspected: Option<BTreeMap<String, schematic_parser::ElementPins>> = if explicit_ports
            .is_none()
            && fixture
                .elements
                .iter()
                .any(|e| matches!(element_kind(e), Some(ElementKind::Dut)))
        {
            let elems = schematic_parser::inspect_elements(&drawing_text).map_err(|err| {
                vec![Diagnostic::new(
                    File::Bench,
                    At::of(&fixture.drawing.place),
                    format!(
                        "fixture {}'s ASCII drawing failed to parse: {}",
                        fixture.name, err.message
                    ),
                )]
            })?;
            Some(elems.into_iter().map(|e| (e.name.clone(), e)).collect())
        } else {
            None
        };
        let mut pin_names = PinNames::new();
        let mut resolved_dut_ports: Option<Vec<String>> = explicit_ports.clone();
        let mut dut_elem_names: BTreeSet<String> = BTreeSet::new();
        for elem in &fixture.elements {
            let Some(kind) = element_kind(elem) else {
                continue;
            };
            match kind {
                ElementKind::Dut => {
                    dut_elem_names.insert(elem.name.clone());
                    if let Some(ports) = &explicit_ports {
                        pin_names.insert(elem.name.clone(), ports.clone());
                    } else if let Some(inspected_map) = &inspected {
                        let Some(info) = inspected_map.get(&elem.name) else {
                            return Err(vec![Diagnostic::new(
                                File::Bench,
                                At::of(&elem.place),
                                format!(
                                    "element {} of fixture {} is not drawn in its ASCII drawing",
                                    elem.name, fixture.name
                                ),
                            )]);
                        };
                        if info.has_unlabeled {
                            return Err(vec![Diagnostic::new(
                                File::Bench,
                                At::of(&fixture.drawing.place),
                                format!(
                                    "element {} of fixture {} has unlabeled connection(s) whose pin assignment depends on port order: pass --circuit=<package.binpb> or --ports=<p1,p2,...>",
                                    elem.name, fixture.name
                                ),
                            )]);
                        }
                        if info.labeled_pins.is_empty() {
                            return Err(vec![Diagnostic::new(
                                File::Bench,
                                At::of(&fixture.drawing.place),
                                format!(
                                    "element {} of fixture {} has no labeled pin connections: pass --circuit=<package.binpb> or --ports=<p1,p2,...>",
                                    elem.name, fixture.name
                                ),
                            )]);
                        }
                        resolved_dut_ports = Some(info.labeled_pins.clone());
                        pin_names.insert(elem.name.clone(), info.labeled_pins.clone());
                    }
                }
                other => {
                    pin_names.insert(
                        elem.name.clone(),
                        other.pins().iter().map(|p| (*p).to_string()).collect(),
                    );
                }
            }
        }
        let conn = schematic_parser::parse(&drawing_text, &pin_names).map_err(|err| {
            vec![Diagnostic::new(
                File::Bench,
                At::of(&fixture.drawing.place),
                format!(
                    "fixture {}'s ASCII drawing failed to parse: {} (pass --circuit=<package.binpb> or --ports=<p1,p2,...> if DUT uses named or positional pins)",
                    fixture.name, err.message
                ),
            )]
        })?;

        let mut ascii_pos: BTreeMap<String, (usize, usize)> = BTreeMap::new();
        let mut elem_pins: BTreeMap<String, Vec<(String, String)>> = BTreeMap::new();
        let mut pin_nets_set: BTreeSet<String> = BTreeSet::new();
        let mut pin_counts: BTreeMap<String, usize> = BTreeMap::new();
        let mut dut_drawn_pins: Option<Vec<String>> = None;
        for drawn in &conn.elements {
            ascii_pos.insert(drawn.name.clone(), (drawn.line, drawn.column));
            if dut_elem_names.contains(&drawn.name) && dut_drawn_pins.is_none() {
                dut_drawn_pins = Some(drawn.pins.iter().map(|p| p.name.clone()).collect());
            }
            let connected: Vec<(String, String)> = drawn
                .pins
                .iter()
                .filter_map(|p| {
                    let net = p.net.clone()?;
                    pin_nets_set.insert(net.clone());
                    *pin_counts.entry(net.clone()).or_insert(0) += 1;
                    Some((p.name.clone(), net))
                })
                .collect();
            elem_pins.insert(drawn.name.clone(), connected);
        }

        // Refuse elements declared in `elements = {...}` that are missing from
        // the ASCII drawing, and refuse elements drawn in ASCII that are not
        // declared in `elements = {...}` (rather than dropping them).
        let mut missing_elements = Vec::new();
        let declared_names: BTreeSet<&str> =
            fixture.elements.iter().map(|e| e.name.as_str()).collect();
        for elem in &fixture.elements {
            if !ascii_pos.contains_key(&elem.name) {
                missing_elements.push(Diagnostic::new(
                    File::Bench,
                    At::of(&elem.place),
                    format!(
                        "element {} of fixture {} is not drawn in its ASCII drawing",
                        elem.name, fixture.name
                    ),
                ));
            }
        }
        for drawn in &conn.elements {
            if !declared_names.contains(drawn.name.as_str()) {
                missing_elements.push(Diagnostic::new(
                    File::Bench,
                    At::of(&fixture.drawing.place),
                    format!(
                        "element `{}` is drawn in fixture {}'s ASCII drawing but is not declared in `elements`: declare it or remove it from the drawing before converting",
                        drawn.name, fixture.name
                    ),
                ));
            }
        }
        if !missing_elements.is_empty() {
            return Err(missing_elements);
        }

        // Refuse dangling unlabelled single-pin nets (e.g., `DUT([a] y [vdd] [vss])`
        // where `y` has no wire and no bracket label, matching `check.rs`).
        let labeled_set: BTreeSet<&str> = conn.labeled_nets.iter().map(String::as_str).collect();
        let mut dangling_errors = Vec::new();
        for drawn in &conn.elements {
            for p in &drawn.pins {
                if let Some(net) = &p.net
                    && !labeled_set.contains(net.as_str())
                    && pin_counts.get(net.as_str()).copied().unwrap_or(0) == 1
                {
                    dangling_errors.push(Diagnostic::new(
                        File::Bench,
                        At::of(&fixture.drawing.place),
                        format!(
                            "pin `{}` of `{}` in fixture {} is connected to nothing else: draw its wire or label it before converting",
                            p.name, drawn.name, fixture.name
                        ),
                    ));
                }
            }
        }
        if !dangling_errors.is_empty() {
            return Err(dangling_errors);
        }

        // Refuse standalone labeled nets connected to zero element pins rather
        // than silently dropping them.
        let orphan_nets: Vec<&str> = conn
            .labeled_nets
            .iter()
            .filter(|net| !pin_nets_set.contains(net.as_str()))
            .map(String::as_str)
            .collect();
        if !orphan_nets.is_empty() {
            return Err(vec![Diagnostic::new(
                File::Bench,
                At::of(&fixture.drawing.place),
                format!(
                    "fixture {}'s ASCII drawing has standalone labeled net(s) connected to no element pin ({}): connect them to a pin or remove them before converting",
                    fixture.name,
                    orphan_nets.join(", ")
                ),
            )]);
        }

        // Normalize legacy SPICE `ground = "0"` (not a valid geometry net
        // identifier) to the first unused valid identifier. Only `fixture.ground`
        // and converted pin labels on `"0"` are updated; measurement arguments
        // are left untouched because net roles cannot bind fixture ground while
        // scalar string arguments may legitimately equal `"0"`.
        let ground_rename: Option<String> = if fixture.ground.name == "0" {
            let used_lower: BTreeSet<String> = pin_nets_set
                .iter()
                .filter(|n| n.as_str() != "0")
                .map(|n| n.to_ascii_lowercase())
                .collect();
            let replacement = pick_ground_replacement(&used_lower);
            fixture.ground.get_or_insert_default().name = replacement.clone();
            Some(replacement)
        } else {
            None
        };

        let effective_dut_ports = explicit_ports
            .clone()
            .or(dut_drawn_pins)
            .or_else(|| resolved_dut_ports.clone())
            .unwrap_or_default();
        fixture_dut_ports.insert(fixture.name.clone(), effective_dut_ports);

        let dut_foot = if let Some(sym) = symbol {
            footprint_of_symbol(sym)
        } else if let Some(top) = pkg_top {
            sg::default_box(&circuit_port_specs(&top.ports))
                .map(|s| footprint_of_symbol(&s))
                .unwrap_or_else(|_| sg::GridBox::new(-4, -4, 4, 4))
        } else if let Some(ports) = &resolved_dut_ports {
            let specs: Vec<sg::PortSpec> = ports
                .iter()
                .map(|p| {
                    sg::PortSpec::new(p.clone(), sg::PortDirection::Inout, sg::PortRole::Signal)
                })
                .collect();
            sg::default_box(&specs)
                .map(|s| footprint_of_symbol(&s))
                .unwrap_or_else(|_| sg::GridBox::new(-4, -4, 4, 4))
        } else {
            sg::GridBox::new(-4, -4, 4, 4)
        };

        let footprints: Vec<sg::GridBox> = fixture
            .elements
            .iter()
            .map(|elem| match element_kind(elem) {
                Some(ElementKind::Dut) => dut_foot,
                Some(ElementKind::Driver) => drv_foot,
                Some(ElementKind::VoltageSource) => {
                    footprint_of_symbol(&sg::device_symbol(sg::DeviceKind::Vsource))
                }
                Some(ElementKind::CurrentSource) => {
                    footprint_of_symbol(&sg::device_symbol(sg::DeviceKind::Isource))
                }
                Some(ElementKind::Resistor) => {
                    footprint_of_symbol(&sg::device_symbol(sg::DeviceKind::IdealResistor))
                }
                Some(ElementKind::Capacitor) => {
                    footprint_of_symbol(&sg::device_symbol(sg::DeviceKind::Capacitor))
                }
                Some(ElementKind::Inductor) => {
                    footprint_of_symbol(&sg::device_symbol(sg::DeviceKind::Inductor))
                }
                None => sg::GridBox::new(-2, -2, 2, 2),
            })
            .collect();

        let placements = place_non_overlapping(&fixture.elements, &footprints, &ascii_pos)?;

        fixture.drawing = MessageField::none();
        fixture.wires.clear();
        let mut labels = Vec::new();
        for (idx, elem) in fixture.elements.iter_mut().enumerate() {
            let (x, y) = placements[idx];
            elem.at = MessageField::some(GridPoint {
                x,
                y,
                place: MessageField::none(),
                ..Default::default()
            });
            elem.flip = false;
            elem.turn = 0;
            if let Some(pins) = elem_pins.get(&elem.name) {
                for (pin, net) in pins {
                    let out_net = match &ground_rename {
                        Some(replacement) if net == "0" => replacement.clone(),
                        _ => net.clone(),
                    };
                    labels.push(Label {
                        net: out_net,
                        place: MessageField::none(),
                        at: Some(label::At::Pin(Box::new(PinRef {
                            part: elem.name.clone(),
                            pin: pin.clone(),
                            place: MessageField::none(),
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
        fixture.labels = labels;
    }

    let printed = print_bench(&bench);
    let formatted = crate::format(&printed, File::Bench)?;

    // Validate the converted output by reading it back and resolving geometry
    // connectivity for every geometry fixture before returning.
    let verified = read_bench(&formatted).map_err(|errs| {
        errs.into_iter()
            .map(|e| Diagnostic::new(File::Bench, None, e.message))
            .collect::<Vec<_>>()
    })?;
    let mut validation_errors = Vec::new();
    for fixture in &verified.fixtures {
        if fixture.drawing.is_set() {
            continue;
        }
        let ports = fixture_dut_ports
            .get(&fixture.name)
            .cloned()
            .unwrap_or_else(|| infer_dut_ports(fixture));
        if let Err(errs) = resolve_geometry_fixture(fixture, &ports, true) {
            let orig_at = orig_places.get(&fixture.name).and_then(At::of);
            for err in errs {
                validation_errors.push(Diagnostic::new(
                    File::Bench,
                    orig_at,
                    format!("converted fixture {}: {}", fixture.name, err.message),
                ));
            }
        }
    }
    if !validation_errors.is_empty() {
        return Err(validation_errors);
    }

    Ok(formatted)
}

fn place_non_overlapping(
    elements: &[Element],
    footprints: &[sg::GridBox],
    ascii_pos: &BTreeMap<String, (usize, usize)>,
) -> Result<Vec<(i32, i32)>, Vec<Diagnostic>> {
    let mut order: Vec<usize> = (0..elements.len()).collect();
    order.sort_by_key(|&i| {
        let (line, col) = ascii_pos
            .get(&elements[i].name)
            .copied()
            .unwrap_or((usize::MAX, i));
        (line, col, i)
    });
    let min_line = ascii_pos.values().map(|(l, _)| *l).min().unwrap_or(1);
    let min_col = ascii_pos.values().map(|(_, c)| *c).min().unwrap_or(1);

    const PAD: i32 = 2;
    let checked_world = |cx: i32, cy: i32, foot: sg::GridBox| -> Option<sg::GridBox> {
        let min_wx = cx.checked_add(foot.min_x)?;
        let min_wy = cy.checked_add(foot.min_y)?;
        let max_wx = cx.checked_add(foot.max_x)?;
        let max_wy = cy.checked_add(foot.max_y)?;
        if min_wx < 2 || min_wy < 2 {
            return None;
        }
        Some(sg::GridBox::new(
            min_wx.checked_sub(PAD)?,
            min_wy.checked_sub(PAD)?,
            max_wx.checked_add(PAD)?,
            max_wy.checked_add(PAD)?,
        ))
    };
    let fits =
        |cx: i32, cy: i32, foot: sg::GridBox, occupied: &[sg::GridBox]| -> Option<sg::GridBox> {
            let world = checked_world(cx, cy, foot)?;
            (!occupied.iter().any(|o| o.touches_or_overlaps(world))).then_some(world)
        };
    let snap_even = |v: i64| -> i64 { if v & 1 != 0 { v + 1 } else { v } };

    let mut occupied: Vec<sg::GridBox> = Vec::with_capacity(order.len());
    let mut placements: Vec<(i32, i32)> = vec![(0, 0); elements.len()];
    for idx in order {
        let foot = footprints[idx];
        let elem = &elements[idx];
        let min_x_64 = (-i64::from(foot.min_x)).max(0) + 4;
        let min_y_64 = (-i64::from(foot.min_y)).max(0) + 4;
        let (target_x_64, target_y_64) = match ascii_pos.get(&elem.name) {
            Some(&(line, col)) => {
                let dx = col.saturating_sub(min_col) as i64;
                let dy = line.saturating_sub(min_line) as i64;
                let x = min_x_64.saturating_add(dx.saturating_mul(2));
                let y = min_y_64.saturating_add(dy.saturating_mul(3));
                (snap_even(x), snap_even(y))
            }
            None => (
                snap_even(min_x_64),
                snap_even(min_y_64.saturating_add((idx as i64).saturating_mul(12))),
            ),
        };

        let mut placed: Option<((i32, i32), sg::GridBox)> = None;
        if let (Ok(tx), Ok(ty)) = (i32::try_from(target_x_64), i32::try_from(target_y_64)) {
            if let Some(world) = fits(tx, ty, foot, &occupied) {
                placed = Some(((tx, ty), world));
            } else {
                'search: for ring in 1..=200_i32 {
                    let step = ring * 2;
                    for dy in (0..=step).step_by(2) {
                        for dx in (0..=step).step_by(2) {
                            if dx != step && dy != step {
                                continue;
                            }
                            let (Some(cx), Some(cy)) = (tx.checked_add(dx), ty.checked_add(dy))
                            else {
                                continue;
                            };
                            if let Some(world) = fits(cx, cy, foot, &occupied) {
                                placed = Some(((cx, cy), world));
                                break 'search;
                            }
                        }
                    }
                }
            }
        }
        if placed.is_none() {
            let max_right = occupied
                .iter()
                .map(|o| i64::from(o.max_x))
                .max()
                .unwrap_or(0);
            let shelf_x =
                snap_even((max_right + 1 + i64::from(PAD) - i64::from(foot.min_x)).max(min_x_64));
            for cy_64 in [target_y_64, snap_even(min_y_64)] {
                if let (Ok(cx), Ok(cy)) = (i32::try_from(shelf_x), i32::try_from(cy_64))
                    && let Some(world) = fits(cx, cy, foot, &occupied)
                {
                    placed = Some(((cx, cy), world));
                    break;
                }
            }
        }
        if placed.is_none() {
            let max_bottom = occupied
                .iter()
                .map(|o| i64::from(o.max_y))
                .max()
                .unwrap_or(0);
            let shelf_y =
                snap_even((max_bottom + 1 + i64::from(PAD) - i64::from(foot.min_y)).max(min_y_64));
            for cx_64 in [target_x_64, snap_even(min_x_64)] {
                if let (Ok(cx), Ok(cy)) = (i32::try_from(cx_64), i32::try_from(shelf_y))
                    && let Some(world) = fits(cx, cy, foot, &occupied)
                {
                    placed = Some(((cx, cy), world));
                    break;
                }
            }
        }
        let Some((chosen, world)) = placed else {
            return Err(vec![Diagnostic::new(
                File::Bench,
                At::of(&elem.place),
                format!(
                    "could not place `{}` without overlapping or overflowing 32-bit grid coordinates",
                    elem.name
                ),
            )]);
        };
        occupied.push(world);
        placements[idx] = chosen;
    }
    Ok(placements)
}
