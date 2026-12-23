// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! What a script's calls stated, as the words record it during the run, and
//! the declarations that it becomes after the module's checks.

use circuit_rust_proto::ledare::Port;
use declarations_rust_proto::ledare::procedural as proto;
use procedural_host::Place;

use crate::place::to_proto;
use crate::symbol::DeclaredSymbol;

/// A port that `ports` took.
#[derive(Clone, Debug)]
pub(crate) struct DeclaredPort {
    /// The port as the circuit holds it.
    pub port: Port,
    /// `no_connect = True`.
    pub no_connect: bool,
    /// The call of its word.
    pub place: Place,
}

/// A port group that `ports` took.
#[derive(Clone, Debug)]
pub(crate) struct DeclaredPortGroup {
    /// The port group's name.
    pub name: String,
    /// The call of `port_group`.
    pub place: Place,
}

/// A device or an instance.
#[derive(Clone, Debug)]
pub(crate) enum Body {
    Device(proto::Device),
    Instance(proto::Instance),
}

impl Body {
    /// Its connections, in its kind's order or its child's.
    pub fn connections(&self) -> &[proto::Connection] {
        match self {
            Body::Device(device) => &device.connections,
            Body::Instance(instance) => &instance.connections,
        }
    }
}

/// A part, as its word stated it.
#[derive(Clone, Debug)]
pub(crate) struct Part {
    pub name: String,
    pub place: Place,
    pub body: Body,
}

/// An intent, as its word stated it.
#[derive(Clone, Debug)]
pub(crate) struct Intent {
    /// Its word, `symmetric`.
    pub word: &'static str,
    pub place: Place,
    pub intent: proto::declared_intent::Intent,
}

/// What a port's, an intent's, a symbol's or a pin's word gave, which
/// `ports`, `intents`, `symbol` or `drawn` is to take.
#[derive(Clone, Debug)]
pub(crate) enum Gave {
    /// A port, by its name.
    Port(String),
    /// A port group, by its name.
    PortGroup(String),
    /// An intent, by its word.
    Intent(&'static str),
    /// A block symbol (`box`, `triangle`, `trapezoid` or `drawn`), by its word.
    Symbol(&'static str),
    /// A symbol pin (`pin`), to be passed to `drawn(pins = ...)`.
    Pin,
}

/// A value that a port's, an intent's, a symbol's or a pin's word gave: what
/// it is, where its word was called, and whether its consumer took it. A value
/// that nothing took is an error after the run (`checks::check`).
#[derive(Clone, Debug)]
pub(crate) struct Given {
    pub gave: Gave,
    pub place: Place,
    pub taken: bool,
}

/// What the script's calls stated, in their order.
#[derive(Debug, Default)]
pub(crate) struct Recorder {
    /// The ports that `ports` took, and its call; `None` until it is called.
    pub ports: Option<(Vec<DeclaredPort>, Place)>,
    /// The port groups that `ports` took, in declaration order.
    pub port_groups: Vec<DeclaredPortGroup>,
    /// The devices and instances, in the order of their calls.
    pub parts: Vec<Part>,
    /// The intents that `intents` took, in the list's order.
    pub intents: Vec<Intent>,
    /// The call of `intents`; `None` until it is called.
    pub intents_place: Option<Place>,
    /// The block symbol that `symbol` took, and its call; `None` until it is
    /// called. Never written into `Declarations`.
    pub symbol: Option<DeclaredSymbol>,
    /// The values that the ports', intents', symbols' and pins' words gave, in
    /// the order of their calls.
    pub given: Vec<Given>,
}

impl Recorder {
    /// Notes the value that a port's or an intent's word gives at `place`,
    /// and gives its index in `given`.
    pub fn give(&mut self, gave: Gave, place: &Place) -> usize {
        self.given.push(Given {
            gave,
            place: place.clone(),
            taken: false,
        });
        self.given.len() - 1
    }

    /// The part named `name`, if one is stated.
    pub fn part(&self, name: &str) -> Option<&Part> {
        self.parts.iter().find(|part| part.name == name)
    }

    /// The declarations of the module `module`, from the script `script`
    /// whose text is `text`.
    pub fn into_declarations(self, module: &str, script: &str, text: &str) -> proto::Declarations {
        let (ports, ports_place) = self.ports.unwrap_or_else(|| (Vec::new(), Place::end(text)));
        proto::Declarations {
            module: module.to_string(),
            script: script.to_string(),
            ports: ports
                .into_iter()
                .map(|port| proto::DeclaredPort {
                    port: buffa::MessageField::some(port.port),
                    no_connect: port.no_connect,
                    place: buffa::MessageField::some(to_proto(&port.place, text)),
                    ..Default::default()
                })
                .collect(),
            ports_place: buffa::MessageField::some(to_proto(&ports_place, text)),
            parts: self
                .parts
                .into_iter()
                .map(|part| proto::Part {
                    name: part.name,
                    place: buffa::MessageField::some(to_proto(&part.place, text)),
                    part: Some(match part.body {
                        Body::Device(device) => proto::part::Part::Device(Box::new(device)),
                        Body::Instance(instance) => proto::part::Part::Instance(Box::new(instance)),
                    }),
                    ..Default::default()
                })
                .collect(),
            intents: self
                .intents
                .into_iter()
                .map(|intent| proto::DeclaredIntent {
                    place: buffa::MessageField::some(to_proto(&intent.place, text)),
                    intent: Some(intent.intent),
                    ..Default::default()
                })
                .collect(),
            port_groups: self
                .port_groups
                .into_iter()
                .map(|group| proto::DeclaredPortGroup {
                    name: group.name,
                    place: buffa::MessageField::some(to_proto(&group.place, text)),
                    ..Default::default()
                })
                .collect(),
            ..Default::default()
        }
    }
}
