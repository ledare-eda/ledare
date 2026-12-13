// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Each extracted passive's width and length in whole nanometres, of its
//! parameters in the netlists' unit of length, and each extracted diode's
//! junction's area and perimeter in whole square nanometres and nanometres,
//! of Magic's records of its device (readers.rs's `diode_junctions`), which
//! the extraction writes on its typed result (extraction.proto's
//! `Device.size` and `Device.junction`), so that a reader that matches an
//! extracted passive or diode to a schematic device, the block under test's
//! places (ledare/spec/dut/places/places.rs) and the symmetry check's drops
//! (ledare/signoff/symmetry/allocation.rs), reads no setting of the
//! simulator's (decisions/netlists_and_simulation.md, "Code that reads an
//! extracted netlist reads its typed result, ...").

use std::collections::HashMap;

use buffa::MessageField;
use extraction_rust_proto::ledare::Extraction;
use extraction_rust_proto::ledare::extraction::{Device, Junction, Size, card};
use pdk_rust_proto::ledare::Pdk;

#[cfg(test)]
#[path = "sizes_tests.rs"]
mod tests;

/// How a PDK resistor's or capacitor's card gives its size: its class's
/// parameters of its width and its length, by `SpiceGeometry`, lower case,
/// and a resistor's fixed width, in nm, where the card gives none.
#[derive(Clone, Debug, PartialEq, Eq)]
struct Geometry {
    width: String,
    length: String,
    fixed_width_nm: i64,
}

/// The geometry of each PDK resistor's and capacitor's cell of `pdk`, by the
/// cell's name, a capacitor's extracted cell's too.
fn geometries(pdk: &Pdk) -> HashMap<&str, Geometry> {
    let mut found = HashMap::new();
    for resistor in &pdk.resistor_classes {
        found.insert(
            resistor.cell.as_str(),
            Geometry {
                width: resistor.spice.width.to_ascii_lowercase(),
                length: resistor.spice.length.to_ascii_lowercase(),
                fixed_width_nm: resistor.fixed_width_nm,
            },
        );
    }
    for capacitor in &pdk.capacitor_classes {
        let geometry = Geometry {
            width: capacitor.spice.width.to_ascii_lowercase(),
            length: capacitor.spice.length.to_ascii_lowercase(),
            fixed_width_nm: 0,
        };
        if !capacitor.extracted_cell.is_empty() {
            found.insert(capacitor.extracted_cell.as_str(), geometry.clone());
        }
        found.insert(capacitor.cell.as_str(), geometry);
    }
    found
}

/// A length parameter's `value`, in the netlists' unit of length of
/// `length_unit_m` metres, a length above 0 (`unit`), in whole nanometres,
/// rounded half to even: None where it isn't a number of the grammar above
/// 0, or isn't at least 1 nm.
fn nanometres(value: &str, length_unit_m: f64) -> Option<i64> {
    let read = circuit_cards::number(value, 0).ok()?;
    if !(read.is_finite() && read > 0.0) {
        return None;
    }
    let scaled = read * length_unit_m * 1e9;
    if !scaled.is_finite() {
        return None;
    }
    let rounded = scaled.round_ties_even();
    // `i64::MAX as f64` is 2^63, past every i64.
    if rounded < 1.0 || rounded >= i64::MAX as f64 {
        return None;
    }
    Some(rounded as i64)
}

/// The size of `device`, of a cell of `geometry`, in the netlists' unit of
/// length of `length_unit_m` metres: its width parameter's, or its class's
/// fixed width where its class names no width parameter, and its length
/// parameter's; a parameter named twice the last, as a card's reader takes
/// it. None where its class names no length parameter, nor a width
/// parameter or a fixed width, or its card gives either as no length of at
/// least 1 nm.
fn size_of(device: &Device, geometry: &Geometry, length_unit_m: f64) -> Option<Size> {
    let mut parameters: HashMap<String, &str> = HashMap::new();
    for parameter in &device.parameters {
        parameters.insert(parameter.name.to_ascii_lowercase(), &parameter.value);
    }
    let given = |name: &str| -> Option<i64> {
        if name.is_empty() {
            return None;
        }
        nanometres(parameters.get(name)?, length_unit_m)
    };
    let length_nm = given(&geometry.length)?;
    let width_nm = if geometry.width.is_empty() {
        (geometry.fixed_width_nm > 0).then_some(geometry.fixed_width_nm)?
    } else {
        given(&geometry.width)?
    };
    Some(Size {
        width_nm,
        length_nm,
        ..Default::default()
    })
}

/// `length_unit_m`, the netlists' unit of length in metres, where it is
/// one: finite and above 0.
///
/// # Errors
///
/// The words of a unit that isn't, which would give no size or a size of
/// another sign than the parameters'.
pub fn unit(length_unit_m: f64) -> Result<f64, String> {
    if length_unit_m.is_finite() && length_unit_m > 0.0 {
        Ok(length_unit_m)
    } else {
        Err(format!(
            "the netlists' unit of length is {length_unit_m} m, where it is a length above 0"
        ))
    }
}

/// `extraction` with each device of a PDK resistor's or capacitor's cell
/// of `pdk` given its size (`Device.size`), its parameters read in the
/// netlists' unit of length, `length_unit_m` metres (`size_of`); each other
/// device, and one whose parameters give no size, without one.
///
/// # Errors
///
/// `unit`'s, of a unit of length that isn't one, sizing no device.
pub fn sized(extraction: &mut Extraction, pdk: &Pdk, length_unit_m: f64) -> Result<(), String> {
    let length_unit_m = unit(length_unit_m)?;
    let geometries = geometries(pdk);
    for found in &mut extraction.cards {
        let Some(card::Element::Device(device)) = &mut found.element else {
            continue;
        };
        let Some(geometry) = geometries.get(device.cell.as_str()) else {
            continue;
        };
        device.size = match size_of(device, geometry, length_unit_m) {
            Some(size) => MessageField::some(size),
            None => MessageField::none(),
        };
    }
    Ok(())
}

/// `extraction` with each device card of `junctions`, by its name, given
/// its junction (`Device.junction`), its area in nm² and its perimeter in
/// nm, which the extraction reads of Magic's records of a PDK diode's device
/// (readers.rs's `diode_junctions`), exact on the grid, where its card's
/// parameters print them to six digits; each other device without one.
pub fn junctioned(extraction: &mut Extraction, junctions: &HashMap<String, (i64, i64)>) {
    for found in &mut extraction.cards {
        let Some(card::Element::Device(device)) = &mut found.element else {
            continue;
        };
        device.junction = match junctions.get(&found.name) {
            Some(&(area_nm2, perimeter_nm)) => MessageField::some(Junction {
                area_nm2,
                perimeter_nm,
                ..Default::default()
            }),
            None => MessageField::none(),
        };
    }
}
