// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! What a simulation's capture of its operating point holds, as its readers
//! name it (docs/simulations.md, "What every simulation keeps of its
//! operating point"): the join of its plot's vectors and of its listing's
//! cards to the block's schematic, by the simulation's bindings in its
//! stage's index ([`Join`]); and the unit of each quantity that a listing
//! can hold ([`LISTED`], [`unit`]).
//!
//! The crate `sim_capture`, which the verification view's Schematic tab
//! (ledare/view/spec/op.rs) and a look's tables of the bias point
//! (ledare/spec/look) both read (proposals/done/looks.md, step 6; "How the code
//! is laid out"). It names no page's key of a net or a source, which are
//! the view's, and no table's column, which are the look's.
//!
//! A listed device is of a card, by its path in Ledare's names, and of the
//! piece of it that a PDK's cell builds; the simulation's bindings give each
//! card inside the block under test the schematic device that it is
//! (`Bindings.parts`): before layout the schematic's own element, after
//! layout an extraction's card, which the block under test's places and
//! units name the schematic device of. A device inside a child block's
//! instance counts toward the instance at the block's level, and is known by
//! its path too, `X1/MN`, the instance's name, a slash and the child's
//! device.

use std::collections::HashMap;

use index_rust_proto::ledare::sim::Bindings;

/// A quantity that a capture's listing can hold: the listing's word for it
/// and its unit, of Ledare's registry (`ledare/quantity`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Quantity {
    pub word: &'static str,
    pub unit: &'static str,
}

/// A device's current: a MOSFET's drain current or a diode's current.
pub const ID: Quantity = Quantity {
    word: "id",
    unit: "A",
};
/// A MOSFET's gate, drain and bulk voltages, each less its source's.
pub const VGS: Quantity = Quantity {
    word: "vgs",
    unit: "V",
};
pub const VDS: Quantity = Quantity {
    word: "vds",
    unit: "V",
};
pub const VBS: Quantity = Quantity {
    word: "vbs",
    unit: "V",
};
/// A MOSFET's threshold and saturation voltages.
pub const VTH: Quantity = Quantity {
    word: "vth",
    unit: "V",
};
pub const VDSAT: Quantity = Quantity {
    word: "vdsat",
    unit: "V",
};
/// A MOSFET's transconductances, of its gate, its drain and its bulk.
pub const GM: Quantity = Quantity {
    word: "gm",
    unit: "S",
};
pub const GDS: Quantity = Quantity {
    word: "gds",
    unit: "S",
};
pub const GMBS: Quantity = Quantity {
    word: "gmbs",
    unit: "S",
};
/// A MOSFET's capacitances, of its gate and between its gate and its source
/// and its drain.
pub const CGG: Quantity = Quantity {
    word: "cgg",
    unit: "F",
};
pub const CGS: Quantity = Quantity {
    word: "cgs",
    unit: "F",
};
pub const CGD: Quantity = Quantity {
    word: "cgd",
    unit: "F",
};
/// A diode's voltage, conductance and capacitance.
pub const VD: Quantity = Quantity {
    word: "vd",
    unit: "V",
};
pub const GD: Quantity = Quantity {
    word: "gd",
    unit: "S",
};
pub const CD: Quantity = Quantity {
    word: "cd",
    unit: "F",
};
/// A source's, a controlled source's or an inductor's current, and a
/// source's or a controlled source's voltage.
pub const I: Quantity = Quantity {
    word: "i",
    unit: "A",
};
pub const V: Quantity = Quantity {
    word: "v",
    unit: "V",
};

/// Every quantity that a capture's listing can hold, each word once, in the
/// order in which the guide lists them: a MOSFET's, a diode's, and a
/// source's or an inductor's (docs/simulations.md, "What every simulation
/// keeps of its operating point").
pub const LISTED: [Quantity; 17] = [
    ID, VGS, VDS, VBS, VTH, VDSAT, GM, GDS, GMBS, CGG, CGS, CGD, VD, GD, CD, I, V,
];

/// The unit of the listed quantity `word`; none of a word that no listing
/// holds.
pub fn unit(word: &str) -> Option<&'static str> {
    LISTED
        .iter()
        .find(|quantity| quantity.word == word)
        .map(|quantity| quantity.unit)
}

/// Which schematic device each card that a simulation's capture lists is,
/// and which net or voltage source each vector of its capture is, of its
/// bindings: each card by its path, the schematic device's names, the DUT's
/// instance first (`Bindings.parts`), the instance's component in the paths
/// of a card that names the fixture's element; each net of the testbench's
/// own and inside the DUT's instance, by its label, its binding's name, the
/// testbench's own net's alone and one inside the DUT's its element's first
/// (`Bindings.nets`, `Bindings.part_nets`); and each of the testbench's
/// voltage sources, by its label, its name.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Join {
    /// The DUT's instance's component in its cards' paths, as the bindings
    /// give them: `DUT`, or `XDUT` where another card of the testbench
    /// claims `DUT` (sim_names' `card_components`), which no comparison
    /// with the schematic's name finds.
    inside: Option<String>,
    parts: HashMap<Vec<String>, Vec<String>>,
    nets: HashMap<String, Vec<String>>,
    sources: HashMap<String, String>,
    /// The label of each net and voltage source, by its binding's name, the
    /// first of a name.
    net_labels: HashMap<Vec<String>, String>,
    source_labels: HashMap<String, String>,
}

impl Join {
    /// The join of `bindings`, of a fixture whose block under test is its
    /// element `dut`; or why a binding doesn't make a label.
    pub fn of(bindings: &Bindings, dut: &str) -> Result<Join, String> {
        let label = |quantity: &str, path: &[String]| {
            sim_label::label(quantity, path).map_err(|error| error.to_string())
        };
        let mut found = Join::default();
        for bound in &bindings.parts {
            // The DUT's instance's component, of a card that the fixture
            // names inside its element `dut`, whatever other instance of
            // the testbench's, a driver's, sorts before it.
            if found.inside.is_none() && bound.name.first().is_some_and(|first| first == dut) {
                found.inside = bound.path.first().cloned();
            }
            found.parts.insert(bound.path.clone(), bound.name.clone());
        }
        for bound in bindings.nets.iter().chain(&bindings.part_nets) {
            // The testbench's own net, or one inside the DUT's instance:
            // none of another instance's, a driver's.
            let ours = match bound.name.as_slice() {
                [_] => true,
                [instance, _, ..] => instance == dut,
                [] => false,
            };
            if ours {
                let labelled = label("voltage", &bound.path)?;
                found
                    .net_labels
                    .entry(bound.name.clone())
                    .or_insert_with(|| labelled.clone());
                found.nets.insert(labelled, bound.name.clone());
            }
        }
        for bound in &bindings.sources {
            if let [name] = bound.name.as_slice() {
                let labelled = label("current", &bound.path)?;
                found
                    .source_labels
                    .entry(name.clone())
                    .or_insert_with(|| labelled.clone());
                found.sources.insert(labelled, name.clone());
            }
        }
        Ok(found)
    }

    /// The name of the net whose voltage the capture's vector `label` is,
    /// as its binding gives it: `["out"]` of the testbench's own,
    /// `["DUT", "X1", "mid"]` of one inside the DUT's instance; none of a
    /// vector of no such net.
    pub fn net(&self, label: &str) -> Option<&[String]> {
        self.nets.get(label).map(Vec::as_slice)
    }

    /// The name of the testbench's voltage source whose current the
    /// capture's vector `label` is; none of a vector of no such source.
    pub fn source(&self, label: &str) -> Option<&str> {
        self.sources.get(label).map(String::as_str)
    }

    /// The label of the capture's vector of the voltage of the net `name`,
    /// as its binding names it; none of a net that no binding names.
    pub fn net_label(&self, name: &[String]) -> Option<&str> {
        self.net_labels.get(name).map(String::as_str)
    }

    /// The label of the capture's vector of the current of the testbench's
    /// voltage source `name`; none of a source that no binding names.
    pub fn source_label(&self, name: &str) -> Option<&str> {
        self.source_labels.get(name).map(String::as_str)
    }

    /// The schematic device of the top schematic that the listed card
    /// `card` is, and whether it is the block's own device, not one inside
    /// a child block's instance; none of a card outside the DUT's instance,
    /// as the bindings' paths place it, `Err` of a card that no binding
    /// names.
    #[allow(clippy::result_unit_err)]
    pub fn part_of(&self, card: &[String]) -> Option<Result<(&str, bool), ()>> {
        if card.first() != self.inside.as_ref() {
            return None;
        }
        match self.parts.get(card).map(Vec::as_slice) {
            Some([_, own]) => Some(Ok((own.as_str(), true))),
            Some([_, instance, _, ..]) => Some(Ok((instance.as_str(), false))),
            _ => Some(Err(())),
        }
    }

    /// The path of the device inside a child block's instance that the
    /// listed card `card` is, `X1/MN`, the instance's name, a slash, the
    /// child's device's, and deeper alike; none of a card of the block's own
    /// or of no binding.
    pub fn nested_of(&self, card: &[String]) -> Option<String> {
        match self.parts.get(card).map(Vec::as_slice)? {
            [_, rest @ ..] if rest.len() > 1 => Some(rest.join("/")),
            _ => None,
        }
    }

    /// The schematic path inside the block under test of the device that
    /// the listed card `card` is, `M1` of the block's own and `X1/MN` of
    /// one inside a child block's instance, as the layout's annotation
    /// places it after layout; none of a card outside the DUT's instance or
    /// of no binding.
    pub fn device_of(&self, card: &[String]) -> Option<String> {
        match self.part_of(card)? {
            Ok((own, true)) => Some(own.to_string()),
            Ok((_, false)) => self.nested_of(card),
            Err(()) => None,
        }
    }
}

#[cfg(test)]
#[path = "capture_tests.rs"]
mod tests;
