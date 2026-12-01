// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! A PDK's device classes in Rust, the crate `pdk_classes`: pdk.py's `Pdk`
//! and its classes, which make a device of a size that they check, and
//! parts.py's PDK parts, which the classes give as circuit.proto's
//! `Device.kind`, its nets empty, for `circuit::devices::placed` to place
//! (proposals/done/procedural_schematics.md, "What moves"). Each method checks
//! in pdk.py's order and fails at the first check that fails, with the
//! Python's `PdkError` in its words, so that a script's error reads as a
//! drawing's; the circuit parity test (ledare/circuit/parity) holds them
//! to the Python's.
//!
//! Sizes are ints of nm, as a script's declarations hold them; a MOSFET's
//! width is its whole width, an `i128`, as Python's ints are unbounded and
//! a device's width made again from its fingers passes 64 bits. Not moved:
//! a class's `nominal_supply`, `min_length_nm` and `min_width_nm`, `load`,
//! the PDK's roots, `IN_DESCRIPTOR`, and parts.py's ideal parts and
//! sources.

#![deny(missing_docs)]

use std::fmt;

use circuit_rust_proto::ledare::{Mosfet, PdkCapacitor, PdkDiode, PdkResistor, Polarity, device};
use pdk_rust_proto::ledare as descriptors;

/// A request that the PDK cannot satisfy, as a device below its least size:
/// Python's `PdkError`, in its words.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PdkError(pub String);

impl fmt::Display for PdkError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for PdkError {}

/// A PDK variant, as a block's schematic sees it: its descriptor.
#[derive(Clone, Debug)]
pub struct Pdk {
    descriptor: descriptors::Pdk,
}

impl Pdk {
    /// The PDK of `descriptor`. Refuses a grid of 0 nm, which no PDK's is,
    /// on which the Python would divide by 0 at its first check of a size.
    pub fn new(descriptor: descriptors::Pdk) -> Result<Pdk, PdkError> {
        if descriptor.grid_nm == 0 {
            return Err(PdkError(format!(
                "{} has a grid of 0 nm, on which no size is",
                descriptor.name
            )));
        }
        Ok(Pdk { descriptor })
    }

    /// The PDK's name: "sky130A".
    pub fn name(&self) -> &str {
        &self.descriptor.name
    }

    /// The PDK's descriptor.
    pub fn descriptor(&self) -> &descriptors::Pdk {
        &self.descriptor
    }

    /// The MOSFETs of the class `name`, e.g. "core": the first of that name.
    pub fn device_class(&self, name: &str) -> Result<DeviceClass<'_>, PdkError> {
        let classes = &self.descriptor.device_classes;
        match classes.iter().find(|class| class.name == name) {
            Some(descriptor) => Ok(DeviceClass {
                pdk: self,
                descriptor,
            }),
            None => Err(PdkError(format!(
                "{} has no device class {} (it has: {})",
                self.name(),
                ledare_literals::quoted(name),
                names(classes.iter().map(|class| class.name.as_str()))
            ))),
        }
    }

    /// The resistors of the class `name`: the first of that name.
    pub fn resistor_class(&self, name: &str) -> Result<ResistorClass<'_>, PdkError> {
        let classes = &self.descriptor.resistor_classes;
        match classes.iter().find(|class| class.name == name) {
            Some(descriptor) => Ok(ResistorClass {
                pdk: self,
                descriptor,
            }),
            None => Err(self.no_class(
                "resistor",
                name,
                classes.iter().map(|class| class.name.as_str()),
            )),
        }
    }

    /// The capacitors of the class `name`: the first of that name.
    pub fn capacitor_class(&self, name: &str) -> Result<CapacitorClass<'_>, PdkError> {
        let classes = &self.descriptor.capacitor_classes;
        match classes.iter().find(|class| class.name == name) {
            Some(descriptor) => Ok(CapacitorClass {
                pdk: self,
                descriptor,
            }),
            None => Err(self.no_class(
                "capacitor",
                name,
                classes.iter().map(|class| class.name.as_str()),
            )),
        }
    }

    /// The diodes of the class `name`: the first of that name.
    pub fn diode_class(&self, name: &str) -> Result<DiodeClass<'_>, PdkError> {
        let classes = &self.descriptor.diode_classes;
        match classes.iter().find(|class| class.name == name) {
            Some(descriptor) => Ok(DiodeClass {
                pdk: self,
                descriptor,
            }),
            None => Err(self.no_class(
                "diode",
                name,
                classes.iter().map(|class| class.name.as_str()),
            )),
        }
    }

    /// That the PDK has no passive's class `name` of `kind`, and those
    /// that it has.
    fn no_class<'a>(
        &self,
        kind: &str,
        name: &str,
        available: impl Iterator<Item = &'a str>,
    ) -> PdkError {
        PdkError(format!(
            "{} has no {kind} class {} ({})",
            self.name(),
            ledare_literals::quoted(name),
            names(available)
        ))
    }

    /// That `value_nm`, `what`'s, is on the PDK's grid: Python's
    /// `check_on_grid`.
    fn check_on_grid(&self, what: &str, value_nm: i128) -> Result<(), PdkError> {
        // Whether a value is a multiple of the grid is the same of its
        // magnitude, of which Rust's `%` never overflows, where `i128::MIN
        // % -1` would: of any grid but 0, which `new` refuses, the
        // remainder is 0 where Python's is. The words keep the grid's sign.
        let grid = i128::from(self.descriptor.grid_nm).abs();
        if value_nm % grid != 0 {
            return Err(PdkError(format!(
                "{what} of {value_nm} nm is not on the {} nm grid of {}",
                self.descriptor.grid_nm,
                self.name()
            )));
        }
        Ok(())
    }
}

/// `names` joined by ", ", as the Python's errors list a PDK's classes.
fn names<'a>(names: impl Iterator<Item = &'a str>) -> String {
    names.collect::<Vec<_>>().join(", ")
}

/// A MOSFET's size as a block states it: its whole width, which its
/// fingers split, its length, in nm, and its fingers and multiplier.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct MosfetSize {
    /// The whole width of its fingers, in nm.
    pub width_nm: i128,
    /// Its length, in nm.
    pub length_nm: i64,
    /// Its fingers, at least 1.
    pub fingers: i32,
    /// Its parallel devices, at least 1.
    pub multiplier: i32,
}

/// MOSFETs that share an oxide and voltage rating: Python's `DeviceClass`.
#[derive(Clone, Copy, Debug)]
pub struct DeviceClass<'a> {
    pdk: &'a Pdk,
    descriptor: &'a descriptors::DeviceClass,
}

impl DeviceClass<'_> {
    /// The class's name: "core".
    pub fn name(&self) -> &str {
        &self.descriptor.name
    }

    /// An NMOS transistor of `size`, its width split into its fingers.
    pub fn nmos(&self, size: MosfetSize) -> Result<device::Kind, PdkError> {
        self.mosfet(&self.descriptor.nmos, Polarity::NMOS, size)
    }

    /// A PMOS transistor of `size`, its width split into its fingers.
    pub fn pmos(&self, size: MosfetSize) -> Result<device::Kind, PdkError> {
        self.mosfet(&self.descriptor.pmos, Polarity::PMOS, size)
    }

    /// A transistor of `cell` and `polarity`: Python's `_mosfet`.
    fn mosfet(
        &self,
        cell: &descriptors::MosfetCell,
        polarity: Polarity,
        size: MosfetSize,
    ) -> Result<device::Kind, PdkError> {
        let MosfetSize {
            width_nm,
            length_nm,
            fingers,
            multiplier,
        } = size;
        if fingers < 1 || multiplier < 1 {
            return Err(PdkError(
                "fingers and multiplier must be at least 1".to_string(),
            ));
        }
        let count = i128::from(fingers);
        if width_nm.rem_euclid(count) != 0 {
            return Err(PdkError(format!(
                "width {width_nm} nm cannot be split into {fingers} fingers"
            )));
        }
        let finger_nm = width_nm.div_euclid(count);
        self.pdk
            .check_on_grid(&format!("{} finger width", cell.cell), finger_nm)?;
        self.pdk
            .check_on_grid(&format!("{} length", cell.cell), length_nm.into())?;
        if length_nm < cell.min_length_nm {
            return Err(PdkError(format!(
                "{} length {length_nm} nm is below the minimum {} nm",
                cell.cell, cell.min_length_nm
            )));
        }
        if finger_nm < cell.min_finger_width_nm.into() {
            return Err(PdkError(format!(
                "{} finger width {finger_nm} nm is below the minimum {} nm",
                cell.cell, cell.min_finger_width_nm
            )));
        }
        if cell.max_finger_width_nm != 0 && finger_nm > cell.max_finger_width_nm.into() {
            return Err(PdkError(format!(
                "{} finger width {finger_nm} nm is above the maximum {} nm; use more fingers",
                cell.cell, cell.max_finger_width_nm
            )));
        }
        // A finger of a width past 64 bits, which no caller gives: the
        // declarations' width is an i64's, and a device made again has
        // its own finger width.
        let finger_width_nm = i64::try_from(finger_nm).map_err(|_| {
            PdkError(format!(
                "{} finger width {finger_nm} nm is past 64 bits",
                cell.cell
            ))
        })?;
        Ok(Mosfet {
            cell: cell.cell.clone(),
            device_class: self.descriptor.name.clone(),
            polarity: polarity.into(),
            finger_width_nm,
            length_nm,
            fingers,
            multiplier,
            ..Default::default()
        }
        .into())
    }
}

/// A PDK's resistors of one class: Python's `ResistorClass`.
#[derive(Clone, Copy, Debug)]
pub struct ResistorClass<'a> {
    pdk: &'a Pdk,
    descriptor: &'a descriptors::ResistorClass,
}

impl ResistorClass<'_> {
    /// A resistor `length_nm` long and `width_nm` wide, or of its class's
    /// width for `None`, its fixed width where it has one and else its
    /// least, with pins a, b and body.
    pub fn resistor(
        &self,
        length_nm: i64,
        width_nm: Option<i64>,
        multiplier: i32,
    ) -> Result<device::Kind, PdkError> {
        let d = self.descriptor;
        let width_nm = width_nm.unwrap_or(if d.fixed_width_nm != 0 {
            d.fixed_width_nm
        } else {
            d.min_width_nm
        });
        if d.fixed_width_nm != 0 && width_nm != d.fixed_width_nm {
            return Err(PdkError(format!(
                "{} must be {} nm wide",
                d.cell, d.fixed_width_nm
            )));
        }
        if width_nm < d.min_width_nm || length_nm < d.min_length_nm {
            return Err(PdkError(format!(
                "{} must be at least {} nm wide and {} nm long",
                d.cell, d.min_width_nm, d.min_length_nm
            )));
        }
        self.pdk
            .check_on_grid(&format!("{} width", d.cell), width_nm.into())?;
        self.pdk
            .check_on_grid(&format!("{} length", d.cell), length_nm.into())?;
        Ok(PdkResistor {
            cell: d.cell.clone(),
            device_class: d.name.clone(),
            width_nm,
            length_nm,
            multiplier,
            ..Default::default()
        }
        .into())
    }
}

/// A PDK's capacitors of one class: Python's `CapacitorClass`.
#[derive(Clone, Copy, Debug)]
pub struct CapacitorClass<'a> {
    pdk: &'a Pdk,
    descriptor: &'a descriptors::CapacitorClass,
}

impl CapacitorClass<'_> {
    /// A capacitor `width_nm` by `length_nm`, with pins a and b.
    pub fn capacitor(
        &self,
        width_nm: i64,
        length_nm: i64,
        multiplier: i32,
    ) -> Result<device::Kind, PdkError> {
        let d = self.descriptor;
        if width_nm < d.min_width_nm || length_nm < d.min_length_nm {
            return Err(PdkError(format!(
                "{} must be at least {} by {} nm",
                d.cell, d.min_width_nm, d.min_length_nm
            )));
        }
        // An int against a float, `max_aspect_ratio * min(w, l)`, which
        // Python computes as floats and compares exactly; a ratio of NaN
        // is true, as Python's `if` reads it.
        if d.max_aspect_ratio != 0.0
            && exceeds(
                width_nm.max(length_nm),
                d.max_aspect_ratio * width_nm.min(length_nm) as f64,
            )
        {
            return Err(PdkError(format!(
                "{} must have aspect ratio at most {}",
                d.cell,
                python_format::format_g(d.max_aspect_ratio)
            )));
        }
        self.pdk
            .check_on_grid(&format!("{} width", d.cell), width_nm.into())?;
        self.pdk
            .check_on_grid(&format!("{} length", d.cell), length_nm.into())?;
        Ok(PdkCapacitor {
            cell: d.cell.clone(),
            device_class: d.name.clone(),
            width_nm,
            length_nm,
            multiplier,
            ..Default::default()
        }
        .into())
    }
}

/// Whether the int `value` is greater than the float `bound`, exactly, as
/// Python compares an int with a float: never than NaN.
fn exceeds(value: i64, bound: f64) -> bool {
    // 2^63, past every i64, as a float exactly.
    const PAST: f64 = 9_223_372_036_854_775_808.0;
    if bound.is_nan() || bound >= PAST {
        return false;
    }
    if bound < -PAST {
        return true;
    }
    // An int is greater than a float where it is greater than the float's
    // floor, which is in i64's range here, so converts exactly.
    value > bound.floor() as i64
}

/// A PDK's junction diodes of one class: Python's `DiodeClass`.
#[derive(Clone, Copy, Debug)]
pub struct DiodeClass<'a> {
    pdk: &'a Pdk,
    descriptor: &'a descriptors::DiodeClass,
}

impl DiodeClass<'_> {
    /// A diode with pins a, its anode, and c, its cathode, its diffusion
    /// `width_nm` by `length_nm`.
    pub fn diode(&self, width_nm: i64, length_nm: i64) -> Result<device::Kind, PdkError> {
        let d = self.descriptor;
        if width_nm < d.min_width_nm || length_nm < d.min_length_nm {
            return Err(PdkError(format!(
                "{} must be at least {} by {} nm",
                d.cell, d.min_width_nm, d.min_length_nm
            )));
        }
        self.pdk
            .check_on_grid(&format!("{} width", d.cell), width_nm.into())?;
        self.pdk
            .check_on_grid(&format!("{} length", d.cell), length_nm.into())?;
        Ok(PdkDiode {
            cell: d.cell.clone(),
            device_class: d.name.clone(),
            width_nm,
            length_nm,
            ..Default::default()
        }
        .into())
    }
}

#[cfg(test)]
#[path = "pdk_classes_tests.rs"]
mod tests;
