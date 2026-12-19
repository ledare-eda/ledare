// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The port words, and the edges that a port's `edge` names.

use circuit_rust_proto::ledare::{Port, port};

use crate::keywords::{DefaultValue, Keyword};
use crate::names::Name;

/// A port's word: the port's direction and role, and whether it takes a
/// clock's complement. Each takes the port's name by position, and its
/// [`keywords`](PortWord::keywords).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PortWord {
    /// The word, `inp`.
    pub word: &'static str,
    /// The port's direction.
    pub direction: port::Direction,
    /// The port's role.
    pub role: port::Role,
    /// Whether it takes `complement`, a clock's other phase.
    pub complement: bool,
}

/// An input signal.
pub const INP: PortWord = PortWord {
    word: "inp",
    direction: port::Direction::INPUT,
    role: port::Role::SIGNAL,
    complement: false,
};

/// An output signal.
pub const OUT: PortWord = PortWord {
    word: "out",
    direction: port::Direction::OUTPUT,
    role: port::Role::SIGNAL,
    complement: false,
};

/// An inout signal.
pub const INOUT: PortWord = PortWord {
    word: "inout",
    direction: port::Direction::INOUT,
    role: port::Role::SIGNAL,
    complement: false,
};

/// An inout supply.
pub const SUPPLY: PortWord = PortWord {
    word: "supply",
    direction: port::Direction::INOUT,
    role: port::Role::SUPPLY,
    complement: false,
};

/// An inout ground.
pub const GROUND: PortWord = PortWord {
    word: "ground",
    direction: port::Direction::INOUT,
    role: port::Role::GROUND,
    complement: false,
};

/// An input bias.
pub const BIAS: PortWord = PortWord {
    word: "bias",
    direction: port::Direction::INPUT,
    role: port::Role::BIAS,
    complement: false,
};

/// An input clock, with its complement.
pub const CLOCK: PortWord = PortWord {
    word: "clock",
    direction: port::Direction::INPUT,
    role: port::Role::CLOCK,
    complement: true,
};

/// The port words, in the order of the guides' table.
pub const PORT_WORDS: [PortWord; 7] = [INP, OUT, INOUT, SUPPLY, GROUND, BIAS, CLOCK];

/// The word that groups ordered port declarations, `port_group(name, ports)`.
pub const PORT_GROUP: &str = "port_group";

/// A port word's keywords, but a clock's.
const KEYWORDS: &[Keyword] = &[
    Keyword::optional("edge", DefaultValue::Unset),
    Keyword::optional("no_connect", DefaultValue::Bool(false)),
];

/// A clock's keywords.
const CLOCK_KEYWORDS: &[Keyword] = &[
    Keyword::optional("edge", DefaultValue::Unset),
    Keyword::optional("complement", DefaultValue::Unset),
    Keyword::optional("no_connect", DefaultValue::Bool(false)),
];

impl PortWord {
    /// The port word `word`, if it is one.
    pub fn named(word: &str) -> Option<&'static PortWord> {
        PORT_WORDS.iter().find(|port| port.word == word)
    }

    /// Its keywords, in their order: `edge`, a clock's `complement`, and
    /// `no_connect`, which says that nothing in the module connects the
    /// port, and is the declared port's, not the circuit's.
    pub fn keywords(&self) -> &'static [Keyword] {
        if self.complement {
            CLOCK_KEYWORDS
        } else {
            KEYWORDS
        }
    }

    /// The port that it states, named `name`, at `edge` and with
    /// `complement`, each unset where a call leaves it out, `None`. A word
    /// that takes no complement is given none: its caller refuses the
    /// keyword.
    pub fn port(&self, name: Name, edge: Option<port::Edge>, complement: Option<Name>) -> Port {
        Port {
            name: name.into(),
            direction: self.direction.into(),
            role: self.role.into(),
            edge: edge.unwrap_or(port::Edge::EDGE_UNSPECIFIED).into(),
            complement: complement.map(String::from).unwrap_or_default(),
            ..Default::default()
        }
    }
}

/// The edges that a port's `edge` names, by their words.
pub const EDGES: [(&str, port::Edge); 4] = [
    ("top", port::Edge::TOP),
    ("bottom", port::Edge::BOTTOM),
    ("left", port::Edge::LEFT),
    ("right", port::Edge::RIGHT),
];

/// The edge that `word` names, if it names one.
pub fn edge_named(word: &str) -> Option<port::Edge> {
    EDGES
        .iter()
        .find(|(name, _)| *name == word)
        .map(|(_, edge)| *edge)
}

/// The word of `edge`, its name in lower case; none for an edge
/// unspecified, which a port leaves out.
pub fn edge_word(edge: port::Edge) -> Option<&'static str> {
    match edge {
        port::Edge::TOP => Some("top"),
        port::Edge::BOTTOM => Some("bottom"),
        port::Edge::LEFT => Some("left"),
        port::Edge::RIGHT => Some("right"),
        port::Edge::EDGE_UNSPECIFIED => None,
    }
}

#[cfg(test)]
#[path = "ports_tests.rs"]
mod tests;
