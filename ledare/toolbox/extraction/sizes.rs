// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Each extracted passive's width and length in whole nanometres, and each
//! extracted diode's junction's area and perimeter in whole square
//! nanometres and nanometres, which the extraction writes on its typed result
//! (extraction.proto's `Device.size` and `Device.junction`) in its own unit
//! of length, so that a reader that matches an extracted passive or diode to
//! a schematic device, the block under test's places
//! (ledare/spec/dut/places/places.rs) and the symmetry check's drops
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

/// The names of the parameters of a PDK diode's cell's area and perimeter,
/// by its `DiodeSpice`, lower case.
#[derive(Clone, Debug, PartialEq, Eq)]
struct Junctions {
    area: String,
    perimeter: String,
}

/// The names of the area's and the perimeter's parameters of each PDK
/// diode's cell of `pdk`, by the cell's name.
fn junctions(pdk: &Pdk) -> HashMap<&str, Junctions> {
    (pdk.diode_classes.iter())
        .map(|diode| {
            (
                diode.cell.as_str(),
                Junctions {
                    area: diode.spice.area.to_ascii_lowercase(),
                    perimeter: diode.spice.perimeter.to_ascii_lowercase(),
                },
            )
        })
        .collect()
}

/// A length parameter's `value`, in the netlists' unit of length of
/// `length_unit_m` metres, a length above 0 (`unit`), in whole nanometres,
/// rounded half to even: None where it isn't a number of the grammar above
/// 0, or isn't at least 1 nm.
fn nanometres(value: &str, length_unit_m: f64) -> Option<i64> {
    whole(above_zero(value)? * length_unit_m * 1e9)
}

/// An area parameter's `value`, in the square of the netlists' unit of
/// length of `length_unit_m` metres, in whole square nanometres, rounded
/// half to even: None where it isn't a number of the grammar above 0, or
/// isn't at least 1 nm².
fn square_nanometres(value: &str, length_unit_m: f64) -> Option<i64> {
    whole(above_zero(value)? * length_unit_m * 1e9 * length_unit_m * 1e9)
}

/// `value` read as a parameter's number: None where it isn't a number of
/// the grammar, finite and above 0.
fn above_zero(value: &str) -> Option<f64> {
    let read = circuit_cards::number(value, 0).ok()?;
    (read.is_finite() && read > 0.0).then_some(read)
}

/// `scaled`, whole, rounded half to even: None where it isn't finite, at
/// least 1 and within an i64.
fn whole(scaled: f64) -> Option<i64> {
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

/// The junction of `device`, of a diode's cell whose parameters `names`
/// names, in the netlists' unit of length of `length_unit_m` metres: its
/// area's parameter's and its perimeter's, a parameter named twice the last.
/// None where its class names either parameter not, or its card gives no
/// area of at least 1 nm² or no perimeter of at least 1 nm.
fn junction_of(device: &Device, names: &Junctions, length_unit_m: f64) -> Option<Junction> {
    let mut parameters: HashMap<String, &str> = HashMap::new();
    for parameter in &device.parameters {
        parameters.insert(parameter.name.to_ascii_lowercase(), &parameter.value);
    }
    let given = |name: &str| (!name.is_empty()).then(|| parameters.get(name)).flatten();
    Some(Junction {
        area_nm2: square_nanometres(given(&names.area)?, length_unit_m)?,
        perimeter_nm: nanometres(given(&names.perimeter)?, length_unit_m)?,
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
/// of `pdk` given its size (`Device.size`), and each of a PDK diode's cell
/// its junction (`Device.junction`), its parameters read in the netlists'
/// unit of length, `length_unit_m` metres (`size_of`, `junction_of`); each
/// other device, and one whose parameters give none, without one.
///
/// # Errors
///
/// `unit`'s, of a unit of length that isn't one, sizing no device.
pub fn sized(extraction: &mut Extraction, pdk: &Pdk, length_unit_m: f64) -> Result<(), String> {
    let length_unit_m = unit(length_unit_m)?;
    let geometries = geometries(pdk);
    let junctions = junctions(pdk);
    for found in &mut extraction.cards {
        let Some(card::Element::Device(device)) = &mut found.element else {
            continue;
        };
        if let Some(names) = junctions.get(device.cell.as_str()) {
            device.junction = match junction_of(device, names, length_unit_m) {
                Some(junction) => MessageField::some(junction),
                None => MessageField::none(),
            };
            continue;
        }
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
