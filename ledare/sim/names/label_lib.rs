// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Zero-dependency core of Ledare's vector identities and escaped labels
//! (proposals/done/pdk_packages.md, "Ledare's names", user's decision 24).
//!
//! Kept in its own crate (`sim_label`, no `circuit.proto` dependency) so
//! simulator solve programs can link Ledare's canonical label function without
//! pulling circuit schemas into their closure. Re-exported in full by
//! `sim_names`.

pub mod identity;
pub mod label;

pub use identity::{
    Identity, Kind, NameError, Part, Role, is_quantity, kind_of_quantity, quantities,
    saved_quantity,
};
pub use label::{SEPARATOR, escape_component, field_name, format_path, label};
