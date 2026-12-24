// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The roles that the checker recognizes, and the elements of a fixture: in
//! one place, as a type's parameters name its roles by these messages' full
//! names (proposals/done/measurements.md, the user's decision 2), which the
//! library of types defines in ledare/spec/measurements.

use reference_kinds::Kind;

/// A switch's terminals: the ends of its resistance, `a` and `b`, and its
/// control's, `cp` and `cn`, as circuit.proto's `Switch` names them.
pub const SWITCH_TERMINALS: [&str; 4] = ["a", "b", "cp", "cn"];

/// A controlled source's terminals: its output's, `p` and `n`, and its
/// control's, `cp` and `cn`, as circuit.proto's `Vcvs` and `Vccs` name them.
pub const CONTROLLED_TERMINALS: [&str; 4] = ["p", "n", "cp", "cn"];

/// A logic gate's ports beside its inputs: its output `y`, its supply `vdd`
/// and its ground `vss`, each by its port's direction and role, as
/// circuit.proto's `Port` names them, and in words.
const GATE_RAILS: [(&str, &str, &str, &str); 3] = [
    ("y", "OUTPUT", "SIGNAL", "output"),
    ("vdd", "INOUT", "SUPPLY", "supply"),
    ("vss", "INOUT", "GROUND", "ground"),
];

/// The child of the block under test whose copies `driver` chains, by its
/// instance's name, `child = part("X1")`; `""` where it names none, its gate the
/// block itself. Or why it names no child, an empty name, which would
/// otherwise read as the block itself: the reader refuses it at its place,
/// and the checker, the runner and a picture of a model edited as a proto.
pub fn driver_child(driver: &crate::model::Driver) -> Result<&str, String> {
    match driver.child.as_option() {
        None => Ok(""),
        Some(child) if child.name.is_empty() => Err(EMPTY_CHILD.to_string()),
        Some(child) => Ok(child.name.as_str()),
    }
}

/// Why a driver's `child = ""` names no child.
pub(crate) const EMPTY_CHILD: &str = "child, a child of the block under test, is empty: name one, as child = part(\"X1\"), or leave it out for the block itself";

/// A driver's ports, of its gate's `ports`: the gate's own, its inputs in
/// their order, then its output `y`, its supply `vdd` and its ground `vss`
/// where it has them, the order of the chain's module's ports
/// (ledare/spec/runner, `testbench`'s `driver`), an inverter's `a`, `y`,
/// `vdd` and `vss`.
pub fn driver_ports(ports: &[String]) -> Vec<String> {
    let rail = |port: &String| GATE_RAILS.iter().any(|(name, _, _, _)| name == port);
    ports
        .iter()
        .filter(|port| !rail(port))
        .cloned()
        .chain(
            GATE_RAILS
                .iter()
                .filter(|(name, _, _, _)| ports.iter().any(|port| port == name))
                .map(|(name, _, _, _)| (*name).to_string()),
        )
        .collect()
}

/// Whether `ports` are a logic gate's by their names: its output `y`, its
/// supply `vdd`, its ground `vss` and at least one input beside them.
pub(crate) fn gate_named(ports: &[String]) -> bool {
    let rail = |port: &String| GATE_RAILS.iter().any(|(name, _, _, _)| name == port);
    ports.iter().filter(|port| rail(port)).count() == GATE_RAILS.len()
        && ports.iter().any(|port| !rail(port))
}

/// The input of a driver's gate that its copies chain, of `gate`'s `ports`
/// (its name for a message, as "the block under test", whose ports `owner`
/// names, as "the block's"), each of `kinds` a port's direction and role
/// where its maker gives them: `input` where the driver names one, which a
/// gate of several inputs needs, or the gate's one input; of a logic gate's
/// interface, `y` its output, `vdd` its supply and `vss` its ground, and
/// every other port an input. Or why there is none, as a sentence of
/// `subject`'s, the element that drives.
pub fn chained_input(
    subject: &str,
    gate: &str,
    owner: &str,
    ports: &[String],
    kinds: &std::collections::BTreeMap<String, (String, String)>,
    input: Option<&str>,
) -> Result<String, String> {
    use crate::diagnostic::listed;
    let has = |name: &str| ports.iter().any(|port| port == name);
    let inputs: Vec<&str> = ports
        .iter()
        .map(String::as_str)
        .filter(|port| !GATE_RAILS.iter().any(|(name, _, _, _)| name == port))
        .collect();
    if !gate_named(ports) {
        return Err(format!(
            "{subject} chains copies of {gate} by a logic gate's ports, its inputs, y, vdd and vss, and {owner} are {}",
            listed(ports)
        ));
    }
    let chained = match input {
        Some(named) => {
            if let Some((_, _, _, words)) = GATE_RAILS.iter().find(|(name, _, _, _)| *name == named)
            {
                return Err(format!(
                    "{subject} chains copies of {gate} through {named}, which is a logic gate's {words}: its copies chain through one of its inputs, {}",
                    listed(&inputs)
                ));
            }
            if !has(named) {
                return Err(format!(
                    "{subject} chains copies of {gate} through {named}, which isn't among {owner} inputs, {}",
                    listed(&inputs)
                ));
            }
            named
        }
        None => match &inputs[..] {
            [one] => one,
            [first, ..] => {
                return Err(format!(
                    "{subject} chains copies of {gate} through one input, and {owner} inputs are {}: name the one that the copies chain, as input = \"{first}\"",
                    listed(&inputs)
                ));
            }
            [] => unreachable!("a gate of no input was refused"),
        },
    };
    let interface: Vec<(&str, &str, &str)> = inputs
        .iter()
        .map(|name| (*name, "INPUT", "SIGNAL"))
        .chain(
            GATE_RAILS
                .iter()
                .map(|(name, direction, role, _)| (*name, *direction, *role)),
        )
        .collect();
    let otherwise: Vec<String> = interface
        .iter()
        .filter_map(|(name, direction, role)| {
            let (is, as_) = kinds.get(*name)?;
            (is != direction || as_ != role)
                .then(|| format!("its {name} is {}", port_words(is, as_)))
        })
        .collect();
    if !otherwise.is_empty() {
        let words: Vec<String> = interface
            .iter()
            .map(|(name, direction, role)| format!("{name} {}", port_words(direction, role)))
            .collect();
        return Err(format!(
            "{subject} chains copies of {gate} as a logic gate, {}, and {}",
            listed(&words),
            listed(&otherwise)
        ));
    }
    Ok(chained.to_string())
}

/// A port of `direction` and `role`, circuit.proto's names, in words: an
/// input or an output of a signal, a supply or a ground, or its role and
/// direction else, `a bias input`.
pub fn port_words(direction: &str, role: &str) -> String {
    match (direction, role) {
        ("INPUT", "SIGNAL") => "an input".to_string(),
        ("OUTPUT", "SIGNAL") => "an output".to_string(),
        ("INOUT", "SUPPLY") => "a supply".to_string(),
        ("INOUT", "GROUND") => "a ground".to_string(),
        _ => format!("a {} {}", role.to_lowercase(), direction.to_lowercase()),
    }
}

/// The kinds of a fixture's elements, each with its word in a bench file and
/// its connections, in order.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ElementKind {
    /// The block under test, whose connections are its ports.
    Dut,
    VoltageSource,
    CurrentSource,
    Resistor,
    Capacitor,
    Inductor,
    /// A chain of copies of a logic gate, which drives a logic block's
    /// input: the runner builds it (ledare/spec/runner, `testbench`).
    Driver,
    /// A voltage-controlled switch, whose four values are its keywords
    /// (`SWITCH_VALUES`).
    Switch,
    /// A voltage-controlled voltage source.
    Vcvs,
    /// A voltage-controlled current source.
    Vccs,
}

impl ElementKind {
    /// Whether it is a block, whose connections are ports, and not a device,
    /// whose are terminals.
    pub fn is_block(self) -> bool {
        matches!(self, ElementKind::Dut | ElementKind::Driver)
    }

    /// Every kind, in the order in which a message lists them.
    pub const ALL: [ElementKind; 10] = [
        ElementKind::Dut,
        ElementKind::VoltageSource,
        ElementKind::CurrentSource,
        ElementKind::Resistor,
        ElementKind::Capacitor,
        ElementKind::Inductor,
        ElementKind::Driver,
        ElementKind::Switch,
        ElementKind::Vcvs,
        ElementKind::Vccs,
    ];

    /// Its word in a bench file.
    pub fn word(self) -> &'static str {
        match self {
            ElementKind::Dut => "dut",
            ElementKind::VoltageSource => "vsource",
            ElementKind::CurrentSource => "isource",
            ElementKind::Resistor => "resistor",
            ElementKind::Capacitor => "capacitor",
            ElementKind::Inductor => "inductor",
            ElementKind::Driver => "driver",
            ElementKind::Switch => "switch",
            ElementKind::Vcvs => "vcvs",
            ElementKind::Vccs => "vccs",
        }
    }

    /// What it is, as a message names it.
    pub fn what(self) -> &'static str {
        match self {
            ElementKind::Dut => "the block under test",
            ElementKind::VoltageSource => "a voltage source",
            ElementKind::CurrentSource => "a current source",
            ElementKind::Resistor => "a resistor",
            ElementKind::Capacitor => "a capacitor",
            ElementKind::Inductor => "an inductor",
            ElementKind::Driver => "a driver of copies of a gate",
            ElementKind::Switch => "a switch",
            ElementKind::Vcvs => "a voltage-controlled voltage source",
            ElementKind::Vccs => "a voltage-controlled current source",
        }
    }

    /// Its connections, in order, but the block under test's, which are its
    /// ports, and a driver's, which are its gate's (`driver_ports`).
    pub fn connections(self) -> &'static [&'static str] {
        match self {
            ElementKind::Dut | ElementKind::Driver => &[],
            ElementKind::VoltageSource | ElementKind::CurrentSource => &["p", "n"],
            ElementKind::Resistor | ElementKind::Capacitor | ElementKind::Inductor => &["a", "b"],
            ElementKind::Switch => &SWITCH_TERMINALS,
            ElementKind::Vcvs | ElementKind::Vccs => &CONTROLLED_TERMINALS,
        }
    }

    /// The kind whose word is `word`.
    pub fn of_word(word: &str) -> Option<ElementKind> {
        ElementKind::ALL
            .into_iter()
            .find(|kind| kind.word() == word)
    }
}

/// What a role binds to in a fixture.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Binds {
    /// A net of the fixture, named by a wire or a label.
    Net,
    /// An element of the fixture of this kind.
    Element(ElementKind),
    /// Where a voltage is read inside the block under test, by its path,
    /// the block's element's name and any instances' inside it, joined by a
    /// slash, and a net's name, `DUT/tail`, a device's terminal, the
    /// device's and the terminal's names joined by a dot, `DUT/M1.g`, or an
    /// instance's port, `DUT/X1.out` (proposals/done/names_and_terminals.md, "A
    /// voltage is read where it is named").
    Probe,
    /// A terminal of a device inside the block under test, by its path, the
    /// block's element's name and its instances', joined by a slash, and the
    /// device's and the terminal's, joined by a dot, `DUT/M11.g`.
    Terminal,
}

/// A role: the message whose full name marks a field of a type's parameters
/// as one, and what it binds to.
#[derive(Debug, PartialEq, Eq)]
pub struct Role {
    /// The message's full name, as `ledare.Net`.
    pub message: &'static str,
    /// What an instance binds it to.
    pub binds: Binds,
}

impl Role {
    /// The kinds of reference that bind it.
    pub fn kinds(&self) -> &'static [Kind] {
        match self.binds {
            Binds::Net => &[Kind::Net],
            Binds::Element(_) => &[Kind::Source],
            Binds::Probe => &[Kind::Net, Kind::Terminal, Kind::PartPort],
            Binds::Terminal => &[Kind::Terminal],
        }
    }

    /// A reference that binds it, as a message shows one.
    pub fn example(&self) -> &'static str {
        match self.binds {
            Binds::Net => "net(\"out\")",
            Binds::Element(_) => "source(\"VDD\")",
            Binds::Probe => "net(\"DUT/tail\")",
            Binds::Terminal => "term(\"DUT/M1.g\")",
        }
    }

    /// What it binds to, as a message names it.
    pub fn what(&self) -> String {
        match self.binds {
            Binds::Net => "a net of the fixture".to_string(),
            Binds::Element(kind) => {
                format!("{} of the fixture", kind.what())
            }
            Binds::Probe => "a net, a device's terminal or an instance's port inside the block \
                 under test, by its path, as net(\"DUT/tail\"), term(\"DUT/M1.g\") or \
                 port(\"DUT/X1.out\")"
                .to_string(),
            Binds::Terminal => "a MOSFET's drain, gate or source inside the block under test, \
                 by its path, as term(\"DUT/M11.g\")"
                .to_string(),
        }
    }
}

/// Every role that the checker recognizes: a field of a type's parameters
/// whose message is one of these is a role, which each instance binds by a
/// reference, or by a list of them where the field is repeated. A role that
/// the library adds is a line here.
pub const ROLES: &[Role] = &[
    Role {
        message: "ledare.Net",
        binds: Binds::Net,
    },
    Role {
        message: "ledare.Source",
        binds: Binds::Element(ElementKind::VoltageSource),
    },
    Role {
        message: "ledare.Probe",
        binds: Binds::Probe,
    },
    Role {
        message: "ledare.Terminal",
        binds: Binds::Terminal,
    },
];

/// The role that a message of the full name `message` marks, if any.
pub fn role(message: &str) -> Option<&'static Role> {
    ROLES.iter().find(|role| role.message == message)
}
