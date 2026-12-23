// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The electromigration check's pool, as its Rust planner plans it
//! (`//ledare/toolbox/signoff:electromigration_planner`, the Python's
//! ledare/signoff/electromigration/plan.py and simulation.py): at each
//! condition of the block's use, held to the PDK's electromigration limits
//! filled from the pool's answers, each DC state that the block's spec
//! declares in two stages, its operating point with the nets inside the
//! block probed, then a copy of each device held at its terminals' voltages,
//! whose currents and voltages its last stage keeps in its state
//! (`DcTerminalsState`); and each activity's transient, of a copy of its
//! testbench with each device's terminals through a 0 V source (or only PDK
//! resistors' terminals under `--circuit-only`), in one
//! (`catalog`, `Electromigration`). Of a block with a layout, given the block
//! under test of its spec's check after layout (`--block-under-test`), it
//! simulates the extraction, each unit of a device, a finger or a card, in the
//! device's place (`Under`). The conditions that differ only in a
//! passive corner that changes nothing share one stored entry, which alone
//! is planned (`pooled`). Every stage's plan, the last's too, is bound to
//! the pool's identity (identity.proto's `PoolIdentity`), of its logical
//! catalog and its groups. Its first round publishes which conditions each
//! stored entry of an activity stands for, and the vector of each path into
//! the block in its simulation (`entries`, entries.proto), which every later
//! round carries.
//!
//!     electromigration_planner --block=<label> --pdk=<name> --descriptor=<path>
//!         --circuit=<path> [--spec-file=<path> --requirements-file=<path>]
//!         --parameters-file=<path> --answers=<path>
//!         [--max-conditions=<n>] [--circuit-only]
//!         --simulation-plan-out=<path> --simulation-requests-out=<path>
//!         [--simulation-entries-out=<path>]
//!         [--simulation-previous=<path> --simulation-results=<path> ...]
//!         [--simulation-stages=<n>] [--simulation-final]

use buffa::{EnumValue, MessageField, MessageName};
use circuit::devices::PassiveKinds;
use dc_terminals_rust_proto::ledare::DcTerminalsState;
use dc_terminals_rust_proto::ledare::dc_terminals_state::{TerminalCurrents, TerminalVolts};
use entries_rust_proto::ledare::ElectromigrationEntries;
use entries_rust_proto::ledare::electromigration_entries::{self as published, path};
use kept_rust_proto::ledare::sim::Kept;
use preparation_rust_proto::ledare::spec::WorkflowState;
use quantity_rust_proto::ledare::Quantity;
use signoff_prepared::{Fault, Next, Simulation, Start, decoded, value_error};
use signoff_readings::{Class, Condition, Failure, Raised};
use spec_fixtures::compile;
use tech::Tech;
use upb_maps::{delimited, double, map, varint};

use crate::layout_pool::{
    self, Entry, Given, Measure, Measuring, Planning, Pooled, entries, main_of, passive_kinds_of,
    planned, stored_id, value_error_class,
};
use signoff_measure::extract::{Analysis, read_currents, read_voltages};
use signoff_measure::hooks::{HooksSource, condition_proto, conditions_of};
use signoff_measure::identity::pool_identity::Kind;
use signoff_measure::transform::{
    MeteredVector, Metering, Under, annotated_cards, current_probes, held_devices,
    metered_paths_with_mode, metered_with_mode, passive_kinds,
};
use simulator_facts_rust_proto::ledare::SimulatorFacts;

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

/// The pool's logical entries: at each of `conditions`, the DC states that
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

/// The pool's catalog (`Pooled`): its logical entries at `conditions`
/// (`catalog`), each group's of them one stored entry where the passive
/// corner changes nothing (`layout_pool::pooled`), as the first stage of
/// `hooks`' DC state or activity of the block under test `dut` shows
/// (`start`), each condition of a group held to `pdk`: a group formed only
/// where every check passes, none where one fails, which grouping never
/// reports. The planner and the pool's readings both make it so, and the
/// pool's identity binds it.
pub fn pooled<'a>(
    hooks: Option<&dyn HooksSource>,
    dut: impl Into<Under<'a>>,
    conditions: &[Condition],
    facts: &SimulatorFacts,
) -> Pooled {
    pooled_with_mode(hooks, dut, conditions, facts, Metering::All)
}

/// Like [`pooled`], planning stage 0 with `mode` so circuit-only pools avoid
/// building unneeded 0 V meters during passive-kind inspection.
pub fn pooled_with_mode<'a>(
    hooks: Option<&dyn HooksSource>,
    dut: impl Into<Under<'a>>,
    conditions: &[Condition],
    facts: &SimulatorFacts,
    mode: Metering,
) -> Pooled {
    let dut = dut.into();
    layout_pool::pooled(
        catalog(hooks, conditions),
        |entry| {
            let hooks = hooks.ok_or_else(|| no_spec(entry))?;
            let (Start::Once(simulations) | Start::Step { simulations, .. }) =
                start_with_mode(hooks, dut, entry, mode)?;
            Ok(passive_kinds_of(&simulations, |bench| {
                passive_kinds(bench, dut)
            }))
        },
        facts,
    )
}

/// An activity's period at a condition, as the planners simulate it: its
/// testbench, its transient's step and its greatest where it states one,
/// and when its period starts and its transient stops, in seconds (spec.py's
/// `Activity`). It holds no transient of its own: the one that simulates it
/// is its metered testbench's (`transient`).
#[derive(Clone, Debug, PartialEq)]
pub struct Period {
    pub fixture: compile::Fixture,
    pub step_s: f64,
    pub max_step_s: Option<f64>,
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

/// The activity `name` of `hooks` at `condition`, which the hooks refuse
/// where its period isn't above 0 and within its transient, as `Activity`
/// refuses it.
pub fn period(hooks: &dyn HooksSource, name: &str, condition: &Condition) -> Result<Period, Fault> {
    let found = hooks.activity(name, &condition_proto(condition))?;
    Ok(Period {
        fixture: found.testbench,
        step_s: found.step_s,
        max_step_s: found.max_step_s,
        start_s: found.stop_s - found.period_s,
        stop_s: found.stop_s,
    })
}

/// The transient that simulates `period`'s metered testbench
/// (`metered_transient`), the one use of an activity's: of the period's
/// steps, stopping where it stops, of steps of at most its greatest where
/// it states one, by the trapezoidal rule, read from the period's start
/// where that is above 0, from which the deck compiler stores it
/// (`Tran.read_from`, ledare/toolbox/ngspice/compile/stored.rs). When `sparse`
/// is true (at least one 0 V meter source was inserted), it solves on SPARSE
/// (`Tran.solver`), because KLU doesn't hold 0 V meter-only rows to the
/// simulator's tolerance (decisions/netlists_and_simulation.md, "An activity's
/// metered transient solves on SPARSE ..."). When `sparse` is false (no 0 V
/// meter source was inserted, such as a circuit-only pool with no PDK
/// resistors), it leaves `Tran.solver` at the deck's default, KLU.
fn transient(period: &Period, sparse: bool) -> compile::Analysis {
    let quantity =
        |s: Option<f64>| s.map_or_else(MessageField::none, |s| MessageField::some(seconds(s)));
    let solver = if sparse {
        compile::tran::Solver::SPARSE
    } else {
        compile::tran::Solver::SOLVER_UNSPECIFIED
    };
    compile::Analysis {
        kind: Some(compile::analysis::Kind::Tran(Box::new(compile::Tran {
            step: MessageField::some(seconds(period.step_s)),
            stop: MessageField::some(seconds(period.stop_s)),
            max_step: quantity(period.max_step_s),
            method: EnumValue::from(compile::tran::Method::TRAPEZOIDAL),
            read_from: quantity((period.start_s > 0.0).then_some(period.start_s)),
            solver: EnumValue::from(solver),
            ..Default::default()
        }))),
        ..Default::default()
    }
}

/// The metered copy of `period`'s testbench, of the block under test `dut`
/// (`metered`), with the annotations of the blocks that it still places,
/// simulated by the period's transient, on SPARSE (`transient`), at
/// `condition`, keeping each metered MOSFET's static drain current too
/// (`kept_channels`) so hot-carrier and electromigration share one transient.
pub fn metered_transient<'a>(
    period: &Period,
    dut: impl Into<Under<'a>>,
    condition: &Condition,
) -> Result<Simulation, Fault> {
    metered_transient_with_mode(period, dut, condition, Metering::All)
}

/// Like [`metered_transient`], metering only devices selected by `mode` and
/// selecting SPARSE only when at least one 0 V meter source was inserted.
pub fn metered_transient_with_mode<'a>(
    period: &Period,
    dut: impl Into<Under<'a>>,
    condition: &Condition,
    mode: Metering,
) -> Result<Simulation, Fault> {
    let dut = dut.into();
    let testbench = period
        .fixture
        .testbench
        .as_option()
        .cloned()
        .unwrap_or_default();
    let metered = metered_with_mode(&testbench, dut, mode)?;
    let kept = kept_channels(&metered.mosfets);
    let mut annotated = period.fixture.annotated.clone();
    annotated.extend(annotated_cards(&metered.package, dut));
    Ok(Simulation {
        fixture: compile::Fixture {
            testbench: MessageField::some(metered.package),
            annotated,
            ..Default::default()
        },
        condition: condition_proto(condition),
        plan: compile::Simulation {
            analyses: vec![transient(period, metered.has_meters)],
            kept,
            unsaved_nets: metered.unsaved_nets,
            ..Default::default()
        },
        deals: false,
    })
}

/// The static drain current of each MOSFET that `metered`'s copy places of
/// the block, by its paths in it, `mosfets`, `METERED<k>`, or its card's in it
/// of an extraction's unit, in its order, which the hot carrier check reads
/// (`channel_vector` in ledare/signoff/measure/extract.rs).
pub fn kept_channels(mosfets: &[Vec<String>]) -> Vec<Kept> {
    mosfets
        .iter()
        .map(|device| Kept {
            device: device.clone(),
            quantity: CHANNEL_CURRENT.to_string(),
            ..Default::default()
        })
        .collect()
}

/// The quantity of a MOSFET's static drain current, as a simulation keeps
/// it (ledare/sim/names, `quantities::CHANNEL_CURRENT`).
pub const CHANNEL_CURRENT: &str = "channel_current";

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
        deals: false,
    }
}

/// `state`'s bytes, as protobuf's Python writes them deterministically, its
/// maps' keys in upb's order (`upb_maps`).
pub fn state_bytes(state: &DcTerminalsState) -> Vec<u8> {
    let mut out = Vec::new();
    if state.phase != 0 {
        varint(1 << 3, &mut out);
        varint(u64::from(state.phase), &mut out);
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

/// What a pool of a block without a spec, which has no entry, says where
/// its measurement of `entry` reads its hooks.
pub(crate) fn no_spec(entry: &Entry) -> Fault {
    value_error(format!("{}: the block has no spec", entry.id))
}

/// The hooks of a pool's measurements, which a pool of a block without a
/// spec, which has no entry, never reads.
pub(crate) fn held<'h>(
    hooks: &'h Option<Box<dyn HooksSource + '_>>,
    entry: &Entry,
) -> Result<&'h dyn HooksSource, Fault> {
    hooks.as_deref().ok_or_else(|| no_spec(entry))
}

/// The first stage of `entry`, of `hooks`' DC state or activity, whose
/// block under test is `dut`: a DC state's operating point with the nets
/// inside the block probed, the first of its two stages; an activity's
/// transient of its metered testbench (simulation.py's `_DcTerminals` and
/// `_ActivityTerminals`).
pub fn start<'a>(
    hooks: &dyn HooksSource,
    dut: impl Into<Under<'a>>,
    entry: &Entry,
) -> Result<Start, Fault> {
    start_with_mode(hooks, dut, entry, Metering::All)
}

/// Like [`start`], building activity transients with `mode`.
pub fn start_with_mode<'a>(
    hooks: &dyn HooksSource,
    dut: impl Into<Under<'a>>,
    entry: &Entry,
    mode: Metering,
) -> Result<Start, Fault> {
    let dut = dut.into();
    match &entry.measure {
        Measure::Terminals(state) => {
            let bench = hooks.dc_state(state, &condition_proto(&entry.condition))?;
            let testbench = bench.testbench.as_option().cloned().unwrap_or_default();
            // An extraction's nodes are the nets of a testbench that places its
            // units, as an activity's does, unmetered.
            let (bench, probes) = if dut.extracted.is_some() {
                let laid = metered_with_mode(&testbench, dut, Metering::None)?;
                let mut annotated = bench.annotated.clone();
                annotated.extend(annotated_cards(&laid.package, dut));
                let fixture = compile::Fixture {
                    testbench: MessageField::some(laid.package),
                    annotated,
                    ..Default::default()
                };
                (fixture, Vec::new())
            } else {
                let probes = current_probes(&testbench, dut)?;
                (bench, probes)
            };
            Ok(Start::Step {
                simulations: vec![operating_point(bench, &entry.condition, probes)],
                state: state_bytes(&DcTerminalsState::default()),
            })
        }
        Measure::Period(name) => {
            let found = period(hooks, name, &entry.condition)?;
            Ok(Start::Once(vec![metered_transient_with_mode(
                &found,
                dut,
                &entry.condition,
                mode,
            )?]))
        }
    }
}

/// `condition`, as the pool publishes it.
fn published_condition(condition: &Condition) -> published::Condition {
    published::Condition {
        corner: condition.corner.clone(),
        passive_corner: condition.passive_corner.clone(),
        temperature_c: condition.temperature_c,
        supply_scale: condition.supply_scale,
        vdd: condition.vdd,
        described: condition.described.clone(),
        ..Default::default()
    }
}

/// What the pool publishes of its activities' entries, of its catalog
/// `pooled`, of `hooks`' activities, whose block under test is `dut`
/// (entries.proto): each activity, in the order of the catalog's first
/// entries of them, which is the spec's, with each condition that the pool
/// plans it at, in the use's order, its logical entry and the stored entry
/// that simulates it, which conditions that differ only in their passive
/// corner share; and each stored entry of an activity, with the condition
/// that it is simulated at, its own logical entry's, and the vector of each
/// path into the block of its metered testbench (`metered_paths`), of the
/// testbench that its first stage meters (`start`). A DC state's entries it
/// leaves out. Of the first round, whose every stored entry `start` built,
/// so that it fails nowhere that the stage didn't.
pub fn entries_of<'a>(
    hooks: Option<&dyn HooksSource>,
    dut: impl Into<Under<'a>>,
    pooled: &Pooled,
) -> Result<ElectromigrationEntries, Fault> {
    entries_of_with_mode(hooks, dut, pooled, Metering::All)
}

/// Like [`entries_of`], publishing `Source` paths only for devices metered
/// under `mode`.
pub fn entries_of_with_mode<'a>(
    hooks: Option<&dyn HooksSource>,
    dut: impl Into<Under<'a>>,
    pooled: &Pooled,
    mode: Metering,
) -> Result<ElectromigrationEntries, Fault> {
    let dut = dut.into();
    let mut found = ElectromigrationEntries {
        extracted: dut.extracted.is_some(),
        pex: dut.extracted.and_then(|found| found.pex.clone()).into(),
        ..Default::default()
    };
    for (index, entry) in pooled.logical.iter().enumerate() {
        let Measure::Period(name) = &entry.measure else {
            continue;
        };
        let at = published::At {
            logical: entry.id.clone(),
            condition: MessageField::some(published_condition(&entry.condition)),
            stored: stored_id(pooled.of[index]),
            ..Default::default()
        };
        match found.activities.iter_mut().find(|a| &a.name == name) {
            Some(activity) => activity.conditions.push(at),
            None => found.activities.push(published::Activity {
                name: name.clone(),
                conditions: vec![at],
                ..Default::default()
            }),
        }
    }
    for k in 0..pooled.stored.len() {
        let own = pooled.own(k);
        let Measure::Period(name) = &own.measure else {
            continue;
        };
        let hooks = hooks.ok_or_else(|| no_spec(own))?;
        let testbench = period(hooks, name, &own.condition)?
            .fixture
            .testbench
            .as_option()
            .cloned()
            .unwrap_or_default();
        let paths = metered_paths_with_mode(&testbench, dut, mode)?
            .into_iter()
            .map(|found| published::Path {
                path: found.path,
                vector: Some(match found.vector {
                    MeteredVector::Net(net) => path::Vector::Net(net),
                    MeteredVector::Source(source) => path::Vector::Source(source),
                    MeteredVector::Sources(sources) => {
                        path::Vector::Sources(Box::new(published::Sources {
                            sources,
                            ..Default::default()
                        }))
                    }
                    MeteredVector::Mean(terms) => path::Vector::Mean(Box::new(published::Mean {
                        terms: terms
                            .into_iter()
                            .map(|(net, weight)| published::mean::Term {
                                net,
                                weight,
                                ..Default::default()
                            })
                            .collect(),
                        ..Default::default()
                    })),
                    MeteredVector::Reading(net) => path::Vector::Reading(net),
                }),
                ..Default::default()
            })
            .collect();
        found.stored.push(published::Stored {
            id: stored_id(k),
            activity: name.clone(),
            condition: MessageField::some(published_condition(&own.condition)),
            paths,
            ..Default::default()
        });
    }
    Ok(found)
}

/// The electromigration check's measurements of a block's DC states and
/// activities, of its spec's hooks, `hooks`, none of a block without a
/// spec, whose block under test is `dut` (simulation.py's `_DcTerminals`
/// and `_ActivityTerminals`).
pub struct Electromigration<'g> {
    pub hooks: Option<Box<dyn HooksSource + 'g>>,
    pub dut: Under<'g>,
    pub metering: Metering,
}

impl Measuring for Electromigration<'_> {
    fn prepare(&self, entry: &Entry) -> Result<Start, Fault> {
        start_with_mode(held(&self.hooks, entry)?, self.dut, entry, self.metering)
    }

    fn passives(&self, simulations: &[Simulation]) -> PassiveKinds {
        passive_kinds_of(simulations, |bench| passive_kinds(bench, self.dut))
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
                let annotated = annotated_cards(&held, self.dut);
                let fixture = compile::Fixture {
                    testbench: MessageField::some(held),
                    annotated,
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

    fn published(&self, pooled: &Pooled) -> Result<Vec<u8>, Fault> {
        use buffa::Message;
        Ok(
            entries_of_with_mode(self.hooks.as_deref(), self.dut, pooled, self.metering)?
                .encode_to_vec(),
        )
    }
}

/// The planner of the electromigration check's pool, on `argv`, its
/// arguments after its name (plan.py's `main`).
///
/// # Safety
///
/// No file under the results' directories that `argv` names may be
/// modified or truncated while this runs, as it reads plots through maps of
/// their files (`spec_decode::results`'s account).
pub unsafe fn main(argv: &[String]) -> std::process::ExitCode {
    main_of("plan", argv, |argv| {
        let run = Planning::parse(argv, "answers", 2)?;
        // SAFETY: this function's own contract, of `run`'s results.
        Ok(unsafe {
            planned(
                &run,
                Kind::ELECTROMIGRATION,
                DcTerminalsState::FULL_NAME,
                |given| {
                    // Its limits first, as the Python filled them before it built
                    // the block's spec, and failed where they don't read.
                    let tech = given.tech()?;
                    let metering = if given.circuit_only {
                        Metering::ResistorsOnly
                    } else {
                        Metering::All
                    };
                    let measured = Electromigration {
                        hooks: given.boxed_hooks()?,
                        dut: given.under(),
                        metering,
                    };
                    let found = conditions(given, measured.hooks.as_deref(), || Ok(tech))?;
                    let catalog = pooled_with_mode(
                        measured.hooks.as_deref(),
                        given.under(),
                        &found,
                        &given.facts,
                        metering,
                    );
                    Ok((Box::new(measured) as Box<dyn Measuring + '_>, catalog))
                },
                EXCEEDED,
            )
        })
    })
}

#[cfg(test)]
#[path = "em_plan_tests.rs"]
mod tests;
