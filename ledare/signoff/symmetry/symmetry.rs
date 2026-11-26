//! The symmetry check in Rust (proposals/layout_in_rust.md, step 16h), of
//! the readings that its action gives it (symmetry_readings.proto): the
//! extracted netlist's cards (`cards`), the schematic's names in them
//! (`names`) and the nets' capacitances (`parasitics`), as mirror.py reads
//! them through ledare/layout's names.py and parasitics.py; the nets'
//! resistor networks, solved (`networks`), as mirror.py solves them; the
//! pairs' comparison (`compare`), the calibration (`calibration`) and the
//! matched groups' comparison (`groups`); and the report that the check's
//! program (symmetry_report.rs) writes of them (`report`).
//! Each refusal is Python's, by its class and its words (`Raised`).

pub mod calibration;
pub mod cards;
pub mod compare;
pub mod groups;
pub mod names;
pub mod networks;
pub mod parasitics;
pub mod report;

#[cfg(test)]
#[path = "symmetry_tests.rs"]
mod tests;

/// An error as the Python raised it: its class, by the name that a
/// traceback gives it, and its words.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Raised {
    pub class: String,
    pub words: String,
}

impl Raised {
    pub fn new(class: &str, words: impl Into<String>) -> Raised {
        Raised {
            class: class.to_owned(),
            words: words.into(),
        }
    }
}
