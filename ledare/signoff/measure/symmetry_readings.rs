// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The symmetry check's readings, as its pool's readings' writer writes them
//! (ledare/signoff/symmetry/read.py's `written`): of the calibration that
//! the pool measured, whose terminal plan holds every sample's difference,
//! the operating point and each unit's spread, reduced from complete
//! populations in sample order (calibration.py's `reduce`, `reduced`); what
//! the block's spec declares of its typical DC state; and the extracted
//! netlist parsed (symmetry_readings.py's `calibration_part`,
//! `declared_part` and `netlist_part`), refused in read.py's order. A
//! calibration whose simulation failed, as its session records it, is
//! recorded as failed, in ngspice's words, which the report's action fails
//! on (proposals/done/looks.md, step 11).

use std::collections::BTreeMap;

use calibration_rust_proto::ledare::CalibrationBatch;
use calibration_rust_proto::ledare::CalibrationPlan;
use calibration_rust_proto::ledare::calibration_batch::Difference;
use circuit_rust_proto::ledare::Package;
use expectations::estimates::Refusal;
use expectations::statistics;
use preparation_rust_proto::ledare::spec::Preparation;
use quantity_rust_proto::ledare::Quantity;
use signoff_measure::hooks::{DeclaredSpec, HooksSource};
use signoff_symmetry::compare;
use spec_decode::stages::Stages;
use symmetry_readings_rust_proto::ledare::SymmetryReadings;
use symmetry_readings_rust_proto::ledare::symmetry_readings::{Sigma, Unit};

use buffa::{Message, MessageField};
use signoff_prepared::{Fault, Measurement, data_of, failure_of, validate, value_error};
use signoff_readings::Class;

use crate::symmetry_plan::{
    BENCH, Calibration, Given, calibration_state, data_spec_hooks, declared_part, identity_digest,
    plan_digest, recorded, session_size,
};
use crate::{of_symmetry, raised};

/// A passive unit's spread, its mean value and what the spread rests on,
/// as the readings record it.
#[derive(Clone, Debug, PartialEq)]
pub struct PassiveUnit {
    pub spread: f64,
    pub value: f64,
    pub resting: String,
}

/// What the calibration's measurement is reduced to, as its readings record
/// it (symmetry_readings.py's `Calibration`): whether the typical DC state
/// was measured, each device's currents and voltages there, each by its
/// terminals, each MOSFET unit's spread, by its encoding and its current,
/// and each passive unit's, by its device's encoding, each in the plan's
/// order, as a dict of them kept them.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Reduced {
    pub has_operating_point: bool,
    pub currents: BTreeMap<String, BTreeMap<String, f64>>,
    pub voltages: BTreeMap<String, BTreeMap<String, f64>>,
    pub sigmas: Vec<((Vec<u8>, f64), f64)>,
    pub units: Vec<(Vec<u8>, PassiveUnit)>,
}

/// `refusal`, the expectation core's, as spec.py's `sigma` raises it.
fn statistic(refusal: Refusal) -> Fault {
    match refusal {
        Refusal::Type(words) => raised(Class::TypeError, words),
        Refusal::Value(words) => value_error(words),
        Refusal::Quantity(words) => raised(Class::QuantityError, words),
        Refusal::ZeroDivision => raised(Class::ZeroDivisionError, "float division by zero"),
    }
}

/// The lower 95 % bound of the spread of the population of `values`, each
/// a quantity of `unit`, so that a high draw doesn't loosen the limits
/// (spec.py's `sigma`, the expectation core's).
fn lower(values: impl Iterator<Item = f64>, unit: &str) -> Result<f64, Fault> {
    let samples: Vec<Quantity> = values
        .map(|value| Quantity {
            value: Some(value),
            unit: Some(unit.to_string()),
            ..Default::default()
        })
        .collect();
    Ok(statistics::sigma(&samples).map_err(statistic)?.0.lower)
}

/// The calibration of `plan` and its `batches`, each sample's difference,
/// of the circuit `package` laid out on the PDK of `pdk`, its descriptor with
/// what Ledare's planning reads of its simulator, and extracted as the
/// extraction whose bytes are `extraction`, of the cells whose SHA-256 is
/// `cells_sha256`, where they are given, reduced (calibration.py's
/// `reduce`): held first to be of them (`identity_digest`),
/// every sample of every unit there once, in the batch that owns its
/// session, then each unit's population reduced in sample order, a
/// MOSFET's to the lower bound of its gate voltages' difference's spread, a
/// passive unit's to its relative difference's and its mean value.
pub fn reduce(
    plan: &CalibrationPlan,
    batches: &[CalibrationBatch],
    pdk: &signoff_prepared::Process,
    package: &Package,
    extraction: &[u8],
    cells_sha256: Option<&[u8]>,
) -> Result<Reduced, Fault> {
    if plan.identity_digest != identity_digest(pdk, package, extraction, cells_sha256) {
        return Err(value_error(
            "calibration plan belongs to another PDK, circuit, extraction or layout's cells",
        ));
    }
    if plan.samples < 2 || batches.first().is_none_or(|first| first.batch_count < 1) {
        return Err(value_error("invalid calibration plan or missing batches"));
    }
    let count = batches[0].batch_count;
    let digest = plan_digest(plan);
    let size = session_size(&pdk.facts);
    let sessions = plan.samples.div_ceil(size);
    let units = plan.calibrations.len();
    let mut seen = std::collections::BTreeSet::new();
    let mut values: BTreeMap<(u32, u32), &Difference> = BTreeMap::new();
    for measured in batches {
        if measured.plan_digest != digest {
            return Err(value_error("calibration batch belongs to another plan"));
        }
        if measured.batch_count != count || measured.batch_index >= count {
            return Err(value_error("inconsistent calibration batch coordinates"));
        }
        if !seen.insert(measured.batch_index) {
            return Err(value_error("duplicate calibration batch"));
        }
        for difference in &measured.differences {
            let key = (difference.calibration_index, difference.sample);
            if !((key.0 as usize) < units && 1 <= key.1 && key.1 <= plan.samples) {
                return Err(value_error("unexpected calibration sample"));
            }
            let owner = (u64::from(key.0) * u64::from(sessions) + u64::from((key.1 - 1) / size))
                % u64::from(count);
            if owner != u64::from(measured.batch_index) || values.contains_key(&key) {
                return Err(value_error("duplicate or misassigned calibration sample"));
            }
            values.insert(key, difference);
        }
    }
    if !seen.iter().copied().eq(0..count) {
        return Err(value_error("missing calibration batches"));
    }
    if values.len() != units * plan.samples as usize {
        return Err(value_error("missing calibration samples"));
    }
    let mosfets = plan.calibrations.iter().any(|item| !item.passive.is_set());
    if !plan.has_operating_point && (!plan.currents.is_empty() || mosfets) {
        return Err(value_error("calibration data without an operating point"));
    }
    let mut found = Reduced {
        has_operating_point: plan.has_operating_point,
        currents: plan
            .currents
            .iter()
            .map(|(device, terminals)| (device.clone(), terminals.amperes.clone()))
            .collect(),
        voltages: plan
            .voltages
            .iter()
            .map(|(device, terminals)| (device.clone(), terminals.volts.clone()))
            .collect(),
        ..Default::default()
    };
    for (index, item) in plan.calibrations.iter().enumerate() {
        let index = u32::try_from(index).expect("a unit of a u32 count");
        let population: Vec<&Difference> = (1..=plan.samples)
            .map(|sample| values[&(index, sample)])
            .collect();
        match item.passive.as_option() {
            Some(passive) => {
                let spread = lower(population.iter().map(|d| d.relative), "1")?;
                let total = statistics::builtin_sum(
                    &population.iter().map(|d| d.value).collect::<Vec<_>>(),
                );
                let unit = PassiveUnit {
                    spread,
                    value: total / population.len() as f64,
                    resting: item.resting.clone(),
                };
                let key = passive.encode_to_vec();
                // A dict's: the first key's place, the last value.
                match found.units.iter_mut().find(|(device, _)| *device == key) {
                    Some((_, kept)) => *kept = unit,
                    None => found.units.push((key, unit)),
                }
            }
            None => {
                let sigma = lower(population.iter().map(|d| d.volts), "V")?;
                let key = (item.unit.encode_to_vec(), item.amperes);
                // A tuple of bytes and a float, which equals another of
                // equal bytes and an equal float: -0.0 finds 0.0, and NaN
                // nothing.
                match found
                    .sigmas
                    .iter_mut()
                    .find(|((unit, amperes), _)| *unit == key.0 && *amperes == key.1)
                {
                    Some((_, kept)) => *kept = sigma,
                    None => found.sigmas.push((key, sigma)),
                }
            }
        }
    }
    Ok(found)
}

/// Records `found` in `into`, as the readings record it
/// (symmetry_readings.py's `calibration_part`).
pub fn calibration_part(found: &Reduced, into: &mut SymmetryReadings) {
    into.calibrated = true;
    into.has_operating_point = found.has_operating_point;
    into.currents = recorded(found.currents.clone());
    into.voltages = recorded(found.voltages.clone());
    into.sigmas = found
        .sigmas
        .iter()
        .map(|((unit, amperes), sigma)| Sigma {
            unit: unit.clone(),
            amperes: *amperes,
            sigma: *sigma,
            ..Default::default()
        })
        .collect();
    into.units = found
        .units
        .iter()
        .map(|(device, unit)| Unit {
            device: device.clone(),
            spread: unit.spread,
            value: unit.value,
            resting: unit.resting.clone(),
            ..Default::default()
        })
        .collect();
}

/// What the block's spec, of `given`, declares, None for a block without a
/// spec: of the calibration's hooks where it loaded them, else of the spec
/// of data's file, refused as the planner refuses it (read.py's
/// `spec_class`).
fn declared(calibration: &Calibration, given: &Given) -> Result<Option<DeclaredSpec>, Fault> {
    if let Some(hooks) = &calibration.hooks {
        return Ok(Some(hooks.declared().clone()));
    }
    let Some(spec) = &given.spec else {
        return Ok(None);
    };
    let hooks = data_spec_hooks(spec, &calibration.pdk, &calibration.package, given)?;
    Ok(Some(hooks.declared().clone()))
}

/// The symmetry check's readings of `calibration`, of `given`, and of its
/// pool's terminal plan `planned`, whose simulations `stages` places and
/// reads, each held to what it read back, in the order that read.py's
/// `written` refused them: the plan, held to the catalog and to be complete; every
/// session of its measurement's last stage read; the calibration reduced,
/// or, where its last stage's simulation failed (`failure_of`), the
/// failure's words recorded in its place (`SymmetryReadings.failed`), which
/// the report's action fails on; then the spec's declarations, the symmetry
/// intents and the extracted netlist parsed.
pub fn written(
    calibration: &Calibration,
    given: &Given,
    planned: &Preparation,
    stages: &Stages,
) -> Result<SymmetryReadings, Fault> {
    let found = validate(planned, &calibration.identity, &calibration.ids(), true)?;
    let mut readings = SymmetryReadings::default();
    // The calibration reduced, and so refused where it can't be, before the
    // spec's declarations are read and the netlist parsed, as the report's
    // program reduced it before it measured the netlist. Its measurement's
    // sessions are read first, as binding its bench read them.
    if let Some(invocation) = found.get(BENCH) {
        match failure_of(invocation, stages)? {
            Some(words) => readings.failed = words,
            None => {
                data_of(invocation, stages, &invocation.id)?;
                let state =
                    calibration_state(&invocation.state.as_option().cloned().unwrap_or_default())?;
                let batch = state.batch.as_option().cloned().unwrap_or_default();
                let reduced = reduce(
                    &state.plan,
                    &[batch],
                    &calibration.pdk,
                    &calibration.package,
                    &calibration.extraction,
                    calibration.cells_sha256.as_deref(),
                )?;
                calibration_part(&reduced, &mut readings);
            }
        }
    }
    let declared = declared(calibration, given)?;
    // The symmetry intents refused before the netlist is parsed, as the
    // report's program refused them.
    compare::symmetric(&calibration.package).map_err(of_symmetry)?;
    declared_part(declared.as_ref(), &mut readings);
    readings.netlist = MessageField::some(calibration.netlist()?);
    Ok(readings)
}

#[cfg(test)]
#[path = "symmetry_readings_tests.rs"]
mod tests;
