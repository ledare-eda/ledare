// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! What a check that reads the electromigration check's pool reads of it and
//! of the block's spec, its readings (readings.proto's `PoolReadings`), as
//! readings.py's `Readings` reads them, in Rust (proposals/done/layout_in_rust.md,
//! step 16d): the crate `signoff_readings`, which the checks' crates that
//! move from Python read, the voltage check's first. What the spec declares
//! and refuses; the conditions of its use, held to the check's limits
//! (`Readings::conditions`), and for people (`described`); the block under
//! test (`Readings::dut`); the pool's part, refused as readings.py refuses
//! it (`pool_part`), and each DC state's and activity's voltages
//! (`voltages`); and what pool_measuring.py records of them in a report
//! (pool_measuring.rs).
//!
//! What the Python raised, it fails with here, by its class and its words,
//! a `Raised`, which a binding raises again as that class and a program
//! prints; what a check reports, its `error`, is `Failure::Reported`. The
//! readings' values are Python's dicts (`Dict`): a later key's value takes
//! an earlier one's place.

use std::collections::HashMap;
use std::fmt;
use std::hash::Hash;

use circuit_rust_proto::ledare::Package;
use ledare_literals::quoted;
use pdk_rust_proto::ledare::Pdk;
use python_format::{format_g, format_general};
pub use readings_rust_proto::ledare::PoolReadings;
pub use readings_rust_proto::ledare::pool_readings::Stored;
use readings_rust_proto::ledare::pool_readings::reading::Measured;
use readings_rust_proto::ledare::pool_readings::{CycledDevice, Held, Reading, Use};

pub mod plots;
pub mod pool_measuring;

pub use plots::{
    ChannelCurrent, Plots, Rows, first_point, interpolated_after, of_declared, resolved, rows_of,
    set_directories, shape_of,
};

/// A Python exception's class, of those that a check's Python raised where
/// it couldn't measure and didn't report it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Class {
    ValueError,
    KeyError,
    IndexError,
    TypeError,
    /// google.protobuf.message's `DecodeError`.
    DecodeError,
    /// ledare/pdk/pdk.py's `PdkError`.
    PdkError,
    /// ledare/quantity/quantity.py's `QuantityError`.
    QuantityError,
    /// ledare/layout/cell.py's `CellError`, of a library that
    /// `from_library` refused.
    CellError,
    /// ledare/signoff/channel_values.py's `ChannelsError`, of a channel
    /// result that the hot carriers' bench can't read.
    ChannelsError,
    /// ledare/sim/rawfile.py's `RawFileError`, of waveforms that don't
    /// parse.
    RawFileError,
    ZeroDivisionError,
    OverflowError,
    RecursionError,
    /// A bare `StopIteration`, of `next` of no item, as `Block.module` raised
    /// it of a circuit without its top's module; its words are empty.
    StopIteration,
    /// Python's own, of the electromigration check: an assertion, memory
    /// that a count past the crate's bounds would have run out of, and the
    /// solve's matrix that won't factor (solving.py's binding).
    AssertionError,
    MemoryError,
    RuntimeError,
    /// ledare/circuit/symmetry.py's `SymmetryError`, of a schematic's pairs
    /// that are no symmetry, where the electromigration check finds a
    /// block's differential pairs.
    SymmetryError,
    /// ledare/layout/tech.py's `TechError`, of a descriptor whose rules
    /// don't read, as the electromigration check's program reads them.
    TechError,
    /// The grammar's `SpiceError` (ledare/circuit/magic_netlist.rs), recorded
    /// under the name of external_spice.py's, which it was until step 6 of
    /// proposals/done/pdk_packages.md (`SPICE_ERROR`): of an extraction whose
    /// card writer's text the grammar refuses, as the symmetry check's planner
    /// parses it.
    SpiceError,
    /// ledare/signoff/symmetry/mirror.py's `MirrorError`, of matched groups
    /// that the symmetry check can't compare.
    MirrorError,
    /// Python's own, of a file that isn't UTF-8, as `Path.read_text` reads
    /// an extracted netlist.
    UnicodeDecodeError,
    /// A builtin `OSError` of the system's error of a file that a program
    /// reads or writes, by its name, "FileNotFoundError" (`pool_program`'s
    /// `os_error`).
    Os(&'static str),
}

impl Class {
    /// The class's name, as `type(error).__name__` gives it.
    pub fn name(self) -> &'static str {
        match self {
            Class::ValueError => "ValueError",
            Class::KeyError => "KeyError",
            Class::IndexError => "IndexError",
            Class::TypeError => "TypeError",
            Class::DecodeError => "DecodeError",
            Class::PdkError => "PdkError",
            Class::QuantityError => "QuantityError",
            Class::CellError => "CellError",
            Class::ChannelsError => "ChannelsError",
            Class::RawFileError => "RawFileError",
            Class::ZeroDivisionError => "ZeroDivisionError",
            Class::OverflowError => "OverflowError",
            Class::RecursionError => "RecursionError",
            Class::StopIteration => "StopIteration",
            Class::AssertionError => "AssertionError",
            Class::MemoryError => "MemoryError",
            Class::RuntimeError => "RuntimeError",
            Class::SymmetryError => "SymmetryError",
            Class::TechError => "TechError",
            Class::SpiceError => "SpiceError",
            Class::MirrorError => "MirrorError",
            Class::UnicodeDecodeError => "UnicodeDecodeError",
            Class::Os(name) => name,
        }
    }

    /// The class by the name that Python's traceback gives it, its
    /// module's before it but of a builtin, "KeyError",
    /// "ledare.pdk.pdk.PdkError", as a program writes what it failed with
    /// (ledare/signoff/programs.py).
    pub fn traceback(self) -> String {
        let module = match self {
            Class::DecodeError => "google.protobuf.message.",
            Class::PdkError => "ledare.pdk.pdk.",
            Class::QuantityError => "ledare.quantity.quantity.",
            Class::CellError => "ledare.layout.cell.",
            Class::ChannelsError => "ledare.signoff.channel_values.",
            Class::RawFileError => "ledare.sim.rawfile.",
            Class::SymmetryError => "ledare.circuit.symmetry.",
            Class::TechError => "ledare.layout.tech.",
            Class::SpiceError => "ledare.circuit.external_spice.",
            Class::MirrorError => "ledare.signoff.symmetry.mirror.",
            _ => "",
        };
        format!("{module}{}", self.name())
    }

    /// The class of readings.py's `FAILURES` that `name` names, by which
    /// the readings record a failure (`failure_type`).
    pub fn failure(name: &str) -> Option<Class> {
        match name {
            "ValueError" => Some(Class::ValueError),
            "KeyError" => Some(Class::KeyError),
            "IndexError" => Some(Class::IndexError),
            "DecodeError" => Some(Class::DecodeError),
            _ => None,
        }
    }
}

/// What the Python raised: its class, and the one argument that it raised
/// it with, its words, or of a `KeyError` the key.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Raised {
    pub class: Class,
    pub words: String,
}

impl Raised {
    pub fn new(class: Class, words: impl Into<String>) -> Raised {
        Raised {
            class,
            words: words.into(),
        }
    }

    /// A `KeyError` of `key`, as a dict's lookup raises it.
    pub fn key(key: &str) -> Raised {
        Raised::new(Class::KeyError, key)
    }

    /// Python's recursion past its limit, as a cycle of a circuit's modules
    /// gives it.
    pub fn recursion() -> Raised {
        Raised::new(Class::RecursionError, "maximum recursion depth exceeded")
    }
}

impl fmt::Display for Raised {
    /// As Python prints the error: a `KeyError` its key's repr.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self.class {
            Class::KeyError => write!(f, "{}: {}", self.class.name(), quoted(&self.words)),
            _ => write!(f, "{}: {}", self.class.name(), self.words),
        }
    }
}

/// Why a check stopped where it couldn't measure: what it reports, in its
/// report's `error` (pool_measuring.py's `ERRORS` and the check's own
/// error), or what it raised.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Failure {
    Reported(String),
    Raised(Raised),
}

impl From<Raised> for Failure {
    fn from(raised: Raised) -> Failure {
        Failure::Raised(raised)
    }
}

/// The sign of `x`: 1 above zero, -1 below it, zero at either zero, and
/// NaN of NaN (NumPy's `sign`).
fn sign(x: f64) -> f64 {
    if x > 0.0 {
        1.0
    } else if x < 0.0 {
        -1.0
    } else if x == 0.0 {
        0.0
    } else {
        x
    }
}

/// A MOSFET's channel current at a time: its static drain current,
/// `amperes`, a magnitude, signed by its drain's voltage less its source's,
/// as the channel's current runs from the higher of them to the lower
/// (NumPy's `sign(drain - source) * abs(amperes)`, channels.py's
/// `channels_of`): the one calculation of a channel's current held whole
/// (signoff/measure/extract.rs's `channels_of`) and of one that names its
/// plot's rows (readings.proto's `Signed`).
pub fn channel_current(drain: f64, source: f64, amperes: f64) -> f64 {
    sign(drain - source) * amperes.abs()
}

/// The current into a terminal of an extraction at a time, with what its net's
/// wiring takes nearest it: the sum of `own`, its units' currents, and `weight`
/// of the wiring's current, what enters the block at its `port` of the net less
/// what enters the units on it, `taken`. The one calculation of it held whole
/// (signoff/measure/extract.rs's `wired_currents`) and of one that names its
/// plot's rows (readings.proto's `StoredShare`).
pub fn wired_current(
    own: impl IntoIterator<Item = f64>,
    weight: f64,
    port: Option<f64>,
    taken: impl IntoIterator<Item = f64>,
) -> f64 {
    let wire = taken
        .into_iter()
        .fold(port.unwrap_or(0.0), |wire, unit| wire - unit);
    own.into_iter().fold(weight * wire, |sum, unit| sum + unit)
}

/// A DC state or an activity, by the name of the spec's method that builds
/// it, at a condition, as its description says it (electromigration/at.py's
/// `At`).
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct At {
    pub state: String,
    pub condition: String,
}

impl At {
    /// "fed at tt, 27 °C, vdd 3.3 V", or the state alone without a
    /// condition.
    pub fn describe(&self) -> String {
        if self.condition.is_empty() {
            self.state.clone()
        } else {
            format!("{} at {}", self.state, self.condition)
        }
    }
}

/// A Python dict: its keys in the order of their first insertion, a later
/// insertion's value in an earlier one's place.
#[derive(Clone, Debug, PartialEq)]
pub struct Dict<K: Eq + Hash + Clone, V> {
    entries: Vec<(K, V)>,
    index: HashMap<K, usize>,
}

impl<K: Eq + Hash + Clone, V> Default for Dict<K, V> {
    fn default() -> Self {
        Dict {
            entries: Vec::new(),
            index: HashMap::new(),
        }
    }
}

impl<K: Eq + Hash + Clone, V> Dict<K, V> {
    pub fn new() -> Self {
        Self::default()
    }

    /// `self[key] = value`.
    pub fn insert(&mut self, key: K, value: V) {
        match self.index.get(&key) {
            Some(&at) => self.entries[at].1 = value,
            None => {
                self.index.insert(key.clone(), self.entries.len());
                self.entries.push((key, value));
            }
        }
    }

    /// `self.get(key)`.
    pub fn get(&self, key: &K) -> Option<&V> {
        self.index.get(key).map(|&at| &self.entries[at].1)
    }

    /// `self.get(key)`, to change.
    pub fn get_mut(&mut self, key: &K) -> Option<&mut V> {
        self.index.get(key).map(|&at| &mut self.entries[at].1)
    }

    pub fn contains(&self, key: &K) -> bool {
        self.index.contains_key(key)
    }

    pub fn len(&self) -> usize {
        self.entries.len()
    }

    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    /// The items, in the dict's order.
    pub fn iter(&self) -> impl Iterator<Item = (&K, &V)> {
        self.entries.iter().map(|(k, v)| (k, v))
    }

    pub fn keys(&self) -> impl Iterator<Item = &K> {
        self.entries.iter().map(|(k, _)| k)
    }

    pub fn values(&self) -> impl Iterator<Item = &V> {
        self.entries.iter().map(|(_, v)| v)
    }
}

impl<K: Eq + Hash + Clone, V> IntoIterator for Dict<K, V> {
    type Item = (K, V);
    type IntoIter = std::vec::IntoIter<(K, V)>;

    /// The items, moved out, in the dict's order.
    fn into_iter(self) -> Self::IntoIter {
        self.entries.into_iter()
    }
}

impl<K: Eq + Hash + Clone, V> FromIterator<(K, V)> for Dict<K, V> {
    fn from_iter<I: IntoIterator<Item = (K, V)>>(items: I) -> Self {
        let mut found = Dict::new();
        for (k, v) in items {
            found.insert(k, v);
        }
        found
    }
}

/// What a block's spec class declares that the check reads, for people:
/// its DC states and its activities, by their methods' names (readings.py's
/// `declared_names`).
pub fn declared_names(states: &[&str], activities: &[&str]) -> Vec<String> {
    states
        .iter()
        .map(|state| format!("the DC state {state}"))
        .chain(
            activities
                .iter()
                .map(|found| format!("the activity {found}")),
        )
        .collect()
}

/// Why the check can't hold `target` on `pdk`, whose descriptor gives no
/// electromigration limits (readings.py's `no_limits`).
pub fn no_limits(target: &str, pdk: &str) -> String {
    format!(
        "{target} on {pdk}: {pdk}'s descriptor gives no electromigration limits, which the \
         check holds the layout's wires and cuts to: give it its sources' limits \
         (`electromigration` in the descriptor, ElectromigrationRules in ledare/pdk/pdk.proto)"
    )
}

/// The passive corner that a condition's description leaves out, the
/// typical one (ledare/spec/conditions.py's `TYPICAL_PASSIVE_CORNER`).
pub const TYPICAL_PASSIVE_CORNER: &str = "tt";

/// A condition of the block's use, as a check reads it: its corners, its
/// temperature and its supply, in volts, and its description, by which a
/// reading names it (ledare/spec/conditions.py's `Condition`, of the
/// readings' `Condition`).
#[derive(Clone, Debug, PartialEq)]
pub struct Condition {
    pub corner: String,
    pub passive_corner: String,
    pub temperature_c: f64,
    /// Its supply's scale of the use's nominal, as the use states it.
    pub supply_scale: f64,
    pub vdd: f64,
    pub described: String,
}

/// The nominal supply of `pdk`'s device class `name`, in volts, as pdk.py's
/// `Pdk.device_class(name).nominal_supply` gives it, refused as it refuses.
pub fn nominal_supply(pdk: &Pdk, name: &str) -> Result<f64, Raised> {
    let Some(class) = pdk.device_classes.iter().find(|c| c.name == name) else {
        let available: Vec<&str> = pdk.device_classes.iter().map(|c| c.name.as_str()).collect();
        return Err(Raised::new(
            Class::PdkError,
            format!(
                "{} has no device class {} (it has: {})",
                pdk.name,
                quoted(name),
                available.join(", ")
            ),
        ));
    };
    let supply = class
        .nominal_supply
        .as_option()
        .cloned()
        .unwrap_or_default();
    quantity::value_in(&supply, "V").map_err(|e| Raised::new(Class::QuantityError, e.to_string()))
}

/// A condition of `corner`, `passive_corner` and `temperature_c` at `vdd`
/// for people, as `Condition.describe` says one without a block's
/// dimensions, a sample or a gradient: "ss, 125 °C, vdd 1.62 V", its
/// passive corner where it isn't the typical one.
pub fn describe(corner: &str, passive_corner: &str, temperature_c: f64, vdd: f64) -> String {
    let mut parts = vec![corner.to_string()];
    if passive_corner != TYPICAL_PASSIVE_CORNER {
        parts.push(format!("passives {passive_corner}"));
    }
    parts.push(format!("{} °C", format_g(temperature_c)));
    parts.push(format!("vdd {} V", format_general(vdd, 4)));
    parts.join(", ")
}

/// `conditions`, every combination of their corners, passive corners,
/// temperatures and supplies, for people: "tt, ff, ss, fs and sf, passives
/// tt, ll, hh, hl and lh, 125 °C, vdd 2.97, 3.3 and 3.63 V" (readings.py's
/// `described`).
pub fn described(conditions: &[Condition]) -> String {
    fn listed(items: Vec<String>) -> String {
        let mut seen = std::collections::HashSet::new();
        let unique: Vec<String> = items
            .into_iter()
            .filter(|item| seen.insert(item.clone()))
            .collect();
        match unique.split_last() {
            Some((last, rest)) if !rest.is_empty() => format!("{} and {last}", rest.join(", ")),
            _ => unique.concat(),
        }
    }
    format!(
        "{}, passives {}, {}, vdd {} V",
        listed(conditions.iter().map(|c| c.corner.clone()).collect()),
        listed(
            conditions
                .iter()
                .map(|c| c.passive_corner.clone())
                .collect()
        ),
        listed(
            conditions
                .iter()
                .map(|c| format!("{} °C", format_g(c.temperature_c)))
                .collect()
        ),
        listed(
            conditions
                .iter()
                .map(|c| format_general(c.vdd, 4))
                .collect()
        ),
    )
}

/// The failure of `error`, of the rules of the PDK's descriptor that
/// `Tech` holds, as the Python raised it: a rule's error is the check's to
/// report, a TechError of pool_measuring.py's `ERRORS`; the others, which
/// no descriptor gives, are raised as Python raised them.
pub fn tech_failure(error: tech::Error) -> Failure {
    let words = error.to_string();
    match error {
        tech::Error::Rules(words) => Failure::Reported(words),
        tech::Error::NoGrid => Failure::Raised(Raised::new(Class::ZeroDivisionError, words)),
        tech::Error::Overflow => Failure::Raised(Raised::new(Class::OverflowError, words)),
        tech::Error::NoStep => Failure::Raised(Raised::new(Class::IndexError, words)),
    }
}

/// The conditions of `found`, a use of `target`'s spec, at which the check
/// simulates its DC states and its activities, as `pdk`'s conditions: none
/// where the spec declares neither (`found` None). Reports an error for a
/// PDK whose descriptor, `tech`'s, gives no limits (an
/// ElectromigrationError), for a use that states no lifetime (a
/// RequirementError), and for one that no limits cover (a TechError), in
/// that order; raises a ValueError where `pdk` doesn't give a condition the
/// supply or the words that `found` records (readings.py's
/// `held_conditions` and `stated_conditions`).
pub fn held_conditions(
    found: Option<&Use>,
    tech: &tech::Tech,
    target: &str,
    pdk: &Pdk,
) -> Result<Vec<Condition>, Failure> {
    let Some(found) = found else {
        return Ok(Vec::new());
    };
    if !tech.current_limits() {
        return Err(Failure::Reported(no_limits(target, &pdk.name)));
    }
    if let Some(words) = &found.lifetime_error {
        return Err(Failure::Reported(words.clone()));
    }
    tech.limit_column(found.temperature_c)
        .map_err(tech_failure)?;
    let mut conditions = Vec::new();
    for stated in &found.conditions {
        let vdd = nominal_supply(pdk, &stated.supply_class)? * stated.supply_scale;
        let described = describe(
            &stated.corner,
            &stated.passive_corner,
            stated.temperature_c,
            vdd,
        );
        if vdd != stated.vdd || described != stated.described {
            return Err(Failure::Raised(Raised::new(
                Class::ValueError,
                format!(
                    "the readings' condition {} is {described} on {}, whose readings they aren't",
                    stated.described, pdk.name
                ),
            )));
        }
        conditions.push(Condition {
            corner: stated.corner.clone(),
            passive_corner: stated.passive_corner.clone(),
            temperature_c: stated.temperature_c,
            supply_scale: stated.supply_scale,
            vdd,
            described,
        });
    }
    Ok(conditions)
}

/// A check's readings, `PoolReadings`, as a check reads what the spec
/// declares, its use and its block under test.
pub struct Readings<'a>(pub &'a PoolReadings);

impl<'a> Readings<'a> {
    /// Whether the block has a spec.
    pub fn given(&self) -> bool {
        self.0.spec
    }

    /// The DC states that the spec declares, by their methods' names.
    pub fn states(&self) -> Vec<&str> {
        self.0.declared.as_option().map_or(Vec::new(), |d| {
            d.states.iter().map(|s| s.name.as_str()).collect()
        })
    }

    /// The activities that the spec declares, by their methods' names.
    pub fn activities(&self) -> Vec<&str> {
        self.0.declared.as_option().map_or(Vec::new(), |d| {
            d.activities.iter().map(|a| a.name.as_str()).collect()
        })
    }

    /// What the spec declares that the check reads, for people.
    pub fn declared(&self) -> Vec<String> {
        declared_names(&self.states(), &self.activities())
    }

    /// Why the spec declares no DC state, where it says.
    pub fn no_operating_point(&self) -> Option<&str> {
        self.0
            .declared
            .as_option()
            .and_then(|d| d.no_operating_point.as_deref())
    }

    /// Why the spec declares no activity, where it says.
    pub fn no_activity(&self) -> Option<&str> {
        self.0
            .declared
            .as_option()
            .and_then(|d| d.no_activity.as_deref())
    }

    /// The conditions of the block's use, held to `tech`'s limits, the
    /// check's own (`held_conditions`).
    pub fn conditions(
        &self,
        tech: &tech::Tech,
        target: &str,
        pdk: &Pdk,
    ) -> Result<Vec<Condition>, Failure> {
        held_conditions(self.0.r#use.as_option(), tech, target, pdk)
    }

    /// The spec's block under test; a ValueError where the readings have
    /// none.
    pub fn dut(&self) -> Result<&'a Package, Raised> {
        self.0
            .dut
            .as_option()
            .ok_or_else(|| Raised::new(Class::ValueError, "the readings have no block under test"))
    }
}

/// What a check reads of the pool's part of its readings, each period's
/// devices' waveforms but where it reads them (`Source::At`), so that a
/// check holds one device's at a time beside the readings that its caller
/// holds, and copies no more of them: whether the readings are a file's,
/// which the readings action wrote, or built in process, whether the
/// action read the pool, what it failed with and the error that it
/// records, and each DC state's and activity's reading, by state and
/// condition.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct PoolPart {
    pub file: bool,
    pub read: bool,
    pub error: String,
    pub failure: String,
    pub failure_type: String,
    pub voltages: Vec<PartReading>,
    /// The currents' readings, of a check that reads the currents.
    pub currents: Vec<PartReading>,
}

/// A DC state's or an activity's reading at a condition, as `PoolPart`
/// keeps it.
#[derive(Clone, Debug, PartialEq)]
pub struct PartReading {
    pub state: String,
    pub condition: String,
    pub measured: PartMeasured,
}

/// What a reading holds: a DC state's values, read as each is decoded
/// (`Voltages::of`), so that no copy of the reading stays beside them, or
/// what reading them raised, which `voltages` raises in the readings'
/// order; or a period's times and its devices' names, in its order, whose
/// waveforms the check fetches by their indices; or of a period that names
/// its plot's rows (readings.proto's `Stored`), its devices' names alone,
/// whose times a check that holds them reads (`PoolPart::timed`) and whose
/// waveforms it fetches or reads where it needs them; or the words of its
/// simulation's failure, which a check that reads it fails with
/// (`failed`); or nothing, a DC state of no values.
#[derive(Clone, Debug, PartialEq)]
pub enum PartMeasured {
    Held(Result<Voltages, Raised>),
    Cycled {
        times: Vec<f64>,
        devices: Vec<String>,
    },
    Stored {
        devices: Vec<String>,
    },
    Failed(String),
    Unset,
}

impl PoolPart {
    /// The part of `found`, a check's readings whole, as a file holds them,
    /// its periods' waveforms left in `found`, where `device` fetches them.
    pub fn of(found: &PoolReadings) -> PoolPart {
        PoolPart {
            file: true,
            read: found.read,
            error: found.error.clone(),
            failure: found.failure.clone(),
            failure_type: found.failure_type.clone(),
            voltages: part_readings(&found.voltages),
            currents: part_readings(&found.currents),
        }
    }

    /// This part, of the readings `found`, each period that names its
    /// plot's rows given its times, read of `plots`, the pool's results
    /// (`plots::Period::times`), as a check that holds each period's times
    /// reads them, where a `Cycled` holds them; what reading a plot raised,
    /// which fails the check's action, as a fault of the build's.
    pub fn timed(mut self, found: &PoolReadings, plots: &Plots) -> Result<PoolPart, Raised> {
        for (readings, part) in [
            (&found.voltages, &mut self.voltages),
            (&found.currents, &mut self.currents),
        ] {
            for (index, reading) in part.iter_mut().enumerate() {
                let PartMeasured::Stored { devices } = &mut reading.measured else {
                    continue;
                };
                let devices = std::mem::take(devices);
                let times = plots.period(stored(readings, index)?)?.times()?;
                reading.measured = PartMeasured::Cycled { times, devices };
            }
        }
        Ok(self)
    }
}

/// The `Stored` that `readings`' `index`th reading names its period by,
/// its own or the one whose values it shares (`holding`); a ValueError of
/// a reading that holds none.
pub fn stored(readings: &[Reading], index: usize) -> Result<&Stored, Raised> {
    match &holding(readings, index)?.measured {
        Some(Measured::Stored(stored)) => Ok(stored),
        _ => Err(Raised::new(
            Class::ValueError,
            format!("reading {index} of the readings names no plot's rows"),
        )),
    }
}

/// The position of the reading whose values `readings`' `index`th holds,
/// of a repeated field of a file's readings, as every decoder reads it:
/// its own, where it holds its own, or, where it shares an earlier
/// reading's (readings.proto's `Reading.same_as`), as a later logical
/// entry of a pool's group shares its own's, the position that it names,
/// of a reading that holds its own. A ValueError where it names no earlier
/// reading, or one that names another in turn, which no readings action
/// writes.
pub fn holder(readings: &[Reading], index: usize) -> Result<usize, Raised> {
    let Some(Measured::SameAs(position)) = &readings[index].measured else {
        return Ok(index);
    };
    let position = *position;
    let at = usize::try_from(position).unwrap_or(usize::MAX);
    match readings.get(at) {
        Some(found) if at < index && !matches!(found.measured, Some(Measured::SameAs(_))) => Ok(at),
        _ => Err(Raised::new(
            Class::ValueError,
            format!(
                "reading {index} of the readings is the same as reading {position}, which isn't \
                 an earlier reading of values"
            ),
        )),
    }
}

/// The reading whose values `readings`' `index`th holds (`holder`).
pub fn holding(readings: &[Reading], index: usize) -> Result<&Reading, Raised> {
    holder(readings, index).map(|at| &readings[at])
}

/// `readings`, a file's voltages' or currents', as `PoolPart` keeps them,
/// their periods' waveforms left in the file's message, a reading that
/// shares an earlier one's values given them (`holding`), so that a check
/// reads every logical entry of a pool as it did before they shared; one
/// that names none, a ValueError where the check reads it.
fn part_readings(readings: &[Reading]) -> Vec<PartReading> {
    readings
        .iter()
        .enumerate()
        .map(|(index, reading)| PartReading {
            state: reading.state.clone(),
            condition: reading.condition.clone(),
            measured: match holding(readings, index).map(|found| &found.measured) {
                Err(raised) => PartMeasured::Held(Err(raised)),
                Ok(Some(Measured::Held(held))) => PartMeasured::Held(Voltages::of(held)),
                Ok(Some(Measured::Cycled(cycled))) => PartMeasured::Cycled {
                    times: cycled.times.clone(),
                    devices: cycled.devices.iter().map(|d| d.name.clone()).collect(),
                },
                Ok(Some(Measured::Stored(stored))) => PartMeasured::Stored {
                    devices: stored.devices.iter().map(|d| d.name.clone()).collect(),
                },
                Ok(Some(Measured::Failed(words))) => PartMeasured::Failed(words.clone()),
                Ok(Some(Measured::SameAs(_))) => unreachable!("`holding` gives values"),
                Ok(None) => PartMeasured::Unset,
            },
        })
        .collect()
}

/// The waveforms of the `device`th device of `found`'s `reading`th
/// reading of its voltages, a period's, by terminal, a later terminal of a
/// name in an earlier one's place: the waveforms that `PoolPart::of` leaves
/// in it, of the reading whose values it shares where it shares one's
/// (`holding`); of a period that names its plot's rows, read of `plots`,
/// the pool's results, each series whole (`plots::Period::series`), what
/// reading its plot raised, which fails the check's action.
pub fn device(
    found: &PoolReadings,
    plots: &Plots,
    reading: usize,
    device: usize,
) -> Result<Dict<String, Vec<f64>>, Raised> {
    cycled_device(&found.voltages, plots, reading, device)
}

/// `device`, of `found`'s currents.
pub fn current_device(
    found: &PoolReadings,
    plots: &Plots,
    reading: usize,
    device: usize,
) -> Result<Dict<String, Vec<f64>>, Raised> {
    cycled_device(&found.currents, plots, reading, device)
}

fn cycled_device(
    readings: &[Reading],
    plots: &Plots,
    reading: usize,
    device: usize,
) -> Result<Dict<String, Vec<f64>>, Raised> {
    Ok(
        match holding(readings, reading).map(|found| &found.measured) {
            Ok(Some(Measured::Cycled(cycled))) => terminals(cycled.devices[device].clone()),
            Ok(Some(Measured::Stored(stored))) => {
                let period = plots.period(stored)?;
                let mut found = Dict::new();
                for (t, terminal) in stored.devices[device].terminals.iter().enumerate() {
                    found.insert(terminal.name.clone(), period.series(device, t)?);
                }
                found
            }
            _ => Dict::new(),
        },
    )
}

/// A period's device's waveforms, by terminal, moved from `found`.
pub fn terminals(found: CycledDevice) -> Dict<String, Vec<f64>> {
    found
        .terminals
        .into_iter()
        .map(|t| (t.name, t.values))
        .collect()
}

/// What the check reads of `found`, the pool's part, refused as a check
/// refuses it (readings.py's `_pool_part`): a ValueError where the action
/// read no pool, as its planning planned none, of a file's readings alone,
/// as the part of readings built in process is read where the check reads
/// it; what failed to bind or read
/// the pool, of its class of readings.py's `FAILURES` and with its words,
/// or a ValueError of a class that it doesn't name; and the error that the
/// check reports (an ElectromigrationError).
pub fn pool_part(found: &PoolPart) -> Result<&PoolPart, Failure> {
    if found.file && !found.read {
        return Err(Failure::Raised(Raised::new(
            Class::ValueError,
            "the check reads the pool, which its planning found nothing to simulate in",
        )));
    }
    if !found.failure.is_empty() {
        return Err(Failure::Raised(match Class::failure(&found.failure_type) {
            Some(class) => Raised::new(class, found.failure.clone()),
            None => Raised::new(
                Class::ValueError,
                format!(
                    "the readings record a failure of an unknown class, {}: {}",
                    quoted(&found.failure_type),
                    found.failure
                ),
            ),
        }));
    }
    if !found.error.is_empty() {
        return Err(Failure::Reported(found.error.clone()));
    }
    Ok(found)
}

/// A DC state's voltages: of each terminal of each device of the block, by
/// the device's name in its flat netlist and the terminal, in volts, as
/// readings.py's dict of dicts gave them (`Voltages::of`), a later device
/// or terminal of a name in an earlier one's place. Kept as one table of
/// the state's, its names in one string, which holds a block's devices in
/// a few allocations, not a map of each device's own.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Voltages {
    /// The devices' and the terminals' names, one after another.
    text: String,
    /// Each device, in the order of its name's first place: its name, a
    /// span of `text`, and its terminals, a span of `terminals`.
    devices: Vec<(Span, Span)>,
    /// Each device's terminals in turn: its name, a span of `text`, and
    /// its value; a later device of an earlier one's name leaves the
    /// earlier's unread.
    terminals: Vec<(Span, f64)>,
    /// The devices' indices, in the order of their names, by which `get`
    /// finds one.
    sorted: Vec<usize>,
}

/// Where a name or a device's terminals are in a `Voltages`' table.
type Span = (usize, usize);

/// A device's terminals' voltages, of a `Voltages`.
#[derive(Clone, Copy, Debug)]
pub struct DeviceVoltages<'a> {
    text: &'a str,
    terminals: &'a [(Span, f64)],
}

impl<'a> DeviceVoltages<'a> {
    /// `terminal`'s voltage, as `self[terminal]` reads it.
    pub fn get(&self, terminal: &str) -> Option<f64> {
        self.iter()
            .find(|&(name, _)| name == terminal)
            .map(|(_, v)| v)
    }

    /// Each terminal and its voltage, in the dict's order.
    pub fn iter(&self) -> impl Iterator<Item = (&'a str, f64)> + 'a {
        let text = self.text;
        self.terminals
            .iter()
            .map(move |&((start, end), value)| (&text[start..end], value))
    }
}

impl Voltages {
    /// `found`'s voltages, as readings.py read a DC state's: `{device.name:
    /// dict(zip(device.terminals, device.values, strict=True))}`, a
    /// ValueError, zip's, at the first device whose terminals and values
    /// aren't as many.
    pub fn of(found: &Held) -> Result<Voltages, Raised> {
        let mut table = Voltages::default();
        let mut placed: HashMap<&str, usize> = HashMap::new();
        for device in &found.devices {
            let (names, values) = (&device.terminals, &device.values);
            if values.len() != names.len() {
                let which = if values.len() < names.len() {
                    "shorter"
                } else {
                    "longer"
                };
                return Err(Raised::new(
                    Class::ValueError,
                    format!("zip() argument 2 is {which} than argument 1"),
                ));
            }
            let first = table.terminals.len();
            // Few terminals are found in turn; many by a map of them.
            let mut many: HashMap<&str, usize> = HashMap::new();
            for (name, &value) in names.iter().zip(values) {
                let earlier = if names.len() <= 8 {
                    table.terminals[first..]
                        .iter()
                        .position(|&((start, end), _)| table.text[start..end] == **name)
                        .map(|k| first + k)
                } else {
                    many.get(name.as_str()).copied()
                };
                match earlier {
                    Some(at) => table.terminals[at].1 = value,
                    None => {
                        let span = table.push(name);
                        if names.len() > 8 {
                            many.insert(name, table.terminals.len());
                        }
                        table.terminals.push((span, value));
                    }
                }
            }
            let terminals = (first, table.terminals.len());
            match placed.get(device.name.as_str()) {
                Some(&at) => table.devices[at].1 = terminals,
                None => {
                    let span = table.push(&device.name);
                    placed.insert(&device.name, table.devices.len());
                    table.devices.push((span, terminals));
                }
            }
        }
        let mut sorted: Vec<usize> = (0..table.devices.len()).collect();
        sorted.sort_by(|&x, &y| table.name(x).cmp(table.name(y)));
        table.sorted = sorted;
        Ok(table)
    }

    fn push(&mut self, name: &str) -> Span {
        let start = self.text.len();
        self.text.push_str(name);
        (start, self.text.len())
    }

    fn name(&self, device: usize) -> &str {
        let (start, end) = self.devices[device].0;
        &self.text[start..end]
    }

    fn device(&self, k: usize) -> DeviceVoltages<'_> {
        let (start, end) = self.devices[k].1;
        DeviceVoltages {
            text: &self.text,
            terminals: &self.terminals[start..end],
        }
    }

    /// The terminals' voltages of the device `name`, as `self.get(name)`.
    pub fn get(&self, name: &str) -> Option<DeviceVoltages<'_>> {
        self.sorted
            .binary_search_by(|&k| self.name(k).cmp(name))
            .ok()
            .map(|at| self.device(self.sorted[at]))
    }

    /// Each device and its terminals' voltages, in the dict's order.
    pub fn iter(&self) -> impl Iterator<Item = (&str, DeviceVoltages<'_>)> {
        (0..self.devices.len()).map(|k| (self.name(k), self.device(k)))
    }

    pub fn len(&self) -> usize {
        self.devices.len()
    }

    pub fn is_empty(&self) -> bool {
        self.devices.is_empty()
    }
}

/// A device's waveforms over a period: held, by terminal, or where the
/// check fetches them, by the index of their reading and of their device
/// in it.
#[derive(Clone, Debug, PartialEq)]
pub enum Source {
    Owned(Dict<String, Vec<f64>>),
    At { reading: usize, device: usize },
}

/// An activity's period: its times, in seconds, and each device's
/// waveforms, by its name.
#[derive(Clone, Debug, PartialEq)]
pub struct VoltageWaveforms {
    pub times: Vec<f64>,
    pub volts: Dict<String, Source>,
}

/// What the voltage check reads of the pool, by state or activity and
/// condition: each DC state's terminals' voltages (`states`), and each
/// activity's over its period (`periods`).
#[derive(Clone, Debug, PartialEq, Default)]
pub struct VoltageReadings {
    pub states: Dict<At, Voltages>,
    pub periods: Dict<At, VoltageWaveforms>,
}

impl VoltageReadings {
    /// The names by which it gives the terminals' voltages, a device's or its
    /// units': the first DC state's or, without one, the first period's, as
    /// every reading of a pool names them alike.
    pub fn names(&self) -> Vec<String> {
        if let Some((_, volts)) = self.states.iter().next() {
            return volts.iter().map(|(name, _)| name.to_string()).collect();
        }
        self.periods
            .iter()
            .next()
            .map(|(_, period)| period.volts.iter().map(|(name, _)| name.clone()).collect())
            .unwrap_or_default()
    }
}

/// Each DC state's terminals' voltages and each activity's over its period
/// at each condition, of `part`, the pool's part (`pool_part`), as
/// readings.py's `Readings.voltages` gives them, a period's devices'
/// waveforms where the check fetches them: a ValueError where a device's
/// terminals and values aren't as many. The part's values and times move
/// into them, uncopied.
pub fn voltages(part: PoolPart) -> Result<VoltageReadings, Raised> {
    let mut found = VoltageReadings::default();
    for (index, reading) in part.voltages.into_iter().enumerate() {
        let at = At {
            state: reading.state,
            condition: reading.condition,
        };
        match reading.measured {
            PartMeasured::Cycled { times, devices } => found.periods.insert(
                at,
                VoltageWaveforms {
                    times,
                    volts: devices
                        .into_iter()
                        .enumerate()
                        .map(|(k, name)| {
                            (
                                name,
                                Source::At {
                                    reading: index,
                                    device: k,
                                },
                            )
                        })
                        .collect(),
                },
            ),
            PartMeasured::Held(held) => found.states.insert(at, held?),
            PartMeasured::Unset => found.states.insert(at, Voltages::default()),
            PartMeasured::Stored { .. } => return Err(untimed(index)),
            PartMeasured::Failed(words) => return Err(failed(&at, &words)),
        }
    }
    Ok(found)
}

/// The RuntimeError of a reading whose simulation failed, `at`, in its
/// failure's words, which no FAILURES class holds, so that the check's
/// action fails where it reads it, as a check that can't run does
/// (decisions/signoff.md, "A report action fails where its check can't
/// run; ..."; proposals/done/looks.md, step 11).
pub fn failed(at: &At, words: &str) -> Raised {
    Raised::new(
        Class::RuntimeError,
        format!(
            "{} at {}: its simulation failed: {words}",
            at.state, at.condition
        ),
    )
}

/// The ValueError of a period that names its plot's rows, the `index`th
/// reading, read where its times are held, which `PoolPart::timed` gives it
/// first.
fn untimed(index: usize) -> Raised {
    Raised::new(
        Class::ValueError,
        format!(
            "reading {index} names its plot's rows, whose times the check reads before it holds \
             them (PoolPart::timed)"
        ),
    )
}

/// A DC state's currents into each terminal of each device, or an
/// activity's over its period, as readings.py's `Readings.currents` gives
/// each (`dc_currents`' mapping, `Waveforms`).
#[derive(Clone, Debug, PartialEq)]
pub enum Currents {
    Held(Voltages),
    Cycled(VoltageWaveforms),
}

/// Each DC state's currents and each activity's at each condition, of
/// `part`, the pool's part (`pool_part`), as readings.py's
/// `Readings.currents` gives them, by state and condition, a later reading
/// of one in an earlier one's place, a period's devices' waveforms where
/// the check fetches them: a ValueError where a device's terminals and
/// values aren't as many. The part's values and times move into them.
pub fn currents(part: PoolPart) -> Result<Dict<At, Currents>, Raised> {
    let mut found = Dict::new();
    for (index, reading) in part.currents.into_iter().enumerate() {
        let at = At {
            state: reading.state,
            condition: reading.condition,
        };
        let measured = match reading.measured {
            PartMeasured::Cycled { times, devices } => Currents::Cycled(VoltageWaveforms {
                times,
                volts: devices
                    .into_iter()
                    .enumerate()
                    .map(|(k, name)| {
                        (
                            name,
                            Source::At {
                                reading: index,
                                device: k,
                            },
                        )
                    })
                    .collect(),
            }),
            PartMeasured::Held(held) => Currents::Held(held?),
            PartMeasured::Unset => Currents::Held(Voltages::default()),
            PartMeasured::Stored { .. } => return Err(untimed(index)),
            PartMeasured::Failed(words) => return Err(failed(&at, &words)),
        };
        found.insert(at, measured);
    }
    Ok(found)
}

#[cfg(test)]
#[path = "readings_tests.rs"]
mod tests;
