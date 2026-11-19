//! What a script's calls stated, as the words record it during the run, and
//! the declarations that it becomes after the module's checks.

use circuit_rust_proto::ledare::Port;
use declarations_rust_proto::ledare::procedural as proto;

use crate::place::Place;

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

/// A device or an instance.
#[derive(Clone, Debug)]
pub(crate) enum Body {
    Device(proto::Device),
    Instance(proto::Instance),
}

impl Body {
    /// Its pins, in its kind's order or its child's.
    pub fn pins(&self) -> &[proto::Pin] {
        match self {
            Body::Device(device) => &device.pins,
            Body::Instance(instance) => &instance.pins,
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
    pub place: Place,
    pub intent: proto::declared_intent::Intent,
}

/// What the script's calls stated, in their order.
#[derive(Debug, Default)]
pub(crate) struct Recorder {
    /// The ports that `ports` took, and its call; `None` until it is called.
    pub ports: Option<(Vec<DeclaredPort>, Place)>,
    /// The devices and instances, in the order of their calls.
    pub parts: Vec<Part>,
    /// The intents, in the order of their calls.
    pub intents: Vec<Intent>,
}

impl Recorder {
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
                    place: buffa::MessageField::some(port.place.to_proto(text)),
                    ..Default::default()
                })
                .collect(),
            ports_place: buffa::MessageField::some(ports_place.to_proto(text)),
            parts: self
                .parts
                .into_iter()
                .map(|part| proto::Part {
                    name: part.name,
                    place: buffa::MessageField::some(part.place.to_proto(text)),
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
                    place: buffa::MessageField::some(intent.place.to_proto(text)),
                    intent: Some(intent.intent),
                    ..Default::default()
                })
                .collect(),
            ..Default::default()
        }
    }
}
