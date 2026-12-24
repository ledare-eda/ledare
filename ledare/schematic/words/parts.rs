// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! A part's connections, and an instance of a child.

use declarations_rust_proto::ledare::procedural as proto;

use crate::names::{Name, Net};

/// The connection `name` on the net `net`.
pub fn connection(name: &str, net: Net) -> proto::Connection {
    proto::Connection {
        name: name.to_string(),
        net: net.into(),
        open: false,
        ..Default::default()
    }
}

/// The connection `name` of the part `part` left open, on a net of its own:
/// `net`, or one named by the part and the connection, `XC.outn`, as a drawing
/// names an unlabelled net and as the finish reads it back.
pub fn open_connection(part: &Name, name: &str, net: Option<Net>) -> proto::Connection {
    let net = match net {
        Some(net) => net.into(),
        None => circuit_references::connection(part.as_str(), name),
    };
    proto::Connection {
        name: name.to_string(),
        net,
        open: true,
        ..Default::default()
    }
}

/// An instance of the child that the block's BUILD names for the field
/// `child`, `connections` each of the child's ports in the child's order.
pub fn instance(child: &str, connections: Vec<proto::Connection>) -> proto::Instance {
    proto::Instance {
        child: child.to_string(),
        connections,
        ..Default::default()
    }
}
