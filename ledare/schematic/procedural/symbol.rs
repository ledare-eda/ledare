// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Block symbol construction and validation for schematic scripts
//! (proposals/done/schematic_geometry.md, Step 5A).
//!
//! Translates a script's optional `symbol(...)` declaration (or falls back to
//! [`sg::default_box`] when omitted) and its declared `ports` into a validated
//! [`sg::symbol_proto::Symbol`] using `schematic_geometry`.

use circuit_rust_proto::ledare::port as circuit_port;
use procedural_host::{Diagnostic, Place};
use schematic_geometry as sg;
use schematic_geometry::symbol_proto;

use crate::recorder::DeclaredPort;

/// The body of a block symbol stated by `box`, `triangle`, `trapezoid` or
/// `drawn`.
#[derive(Clone, Debug)]
pub(crate) enum SymbolSpec {
    /// A built-in outline (`box`, `triangle`, or `trapezoid`).
    Outline(sg::OutlineSpec),
    /// Custom SVG artwork with an explicit bounding box and pin table.
    Drawn {
        /// Top-left corner of the symbol's grid box.
        box_min: sg::GridPoint,
        /// Bottom-right corner of the symbol's grid box.
        box_max: sg::GridPoint,
        /// Declared connections in the `pins` dict's order.
        pins: Vec<sg::SymbolPinSpec>,
        /// SVG subset artwork text.
        art: String,
    },
}

/// The block symbol taken by `symbol(...)`, with the call's place.
#[derive(Clone, Debug)]
pub(crate) struct DeclaredSymbol {
    /// The symbol specification.
    pub spec: SymbolSpec,
    /// Where `symbol(...)` was called.
    pub place: Place,
}

fn port_direction(direction: circuit_port::Direction) -> sg::PortDirection {
    match direction {
        circuit_port::Direction::INPUT => sg::PortDirection::Input,
        circuit_port::Direction::OUTPUT => sg::PortDirection::Output,
        circuit_port::Direction::INOUT | circuit_port::Direction::DIRECTION_UNSPECIFIED => {
            sg::PortDirection::Inout
        }
    }
}

fn port_role(role: circuit_port::Role) -> sg::PortRole {
    match role {
        circuit_port::Role::SUPPLY => sg::PortRole::Supply,
        circuit_port::Role::GROUND => sg::PortRole::Ground,
        circuit_port::Role::BIAS => sg::PortRole::Bias,
        circuit_port::Role::CLOCK => sg::PortRole::Clock,
        circuit_port::Role::SIGNAL | circuit_port::Role::ROLE_UNSPECIFIED => sg::PortRole::Signal,
    }
}

fn port_specs(ports: &[DeclaredPort]) -> Vec<sg::PortSpec> {
    ports
        .iter()
        .map(|declared| {
            let dir = declared
                .port
                .direction
                .as_known()
                .unwrap_or(circuit_port::Direction::INOUT);
            let role = declared
                .port
                .role
                .as_known()
                .unwrap_or(circuit_port::Role::SIGNAL);
            sg::PortSpec::new(
                declared.port.name.clone(),
                port_direction(dir),
                port_role(role),
            )
        })
        .collect()
}

/// Builds and validates a block's [`symbol_proto::Symbol`] from its optional
/// `symbol(...)` declaration and its declared `ports`, defaulting to
/// [`sg::default_box`] when omitted.
///
/// Any `schematic_geometry` error is returned at the `symbol(...)` call's
/// place (or at `ports_place` for `default_box`), paired with its byte start
/// offset for text-order sorting alongside other module check diagnostics.
pub(crate) fn build_symbol(
    symbol: Option<&DeclaredSymbol>,
    ports: &[DeclaredPort],
    ports_place: &Place,
) -> Result<symbol_proto::Symbol, Vec<(usize, Diagnostic)>> {
    let specs = port_specs(ports);
    match symbol {
        None => sg::default_box(&specs).map_err(|errors| {
            errors
                .into_iter()
                .map(|e| {
                    (
                        ports_place.call.start,
                        Diagnostic::at(ports_place, e.message),
                    )
                })
                .collect()
        }),
        Some(declared) => {
            let result = match &declared.spec {
                SymbolSpec::Outline(spec) => sg::build_outline(spec, &specs),
                SymbolSpec::Drawn {
                    box_min,
                    box_max,
                    pins,
                    art,
                } => {
                    let port_names: Vec<&str> =
                        ports.iter().map(|p| p.port.name.as_str()).collect();
                    sg::drawn(*box_min, *box_max, pins, art, Some(&port_names))
                }
            };
            result.map_err(|errors| {
                errors
                    .into_iter()
                    .map(|e| {
                        (
                            declared.place.call.start,
                            Diagnostic::at(&declared.place, e.message),
                        )
                    })
                    .collect()
            })
        }
    }
}

#[cfg(test)]
#[path = "symbol_tests.rs"]
mod tests;
