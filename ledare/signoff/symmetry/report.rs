// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The symmetry check's report (symmetry_report.proto's `SymmetryReport`),
//! of the circuit that the layout action drew and of the check's readings,
//! as check.py's `report_of` assembled it, of the crate's comparisons: the
//! pairs' (`compare`) and the matched groups' (`groups`), at the readings'
//! calibration, with what the spec declares of its typical DC state.

use std::collections::HashMap;
use std::rc::Rc;

use buffa::MessageField;
use circuit_rust_proto::ledare::Package;
use pdk_rust_proto::ledare::Pdk;
use symmetry_readings_rust_proto::ledare::SymmetryReadings;
use symmetry_report_rust_proto::ledare::{
    CouplingPlacement, GroupParasitics, MemberComparison as Member, MirrorComparison,
    ParasiticRule, SymmetryMismatch, SymmetryReport,
};

use crate::Raised;
use crate::allocation::{Evidence, Sizing};
use crate::calibration::{Collecting, InProcess, Request};
use crate::groups::MemberComparison;
use crate::{calibration, cards, compare, groups};

/// The report of the extracted netlist of `package`'s top module, as
/// `readings` give it, of what `evidence` holds of its extraction and its
/// cells, on `pdk`: its nets' parasitics against
/// their mirror images', where the circuit has symmetric or mirrored
/// pairs, and the members of its matched groups by their explicit
/// electrical intents, at the readings' calibration; and what the spec
/// says of its typical DC state, or why it declares none, where the block
/// has a spec. The calibration is the readings', or, where `given`, as a
/// sweep or a test gives it in process (`calibration::asked`). Each refusal
/// is check.py's, in its order: the symmetry intents', the pairs'
/// comparison's, the calibration's, then the groups'.
pub fn report(
    package: &Package,
    pdk: &Pdk,
    evidence: &Evidence,
    readings: &SymmetryReadings,
    given: Option<&InProcess>,
) -> Result<SymmetryReport, Raised> {
    let mut found = SymmetryReport {
        cell: package.top.clone(),
        pdk: pdk.name.clone(),
        symmetric: compare::symmetric(package)?,
        ..Default::default()
    };
    if readings.spec {
        found.typical_state = readings
            .typical_state
            .as_deref()
            .map_or_else(String::new, |state| format!("the DC state {state}"));
        found.no_operating_point = readings.no_operating_point.clone().unwrap_or_default();
    }
    let empty = Default::default();
    let read = cards::cards(readings.netlist.as_option().unwrap_or(&empty));
    // The flat schematic, which the pairs read first where the circuit has
    // them, and the groups after them.
    let mut schematic = None;
    if found.symmetric {
        let flat = schematic.insert(compare::Schematic::of(package)?);
        let sizing = Sizing::of(pdk, evidence);
        let comparison = compare::compare(&read, package, flat, &sizing)?;
        found.compared = count(comparison.compared);
        found.unmirrored = comparison.unmirrored;
        found.mismatches = comparison
            .mismatches
            .iter()
            .map(|m| SymmetryMismatch {
                quantity: m.quantity.to_string(),
                mirror: m.mirror.to_string(),
                value: m.value,
                mirror_value: m.mirror_value,
                unit: m.unit.to_string(),
                nets: m.of.nets.clone(),
                devices: m.of.devices.clone(),
                mirror_nets: m.mirror_of.nets.clone(),
                mirror_devices: m.mirror_of.devices.clone(),
                ..Default::default()
            })
            .collect();
        found.comparisons = comparison
            .comparisons
            .iter()
            .map(|c| MirrorComparison {
                quantity: c.quantity.to_string(),
                mirror: c.mirror.to_string(),
                value: c.value,
                mirror_value: c.mirror_value,
                unit: c.unit.to_string(),
                limit: c.limit,
                nets: c.of.nets.clone(),
                devices: c.of.devices.clone(),
                mirror_nets: c.mirror_of.nets.clone(),
                mirror_devices: c.mirror_of.devices.clone(),
                ..Default::default()
            })
            .collect();
        found.coupling_placements = comparison
            .coupling_placements
            .iter()
            .map(|p| CouplingPlacement {
                quantity: p.quantity.to_string(),
                mirror: p.mirror.to_string(),
                value: p.value,
                mirror_value: p.mirror_value,
                capacitance: p.capacitance,
                mirror_capacitance: p.mirror_capacitance,
                unit: p.unit.to_string(),
                ported: p.ported,
                nets: p.of.nets.clone(),
                devices: p.of.devices.clone(),
                mirror_nets: p.mirror_of.nets.clone(),
                mirror_devices: p.mirror_of.devices.clone(),
                ..Default::default()
            })
            .collect();
    }
    found.groups = compared_groups(
        &read,
        package,
        pdk,
        evidence,
        readings,
        given,
        schematic.as_ref(),
    )?;
    Ok(found)
}

/// The requests of the calibration that the matched groups' comparison asks
/// for, each once, in the order that it first asks them, as the symmetry
/// planner finds them: of `readings` built in process, in one pass of the
/// comparison (`groups::compare_groups`), its calibration collected
/// (`calibration::collecting`), with what the groups' comparison refuses,
/// and no more: the symmetry intents' refusal and the pairs' comparison's,
/// which come before it, are the report's (commit aadc0bc0f), where a drain
/// cut from its pin is refused after the calibration that the groups ask
/// for has been simulated. The Python planner asked them one by one, a run
/// of the report program for each (calibration.py's `plan`), until step 8
/// of proposals/done/measurement_api.md.
pub fn plan_calibrations(
    package: &Package,
    pdk: &Pdk,
    evidence: &Evidence,
    readings: &SymmetryReadings,
) -> Result<Vec<Request>, Raised> {
    let collecting = Rc::new(Collecting::default());
    let calibrated = calibration::collecting(readings, &collecting)?;
    let empty = Default::default();
    let read = cards::cards(readings.netlist.as_option().unwrap_or(&empty));
    groups::compare_groups(&read, package, pdk, evidence, &calibrated)?;
    Ok(collecting.requests())
}

/// The PDK's extracted cells, of its descriptor `pdk`: the cell that Magic
/// extracts each capacitor class as, where it gives one, by the
/// schematic's cell (eda.py's `extracted_cells`), the last of a cell named
/// twice, as a dict kept it; which the report's program and the symmetry
/// calibration's planner and readings' writer give `report`,
/// `plan_calibrations` and the comparisons.
pub fn extracted_cells(pdk: &Pdk) -> HashMap<String, String> {
    pdk.capacitor_classes
        .iter()
        .filter(|capacitor| !capacitor.extracted_cell.is_empty())
        .map(|capacitor| (capacitor.extracted_cell.clone(), capacitor.cell.clone()))
        .collect()
}

/// The matched groups compared at the readings' calibration, or at the one
/// that `given` asks for, as the report holds them, of the flat schematic
/// `schematic`, where the pairs read it first.
fn compared_groups(
    read: &[cards::Card<'_>],
    package: &Package,
    pdk: &Pdk,
    evidence: &Evidence,
    readings: &SymmetryReadings,
    given: Option<&InProcess>,
    schematic: Option<&compare::Schematic<'_>>,
) -> Result<Vec<GroupParasitics>, Raised> {
    let calibrated = match given {
        Some(given) => calibration::asked(readings, given)?,
        None => calibration::calibrated(readings)?,
    };
    let mut found = Vec::new();
    for group in groups::compare_groups_of(read, package, pdk, evidence, &calibrated, schematic)? {
        let rules = group
            .rules
            .iter()
            .map(|rule| ParasiticRule {
                rule: rule.rule.to_string(),
                not_checked: rule.not_checked.clone(),
                compared: count(rule.comparisons.len()),
                covered: count(rule.covered),
                finger_current: rule.finger_current,
                unit_sigma: rule.unit_sigma,
                unit_spread: rule.unit_spread,
                resting: rule.resting.clone(),
                passive: rule.passive,
                worst: rule
                    .worst()
                    .map_or_else(MessageField::none, |w| MessageField::some(member(w))),
                shortfalls: rule.shortfalls().into_iter().map(member).collect(),
                ..Default::default()
            })
            .collect();
        found.push(GroupParasitics {
            group: group.group,
            level: group.level,
            not_checked: group.not_checked,
            rules,
            members: group.members,
            ..Default::default()
        });
    }
    Ok(found)
}

/// A count as the report's int64 holds it, which no count of a netlist's
/// comparisons passes.
fn count(n: usize) -> i64 {
    i64::try_from(n).unwrap_or(i64::MAX)
}

/// `comparison` as the report records it (check.py's `_member_comparison`):
/// each side by its label, and both sides' members where either is an
/// element of several (`MemberComparison::devices`), so that a comparison of
/// two members is recorded as it was.
fn member(comparison: &MemberComparison) -> Member {
    let (member_devices, other_devices) = comparison.devices();
    Member {
        net: comparison.net.clone(),
        member: comparison.member.label(),
        value: comparison.value,
        other: comparison.other.label(),
        other_value: comparison.other_value,
        limit: comparison.limit,
        unit: comparison.unit.to_string(),
        member_devices,
        other_devices,
        ..Default::default()
    }
}

#[cfg(test)]
#[path = "report_tests.rs"]
mod tests;
