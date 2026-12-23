// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Geometry schematics: bridging `.schi` [`Document`]s to `schematic_geometry`
//! for symbol construction, connectivity-only resolution, full scene
//! resolution, coordinate shifting (`schi_shift`), and placement inspection
//! (`schi_places`) (proposals/done/schematic_geometry.md, Step 3).

use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;
use std::sync::Arc;

use buffa::Message;
use circuit_rust_proto::ledare::{Port as CircuitPort, port as circuit_port};
use declarations_rust_proto::ledare::procedural::device;
use formulas::{Diagnostic, Span};
use schematic_geometry as sg;
use schematic_geometry::scene_proto::{self, StyleNote, StyleNoteKind};
use schematic_geometry::symbol_proto;
use schematic_words::Sizes;

use crate::declare::Inputs;
use crate::document::*;
use crate::module::{self, Connections, line_and_column};
use crate::print::sizing_formula;
use crate::read::{read, read_shape};
use crate::variant::{self, Present};

/// Axis along which [`shift`] moves coordinates.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Axis {
    /// Horizontal (`x`) coordinates.
    X,
    /// Vertical (`y`) coordinates.
    Y,
}

pub(crate) fn port_direction(direction: circuit_port::Direction) -> sg::PortDirection {
    match direction {
        circuit_port::Direction::INPUT => sg::PortDirection::Input,
        circuit_port::Direction::OUTPUT => sg::PortDirection::Output,
        circuit_port::Direction::INOUT | circuit_port::Direction::DIRECTION_UNSPECIFIED => {
            sg::PortDirection::Inout
        }
    }
}

pub(crate) fn port_role(role: circuit_port::Role) -> sg::PortRole {
    match role {
        circuit_port::Role::SUPPLY => sg::PortRole::Supply,
        circuit_port::Role::GROUND => sg::PortRole::Ground,
        circuit_port::Role::BIAS => sg::PortRole::Bias,
        circuit_port::Role::CLOCK => sg::PortRole::Clock,
        circuit_port::Role::SIGNAL | circuit_port::Role::ROLE_UNSPECIFIED => sg::PortRole::Signal,
    }
}

pub(crate) fn port_specs(ports: &[PortEntry]) -> Vec<sg::PortSpec> {
    flat_ports(ports)
        .map(|port| {
            sg::PortSpec::new(
                port.name.value.clone(),
                port_direction(port.word.direction),
                port_role(port.word.role),
            )
        })
        .collect()
}

pub(crate) fn circuit_port_specs(ports: &[CircuitPort]) -> Vec<sg::PortSpec> {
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

fn label_side_to_direction(side: LabelSide) -> sg::Direction {
    match side {
        LabelSide::Top => sg::Direction::Up,
        LabelSide::Bottom => sg::Direction::Down,
        LabelSide::Left => sg::Direction::Left,
        LabelSide::Right => sg::Direction::Right,
    }
}

fn device_kind(word: &DeviceWord) -> sg::DeviceKind {
    match word.kind {
        device::Kind::NMOS => sg::DeviceKind::Nmos,
        device::Kind::PMOS => sg::DeviceKind::Pmos,
        device::Kind::RESISTOR => sg::DeviceKind::Resistor,
        device::Kind::CAPACITOR => sg::DeviceKind::Capacitor,
        device::Kind::DIODE => sg::DeviceKind::Diode,
        device::Kind::KIND_UNSPECIFIED => {
            unreachable!("every DeviceWord has a concrete device kind")
        }
    }
}

fn source_span(text: &str, range: Span) -> sg::SourceSpan {
    let (line, column) = line_and_column(text, range.start as usize);
    let (end_line, end_column) = line_and_column(text, range.end as usize);
    sg::SourceSpan::new(line, column, end_line, end_column)
}

/// Builds and validates a block's [`symbol_proto::Symbol`] from its optional
/// `symbol = ...` declaration and declared `ports`, defaulting to
/// [`sg::default_box`] when omitted.
pub(crate) fn build_symbol(
    symbol: Option<&BlockSymbol>,
    ports: &[PortEntry],
    default_range: Span,
) -> Result<symbol_proto::Symbol, Vec<Diagnostic>> {
    let specs = port_specs(ports);
    match symbol {
        None => sg::default_box(&specs).map_err(|errs| {
            errs.into_iter()
                .map(|e| Diagnostic::new(default_range, e.message))
                .collect()
        }),
        Some(BlockSymbol::Outline(outline)) => {
            let kind = match outline.kind {
                OutlineKind::Box => sg::OutlineKind::Box,
                OutlineKind::Triangle => sg::OutlineKind::Triangle,
                OutlineKind::Trapezoid => sg::OutlineKind::Trapezoid,
            };
            let slots = |items: &[OutlineSlot]| -> Vec<Option<String>> {
                items.iter().map(|s| s.port.clone()).collect()
            };
            let names: BTreeMap<String, String> = outline
                .names
                .iter()
                .map(|(k, v)| (k.value.clone(), v.value.clone()))
                .collect();
            let spec = sg::OutlineSpec {
                kind,
                left: slots(&outline.left),
                right: slots(&outline.right),
                top: slots(&outline.top),
                bottom: slots(&outline.bottom),
                size: outline.size.as_ref().map(|s| s.value),
                names,
                label: outline.label.as_ref().map(|l| l.value.clone()),
                art: outline.art.as_ref().map(|a| a.value.clone()),
            };
            sg::build_outline(&spec, &specs).map_err(|errs| {
                errs.into_iter()
                    .map(|e| {
                        let at = if e.message.contains("outline size")
                            && let Some(size) = &outline.size
                        {
                            size.range
                        } else if e.message.contains("outline `label`")
                            && let Some(label) = &outline.label
                        {
                            label.range
                        } else if (e.message.contains("SVG")
                            || e.message.contains("artwork")
                            || e.message.contains("element")
                            || e.message.contains("attribute")
                            || e.message.contains("class"))
                            && let Some(art) = &outline.art
                        {
                            art.range
                        } else {
                            outline.range
                        };
                        Diagnostic::new(at, e.message)
                    })
                    .collect()
            })
        }
        Some(BlockSymbol::Drawn(drawn)) => {
            let pins: Vec<sg::SymbolPinSpec> = drawn
                .pins
                .iter()
                .map(|p| {
                    sg::SymbolPinSpec::new(
                        p.name.value.clone(),
                        sg::GridPoint::new(p.at.x, p.at.y),
                        p.direction.value.clone(),
                    )
                })
                .collect();
            let port_names: Vec<&str> = flat_ports(ports).map(|p| p.name.value.as_str()).collect();
            sg::drawn(
                sg::GridPoint::new(drawn.box_min.x, drawn.box_min.y),
                sg::GridPoint::new(drawn.box_max.x, drawn.box_max.y),
                &pins,
                &drawn.art.value,
                Some(&port_names),
            )
            .map_err(|errs| {
                errs.into_iter()
                    .map(|e| {
                        let at = if e.message.contains("symbol box") {
                            drawn.box_range
                        } else if e.message.contains("SVG")
                            || e.message.contains("artwork")
                            || e.message.contains("element")
                            || e.message.contains("attribute")
                            || e.message.contains("class")
                        {
                            drawn.art.range
                        } else {
                            drawn.range
                        };
                        Diagnostic::new(at, e.message)
                    })
                    .collect()
            })
        }
    }
}

/// Formats a non-negative or signed length in nanometres as bare micrometres
/// without any unit suffix (e.g. `2000` -> `"2"`, `560` -> `"0.56"`,
/// `150` -> `"0.15"`, `50` -> `"0.05"`, `0` -> `"0"`).
pub(crate) fn format_um_bare(nm: i64) -> String {
    let abs = nm.unsigned_abs();
    let sign = if nm < 0 { "-" } else { "" };
    let whole = abs / 1000;
    let frac = abs % 1000;
    if frac == 0 {
        format!("{sign}{whole}")
    } else {
        let mut frac_str = format!("{frac:03}");
        while frac_str.ends_with('0') {
            frac_str.pop();
        }
        format!("{sign}{whole}.{frac_str}")
    }
}

/// Formats a non-negative or signed length in nanometres as human-readable
/// display text (e.g. `2000` -> `"2µ"`, `180` -> `"0.18µ"`, `50` -> `"50n"`).
pub(crate) fn format_nm(nm: i64) -> String {
    let abs = nm.unsigned_abs();
    if abs >= 100 {
        let sign = if nm < 0 { "-" } else { "" };
        let whole = abs / 1000;
        let frac = abs % 1000;
        if frac == 0 {
            format!("{sign}{whole}µ")
        } else {
            let mut frac_str = format!("{frac:03}");
            while frac_str.ends_with('0') {
                frac_str.pop();
            }
            format!("{sign}{whole}.{frac_str}µ")
        }
    } else {
        format!("{nm}n")
    }
}

/// Formats a device's evaluated sizes for `ScenePart.size_text`.
///
/// MOSFETs use bare micrometres (`"2/0.5"`, `"2/0.5 ×4"`) paired with the
/// scene's `"W/L in µm"` legend entry; passives and diodes retain explicit
/// `µ`/`n` unit suffixes.
fn format_size_text(device: &Device, sizes: Sizes) -> String {
    match device.word.kind {
        device::Kind::NMOS | device::Kind::PMOS => {
            let w = sizes.width_nm.unwrap_or(0);
            let l = sizes.length_nm.unwrap_or(0);
            let f = sizes.fingers.unwrap_or(1);
            let m = sizes.multiplier.unwrap_or(1);
            if f <= 1 && m <= 1 {
                format!("{}/{}", format_um_bare(w), format_um_bare(l))
            } else if f > 0 && w % f == 0 {
                let total = f.saturating_mul(m);
                format!("{}/{} ×{total}", format_um_bare(w / f), format_um_bare(l))
            } else {
                let mut text = format!("{}/{} f={f}", format_um_bare(w), format_um_bare(l));
                if m > 1 {
                    let _ = write!(text, " ×{m}");
                }
                text
            }
        }
        device::Kind::RESISTOR => {
            let l = sizes.length_nm.unwrap_or(0);
            let m = sizes.multiplier.unwrap_or(1);
            let mut text = match sizes.width_nm {
                Some(w) => format!("{}×{}", format_nm(w), format_nm(l)),
                None => format!("L={}", format_nm(l)),
            };
            if m > 1 {
                let _ = write!(text, " ×{m}");
            }
            text
        }
        device::Kind::CAPACITOR | device::Kind::DIODE => {
            let w = sizes.width_nm.unwrap_or(0);
            let l = sizes.length_nm.unwrap_or(0);
            let m = sizes.multiplier.unwrap_or(1);
            let mut text = format!("{}×{}", format_nm(w), format_nm(l));
            if m > 1 {
                let _ = write!(text, " ×{m}");
            }
            text
        }
        device::Kind::KIND_UNSPECIFIED => String::new(),
    }
}

/// Checks that every present `instance(child("field"))` names a child in
/// `children`.
fn check_missing_children(
    present: &Present,
    children: &BTreeMap<String, Arc<Vec<CircuitPort>>>,
) -> Vec<Diagnostic> {
    let mut failures = Vec::new();
    for part in &present.parts {
        if let PartKind::Instance(instance) = &part.kind
            && !children.contains_key(&instance.child.value)
        {
            let fields: Vec<&str> = children.keys().map(String::as_str).collect();
            let named = if fields.is_empty() {
                "it names no `children`".to_string()
            } else {
                format!("its `children` are {}", module::listed(&fields))
            };
            failures.push(Diagnostic::new(
                instance.child.range,
                format!(
                    "the block's BUILD names no child `{}`: {named}",
                    instance.child.value
                ),
            ));
        }
    }
    failures
}

fn port_inputs(text: &str, ports: &[PortEntry]) -> Vec<sg::PortInput> {
    flat_ports(ports)
        .map(|port| sg::PortInput {
            name: port.name.value.clone(),
            direction: port_direction(port.word.direction),
            role: port_role(port.word.role),
            at: port.at.as_ref().map(|at| match at {
                PortAt::Point(pt) => sg::PortAt::Point(sg::GridPoint::new(pt.x, pt.y)),
                PortAt::Connection(connection) => {
                    sg::PortAt::Pin(sg::PinRef::new(&connection.part, &connection.name))
                }
            }),
            no_connect: port.no_connect,
            source: Some(source_span(text, port.range)),
        })
        .collect()
}

fn wire_inputs(text: &str, wires: &[&Wire]) -> Vec<sg::WireInput> {
    wires
        .iter()
        .map(|wire| sg::WireInput {
            net: wire.net.value.clone(),
            steps: wire
                .steps
                .iter()
                .map(|step| match step {
                    WireStep::Connection(connection) => {
                        sg::WireStep::Pin(sg::PinRef::new(&connection.part, &connection.name))
                    }
                    WireStep::Port(name) => sg::WireStep::Port(name.value.clone()),
                    WireStep::Point(pt) => sg::WireStep::Point(sg::GridPoint::new(pt.x, pt.y)),
                    WireStep::X(val, _) => sg::WireStep::Track(sg::Track::X(val.value)),
                    WireStep::Y(val, _) => sg::WireStep::Track(sg::Track::Y(val.value)),
                })
                .collect(),
            source: Some(source_span(text, wire.range)),
        })
        .collect()
}

fn label_inputs(text: &str, labels: &[&Label]) -> Vec<sg::LabelInput> {
    labels
        .iter()
        .map(|label| sg::LabelInput {
            net: label.net.value.clone(),
            at: match &label.at {
                LabelAt::Connection(connection) => {
                    sg::LabelAt::Pin(sg::PinRef::new(&connection.part, &connection.name))
                }
                LabelAt::Point(pt) => sg::LabelAt::Point(sg::GridPoint::new(pt.x, pt.y)),
            },
            side: label
                .side
                .as_ref()
                .map(|s| label_side_to_direction(s.value)),
            source: Some(source_span(text, label.range)),
        })
        .collect()
}

fn absent_parts_map<'a>(
    schematic: &'a Schematic,
    present: &Present<'a>,
) -> (BTreeMap<&'a str, &'a When>, BTreeMap<String, String>) {
    let present_names: BTreeSet<&str> = present
        .parts
        .iter()
        .map(|p| p.name.value.as_str())
        .collect();
    let mut absent_refs: BTreeMap<&'a str, &'a When> = BTreeMap::new();
    let mut absent_strings: BTreeMap<String, String> = BTreeMap::new();
    for part in &schematic.parts {
        if !present_names.contains(part.name.value.as_str())
            && let Some(when) = &part.when
        {
            absent_refs.insert(part.name.value.as_str(), when);
            absent_strings.insert(part.name.value.clone(), module::written_when(when));
        }
    }
    (absent_refs, absent_strings)
}

fn entry_span(
    entry: sg::EntryKind,
    schematic: &Schematic,
    present: &Present,
    pair_spans: &[Span],
) -> Span {
    match entry {
        sg::EntryKind::Port(i) => schematic
            .flat_ports()
            .nth(i)
            .map_or(schematic.ports_range, |p| p.range),
        sg::EntryKind::Part(i) => present.parts.get(i).map_or(schematic.range, |p| p.range),
        sg::EntryKind::Wire(i) => present.wires.get(i).map_or(schematic.range, |w| w.range),
        sg::EntryKind::Label(i) => present.labels.get(i).map_or(schematic.range, |l| l.range),
        sg::EntryKind::Pair(i) => pair_spans.get(i).copied().unwrap_or(schematic.range),
        sg::EntryKind::Module => schematic.range,
    }
}

fn map_geometry_errors(
    errors: Vec<sg::GeometryError>,
    schematic: &Schematic,
    present: &Present,
    pair_spans: &[Span],
) -> Vec<Diagnostic> {
    let mut diagnostics: Vec<Diagnostic> = errors
        .into_iter()
        .map(|err| {
            Diagnostic::new(
                entry_span(err.entry, schematic, present, pair_spans),
                err.message,
            )
        })
        .collect();
    diagnostics.sort_by_key(|d| (d.range.start, d.range.end));
    diagnostics
}

/// Reorders the connections' resolved nets into canonical declaration order
/// (`device.word.terminals` for devices, `children[field]` port order for
/// instances). This guarantees PMOS (`d, g, s, b` vs symbol `s, g, d, b`) and
/// custom `drawn` child symbols produce byte-identical `Declarations`.
fn reorder_connections(
    present: &Present,
    children: &BTreeMap<String, Arc<Vec<CircuitPort>>>,
    connection_nets: &[(String, Vec<(String, String)>)],
) -> Connections {
    present
        .parts
        .iter()
        .zip(connection_nets)
        .map(|(part, (_name, raw))| {
            let by_pin: BTreeMap<&str, &str> = raw
                .iter()
                .map(|(connection, net)| (connection.as_str(), net.as_str()))
                .collect();
            let order: Vec<&str> = match &part.kind {
                PartKind::Device(device) => device.word.terminals.to_vec(),
                PartKind::Instance(instance) => children[&instance.child.value]
                    .iter()
                    .map(|port| port.name.as_str())
                    .collect(),
            };
            order
                .into_iter()
                .map(|connection| {
                    let net = by_pin
                        .get(connection)
                        .copied()
                        .expect("resolved geometry connections cover every electrical connection of the part");
                    (connection.to_string(), net.to_string())
                })
                .collect()
        })
        .collect()
}

/// Resolves a geometry schematic's electrical connectivity alone (without child
/// symbols or picture checks), plus module intent checks.
pub(crate) fn resolve_geometry_connectivity(
    inputs: &Inputs,
    schematic: &Schematic,
    present: &Present,
) -> Result<Connections, Vec<Diagnostic>> {
    let missing = check_missing_children(present, inputs.children());
    if !missing.is_empty() {
        return Err(missing);
    }
    let (absent_refs, absent_strings) = absent_parts_map(schematic, present);
    let parts: Vec<sg::ConnectivityPart> = present
        .parts
        .iter()
        .map(|part| {
            let connections = match &part.kind {
                PartKind::Device(device) => device
                    .word
                    .terminals
                    .iter()
                    .map(|p| (*p).to_string())
                    .collect(),
                PartKind::Instance(instance) => inputs.children()[&instance.child.value]
                    .iter()
                    .map(|p| p.name.clone())
                    .collect(),
            };
            sg::ConnectivityPart {
                name: part.name.value.clone(),
                pins: connections,
                source: Some(source_span(inputs.text(), part.range)),
            }
        })
        .collect();
    let input = sg::ConnectivityInput {
        ports: port_inputs(inputs.text(), &schematic.ports),
        parts,
        wires: wire_inputs(inputs.text(), &present.wires),
        labels: label_inputs(inputs.text(), &present.labels),
        absent_parts: absent_strings,
        ground_net: None,
        check_nets_rule: true,
    };
    let conn = sg::resolve_connectivity(&input)
        .map_err(|errs| map_geometry_errors(errs, schematic, present, &[]))?;
    let connections = reorder_connections(present, inputs.children(), &conn.pin_nets);
    let mut intent_failures = module::check_intents(schematic, present, &connections, &absent_refs);
    if !intent_failures.is_empty() {
        intent_failures.sort_by_key(|d| (d.range.start, d.range.end));
        return Err(intent_failures);
    }
    Ok(connections)
}

fn instance_symbol(
    inputs: &Inputs,
    field: &str,
    range: Span,
) -> Result<symbol_proto::Symbol, Vec<Diagnostic>> {
    if let Some(sym) = inputs.child_symbols().get(field) {
        return Ok(sym.clone());
    }
    let ports = &inputs.children()[field];
    sg::default_box(&circuit_port_specs(ports)).map_err(|errs| {
        errs.into_iter()
            .map(|e| Diagnostic::new(range, e.message))
            .collect()
    })
}

/// Strips the 12-hex-digit content-hash suffix (`_<12 lowercase hex>`) that
/// Ledare appends to compiled module names in `ledare.Package`, yielding the
/// clean human-readable module name for display (`"stage_9542ea69c39f"` ->
/// `"stage"`).
fn display_module_name(name: &str) -> &str {
    if let Some((prefix, suffix)) = name.rsplit_once('_')
        && !prefix.is_empty()
        && suffix.len() == 12
        && suffix
            .bytes()
            .all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'))
    {
        prefix
    } else {
        name
    }
}

fn build_part_inputs(
    inputs: &Inputs,
    present: &Present,
    sizes: Option<&[Option<Sizes>]>,
) -> Result<Vec<sg::PartInput>, Vec<Diagnostic>> {
    let mut result = Vec::with_capacity(present.parts.len());
    let mut errors = Vec::new();

    // Pre-resolve every present instance's symbol so we can detect when two
    // different child fields share the same compiled module name (electrically
    // identical children) yet carry distinct symbols (e.g. different labels).
    // When all instances of a compiled module share one symbol, keep the
    // compact `module:<raw_module>` id; otherwise qualify by child field so
    // each distinct symbol keeps its own definition in the scene.
    let mut resolved_instance_symbols: Vec<Option<symbol_proto::Symbol>> =
        vec![None; present.parts.len()];
    let mut module_symbols: BTreeMap<&str, BTreeSet<Vec<u8>>> = BTreeMap::new();
    for (idx, part) in present.parts.iter().enumerate() {
        if let PartKind::Instance(instance) = &part.kind {
            match instance_symbol(inputs, &instance.child.value, instance.child.range) {
                Ok(sym) => {
                    let raw_module = inputs
                        .child_modules()
                        .get(&instance.child.value)
                        .map(String::as_str)
                        .unwrap_or("");
                    if !raw_module.is_empty() {
                        module_symbols
                            .entry(raw_module)
                            .or_default()
                            .insert(sym.encode_to_vec());
                    }
                    resolved_instance_symbols[idx] = Some(sym);
                }
                Err(errs) => errors.extend(errs),
            }
        }
    }

    for (idx, part) in present.parts.iter().enumerate() {
        let placement = part.placement;
        let doc = part
            .doc
            .as_ref()
            .map(|d| d.value.clone())
            .unwrap_or_default();
        let source = Some(source_span(inputs.text(), part.range));
        match &part.kind {
            PartKind::Device(device) => {
                let size_text = sizes
                    .and_then(|s| s.get(idx).and_then(|v| *v))
                    .map(|s| format_size_text(device, s))
                    .unwrap_or_default();
                let size_formula = sizing_formula(&device.sizing);
                result.push(sg::PartInput {
                    name: part.name.value.clone(),
                    kind: sg::PartKind::Device(device_kind(device.word)),
                    symbol_id: None,
                    symbol: None,
                    expected_ports: None,
                    at: sg::GridPoint::new(placement.at.x, placement.at.y),
                    flip: placement.flip,
                    turn: placement.turn,
                    device_class: device.class.value.clone(),
                    size_text,
                    size_formula,
                    child_module: String::new(),
                    doc,
                    source,
                });
            }
            PartKind::Instance(instance) => {
                let Some(sym) = resolved_instance_symbols[idx].take() else {
                    continue;
                };
                let expected: Vec<String> = inputs.children()[&instance.child.value]
                    .iter()
                    .map(|p| p.name.clone())
                    .collect();
                let raw_module = inputs
                    .child_modules()
                    .get(&instance.child.value)
                    .map(String::as_str)
                    .unwrap_or("");
                let symbol_id = if raw_module.is_empty() {
                    None
                } else if module_symbols
                    .get(raw_module)
                    .is_some_and(|syms| syms.len() > 1)
                {
                    Some(format!("module:{raw_module}:{}", instance.child.value))
                } else {
                    Some(format!("module:{raw_module}"))
                };
                let child_module = display_module_name(raw_module).to_string();
                result.push(sg::PartInput {
                    name: part.name.value.clone(),
                    kind: sg::PartKind::Instance,
                    symbol_id,
                    symbol: Some(sym),
                    expected_ports: Some(expected),
                    at: sg::GridPoint::new(placement.at.x, placement.at.y),
                    flip: placement.flip,
                    turn: placement.turn,
                    device_class: String::new(),
                    size_text: String::new(),
                    size_formula: String::new(),
                    child_module,
                    doc,
                    source,
                });
            }
        }
    }
    if errors.is_empty() {
        Ok(result)
    } else {
        errors.sort_by_key(|d| (d.range.start, d.range.end));
        Err(errors)
    }
}

/// Resolves a geometry schematic into canonical connectivity and its full
/// [`scene_proto::Scene`] (including picture checks and style notes), plus
/// module intent checks.
pub(crate) fn resolve_geometry_scene(
    inputs: &Inputs,
    schematic: &Schematic,
    present: &Present,
    sizes: Option<&[Option<Sizes>]>,
) -> Result<(Connections, scene_proto::Scene), Vec<Diagnostic>> {
    let missing = check_missing_children(present, inputs.children());
    if !missing.is_empty() {
        return Err(missing);
    }
    let (absent_refs, absent_strings) = absent_parts_map(schematic, present);
    let parts = build_part_inputs(inputs, present, sizes)?;
    let mut pairs = Vec::new();
    let mut pair_spans = Vec::new();
    for intent in &present.intents {
        if let IntentKind::Pair { word, a, b } = &intent.kind {
            let kind = match word {
                PairWord::Mirrored => sg::PairKind::Mirrored,
                PairWord::Symmetric => sg::PairKind::Symmetric,
                // A differential pair may be intentionally asymmetric and has no
                // visual mirroring requirement in the drawing.
                PairWord::DifferentialPair => continue,
            };
            pairs.push(sg::PairInput {
                a: a.value.clone(),
                b: b.value.clone(),
                kind,
                source: Some(source_span(inputs.text(), intent.range)),
            });
            pair_spans.push(intent.range);
        }
    }
    let sizes_in_um = parts.iter().any(|p| {
        matches!(
            p.kind,
            sg::PartKind::Device(sg::DeviceKind::Nmos | sg::DeviceKind::Pmos)
        ) && !p.size_text.is_empty()
    });
    let scene_input = sg::SceneInput {
        module: inputs.module().to_string(),
        source_path: inputs.name().to_string(),
        doc: schematic
            .doc
            .as_ref()
            .map(|d| d.value.clone())
            .unwrap_or_default(),
        ports: port_inputs(inputs.text(), &schematic.ports),
        parts,
        wires: wire_inputs(inputs.text(), &present.wires),
        labels: label_inputs(inputs.text(), &present.labels),
        pairs,
        absent_parts: absent_strings,
        ground_net: None,
        check_nets_rule: true,
        sizes_in_um,
    };
    let resolved = sg::resolve(&scene_input)
        .map_err(|errs| map_geometry_errors(errs, schematic, present, &pair_spans))?;
    let connections = reorder_connections(present, inputs.children(), &resolved.pin_nets);
    let mut intent_failures = module::check_intents(schematic, present, &connections, &absent_refs);
    if !intent_failures.is_empty() {
        intent_failures.sort_by_key(|d| (d.range.start, d.range.end));
        return Err(intent_failures);
    }
    Ok((connections, resolved.scene))
}

/// Formats a non-fatal [`StyleNote`] for stderr reporting:
/// `note [KIND] path:line:col: message`.
pub fn format_style_note(source_path: &str, note: &StyleNote) -> String {
    let kind = match note.kind.as_known() {
        Some(StyleNoteKind::CURRENT_FLOW) => "CURRENT_FLOW",
        Some(StyleNoteKind::PAIR_ALIGNMENT) => "PAIR_ALIGNMENT",
        Some(StyleNoteKind::SIGNAL_LABEL) => "SIGNAL_LABEL",
        Some(StyleNoteKind::REDUNDANT_TRACK) => "REDUNDANT_TRACK",
        Some(StyleNoteKind::FOUR_WAY_JUNCTION) => "FOUR_WAY_JUNCTION",
        Some(StyleNoteKind::TEXT_OVER_WIRE) => "TEXT_OVER_WIRE",
        Some(StyleNoteKind::TEXT_OVERFLOW) => "TEXT_OVERFLOW",
        Some(StyleNoteKind::STYLE_NOTE_KIND_UNSPECIFIED) | None => "STYLE",
    };
    if let Some(src) = note.source.as_option()
        && src.line > 0
    {
        format!(
            "note [{kind}] {source_path}:{}:{}: {}",
            src.line, src.column, note.message
        )
    } else {
        format!("note [{kind}] {source_path}: {}", note.message)
    }
}

/// Shifts every page coordinate `>= from` on `axis` by `by` in a `.schi` file
/// and returns the canonically formatted result.
///
/// Refuses any shift that would produce a negative coordinate or overflow
/// 32-bit grid integers. Symbol-local coordinates inside `symbol = ...` are
/// left unchanged.
pub fn shift(text: &str, axis: Axis, from: i32, by: i32) -> Result<String, Vec<Diagnostic>> {
    let mut doc = read_shape(text)?;
    let mut errors = Vec::new();
    let shift_val = |val: i32, range: Span, errors: &mut Vec<Diagnostic>| -> i32 {
        if val < from {
            return val;
        }
        match val.checked_add(by) {
            Some(shifted) if shifted >= 0 => shifted,
            Some(shifted) => {
                errors.push(Diagnostic::new(
                    range,
                    format!("shifting {val} by {by} yields negative coordinate {shifted}"),
                ));
                val
            }
            None => {
                errors.push(Diagnostic::new(
                    range,
                    format!("shifting {val} by {by} overflows 32-bit grid coordinates"),
                ));
                val
            }
        }
    };
    let shift_point = |pt: &mut Point, errors: &mut Vec<Diagnostic>| match axis {
        Axis::X => pt.x = shift_val(pt.x, pt.range, errors),
        Axis::Y => pt.y = shift_val(pt.y, pt.range, errors),
    };

    for port in doc.schematic.flat_ports_mut() {
        if let Some(PortAt::Point(pt)) = &mut port.at {
            shift_point(pt, &mut errors);
        }
    }
    for part in &mut doc.schematic.parts {
        shift_point(&mut part.placement.at, &mut errors);
    }
    for wire in &mut doc.schematic.wires {
        for step in &mut wire.steps {
            match step {
                WireStep::Point(pt) => shift_point(pt, &mut errors),
                WireStep::X(val, _) if axis == Axis::X => {
                    val.value = shift_val(val.value, val.range, &mut errors);
                }
                WireStep::Y(val, _) if axis == Axis::Y => {
                    val.value = shift_val(val.value, val.range, &mut errors);
                }
                WireStep::Connection(_)
                | WireStep::Port(_)
                | WireStep::X(_, _)
                | WireStep::Y(_, _) => {}
            }
        }
    }
    for label in &mut doc.schematic.labels {
        if let LabelAt::Point(pt) = &mut label.at {
            shift_point(pt, &mut errors);
        }
    }

    if !errors.is_empty() {
        errors.sort_by_key(|d| (d.range.start, d.range.end));
        return Err(errors);
    }
    let printed = crate::print(&doc);
    crate::verified(&doc, printed)
}

/// Reports the block's own symbol, ports, every present part's world box,
/// text room and pin coordinates (with nets where known), and each wire's
/// resolved bends (or per-wire error). Works even when wires fail checks
/// (`schi_places`).
pub fn places(inputs: &Inputs) -> Result<String, Vec<Diagnostic>> {
    let document = read(inputs.text(), inputs.schema())?;
    let schematic = &document.schematic;
    let evaluated = variant::evaluate(&document, inputs.schema(), inputs.parameters());
    let Some(present) = evaluated.present else {
        return Err(evaluated
            .variant
            .err()
            .expect("a variant without present entries has diagnostics"));
    };
    let missing = check_missing_children(&present, inputs.children());
    if !missing.is_empty() {
        return Err(missing);
    }
    let own_symbol = build_symbol(
        schematic.symbol.as_ref(),
        &schematic.ports,
        schematic.ports_range,
    )?;
    let sizes_opt = evaluated.variant.as_ref().ok().map(|v| v.sizes.as_slice());
    let part_inputs = build_part_inputs(inputs, &present, sizes_opt)?;
    let port_ins = port_inputs(inputs.text(), &schematic.ports);
    let wire_ins = wire_inputs(inputs.text(), &present.wires);
    let label_ins = label_inputs(inputs.text(), &present.labels);
    let resolved_parts =
        sg::scene_part_places(&port_ins, &part_inputs, &wire_ins, &label_ins, None)
            .map_err(|errs| map_geometry_errors(errs, schematic, &present, &[]))?;
    let wire_places = sg::resolve_wire_places(&resolved_parts, &port_ins, &wire_ins);

    // Best-effort lookup of the connections' nets: prefer full connectivity when clean, else
    // collect nets from ports', labels' and wires' connections.
    let mut connection_net_map: BTreeMap<(String, String), String> = BTreeMap::new();
    for port in schematic.flat_ports() {
        if let Some(PortAt::Connection(connection)) = &port.at {
            connection_net_map.insert(
                (connection.part.clone(), connection.name.clone()),
                port.name.value.clone(),
            );
        }
    }
    for label in &present.labels {
        if let LabelAt::Connection(connection) = &label.at {
            connection_net_map.insert(
                (connection.part.clone(), connection.name.clone()),
                label.net.value.clone(),
            );
        }
    }
    for wire in &present.wires {
        let last = wire.steps.len().saturating_sub(1);
        for (i, step) in wire.steps.iter().enumerate() {
            if (i == 0 || i == last)
                && let WireStep::Connection(connection) = step
            {
                connection_net_map
                    .entry((connection.part.clone(), connection.name.clone()))
                    .or_insert_with(|| wire.net.value.clone());
            }
        }
    }

    let mut out = String::new();
    let _ = writeln!(out, "module {}", inputs.module());
    let sym_box = own_symbol
        .r#box
        .as_option()
        .map(sg::GridBox::from_proto)
        .unwrap_or_default();
    let sym_tr = own_symbol
        .text_room
        .as_option()
        .map(sg::GridBox::from_proto)
        .unwrap_or_default();
    let _ = writeln!(out, "symbol: box {sym_box} text_room {sym_tr}");
    for pin in &own_symbol.pins {
        let at = pin
            .at
            .as_option()
            .map(sg::GridPoint::from_proto)
            .unwrap_or_default();
        let dir = pin
            .direction
            .as_known()
            .and_then(sg::Direction::from_proto)
            .map_or("?", sg::Direction::as_str);
        let _ = writeln!(out, "  pin {} at {at} dir {dir}", pin.name);
    }

    let _ = writeln!(out, "ports:");
    for port in schematic.flat_ports() {
        let at_str = match &port.at {
            Some(PortAt::Point(pt)) => format!("at ({}, {})", pt.x, pt.y),
            Some(PortAt::Connection(connection)) => {
                format!("at {}.{}", connection.part, connection.name)
            }
            None => "(unplaced)".to_string(),
        };
        let nc = if port.no_connect { " [no_connect]" } else { "" };
        let _ = writeln!(out, "  {} {} {at_str}{nc}", port.word.word, port.name.value);
    }

    let _ = writeln!(out, "parts:");
    for (part_place, part_in) in resolved_parts.iter().zip(&part_inputs) {
        let detail = match part_place.kind {
            sg::PartKind::Device(dk) => {
                if part_in.size_text.is_empty() {
                    format!("{} {}", dk.as_str(), part_in.device_class)
                } else {
                    format!(
                        "{} {} {}",
                        dk.as_str(),
                        part_in.device_class,
                        part_in.size_text
                    )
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
                        .map(|p| p.to_string())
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
