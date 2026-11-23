//! Geometry schematics: bridging `.schi` [`Document`]s to `schematic_geometry`
//! for symbol construction, connectivity-only resolution, full scene
//! resolution, coordinate shifting (`schi_shift`), placement inspection
//! (`schi_places`), and ASCII-to-geometry conversion (`schi_convert`)
//! (proposals/schematic_geometry.md, Step 3).

use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;
use std::sync::Arc;

use buffa::Message;
use circuit_rust_proto::ledare::{Port as CircuitPort, port as circuit_port};
use declarations_rust_proto::ledare::procedural::device;
use file_drawing::Sheets;
use formulas::{Diagnostic, Span};
use schematic_geometry as sg;
use schematic_geometry::scene_proto::{self, StyleNote, StyleNoteKind};
use schematic_geometry::symbol_proto;
use schematic_parser::PinNames;
use schematic_words::Sizes;

use crate::declare::Inputs;
use crate::document::*;
use crate::module::{self, Pins, line_and_column};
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

pub(crate) fn port_specs(ports: &[Port]) -> Vec<sg::PortSpec> {
    ports
        .iter()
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
    ports: &[Port],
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
            let port_names: Vec<&str> = ports.iter().map(|p| p.name.value.as_str()).collect();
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

fn port_inputs(text: &str, ports: &[Port]) -> Vec<sg::PortInput> {
    ports
        .iter()
        .map(|port| sg::PortInput {
            name: port.name.value.clone(),
            direction: port_direction(port.word.direction),
            role: port_role(port.word.role),
            at: port.at.as_ref().map(|at| match at {
                PortAt::Point(pt) => sg::PortAt::Point(sg::GridPoint::new(pt.x, pt.y)),
                PortAt::Pin(pin) => sg::PortAt::Pin(sg::PinRef::new(&pin.part, &pin.pin)),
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
                    WireStep::Pin(pin) => sg::WireStep::Pin(sg::PinRef::new(&pin.part, &pin.pin)),
                    WireStep::Port(name, _) => sg::WireStep::Port(name.value.clone()),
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
                LabelAt::Pin(pin) => sg::LabelAt::Pin(sg::PinRef::new(&pin.part, &pin.pin)),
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
            .ports
            .get(i)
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

/// Reorders resolved pin nets into canonical declaration order
/// (`device.word.pins` for devices, `children[field]` port order for
/// instances). This guarantees PMOS (`d, g, s, b` vs symbol `s, g, d, b`) and
/// custom `drawn` child symbols produce byte-identical `Declarations`.
fn reorder_pins(
    present: &Present,
    children: &BTreeMap<String, Arc<Vec<CircuitPort>>>,
    pin_nets: &[(String, Vec<(String, String)>)],
) -> Pins {
    present
        .parts
        .iter()
        .zip(pin_nets)
        .map(|(part, (_name, raw))| {
            let by_pin: BTreeMap<&str, &str> = raw
                .iter()
                .map(|(pin, net)| (pin.as_str(), net.as_str()))
                .collect();
            let order: Vec<&str> = match &part.kind {
                PartKind::Device(device) => device.word.pins.to_vec(),
                PartKind::Instance(instance) => children[&instance.child.value]
                    .iter()
                    .map(|port| port.name.as_str())
                    .collect(),
            };
            order
                .into_iter()
                .map(|pin| {
                    let net = by_pin
                        .get(pin)
                        .copied()
                        .expect("resolved geometry pins cover every electrical pin of the part");
                    (pin.to_string(), net.to_string())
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
) -> Result<Pins, Vec<Diagnostic>> {
    let missing = check_missing_children(present, inputs.children());
    if !missing.is_empty() {
        return Err(missing);
    }
    let (absent_refs, absent_strings) = absent_parts_map(schematic, present);
    let parts: Vec<sg::ConnectivityPart> = present
        .parts
        .iter()
        .map(|part| {
            let pins = match &part.kind {
                PartKind::Device(device) => {
                    device.word.pins.iter().map(|p| (*p).to_string()).collect()
                }
                PartKind::Instance(instance) => inputs.children()[&instance.child.value]
                    .iter()
                    .map(|p| p.name.clone())
                    .collect(),
            };
            sg::ConnectivityPart {
                name: part.name.value.clone(),
                pins,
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
    let pins = reorder_pins(present, inputs.children(), &conn.pin_nets);
    let mut intent_failures = module::check_intents(schematic, present, &pins, &absent_refs);
    if !intent_failures.is_empty() {
        intent_failures.sort_by_key(|d| (d.range.start, d.range.end));
        return Err(intent_failures);
    }
    Ok(pins)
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
        let placement = part
            .placement
            .expect("geometry schematic parts carry placement");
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

/// Resolves a geometry schematic into canonical pin connectivity and its full
/// [`scene_proto::Scene`] (including picture checks and style notes), plus
/// module intent checks.
pub(crate) fn resolve_geometry_scene(
    inputs: &Inputs,
    schematic: &Schematic,
    present: &Present,
    sizes: Option<&[Option<Sizes>]>,
) -> Result<(Pins, scene_proto::Scene), Vec<Diagnostic>> {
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
    let pins = reorder_pins(present, inputs.children(), &resolved.pin_nets);
    let mut intent_failures = module::check_intents(schematic, present, &pins, &absent_refs);
    if !intent_failures.is_empty() {
        intent_failures.sort_by_key(|d| (d.range.start, d.range.end));
        return Err(intent_failures);
    }
    Ok((pins, resolved.scene))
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

/// Shifts every page coordinate `>= from` on `axis` by `by` in a geometry
/// `.schi` file and returns the canonically formatted result.
///
/// Refuses legacy ASCII `drawing` files and any shift that would produce a
/// negative coordinate or overflow 32-bit grid integers. Symbol-local
/// coordinates inside `symbol = ...` are left unchanged.
pub fn shift(text: &str, axis: Axis, from: i32, by: i32) -> Result<String, Vec<Diagnostic>> {
    let mut doc = read_shape(text)?;
    if let Some(drawing) = &doc.schematic.drawing {
        return Err(vec![Diagnostic::new(
            drawing.range,
            "cannot shift an ASCII `drawing` schematic: convert it to geometry form first",
        )]);
    }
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

    for port in &mut doc.schematic.ports {
        if let Some(PortAt::Point(pt)) = &mut port.at {
            shift_point(pt, &mut errors);
        }
    }
    for part in &mut doc.schematic.parts {
        if let Some(placement) = &mut part.placement {
            shift_point(&mut placement.at, &mut errors);
        }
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
                WireStep::Pin(_) | WireStep::Port(_, _) | WireStep::X(_, _) | WireStep::Y(_, _) => {
                }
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
    if let Some(drawing) = &schematic.drawing {
        return Err(vec![Diagnostic::new(
            drawing.range,
            "`schi_places` requires a geometry schematic, not an ASCII `drawing`",
        )]);
    }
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

    // Best-effort pin-to-net lookup: prefer full connectivity when clean, else
    // collect nets from port pin-attachments, pin labels, and wire pin ends.
    let mut pin_net_map: BTreeMap<(String, String), String> = BTreeMap::new();
    for port in &schematic.ports {
        if let Some(PortAt::Pin(pin)) = &port.at {
            pin_net_map.insert((pin.part.clone(), pin.pin.clone()), port.name.value.clone());
        }
    }
    for label in &present.labels {
        if let LabelAt::Pin(pin) = &label.at {
            pin_net_map.insert((pin.part.clone(), pin.pin.clone()), label.net.value.clone());
        }
    }
    for wire in &present.wires {
        let last = wire.steps.len().saturating_sub(1);
        for (i, step) in wire.steps.iter().enumerate() {
            if (i == 0 || i == last)
                && let WireStep::Pin(pin) = step
            {
                pin_net_map
                    .entry((pin.part.clone(), pin.pin.clone()))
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
    for port in &schematic.ports {
        let at_str = match &port.at {
            Some(PortAt::Point(pt)) => format!("at ({}, {})", pt.x, pt.y),
            Some(PortAt::Pin(pin)) => format!("at {}.{}", pin.part, pin.pin),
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

/// Collects every formula binding name referenced inside `node`.
fn collect_node_names(node: &Node, out: &mut BTreeSet<String>) {
    match &node.expr {
        formulas::Expr::Name(name) => {
            out.insert(name.clone());
        }
        formulas::Expr::Bool(_)
        | formulas::Expr::Int(_)
        | formulas::Expr::Str(_)
        | formulas::Expr::None
        | formulas::Expr::Pdk
        | formulas::Expr::List(_)
        | formulas::Expr::Parameter(_) => {}
        formulas::Expr::If { test, body, orelse } => {
            collect_node_names(test, out);
            collect_node_names(body, out);
            collect_node_names(orelse, out);
        }
        formulas::Expr::Table { entries, key } => {
            for (_, value) in entries {
                collect_node_names(value, out);
            }
            collect_node_names(key, out);
        }
        formulas::Expr::Not(op) | formulas::Expr::Neg(op) => collect_node_names(op, out),
        formulas::Expr::Arith { left, right, .. } | formulas::Expr::Compare { left, right, .. } => {
            collect_node_names(left, out);
            collect_node_names(right, out);
        }
        formulas::Expr::Logic { operands, .. } => {
            for op in operands {
                collect_node_names(op, out);
            }
        }
    }
}

fn collect_when_names(when: Option<&When>, out: &mut BTreeSet<String>) {
    if let Some(when) = when {
        for term in &when.terms {
            out.insert(term.switch.value.clone());
        }
    }
}

/// Drops top-level formula bindings that became unreferenced after removing
/// `drawing` (for instance, a switch used only by a pinless `sheet`).
fn prune_unused_formulas(document: &mut Document) {
    let mut used: BTreeSet<String> = BTreeSet::new();
    for part in &document.schematic.parts {
        if let PartKind::Device(device) = &part.kind {
            match &device.sizing {
                Sizing::Keywords(sizes) => {
                    for (_, node) in sizes {
                        collect_node_names(node, &mut used);
                    }
                }
                Sizing::Size { copies, .. } => {
                    if let Some(node) = copies {
                        collect_node_names(node, &mut used);
                    }
                }
                Sizing::DummySwitch { .. } => {}
            }
        }
        collect_when_names(part.when.as_ref(), &mut used);
    }
    for wire in &document.schematic.wires {
        collect_when_names(wire.when.as_ref(), &mut used);
    }
    for label in &document.schematic.labels {
        collect_when_names(label.when.as_ref(), &mut used);
    }
    for intent in &document.schematic.intents {
        if let IntentKind::PresetMatch { level, .. } = &intent.kind {
            collect_node_names(level, &mut used);
        }
        collect_when_names(intent.when.as_ref(), &mut used);
    }
    for require in &document.schematic.requires {
        collect_node_names(&require.test, &mut used);
    }

    // Transitively retain formulas referenced by any retained formula.
    loop {
        let before = used.len();
        for binding in &document.formulas {
            if used.contains(&binding.name.value) {
                collect_node_names(&binding.value, &mut used);
            }
        }
        if used.len() == before {
            break;
        }
    }
    document
        .formulas
        .retain(|binding| used.contains(&binding.name.value));
}

/// Conjunction of two optional `when` conditions, eliminating exact duplicate
/// `(switch, negated)` terms while preserving contradictory terms (e.g.
/// `dead and not dead`) so switches referenced only there stay bound and the
/// combined condition evaluates to `false` in every variant.
fn intersect_when(a: Option<&When>, b: Option<&When>) -> Option<When> {
    let mut seen: BTreeSet<(&str, bool)> = BTreeSet::new();
    let mut terms: Vec<WhenTerm> = Vec::new();
    for when in [a, b].into_iter().flatten() {
        for term in &when.terms {
            if seen.insert((term.switch.value.as_str(), term.negated)) {
                terms.push(term.clone());
            }
        }
    }
    (!terms.is_empty()).then_some(When {
        terms,
        range: Span::default(),
    })
}

/// Converts a legacy ASCII `drawing` `.schi` file into a valid geometry `.schi`
/// starting point: places every part at non-overlapping non-negative grid
/// coordinates derived from its ASCII position, connects every pin via
/// `label(net, at = "Part.pin")`, preserves formulas, ports, parts, intents,
/// requires and docs, and formats canonically.
pub fn convert(inputs: &Inputs) -> Result<String, Vec<Diagnostic>> {
    let mut document = read(inputs.text(), inputs.schema())?;
    if document.schematic.drawing.is_none() {
        return Err(vec![Diagnostic::new(
            document.schematic.range,
            "schematic is already in geometry form (has no `drawing`)",
        )]);
    }

    // Every child package referenced by any instance (present or absent in the
    // current variant) is needed to resolve authoritative port names and
    // symbol footprints; guessing positional pin names (`a`, `b`) would emit
    // invalid geometry for other variants.
    let mut missing_children = Vec::new();
    for part in &document.schematic.parts {
        if let PartKind::Instance(instance) = &part.kind
            && !inputs.children().contains_key(&instance.child.value)
        {
            missing_children.push(Diagnostic::new(
                instance.child.range,
                format!(
                    "cannot convert instance `{}` without child package `{}`: pass \
                     `--child={}=<package.binpb>`",
                    part.name.value, instance.child.value, instance.child.value
                ),
            ));
        }
    }
    if !missing_children.is_empty() {
        return Err(missing_children);
    }

    struct PartSheetPins {
        when: Option<When>,
        pins: Vec<(String, String)>,
    }

    let mut ascii_pos: BTreeMap<String, (usize, usize)> = BTreeMap::new();
    let mut part_sheet_pins: BTreeMap<String, Vec<PartSheetPins>> = BTreeMap::new();

    {
        let evaluated = variant::evaluate(&document, inputs.schema(), inputs.parameters());
        let Some(present) = evaluated.present else {
            return Err(evaluated
                .variant
                .err()
                .expect("a variant without present entries has diagnostics"));
        };

        // Validate the ASCII schematic in the current variant first so
        // connectivity is authoritative.
        let present_pins = module::draw(
            inputs.text(),
            &document.schematic,
            &present,
            inputs.children(),
        )?;

        // Build authoritative pin_names for every declared part (both present
        // and absent).
        let mut pin_names = PinNames::new();
        for part in &document.schematic.parts {
            let names = match &part.kind {
                PartKind::Device(device) => {
                    device.word.pins.iter().map(|p| (*p).to_string()).collect()
                }
                PartKind::Instance(instance) => inputs.children()[&instance.child.value]
                    .iter()
                    .map(|p| p.name.clone())
                    .collect(),
            };
            pin_names.insert(part.name.value.clone(), names);
        }

        let mut present_part_nets: BTreeMap<String, Vec<(String, String)>> = BTreeMap::new();
        for (part, pins) in present.parts.iter().zip(&present_pins) {
            present_part_nets.insert(part.name.value.clone(), pins.clone());
        }

        // Capture exact ASCII (line, column) from the joined present sheets.
        let present_sheets = Sheets::new(
            present
                .sheets
                .iter()
                .map(|sheet| module::placed_sheet(inputs.text(), sheet))
                .collect(),
        );
        if let Ok(conn) = present_sheets.parse(&pin_names) {
            for element in &conn.elements {
                ascii_pos.insert(element.name.clone(), (element.line, element.column));
            }
        }

        // Identify present sheets directly against `document.schematic.drawing`
        // (no cloning) so pointer identity is exact.
        let drawing = document
            .schematic
            .drawing
            .as_ref()
            .expect("drawing checked above");
        let present_sheet_indices: BTreeSet<usize> = drawing
            .sheets
            .iter()
            .enumerate()
            .filter(|(_, sheet)| present.sheets.iter().any(|ps| std::ptr::eq(*ps, *sheet)))
            .map(|(idx, _)| idx)
            .collect();

        // Parse every sheet individually so per-sheet `when` conditions (such
        // as complementary sheets wiring the same part differently in different
        // variants) are preserved on the emitted pin labels.
        let mut parsed_sheets = Vec::with_capacity(drawing.sheets.len());
        let mut parse_errors = Vec::new();
        for sheet in &drawing.sheets {
            let placed = module::placed_sheet(inputs.text(), sheet);
            match placed.parse(&pin_names) {
                Ok(conn) => parsed_sheets.push(conn),
                Err(refusal) => {
                    let at = refusal
                        .at
                        .map_or(sheet.range, |at| Span::new(at.start, at.end));
                    parse_errors.push(Diagnostic::new(at, refusal.message));
                }
            }
        }
        if !parse_errors.is_empty() {
            return Err(parse_errors);
        }

        let part_by_name: BTreeMap<&str, &Part> = document
            .schematic
            .parts
            .iter()
            .map(|part| (part.name.value.as_str(), part))
            .collect();

        let mut sheet_row_offset: usize = 100;
        for (sheet_idx, (sheet, conn)) in drawing.sheets.iter().zip(&parsed_sheets).enumerate() {
            let is_present_sheet = present_sheet_indices.contains(&sheet_idx);
            if !is_present_sheet {
                for element in &conn.elements {
                    ascii_pos
                        .entry(element.name.clone())
                        .or_insert((element.line + sheet_row_offset, element.column));
                }
                sheet_row_offset += 100;
            }

            for element in &conn.elements {
                let Some(part) = part_by_name.get(element.name.as_str()) else {
                    continue;
                };
                let effective_when = intersect_when(part.when.as_ref(), sheet.when.as_ref());
                // `schematic_parser` names every unlabeled net deterministically
                // as the lexicographically smallest `<element>.<pin>` on that
                // net, so keeping the parsed net names preserves intent
                // references (e.g. `speed_critical("D1.c")`) on both present
                // and absent sheets without renaming.
                let pins = if is_present_sheet
                    && let Some(canonical) = present_part_nets.get(&element.name)
                {
                    canonical.clone()
                } else {
                    let by_pin: BTreeMap<&str, &str> = element
                        .pins
                        .iter()
                        .filter_map(|p| Some((p.name.as_str(), p.net.as_deref()?)))
                        .collect();
                    let order = &pin_names[&element.name];
                    order
                        .iter()
                        .filter_map(|pin| {
                            Some((pin.clone(), (*by_pin.get(pin.as_str())?).to_string()))
                        })
                        .collect()
                };
                part_sheet_pins
                    .entry(element.name.clone())
                    .or_default()
                    .push(PartSheetPins {
                        when: effective_when,
                        pins,
                    });
            }
        }
    }

    // Compute each part's local combined footprint box (union of symbol box and
    // text_room), so placed parts never overlap or reach negative coordinates.
    let mut footprints: Vec<sg::GridBox> = Vec::with_capacity(document.schematic.parts.len());
    for part in &document.schematic.parts {
        let sym = match &part.kind {
            PartKind::Device(device) => sg::device_symbol(device_kind(device.word)),
            PartKind::Instance(instance) => {
                instance_symbol(inputs, &instance.child.value, instance.child.range)?
            }
        };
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
        let union = sg::GridBox::new(
            b.min_x.min(tr.min_x),
            b.min_y.min(tr.min_y),
            b.max_x.max(tr.max_x),
            b.max_y.max(tr.max_y),
        );
        footprints.push(union);
    }

    // Sort parts by their ASCII (line, column) so the geometry grid keeps the
    // relative reading order of the ASCII drawing, then greedily place each
    // part near its scaled ASCII position without overlapping any earlier part.
    let mut order: Vec<usize> = (0..document.schematic.parts.len()).collect();
    order.sort_by_key(|&i| {
        let name = &document.schematic.parts[i].name.value;
        let (line, col) = ascii_pos.get(name).copied().unwrap_or((usize::MAX, i));
        (line, col, i)
    });

    let min_line = ascii_pos.values().map(|(l, _)| *l).min().unwrap_or(1);
    let min_col = ascii_pos.values().map(|(_, c)| *c).min().unwrap_or(1);

    // Inflated occupied world rectangles (2 grid steps margin for labels &
    // strict clearance).
    let mut occupied: Vec<sg::GridBox> = Vec::with_capacity(order.len());
    let mut placements: Vec<(i32, i32)> = vec![(0, 0); document.schematic.parts.len()];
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

    for idx in order {
        let foot = footprints[idx];
        let part = &document.schematic.parts[idx];
        let name = &part.name.value;
        let min_x_64 = (-i64::from(foot.min_x)).max(0) + 4;
        let min_y_64 = (-i64::from(foot.min_y)).max(0) + 4;
        let snap_even = |v: i64| -> i64 { if v & 1 != 0 { v + 1 } else { v } };

        let (target_x_64, target_y_64) = match ascii_pos.get(name) {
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
                // Spiral/scan outward in steps of 2 grid units (preferring right,
                // then down) until we find a non-overlapping spot.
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

        // If the bounded local search was exhausted (e.g. very large child
        // symbols), first try placing strictly to the right of every occupied
        // footprint, and if that overflows or fails, try strictly below.
        if placed.is_none() {
            let max_right = occupied
                .iter()
                .map(|o| i64::from(o.max_x))
                .max()
                .unwrap_or(0);
            let shelf_x_64 =
                snap_even((max_right + 1 + i64::from(PAD) - i64::from(foot.min_x)).max(min_x_64));
            for candidate_y_64 in [target_y_64, snap_even(min_y_64)] {
                if let (Ok(cx), Ok(cy)) = (i32::try_from(shelf_x_64), i32::try_from(candidate_y_64))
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
            let shelf_y_64 =
                snap_even((max_bottom + 1 + i64::from(PAD) - i64::from(foot.min_y)).max(min_y_64));
            for candidate_x_64 in [target_x_64, snap_even(min_x_64)] {
                if let (Ok(cx), Ok(cy)) = (i32::try_from(candidate_x_64), i32::try_from(shelf_y_64))
                    && let Some(world) = fits(cx, cy, foot, &occupied)
                {
                    placed = Some(((cx, cy), world));
                    break;
                }
            }
        }

        let Some((chosen, placed_world)) = placed else {
            return Err(vec![Diagnostic::new(
                part.range,
                format!(
                    "could not place `{name}` without overlapping or overflowing 32-bit grid \
                     coordinates"
                ),
            )]);
        };
        occupied.push(placed_world);
        placements[idx] = chosen;
    }

    // Rewrite document into geometry form.
    document.schematic.drawing = None;
    document.schematic.wires.clear();
    let mut labels: Vec<Label> = Vec::new();
    for (idx, part) in document.schematic.parts.iter_mut().enumerate() {
        let (x, y) = placements[idx];
        part.placement = Some(Placement {
            at: Point {
                x,
                y,
                range: Span::default(),
            },
            flip: false,
            turn: 0,
        });
        if let Some(entries) = part_sheet_pins.get(&part.name.value) {
            for entry in entries {
                for (pin, net) in &entry.pins {
                    labels.push(Label {
                        net: Spanned {
                            value: net.clone(),
                            range: Span::default(),
                        },
                        at: LabelAt::Pin(PinRef {
                            part: part.name.value.clone(),
                            pin: pin.clone(),
                            range: Span::default(),
                        }),
                        side: None,
                        when: entry.when.clone(),
                        doc: None,
                        range: Span::default(),
                    });
                }
            }
        }
    }
    document.schematic.labels = labels;
    prune_unused_formulas(&mut document);

    let printed = crate::print(&document);
    let verified = crate::verified(&document, printed)?;
    // Re-read against the block's full schema so conversion can never exit 0
    // with an output that fails formula-usage or typing checks.
    read(&verified, inputs.schema())?;
    Ok(verified)
}
