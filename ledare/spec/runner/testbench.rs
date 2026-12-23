// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! A fixture's testbench, built from its drawing and its elements' values as
//! ledare/schematic/schematic.py's `draw` and `Netlist.build` build a drawn
//! testbench, so that its request is the one that the Python bench's makes
//! (decisions/specs.md, "A fixture's testbench is built as `Netlist.build`
//! builds one, ..."): a module of kind TESTBENCH whose one port is the
//! ground, `gnd`, every Python testbench's (`schematic.GROUND`), on which
//! the fixture's ground net lies; its nets, its labelled ones and its connections',
//! sorted; the block under test an instance of its top module, its ports
//! on the nets of its connections; a driver an instance of its chain of copies
//! of the block, a module of its own (`driver`); each other element a
//! device; named
//! `testbench_` and the first twelve hexadecimal digits of the hash of its
//! content, as `canonical.module_hash` takes it, in a package with the
//! block's modules, canonical as `canonical.canonicalize` makes it; and
//! valid, as `Netlist.build` validates one (`problems`), its pulses' times
//! what ngspice simulates as they are written (`pulse_times_hold`).

use std::collections::BTreeMap;

use buffa::{EnumValue, Message, MessageField};
use circuit_rust_proto::ledare::{
    Connection, CurrentSource, Device, IdealCapacitor, IdealInductor, IdealResistor, Instance,
    Module, Netlist, Package, PiecewiseLinear, Port, Pulse, SourceValue, Switch, Vccs, Vcvs,
    VoltageSource, device, module, piecewise_linear, port, source_value,
};
use sha2::{Digest, Sha256};
use spec_format::ElementKind;
use spec_format::model::{Expression, Fixture, element, source};

use crate::compile;
use crate::scope::{Scope, evaluated, value_in};

/// The testbench's ground port, and the net that a fixture's ground is.
pub const GROUND: &str = "gnd";

/// The name that `Netlist.build` gives a testbench: this, `_`, and the
/// first twelve digits of its content's hash.
const BASE: &str = "testbench";

/// How many copies of a logic gate a driver chains: the fewest after which
/// one more moves what the driven block sees by less than its transient's
/// tolerance, and an even number, so that its input rises when the
/// bench's source does (decisions/specs.md, "A logic block's activity
/// drives its input from gates, ...").
pub const COPIES: usize = 4;

/// The name that a driver's chain is built under, as a module of its own.
const DRIVER: &str = "logic_driver";

/// The testbench of `fixture`, of `file`, whose element values `scope`
/// evaluates, around `dut`, the block under test as a fixture of it alone:
/// a fixture whose testbench places it and which carries what its blocks
/// carry beside their circuits; or why it can't be built.
pub fn built(
    fixture: &Fixture,
    scope: &Scope,
    dut: &compile::Fixture,
    file: &str,
) -> Result<compile::Fixture, String> {
    let name = &fixture.name;
    let package = dut
        .testbench
        .as_option()
        .ok_or("the block under test has no circuit")?;
    let top = package
        .modules
        .iter()
        .find(|found| found.name == package.top)
        .ok_or_else(|| format!("the block's package has no module {}", package.top))?;
    let ports: Vec<String> = top.ports.iter().map(|port| port.name.clone()).collect();
    let ground = fixture.ground.name.as_str();
    let renamed = |net: &str| -> Result<String, String> {
        if net == ground {
            return Ok(GROUND.to_string());
        }
        let lower = net.to_lowercase();
        if lower == GROUND || lower == "0" {
            return Err(format!(
                "{file}: {name} has a net {net}, which SPICE reads as ground, and its ground is {ground}: name it otherwise"
            ));
        }
        Ok(net.to_string())
    };
    let mut nets: Vec<String> = Vec::new();
    let mut connection_nets: BTreeMap<(String, String), String> = BTreeMap::new();
    for element in &fixture.elements {
        let _ = kind(element).ok_or_else(|| format!("{name}'s {} has no kind", element.name))?;
    }
    // Each driver's chain, before the fixture's nets: a gate that it can't
    // chain, one of several inputs that names none among them, is refused
    // with what to write, as the checker refuses it, rather than as the
    // connections that its fixture leaves open.
    let mut chains_by_element: BTreeMap<String, Module> = BTreeMap::new();
    for element in &fixture.elements {
        if let Some(element::Kind::Driver(found)) = &element.kind {
            let gate = spec_format::driver_child(found)
                .map_err(|why| format!("{file}: {name}'s {}'s {why}", element.name))
                .and_then(|child| {
                    gate_module(package, child)
                        .map_err(|why| format!("{file}: {name}'s {}: {why}", element.name))
                })?;
            let chain = driver(
                package,
                &gate,
                found.input.as_option().map(|input| input.name.as_str()),
            )
            .map_err(|why| format!("{file}: {name}'s {}: {why}", element.name))?;
            chains_by_element.insert(element.name.clone(), chain);
        }
    }
    // A driver's connections are its gate's ports, the block's or its child's.
    let gates = |child: &str| -> Option<Vec<String>> {
        let gate = gate_module(package, child).ok()?;
        let found = package.modules.iter().find(|found| found.name == gate)?;
        Some(found.ports.iter().map(|port| port.name.clone()).collect())
    };
    let connectivity = spec_format::resolve_geometry_fixture(fixture, &ports, &gates, true)
        .map_err(|errors| {
            let messages: Vec<String> = errors.into_iter().map(|e| e.message).collect();
            format!(
                "{file}: {name}'s geometry fixture fails connectivity:\n  {}",
                messages.join("\n  ")
            )
        })?;
    for net in connectivity.nets.keys() {
        nets.push(renamed(net)?);
    }
    for (part, connections) in connectivity.pin_nets {
        for (connection, net) in connections {
            connection_nets.insert((part.clone(), connection), net);
        }
    }
    let mut instances = Vec::new();
    let mut devices = Vec::new();
    let mut chains: Vec<Module> = Vec::new();
    for element in &fixture.elements {
        let mut on = |connection: &str| -> Result<String, String> {
            let net = connection_nets
                .get(&(element.name.clone(), connection.to_string()))
                .ok_or_else(|| {
                    format!(
                        "{file}: connection {connection} of {}'s {} is not connected",
                        name, element.name
                    )
                })?;
            let net = renamed(net)?;
            nets.push(net.clone());
            Ok(net)
        };
        let value = |expression: &Expression, unit: &str, what: &str| {
            let found = evaluated(expression, scope, file)?;
            value_in(
                &found,
                unit,
                &format!("{file}: {name}'s {} {what}", element.name),
            )
        };
        match &element.kind {
            Some(element::Kind::Dut(_)) => {
                let mut connections = Vec::new();
                for port in &ports {
                    connections.push(Connection {
                        port: port.clone(),
                        net: on(port)?,
                        ..Default::default()
                    });
                }
                instances.push(Instance {
                    name: element.name.clone(),
                    module: package.top.clone(),
                    connections,
                    ..Default::default()
                });
            }
            Some(element::Kind::Driver(_)) => {
                let chain = chains_by_element
                    .remove(&element.name)
                    .expect("each driver's chain is built before the fixture's nets");
                let mut connections = Vec::new();
                for connection in &chain.ports {
                    connections.push(Connection {
                        port: connection.name.clone(),
                        net: on(&connection.name)?,
                        ..Default::default()
                    });
                }
                instances.push(Instance {
                    name: element.name.clone(),
                    module: chain.name.clone(),
                    connections,
                    ..Default::default()
                });
                if !chains.iter().any(|found| found.name == chain.name) {
                    chains.push(chain);
                }
            }
            Some(element::Kind::VoltageSource(source))
            | Some(element::Kind::CurrentSource(source)) => {
                let voltage = matches!(&element.kind, Some(element::Kind::VoltageSource(_)));
                let unit = if voltage { "V" } else { "A" };
                let mut given = SourceValue {
                    dc: value(&source.dc, unit, "DC value")?,
                    ..Default::default()
                };
                if let Some(ac) = source.ac.as_option() {
                    given.ac_magnitude = value(ac, unit, "AC magnitude")?;
                }
                // In degrees, as circuit.proto's SourceValue holds it.
                if let Some(phase) = source.ac_phase.as_option() {
                    given.ac_phase_degrees = value(phase, "deg", "AC phase")?;
                }
                // As parts.py's `pulse` makes one, each figure in its field.
                match &source.transient {
                    Some(source::Transient::Pulse(pulse)) => {
                        let [initial, pulsed] = spec_format::pulse_levels(pulse);
                        let mut times = [0.0; 5];
                        for (time, (keyword, expression)) in
                            times.iter_mut().zip(spec_format::pulse_times(pulse))
                        {
                            *time = value(expression, "s", &format!("pulse's {keyword}"))?;
                        }
                        let [delay_s, rise_s, fall_s, width_s, period_s] = times;
                        pulse_times_hold(rise_s, fall_s, width_s, period_s).map_err(|why| {
                            format!("{file}: {name}'s {}'s pulse's {why}", element.name)
                        })?;
                        given.transient = Some(source_value::Transient::Pulse(Box::new(Pulse {
                            initial: value(initial, unit, "pulse's initial level")?,
                            pulsed: value(pulsed, unit, "pulse's pulsed level")?,
                            delay_s,
                            rise_s,
                            fall_s,
                            width_s,
                            period_s,
                            ..Default::default()
                        })));
                    }
                    // As parts.py makes a list of (time, value) points one,
                    // each point in order; its times as validate.py holds
                    // them, which `problems` checks of the module.
                    Some(source::Transient::PiecewiseLinear(waveform)) => {
                        let mut points = Vec::new();
                        for (k, (time, level)) in spec_format::piecewise_linear_points(waveform)
                            .into_iter()
                            .enumerate()
                        {
                            points.push(piecewise_linear::Point {
                                time_s: value(
                                    time,
                                    "s",
                                    &format!("piecewise linear waveform's time of point {k}"),
                                )?,
                                value: value(
                                    level,
                                    unit,
                                    &format!("piecewise linear waveform's value of point {k}"),
                                )?,
                                ..Default::default()
                            });
                        }
                        given.transient =
                            Some(source_value::Transient::Pwl(Box::new(PiecewiseLinear {
                                points,
                                ..Default::default()
                            })));
                    }
                    None => {}
                }
                let (p, n) = (on("p")?, on("n")?);
                let kind = if voltage {
                    device::Kind::VoltageSource(Box::new(VoltageSource {
                        p,
                        n,
                        value: MessageField::some(given),
                        ..Default::default()
                    }))
                } else {
                    device::Kind::CurrentSource(Box::new(CurrentSource {
                        p,
                        n,
                        value: MessageField::some(given),
                        ..Default::default()
                    }))
                };
                devices.push(named(&element.name, kind));
            }
            Some(element::Kind::Resistor(passive)) => {
                let ohms = value(&passive.value, "ohm", "resistance")?;
                let (a, b) = (on("a")?, on("b")?);
                let kind = device::Kind::IdealResistor(Box::new(IdealResistor {
                    a,
                    b,
                    ohms,
                    ..Default::default()
                }));
                devices.push(named(&element.name, kind));
            }
            Some(element::Kind::Capacitor(passive)) => {
                let farads = value(&passive.value, "F", "capacitance")?;
                let (a, b) = (on("a")?, on("b")?);
                let kind = device::Kind::IdealCapacitor(Box::new(IdealCapacitor {
                    a,
                    b,
                    farads,
                    ..Default::default()
                }));
                devices.push(named(&element.name, kind));
            }
            Some(element::Kind::Inductor(passive)) => {
                let henries = value(&passive.value, "H", "inductance")?;
                let (a, b) = (on("a")?, on("b")?);
                let kind = device::Kind::IdealInductor(Box::new(IdealInductor {
                    a,
                    b,
                    henries,
                    ..Default::default()
                }));
                devices.push(named(&element.name, kind));
            }
            // As parts.py's `vcvs` and `vccs` make them, each figure in its
            // field.
            Some(element::Kind::Vcvs(controlled)) => {
                let (unit, what) = spec_format::GAIN;
                let gain = value(&controlled.value, unit, what)?;
                let (p, n, cp, cn) = (on("p")?, on("n")?, on("cp")?, on("cn")?);
                let kind = device::Kind::Vcvs(Box::new(Vcvs {
                    p,
                    n,
                    cp,
                    cn,
                    gain,
                    ..Default::default()
                }));
                devices.push(named(&element.name, kind));
            }
            Some(element::Kind::Vccs(controlled)) => {
                let (unit, what) = spec_format::TRANSCONDUCTANCE;
                let siemens = value(&controlled.value, unit, what)?;
                let (p, n, cp, cn) = (on("p")?, on("n")?, on("cp")?, on("cn")?);
                let kind = device::Kind::Vccs(Box::new(Vccs {
                    p,
                    n,
                    cp,
                    cn,
                    siemens,
                    ..Default::default()
                }));
                devices.push(named(&element.name, kind));
            }
            // Each of its four values, which the format requires, in its
            // field; its bounds are validate.py's, which `problems` holds.
            Some(element::Kind::Switch(switch)) => {
                let mut values = [0.0; 4];
                for (figure, (of, written)) in
                    values.iter_mut().zip(spec_format::switch_values(switch))
                {
                    let written = written.as_option().ok_or_else(|| {
                        format!(
                            "{file}: {name}'s {} is a switch without its {}",
                            element.name, of.keyword
                        )
                    })?;
                    *figure = value(written, of.dimension, of.what)?;
                }
                let [on_ohms, off_ohms, threshold, width] = values;
                let (a, b, cp, cn) = (on("a")?, on("b")?, on("cp")?, on("cn")?);
                let kind = device::Kind::Switch(Box::new(Switch {
                    a,
                    b,
                    cp,
                    cn,
                    on: on_ohms,
                    off: off_ohms,
                    threshold,
                    width,
                    ..Default::default()
                }));
                devices.push(named(&element.name, kind));
            }
            None => return Err(format!("{file}: {name}'s {} has no kind", element.name)),
        }
    }
    nets.sort();
    nets.dedup();
    let module = Module {
        name: String::new(),
        kind: EnumValue::from(module::Kind::TESTBENCH),
        ports: vec![Port {
            name: GROUND.to_string(),
            direction: EnumValue::from(port::Direction::INOUT),
            role: EnumValue::from(port::Role::GROUND),
            ..Default::default()
        }],
        body: Some(module::Body::Netlist(Box::new(Netlist {
            nets,
            instances,
            devices,
            ..Default::default()
        }))),
        ..Default::default()
    };
    let mut whole = Package {
        top: String::new(),
        modules: package.modules.clone(),
        ..Default::default()
    };
    whole.modules.extend(chains);
    whole.modules.push(module);
    let digest = module_hash(&whole, "")?;
    let top_name = format!("{BASE}_{}", &digest[..12]);
    for found in &mut whole.modules {
        if found.name.is_empty() {
            found.name = top_name.clone();
        }
    }
    whole.top = top_name;
    canonicalize(&mut whole);
    let own = whole
        .modules
        .iter()
        .find(|found| found.name == whole.top)
        .ok_or("a testbench without its module")?;
    let found = problems(own);
    if !found.is_empty() {
        return Err(format!(
            "{file}: {name}'s testbench is an invalid circuit:\n  {}",
            found.join("\n  ")
        ));
    }
    Ok(compile::Fixture {
        testbench: MessageField::some(whole),
        annotated: dut.annotated.clone(),
        ..Default::default()
    })
}

/// Whether a pulse's times, in s, are what ngspice simulates as they are
/// written, or why not: each of its rise, its fall and its period more
/// than 0, as ngspice replaces one that isn't with its time step or the
/// transient's stop, which would drive another waveform than the bench
/// states, and its width more than 0, as ngspice replaces a negative one
/// with the stop and a width of 0 never holds the pulsed level
/// (decisions/specs.md, "A source's waveform in a transient that its
/// bench fixes is its fixture's, ..."). Its delay ngspice takes as it is.
fn pulse_times_hold(rise_s: f64, fall_s: f64, width_s: f64, period_s: f64) -> Result<(), String> {
    for (keyword, time, replaced) in [
        ("rise", rise_s, "its time step"),
        ("fall", fall_s, "its time step"),
        ("width", width_s, "the transient's stop"),
        ("period", period_s, "the transient's stop"),
    ] {
        if time > 0.0 {
            continue;
        }
        let why = if keyword == "width" && time == 0.0 {
            "a pulse that never holds its pulsed level".to_string()
        } else {
            format!("which ngspice would replace with {replaced}")
        };
        return Err(format!(
            "{keyword} is {time:e} s, {why}: a pulse's rise, fall, width and period are each more than 0 s"
        ));
    }
    Ok(())
}

/// Whether `name` is a device's or an instance's name that
/// ledare/circuit/validate.py takes, an identifier that is also SPICE's:
/// a letter or `_`, then letters, digits and `_`.
fn is_name(name: &str) -> bool {
    let mut chars = name.chars();
    chars
        .next()
        .is_some_and(|c| c.is_ascii_alphabetic() || c == '_')
        && chars.all(|c| c.is_ascii_alphanumeric() || c == '_')
}

/// Whether `net` is a net's name that ledare/circuit/validate.py takes: a
/// name's characters, and `.`, `[` and `]` after the first.
fn is_net(net: &str) -> bool {
    let mut chars = net.chars();
    chars
        .next()
        .is_some_and(|c| c.is_ascii_alphabetic() || c == '_')
        && chars.all(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '.' | '[' | ']'))
}

/// What ledare/circuit/validate.py refuses of `module`, a testbench's own
/// module, in its words, of the rules that a fixture can break: its nets'
/// and its elements' names, its port's net, an element given twice, and
/// its passives' values, a resistance or an inductance that isn't positive
/// and a negative capacitance, a piecewise linear waveform's times that
/// are none or out of order, and a switch's values outside their bounds.
/// A pulse validate.py checks nothing of, whose times `built` checks as it
/// evaluates them (`pulse_times_hold`), and the block's modules were
/// checked when their Python built them, as `Netlist.build` and extraction
/// check them, so that its floating gates, its intents and its symmetry are
/// checked; a testbench has none of its own.
pub fn problems(module: &Module) -> Vec<String> {
    let name = &module.name;
    let Some(module::Body::Netlist(netlist)) = &module.body else {
        return vec![format!("{name}: module has no body")];
    };
    let mut found = Vec::new();
    for net in &netlist.nets {
        if !is_net(net) {
            found.push(format!("{name}: invalid net name '{net}'"));
        }
    }
    for port in &module.ports {
        if !netlist.nets.contains(&port.name) {
            found.push(format!("{name}: port '{}' has no net", port.name));
        }
    }
    let elements: Vec<&String> = netlist
        .instances
        .iter()
        .map(|instance| &instance.name)
        .chain(netlist.devices.iter().map(|device| &device.name))
        .collect();
    let mut seen = std::collections::BTreeSet::new();
    let mut twice = Vec::new();
    for element in &elements {
        if !seen.insert(*element) && !twice.contains(element) {
            twice.push(*element);
        }
    }
    for element in twice {
        found.push(format!("{name}: '{element}' is defined more than once"));
    }
    for element in elements {
        if !is_name(element) {
            found.push(format!(
                "{name}: invalid instance or device name '{element}'"
            ));
        }
    }
    for device in &netlist.devices {
        let at = format!("{name}/{}", device.name);
        // As validate.py compares them, so that a NaN, which no evaluation
        // gives, would pass there as here.
        match &device.kind {
            Some(device::Kind::IdealResistor(resistor)) if resistor.ohms <= 0.0 => {
                found.push(format!("{at}: resistance must be positive"));
            }
            Some(device::Kind::IdealCapacitor(capacitor)) if capacitor.farads < 0.0 => {
                found.push(format!("{at}: capacitance must not be negative"));
            }
            Some(device::Kind::IdealInductor(inductor)) if inductor.henries <= 0.0 => {
                found.push(format!("{at}: inductance must be positive"));
            }
            Some(device::Kind::VoltageSource(source)) => {
                pwl_problems(&at, source.value.as_option(), &mut found);
            }
            Some(device::Kind::CurrentSource(source)) => {
                pwl_problems(&at, source.value.as_option(), &mut found);
            }
            // Its values within their bounds, in validate.py's words, which
            // validate.rs states once.
            Some(device::Kind::Switch(switch)) => {
                found.extend(circuit::validate::switch_problems(&at, switch));
            }
            // An ideal value within its rule, the controlled sources, whose
            // gain and transconductance validate.py takes of any value, and
            // the kinds that no fixture's element makes: the PDK's devices,
            // which the block under test places.
            Some(
                device::Kind::IdealResistor(_)
                | device::Kind::IdealCapacitor(_)
                | device::Kind::IdealInductor(_)
                | device::Kind::Mosfet(_)
                | device::Kind::PdkResistor(_)
                | device::Kind::PdkCapacitor(_)
                | device::Kind::PdkDiode(_)
                | device::Kind::Vcvs(_)
                | device::Kind::Vccs(_),
            )
            | None => {}
        }
    }
    found
}

/// The problem of a source's piecewise linear waveform whose times are
/// none or out of order, in validate.py's words: equal times stand in
/// order, as a step does.
fn pwl_problems(at: &str, value: Option<&SourceValue>, found: &mut Vec<String>) {
    let Some(source_value::Transient::Pwl(pwl)) = value.and_then(|value| value.transient.as_ref())
    else {
        return;
    };
    let times: Vec<f64> = pwl.points.iter().map(|point| point.time_s).collect();
    if times.is_empty() || times.windows(2).any(|pair| pair[1] < pair[0]) {
        found.push(format!("{at}: PWL times must be non-empty and sorted"));
    }
}

fn named(name: &str, kind: device::Kind) -> Device {
    Device {
        name: name.to_string(),
        kind: Some(kind),
        ..Default::default()
    }
}

/// An element's kind, as the format names it.
fn kind(element: &spec_format::model::Element) -> Option<ElementKind> {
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

/// The module of a driver's gate: the block under test's, `package`'s top
/// module, or, of `child`, the module that its top module places as that
/// instance; or why there is none, a child that it doesn't place.
pub fn gate_module(package: &Package, child: &str) -> Result<String, String> {
    if child.is_empty() {
        return Ok(package.top.clone());
    }
    let top = package
        .modules
        .iter()
        .find(|found| found.name == package.top)
        .ok_or_else(|| format!("the block's package has no module {}", package.top))?;
    let instances = match &top.body {
        Some(module::Body::Netlist(netlist)) => netlist.instances.as_slice(),
        _ => &[],
    };
    instances
        .iter()
        .find(|instance| instance.name == child)
        .map(|instance| instance.module.clone())
        .ok_or_else(|| {
            let names: Vec<&str> = instances.iter().map(|i| i.name.as_str()).collect();
            format!(
                "the block under test places no child {child}: its children are {}",
                if names.is_empty() {
                    "none".to_string()
                } else {
                    names.join(", ")
                }
            )
        })
}

/// The chain of `COPIES` copies of `gate`, a module of `package` whose
/// ports are a logic gate's, its output `y`, its supply `vdd`, its ground
/// `vss` and its inputs, each of its direction and role, each copy's output
/// driving the next one's `input`, or its one input where `input` names
/// none (`spec_format::chained_input`): a module of kind MANUFACTURABLE
/// with the gate's ports, its inputs in their order, then `y`, `vdd` and
/// `vss` (`spec_format::driver_ports`), the chained input the first copy's
/// and `y` the last one's output, and each other input every copy's, which
/// the fixture holds as it holds the block's; as `Netlist.build` builds one
/// of `COPIES` instances placed so, `X1` to `X4`, an inverter's on nets `a`,
/// `n1`, ..., `y`: its nets sorted, and named `logic_driver_` and the first
/// twelve digits of the hash of its content with the gate's modules; or why
/// there is none, a gate of other ports, or of ports of other directions or
/// roles, whose copies would chain otherwise than a gate's output driving
/// the next one's input.
pub fn driver(package: &Package, gate: &str, input: Option<&str>) -> Result<Module, String> {
    let found = package
        .modules
        .iter()
        .find(|found| found.name == gate)
        .ok_or_else(|| format!("the block's package has no module {gate}"))?;
    let ports: Vec<String> = found.ports.iter().map(|port| port.name.clone()).collect();
    let kinds: BTreeMap<String, (String, String)> = found
        .ports
        .iter()
        .map(crate::load::port_kind)
        .map(|(name, direction, role)| (name, (direction, role)))
        .collect();
    let input = spec_format::chained_input(
        "a driver",
        gate,
        &format!("{gate}'s"),
        &ports,
        &kinds,
        input,
    )?;
    let connections = spec_format::driver_ports(&ports);
    // The nets between the copies, `n1` to `n3`, each named apart from the
    // gate's ports, which are the chain's, as SPICE reads names, whatever
    // their case: a port `N1` is the net `n1` to ngspice, which lowercases
    // its deck.
    let between = |k: usize| {
        let mut net = format!("n{k}");
        while connections
            .iter()
            .any(|connection| connection.to_lowercase() == net)
        {
            net.push('_');
        }
        net
    };
    let chained: Vec<String> = std::iter::once(input.clone())
        .chain((1..COPIES).map(between))
        .chain(std::iter::once("y".to_string()))
        .collect();
    let instances = (0..COPIES)
        .map(|k| {
            let mut connections: Vec<Connection> = connections
                .iter()
                .map(|connection| Connection {
                    port: connection.clone(),
                    net: if *connection == input {
                        chained[k].clone()
                    } else if connection == "y" {
                        chained[k + 1].clone()
                    } else {
                        connection.clone()
                    },
                    ..Default::default()
                })
                .collect();
            connections.sort_by(|a, b| a.port.cmp(&b.port));
            Instance {
                name: format!("X{}", k + 1),
                module: gate.to_string(),
                connections,
                ..Default::default()
            }
        })
        .collect();
    let mut nets: Vec<String> = connections.clone();
    nets.extend(chained[1..COPIES].iter().cloned());
    nets.sort();
    let port = |name: &str, direction: port::Direction, role: port::Role| Port {
        name: name.to_string(),
        direction: EnumValue::from(direction),
        role: EnumValue::from(role),
        ..Default::default()
    };
    let mut module = Module {
        name: String::new(),
        kind: EnumValue::from(module::Kind::MANUFACTURABLE),
        ports: connections
            .iter()
            .map(|name| match name.as_str() {
                "y" => port(name, port::Direction::OUTPUT, port::Role::SIGNAL),
                "vdd" => port(name, port::Direction::INOUT, port::Role::SUPPLY),
                "vss" => port(name, port::Direction::INOUT, port::Role::GROUND),
                _ => port(name, port::Direction::INPUT, port::Role::SIGNAL),
            })
            .collect(),
        body: Some(module::Body::Netlist(Box::new(Netlist {
            nets,
            instances,
            ..Default::default()
        }))),
        ..Default::default()
    };
    let mut closure = Package {
        top: String::new(),
        modules: package.modules.clone(),
        ..Default::default()
    };
    closure.modules.push(module.clone());
    let digest = module_hash(&closure, "")?;
    module.name = format!("{DRIVER}_{}", &digest[..12]);
    Ok(module)
}

/// `package` sorted as `canonical.canonicalize` sorts it: its modules by
/// name, and of each netlist its nets, its instances by name with their
/// connections by port, and its devices by name. Its intents stay as they
/// are: a testbench's own module has none, and the block's modules are
/// canonical, as `Netlist.build` and extraction make them.
pub fn canonicalize(package: &mut Package) {
    package.modules.sort_by(|a, b| a.name.cmp(&b.name));
    for found in &mut package.modules {
        if let Some(module::Body::Netlist(netlist)) = &mut found.body {
            netlist.nets.sort();
            netlist.instances.sort_by(|a, b| a.name.cmp(&b.name));
            for instance in &mut netlist.instances {
                instance.connections.sort_by(|a, b| a.port.cmp(&b.port));
            }
            netlist.devices.sort_by(|a, b| a.name.cmp(&b.name));
        }
    }
}

/// The content hash of module `name` of `package` and every module that it
/// places, in hexadecimal, as `canonical.module_hash` gives it: of their
/// package, canonical, with neither a top nor the module's own name, so
/// that the hash can name the module; or why there is none, a module that
/// the package lacks.
pub fn module_hash(package: &Package, name: &str) -> Result<String, String> {
    let mut needed: Vec<Module> = Vec::new();
    let mut pending = vec![name.to_string()];
    while let Some(current) = pending.pop() {
        if needed.iter().any(|found| found.name == current) {
            continue;
        }
        let found = package
            .modules
            .iter()
            .find(|found| found.name == current)
            .ok_or_else(|| format!("no module named {current:?}"))?;
        if let Some(module::Body::Netlist(netlist)) = &found.body {
            pending.extend(netlist.instances.iter().map(|i| i.module.clone()));
        }
        needed.push(found.clone());
    }
    for found in &mut needed {
        if found.name == name {
            found.name = String::new();
        }
    }
    let mut closure = Package {
        top: String::new(),
        modules: needed,
        ..Default::default()
    };
    canonicalize(&mut closure);
    let digest = Sha256::digest(closure.encode_to_vec());
    Ok(digest.iter().map(|byte| format!("{byte:02x}")).collect())
}
