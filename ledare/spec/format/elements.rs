// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The values of a fixture's elements by their kind (format.proto's
//! `Element`): a switch's, which are its keywords (`Switch`), and a
//! controlled source's one, which it takes by position (`Controlled`); each
//! value's dimension, which the checker types and the runner evaluates in;
//! and every expression of an element, which the hooks' file keeps; stated
//! once, so that a value added later reaches each of them.

use buffa::{Inline, MessageField};

use crate::model::{Expression, Switch, element};
use crate::transient;

/// A value of a switch: its keyword, its dimension, and what it is, as a
/// message names it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SwitchValue {
    pub keyword: &'static str,
    pub dimension: &'static str,
    pub what: &'static str,
}

/// A switch's values, each a keyword, each written, none with a default
/// (proposals/done/fixture_switches.md, "What"), in its signature's order:
/// circuit.proto's `Switch`'s.
pub const SWITCH_VALUES: [SwitchValue; 4] = [
    SwitchValue {
        keyword: "on",
        dimension: "ohm",
        what: "on resistance",
    },
    SwitchValue {
        keyword: "off",
        dimension: "ohm",
        what: "off resistance",
    },
    SwitchValue {
        keyword: "threshold",
        dimension: "V",
        what: "threshold",
    },
    SwitchValue {
        keyword: "width",
        dimension: "V",
        what: "width",
    },
];

/// A value's field of an element, set or not.
pub type Written = MessageField<Expression, Inline<Expression>>;

/// A switch's values, each with its field, set or not, in
/// `SWITCH_VALUES`' order.
pub fn switch_values(switch: &Switch) -> [(SwitchValue, &Written); 4] {
    let [on, off, threshold, width] = SWITCH_VALUES;
    [
        (on, &switch.on),
        (off, &switch.off),
        (threshold, &switch.threshold),
        (width, &switch.width),
    ]
}

/// A vcvs's gain's dimension and what it is.
pub const GAIN: (&str, &str) = ("V/V", "gain");

/// A vccs's transconductance's dimension and what it is.
pub const TRANSCONDUCTANCE: (&str, &str) = ("S", "transconductance");

/// Each expression of an element of `kind` that is set, in the order of
/// its file: a source's (`transient::source_values`), a passive's or a
/// controlled source's value, and a switch's four.
pub fn element_values(kind: &element::Kind) -> Vec<&Expression> {
    match kind {
        element::Kind::VoltageSource(source) | element::Kind::CurrentSource(source) => {
            transient::source_values(source)
        }
        element::Kind::Resistor(passive)
        | element::Kind::Capacitor(passive)
        | element::Kind::Inductor(passive) => passive.value.as_option().into_iter().collect(),
        element::Kind::Vcvs(controlled) | element::Kind::Vccs(controlled) => {
            controlled.value.as_option().into_iter().collect()
        }
        element::Kind::Switch(switch) => switch_values(switch)
            .into_iter()
            .filter_map(|(_, value)| value.as_option())
            .collect(),
        element::Kind::Dut(_) | element::Kind::Driver(_) => Vec::new(),
    }
}
