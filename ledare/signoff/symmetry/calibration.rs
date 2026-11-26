//! The symmetry check's calibration, as its readings record it and
//! symmetry_readings.py reduces it (`Calibration`, `operating_of`,
//! `units_of`, `drops_unchecked`): the operating point at which the drops
//! of matched groups are compared, each MOSFET unit's spread looked up by
//! its serialization and its current, and each passive unit's by its
//! device's serialization.
//!
//! A unit is looked up by its bytes, as Python's dict looked it up by
//! `SerializeToString(deterministic=True)`'s: buffa's encoding of the same
//! message, whose fields it writes in their numbers' order as upb's
//! deterministic serialization does. Neither `Mosfet` nor `Device` holds a
//! map, whose entries a deterministic serialization sorts, nor a float,
//! whose -0.0 and NaN would tell bytes from values apart; a test holds the
//! bytes to Python's. A sigma's current is a float key, found where it
//! equals the asked one, as Python's tuple compared it: -0.0 finds 0.0, and
//! NaN finds nothing.

use std::collections::HashMap;

use buffa::Message;
use circuit_rust_proto::ledare::{Device, Mosfet};
use symmetry_readings_rust_proto::ledare::SymmetryReadings;
use symmetry_readings_rust_proto::ledare::symmetry_readings::Terminals;

use crate::Raised;

/// Why the drops go unchecked without an operating point (mirror.py's).
pub const NO_SPEC: &str = "the block has no spec, which would declare its DC states";
pub const UNMEASURED: &str = "the block's spec declares DC states, but none was measured";

/// Why the drops of a block's matched groups go unchecked where no
/// operating point was measured (`drops_unchecked`): the block has no spec,
/// its spec refuses DC states for `no_operating_point`, or it declares
/// them and none was measured.
pub fn drops_unchecked(spec: bool, no_operating_point: Option<&str>) -> String {
    match (spec, no_operating_point) {
        (false, _) => NO_SPEC.to_string(),
        (true, None) => UNMEASURED.to_string(),
        (true, Some(reason)) => format!("the block's spec refuses DC states: {reason}"),
    }
}

/// What a group of resistors or capacitors is compared with: the random
/// spread of two of its units, a unit's value, and what the spread rests on
/// (`PassiveUnit`).
#[derive(Clone, Debug, PartialEq)]
pub struct PassiveUnit {
    pub spread: f64,
    pub value: f64,
    pub resting: String,
}

/// Each device's value at each of its terminals, by the device's name in
/// the flat netlist and the terminal's.
pub type ByTerminal = HashMap<String, HashMap<String, f64>>;

/// The operating point at which the drops are compared (`OperatingPoint`):
/// each terminal's current and voltage, and the units' spreads.
#[derive(Clone, Debug, Default)]
pub struct OperatingPoint {
    pub currents: ByTerminal,
    pub voltages: ByTerminal,
    sigmas: HashMap<(Vec<u8>, u64), f64>,
}

/// A current as a sigma's key holds it, which equals another where the
/// floats are equal: its bits, but 0.0's for -0.0, which equals 0.0; None
/// of NaN, which equals nothing.
fn current_key(amperes: f64) -> Option<u64> {
    if amperes.is_nan() {
        None
    } else if amperes == 0.0 {
        Some(0.0f64.to_bits())
    } else {
        Some(amperes.to_bits())
    }
}

impl OperatingPoint {
    /// An operating point of these currents and voltages, its units'
    /// spreads `sigmas`, each a unit's serialization, its current and its
    /// spread: kept as Python's dict built from them kept them, the last of
    /// two of equal keys, -0.0 and 0.0 among them, and none of a NaN
    /// current, which no lookup finds.
    pub fn new(
        currents: ByTerminal,
        voltages: ByTerminal,
        sigmas: Vec<(Vec<u8>, f64, f64)>,
    ) -> Self {
        let sigmas = sigmas
            .into_iter()
            .filter_map(|(unit, amperes, sigma)| Some(((unit, current_key(amperes)?), sigma)))
            .collect();
        OperatingPoint {
            currents,
            voltages,
            sigmas,
        }
    }

    /// The spread of two units' gate voltages, each `unit` carrying
    /// `amperes` (`unit_sigma`): a KeyError where the calibration has none,
    /// its words the key's repr, as Python's dict raised it.
    pub fn unit_sigma(&self, unit: &Mosfet, amperes: f64) -> Result<f64, Raised> {
        let key = unit.encode_to_vec();
        current_key(amperes)
            .and_then(|at| self.sigmas.get(&(key.clone(), at)).copied())
            .ok_or_else(|| {
                Raised::new(
                    "KeyError",
                    format!(
                        "({}, {})",
                        bytes_repr(&key),
                        python_format::float_repr(amperes)
                    ),
                )
            })
    }
}

/// The passive units' spreads, by their devices' serializations (`units_of`).
#[derive(Clone, Debug, Default)]
pub struct Units {
    units: HashMap<Vec<u8>, PassiveUnit>,
}

impl Units {
    /// The units `units`, the last of two for one device, as a dict built
    /// from them kept.
    pub fn new(units: Vec<(Vec<u8>, PassiveUnit)>) -> Self {
        Units {
            units: units.into_iter().collect(),
        }
    }

    /// The spread of two units of `unit`, a device: a ValueError where the
    /// calibration has none.
    pub fn of(&self, unit: &Device) -> Result<&PassiveUnit, Raised> {
        self.units.get(&unit.encode_to_vec()).ok_or_else(|| {
            Raised::new(
                "ValueError",
                format!("the calibration has no units of {}", unit.name),
            )
        })
    }
}

/// What the readings say of the calibration (`SymmetryReadings`' `operating`,
/// `units` and `without`).
#[derive(Clone, Debug, Default)]
pub struct Calibrated {
    /// The operating point, of the typical DC state; None where none was
    /// measured or nothing was calibrated.
    pub operating: Option<OperatingPoint>,
    /// The passive units' spreads; None where nothing was calibrated.
    pub units: Option<Units>,
    /// Why the drops go unchecked without an operating point.
    pub without: String,
}

/// Each device's values by terminal, as symmetry_readings.py's `_mapping`
/// zips them, strictly: a ValueError, in zip's words, where a device's
/// terminals and values differ in number. A device named twice keeps its
/// last, as a dict built from them did.
fn mapping(found: &[Terminals]) -> Result<ByTerminal, Raised> {
    let mut out = ByTerminal::new();
    for item in found {
        let (names, values) = (item.terminals.len(), item.values.len());
        if names != values {
            let words = if values < names { "shorter" } else { "longer" };
            return Err(Raised::new(
                "ValueError",
                format!("zip() argument 2 is {words} than argument 1"),
            ));
        }
        out.insert(
            item.device.clone(),
            item.terminals
                .iter()
                .cloned()
                .zip(item.values.iter().copied())
                .collect(),
        );
    }
    Ok(out)
}

/// The calibration that `readings` record, as the report reads it: its
/// operating point first, then the drops' reason, then its units, each
/// failing as Python's properties failed in that order.
pub fn calibrated(readings: &SymmetryReadings) -> Result<Calibrated, Raised> {
    let without = drops_unchecked(readings.spec, readings.no_operating_point.as_deref());
    if !readings.calibrated {
        return Ok(Calibrated {
            operating: None,
            units: None,
            without,
        });
    }
    let currents = mapping(&readings.currents)?;
    let voltages = mapping(&readings.voltages)?;
    let sigmas = readings
        .sigmas
        .iter()
        .map(|s| (s.unit.clone(), s.amperes, s.sigma))
        .collect();
    let units = readings
        .units
        .iter()
        .map(|u| {
            (
                u.device.clone(),
                PassiveUnit {
                    spread: u.spread,
                    value: u.value,
                    resting: u.resting.clone(),
                },
            )
        })
        .collect();
    let operating = readings
        .has_operating_point
        .then(|| OperatingPoint::new(currents, voltages, sigmas));
    Ok(Calibrated {
        operating,
        units: Some(Units::new(units)),
        without,
    })
}

/// `bytes` as Python's `repr` writes them: `b'...'`, single-quoted unless
/// they hold a single quote and no double one; a backslash, the quote, tab,
/// newline and carriage return escaped, the printable ASCII as they are,
/// and every other byte as `\xhh`.
pub fn bytes_repr(bytes: &[u8]) -> String {
    let quote = if bytes.contains(&b'\'') && !bytes.contains(&b'"') {
        '"'
    } else {
        '\''
    };
    let mut out = format!("b{quote}");
    for &byte in bytes {
        match byte {
            b'\\' => out.push_str("\\\\"),
            b'\t' => out.push_str("\\t"),
            b'\n' => out.push_str("\\n"),
            b'\r' => out.push_str("\\r"),
            _ if char::from(byte) == quote => {
                out.push('\\');
                out.push(quote);
            }
            0x20..=0x7e => out.push(char::from(byte)),
            _ => out.push_str(&format!("\\x{byte:02x}")),
        }
    }
    out.push(quote);
    out
}
