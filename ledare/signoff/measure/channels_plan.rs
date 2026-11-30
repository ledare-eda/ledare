// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The hot carrier check's pool of channels, as its Rust planner plans it
//! (`//ledare/signoff/hot_carriers:plan_rust`, the Python's
//! ledare/signoff/hot_carriers/hot_carriers_plan.py and
//! ledare/signoff/channels.py): at each condition of the electromigration
//! check's pool, each activity's transient of the electromigration check's
//! metered testbench, whose deck saves every BSIM4 device's currents too,
//! each MOSFET's static drain current among them, in one stage (`catalog`,
//! `Channels`); none of a block without an activity.
//!
//!     plan_rust --block=<label> --pdk=<name> --descriptor=<path>
//!         --circuit=<path> [--spec-file=<path> --requirements-file=<path>]
//!         --parameters-file=<path> --pool-answers=<path>
//!         [--stress-coefficients=<path> ...] [--max-conditions=<n>]
//!         --simulation-plan-out=<path> --simulation-requests-out=<path>
//!         [--simulation-previous=<path> --simulation-results=<path> ...]
//!         [--simulation-stages=<n>] [--simulation-final] [--input-paths]

use circuit_rust_proto::ledare::Package;
use preparation_rust_proto::ledare::spec::WorkflowState;
use signoff_readings::Condition;

use crate::em_plan::{conditions, held, metered_transient, period};
use crate::layout_pool::{Entry, Measure, Measuring, Planning, entries, main_of, planned};
use signoff_measure::extract::Analysis;
use signoff_measure::hooks::HooksSource;
use signoff_measure::identity::pool_identity::Kind;
use signoff_prepared::{Fault, Next, Start, value_error};

/// What the planner says where its last stage would plan more.
pub const EXCEEDED: &str = "the activities' channels exceeded their allocated stages";

/// The pool's entries: at each of `conditions`, the activities that `hooks`
/// declares, as one bench's calls; none of a block without a spec or an
/// activity (channels.py's `catalog`).
pub fn catalog(hooks: Option<&dyn HooksSource>, conditions: &[Condition]) -> Vec<Entry> {
    let Some(hooks) = hooks else {
        return Vec::new();
    };
    let activities = &hooks.declared().activities;
    if activities.is_empty() {
        return Vec::new();
    }
    entries(
        conditions
            .iter()
            .map(|condition| {
                let measures = activities
                    .iter()
                    .map(|found| Measure::Channels(found.name.clone()))
                    .collect();
                (condition.clone(), measures)
            })
            .collect(),
    )
}

/// The hot carrier check's measurements of a block's activities' channels,
/// of its spec's hooks, `hooks`, none of a block without a spec, whose block
/// under test is `dut` (channels.py's `_ActivityChannels`).
pub struct Channels<'g> {
    pub hooks: Option<Box<dyn HooksSource + 'g>>,
    pub dut: &'g Package,
}

impl Measuring for Channels<'_> {
    fn prepare(&self, entry: &Entry) -> Result<Start, Fault> {
        let Measure::Channels(name) = &entry.measure else {
            return Err(value_error(format!(
                "{}: the channels' pool measures channels alone",
                entry.id
            )));
        };
        let found = period(held(&self.hooks, entry)?, name, &entry.condition)?;
        Ok(Start::Once(vec![metered_transient(
            &found,
            self.dut,
            &entry.condition,
            true,
        )?]))
    }

    fn advance(
        &self,
        entry: &Entry,
        _: &WorkflowState,
        _: Vec<Vec<Analysis>>,
    ) -> Result<Next, Fault> {
        Err(value_error(format!(
            "{}: unfinished measurement without advance",
            entry.id
        )))
    }
}

/// The planner of the hot carrier check's pool of channels, on `argv`, its
/// arguments after its name (hot_carriers_plan.py's `main`).
pub fn main(argv: &[String]) -> std::process::ExitCode {
    main_of("hot_carriers_plan", argv, |argv| {
        let run = Planning::parse(argv, "pool-answers", 1)?;
        Ok(planned(
            &run,
            Kind::CHANNELS,
            // Its measurements keep no state: each simulates once.
            "",
            |given| {
                let measured = Channels {
                    hooks: given.boxed_hooks()?,
                    dut: &given.circuit,
                };
                // Its limits only where the block has a spec, what doesn't
                // read of them a ValueError that plans nothing, as the
                // Python caught it.
                let found = conditions(given, measured.hooks.as_deref(), || given.tech())?;
                let entries = catalog(measured.hooks.as_deref(), &found);
                Ok((Box::new(measured) as Box<dyn Measuring + '_>, entries))
            },
            EXCEEDED,
        ))
    })
}

#[cfg(test)]
#[path = "channels_plan_tests.rs"]
mod tests;
