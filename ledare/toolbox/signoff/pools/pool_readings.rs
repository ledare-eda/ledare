// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The readings of the checks that read the electromigration check's pool,
//! each check's file of what it reads of the pool and of the block's spec
//! (readings.proto's `PoolReadings`, and of the hot carrier check,
//! channel_readings.proto's `HotCarriersReadings`, reading MOSFET channel
//! currents from the same electromigration pool), as
//! `//ledare/toolbox/signoff:pool_readings` writes them, the Python's
//! ledare/signoff/pool_readings.py:
//!
//!     pool_readings --block=<label> --pdk=<name> --descriptor=<path>
//!         --circuit=<path> [--spec-file=<path> --requirements-file=<path>]
//!         --parameters-file=<path> --pool-answers=<path>
//!         [--max-conditions=<n>] [--circuit-only] [--declarations=<path>]
//!         [--child=<field>|<target>|<identity>|<path> ...]
//!         --simulation-manifest=<path> [--simulation-compiled=<path> ...]
//!         [--simulation-simulations=<path> ...]
//!         [--simulation-results=<set>=<path> ...]
//!         --readings=<check>=<path> ...
//!
//! What each check reads is `READERS`'. Each pool is bound once, where a
//! check first reads it, its logical entries walked in their order, one for
//! each condition (layout_pool.rs's `Pooled`): each stored entry's
//! sessions' results read in turn where the walk reaches its own logical
//! entry, the first of its group, each held to its read-back of the stress
//! and then mapped, an activity's period of its transient's plot named in
//! the plot's rows, which the readings hold no waveform of
//! (readings.proto's `Stored`; extract.rs's `stored_rows`), or held whole
//! where its rows aren't a range of the plot, and the plot dropped, so that
//! no more than one session's plots are mapped at once and none is copied;
//! a later logical entry of a group shares its own's reading,
//! which the readings record as the position of that reading in the same
//! field as it is written (readings.proto's `Reading.same_as`), in place of
//! its values. A stored entry whose simulation failed, as its session
//! records it, is read as failed, its failure's words its reading at each
//! condition that it stands for (readings.proto's `Reading.failed`), and
//! the walk goes on (proposals/done/looks.md, step 11). What the action decides in the pool's order, it decides in
//! the logical entries': which reading failed first, that nothing is at one
//! condition twice, and an activity's failure that the checks that read
//! the DC states alone take. The encoded records of
//! the three waveform-carrying sequences (`currents`, `cycled_voltages`, and
//! the hot carrier check's `channels`) are spooled as each entry is read to
//! anonymous temporary files beside the first declared `--readings` output
//! (created with `create_new` and unlinked immediately, leaving no named
//! file on disk outside that short window), so those sequences' records do
//! not accumulate in memory; DC-only sequences (`held_currents`,
//! `held_voltages`) and per-entry bookkeeping (`ats`, `seen`) stay in
//! memory. Each check's file is then assembled by reading spooled pieces by
//! position (`read_at`) through a bounded buffer, and the kernel reclaims
//! each anonymous spool when its last handle closes. What reading the pool
//! raises that a check reports, pool_measuring.py's `ERRORS`, is the
//! check's `error`; what readings.py's `FAILURES` names, of its class
//! exactly, its `failure`, as the hot carrier check's channels' failure is
//! of channel_readings.py's; anything else, including a spool I/O error,
//! fails the action, as it would have failed the check's.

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
    Activity, Cycled, CycledDevice, CycledTerminal, Declared, Held, HeldDevice, Reading, Signed,
    State, Stored, StoredDevice, StoredShape, StoredShare, StoredTerminal, StoredWire,
    reading::Measured,
};
use signoff_readings::{Class, Dict, Failure, Raised, shape_of};
use spec_decode::results::raw_plot_of;
use spec_decode::stages::Stages;
use waveforms_read::Waveforms;

use crate::em_plan::{dc_state, period};
use crate::layout_pool::{
    Entry, Flags, Given, Measure, POOL_FLAGS, POOL_SWITCHES, Pooled, main_of, set_directories,
    unread_stages,
};
use crate::spool::{self, Spool};
use signoff_measure::extract::{
    Analysis, Channels, Columns, Mapped, Place, Recipe, Rows, WireColumns, by_device,
    channel_recipes, channels_of, first_value, metered_current_columns_with_mode,
    metered_currents_with_mode, metered_voltage_columns, metered_voltages, stored_rows,
    wired_current_columns, wired_currents,
};
use signoff_measure::extracted::device_of;
use signoff_measure::hooks::{DeclaredSpec, HooksSource, conditions_of, use_of};
use signoff_measure::identity::pool_identity::Kind;
use signoff_measure::transform::{Metering, Under};
use signoff_prepared::{Fault, decoded, failure_of, plots_of, read, validate, value_error};

/// What a check reads of the pool and of the spec, beside what the spec
/// declares and the conditions of its use: the currents, the terminals'
/// voltages, either of the DC states alone or of the activities' periods
/// too; each activity's MOSFET channel currents (from the same pool); the
/// spec's block under test; which states and activities hold an input above
/// its mirror image, and why none does; and the children of a parent
/// (pool_readings.py's `Reads`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Reads {
    pub currents: bool,
    /// Whether the currents of an activity's period of an extraction have what
    /// each net's wiring takes, shared among the terminals on it: of the check
    /// of the wires, whose nets' currents balance by it.
    pub wires: bool,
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
        wires: false,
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
            wires: true,
            steering: true,
            children: true,
            ..reads(true, false)
        },
    ),
    (
        "high_voltage_wells",
        Reads {
            dut: true,
            children: true,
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
            children: true,
            ..reads(true, true)
        },
    ),
    // The DC states' currents alone, as the poly checks hold no
    // activity's.
    (
        "narrow_poly",
        Reads {
            periods: false,
            children: true,
            ..reads(true, false)
        },
    ),
    (
        "poly_currents",
        Reads {
            periods: false,
            children: true,
            ..reads(true, false)
        },
    ),
    (
        "preferred_resistor_currents",
        Reads {
            dut: true,
            children: true,
            ..reads(true, false)
        },
    ),
    (
        "resistor_currents",
        Reads {
            dut: true,
            children: true,
            ..reads(true, false)
        },
    ),
    (
        "voltages",
        Reads {
            dut: true,
            children: true,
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

/// What reading the hot carrier check's activity channels may raise that
/// fails the hot carrier check's action where it reads them
/// (channel_readings.py's `FAILURES`).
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

/// The child target and declared field name for each level-1 instance of the
/// block's own module (`PoolReadings.children` and `PoolReadings.child_fields`).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct PlacedChildren {
    pub targets: BTreeMap<String, String>,
    pub fields: BTreeMap<String, String>,
}

/// The target and declared field name of the child that each level-1 instance
/// of the block's own module places, from its schematic's `declarations`: each
/// instance maps to the exact `--child` entry whose `field` matches
/// `instance.child`, never collapsing two distinct fields that share a
/// generator and parameters.
pub fn children_of(declarations: Option<&Declarations>, children: &[Child]) -> PlacedChildren {
    let mut found = PlacedChildren::default();
    for part in declarations.map_or(&[][..], |d| d.parts.as_slice()) {
        let Some(DeclaredPart::Instance(instance)) = &part.part else {
            continue;
        };
        let Some(own) = children.iter().find(|c| c.field == instance.child) else {
            continue;
        };
        found.targets.insert(part.name.clone(), own.target.clone());
        found.fields.insert(part.name.clone(), own.field.clone());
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

/// A readings' declared child fields, field 13, each instance by its name
/// with its parent's declared child field name, in upb's order
/// (readings.proto's `PoolReadings.child_fields`).
pub fn child_fields_bytes(fields: &BTreeMap<String, String>) -> Vec<u8> {
    let mut out = Vec::new();
    upb_maps::map(
        13,
        fields,
        |field, entry| upb_maps::delimited(2, field.as_bytes(), entry),
        &mut out,
    );
    out
}

/// `check`'s readings of the block's spec, `hooks`' (none for a block
/// without one), of `given`'s target on its PDK, but the pool's part: what
/// the spec declares and refuses, the conditions of its use apart from the
/// PDK's limits (`use_of`), and, where the check reads them, the block under
/// test and its placed children's targets and fields, of `children`, which
/// the readings hold beside the message, as buffa's map is unordered
/// (pool_readings.py's `base`).
pub fn base(
    hooks: Option<&dyn HooksSource>,
    given: &Given,
    check: &str,
    children: &PlacedChildren,
) -> Result<(PoolReadings, PlacedChildren), Fault> {
    let reads = reads_of(check)?;
    let Some(hooks) = hooks else {
        return Ok((PoolReadings::default(), PlacedChildren::default()));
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
        PlacedChildren::default()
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
/// stage's plan, its stages, each index, file of simulations and set's
/// results, and the identity and the catalog, its logical and stored
/// entries, that its plan is of.
pub struct Pool {
    pub planned: Preparation,
    pub stages: Stages,
    pub identity: String,
    pub catalog: Pooled,
}

/// What `bind` gives its reader of a logical entry: of its stored entry's
/// own, the stored entry's invocation, bound, and its sessions' plots,
/// mapped, or, where its simulation failed, the failure's words; of a later
/// logical entry of a group, the position among the logical entries of its
/// stored entry's own, whose reading it shares.
enum Bound<'b> {
    Own(&'b PreparedInvocation, &'b [Vec<Mapped>]),
    Failed(String),
    Same(usize),
}

/// Each logical entry of `pool`, in their order, its plan held to it, every
/// stored entry's measurement complete, and each stored entry bound to its
/// results where the walk reaches its own logical entry, the first of its
/// group, its sessions read and held to their read-backs in turn, which
/// `read` reads as each is bound, what fails to bind it stopping it, words
/// that name an entry naming the logical one (preparation.py's
/// `Catalog.bind`, its measurements' readers after it). `read` is given
/// each logical entry's position, the entry, its state and condition and
/// what it is bound to (`Bound`).
fn bind(
    pool: &mut Pool,
    mut read: impl FnMut(usize, &Entry, At, Bound<'_>) -> Result<(), Fault>,
) -> Result<(), Fault> {
    let Pool {
        planned,
        stages,
        identity,
        catalog,
    } = pool;
    let ids = catalog.ids();
    let found = validate(planned, identity, &ids, true)?;
    for (index, entry) in catalog.logical.iter().enumerate() {
        let at = (
            entry.measure.name().to_string(),
            entry.condition.described.clone(),
        );
        let own = catalog.own_of(index);
        if own != index {
            read(index, entry, at, Bound::Same(own))?;
            continue;
        }
        let invocation = found[ids[catalog.of[index]].as_str()];
        if let Some(words) = failure_of(invocation, stages)? {
            read(index, entry, at, Bound::Failed(words))?;
            continue;
        }
        let data = plots_of(invocation, stages, &entry.id)?;
        read(index, entry, at, Bound::Own(invocation, &data))?;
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

/// The first analysis's plot of the first session of `data`.
fn first(data: &[Vec<Mapped>]) -> Result<&Mapped, Fault> {
    data.first()
        .and_then(|session| session.first())
        .ok_or_else(|| Fault::Raised(Raised::new(Class::IndexError, "tuple index out of range")))
}

/// Where a period is in its plot, as a `Stored` names it: the plot's
/// place, its time column, the first row after the period's start, the
/// start, and the plot's shape, which a report holds the plot that it opens
/// to (`shape_of`).
#[derive(Clone, Debug, PartialEq)]
struct StoredAt {
    place: Place,
    time: usize,
    row: usize,
    start: f64,
    shape: StoredShape,
}

/// A terminal's series of a period that names its plot's rows: its recipe
/// and its first point.
type Named = (Recipe, f64);

/// An activity's period, as the checks read it (simulation.py's
/// `ActivityTerminals`): where its rows are a range of its plot
/// (`stored_rows`), named there, each terminal's current and voltage a
/// column of it with its first point; else held whole, its times and each
/// terminal's current and voltage at them, as `period` chooses them.
#[derive(Clone, Debug, PartialEq)]
enum Period {
    Stored {
        at: StoredAt,
        currents: Terminals<Named>,
        volts: Terminals<Named>,
        /// Of an extraction, the currents with what each net's wiring takes,
        /// and each net's wiring's columns.
        wired: Option<(Terminals<Named>, Vec<Rc<WireColumns>>)>,
    },
    Cycled {
        times: Vec<f64>,
        currents: Terminals<Vec<f64>>,
        volts: Terminals<Vec<f64>>,
        wired: Option<Terminals<Vec<f64>>>,
    },
}

/// A RawFileError of a plot that the reader opened and that doesn't read
/// whole, which no plot that it opened gives.
fn unread_plot(words: String) -> Fault {
    Fault::Raised(Raised::new(Class::RawFileError, words))
}

/// The analysis of `mapped`'s plot read whole, named by its simulation's
/// bindings, as a period held whole reads it.
fn whole(mapped: &Mapped) -> Result<Analysis, Fault> {
    Ok(Analysis::of(
        raw_plot_of(&mapped.plot).map_err(unread_plot)?,
        mapped.names.clone(),
    ))
}

/// Each terminal's recipe of `recipes`, with its first point of `plot`'s
/// period of `rows` from `start`, whose times are its column `time`, by device
/// and terminal in their names' order (`by_name`).
fn named(
    plot: &Waveforms,
    recipes: Dict<String, Dict<String, Recipe>>,
    time: usize,
    rows: Rows,
    start: f64,
) -> Result<Terminals<Named>, Fault> {
    let mut found = Terminals::new();
    for (device, terminals) in by_name(recipes) {
        let mut named = BTreeMap::new();
        for (terminal, recipe) in terminals {
            let first = match recipe {
                Recipe::Zero => 0.0,
                _ => first_value(plot, time, rows, start, |row| recipe.value(plot, row))?,
            };
            named.insert(terminal, (recipe, first));
        }
        found.insert(device, named);
    }
    Ok(found)
}

/// The period of `entry`'s activity of `data`, its transient of the metered
/// testbench of `hooks`' activity, whose block under test is `dut`
/// (simulation.py's `_ActivityTerminals.terminals` and
/// `activity_terminals`): refused as the period held whole is refused, in
/// its order and its words, of the plot's columns and its times, read of
/// the map; then named in the plot where its rows are a range of it, its
/// values read of their batches at the rows that its first points
/// interpolate alone, and else, as of a complex plot, which no transient
/// is, held whole, as `period` chooses its rows.
fn period_of(
    hooks: &dyn HooksSource,
    dut: Under<'_>,
    entry: &Entry,
    data: &[Vec<Mapped>],
    mode: Metering,
) -> Result<Period, Fault> {
    let built = period(hooks, entry.measure.name(), &entry.condition)?;
    let bench = built
        .fixture
        .testbench
        .as_option()
        .cloned()
        .unwrap_or_default();
    let (start, stop) = (built.start_s, built.stop_s);
    let mapped = first(data)?;
    let plot = &mapped.plot;
    if plot.complex() {
        return period_whole(&bench, dut, mapped, start, stop, mode);
    }
    let columns = Columns::of(plot, &mapped.names);
    let time = columns.x()?;
    let currents = by_device(
        metered_current_columns_with_mode(&bench, dut, &columns, mode)?,
        |units| match units[..] {
            [column] => Recipe::Column(column),
            _ => Recipe::Sum(units),
        },
    );
    let Some(rows) = stored_rows(plot, time, start, stop)? else {
        return period_whole(&bench, dut, mapped, start, stop, mode);
    };
    let volts = metered_voltage_columns(&bench, dut, &columns)?;
    let wired = dut
        .extracted
        .map(|extracted| wired_current_columns(dut.circuit, extracted, &columns))
        .transpose()?;
    Ok(Period::Stored {
        at: StoredAt {
            place: mapped.place.clone(),
            time,
            row: rows.row,
            start,
            shape: shape_of(plot),
        },
        currents: named(plot, currents, time, rows, start)?,
        volts: named(plot, volts, time, rows, start)?,
        wired: match wired {
            Some((recipes, wires)) => Some((named(plot, recipes, time, rows, start)?, wires)),
            None => None,
        },
    })
}

/// The period of `mapped`'s plot from `start` to `stop` held whole, of its
/// whole analysis, as it was read before periods named their plots' rows.
fn period_whole(
    bench: &Package,
    dut: Under<'_>,
    mapped: &Mapped,
    start: f64,
    stop: f64,
    mode: Metering,
) -> Result<Period, Fault> {
    let result = whole(mapped)?;
    let currents = by_device(
        metered_currents_with_mode(bench, dut, &result, mode)?,
        summed,
    );
    let (times, currents) = signoff_measure::extract::period(&result.x()?, &currents, start, stop)?;
    let (_, volts) = signoff_measure::extract::period(
        &result.x()?,
        &metered_voltages(bench, dut, &result)?,
        start,
        stop,
    )?;
    let wired = match dut.extracted {
        Some(extracted) => {
            let whole = wired_currents(dut.circuit, extracted, &result)?;
            let (_, kept) = signoff_measure::extract::period(&result.x()?, &whole, start, stop)?;
            Some(by_name(kept))
        }
        None => None,
    };
    Ok(Period::Cycled {
        times,
        currents: by_name(currents),
        volts: by_name(volts),
        wired,
    })
}

/// The sum of `units`, series of one length, at each time.
fn summed(units: Vec<Vec<f64>>) -> Vec<f64> {
    units
        .into_iter()
        .reduce(|mut sum, unit| {
            for (total, value) in sum.iter_mut().zip(unit) {
                *total += value;
            }
            sum
        })
        .unwrap_or_default()
}

impl Period {
    /// Its currents, as the readings record them.
    fn currents(&self) -> Measured {
        match self {
            Period::Stored { at, currents, .. } => stored(at, named_terminals(currents), &[]),
            Period::Cycled {
                times, currents, ..
            } => cycled(times, terminals(currents)),
        }
    }

    /// Its currents with what each net's wiring takes, of an extraction, as the
    /// readings record them; else its currents.
    fn wired(&self) -> Measured {
        match self {
            Period::Stored {
                at,
                wired: Some((currents, wires)),
                ..
            } => stored(at, named_terminals(currents), wires),
            Period::Cycled {
                times,
                wired: Some(currents),
                ..
            } => cycled(times, terminals(currents)),
            Period::Stored { .. } | Period::Cycled { .. } => self.currents(),
        }
    }

    /// Its voltages, as the readings record them.
    fn volts(&self) -> Measured {
        match self {
            Period::Stored { at, volts, .. } => stored(at, named_terminals(volts), &[]),
            Period::Cycled { times, volts, .. } => cycled(times, terminals(volts)),
        }
    }
}

/// A period named in its plot, at `at`, of each device's terminals'
/// recipes and first points in their order, as the readings record it
/// (readings.proto's `Stored`).
fn stored<'v>(
    at: &StoredAt,
    devices: impl Iterator<Item = (&'v String, Vec<(&'v str, Named)>)>,
    wires: &[Rc<WireColumns>],
) -> Measured {
    let index = |n: usize| u32::try_from(n).expect("a plot's columns fit in u32");
    Measured::Stored(Box::new(Stored {
        results: index(at.place.results),
        session: at.place.session.clone(),
        plot: at.place.file.clone(),
        time: index(at.time),
        row: u64::try_from(at.row).expect("a plot's points fit in u64"),
        start: at.start,
        shape: MessageField::some(at.shape.clone()),
        wires: wires
            .iter()
            .map(|wire| StoredWire {
                port: wire.port.into_iter().map(index).collect(),
                taken: wire.taken.iter().copied().map(index).collect(),
                ..Default::default()
            })
            .collect(),
        devices: devices
            .map(|(device, terminals)| StoredDevice {
                name: device.clone(),
                terminals: terminals
                    .into_iter()
                    .map(|(terminal, (recipe, first))| {
                        let mut added = Vec::new();
                        let mut wire = MessageField::none();
                        let (column, signed, zero) = match recipe {
                            Recipe::Zero => (0, MessageField::none(), true),
                            Recipe::Column(column) => (column, MessageField::none(), false),
                            Recipe::Sum(columns) => {
                                added = columns[1..].iter().copied().map(index).collect();
                                (columns[0], MessageField::none(), false)
                            }
                            Recipe::Wired {
                                own, weight, at, ..
                            } => {
                                added = own[1..].iter().copied().map(index).collect();
                                wire = MessageField::some(StoredShare {
                                    wire: index(at),
                                    weight,
                                    ..Default::default()
                                });
                                (own[0], MessageField::none(), false)
                            }
                            Recipe::Signed {
                                magnitude,
                                drain,
                                source,
                            } => (
                                magnitude,
                                MessageField::some(Signed {
                                    drain: drain.map_or(0, index),
                                    source: source.map_or(0, index),
                                    drain_zero: drain.is_none(),
                                    source_zero: source.is_none(),
                                    ..Default::default()
                                }),
                                false,
                            ),
                        };
                        StoredTerminal {
                            name: terminal.to_string(),
                            column: index(column),
                            signed,
                            first,
                            zero,
                            added,
                            wire,
                            ..Default::default()
                        }
                    })
                    .collect(),
                ..Default::default()
            })
            .collect(),
        ..Default::default()
    }))
}

/// `values`, recipes, as `stored` takes them, each device's terminals in
/// their names' order.
fn named_terminals(
    values: &Terminals<Named>,
) -> impl Iterator<Item = (&String, Vec<(&str, Named)>)> {
    values.iter().map(|(device, terminals)| {
        (
            device,
            terminals
                .iter()
                .map(|(terminal, named)| (terminal.as_str(), named.clone()))
                .collect(),
        )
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

/// Writes `at`'s reading, of `measured`, as the repeated field `number` of
/// the readings, into `writer`, dropping the encoded record on return.
fn write_record(
    (state, condition): &At,
    measured: Measured,
    number: u32,
    writer: &mut spool::Writer,
) -> Result<(), Fault> {
    let encoded = Reading {
        state: state.clone(),
        condition: condition.clone(),
        measured: Some(measured),
        ..Default::default()
    }
    .encode_to_vec();
    let mut head = Vec::with_capacity(16);
    upb_maps::delimited_head(number, encoded.len(), &mut head);
    writer
        .append(&head)
        .and_then(|()| writer.append(&encoded))
        .map_err(|error| Fault::Io(error.to_string()))
}

/// Of a sequence of readings that a check reads in turn, the DC states and
/// the activities at their conditions, `ats`, which none may hold twice, and
/// the first that failed to read, or each one's reading's bytes, of each
/// repeated field that holds them (`write_record`), either kept in memory
/// for DC-only sequences or spooled to an anonymous file (`crate::spool`) so
/// those sequences' encoded records do not accumulate in memory, as the
/// Python read them in turn, stopping at the first that raised. Its records
/// begin at the position `offset` of the field as a check's file holds it,
/// after the records that the file holds before them, so that a later
/// logical entry of a group names its own's reading by its position in the
/// field (`same`).
#[derive(Default)]
struct Sequence {
    ats: Vec<At>,
    failed: Option<Fault>,
    writer: spool::Writer,
    shared: spool::Bytes,
    /// The position in the field of its next record.
    next: u32,
    /// Of each logical entry whose reading of values it wrote, by the
    /// entry's position among the pool's logical entries, the reading's
    /// position in the field.
    positions: HashMap<usize, u32>,
}

impl Sequence {
    /// A sequence spooling its encoded records to `spool` under `name`, or
    /// keeping them in memory when `spool` is `None`, its first record at
    /// the position `offset` of its field.
    fn of(spool: Option<&Spool>, name: &'static str, offset: u32) -> Sequence {
        let writer = match spool {
            Some(spool) => spool::Writer::spooled(spool.clone(), name),
            None => spool::Writer::memory(),
        };
        Sequence {
            writer,
            next: offset,
            ..Sequence::default()
        }
    }

    /// The reading of the logical entry `index` at `at`, `found`, of what
    /// `measured` makes of it, as the repeated field `number`, its position
    /// in the field kept for the group's later logical entries; discards
    /// earlier records on the first reading failure and propagates any
    /// spool I/O error.
    fn push<T>(
        &mut self,
        index: usize,
        at: &At,
        found: &Result<T, Fault>,
        number: u32,
        measured: impl FnOnce(&T) -> Measured,
    ) -> Result<(), Fault> {
        self.ats.push(at.clone());
        if self.failed.is_some() {
            return Ok(());
        }
        match found {
            Ok(value) => {
                write_record(at, measured(value), number, &mut self.writer)?;
                self.positions.insert(index, self.next);
                self.next += 1;
                Ok(())
            }
            Err(fault) => {
                self.failed = Some(fault.clone());
                self.writer.discard();
                Ok(())
            }
        }
    }

    /// Writes the logical entry `index`'s reading when `keep` is true, or
    /// only records `at` and any failure of `found` without touching the
    /// writer otherwise.
    fn push_if<T>(
        &mut self,
        keep: bool,
        index: usize,
        at: &At,
        found: &Result<T, Fault>,
        number: u32,
        measured: impl FnOnce(&T) -> Measured,
    ) -> Result<(), Fault> {
        if keep {
            self.push(index, at, found, number, measured)
        } else {
            self.note(at.clone(), found);
            Ok(())
        }
    }

    /// The reading at `at` of a later logical entry of a group, which
    /// shares the reading of the logical entry `own`, its stored entry's
    /// own, an earlier one: as the repeated field `number`, the position of
    /// that reading in the field (`Measured::SameAs`), in place of its
    /// values. Where the sequence has failed, at its own or before it, it
    /// writes nothing, as it keeps the first failure alone.
    fn same(&mut self, at: &At, own: usize, number: u32) -> Result<(), Fault> {
        self.ats.push(at.clone());
        if self.failed.is_some() {
            return Ok(());
        }
        let position = *self
            .positions
            .get(&own)
            .expect("a group's own logical entry's reading, read before its later ones");
        write_record(at, Measured::SameAs(position), number, &mut self.writer)?;
        self.next += 1;
        Ok(())
    }

    /// `same` where `keep` is true, or only records `at` otherwise.
    fn same_if(&mut self, keep: bool, at: &At, own: usize, number: u32) -> Result<(), Fault> {
        if keep {
            self.same(at, own, number)
        } else {
            self.ats.push(at.clone());
            Ok(())
        }
    }

    /// Records `at` and any failure of `found` without writing a reading,
    /// discarding earlier records on the first failure.
    fn note<T>(&mut self, at: At, found: &Result<T, Fault>) {
        self.ats.push(at);
        if self.failed.is_none()
            && let Err(fault) = found
        {
            self.failed = Some(fault.clone());
            self.writer.discard();
        }
    }

    /// Its readings' shared bytes, or why not: an entry twice, before any
    /// reading that raised, as `_once` holds them before they are read.
    fn read(&self) -> Result<spool::Bytes, Fault> {
        once(&self.ats)?;
        match &self.failed {
            Some(fault) => Err(fault.clone()),
            None => Ok(self.shared.clone()),
        }
    }

    /// Finalises its records into shared bytes held by the parts that write
    /// them.
    fn share(&mut self) {
        self.shared = self.writer.finish();
    }

    /// Record bytes held in memory by this sequence (0 when spooled).
    #[cfg(test)]
    fn in_memory_bytes(&self) -> usize {
        self.writer.in_memory_bytes() + self.shared.in_memory_bytes()
    }
}

/// Which waveform-carrying sequences of the electromigration check's pool
/// the requested checks actually write, so unused ones need not be encoded
/// or spooled.
#[derive(Clone, Copy, Debug)]
struct Needed {
    currents: bool,
    wired_currents: bool,
    cycled_voltages: bool,
    channels: bool,
}

/// What the checks read of the electromigration check's pool, each entry
/// bound and read once, in the pool's order, and written as each is read:
/// for the spooled sequences (`currents`, `cycled_voltages`, and `channels`),
/// at most one entry's decoded result, period, and encoded record are in
/// memory at once; the DC-only sequences (`held_currents`, `held_voltages`)
/// and per-entry `ats` bookkeeping remain in memory.
#[derive(Default)]
struct Read {
    currents: Sequence,
    /// As `currents`, of an extraction, with what each net's wiring takes.
    wired_currents: Sequence,
    /// Whether it read `wired_currents`: of an extraction.
    wired: bool,
    held_currents: Sequence,
    /// As `held_currents`, of each unit of each device, which the hot carrier
    /// check reads beside its voltages and its channels.
    unit_currents: Sequence,
    held_voltages: Sequence,
    cycled_voltages: Sequence,
    channels: Sequence,
}

impl Read {
    /// Of `pool`, of the spec's hooks `hooks` and its block under test
    /// `dut`, bound and read, spooling needed waveform sequences into
    /// `spool` when given; returns what fails to bind or spool it.
    fn of(
        pool: &mut Pool,
        hooks: &dyn HooksSource,
        dut: Under<'_>,
        mode: Metering,
        spool: Option<&Spool>,
        needed: Needed,
    ) -> Result<Read, Fault> {
        // A check that reads the periods' voltages holds them after every
        // DC state's, one reading of each logical entry of a DC state.
        let states = pool
            .catalog
            .logical
            .iter()
            .filter(|entry| matches!(entry.measure, Measure::Terminals(_)))
            .count();
        let mut found = Read {
            wired: needed.wired_currents,
            currents: Sequence::of(spool, "currents", 0),
            wired_currents: Sequence::of(spool, "wired_currents", 0),
            cycled_voltages: Sequence::of(
                spool,
                "cycled_voltages",
                u32::try_from(states).expect("a pool's entries fit in u32"),
            ),
            channels: Sequence::of(spool, "channels", 0),
            ..Read::default()
        };
        bind(pool, |index, entry, at, bound| {
            let state = matches!(entry.measure, Measure::Terminals(_));
            let (invocation, data) = match bound {
                Bound::Own(invocation, data) => (invocation, data),
                Bound::Failed(words) => {
                    // Its failure, at each of the readings that read it,
                    // which a group's later logical entries share.
                    let words = Ok::<String, Fault>(words);
                    let failed = |words: &String| Measured::Failed(words.clone());
                    found
                        .currents
                        .push_if(needed.currents, index, &at, &words, 6, failed)?;
                    found.wired_currents.push_if(
                        needed.wired_currents,
                        index,
                        &at,
                        &words,
                        6,
                        failed,
                    )?;
                    if state {
                        if needed.channels {
                            found.unit_currents.push(index, &at, &words, 6, failed)?;
                        }
                        found.held_currents.push(index, &at, &words, 6, failed)?;
                        found.held_voltages.push(index, &at, &words, 7, failed)?;
                    } else {
                        found.cycled_voltages.push_if(
                            needed.cycled_voltages,
                            index,
                            &at,
                            &words,
                            7,
                            failed,
                        )?;
                        found
                            .channels
                            .push_if(needed.channels, index, &at, &words, 2, failed)?;
                        // The checks that read the DC states alone don't
                        // read an activity's failure.
                        found.unit_currents.note(at.clone(), &Ok::<(), Fault>(()));
                        found.held_currents.note(at, &Ok::<(), Fault>(()));
                    }
                    return Ok(());
                }
                Bound::Same(own) => {
                    found.currents.same_if(needed.currents, &at, own, 6)?;
                    found
                        .wired_currents
                        .same_if(needed.wired_currents, &at, own, 6)?;
                    if state {
                        if needed.channels {
                            found.unit_currents.same(&at, own, 6)?;
                        }
                        found.held_currents.same(&at, own, 6)?;
                        found.held_voltages.same(&at, own, 7)?;
                    } else {
                        found
                            .cycled_voltages
                            .same_if(needed.cycled_voltages, &at, own, 7)?;
                        found.channels.same_if(needed.channels, &at, own, 2)?;
                        // As its own's period, read, which `note` took.
                        found.unit_currents.note(at.clone(), &Ok::<(), Fault>(()));
                        found.held_currents.note(at, &Ok::<(), Fault>(()));
                    }
                    return Ok(());
                }
            };
            if state {
                let state = bound_state(invocation)?;
                let currents = |state: &DcTerminalsState| -> Measured {
                    let mut summed: Terminals<f64> = Terminals::new();
                    for (unit, found) in &state.currents {
                        let device = summed.entry(device_of(unit).to_string()).or_default();
                        for (terminal, amperes) in &found.amperes {
                            // One unit's own value, a -0.0 too.
                            device
                                .entry(terminal.clone())
                                .and_modify(|sum| *sum += amperes)
                                .or_insert(*amperes);
                        }
                    }
                    held(&summed)
                };
                if needed.channels {
                    found.unit_currents.push(index, &at, &state, 6, |state| {
                        held(
                            &state
                                .currents
                                .iter()
                                .map(|(unit, found)| (unit.clone(), found.amperes.clone()))
                                .collect(),
                        )
                    })?;
                }
                found
                    .currents
                    .push_if(needed.currents, index, &at, &state, 6, currents)?;
                found.wired_currents.push_if(
                    needed.wired_currents,
                    index,
                    &at,
                    &state,
                    6,
                    currents,
                )?;
                found.held_currents.push(index, &at, &state, 6, currents)?;
                found.held_voltages.push(index, &at, &state, 7, |state| {
                    held(
                        &state
                            .voltages
                            .iter()
                            .map(|(device, found)| (device.clone(), found.volts.clone()))
                            .collect(),
                    )
                })?;
            } else {
                let period = period_of(hooks, dut, entry, data, mode);
                found.currents.push_if(
                    needed.currents,
                    index,
                    &at,
                    &period,
                    6,
                    Period::currents,
                )?;
                found.wired_currents.push_if(
                    needed.wired_currents,
                    index,
                    &at,
                    &period,
                    6,
                    Period::wired,
                )?;
                found.cycled_voltages.push_if(
                    needed.cycled_voltages,
                    index,
                    &at,
                    &period,
                    7,
                    Period::volts,
                )?;
                if needed.channels {
                    let channels = channels_period(hooks, dut, entry, data);
                    found
                        .channels
                        .push(index, &at, &channels, 2, ChannelsPeriod::measured)?;
                }
                // The checks that read the DC states alone read every
                // activity's currents too, as the Python's `prepared` did
                // before it kept the states', so what an activity raised is
                // theirs.
                found.unit_currents.note(at.clone(), &period);
                found.held_currents.note(at, &period);
            }
            Ok(())
        })?;
        for sequence in [
            &mut found.currents,
            &mut found.wired_currents,
            &mut found.held_currents,
            &mut found.unit_currents,
            &mut found.held_voltages,
            &mut found.cycled_voltages,
            &mut found.channels,
        ] {
            sequence.share();
        }
        Ok(found)
    }

    /// The pool's part of the readings of a check that reads `reads`: of
    /// the currents, then the voltages, those of the DC states alone where
    /// it reads no periods (pool_readings.py's `_part`).
    fn part(&self, reads: Reads) -> Result<Part, Fault> {
        let kept = (|| -> Result<Vec<spool::Bytes>, Fault> {
            let mut records = Vec::new();
            if reads.currents {
                let currents = if reads.channels {
                    &self.unit_currents
                } else if reads.wires && reads.periods && self.wired {
                    &self.wired_currents
                } else if reads.periods {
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

/// A pool's part of a check's readings as shared `spool::Bytes` (small
/// pieces in memory, waveform sequences in anonymous spool files): its
/// fields before the children's (`read`, the currents, the voltages and the
/// error) and after them its failure; and whether it read the pool and
/// raised nothing, after which the hot carrier check reads its channels.
#[derive(Clone, Debug, Default)]
pub struct Part {
    head: Vec<spool::Bytes>,
    tail: spool::Bytes,
    clean: bool,
}

impl Part {
    /// Of a pool read, its readings' records.
    fn read(records: Vec<spool::Bytes>) -> Part {
        let read = PoolReadings {
            read: true,
            ..Default::default()
        }
        .encode_to_vec();
        let mut head = vec![spool::Bytes::memory(read)];
        head.extend(records);
        Part {
            head,
            tail: spool::Bytes::default(),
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
            head: vec![spool::Bytes::memory(head.encode_to_vec())],
            tail: spool::Bytes::memory(tail.encode_to_vec()),
            clean: false,
        }
    }
}

/// The terminals of a channel's period, in the order that the readings
/// record them: its current, then its drain's and its source's voltages.
const CHANNEL_TERMINALS: [&str; 3] = ["id", "d", "s"];

/// An activity's channels over its period: named in its plot where its rows
/// are a range of it, each MOSFET's recipes with their first points, by its
/// name; else held whole, as `channels_of` reads them.
#[derive(Clone, Debug, PartialEq)]
enum ChannelsPeriod {
    Stored {
        at: StoredAt,
        devices: BTreeMap<String, [Named; 3]>,
    },
    Cycled(Channels),
}

impl ChannelsPeriod {
    /// The period as the readings record it, each MOSFET in their names'
    /// order, its current, "id", then its drain's and its source's
    /// voltages, "d" and "s".
    fn measured(&self) -> Measured {
        match self {
            ChannelsPeriod::Stored { at, devices } => stored(
                at,
                devices.iter().map(|(device, named)| {
                    (
                        device,
                        CHANNEL_TERMINALS.into_iter().zip(named.clone()).collect(),
                    )
                }),
                &[],
            ),
            ChannelsPeriod::Cycled(period) => {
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
                    channels.into_iter().map(|(device, series)| {
                        (device, CHANNEL_TERMINALS.into_iter().zip(series).collect())
                    }),
                )
            }
        }
    }
}

/// The channels of `entry`'s activity of `data`, its transient of the
/// metered testbench of `hooks`' activity with the hot carrier pool's
/// saves, whose block under test is `dut` (channels.py's `channels_of`):
/// refused as the channels held whole are refused, in their order and their
/// words, of the plot's columns and its times, read of the map; then named
/// in the plot where the period's rows are a range of it, and else, as of a
/// complex plot, held whole.
fn channels_period(
    hooks: &dyn HooksSource,
    dut: Under<'_>,
    entry: &Entry,
    data: &[Vec<Mapped>],
) -> Result<ChannelsPeriod, Fault> {
    let built = period(hooks, entry.measure.name(), &entry.condition)?;
    let bench = built
        .fixture
        .testbench
        .as_option()
        .cloned()
        .unwrap_or_default();
    let (start, stop) = (built.start_s, built.stop_s);
    let mapped = first(data)?;
    let plot = &mapped.plot;
    let held_whole = || -> Result<ChannelsPeriod, Fault> {
        Ok(ChannelsPeriod::Cycled(channels_of(
            &bench,
            dut,
            &whole(mapped)?,
            start,
            stop,
        )?))
    };
    if plot.complex() {
        return held_whole();
    }
    let columns = Columns::of(plot, &mapped.names);
    let recipes = channel_recipes(&bench, dut, &columns)?;
    let time = columns.x()?;
    let Some(rows) = stored_rows(plot, time, start, stop)? else {
        return held_whole();
    };
    let mut devices = BTreeMap::new();
    for (device, recipes) in recipes {
        let mut named = [const { (Recipe::Zero, 0.0) }; 3];
        for (k, recipe) in recipes.into_iter().enumerate() {
            let first = match recipe {
                Recipe::Zero => 0.0,
                _ => first_value(plot, time, rows, start, |row| recipe.value(plot, row))?,
            };
            named[k] = (recipe, first);
        }
        devices.insert(device, named);
    }
    Ok(ChannelsPeriod::Stored {
        at: StoredAt {
            place: mapped.place.clone(),
            time,
            row: rows.row,
            start,
            shape: shape_of(plot),
        },
        devices,
    })
}

/// A check's readings, as its file holds them: what the spec declares and
/// its use, the block under test, its children, and the pool's part; of the
/// hot carrier check, its channels too, or what reading them raised; and
/// its kind, the check's key, which its family's program holds to its own.
/// Waveform-carrying sequences stay in anonymous spool files (`crate::spool`)
/// until `write_to` copies them out through a bounded buffer, and the OS
/// reclaims each spool once every `Written` holding it drops.
#[derive(Clone, Debug)]
pub struct Written {
    base: spool::Bytes,
    children: spool::Bytes,
    child_fields: spool::Bytes,
    part: Part,
    channels: Option<spool::Bytes>,
    kind: String,
}

/// The field number of a `PoolReadings`' kind, and of a
/// `HotCarriersReadings`' kind.
const KIND: u32 = 12;
const HOT_KIND: u32 = 5;

impl Written {
    /// Its kind: of the hot carrier check's `HotCarriersReadings` (field 5,
    /// after channels/failure, while `pool.kind` is empty); else the
    /// `PoolReadings`' (field 12, before field 13 `child_fields`), matching
    /// protobuf's deterministic ascending field-number wire order.
    fn kind_field(&self) -> Vec<u8> {
        let mut out = Vec::new();
        let number = if self.channels.is_some() {
            HOT_KIND
        } else {
            KIND
        };
        upb_maps::delimited(number, self.kind.as_bytes(), &mut out);
        out
    }

    /// Its readings of the electromigration check's pool before field 12
    /// (`kind`): fields 1 to 4 of the spec, the pool's part's up to 8, the
    /// children (9), then its failure (10 and 11).
    fn pool_before_kind(&self) -> Vec<&spool::Bytes> {
        let mut pieces = vec![&self.base];
        pieces.extend(self.part.head.iter());
        pieces.push(&self.children);
        pieces.push(&self.part.tail);
        pieces
    }

    /// Its file's bytes, assembled into memory (for tests and callers that
    /// explicitly ask for the bytes).
    pub fn encode(&self) -> Vec<u8> {
        let mut out = Vec::new();
        self.write_to(&mut out)
            .expect("writing readings into memory succeeds");
        out
    }

    /// Its file's bytes, written to `out` as they are, piece by piece,
    /// streaming spooled pieces through a bounded buffer, in deterministic
    /// ascending field-number order.
    pub fn write_to(&self, out: &mut impl Write) -> std::io::Result<()> {
        if let Some(channels) = &self.channels {
            let mut pool = self.pool_before_kind();
            pool.push(&self.child_fields);
            let length: u64 = pool.iter().map(|piece| piece.len()).sum();
            let mut prefix = Vec::new();
            upb_maps::delimited_head(
                1,
                usize::try_from(length).expect("pool readings fit in usize"),
                &mut prefix,
            );
            out.write_all(&prefix)?;
            for piece in pool {
                piece.copy_to(out)?;
            }
            channels.copy_to(out)?;
            out.write_all(&self.kind_field())
        } else {
            for piece in self.pool_before_kind() {
                piece.copy_to(out)?;
            }
            out.write_all(&self.kind_field())?;
            self.child_fields.copy_to(out)
        }
    }
}

/// Inputs shared by in-memory (`written`) and spooled (`run`) readings
/// assembly.
struct Target<'p, 'a> {
    given: &'p Given,
    hooks: Option<&'a dyn HooksSource>,
    tech: &'a tech::Tech,
    checks: &'a [String],
    children: &'a PlacedChildren,
    spool: Option<&'a Spool>,
}

/// Builds each check's `Written` readings for `target`, spooling needed
/// waveform sequences into `target.spool` when given or keeping them in
/// memory otherwise.
fn write_readings(
    target: Target<'_, '_>,
    pool: impl FnOnce(Pooled) -> Result<Pool, Fault>,
) -> Result<Vec<Written>, Fault> {
    if target.given.circuit_only
        && target
            .checks
            .iter()
            .any(|check| check == "electromigration")
    {
        return Err(value_error(
            "circuit-only pool readings cannot write 'electromigration' readings: a circuit-only \
             pool meters only PDK resistors",
        ));
    }
    let mut found = Vec::with_capacity(target.checks.len());
    let mut used = false;
    for check in target.checks {
        let reads = reads_of(check)?;
        let (base, children) = base(target.hooks, target.given, check, target.children)?;
        used |= base.r#use.is_set();
        found.push((
            reads,
            Written {
                base: spool::Bytes::memory(base.encode_to_vec()),
                children: spool::Bytes::memory(children_bytes(&children.targets)),
                child_fields: spool::Bytes::memory(child_fields_bytes(&children.fields)),
                part: Part::default(),
                channels: reads.channels.then(spool::Bytes::default),
                kind: check.clone(),
            },
        ));
    }
    let Some(hooks) = target.hooks.filter(|_| used) else {
        return Ok(found.into_iter().map(|(_, w)| w).collect());
    };
    let conditions = match conditions_of(hooks, target.tech, &target.given.block, &target.given.pdk)
    {
        Ok(conditions) => target.given.planned(conditions),
        Err(Failure::Reported(_)) => return Ok(found.into_iter().map(|(_, w)| w).collect()),
        Err(Failure::Raised(raised)) => return Err(raised.into()),
    };
    // The pool bound and read once, where the first check reads it; what
    // fails to bind it, each check's that reads it.
    let extracted = target.given.extracted.is_some();
    let needed = Needed {
        currents: found
            .iter()
            .any(|(reads, _)| reads.currents && reads.periods && !(reads.wires && extracted)),
        wired_currents: found
            .iter()
            .any(|(reads, _)| reads.currents && reads.periods && reads.wires && extracted),
        cycled_voltages: found
            .iter()
            .any(|(reads, _)| reads.voltages && reads.periods),
        channels: found.iter().any(|(reads, _)| reads.channels),
    };
    // The pool's catalog as its planner made it, which its identity binds,
    // and whose grouping reports nothing: what fails is met where the pool
    // is bound and read, as before.
    let dut = target.given.under();
    let facts = &target.given.facts;
    let mode = if target.given.circuit_only {
        Metering::ResistorsOnly
    } else {
        Metering::All
    };
    let mut pool = pool(crate::em_plan::pooled_with_mode(
        Some(hooks),
        dut,
        &conditions,
        facts,
        mode,
    ))?;
    let read = Read::of(&mut pool, hooks, dut, mode, target.spool, needed);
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
    // The hot carrier check's channels, read from the same electromigration
    // pool where its pool's part read the pool and raised nothing.
    for (_, written) in &mut found {
        if written.channels.is_none() || !written.part.clean {
            continue;
        }
        let Ok(read) = &read else {
            continue;
        };
        written.channels = Some(match read.channels.read() {
            Ok(records) => records,
            Err(fault) => match recorded(fault, &CHANNEL_FAILURES, false)? {
                Record::Failure(class, words) => spool::Bytes::memory(
                    HotCarriersReadings {
                        failure: words,
                        failure_type: class,
                        ..Default::default()
                    }
                    .encode_to_vec(),
                ),
                Record::Error(_) => unreachable!("the channels record no error of a check's"),
            },
        });
    }
    Ok(found.into_iter().map(|(_, w)| w).collect())
}

/// Each of `checks`' readings of the block's spec, `hooks`' (none of a block
/// without one), of `given`'s target, from the electromigration check's
/// pool, `pool`, read once for all of them where the first reads it,
/// including MOSFET channel currents for the hot carrier check
/// (pool_readings.py's `written`): none of the pool's where the spec
/// declares no DC state and no activity, or the conditions of its use can't
/// be known at `tech`'s limits, the pool's planning's, which then planned
/// nothing; the pool's catalog, its logical and stored entries, that of its
/// planner at the conditions of the use (`em_plan::pooled`), which `pool` is
/// given. Kept in memory; `run` spools large sequences beside the output
/// files instead.
pub fn written(
    given: &Given,
    hooks: Option<&dyn HooksSource>,
    tech: &tech::Tech,
    checks: &[String],
    pool: impl FnOnce(Pooled) -> Result<Pool, Fault>,
    children: &PlacedChildren,
) -> Result<Vec<Written>, Fault> {
    write_readings(
        Target {
            given,
            hooks,
            tech,
            checks,
            children,
            spool: None,
        },
        pool,
    )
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
const READINGS_FLAGS: [&str; 8] = [
    "pool-answers",
    "declarations",
    "child",
    "simulation-manifest",
    "simulation-compiled",
    "simulation-simulations",
    "simulation-results",
    "readings",
];

/// The program of a block's pool's readings action, on `argv`, its
/// arguments after its name (pool_readings.py's `main`).
///
/// # Safety
///
/// No file under the results' directories that `argv` names may be
/// modified or truncated while this runs, as it reads plots through maps of
/// their files (`spec_decode::stages`' account).
pub unsafe fn main(argv: &[String]) -> std::process::ExitCode {
    // SAFETY: this function's own contract, of `argv`'s results.
    main_of("pool_readings", argv, |argv| unsafe {
        run(argv, Given::boxed_hooks)
    })
}

/// The program's run on `argv`, of the block's spec's hooks that `hooks`
/// gives of the pool's files, as `main` builds them from its spec of data
/// and a test gives them by hand, as the Python's test patched
/// `block_spec.from_arguments`: the usage's words where `argv` isn't the
/// program's; else what failed the action, or nothing, each check's file
/// written.
///
/// # Safety
///
/// As [`main`]'s, of the results' directories that `argv` names.
pub unsafe fn run(
    argv: &[String],
    hooks: impl FnOnce(&Given) -> Result<Option<Box<dyn HooksSource>>, Fault>,
) -> Result<Result<(), Fault>, String> {
    // SAFETY: this function's own contract.
    unsafe { run_with(argv, hooks, |_, _| {}) }
}

/// `run`, invoking `observe` with each check's name and assembled `Written`
/// right before writing its file so tests going through `run`'s path can
/// verify which pieces are spooled and which remain in memory.
///
/// # Safety
///
/// As [`main`]'s, of the results' directories that `argv` names.
unsafe fn run_with(
    argv: &[String],
    hooks: impl FnOnce(&Given) -> Result<Option<Box<dyn HooksSource>>, Fault>,
    mut observe: impl FnMut(&str, &Written),
) -> Result<Result<(), Fault>, String> {
    let mut takes: Vec<&str> = POOL_FLAGS.to_vec();
    takes.extend(READINGS_FLAGS);
    let flags = Flags::parse(argv, &takes, &POOL_SWITCHES)?;
    let paths = flags.paths("pool-answers")?;
    if flags.all("readings").is_empty() {
        return Err("the following arguments are required: --readings".to_string());
    }
    let manifest = PathBuf::from(flags.required("simulation-manifest")?);
    let children = children_arguments(flags.all("child"))?;
    let declarations = flags.one("declarations")?.map(PathBuf::from);
    let paths_of =
        |name: &str| -> Vec<PathBuf> { flags.all(name).iter().map(PathBuf::from).collect() };
    let simulation = (
        paths_of("simulation-compiled"),
        paths_of("simulation-simulations"),
        set_directories("simulation-results", flags.all("simulation-results"))?,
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
        let spool = Spool::beside(&files[0].1);
        let found = write_readings(
            Target {
                given: &given,
                hooks: hooks.as_deref(),
                tech: &tech,
                checks: &checks,
                children: &children,
                spool: Some(&spool),
            },
            |catalog| -> Result<Pool, Fault> {
                let (compiled, simulations, results) = simulation;
                Ok(Pool {
                    // SAFETY: this function's own contract, of `argv`'s
                    // results; the pool is gone before it returns.
                    stages: unsafe { Stages::read(&compiled, &simulations, results) }
                        .map_err(unread_stages)?,
                    planned,
                    identity: given.identity(Kind::ELECTROMIGRATION, &catalog),
                    catalog,
                })
            },
        )?;
        for ((check, path), written) in files.iter().zip(found) {
            observe(check, &written);
            let failed = |e: std::io::Error| Fault::Io(format!("{}: {e}", path.display()));
            let mut out = std::io::BufWriter::with_capacity(
                spool::COPY_BUFFER_BYTES,
                std::fs::File::create(path).map_err(failed)?,
            );
            written.write_to(&mut out).map_err(failed)?;
            out.flush().map_err(failed)?;
        }
        Ok(())
    })())
}

#[cfg(test)]
#[path = "pool_readings_tests.rs"]
mod tests;
