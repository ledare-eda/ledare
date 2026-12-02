// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The electromigration check's pool, as its Rust planner plans it
//! (`//ledare/signoff/electromigration:plan_rust`, the Python's
//! ledare/signoff/electromigration/plan.py and simulation.py): at each
//! condition of the block's use, held to the PDK's electromigration limits
//! filled from the pool's answers, each DC state that the block's spec
//! declares in two stages, its operating point with the nets inside the
//! block probed, then a copy of each device held at its terminals' voltages,
//! whose currents and voltages its last stage keeps in its state
//! (`DcTerminalsState`); and each activity's transient, of a copy of its
//! testbench with each device's terminals through a 0 V source, in one
//! (`catalog`, `Electromigration`). Every stage's plan, the last's too, is
//! bound to the pool's identity (identity.proto's `PoolIdentity`).
//!
//!     plan_rust --block=<label> --pdk=<name> --descriptor=<path>
//!         --circuit=<path> [--spec-file=<path> --requirements-file=<path>]
//!         --parameters-file=<path> --answers=<path>
//!         [--stress-coefficients=<path> ...] [--max-conditions=<n>]
//!         --simulation-plan-out=<path> --simulation-requests-out=<path>
//!         [--simulation-previous=<path> --simulation-results=<path> ...]
//!         [--simulation-stages=<n>] [--simulation-final]

use buffa::{EnumValue, MessageField, MessageName};
use circuit_rust_proto::ledare::Package;
use dc_terminals_rust_proto::ledare::DcTerminalsState;
use dc_terminals_rust_proto::ledare::dc_terminals_state::{TerminalCurrents, TerminalVolts};
use preparation_rust_proto::ledare::spec::WorkflowState;
use quantity_rust_proto::ledare::Quantity;
use signoff_prepared::upb_maps::{delimited, double, map};
use signoff_prepared::{Fault, Next, Simulation, Start, decoded, value_error};
use signoff_readings::{Class, Condition, Failure, Raised};
use spec_fixtures::compile;
use tech::Tech;

use crate::layout_pool::{
    Entry, Given, Measure, Measuring, Planning, entries, main_of, planned, value_error_class,
};
use signoff_measure::extract::{Analysis, read_currents, read_voltages};
use signoff_measure::hooks::{HooksSource, condition_proto, conditions_of};
use signoff_measure::identity::pool_identity::Kind;
use signoff_measure::transform::{current_probes, held_devices, metered};

/// What the planner says where its last stage would plan more.
pub const EXCEEDED: &str =
    "the DC states' and the activities' currents exceeded their allocated stages";

/// The conditions at which a pool simulates the block's hooks, `hooks`'
/// use's, held to `tech`'s limits, as the Python planners find them:
/// none of a block without a spec, and none where the use can't be held
/// to the limits, as a ValueError says, which the check's report says
/// (simulation.py's `conditions_of`, which the planners catch); and of
/// those, the first that `given` plans (`Given::planned`).
pub fn conditions(
    given: &Given,
    hooks: Option<&dyn HooksSource>,
    tech: impl FnOnce() -> Result<Tech, Fault>,
) -> Result<Vec<Condition>, Fault> {
    let Some(hooks) = hooks else {
        return Ok(Vec::new());
    };
    let tech = match tech() {
        Ok(found) => found,
        Err(Fault::Raised(raised)) if value_error_class(raised.class) => {
            return Ok(Vec::new());
        }
        Err(fault) => return Err(fault),
    };
    match conditions_of(hooks, &tech, &given.block, &given.pdk) {
        Ok(found) => Ok(given.planned(found)),
        Err(Failure::Reported(_)) => Ok(Vec::new()),
        Err(Failure::Raised(raised)) if value_error_class(raised.class) => Ok(Vec::new()),
        Err(Failure::Raised(raised)) => Err(raised.into()),
    }
}

/// The pool's entries: at each of `conditions`, the DC states that
/// `hooks` declares, as one bench's calls, then its activities, as
/// another's; none of a block without a spec (simulation.py's `catalog`).
pub fn catalog(hooks: Option<&dyn HooksSource>, conditions: &[Condition]) -> Vec<Entry> {
    let Some(hooks) = hooks else {
        return Vec::new();
    };
    let declared = hooks.declared();
    let mut benches = Vec::new();
    for condition in conditions {
        if !declared.states.is_empty() {
            let states = declared.states.iter();
            benches.push((
                condition.clone(),
                states.map(|s| Measure::Terminals(s.name.clone())).collect(),
            ));
        }
        if !declared.activities.is_empty() {
            let activities = declared.activities.iter();
            benches.push((
                condition.clone(),
                activities
                    .map(|a| Measure::Period(a.name.clone()))
                    .collect(),
            ));
        }
    }
    entries(benches)
}

/// An activity's period at a condition, as the planners simulate it: its
/// testbench, its transient, and when its period starts and its transient
/// stops, in seconds (spec.py's `Activity`).
#[derive(Clone, Debug, PartialEq)]
pub struct Period {
    pub fixture: compile::Fixture,
    pub transient: compile::Analysis,
    pub start_s: f64,
    pub stop_s: f64,
}

/// A quantity of `value` seconds.
fn seconds(value: f64) -> Quantity {
    Quantity {
        value: Some(value),
        unit: Some("s".to_string()),
        ..Default::default()
    }
}

/// What of an activity's transient ngspice stores: from when
/// (`Tran.store_from`), and the greatest step that the transient then
/// states, in seconds.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Stored {
    pub from_s: Option<f64>,
    pub max_step_s: Option<f64>,
}

/// The relative error, with ample room, of ngspice's reading of a number
/// that Ledare writes within `READ_RANGE`: a mantissa of at most 17 digits
/// times a power of ten, each normal there (inpeval.c), within a few units
/// of the last place of the number.
const READ_ERROR: f64 = 1e-12;

/// Where ngspice's reading of a number that Ledare writes is within
/// `READ_ERROR` of it, which it isn't near the ends of a double's range:
/// there its power of ten is subnormal, or the number itself, and its
/// reading can be off by orders, or 0.
const READ_RANGE: std::ops::RangeInclusive<f64> = 1e-250..=1e250;

/// What ngspice stores of a transient of steps of `step_s`, stopping at
/// `stop_s`, of steps of at most `max_step_s` where it states one, whose
/// readers read it from `start_s` on: from two of its greatest steps
/// before `start_s`, with the same solution as the whole transient's, or
/// from 0 as it states it.
///
/// ngspice stores each accepted time point at or after the time from which
/// it stores (dctran.c), and no step exceeds the greatest, so a point falls
/// within a greatest step after it, before `start_s`, at which the readers
/// interpolate (extract.rs's `period`). That holds of ngspice's readings of
/// the numbers, which aren't exact (inpeval.c), so this stores from a later
/// time only where every number is within `READ_RANGE` and holds by more
/// than `READ_ERROR` of each; the second step is that margin. A transient
/// that states no greatest step takes ngspice's, which depends on the time
/// from which it stores: the step, where below a fiftieth of the stored
/// span, else that fiftieth (traninit.c). Where the whole transient's is
/// its step, by more than `READ_ERROR`, this states it as the step, which
/// ngspice reads as it reads the step, to the bit; where it may be the
/// fiftieth, which ngspice computes of its reading of the stop and no
/// written number is sure to read back as, ngspice stores from 0, as it
/// does where the margin doesn't hold.
pub fn stored(step_s: f64, stop_s: f64, max_step_s: Option<f64>, start_s: f64) -> Stored {
    let whole = Stored {
        from_s: None,
        max_step_s,
    };
    let read = |x: f64| READ_RANGE.contains(&x);
    let (below, above) = (1.0 - READ_ERROR, 1.0 + READ_ERROR);
    if !(read(step_s) && read(stop_s) && max_step_s.is_none_or(read)) {
        return whole;
    }
    let greatest = match max_step_s {
        Some(stated) => stated,
        None if step_s * above < stop_s * below / 50.0 => step_s,
        None => return whole,
    };
    let from = start_s - 2.0 * greatest;
    // ngspice's first stored point is below its reading of `from` plus its
    // reading of the greatest step, which is at most `start_s`; and it
    // refuses a time from which it stores at or after its stop.
    if !(read(from)
        && (from + greatest) * (1.0 + 2.0 * READ_ERROR) <= start_s
        && from * above < stop_s * below)
    {
        return whole;
    }
    Stored {
        from_s: Some(from),
        max_step_s: Some(greatest),
    }
}

/// The activity `name` of `hooks` at `condition`, which the hooks refuse
/// where its period isn't above 0 and within its transient, as `Activity`
/// refuses it; its transient stores what its readers read (`stored`).
pub fn period(hooks: &dyn HooksSource, name: &str, condition: &Condition) -> Result<Period, Fault> {
    let found = hooks.activity(name, &condition_proto(condition))?;
    let start_s = found.stop_s - found.period_s;
    Ok(Period {
        fixture: found.testbench,
        transient: transient(found.step_s, found.stop_s, found.max_step_s, start_s),
        start_s,
        stop_s: found.stop_s,
    })
}

/// The transient of an activity of steps of `step_s`, stopping at
/// `stop_s`, of steps of at most `max_step_s` where it states one, whose
/// period starts at `start_s`, by the trapezoidal rule, storing what its
/// readers read (`stored`).
pub fn transient(
    step_s: f64,
    stop_s: f64,
    max_step_s: Option<f64>,
    start_s: f64,
) -> compile::Analysis {
    let kept = stored(step_s, stop_s, max_step_s, start_s);
    let quantity =
        |s: Option<f64>| s.map_or_else(MessageField::none, |s| MessageField::some(seconds(s)));
    compile::Analysis {
        kind: Some(compile::analysis::Kind::Tran(Box::new(compile::Tran {
            step: MessageField::some(seconds(step_s)),
            stop: MessageField::some(seconds(stop_s)),
            max_step: quantity(kept.max_step_s),
            method: EnumValue::from(compile::tran::Method::TRAPEZOIDAL),
            store_from: quantity(kept.from_s),
            ..Default::default()
        }))),
        ..Default::default()
    }
}

/// The metered copy of `period`'s testbench, of the block under test `dut`
/// (`metered`), with the annotations of the blocks that it still places,
/// simulated by its transient at `condition`, saving every device's
/// currents too where `device_currents`, as the channels' pool does.
pub fn metered_transient(
    period: &Period,
    dut: &Package,
    condition: &Condition,
    device_currents: bool,
) -> Result<Simulation, Fault> {
    let testbench = period
        .fixture
        .testbench
        .as_option()
        .cloned()
        .unwrap_or_default();
    Ok(Simulation {
        fixture: compile::Fixture {
            testbench: MessageField::some(metered(&testbench, dut)?),
            annotated: period.fixture.annotated.clone(),
            ..Default::default()
        },
        condition: condition_proto(condition),
        plan: compile::Simulation {
            analyses: vec![period.transient.clone()],
            device_currents,
            ..Default::default()
        },
    })
}

/// An operating point of `fixture` at `condition`, with `probes` saved.
pub fn operating_point(
    fixture: compile::Fixture,
    condition: &Condition,
    probes: Vec<String>,
) -> Simulation {
    Simulation {
        fixture,
        condition: condition_proto(condition),
        plan: compile::Simulation {
            analyses: vec![compile::Analysis {
                kind: Some(compile::analysis::Kind::Op(Box::default())),
                ..Default::default()
            }],
            probes,
            ..Default::default()
        },
    }
}

/// `state`'s bytes, as protobuf's Python writes them deterministically, its
/// maps' keys in upb's order (`signoff_prepared::upb_maps`).
pub fn state_bytes(state: &DcTerminalsState) -> Vec<u8> {
    let mut out = Vec::new();
    if state.phase != 0 {
        signoff_prepared::upb_maps::varint(1 << 3, &mut out);
        signoff_prepared::upb_maps::varint(u64::from(state.phase), &mut out);
    }
    let terminals = |values: &std::collections::BTreeMap<String, f64>, entry: &mut Vec<u8>| {
        let mut value = Vec::new();
        map(1, values, |v, e| double(2, *v, e), &mut value);
        delimited(2, &value, entry);
    };
    map(
        2,
        &state.currents,
        |found, entry| terminals(&found.amperes, entry),
        &mut out,
    );
    map(
        3,
        &state.voltages,
        |found, entry| terminals(&found.volts, entry),
        &mut out,
    );
    out
}

/// `state` as an invocation keeps it (`state_bytes`).
pub fn workflow(state: &DcTerminalsState) -> WorkflowState {
    WorkflowState {
        type_name: DcTerminalsState::FULL_NAME.to_string(),
        payload: state_bytes(state),
        ..Default::default()
    }
}

/// The DC state's state that an invocation keeps, `found`, as
/// preparation.py's `_state` and `state_as` read it.
pub fn dc_state(found: &WorkflowState) -> Result<DcTerminalsState, Fault> {
    if found.type_name != DcTerminalsState::FULL_NAME {
        return Err(Fault::Raised(Raised::new(
            Class::TypeError,
            "expected workflow state DcTerminalsState",
        )));
    }
    Ok(decoded(&found.payload)?)
}

/// The first analysis of the first session, which a DC state's stages
/// read.
fn first(data: &[Vec<Analysis>]) -> Result<&Analysis, Fault> {
    data.first()
        .and_then(|session| session.first())
        .ok_or_else(|| Fault::Raised(Raised::new(Class::IndexError, "tuple index out of range")))
}

/// The hooks of a pool's measurements, which a pool of a block without a
/// spec, which has no entry, never reads.
pub(crate) fn held<'h>(
    hooks: &'h Option<Box<dyn HooksSource + '_>>,
    entry: &Entry,
) -> Result<&'h dyn HooksSource, Fault> {
    hooks
        .as_deref()
        .ok_or_else(|| value_error(format!("{}: the block has no spec", entry.id)))
}

/// The electromigration check's measurements of a block's DC states and
/// activities, of its spec's hooks, `hooks`, none of a block without a
/// spec, whose block under test is `dut` (simulation.py's `_DcTerminals`
/// and `_ActivityTerminals`).
pub struct Electromigration<'g> {
    pub hooks: Option<Box<dyn HooksSource + 'g>>,
    pub dut: &'g Package,
}

impl Measuring for Electromigration<'_> {
    fn prepare(&self, entry: &Entry) -> Result<Start, Fault> {
        let hooks = held(&self.hooks, entry)?;
        match &entry.measure {
            Measure::Terminals(state) => {
                let bench = hooks.dc_state(state, &condition_proto(&entry.condition))?;
                let testbench = bench.testbench.as_option().cloned().unwrap_or_default();
                let probes = current_probes(&testbench, self.dut)?;
                Ok(Start::Step {
                    simulations: vec![operating_point(bench, &entry.condition, probes)],
                    state: state_bytes(&DcTerminalsState::default()),
                })
            }
            Measure::Period(name) => {
                let found = period(hooks, name, &entry.condition)?;
                Ok(Start::Once(vec![metered_transient(
                    &found,
                    self.dut,
                    &entry.condition,
                    false,
                )?]))
            }
            Measure::Channels(_) => Err(value_error(format!(
                "{}: the electromigration check's pool measures no channels",
                entry.id
            ))),
        }
    }

    fn advance(
        &self,
        entry: &Entry,
        state: &WorkflowState,
        data: Vec<Vec<Analysis>>,
    ) -> Result<Next, Fault> {
        let Measure::Terminals(name) = &entry.measure else {
            return Err(value_error(format!(
                "{}: unfinished measurement without advance",
                entry.id
            )));
        };
        let phase = dc_state(state)?.phase;
        let bench = held(&self.hooks, entry)?.dc_state(name, &condition_proto(&entry.condition))?;
        let testbench = bench.testbench.as_option().cloned().unwrap_or_default();
        match phase {
            0 => {
                let held = held_devices(&testbench, self.dut, first(&data)?)?;
                let fixture = compile::Fixture {
                    testbench: MessageField::some(held),
                    ..Default::default()
                };
                let next = DcTerminalsState {
                    phase: 1,
                    ..Default::default()
                };
                Ok(Next::Step {
                    simulations: vec![operating_point(fixture, &entry.condition, Vec::new())],
                    state: state_bytes(&next),
                })
            }
            1 => {
                let result = first(&data)?;
                let mut done = DcTerminalsState {
                    phase: 2,
                    ..Default::default()
                };
                for (device, terminals) in read_currents(&testbench, self.dut, result)? {
                    let found: &mut TerminalCurrents = done.currents.entry(device).or_default();
                    found.amperes.extend(terminals);
                }
                for (device, terminals) in read_voltages(&testbench, self.dut, result)? {
                    let found: &mut TerminalVolts = done.voltages.entry(device).or_default();
                    found.volts.extend(terminals);
                }
                Ok(Next::Done {
                    state: state_bytes(&done),
                })
            }
            _ => Err(value_error("unknown phase of the DC currents' measurement")),
        }
    }
}

/// The planner of the electromigration check's pool, on `argv`, its
/// arguments after its name (plan.py's `main`).
pub fn main(argv: &[String]) -> std::process::ExitCode {
    main_of("plan", argv, |argv| {
        let run = Planning::parse(argv, "answers", 2)?;
        Ok(planned(
            &run,
            Kind::ELECTROMIGRATION,
            DcTerminalsState::FULL_NAME,
            |given| {
                // Its limits first, as the Python filled them before it built
                // the block's spec, and failed where they don't read.
                let tech = given.tech()?;
                let measured = Electromigration {
                    hooks: given.boxed_hooks()?,
                    dut: &given.circuit,
                };
                let found = conditions(given, measured.hooks.as_deref(), || Ok(tech))?;
                let entries = catalog(measured.hooks.as_deref(), &found);
                Ok((Box::new(measured) as Box<dyn Measuring + '_>, entries))
            },
            EXCEEDED,
        ))
    })
}

#[cfg(test)]
#[path = "em_plan_tests.rs"]
mod tests;
