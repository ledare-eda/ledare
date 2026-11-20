//! A fixture's testbench, built from its drawing and its elements' values as
//! ledare/schematic/schematic.py's `draw` and `Netlist.build` build a drawn
//! testbench, so that its request is the one that the Python bench's makes
//! (decisions/specs.md, "A fixture's testbench is built as `Netlist.build`
//! builds one, ..."): a module of kind TESTBENCH whose one port is the
//! ground, `gnd`, every Python testbench's (`schematic.GROUND`), on which
//! the fixture's ground net lies; its nets, its labelled ones and its pins',
//! sorted; the block under test an instance of its top module, its ports
//! on the nets of its pins; each other element a device; named
//! `testbench_` and the first twelve hexadecimal digits of the hash of its
//! content, as `canonical.module_hash` takes it, in a package with the
//! block's modules, canonical as `canonical.canonicalize` makes it; and
//! valid, as `Netlist.build` validates one (`problems`).

use buffa::{EnumValue, Message, MessageField};
use circuit_rust_proto::ledare::{
    Connection, CurrentSource, Device, IdealCapacitor, IdealInductor, IdealResistor, Instance,
    Module, Netlist, Package, Port, Pulse, SourceValue, VoltageSource, device, module, port,
    source_value,
};
use sha2::{Digest, Sha256};
use spec_format::ElementKind;
use spec_format::model::{Expression, Fixture, element, source};

use crate::protocol;
use crate::scope::{Scope, evaluated, value_in};

/// The testbench's ground port, and the net that a fixture's ground is.
pub const GROUND: &str = "gnd";

/// The name that `Netlist.build` gives a testbench: this, `_`, and the
/// first twelve digits of its content's hash.
const BASE: &str = "testbench";

/// The testbench of `fixture`, of `file`, whose element values `scope`
/// evaluates, around `dut`, the block under test as a fixture of it alone:
/// a fixture whose testbench places it and which carries what its blocks
/// carry beside their circuits; or why it can't be built.
pub fn built(
    fixture: &Fixture,
    scope: &Scope,
    dut: &protocol::Fixture,
    file: &str,
) -> Result<protocol::Fixture, String> {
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
    let mut pins = schematic_parser::PinNames::new();
    for element in &fixture.elements {
        let kind = kind(element).ok_or_else(|| format!("{name}'s {} has no kind", element.name))?;
        let names = match kind {
            ElementKind::Dut => ports.clone(),
            other => other.pins().iter().map(|pin| pin.to_string()).collect(),
        };
        pins.insert(element.name.clone(), names);
    }
    // Its lines end as the checker parsed them (`file_drawing`).
    let text = file_drawing::lines(&fixture.drawing.text);
    let connectivity = schematic_parser::parse(&text, &pins)
        .map_err(|error| format!("{file}: {name}'s drawing doesn't parse: {}", error.message))?;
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
    for label in &connectivity.labeled_nets {
        nets.push(renamed(label)?);
    }
    let mut instances = Vec::new();
    let mut devices = Vec::new();
    for element in &fixture.elements {
        let drawn = connectivity
            .elements
            .iter()
            .find(|drawn| drawn.name == element.name)
            .ok_or_else(|| format!("{file}: {} is not in {name}'s drawing", element.name))?;
        let mut on = |pin: &str| -> Result<String, String> {
            let net = drawn
                .pins
                .iter()
                .find(|found| found.name == pin)
                .and_then(|found| found.net.as_deref())
                .ok_or_else(|| {
                    format!(
                        "{file}: pin {pin} of {}'s {} is not connected",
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
    Ok(protocol::Fixture {
        testbench: MessageField::some(whole),
        annotated: dut.annotated.clone(),
        ..Default::default()
    })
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
/// and a negative capacitance. Its sources' waveforms are pulses, of which
/// validate.py checks nothing, where it checks a piecewise linear one's
/// times, and the block's modules were checked when their Python built
/// them, as `Netlist.build` and extraction check them, so that its floating
/// gates, its intents and its symmetry are checked; a testbench has none of
/// its own.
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
            _ => {}
        }
    }
    found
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
    })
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
