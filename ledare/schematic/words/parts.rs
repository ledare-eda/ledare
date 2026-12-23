// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! A part's connections, and an instance of a child.

use declarations_rust_proto::ledare::procedural as proto;

use crate::names::{Name, Net};

/// The connection `pin` on the net `net`.
pub fn pin(pin: &str, net: Net) -> proto::Pin {
    proto::Pin {
        pin: pin.to_string(),
        net: net.into(),
        open: false,
        ..Default::default()
    }
}

/// The connection `pin` of the part `part` left open, on a net of its own:
/// `net`, or one named by the part and the connection, `XC.outn`, as a drawing
/// names an unlabelled net and as the finish reads it back.
pub fn open_pin(part: &Name, pin: &str, net: Option<Net>) -> proto::Pin {
    let net = match net {
        Some(net) => net.into(),
        None => circuit_references::pin(part.as_str(), pin),
    };
    proto::Pin {
        pin: pin.to_string(),
        net,
        open: true,
        ..Default::default()
    }
}

/// An instance of the child that the block's BUILD names for the field
/// `child`, `pins` each of the child's ports in the child's order.
pub fn instance(child: &str, pins: Vec<proto::Pin>) -> proto::Instance {
    proto::Instance {
        child: child.to_string(),
        pins,
        ..Default::default()
    }
}
