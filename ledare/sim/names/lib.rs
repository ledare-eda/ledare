// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Ledare's simulator-independent vector identities, card rule, label function
//! and vocabulary-free probe walk (proposals/pdk_packages.md, "Ledare's names";
//! decisions/netlists_and_simulation.md).
//!
//! - [`identity`]: plot [`Role`]s, vector [`Kind`]s and registry units,
//!   complex [`Part`]s, standard [`quantities`], and vector [`Identity`].
//! - [`label`]: the single escaped [`label`] function and Arrow
//!   [`field_name`].
//! - [`cards`]: the card-component rule with neighbours' letters
//!   ([`card_components`], [`CardNames`]), cell-device path expansion
//!   ([`cell_device_paths`]), and the crate's view ([`CardBody`], [`Card`],
//!   [`CardElement`], [`CardParameter`]) of a module's typed body of cards,
//!   circuit.proto's `Cards` ([`CardBody::of`]).
//! - [`probe`]: the probe walk resolving a probe to a [`ProbedNode`] by
//!   circuit path without reading any PDK vocabulary.

pub mod cards;
pub mod identity;
pub mod label;
pub mod probe;

pub use cards::{
    Card, CardBody, CardElement, CardNames, CardParameter, CellDevicePath, card_components,
    cell_device_paths, is_ledare_name, stripped_card_name,
};
pub use identity::{
    Identity, Kind, NameError, Part, Role, is_quantity, kind_of_quantity, quantities,
    saved_quantity,
};
pub use label::{escape_component, field_name, format_path, label};
pub use probe::{InstanceStep, ProbedNode, probed, probed_with};
