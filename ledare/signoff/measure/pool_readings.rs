// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The readings of the checks that read the electromigration check's pool,
//! each check's file of what it reads of the pool and of the block's spec
//! (readings.proto's `PoolReadings`, and of the hot carrier check, which
//! reads a pool of its own, channel_readings.proto's `HotCarriersReadings`),
//! as `//ledare/signoff:pool_readings_rust` writes them, the Python's
//! ledare/signoff/pool_readings.py:
//!
//!     pool_readings_rust --block=<label> --pdk=<name> --descriptor=<path>
//!         --circuit=<path> [--spec-file=<path> --requirements-file=<path>]
//!         --parameters-file=<path> --pool-answers=<path>
//!         [--stress-coefficients=<path> ...] [--max-conditions=<n>]
//!         [--declarations=<path>]
//!         [--child=<field>|<target>|<identity>|<path> ...]
//!         --simulation-manifest=<path> [--simulation-results=<path> ...]
//!         [--simulation-mismatch-results=<path> ...]
//!         [--channel-manifest=<path> --channel-results=<path> ...]
//!         --readings=<check>=<path> ...
//!
//! What each check reads is `READERS`'. Each pool is bound once, where a
//! check first reads it: each entry's sessions' results read in turn, each
//! held to its read-back of the stress and then decoded, and read, an
//! activity's period of its transient's plot, which is then dropped, so that
//! no more than one session's plot is held at once. What reading the pool
//! raises that a check reports, pool_measuring.py's `ERRORS`, is the
//! check's `error`; what readings.py's `FAILURES` names, of its class
//! exactly, its `failure`, as the hot carrier check's channels' failure is
//! of channel_readings.py's; anything else fails the action, as it would
//! have failed the check's.

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::fmt::Display;
use std::hash::Hash;
use std::io::Write;
use std::path::PathBuf;
use std::rc::Rc;

use buffa::{Message, MessageField};
use channel_readings_rust_proto::ledare::HotCarriersReadings;
use circuit_rust_proto::ledare::Package;
use dc_terminals_rust_proto::ledare::DcTerminalsState;
use declarations_rust_proto::ledare::procedural::Declarations;
use declarations_rust_proto::ledare::procedural::part::Part as DeclaredPart;
use preparation_rust_proto::ledare::spec::{Preparation, PreparedInvocation};
use readings_rust_proto::ledare::PoolReadings;
use readings_rust_proto::ledare::pool_readings::{
    Activity, Cycled, CycledDevice, CycledTerminal, Declared, Held, HeldDevice, Reading, State,
    reading::Measured,
};
use signoff_readings::{Class, Dict, Failure, Raised};
use spec_decode::results::Results;

use crate::em_plan::{dc_state, period};
use crate::layout_pool::{Entry, Flags, Given, Measure, POOL_FLAGS, main_of};
use signoff_measure::extract::{Analysis, channels_of, metered_currents, metered_voltages};
use signoff_measure::hooks::{DeclaredSpec, HooksSource, conditions_of, use_of};
use signoff_measure::identity::pool_identity::Kind;
use signoff_prepared::upb_maps;
use signoff_prepared::{Cells, Fault, data_of, decoded, read, validate, value_error};

/// What a check reads of the pool and of the spec, beside what the spec
/// declares and the conditions of its use: the currents, the terminals'
/// voltages, either of the DC states alone or of the activities' periods
/// too; the channels of its own pool; the spec's block under test; which
/// states and activities hold an input above its mirror image, and why
/// none does; and the children of a parent (pool_readings.py's `Reads`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Reads {
    pub currents: bool,
    pub voltages: bool,
    pub periods: bool,
    pub channels: bool,
    pub dut: bool,
    pub steering: bool,
    pub children: bool,
}

/// What reads `currents` and `voltages` of the DC states and the activities'
/// periods, and nothing else.
const fn reads(currents: bool, voltages: bool) -> Reads {
    Reads {
        currents,
        voltages,
        periods: true,
        channels: false,
        dut: false,
        steering: false,
        children: false,
    }
}

/// Each check that reads the pool, by its key in ledare.bzl's
/// `_POOL_CHECKS`, with what it reads (pool_readings.py's `READERS`).
pub const READERS: [(&str, Reads); 9] = [
    (
        "diode_bias",
        Reads {
            dut: true,
            ..reads(false, true)
        },
    ),
    (
        "electromigration",
        Reads {
            steering: true,
            children: true,
            ..reads(true, false)
        },
    ),
    (
        "high_voltage_wells",
        Reads {
            dut: true,
            ..reads(false, true)
        },
    ),
    // Each DC state's currents and voltages, and each activity's channels.
    (
        "hot_carriers",
        Reads {
            periods: false,
            channels: true,
            dut: true,
            ..reads(true, true)
        },
    ),
    // The DC states' currents alone, as the poly checks hold no
    // activity's.
    (
        "narrow_poly",
        Reads {
            periods: false,
            ..reads(true, false)
        },
    ),
    (
        "poly_currents",
        Reads {
            periods: false,
            ..reads(true, false)
        },
    ),
    (
        "preferred_resistor_currents",
        Reads {
            dut: true,
            ..reads(true, false)
        },
    ),
    (
        "resistor_currents",
        Reads {
            dut: true,
            ..reads(true, false)
        },
    ),
    (
        "voltages",
        Reads {
            dut: true,
            ..reads(false, true)
        },
    ),
];

/// What `check` reads; refused where it is no check that reads the pool.
pub fn reads_of(check: &str) -> Result<Reads, Fault> {
    READERS
        .iter()
        .find(|(name, _)| *name == check)
        .map(|(_, found)| *found)
        .ok_or_else(|| {
            let checks: Vec<&str> = READERS.iter().map(|(name, _)| *name).collect();
            value_error(format!(
                "{check} is no check that reads the pool (its checks: {})",
                checks.join(", ")
            ))
        })
}

/// What reading the pool may raise that fails a check's action where it
/// reads the pool, and no other's, by the name that its readings record it
/// by (readings.py's `FAILURES`).
pub const FAILURES: [Class; 4] = [
    Class::ValueError,
    Class::KeyError,
    Class::IndexError,
    Class::DecodeError,
];

/// What reading the pool of channels may raise that fails the hot carrier
/// check's action where it reads the channels (channel_readings.py's
/// `FAILURES`).
pub const CHANNEL_FAILURES: [Class; 6] = [
    Class::ValueError,
    Class::KeyError,
    Class::IndexError,
    Class::DecodeError,
    Class::ChannelsError,
    Class::RawFileError,
];

/// How a check's readings record what reading a pool raised: what the check
/// reports, its `error`; or a failure of its class's name and words.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Record {
    Error(String),
    Failure(String, String),
}

/// `fault` as a check's readings record it, a failure of a class of
/// `failures` exactly (pool_readings.py's `_recorded`), or of the action's,
/// anything else.
pub fn recorded(fault: Fault, failures: &[Class], reported: bool) -> Result<Record, Fault> {
    match fault {
        Fault::Reported(words) if reported => Ok(Record::Error(words)),
        Fault::Raised(raised) if failures.contains(&raised.class) => Ok(Record::Failure(
            raised.class.name().to_string(),
            raised.words,
        )),
        other => Err(other),
    }
}

/// What `declared`, a spec's, declares and refuses of what a check reads,
/// with its steered states where the check reads them (`steering`)
/// (pool_readings.py's `declared_part`).
pub fn declared_part(declared: &DeclaredSpec, steering: bool) -> Declared {
    Declared {
        states: declared
            .states
            .iter()
            .map(|state| State {
                name: state.name.clone(),
                steered: state.steered.clone().filter(|_| steering),
                ..Default::default()
            })
            .collect(),
        activities: declared
            .activities
            .iter()
            .map(|found| Activity {
                name: found.name.clone(),
                steered: if steering {
                    found.steered.clone()
                } else {
                    Vec::new()
                },
                ..Default::default()
            })
            .collect(),
        no_operating_point: declared.no_dc_state.clone(),
        no_activity: declared.no_activity.clone(),
        no_steering: declared.no_steering.clone().filter(|_| steering),
        ..Default::default()
    }
}

/// A parent's child, as the action names it
/// (`--child=<field>|<target>|<identity>|<path>`, ledare/child.py):
/// the field of the parent's parameters that it fills, its target, its
/// generator's identity, the bytes of its file, which the program compares
/// (`generator_identity_action` in ledare/schematic/procedural/script.bzl,
/// one set of bytes for one identity), and its parameters on the process,
/// the bytes of their file.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Child {
    pub field: String,
    pub target: String,
    pub generator: Vec<u8>,
    pub parameters: Vec<u8>,
}

/// The target of the child that each instance of the block's own module
/// places, by instance, of its schematic's `declarations`, as
/// pool_readings.py's `children_of` finds it: the first of `children`, in
/// their order, of the generator and the parameters that the instance's own
/// child has, the child of the field that the declarations name it by; so
/// two fields of one generator and one parameters, as a block and a variant
/// of other requirements alone, name the first's target for both. A
/// variant gives no child's field parameters of its own (params' merge), so
/// that an instance's parameters are its field's child's.
pub fn children_of(
    declarations: Option<&Declarations>,
    children: &[Child],
) -> BTreeMap<String, String> {
    let mut found = BTreeMap::new();
    for part in declarations.map_or(&[][..], |d| d.parts.as_slice()) {
        let Some(DeclaredPart::Instance(instance)) = &part.part else {
            continue;
        };
        let Some(own) = children.iter().find(|c| c.field == instance.child) else {
            continue;
        };
        let first = children
            .iter()
            .find(|c| c.generator == own.generator && c.parameters == own.parameters)
            .unwrap_or(own);
        found.insert(part.name.clone(), first.target.clone());
    }
    found
}

/// A readings' children, field 9, which buffa's message holds unordered,
/// each instance by its name with its child's target, in upb's order
/// (readings.proto's `PoolReadings.children`).
pub fn children_bytes(children: &BTreeMap<String, String>) -> Vec<u8> {
    let mut out = Vec::new();
    upb_maps::map(
        9,
        children,
        |target, entry| upb_maps::delimited(2, target.as_bytes(), entry),
        &mut out,
    );
    out
}

/// `check`'s readings of the block's spec, `hooks`' (none for a block
/// without one), of `given`'s target on its PDK, but the pool's part: what
/// the spec declares and refuses, the conditions of its use apart from the
/// PDK's limits (`use_of`), and, where the check reads them, the block under
/// test and its children's targets, of `children`, which the readings hold
/// beside the message, as buffa's map is unordered (pool_readings.py's
/// `base`).
pub fn base(
    hooks: Option<&dyn HooksSource>,
    given: &Given,
    check: &str,
    children: &BTreeMap<String, String>,
) -> Result<(PoolReadings, BTreeMap<String, String>), Fault> {
    let reads = reads_of(check)?;
    let Some(hooks) = hooks else {
        return Ok((PoolReadings::default(), BTreeMap::new()));
    };
    let mut found = PoolReadings {
        spec: true,
        declared: MessageField::some(declared_part(hooks.declared(), reads.steering)),
        ..Default::default()
    };
    if let Some(stated) = use_of(hooks, &given.block, &given.pdk)? {
        found.r#use = MessageField::some(stated);
    }
    if reads.dut {
        found.dut = MessageField::some(given.circuit.clone());
    }
    let children = if reads.children {
        children.clone()
    } else {
        BTreeMap::new()
    };
    Ok((found, children))
}

/// A DC state or an activity, by its name, at a condition, by its words,
/// as a reading names it (electromigration/at.py's `At`).
type At = (String, String);

/// The values of each terminal of each device, by device and terminal in
/// the order of their names, as the readings record them (`by_name`).
type Terminals<T> = BTreeMap<String, BTreeMap<String, T>>;

/// A dict of the Python's, by device and terminal, in their names' order.
fn by_name<T>(found: Dict<String, Dict<String, T>>) -> Terminals<T> {
    found
        .into_iter()
        .map(|(device, terminals)| (device, terminals.into_iter().collect()))
        .collect()
}

/// The check's error where `ats` holds a DC state or an activity twice at
/// one condition, as `Condition.describe` says two alike, whose currents
/// one entry would keep (simulation.py's `_once`): each pair counted in a
/// map, so compared about once, not with every other pair. Of any pair of
/// names, as its test counts how often they're compared.
fn once<S, C>(ats: &[(S, C)]) -> Result<(), Fault>
where
    S: Eq + Hash + Display,
    C: Eq + Hash + Display,
{
    let mut counted: HashMap<&(S, C), usize> = HashMap::new();
    for found in ats {
        *counted.entry(found).or_default() += 1;
    }
    let twice: BTreeSet<String> = counted
        .into_iter()
        .filter(|(_, count)| *count > 1)
        .map(|((state, condition), _)| format!("{state} at {condition}"))
        .collect();
    if twice.is_empty() {
        return Ok(());
    }
    Err(Fault::Reported(format!(
        "the DC states or the activities are simulated twice at one condition: {}",
        twice.into_iter().collect::<Vec<_>>().join(", ")
    )))
}

/// A pool of a check of a layout, as its readings read it: its last
/// stage's plan, its results, the coefficients that hold its sessions'
/// read-backs, and the identity and the entries that its plan is of.
pub struct Pool<'p> {
    pub planned: Preparation,
    pub results: Results,
    pub cells: &'p Cells,
    pub identity: String,
    pub entries: Vec<Entry>,
}

/// Each entry of `pool`, its plan held to it, every measurement complete,
/// and bound to its results, each entry's sessions read and held to their
/// read-backs in turn, which `read` reads as each is bound, in the pool's
/// order, what fails to bind it stopping it (preparation.py's
/// `Catalog.bind`, its measurements' readers after it).
fn bind(
    pool: &mut Pool<'_>,
    mut read: impl FnMut(&Entry, At, &PreparedInvocation, &[Vec<Analysis>]) -> Result<(), Fault>,
) -> Result<(), Fault> {
    let ids: Vec<String> = pool.entries.iter().map(|e| e.id.clone()).collect();
    let found = validate(&pool.planned, &pool.identity, &ids, true)?;
    for entry in &pool.entries {
        let invocation = found[entry.id.as_str()];
        let data = data_of(invocation, &mut pool.results, pool.cells)?;
        let at = (
            entry.measure.name().to_string(),
            entry.condition.described.clone(),
        );
        read(entry, at, invocation, &data)?;
    }
    Ok(())
}

/// The DC state's state that `invocation` keeps, as preparation.py's
/// `data_of` binds it: one that doesn't decode fails to bind; one of no
/// type, or of another, is refused where a check reads it, as `state_as`
/// refuses it.
fn bound_state(invocation: &PreparedInvocation) -> Result<Result<DcTerminalsState, Fault>, Fault> {
    let state = invocation.state.as_option().cloned().unwrap_or_default();
    if state.type_name != <DcTerminalsState as buffa::MessageName>::FULL_NAME {
        return Ok(Err(Fault::Raised(Raised::new(
            Class::TypeError,
            "expected workflow state DcTerminalsState",
        ))));
    }
    Ok(Ok(dc_state(&state)?))
}

/// The first analysis of the first session of `data`.
fn first(data: &[Vec<Analysis>]) -> Result<&Analysis, Fault> {
    data.first()
        .and_then(|session| session.first())
        .ok_or_else(|| Fault::Raised(Raised::new(Class::IndexError, "tuple index out of range")))
}

/// An activity's period, as the checks read it: its times, and each
/// terminal's current and voltage at them (simulation.py's
/// `ActivityTerminals`).
#[derive(Clone, Debug, PartialEq)]
struct Period {
    times: Vec<f64>,
    currents: Terminals<Vec<f64>>,
    volts: Terminals<Vec<f64>>,
}

/// The period of `entry`'s activity of `data`, its transient of the metered
/// testbench of `hooks`' activity, whose block under test is `dut`
/// (simulation.py's `_ActivityTerminals.terminals` and
/// `activity_terminals`).
fn period_of(
    hooks: &dyn HooksSource,
    dut: &Package,
    entry: &Entry,
    data: &[Vec<Analysis>],
) -> Result<Period, Fault> {
    let built = period(hooks, entry.measure.name(), &entry.condition)?;
    let bench = built
        .fixture
        .testbench
        .as_option()
        .cloned()
        .unwrap_or_default();
    let result = first(data)?;
    let (times, currents) = signoff_measure::extract::period(
        &result.x()?,
        &metered_currents(&bench, dut, result)?,
        built.start_s,
        built.stop_s,
    )?;
    let (_, volts) = signoff_measure::extract::period(
        &result.x()?,
        &metered_voltages(&bench, dut, result)?,
        built.start_s,
        built.stop_s,
    )?;
    Ok(Period {
        times,
        currents: by_name(currents),
        volts: by_name(volts),
    })
}

/// A DC state's values, `Currents` or `Voltages`, as the readings record
/// them (readings.py's `held`).
fn held(values: &Terminals<f64>) -> Measured {
    Measured::Held(Box::new(Held {
        devices: values
            .iter()
            .map(|(device, terminals)| HeldDevice {
                name: device.clone(),
                terminals: terminals.keys().cloned().collect(),
                values: terminals.values().copied().collect(),
                ..Default::default()
            })
            .collect(),
        ..Default::default()
    }))
}

/// A period's values, each device's terminals in their order, as the
/// readings record them (readings.py's `cycled`).
fn cycled<'v>(
    times: &[f64],
    devices: impl Iterator<Item = (&'v String, Vec<(&'v str, &'v Vec<f64>)>)>,
) -> Measured {
    Measured::Cycled(Box::new(Cycled {
        times: times.to_vec(),
        devices: devices
            .map(|(device, terminals)| CycledDevice {
                name: device.clone(),
                terminals: terminals
                    .into_iter()
                    .map(|(terminal, values)| CycledTerminal {
                        name: terminal.to_string(),
                        values: values.clone(),
                        ..Default::default()
                    })
                    .collect(),
                ..Default::default()
            })
            .collect(),
        ..Default::default()
    }))
}

/// `values` as `cycled` takes them, each device's terminals in their
/// names' order.
fn terminals(
    values: &Terminals<Vec<f64>>,
) -> impl Iterator<Item = (&String, Vec<(&str, &Vec<f64>)>)> {
    values.iter().map(|(device, terminals)| {
        (
            device,
            terminals
                .iter()
                .map(|(terminal, series)| (terminal.as_str(), series))
                .collect(),
        )
    })
}

/// A reading of `at`, of `measured`, as the repeated field `number` of the
/// readings holds it.
fn record((state, condition): &At, measured: Measured, number: u32, into: &mut Vec<u8>) {
    let found = Reading {
        state: state.clone(),
        condition: condition.clone(),
        measured: Some(measured),
        ..Default::default()
    };
    upb_maps::delimited(number, &found.encode_to_vec(), into);
}

/// Of a sequence of readings that a check reads in turn, the DC states and
/// the activities at their conditions, `ats`, which none may hold twice, and
/// the first that failed to read, or each one's reading's bytes, of each
/// repeated field that holds them (`record`), as the Python read them in
/// turn, stopping at the first that raised.
#[derive(Default)]
struct Sequence {
    ats: Vec<At>,
    failed: Option<Fault>,
    records: Vec<u8>,
    shared: Bytes,
}

impl Sequence {
    /// `at`'s reading, `found`, of what `measured` makes of it, as the
    /// repeated field `number`.
    fn push<T>(
        &mut self,
        at: &At,
        found: &Result<T, Fault>,
        number: u32,
        measured: impl FnOnce(&T) -> Measured,
    ) {
        self.ats.push(at.clone());
        if self.failed.is_some() {
            return;
        }
        match found {
            Ok(value) => record(at, measured(value), number, &mut self.records),
            Err(fault) => {
                self.failed = Some(fault.clone());
                self.records = Vec::new();
            }
        }
    }

    /// Its readings' bytes, or why not: an entry twice, before any reading
    /// that raised, as `_once` holds them before they are read.
    fn read(&self) -> Result<Bytes, Fault> {
        once(&self.ats)?;
        match &self.failed {
            Some(fault) => Err(fault.clone()),
            None => Ok(self.shared.clone()),
        }
    }

    /// Its records, shared from now on by the parts that hold them.
    fn share(&mut self) {
        self.shared = Rc::new(std::mem::take(&mut self.records));
    }
}

/// Bytes that several checks' files share.
type Bytes = Rc<Vec<u8>>;

/// What the checks read of the electromigration check's pool, each entry
/// bound and read once, in the pool's order, and written as each is read,
/// so that no more than one session's plot is held at once: each DC state's
/// currents and each activity's over its period, of the checks that read
/// periods and of those that read the DC states alone (simulation.py's
/// `prepared`), and each DC state's terminals' voltages and each activity's
/// (`voltages`).
#[derive(Default)]
struct Read {
    currents: Sequence,
    held_currents: Sequence,
    held_voltages: Sequence,
    cycled_voltages: Sequence,
}

impl Read {
    /// Of `pool`, of the spec's hooks `hooks` and its block under test
    /// `dut`, bound and read; what fails to bind it.
    fn of(pool: &mut Pool<'_>, hooks: &dyn HooksSource, dut: &Package) -> Result<Read, Fault> {
        let mut found = Read::default();
        bind(pool, |entry, at, invocation, data| {
            match &entry.measure {
                Measure::Terminals(_) => {
                    let state = bound_state(invocation)?;
                    let currents = |state: &DcTerminalsState| -> Measured {
                        held(
                            &state
                                .currents
                                .iter()
                                .map(|(device, found)| (device.clone(), found.amperes.clone()))
                                .collect(),
                        )
                    };
                    found.currents.push(&at, &state, 6, currents);
                    found.held_currents.push(&at, &state, 6, currents);
                    found.held_voltages.push(&at, &state, 7, |state| {
                        held(
                            &state
                                .voltages
                                .iter()
                                .map(|(device, found)| (device.clone(), found.volts.clone()))
                                .collect(),
                        )
                    });
                }
                _ => {
                    let period = period_of(hooks, dut, entry, data);
                    found.currents.push(&at, &period, 6, |period| {
                        cycled(&period.times, terminals(&period.currents))
                    });
                    found.cycled_voltages.push(&at, &period, 7, |period| {
                        cycled(&period.times, terminals(&period.volts))
                    });
                    // The checks that read the DC states alone read every
                    // activity's currents too, as the Python's `prepared`
                    // did before it kept the states', so what an activity
                    // raised is theirs.
                    found.held_currents.ats.push(at);
                    if found.held_currents.failed.is_none()
                        && let Err(fault) = &period
                    {
                        found.held_currents.failed = Some(fault.clone());
                        found.held_currents.records = Vec::new();
                    }
                }
            }
            Ok(())
        })?;
        for sequence in [
            &mut found.currents,
            &mut found.held_currents,
            &mut found.held_voltages,
            &mut found.cycled_voltages,
        ] {
            sequence.share();
        }
        Ok(found)
    }

    /// The pool's part of the readings of a check that reads `reads`: of
    /// the currents, then the voltages, those of the DC states alone where
    /// it reads no periods (pool_readings.py's `_part`).
    fn part(&self, reads: Reads) -> Result<Part, Fault> {
        let kept = (|| -> Result<Vec<Bytes>, Fault> {
            let mut records = Vec::new();
            if reads.currents {
                let currents = if reads.periods {
                    &self.currents
                } else {
                    &self.held_currents
                };
                records.push(currents.read()?);
            }
            if reads.voltages {
                records.push(self.held_voltages.read()?);
                let cycled = self.cycled_voltages.read()?;
                if reads.periods {
                    records.push(cycled);
                }
            }
            Ok(records)
        })();
        match kept {
            Ok(records) => Ok(Part::read(records)),
            Err(fault) => Ok(Part::recorded(recorded(fault, &FAILURES, true)?)),
        }
    }
}

/// A pool's part of a check's readings, its bytes: its fields before the
/// children's, `read`, the currents, the voltages and the error, and after
/// them its failure; and whether it read the pool and raised nothing, after
/// which the hot carrier check reads its channels.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Part {
    head: Vec<Bytes>,
    tail: Bytes,
    clean: bool,
}

impl Part {
    /// Of a pool read, its readings' records.
    fn read(records: Vec<Bytes>) -> Part {
        let read = PoolReadings {
            read: true,
            ..Default::default()
        }
        .encode_to_vec();
        let mut head = vec![Rc::new(read)];
        head.extend(records);
        Part {
            head,
            tail: Bytes::default(),
            clean: true,
        }
    }

    /// Of a pool that raised what the readings record.
    fn recorded(record: Record) -> Part {
        let (head, tail) = match record {
            Record::Error(words) => (
                PoolReadings {
                    read: true,
                    error: words,
                    ..Default::default()
                },
                PoolReadings::default(),
            ),
            Record::Failure(class, words) => (
                PoolReadings {
                    read: true,
                    ..Default::default()
                },
                PoolReadings {
                    failure: words,
                    failure_type: class,
                    ..Default::default()
                },
            ),
        };
        Part {
            head: vec![Rc::new(head.encode_to_vec())],
            tail: Rc::new(tail.encode_to_vec()),
            clean: false,
        }
    }
}

/// Each activity's channels at each condition, of the hot carrier check's
/// own pool of channels, `pool`, each bound and read in turn, an activity at
/// a condition twice refused, as the readings record them, each MOSFET's
/// channel current, "id", then its drain's and its source's voltages, "d"
/// and "s" (channels.py's `bound`, `readings` and `channels_from`,
/// channel_readings.py's `channels_part`): their bytes, as the repeated
/// field 2 of `HotCarriersReadings` holds them.
pub fn channels(
    mut pool: Pool<'_>,
    hooks: &dyn HooksSource,
    dut: &Package,
) -> Result<Vec<u8>, Fault> {
    let mut seen = BTreeSet::new();
    let mut found = Sequence::default();
    bind(&mut pool, |entry, at, _, data| {
        let read = (|| -> Result<_, Fault> {
            let built = period(hooks, entry.measure.name(), &entry.condition)?;
            let bench = built
                .fixture
                .testbench
                .as_option()
                .cloned()
                .unwrap_or_default();
            Ok(channels_of(
                &bench,
                dut,
                first(data)?,
                built.start_s,
                built.stop_s,
            )?)
        })();
        // An activity at a condition twice is refused where it comes, after
        // the readings before it.
        let read = if seen.insert(at.clone()) {
            read
        } else {
            Err(Fault::Raised(Raised::new(
                Class::ChannelsError,
                format!("{} at {} is simulated twice", at.0, at.1),
            )))
        };
        found.push(&at, &read, 2, |period| {
            let channels: BTreeMap<&String, [&Vec<f64>; 3]> = period
                .channels
                .iter()
                .map(|(device, channel)| {
                    (
                        device,
                        [
                            &channel.amperes,
                            &channel.drain_volts,
                            &channel.source_volts,
                        ],
                    )
                })
                .collect();
            cycled(
                &period.times,
                channels
                    .into_iter()
                    .map(|(device, [id, d, s])| (device, vec![("id", id), ("d", d), ("s", s)])),
            )
        });
        Ok(())
    })?;
    match found.failed {
        Some(fault) => Err(fault),
        None => Ok(found.records),
    }
}

/// A check's readings, as its file holds them: what the spec declares and
/// its use, the block under test, its children, and the pool's part; of the
/// hot carrier check, its channels too, or what reading them raised.
#[derive(Clone, Debug, PartialEq)]
pub struct Written {
    base: Vec<u8>,
    children: Vec<u8>,
    part: Part,
    channels: Option<Vec<u8>>,
}

impl Written {
    /// Its readings of the electromigration check's pool, as protobuf's
    /// Python writes them deterministically, in pieces: fields 1 to 4 of the
    /// spec, the pool's part's up to 8, the children, 9, then its failure,
    /// 10 and 11.
    fn pool(&self) -> Vec<&[u8]> {
        let mut pieces = vec![self.base.as_slice()];
        pieces.extend(self.part.head.iter().map(|piece| piece.as_slice()));
        pieces.push(&self.children);
        pieces.push(&self.part.tail);
        pieces
    }

    /// Its file's bytes, in pieces, of the hot carrier check
    /// `HotCarriersReadings`: its readings of the pool, field 1, then its
    /// channels, or their failure, with the length of the pool's first.
    fn pieces(&self) -> (Vec<u8>, Vec<&[u8]>) {
        let pool = self.pool();
        let Some(channels) = &self.channels else {
            return (Vec::new(), pool);
        };
        let mut prefix = Vec::new();
        upb_maps::delimited_head(1, pool.iter().map(|piece| piece.len()).sum(), &mut prefix);
        let mut pieces = pool;
        pieces.push(channels);
        (prefix, pieces)
    }

    /// Its file's bytes.
    pub fn encode(&self) -> Vec<u8> {
        let mut out = Vec::new();
        self.write_to(&mut out).expect("a vector takes every byte");
        out
    }

    /// Its file's bytes, written to `out` as they are, piece by piece.
    pub fn write_to(&self, out: &mut impl std::io::Write) -> std::io::Result<()> {
        let (prefix, pieces) = self.pieces();
        out.write_all(&prefix)?;
        for piece in pieces {
            out.write_all(piece)?;
        }
        Ok(())
    }
}

/// What reads the hot carrier check's pool of channels, where its readings
/// read the channels: none where its action names none.
pub type ChannelPool<'p> = Option<Box<dyn FnOnce() -> Result<Pool<'p>, Fault> + 'p>>;

/// Each of `checks`' readings of the block's spec, `hooks`' (none of a block
/// without one), of `given`'s target, from the electromigration check's
/// pool, `pool`, read once for all of them where the first reads it, and,
/// of the hot carrier check, from its own pool of channels, which
/// `channel_pool` loads where it reads them (pool_readings.py's
/// `written`): none of the pool's where the spec declares no DC state and
/// no activity, or the conditions of its use can't be known at `tech`'s
/// limits, the pool's planning's, which then planned nothing; the entries
/// of each pool those of its planner at the conditions of the use.
pub fn written<'p>(
    given: &'p Given,
    hooks: Option<&dyn HooksSource>,
    tech: &tech::Tech,
    checks: &[String],
    pool: impl FnOnce(Vec<Entry>) -> Pool<'p>,
    channel_pool: impl FnOnce(Vec<Entry>) -> ChannelPool<'p>,
    children: &BTreeMap<String, String>,
) -> Result<Vec<Written>, Fault> {
    let mut found = Vec::with_capacity(checks.len());
    let mut used = false;
    for check in checks {
        let reads = reads_of(check)?;
        let (base, children) = base(hooks, given, check, children)?;
        used |= base.r#use.is_set();
        found.push((
            reads,
            Written {
                base: base.encode_to_vec(),
                children: children_bytes(&children),
                part: Part::default(),
                channels: reads.channels.then(Vec::new),
            },
        ));
    }
    let Some(hooks) = hooks.filter(|_| used) else {
        return Ok(found.into_iter().map(|(_, w)| w).collect());
    };
    let conditions = match conditions_of(hooks, tech, &given.block, &given.pdk) {
        Ok(conditions) => given.planned(conditions),
        Err(Failure::Reported(_)) => return Ok(found.into_iter().map(|(_, w)| w).collect()),
        Err(Failure::Raised(raised)) => return Err(raised.into()),
    };
    // The pool bound and read once, where the first check reads it; what
    // fails to bind it, each check's that reads it.
    let mut pool = pool(crate::em_plan::catalog(Some(hooks), &conditions));
    let read = Read::of(&mut pool, hooks, &given.circuit);
    drop(pool);
    let mut parts: HashMap<Reads, Part> = HashMap::new();
    for (reads, written) in &mut found {
        let of = Reads {
            dut: false,
            steering: false,
            children: false,
            ..*reads
        };
        let part = match parts.entry(of) {
            std::collections::hash_map::Entry::Occupied(found) => found.into_mut(),
            std::collections::hash_map::Entry::Vacant(at) => at.insert(match &read {
                Ok(read) => read.part(of)?,
                Err(fault) => Part::recorded(recorded(fault.clone(), &FAILURES, true)?),
            }),
        };
        written.part = part.clone();
    }
    drop(parts);
    drop(read);
    // The hot carrier check's channels, read where its pool's part read the
    // pool and raised nothing (`_channels_part`).
    let mut channel_pool = Some(channel_pool);
    let entries = crate::channels_plan::catalog(Some(hooks), &conditions);
    for (_, written) in &mut found {
        if written.channels.is_none() || !written.part.clean {
            continue;
        }
        let Some(load) = channel_pool.take() else {
            continue;
        };
        let read = load(entries.clone())
            .ok_or_else(|| {
                value_error(
                    "the hot carrier check reads the channels of its own pool, which isn't given \
                     (--channel-manifest)",
                )
            })
            .and_then(|load| load())
            .and_then(|pool| channels(pool, hooks, &given.circuit));
        written.channels = Some(match read {
            Ok(records) => records,
            Err(fault) => match recorded(fault, &CHANNEL_FAILURES, false)? {
                Record::Failure(class, words) => HotCarriersReadings {
                    failure: words,
                    failure_type: class,
                    ..Default::default()
                }
                .encode_to_vec(),
                Record::Error(_) => unreachable!("the channels record no error of a check's"),
            },
        });
    }
    Ok(found.into_iter().map(|(_, w)| w).collect())
}

/// Each check's file of `--readings=<check>=<path>`, in their order;
/// refused where one isn't so, or names a check twice, or no check that
/// reads the pool (pool_readings.py's `_paths`).
pub fn readings_paths(arguments: &[String]) -> Result<Vec<(String, PathBuf)>, Fault> {
    let mut found: Vec<(String, PathBuf)> = Vec::new();
    for argument in arguments {
        let (check, path) = argument.split_once('=').unwrap_or((argument, ""));
        if path.is_empty() || found.iter().any(|(given, _)| given == check) {
            return Err(value_error(format!(
                "--readings={argument}: give each check's file once"
            )));
        }
        reads_of(check)?;
        found.push((check.to_string(), PathBuf::from(path)));
    }
    Ok(found)
}

/// The children that `--child=<field>|<target>|<identity>|<path>`
/// names, each its field, its target, the path of its generator's identity's
/// file and the path of its parameters' file, as ledare.bzl's
/// `_child_arguments` writes them; refused, in the usage's words, where one
/// isn't so.
pub fn children_arguments(
    arguments: &[String],
) -> Result<Vec<(String, String, PathBuf, PathBuf)>, String> {
    arguments
        .iter()
        .map(
            |argument| match argument.split('|').collect::<Vec<_>>()[..] {
                [field, target, generator, path]
                    if [field, target, generator, path]
                        .iter()
                        .all(|p| !p.is_empty()) =>
                {
                    Ok((
                        field.to_string(),
                        target.to_string(),
                        PathBuf::from(generator),
                        PathBuf::from(path),
                    ))
                }
                _ => Err(format!(
                    "argument --child: {argument:?} isn't <field>|<target>|<identity>|<path>"
                )),
            },
        )
        .collect()
}

/// What the program takes beside a pool's files, `POOL_FLAGS`.
const READINGS_FLAGS: [&str; 9] = [
    "pool-answers",
    "declarations",
    "child",
    "simulation-manifest",
    "simulation-results",
    "simulation-mismatch-results",
    "channel-manifest",
    "channel-results",
    "readings",
];

/// The program of a block's pool's readings action, on `argv`, its
/// arguments after its name (pool_readings.py's `main`).
pub fn main(argv: &[String]) -> std::process::ExitCode {
    main_of("pool_readings", argv, |argv| run(argv, Given::boxed_hooks))
}

/// The program's run on `argv`, of the block's spec's hooks that `hooks`
/// gives of the pool's files, as `main` builds them from its spec of data
/// and a test gives them by hand, as the Python's test patched
/// `block_spec.from_arguments`: the usage's words where `argv` isn't the
/// program's; else what failed the action, or nothing, each check's file
/// written.
pub fn run(
    argv: &[String],
    hooks: impl FnOnce(&Given) -> Result<Option<Box<dyn HooksSource>>, Fault>,
) -> Result<Result<(), Fault>, String> {
    {
        let mut takes: Vec<&str> = POOL_FLAGS.to_vec();
        takes.extend(READINGS_FLAGS);
        let flags = Flags::parse(argv, &takes, &[])?;
        let paths = flags.paths("pool-answers")?;
        if flags.all("readings").is_empty() {
            return Err("the following arguments are required: --readings".to_string());
        }
        let manifest = PathBuf::from(flags.required("simulation-manifest")?);
        let children = children_arguments(flags.all("child"))?;
        let declarations = flags.one("declarations")?.map(PathBuf::from);
        let channel_manifest = flags.one("channel-manifest")?.map(PathBuf::from);
        let paths_of =
            |name: &str| -> Vec<PathBuf> { flags.all(name).iter().map(PathBuf::from).collect() };
        let (results, mismatch, channel_results) = (
            paths_of("simulation-results"),
            paths_of("simulation-mismatch-results"),
            paths_of("channel-results"),
        );
        Ok((|| -> Result<(), Fault> {
            let files = readings_paths(flags.all("readings"))?;
            let given = Given::read(&paths)?;
            let hooks = hooks(&given)?;
            let planned: Preparation = decoded(&read(&manifest)?)?;
            let tech = given.tech()?;
            let declarations = match &declarations {
                Some(path) => Some(decoded::<Declarations>(&read(path)?)?),
                None => None,
            };
            let mut given_children = Vec::with_capacity(children.len());
            for (field, target, generator, path) in &children {
                given_children.push(Child {
                    field: field.clone(),
                    target: target.clone(),
                    generator: read(generator)?,
                    parameters: read(path)?,
                });
            }
            let children = children_of(declarations.as_ref(), &given_children);
            let checks: Vec<String> = files.iter().map(|(check, _)| check.clone()).collect();
            let found = written(
                &given,
                hooks.as_deref(),
                &tech,
                &checks,
                |entries| Pool {
                    results: Results::new(results, mismatch, &planned.combined),
                    planned,
                    cells: &given.cells,
                    identity: given.identity(Kind::ELECTROMIGRATION),
                    entries,
                },
                |entries| -> ChannelPool<'_> {
                    let manifest = channel_manifest?;
                    let given = &given;
                    Some(Box::new(move || {
                        let planned: Preparation = decoded(&read(&manifest)?)?;
                        Ok(Pool {
                            results: Results::new(channel_results, Vec::new(), &planned.combined),
                            planned,
                            cells: &given.cells,
                            identity: given.identity(Kind::CHANNELS),
                            entries,
                        })
                    }))
                },
                &children,
            )?;
            for ((_, path), written) in files.iter().zip(found) {
                let failed = |e: std::io::Error| Fault::Io(format!("{}: {e}", path.display()));
                let mut out = std::io::BufWriter::new(std::fs::File::create(path).map_err(failed)?);
                written.write_to(&mut out).map_err(failed)?;
                out.flush().map_err(failed)?;
            }
            Ok(())
        })())
    }
}

#[cfg(test)]
#[path = "pool_readings_tests.rs"]
mod tests;
