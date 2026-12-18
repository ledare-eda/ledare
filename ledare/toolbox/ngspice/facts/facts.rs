// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! What Ledare's planning reads of the ngspice simulator, its
//! `ledare.SimulatorFacts` (ledare/pdk/simulator_facts.proto), of its
//! configuration, `ledare.Simulation` (ledare/pdk/simulation.proto), so that
//! each fact is stated once, in the configuration, and the framework reads
//! no setting of ngspice's (decisions/pdks_and_tools.md, "What Ledare's
//! planning reads of a simulator is `SimulatorFacts`, ...").

use std::collections::HashMap;

use buffa::EnumValue;
use simulation_rust_proto::ledare::toolbox::ngspice::mismatch_cell::Form;
use simulation_rust_proto::ledare::toolbox::ngspice::{
    Corner as SimCorner, LibSection, PassiveCorner, PassiveKind, Simulation,
};
use simulator_facts_rust_proto::ledare::SimulatorFacts;
use simulator_facts_rust_proto::ledare::simulator_facts::{Added, Corner, PassiveGroup};

/// The typical passive corner's name, whose sections replace absent passive
/// kinds (matching `deck::TYPICAL_PASSIVE_CORNER`).
pub const TYPICAL_PASSIVE_CORNER: &str = "tt";

#[cfg(test)]
#[path = "facts_tests.rs"]
mod tests;

/// Resolves `section.only_for`, rejecting unknown enum values.
fn passive_kind(section: &LibSection) -> Result<PassiveKind, String> {
    match section.only_for {
        EnumValue::Known(kind) => Ok(kind),
        EnumValue::Unknown(value) => Err(format!(
            "section '{}' of '{}' has unknown PassiveKind value {value}",
            section.section, section.file
        )),
    }
}

/// Ensures `section` does not set `only_for`, which is valid only on
/// `PassiveCorner.libs`.
pub fn check_untagged_section(section: &LibSection, where_: &str) -> Result<(), String> {
    let kind = passive_kind(section)?;
    if kind != PassiveKind::PASSIVE_KIND_UNSPECIFIED {
        return Err(format!(
            "{where_} section '{}' of '{}' sets only_for, which is only valid on passive_corners",
            section.section, section.file
        ));
    }
    Ok(())
}

/// Whether `passives` has at least one section tagged for the absent passive
/// kind when exactly one of `resistors`/`capacitors` is present, or when
/// neither is present (meaning `typical` is needed).
pub fn needs_typical_passive_corner(
    passives: &PassiveCorner,
    resistors: bool,
    capacitors: bool,
) -> Result<bool, String> {
    if !resistors && !capacitors {
        return Ok(true);
    }
    if resistors && capacitors {
        for section in &passives.libs {
            let _ = passive_kind(section)?;
        }
        return Ok(false);
    }
    let absent = if !capacitors {
        PassiveKind::PASSIVE_KIND_CAPACITOR
    } else {
        PassiveKind::PASSIVE_KIND_RESISTOR
    };
    let mut any_absent = false;
    for section in &passives.libs {
        if passive_kind(section)? == absent {
            any_absent = true;
        }
    }
    Ok(any_absent)
}

/// The library sections of `passives` that a deck includes for a circuit with
/// PDK `resistors` and/or PDK `capacitors`, substituting `typical`'s sections
/// for any passive kind absent from the circuit:
/// - `!resistors && !capacitors`: all of `typical.libs` (the existing
///   `!pdk_passives` rule, including combined untagged sections).
/// - `resistors && capacitors`: all of `passives.libs` verbatim.
/// - Exactly one of `resistors`/`capacitors`: any section in `passives.libs`
///   with `only_for` equal to the absent kind is replaced in place (at the
///   first such section's position) by `typical`'s sections with that same
///   `only_for`. Untagged sections (`PASSIVE_KIND_UNSPECIFIED`) stay from
///   `passives.libs`.
pub fn effective_passive_libs<'a>(
    passives: &'a PassiveCorner,
    typical: Option<&'a PassiveCorner>,
    resistors: bool,
    capacitors: bool,
) -> Result<Vec<&'a LibSection>, String> {
    if !resistors && !capacitors {
        for section in &passives.libs {
            let _ = passive_kind(section)?;
        }
        let typical = typical.ok_or_else(|| {
            format!(
                "typical passive corner '{TYPICAL_PASSIVE_CORNER}' is required for circuits without PDK passives"
            )
        })?;
        for section in &typical.libs {
            let _ = passive_kind(section)?;
        }
        return Ok(typical.libs.iter().collect());
    }
    if resistors && capacitors {
        for section in &passives.libs {
            let _ = passive_kind(section)?;
        }
        return Ok(passives.libs.iter().collect());
    }

    let absent = if !capacitors {
        PassiveKind::PASSIVE_KIND_CAPACITOR
    } else {
        PassiveKind::PASSIVE_KIND_RESISTOR
    };
    let mut has_absent = false;
    for section in &passives.libs {
        if passive_kind(section)? == absent {
            has_absent = true;
        }
    }
    if !has_absent {
        return Ok(passives.libs.iter().collect());
    }

    let typical = typical.ok_or_else(|| {
        format!(
            "passive corner '{}' sets only_for, which requires typical passive corner '{TYPICAL_PASSIVE_CORNER}'",
            passives.name
        )
    })?;
    let mut replacement: Vec<&'a LibSection> = Vec::new();
    for section in &typical.libs {
        if passive_kind(section)? == absent {
            replacement.push(section);
        }
    }
    if replacement.is_empty() {
        let kind_name = if absent == PassiveKind::PASSIVE_KIND_CAPACITOR {
            "PASSIVE_KIND_CAPACITOR"
        } else {
            "PASSIVE_KIND_RESISTOR"
        };
        return Err(format!(
            "passive corner '{}' tags a {kind_name} section, so typical passive corner '{TYPICAL_PASSIVE_CORNER}' must also tag its {kind_name} section(s)",
            passives.name
        ));
    }

    let mut out = Vec::with_capacity(passives.libs.len());
    let mut inserted = false;
    for section in &passives.libs {
        if passive_kind(section)? == absent {
            if !inserted {
                out.extend(replacement.iter().copied());
                inserted = true;
            }
        } else {
            out.push(section);
        }
    }
    Ok(out)
}

/// Equivalence groups of `corner.passive_corners` (each of >= 2 corners, in
/// `corner.passive_corners` order) whose effective library sections match for
/// `(resistors, capacitors)`. Returns empty when no section in
/// `corner.passive_corners` tags the absent passive kind (so combined or
/// untagged configs like SKY130 or stub test fixtures emit no groups).
fn passive_groups(
    corner: &SimCorner,
    typical: Option<&PassiveCorner>,
    resistors: bool,
    capacitors: bool,
) -> Result<Vec<PassiveGroup>, String> {
    let mut any_substitutable = false;
    for passive in &corner.passive_corners {
        if needs_typical_passive_corner(passive, resistors, capacitors)? {
            any_substitutable = true;
        }
    }
    if !any_substitutable {
        return Ok(Vec::new());
    }
    let mut by_libs: HashMap<Vec<(&str, &str)>, usize> = HashMap::new();
    let mut groups: Vec<Vec<String>> = Vec::new();
    for passive in &corner.passive_corners {
        let libs = effective_passive_libs(passive, typical, resistors, capacitors)?;
        let key: Vec<(&str, &str)> = libs
            .into_iter()
            .map(|s| (s.file.as_str(), s.section.as_str()))
            .collect();
        if let Some(&idx) = by_libs.get(&key) {
            groups[idx].push(passive.name.clone());
        } else {
            let idx = groups.len();
            by_libs.insert(key, idx);
            groups.push(vec![passive.name.clone()]);
        }
    }
    Ok(groups
        .into_iter()
        .filter(|g| g.len() >= 2)
        .map(|passive_corners| PassiveGroup {
            passive_corners,
            ..Default::default()
        })
        .collect())
}

/// The facts of `simulation`, the ngspice simulator's configuration: its
/// samples a session, `monte_carlo_session`, or 1 where it is unset; its
/// corners' and their passive corners' names, plus per-kind passive-corner
/// equivalence groups where `LibSection.only_for` collapses them; each cell
/// whose mismatch the copy of its models adds, with its coefficient; and
/// every cell whose mismatch its models draw, add or restore; each in the
/// configuration's order.
///
/// # Errors
///
/// The words of a configuration that states a negative number of samples
/// a session or misuses `LibSection.only_for`.
pub fn facts(simulation: &Simulation) -> Result<SimulatorFacts, String> {
    let samples = match simulation.monte_carlo_session {
        0 => 1,
        given => u32::try_from(given).map_err(|_| {
            format!("monte_carlo_session is {given}, where it is a number of samples a session")
        })?,
    };
    for section in &simulation.always {
        check_untagged_section(section, "always")?;
    }
    for section in &simulation.diodes {
        check_untagged_section(section, "diodes")?;
    }
    if let Some(stress) = simulation.stress_subcircuits.as_option()
        && let Some(section) = stress.section.as_option()
    {
        check_untagged_section(section, "stress_subcircuits")?;
    }
    let mut corners = Vec::with_capacity(simulation.corners.len());
    for corner in &simulation.corners {
        for section in &corner.libs {
            check_untagged_section(section, &format!("corner '{}'", corner.name))?;
        }
        let typical = corner
            .passive_corners
            .iter()
            .find(|p| p.name == TYPICAL_PASSIVE_CORNER);
        let resistor_only_groups = passive_groups(corner, typical, true, false)?;
        let capacitor_only_groups = passive_groups(corner, typical, false, true)?;
        corners.push(Corner {
            name: corner.name.clone(),
            passive_corners: (corner.passive_corners.iter())
                .map(|passive| passive.name.clone())
                .collect(),
            resistor_only_groups,
            capacitor_only_groups,
            ..Default::default()
        });
    }
    Ok(SimulatorFacts {
        samples,
        corners,
        added: (simulation.mismatch_cells.iter())
            .filter_map(|cell| match &cell.form {
                Some(Form::Added(added)) => Some(Added {
                    cell: cell.cell.clone(),
                    coefficient: added.coefficient.clone(),
                    ..Default::default()
                }),
                Some(Form::Restored(_)) | None => None,
            })
            .collect(),
        mismatch_cells: (simulation.mismatch_cells.iter())
            .map(|cell| cell.cell.clone())
            .collect(),
        ..Default::default()
    })
}
