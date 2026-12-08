// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The crate `signoff_layout_pools`: the two pools that a check of a layout
//! plans from its circuit, the electromigration check's and the hot carrier
//! check's of channels, as their Rust planners plan them (`em_plan`,
//! `channels_plan`, on what they share, `layout_pool`), the readings that
//! every check of the pool reads of them (`pool_readings`), and the
//! anonymous byte spool (`spool`) that keeps large byte streams on disk
//! rather than in memory, on the crate `signoff_measure`'s testbenches,
//! readers and hooks and the stages that every sign-off pool shares
//! (`signoff_prepared`) (proposals/done/measurement_api.md, step 7c).
//!
//! The toolbox's (proposals/done/pdk_packages.md, "Step 2's toolbox split",
//! 2.13): a PDK's pool entries name its planners and its readings' program
//! (`//ledare/toolbox/signoff:electromigration_planner`, `:channel_planner`
//! and `:pool_readings`), which the framework's rounds and readings action run.
//!
//! A citation of a retired Python implementation in this crate's comments, as
//! "(simulation.py's `_DcTerminals`)", names what the Rust replaced, which step
//! 8 of proposals/done/measurement_api.md deleted; git keeps it.

pub mod channels_plan;
pub mod em_plan;
pub mod layout_pool;
pub mod pool_readings;
pub mod spool;

// The tests' fixtures: signoff_measure's, of which these tests use some,
// which name its modules from the crate's root, in its package, which the
// stages' crate `signoff_prepared` shares too, and this crate's own.
#[cfg(test)]
use signoff_measure::extract;
#[cfg(test)]
mod pools_testing;
#[cfg(test)]
#[allow(dead_code)]
#[path = "../../../signoff/measure/stage_testing.rs"]
mod stage_testing;
#[cfg(test)]
#[allow(dead_code)]
#[path = "../../../signoff/measure/testing.rs"]
mod testing;
