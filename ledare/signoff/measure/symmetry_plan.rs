// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The symmetry test's calibration, as its pool's planner plans it
//! (ledare/signoff/symmetry/plan.py, calibration.py's `plan`, `catalog` and
//! `_CalibrationBench`, taken.py): of the block's circuit, the netlist
//! extracted from its layout, its spec's typical DC state and what it takes
//! of Ledare's estimates of a mismatch (`Calibration`), the units that the
//! matched groups' comparison asks for (`Calibration::plan`, the symmetry
//! crate's `plan_calibrations`), and the pool's one measurement, three
//! stages and done (`Measurement`):
//!
//! - phase 0, the typical DC state's testbench at the nominal condition,
//!   probed inside the block (`current_probes`); or, where the block has no
//!   DC state to measure, phase 2 at once, of its passive units alone;
//! - phase 1, each device held at its terminals' voltages there
//!   (`held_devices`);
//! - phase 2, `SAMPLES` Monte Carlo samples of mismatch of each unit that
//!   the comparison asks for at the currents read (`read_currents`): two
//!   diode-connected MOSFET fingers fed a current per finger, or two units
//!   of a resistor or a capacitor, which deal Ledare's estimates as the block
//!   takes them, each sample in the complete session of `session_seeds`,
//!   chunks of at least 32 seeds where the PDK batches Monte Carlo;
//! - phase 3, done, every sample's difference recorded in the state
//!   (`CalibrationState`), which the readings' writer reduces
//!   (symmetry_readings.rs).
//!
//! The pool's plan is bound to all that it is of (`Calibration::identity`,
//! the crate `signoff_measure`'s `PoolIdentity`), an empty pool's too; the
//! calibration's own plan, as the Python bound it (`identity_digest`).

use std::collections::{BTreeMap, BTreeSet};

use buffa::{EnumValue, Message, MessageField};
use calibration_rust_proto::ledare::calibration_batch::Difference;
use calibration_rust_proto::ledare::calibration_plan::Calibration as Requested;
use calibration_rust_proto::ledare::{CalibrationBatch, CalibrationPlan, CalibrationState};
use circuit_rust_proto::ledare::{Device, Mosfet, Package, device};
use compile_rust_proto::ledare::sim as compile;
use data_spec_rust_proto::ledare::spec::DataSpec;
use estimate_part_rust_proto::ledare::EstimatePart;
use extraction_rust_proto::ledare::Extraction;
use magic_netlist::Spice;
use pdk_rust_proto::ledare::Pdk;
use preparation_rust_proto::ledare::spec::WorkflowState;
use quantity_rust_proto::ledare::Quantity;
use sha2::{Digest, Sha256};
use signoff_measure::extract::{Analysis, Terminals, passive_values, read_currents, read_voltages};
use signoff_measure::hooks::{DataSpecHooks, DeclaredSpec, HooksSource, State};
use signoff_measure::identity::{PoolIdentity, digest, pool_identity};
use signoff_measure::transform::{
    current_probes, held_devices, passive_analyses, passive_bench, unit_bench,
};
use signoff_prepared::Process;
use signoff_symmetry::calibration::Request;
use signoff_symmetry::{Evidence, groups, report};
use simulations_rust_proto::ledare::sim::TakenEstimate;
use simulator_facts_rust_proto::ledare::SimulatorFacts;
use symmetry_readings_rust_proto::ledare::SymmetryReadings;
use symmetry_readings_rust_proto::ledare::symmetry_readings::{
    Card, Item, Netlist, Terminals as Recorded, item,
};

use signoff_prepared::{Fault, Measurement, Next, Simulation, Start, decoded, value_error};
use signoff_readings::Class;
use upb_maps::{delimited, double, map, varint};

use crate::{of_symmetry, raised};

/// Monte Carlo samples of two units: a standard deviation from 100 samples
/// is known to about 7 % (operating_point.py's `SAMPLES`).
pub const SAMPLES: u32 = 100;

/// The stages that the calibration takes, at most: the DC state, the held
/// devices and the samples (`max_stages`).
pub const MAX_STAGES: u32 = 3;

/// The pool's one measurement, by the id that a catalog of one bench gives
/// it (preparation.py's `Catalog.for_bench`).
pub const BENCH: &str = "bench/0";

/// The full name of its state's message.
pub const STATE: &str = "ledare.CalibrationState";

/// The least number of seeds in a calibration's session, where the PDK
/// batches Monte Carlo (operating_point.py's `_CalibrationCondition`).
pub const CHUNK: u32 = 32;

/// The text of a netlist's file, `bytes`, as Python's `Path.read_text`
/// reads it: UTF-8, each line end, "\r\n" or "\r", read as "\n"; a
/// UnicodeDecodeError where it isn't UTF-8.
pub fn text(bytes: &[u8]) -> Result<String, Fault> {
    let found = std::str::from_utf8(bytes).map_err(|error| {
        let at = error.valid_up_to();
        let byte = bytes[at];
        let why = match error.error_len() {
            None => "unexpected end of data",
            Some(_) if (0xc2..=0xf4).contains(&byte) => "invalid continuation byte",
            Some(_) => "invalid start byte",
        };
        raised(
            Class::UnicodeDecodeError,
            format!("'utf-8' codec can't decode byte 0x{byte:02x} in position {at}: {why}"),
        )
    })?;
    Ok(found.replace("\r\n", "\n").replace('\r', "\n"))
}

/// The nominal condition, at which the calibration simulates
/// (conditions.py's `nominal`): typical MOSFETs, resistors and capacitors,
/// 27 °C and the core devices' nominal supply.
pub fn nominal() -> compile::Condition {
    let quantity = |value: f64, unit: &str| {
        MessageField::some(Quantity {
            value: Some(value),
            unit: Some(unit.to_string()),
            ..Default::default()
        })
    };
    compile::Condition {
        corner: "tt".to_string(),
        passive_corner: "tt".to_string(),
        temperature: quantity(27.0, "degC"),
        supply_scale: quantity(1.0, "1"),
        supply_class: "core".to_string(),
        ..Default::default()
    }
}

/// The number of seeds in a calibration's session on a PDK whose simulator
/// simulates `facts.samples` Monte Carlo samples in a session
/// (`SimulatorFacts.samples`): at least `CHUNK` where it batches, its own
/// number where it's larger, and 1 where it doesn't batch
/// (operating_point.py's `_CalibrationCondition._session_size`).
pub fn session_size(facts: &SimulatorFacts) -> u32 {
    let size = facts.samples.max(1);
    if size > 1 { size.max(CHUNK) } else { 1 }
}

/// The seeds of the session that simulates the Monte Carlo sample `sample`,
/// from 1, on a PDK whose simulator's facts are `facts`: its chunk of
/// `session_size`, complete, so that a later population of fewer samples
/// reuses its sessions.
pub fn session_seeds(facts: &SimulatorFacts, sample: u32) -> Vec<u32> {
    let size = session_size(facts);
    let first = (sample - 1) / size * size + 1;
    (first..first + size).collect()
}

/// What binds a calibration's plan to the PDK, its descriptor and what
/// Ledare's planning reads of its simulator, the laid-out circuit, the
/// extraction's typed result, `extraction` its bytes, and the SHA-256 of
/// the cells that it was extracted from, `cells_sha256`, where they are
/// given (`PoolIdentity.cells_sha256`): the SHA-256 of each one's bytes,
/// each after its length, 8 bytes big-endian (calibration.py's `identity`),
/// the cells' digest last, so that a calibration of no cells is bound as
/// before them.
pub fn identity_digest(
    pdk: &Process,
    package: &Package,
    extraction: &[u8],
    cells_sha256: Option<&[u8]>,
) -> Vec<u8> {
    let mut hasher = Sha256::new();
    for data in [
        pdk.descriptor.encode_to_vec(),
        pdk.facts.encode_to_vec(),
        package.encode_to_vec(),
        extraction.to_vec(),
    ]
    .into_iter()
    .chain(cells_sha256.map(<[u8]>::to_vec))
    {
        hasher.update((data.len() as u64).to_be_bytes());
        hasher.update(&data);
    }
    hasher.finalize().to_vec()
}

/// The SHA-256 of `plan`'s encoding (`plan_bytes`), which binds a batch to
/// it (calibration.py's `_digest`).
pub fn plan_digest(plan: &CalibrationPlan) -> Vec<u8> {
    Sha256::digest(plan_bytes(plan)).to_vec()
}

/// The encoding of `plan` as Python's protobuf writes it deterministically,
/// so that the pool's state is the Python's bytes: fields in number order
/// with maps in upb's order (`upb_maps`, longer key before
/// proper prefix: "body" before "b"), dropping unknown fields. Keep in sync
/// with `ledare/spec/gate/lib.rs::calibration_plan_bytes` — any change to
/// either must update the other (verified by
/// `calibration_batch_digest_hashes_merged_plan_as_symmetry_reader_does` in
/// `ledare/spec/gate/tests.rs`).
pub fn plan_bytes(plan: &CalibrationPlan) -> Vec<u8> {
    let mut found = Vec::new();
    if !plan.identity_digest.is_empty() {
        delimited(1, &plan.identity_digest, &mut found);
    }
    if plan.samples != 0 {
        varint(2 << 3, &mut found);
        varint(u64::from(plan.samples), &mut found);
    }
    if plan.has_operating_point {
        varint(3 << 3, &mut found);
        varint(1, &mut found);
    }
    // Each device's terminals, `TerminalCurrents` or `TerminalVoltages`,
    // whose one field is a map of each terminal's value.
    let terminals = |values: &BTreeMap<String, f64>, entry: &mut Vec<u8>| {
        let mut value = Vec::new();
        map(1, values, |v, e| double(2, *v, e), &mut value);
        delimited(2, &value, entry);
    };
    map(
        4,
        &plan.currents,
        |found, entry| terminals(&found.amperes, entry),
        &mut found,
    );
    for item in &plan.calibrations {
        delimited(5, &item.encode_to_vec(), &mut found);
    }
    map(
        6,
        &plan.voltages,
        |found, entry| terminals(&found.volts, entry),
        &mut found,
    );
    found
}

/// The encoding of `state` as Python's protobuf writes it deterministically,
/// its plan's by `plan_bytes`.
pub fn state_bytes(state: &CalibrationState) -> Vec<u8> {
    let mut found = Vec::new();
    if state.phase != 0 {
        varint(1 << 3, &mut found);
        varint(u64::from(state.phase), &mut found);
    }
    if let Some(plan) = state.plan.as_option() {
        delimited(2, &plan_bytes(plan), &mut found);
    }
    if let Some(batch) = state.batch.as_option() {
        delimited(3, &batch.encode_to_vec(), &mut found);
    }
    found
}

/// A block's own figures in place of Ledare's estimates, each
/// "<estimate>|<value>", once (taken.py's `estimates`), as the symmetry
/// programs read them of the block's extraction's file
/// (ledare/signoff/symmetry/calibration_files.rs, `taken`), each figure as
/// Rust reads a float, which Rust writes of one so that it reads back the
/// same.
pub fn overrides(arguments: &[String]) -> Result<BTreeMap<String, f64>, Fault> {
    let mut found = BTreeMap::new();
    for argument in arguments {
        let (name, value) = argument
            .split_once('|')
            .filter(|(name, _)| !found.contains_key(*name))
            .ok_or_else(|| {
                value_error(format!(
                    "the override {argument} isn't <estimate>|<value>, once"
                ))
            })?;
        let figure = value.parse::<f64>().map_err(|_| {
            value_error(format!("{} isn't a number", ledare_literals::quoted(value)))
        })?;
        found.insert(name.to_string(), figure);
    }
    Ok(found)
}

/// `error`, of the crate `estimates`, as estimates.py and
/// stress_estimates.py raised it.
pub(crate) fn estimate_error(error: estimates::Error) -> Fault {
    match error {
        estimates::Error::Estimate(words) => value_error(words),
        estimates::Error::Quantity(words) => raised(Class::QuantityError, words),
        estimates::Error::Pdk(words) => raised(Class::PdkError, words),
        estimates::Error::Decode(words) => raised(Class::DecodeError, words),
    }
}

/// What a block's symmetry pool is of, as its planner and its readings'
/// writer are given it: the block's target; the PDK's descriptor, what
/// Ledare's planning reads of its simulator and the circuit that the layout
/// action drew, each as read; the extraction's typed result, and its bytes,
/// which the pool's identity binds; the cells that it was extracted from,
/// a block's layout's, as read, none of a fixture's; the spec of data's
/// hooks, the block's parameters and its use's requirements, the first and
/// last of a block with a spec; Ledare's estimates of a mismatch on the
/// process, each the part that programs read, in order; the names of those
/// that the block declines and its own figures' arguments,
/// `<estimate>|<value>`.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Given {
    pub block: String,
    pub pdk: Vec<u8>,
    pub facts: Vec<u8>,
    pub circuit: Vec<u8>,
    pub extraction: Extraction,
    pub extraction_bytes: Vec<u8>,
    pub cells: Option<Vec<u8>>,
    pub spec: Option<Vec<u8>>,
    pub parameters: Vec<u8>,
    pub requirements: Option<Vec<u8>>,
    pub estimates: Vec<Vec<u8>>,
    pub declined: Vec<String>,
    pub overrides: Vec<String>,
}

/// The pool's catalog (calibration.py's `catalog`): its measurement, of the
/// typical DC state's testbench where it has one, or of the passive units
/// alone; or none, where it needs neither.
#[derive(Clone, Debug, PartialEq)]
pub enum Catalog {
    Empty,
    Bench(Option<compile::Fixture>),
}

/// The symmetry test's calibration of a block (calibration.py's
/// `_CalibrationBench`, as plan.py builds it).
pub struct Calibration {
    /// The PDK's descriptor with what Ledare's planning reads of its
    /// simulator.
    pub pdk: Process,
    pub package: Package,
    /// The extraction's typed result's bytes, which the pool's identity
    /// binds (`PoolIdentity.extraction` and `identity_digest`).
    pub extraction: Vec<u8>,
    /// The SHA-256 of the cells that the extraction was extracted from,
    /// where they are given, which the pool's identity binds
    /// (`PoolIdentity.cells_sha256` and `identity_digest`).
    pub cells_sha256: Option<Vec<u8>>,
    /// The extraction's cards, as the card writer gives them
    /// (`validated_cards`), which the readings record.
    pub cards: Spice,
    /// What the comparison reads of the extraction and of its cells
    /// (`signoff_symmetry::Evidence`): the extracted passives' sizes, by
    /// which it tells parallel passives apart, their points and the cells'
    /// units.
    pub evidence: Evidence,
    /// The spec's hooks, of a block whose groups ask for the drops, which
    /// alone read its DC states (plan.py's `instance`): a spec of data's
    /// (`DataSpecHooks`), or a test's own.
    pub hooks: Option<Box<dyn HooksSource>>,
    /// What the block takes of Ledare's estimates (taken.py's `estimates`):
    /// none loaded where no group of resistors or capacitors may need its
    /// units.
    pub estimated: Vec<EstimatePart>,
    pub declined: BTreeSet<String>,
    pub overrides: BTreeMap<String, f64>,
    /// The pool's identity, its plans' `Preparation.identity`.
    pub identity: String,
    pub catalog: Catalog,
    /// The Monte Carlo samples of each unit, `SAMPLES` but in a test.
    pub samples: u32,
    /// Whether the groups ask for the drops, and for passive units
    /// (mirror.py's `needs_operating_point` and `needs_units`).
    pub(crate) needs_operating_point: bool,
    pub(crate) needs_units: bool,
}

/// The cards of a block's extraction, `extraction`, of `package`'s top
/// module, as the card writer gives them (`extraction_cards::spice`):
/// refused where its ports or its `.subckt` card's pins aren't the
/// schematic's ports, so that the readings record none of a pin that the
/// schematic hasn't. What the PDK's simulator makes of the cards, their
/// cells' and parameters' vocabulary among it, its compile program holds
/// where it compiles them; the pool's identity binds the extraction's bytes
/// whole (`identity_digest`), so that two extractions share no pool.
fn validated_cards(package: &Package, extraction: &Extraction) -> Result<Spice, Fault> {
    let top = (package.modules.iter())
        .find(|module| module.name == package.top)
        .ok_or_else(|| value_error(format!("the circuit has no module {}", package.top)))?;
    let ports: Vec<&str> = top.ports.iter().map(|port| port.name.as_str()).collect();
    let mut own = ports.clone();
    own.sort_unstable();
    let given = |what: &str, names: &[String]| {
        let mut sorted: Vec<&str> = names.iter().map(String::as_str).collect();
        sorted.sort_unstable();
        if sorted == own {
            return Ok(());
        }
        Err(value_error(format!(
            "{}: its extraction's {what} {} aren't its ports {}",
            top.name,
            names.join(" "),
            ports.join(" ")
        )))
    };
    given("ports", &extraction.ports)?;
    if let Some(text) = extraction.text.as_option() {
        given(".subckt card's pins", &text.pins)?;
    }
    extraction_cards::spice(extraction).map_err(|found| value_error(found.0))
}

/// Whether the comparison asks anything of `package`'s groups: the drops,
/// at its typical DC state, or passive units, where calibration.py's
/// `plan` compared them and read the spec's class.
fn compared(package: &Package) -> Result<bool, Fault> {
    Ok(groups::needs_operating_point(package).map_err(of_symmetry)?
        || groups::needs_units(package).map_err(of_symmetry)?)
}

/// The hooks of the spec of data `spec`, a `DataSpec`'s bytes, of the block
/// `package` on `pdk` with `given`'s parameters and requirements, refused
/// as data_spec.py's `made` refuses its class.
pub fn data_spec_hooks(
    spec: &[u8],
    pdk: &Pdk,
    package: &Package,
    given: &Given,
) -> Result<DataSpecHooks, Fault> {
    let found: DataSpec = decoded(spec)?;
    DataSpecHooks::new(
        found,
        pdk.clone(),
        package.clone(),
        given.parameters.clone(),
        given.requirements.clone().unwrap_or_default(),
    )
    .map_err(Fault::Raised)
}

impl Calibration {
    /// The block's choices of the simulator's estimates of a mismatch, in
    /// physical units, which a passive unit's samples deal: each estimate
    /// that the calibration loaded, in their names' order, declined where
    /// the block declines it, with its own figure where it gives one
    /// (`estimate_override`, in % µm), which the PDK's compile program
    /// converts to its netlists' units; none where no group of resistors or
    /// capacitors may need its units (proposals/done/pdk_packages.md, "The
    /// simulations' format").
    pub fn taken(&self) -> Result<Vec<TakenEstimate>, Fault> {
        let mut found: Vec<TakenEstimate> = self
            .estimated
            .iter()
            .map(|part| TakenEstimate {
                name: part.name.clone(),
                declined: self.declined.contains(&part.name),
                figure: self
                    .overrides
                    .get(&part.name)
                    .map_or_else(MessageField::none, |&figure| {
                        MessageField::some(Quantity {
                            value: Some(figure),
                            unit: Some(estimates::OWN_MISMATCH_UNIT.to_string()),
                            ..Default::default()
                        })
                    }),
                ..Default::default()
            })
            .collect();
        found.sort_by(|a, b| a.name.cmp(&b.name));
        Ok(found)
    }

    /// The calibration of `given`, whose descriptor and circuit `pdk` and
    /// `package` are, as plan.py builds it after
    /// it holds the netlist's naming: the spec's hooks, of a block whose
    /// groups the comparison asks of, for the drops or for passive units;
    /// what the block takes of the estimates; and the catalog, which builds
    /// the typical DC state's testbench.
    ///
    /// The spec is read of a block whose units alone the comparison asks
    /// for too, as calibration.py's `plan` read its class wherever it
    /// compared the groups, so that a spec that the planner can't read hooks
    /// of is refused rather than planned as for a block without a spec
    /// (calibration_test.py's `test_the_specs_declarations_are_read_of_its_class`);
    /// plan.py gave `plan` the spec of a block whose groups ask for the drops
    /// alone, and read.py refused the others' later.
    pub fn new(given: &Given, pdk: Process, package: Package) -> Result<Calibration, Fault> {
        let hooks: Option<Box<dyn HooksSource>> = match &given.spec {
            Some(spec) if compared(&package)? => {
                Some(Box::new(data_spec_hooks(spec, &pdk, &package, given)?))
            }
            _ => None,
        };
        Calibration::of(given, pdk, package, hooks, SAMPLES)
    }

    /// The calibration of `given` as `new` makes it, of the spec's `hooks`,
    /// which it keeps of a block whose groups the comparison asks of, its
    /// typical DC state of one whose groups ask for the drops alone, and of
    /// `samples` Monte Carlo samples of each unit.
    pub fn of(
        given: &Given,
        pdk: Process,
        package: Package,
        hooks: Option<Box<dyn HooksSource>>,
        samples: u32,
    ) -> Result<Calibration, Fault> {
        let cards = validated_cards(&package, &given.extraction)?;
        let evidence = Evidence::of(
            Some(&given.extraction),
            given.cells.as_deref(),
            &package,
            &pdk,
        )
        .map_err(of_symmetry)?;
        let cells_sha256 = (given.cells.as_deref()).map(|cells| Sha256::digest(cells).to_vec());
        let needs_operating_point = groups::needs_operating_point(&package).map_err(of_symmetry)?;
        let hooks = if compared(&package)? { hooks } else { None };
        // What the block takes of Ledare's estimates (taken.py's
        // `estimates`).
        let declined: BTreeSet<String> = given.declined.iter().cloned().collect();
        let overrides = overrides(&given.overrides)?;
        let needs_units = groups::needs_units(&package).map_err(of_symmetry)?;
        let estimated = if needs_units {
            // Each as the loader reads it, refused where it has a field
            // that the part doesn't carry (estimates.py's `parsed`).
            let parts = given
                .estimates
                .iter()
                .map(|part| estimates::parsed(&pdk.name, part).map_err(estimate_error))
                .collect::<Result<Vec<_>, _>>()?;
            estimates::taken(&parts, &declined, &overrides).map_err(estimate_error)?;
            parts
        } else {
            Vec::new()
        };
        let identity = digest(&PoolIdentity {
            kind: EnumValue::from(pool_identity::Kind::SYMMETRY),
            block: given.block.clone(),
            pdk: given.pdk.clone(),
            facts: Some(given.facts.clone()),
            circuit: given.circuit.clone(),
            spec: given.spec.clone(),
            parameters: given.parameters.clone(),
            requirements: given.requirements.clone(),
            estimates: given.estimates.clone(),
            declined: given.declined.clone(),
            overrides: overrides
                .iter()
                .map(|(name, &figure)| pool_identity::Override {
                    name: name.clone(),
                    figure,
                    ..Default::default()
                })
                .collect(),
            extraction: Some(given.extraction_bytes.clone()),
            cells_sha256: cells_sha256.clone(),
            ..Default::default()
        });
        let mut found = Calibration {
            pdk,
            package,
            extraction: given.extraction_bytes.clone(),
            cells_sha256,
            cards,
            evidence,
            hooks,
            estimated,
            declined,
            overrides,
            identity,
            catalog: Catalog::Empty,
            samples,
            needs_operating_point,
            needs_units,
        };
        found.catalog = found.catalogued()?;
        Ok(found)
    }

    /// The typical DC state that the spec declares, of a block whose groups
    /// ask for the drops (calibration.py's `state`).
    fn state(&self) -> Option<&State> {
        if !self.needs_operating_point {
            return None;
        }
        self.hooks
            .as_deref()
            .and_then(|hooks| hooks.declared().typical())
    }

    /// The pool's catalog: the typical DC state's testbench at the nominal
    /// condition, where the spec declares one and a group asks for the drops;
    /// else the passive units alone, where the comparison asks for any; else
    /// none (calibration.py's `catalog`).
    fn catalogued(&self) -> Result<Catalog, Fault> {
        let Some(state) = self.state() else {
            let asked = self.needs_units && !self.plan(None)?.calibrations.is_empty();
            return Ok(if asked {
                Catalog::Bench(None)
            } else {
                Catalog::Empty
            });
        };
        let hooks = self.hooks.as_deref().expect("a typical state is a spec's");
        let bench = hooks
            .dc_state(&state.name, &nominal())
            .map_err(Fault::Raised)?;
        Ok(Catalog::Bench(Some(bench)))
    }

    /// The readings that the matched groups' comparison reads as the
    /// planner asks it what it uses (symmetry_program.py's `_readings`, of
    /// `planned`): the netlist parsed, what the spec declares of its DC
    /// states, of a block whose groups ask for the drops, and the operating
    /// point's currents and voltages, where there is one.
    pub fn readings(
        &self,
        operating: Option<(&Terminals<f64>, &Terminals<f64>)>,
    ) -> Result<SymmetryReadings, Fault> {
        let mut found = SymmetryReadings {
            netlist: MessageField::some(self.netlist()?),
            ..Default::default()
        };
        declared_part(
            self.hooks.as_deref().map(|hooks| hooks.declared()),
            &mut found,
        );
        if let Some((currents, voltages)) = operating {
            found.calibrated = true;
            found.has_operating_point = true;
            found.currents = recorded(by_terminal(currents));
            found.voltages = recorded(by_terminal(voltages));
        }
        Ok(found)
    }

    /// The extracted netlist as the readings record it (`netlist_part`), the
    /// extraction's cards (`validated_cards`).
    pub fn netlist(&self) -> Result<Netlist, Fault> {
        Ok(netlist_part(&self.cards))
    }

    /// The calibration's plan: the units and the currents per finger that
    /// the comparison uses, of MOSFETs at the typical DC state, given by its
    /// currents and voltages (`operating`), and of resistors and capacitors,
    /// each with what its spread rests on, its samples dealing the estimates
    /// as the block takes them (calibration.py's `plan`). The comparison is
    /// the symmetry crate's, in one pass (`plan_calibrations`), which refuses
    /// what the groups' comparison refuses, and no more.
    pub fn plan(
        &self,
        operating: Option<(&Terminals<f64>, &Terminals<f64>)>,
    ) -> Result<CalibrationPlan, Fault> {
        let mut found = CalibrationPlan {
            identity_digest: identity_digest(
                &self.pdk,
                &self.package,
                &self.extraction,
                self.cells_sha256.as_deref(),
            ),
            samples: self.samples,
            ..Default::default()
        };
        let operating = if self.state().is_some() {
            // The pool measures the DC state before it plans the units.
            let (currents, voltages) = operating.ok_or_else(|| {
                raised(
                    Class::AssertionError,
                    "the calibration's DC state is measured in its pool",
                )
            })?;
            found.has_operating_point = true;
            for (device, terminals) in by_terminal(currents) {
                found
                    .currents
                    .entry(device)
                    .or_default()
                    .amperes
                    .extend(terminals);
            }
            for (device, terminals) in by_terminal(voltages) {
                found
                    .voltages
                    .entry(device)
                    .or_default()
                    .volts
                    .extend(terminals);
            }
            Some((currents, voltages))
        } else if !self.needs_units {
            return Ok(found);
        } else {
            None
        };
        let readings = self.readings(operating)?;
        let overridden: BTreeSet<String> = self.overrides.keys().cloned().collect();
        for request in
            report::plan_calibrations(&self.package, &self.pdk, &self.evidence, &readings)
                .map_err(of_symmetry)?
        {
            found.calibrations.push(match request {
                Request::Sigma { unit, amperes } => Requested {
                    unit: MessageField::some(decoded::<Mosfet>(&unit)?),
                    amperes,
                    ..Default::default()
                },
                Request::Unit { device } => {
                    let passive: Device = decoded(&device)?;
                    let cell = match &passive.kind {
                        Some(device::Kind::PdkResistor(r)) => r.cell.clone(),
                        Some(device::Kind::PdkCapacitor(c)) => c.cell.clone(),
                        // The comparison asks for units of its groups of
                        // resistors and capacitors alone.
                        Some(
                            device::Kind::Mosfet(_)
                            | device::Kind::PdkDiode(_)
                            | device::Kind::IdealResistor(_)
                            | device::Kind::IdealCapacitor(_)
                            | device::Kind::IdealInductor(_)
                            | device::Kind::VoltageSource(_)
                            | device::Kind::CurrentSource(_)
                            | device::Kind::Vcvs(_)
                            | device::Kind::Vccs(_)
                            | device::Kind::Switch(_),
                        )
                        | None => {
                            return Err(raised(
                                Class::AssertionError,
                                "a unit of no resistor or capacitor",
                            ));
                        }
                    };
                    let resting = estimates::resting_of_cell(
                        &self.pdk,
                        &self.pdk.facts,
                        &cell,
                        &self.estimated,
                        &self.declined,
                        &overridden,
                    )
                    .map_err(estimate_error)?;
                    Requested {
                        passive: MessageField::some(passive),
                        resting,
                        ..Default::default()
                    }
                }
            });
        }
        Ok(found)
    }

    /// The samples of the units that the comparison asks for, at the
    /// typical DC state's `operating` currents and voltages where it has
    /// one, as the phase after it (calibration.py's `_plan`): each unit's
    /// `SAMPLES` Monte Carlo samples of mismatch at the nominal condition,
    /// in turn, a passive unit's dealing the estimates as the block takes
    /// them; done at once, with an empty batch, where it asks for none.
    pub fn planned(
        &self,
        operating: Option<(&Terminals<f64>, &Terminals<f64>)>,
    ) -> Result<Next, Fault> {
        self.samples_of(self.plan(operating)?)
    }

    /// The samples of the units of `plan`, the phase that measures them, or
    /// done at once where it has none (`planned`'s).
    pub fn samples_of(&self, plan: CalibrationPlan) -> Result<Next, Fault> {
        let mut simulations = Vec::new();
        for item in &plan.calibrations {
            // A passive unit's samples deal the block's choices of the
            // simulator's estimates (`taken`), and a MOSFET unit's none.
            let (testbench, analyses, deals) = match item.passive.as_option() {
                Some(passive) => (
                    passive_bench(passive).map_err(Fault::Raised)?,
                    passive_analyses(passive).map_err(Fault::Raised)?,
                    true,
                ),
                None => (
                    unit_bench(&item.unit, item.amperes).map_err(Fault::Raised)?,
                    vec![op()],
                    false,
                ),
            };
            let fixture = compile::Fixture {
                testbench: MessageField::some(testbench),
                ..Default::default()
            };
            for sample in 1..=plan.samples {
                simulations.push(Simulation {
                    fixture: fixture.clone(),
                    condition: compile::Condition {
                        sample,
                        mismatch: true,
                        session_seeds: session_seeds(&self.pdk.facts, sample),
                        ..nominal()
                    },
                    plan: analysed(analyses.clone(), Vec::new()),
                    deals,
                });
            }
        }
        let mut state = CalibrationState {
            phase: 2,
            plan: MessageField::some(plan),
            ..Default::default()
        };
        if simulations.is_empty() {
            state.batch = MessageField::some(CalibrationBatch {
                plan_digest: plan_digest(&state.plan),
                batch_count: 1,
                ..Default::default()
            });
            return Ok(Next::Done {
                state: state_bytes(&state),
            });
        }
        Ok(Next::Step {
            simulations,
            state: state_bytes(&state),
        })
    }

    /// The typical DC state's testbench, which the catalog built; an
    /// assertion where it has none, as the Python asserted.
    fn bench(&self) -> Result<&compile::Fixture, Fault> {
        match &self.catalog {
            Catalog::Bench(Some(bench)) => Ok(bench),
            _ => Err(raised(Class::AssertionError, "")),
        }
    }
}

/// `values`, each device's value at each of its terminals, as plain maps.
fn by_terminal(values: &Terminals<f64>) -> Vec<(String, BTreeMap<String, f64>)> {
    values
        .iter()
        .map(|(device, terminals)| {
            (
                device.clone(),
                terminals.iter().map(|(t, &v)| (t.clone(), v)).collect(),
            )
        })
        .collect()
}

/// An operating point, as the deck compiler takes it.
fn op() -> compile::Analysis {
    compile::Analysis {
        kind: Some(compile::analysis::Kind::Op(Box::default())),
        ..Default::default()
    }
}

/// What a simulation simulates, as the deck compiler takes it: its
/// `analyses`, saving the nets `probes` inside its instances.
fn analysed(analyses: Vec<compile::Analysis>, probes: Vec<String>) -> compile::Simulation {
    compile::Simulation {
        analyses,
        probes,
        ..Default::default()
    }
}

/// The first session's first analysis of `sessions`, as
/// `data.sessions[0][0]` indexed it.
fn first(sessions: &[Vec<Analysis>]) -> Result<&Analysis, Fault> {
    sessions
        .first()
        .and_then(|session| session.first())
        .ok_or_else(|| raised(Class::IndexError, "tuple index out of range"))
}

/// The calibration's state, of `state`, as `MeasurementData.state_as`
/// takes it: a TypeError where it is of no calibration.
pub fn calibration_state(state: &WorkflowState) -> Result<CalibrationState, Fault> {
    if state.type_name != STATE {
        return Err(raised(
            Class::TypeError,
            "expected workflow state CalibrationState",
        ));
    }
    Ok(decoded(&state.payload)?)
}

/// Each sample's difference of the phase-2 `sessions` of `plan`'s units, in
/// the plan's order, each unit's samples in turn (calibration.py's
/// `_advance` at phase 2): a MOSFET's units' gate voltages' difference, a
/// resistor's or a capacitor's units' relative difference and their mean
/// value; a ValueError where the population isn't whole.
pub fn measured(
    plan: &CalibrationPlan,
    sessions: &[Vec<Analysis>],
) -> Result<CalibrationBatch, Fault> {
    let samples = plan.samples as usize;
    if sessions.len() != plan.calibrations.len() * samples {
        return Err(value_error("incomplete calibration waveform population"));
    }
    let mut found = CalibrationBatch {
        plan_digest: plan_digest(plan),
        batch_count: 1,
        ..Default::default()
    };
    for (index, session) in sessions.iter().enumerate() {
        let point = match &session[..] {
            [point] => point,
            [] => {
                return Err(value_error(
                    "not enough values to unpack (expected 1, got 0)",
                ));
            }
            many => {
                return Err(value_error(format!(
                    "too many values to unpack (expected 1, got {})",
                    many.len()
                )));
            }
        };
        let (group, sample) = (index / samples, index % samples);
        let calibration_index = u32::try_from(group).expect("a unit of a u32 count");
        let sample = u32::try_from(sample + 1).expect("a sample of a u32 count");
        found
            .differences
            .push(match plan.calibrations[group].passive.as_option() {
                Some(passive) => {
                    let (first, second) = passive_values(passive, point).map_err(Fault::Raised)?;
                    if second == 0.0 {
                        return Err(raised(Class::ZeroDivisionError, "float division by zero"));
                    }
                    Difference {
                        calibration_index,
                        sample,
                        relative: first / second - 1.0,
                        value: (first + second) / 2.0,
                        ..Default::default()
                    }
                }
                None => Difference {
                    calibration_index,
                    sample,
                    volts: point.scalar_v("g1", &[]).map_err(Fault::Raised)?
                        - point.scalar_v("g2", &[]).map_err(Fault::Raised)?,
                    ..Default::default()
                },
            });
    }
    Ok(found)
}

impl Measurement for Calibration {
    fn ids(&self) -> Vec<String> {
        match self.catalog {
            Catalog::Empty => Vec::new(),
            Catalog::Bench(_) => vec![BENCH.to_string()],
        }
    }

    fn max_stages(&self, _: &str) -> u32 {
        MAX_STAGES
    }

    fn type_name(&self) -> &str {
        STATE
    }

    /// The typical DC state's operating point, probed inside the block; or,
    /// without a DC state, the passive units' samples at once
    /// (`_CalibrationBench._start`).
    fn start(&self, _: &str) -> Result<Start, Fault> {
        match &self.catalog {
            Catalog::Bench(Some(bench)) => Ok(Start::Step {
                simulations: vec![Simulation {
                    fixture: bench.clone(),
                    condition: nominal(),
                    plan: analysed(
                        vec![op()],
                        current_probes(&bench.testbench, &self.package).map_err(Fault::Raised)?,
                    ),
                    deals: false,
                }],
                state: state_bytes(&CalibrationState::default()),
            }),
            _ => match self.planned(None)? {
                Next::Step { simulations, state } => Ok(Start::Step { simulations, state }),
                Next::Done { .. } => Err(raised(
                    Class::AssertionError,
                    "the comparison asks for units",
                )),
            },
        }
    }

    /// The phase after `state`'s, of its stage's `sessions`
    /// (`_CalibrationBench._advance`).
    fn advance(
        &self,
        _: &str,
        state: &WorkflowState,
        sessions: Vec<Vec<Analysis>>,
    ) -> Result<Next, Fault> {
        let state = calibration_state(state)?;
        match state.phase {
            0 => {
                let bench = self.bench()?;
                let held = held_devices(&bench.testbench, &self.package, first(&sessions)?)
                    .map_err(Fault::Raised)?;
                Ok(Next::Step {
                    simulations: vec![Simulation {
                        fixture: compile::Fixture {
                            testbench: MessageField::some(held),
                            ..Default::default()
                        },
                        condition: nominal(),
                        plan: analysed(vec![op()], Vec::new()),
                        deals: false,
                    }],
                    state: state_bytes(&CalibrationState {
                        phase: 1,
                        ..Default::default()
                    }),
                })
            }
            1 => {
                let bench = self.bench()?;
                let result = first(&sessions)?;
                let currents = read_currents(&bench.testbench, &self.package, result)
                    .map_err(Fault::Raised)?;
                let voltages = read_voltages(&bench.testbench, &self.package, result)
                    .map_err(Fault::Raised)?;
                self.planned(Some((&currents, &voltages)))
            }
            2 => {
                let plan = state.plan.as_option().cloned().unwrap_or_default();
                let batch = measured(&plan, &sessions)?;
                Ok(Next::Done {
                    state: state_bytes(&CalibrationState {
                        phase: 3,
                        plan: MessageField::some(plan),
                        batch: MessageField::some(batch),
                        ..Default::default()
                    }),
                })
            }
            _ => Err(value_error("unknown calibration workflow phase")),
        }
    }
}

/// `values`, each device's value at each of its terminals, as the readings
/// record them: by device and then terminal, each sorted by name
/// (symmetry_readings.py's `_terminals`).
pub fn recorded(
    values: impl IntoIterator<Item = (String, BTreeMap<String, f64>)>,
) -> Vec<Recorded> {
    let sorted: BTreeMap<String, BTreeMap<String, f64>> = values.into_iter().collect();
    sorted
        .into_iter()
        .map(|(device, terminals)| Recorded {
            device,
            terminals: terminals.keys().cloned().collect(),
            values: terminals.values().copied().collect(),
            ..Default::default()
        })
        .collect()
}

/// Records in `into` what the block's spec declares of its typical DC
/// state, `declared`, None for a block without a spec
/// (symmetry_readings.py's `declared_part`).
pub fn declared_part(declared: Option<&DeclaredSpec>, into: &mut SymmetryReadings) {
    into.spec = declared.is_some();
    let Some(declared) = declared else {
        return;
    };
    if let Some(state) = declared.typical() {
        into.typical_state = Some(state.name.clone());
    }
    if let Some(reason) = &declared.no_dc_state {
        into.no_operating_point = Some(reason.clone());
    }
}

/// `spice` as the readings record it (symmetry_readings.py's
/// `netlist_part`).
pub fn netlist_part(spice: &Spice) -> Netlist {
    let count = |n: usize| u32::try_from(n).expect("a netlist of u32 lines");
    Netlist {
        head: spice.head.clone(),
        subckt: spice.subckt.clone(),
        pins: spice.pins.clone(),
        widths: spice.widths.iter().map(|&w| count(w)).collect(),
        body: spice
            .body
            .iter()
            .map(|found| Item {
                item: Some(match found {
                    magic_netlist::Item::Card(card) => item::Item::Card(Box::new(Card {
                        words: card.words.clone(),
                        line: count(card.line),
                        comment: card.comment.clone(),
                        ..Default::default()
                    })),
                    magic_netlist::Item::Comment(comment) => item::Item::Comment(comment.clone()),
                }),
                ..Default::default()
            })
            .collect(),
        ends: spice.ends.clone(),
        tail: spice.tail.clone(),
        ..Default::default()
    }
}

#[cfg(test)]
#[path = "symmetry_plan_tests.rs"]
mod tests;
