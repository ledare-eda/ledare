// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Solve-side conversions for the ngspice simulator
//! (`proposals/done/pdk_packages.md`, "The solve program's names, and the
//! results' format"):
//!
//! - [`plots`]: validates a role's request [`Table`] and renames an ngspice
//!   raw plot's vectors into Ledare's escaped labels, kinds and units without
//!   reordering or dropping duplicate columns.
//! - [`devices`]: parses ngspice's `show` device listing (matching
//!   `ledare/sim/op_point.rs`) and converts it through the request's
//!   `ListedDevice` table into `ledare.sim.Devices`.
//! - [`readback`]: parses ngspice's stress read-back `show` outputs and checks
//!   them against the request's `ReadBack` specification (matching
//!   `ledare/spec/runner/readback.rs`), emitting `ledare.sim.Record`s for the
//!   whole netlist and each seed.
//!
//! Kept free of circuit schemas, PDK descriptors, and Arrow readers so that
//! the solver kernel, which links this crate, keeps a minimal closure
//! (`//ledare/toolbox/ngspice:kernel_closure_test`).

use std::fmt;

pub mod devices;
pub mod plots;
pub mod readback;

pub use devices::{DeviceTable, NO_LISTING, ParsedDevice, convert_listing, parse_listing};
pub use plots::{CompiledTable, RenamedPlot, RenamedVector, rename_output_plot};
pub use readback::{
    Checked, Coefficients, Instance, NEGATED, PARAMETERS, SOURCE, TOLERANCE, cell, check,
    check_read_backs, coefficients_from_proto, convert_read_backs, read_back_names, seed_record,
    shift, shown, tags, whole_record,
};

/// Why a request table, plot, device listing, or read-back structure could not
/// be converted.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ConvertError(pub String);

impl fmt::Display for ConvertError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for ConvertError {}
