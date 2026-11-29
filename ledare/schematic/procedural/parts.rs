// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! A declared device made by its class, as the Python finish's `_device`
//! made it, which the circuit parity test keeps
//! (ledare/circuit/parity/parity.py): the part that a script's device
//! states, on the PDK, whose class checks its size and the grid.

use std::fmt;

use circuit_rust_proto::ledare::device as circuit_device;
use declarations_rust_proto::ledare::procedural::{Device, device};
use pdk_classes::{MosfetSize, Pdk, PdkError};

/// Why a declared device wasn't made.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Refused {
    /// Its class, or its size, which the PDK refuses, in pdk.py's words:
    /// the script's error, at the part's place.
    Pdk(PdkError),
    /// A device of no kind that the finish knows, which the host never
    /// writes: the declarations aren't the host's.
    Caller(String),
}

impl fmt::Display for Refused {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Refused::Pdk(error) => error.fmt(f),
            Refused::Caller(words) => f.write_str(words),
        }
    }
}

impl std::error::Error for Refused {}

impl From<PdkError> for Refused {
    fn from(error: PdkError) -> Refused {
        Refused::Pdk(error)
    }
}

/// The device that `device` states, made by its class on `pdk`, its nets
/// empty: `fingers` and `multiplier` 1 where they are unset, a resistor's
/// width its class's where `width_nm` is, and another kind's width 0, as
/// the Python reads an unset field.
pub fn make(pdk: &Pdk, device: &Device) -> Result<circuit_device::Kind, Refused> {
    let multiplier = device.multiplier.unwrap_or(1);
    let width_nm = device.width_nm.unwrap_or(0);
    let Some(kind) = device.kind.as_known() else {
        return Err(no_kind(device));
    };
    match kind {
        device::Kind::NMOS | device::Kind::PMOS => {
            let mosfets = pdk.device_class(&device.device_class)?;
            let size = MosfetSize {
                width_nm: width_nm.into(),
                length_nm: device.length_nm,
                fingers: device.fingers.unwrap_or(1),
                multiplier,
            };
            Ok(if kind == device::Kind::NMOS {
                mosfets.nmos(size)?
            } else {
                mosfets.pmos(size)?
            })
        }
        device::Kind::RESISTOR => Ok(pdk.resistor_class(&device.device_class)?.resistor(
            device.length_nm,
            device.width_nm,
            multiplier,
        )?),
        device::Kind::CAPACITOR => Ok(pdk.capacitor_class(&device.device_class)?.capacitor(
            width_nm,
            device.length_nm,
            multiplier,
        )?),
        device::Kind::DIODE => Ok(pdk
            .diode_class(&device.device_class)?
            .diode(width_nm, device.length_nm)?),
        device::Kind::KIND_UNSPECIFIED => Err(no_kind(device)),
    }
}

/// That `device` is of no kind that the finish knows, in the Python
/// finish's words, its kind's number.
fn no_kind(device: &Device) -> Refused {
    Refused::Caller(format!(
        "a device of no kind that the finish knows ({}); the declarations aren't the host's",
        device.kind.to_i32()
    ))
}

#[cfg(test)]
#[path = "parts_tests.rs"]
mod tests;
