//! The roles that the checker recognizes, and the elements of a fixture: in
//! one place, as a type's parameters name its roles by these messages' full
//! names (proposals/measurements.md, the user's decision 2), which the
//! library of types defines in ledare/spec/measurements.

/// The kinds of a fixture's elements, each with its word in a bench file and
/// its pins, in order.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ElementKind {
    /// The block under test, whose pins are its ports.
    Dut,
    VoltageSource,
    CurrentSource,
    Resistor,
    Capacitor,
    Inductor,
}

impl ElementKind {
    /// Every kind, in the order in which a message lists them.
    pub const ALL: [ElementKind; 6] = [
        ElementKind::Dut,
        ElementKind::VoltageSource,
        ElementKind::CurrentSource,
        ElementKind::Resistor,
        ElementKind::Capacitor,
        ElementKind::Inductor,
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
        }
    }

    /// Its pins, in order, but the block under test's, which are its ports.
    pub fn pins(self) -> &'static [&'static str] {
        match self {
            ElementKind::Dut => &[],
            ElementKind::VoltageSource | ElementKind::CurrentSource => &["p", "n"],
            ElementKind::Resistor | ElementKind::Capacitor | ElementKind::Inductor => &["a", "b"],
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
    /// A labelled net of the fixture's drawing.
    Net,
    /// An element of the fixture of this kind.
    Element(ElementKind),
    /// A net inside the block under test, by its path, the block's
    /// element's name and the net's, `DUT.tail`.
    Probe,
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
    /// What it binds to, as a message names it.
    pub fn what(&self) -> String {
        match self.binds {
            Binds::Net => "a net of the fixture's drawing, by its label".to_string(),
            Binds::Element(kind) => {
                format!("{} of the fixture, by its element's name", kind.what())
            }
            Binds::Probe => {
                "a net inside the block under test, by its path, as DUT.tail".to_string()
            }
        }
    }
}

/// Every role that the checker recognizes: a field of a type's parameters
/// whose message is one of these is a role, which each instance binds by a
/// string, or by a list of strings where the field is repeated. A role that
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
];

/// The role that a message of the full name `message` marks, if any.
pub fn role(message: &str) -> Option<&'static Role> {
    ROLES.iter().find(|role| role.message == message)
}
