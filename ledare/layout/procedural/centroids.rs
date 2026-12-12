// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The check after the run of the matched groups' centroids, as Stick's
//! expansion checks a diagram's, by the one guard that both read
//! (placed::centroids, decisions/routing.md, "A group in several rows
//! across a derived gap is declared symmetric top to bottom."): each group
//! of the block's that asks for a common centroid or equal second moments
//! whose members the gaps that the lowering derives could move apart, the
//! gaps between rows or between frames, the gaps that `alike` holds equal
//! moving together, as a diagram's symmetry statements hold their images.
//! Each refusal stands at the word of the first row that holds a member, as
//! Stick's stands at its band.
//!
//! A row counts what stands in it (parallel passives, step 3a): a row of
//! transistors its pattern's places, a row of capacitor units its units, a
//! row of a capacitor its units, and a row of cells each subcell's
//! subtree's units of a capacitor, its part's count or every unit of one
//! that it draws whole, and fingers of a MOSFET that it draws, fingers times
//! multiplier, as a member stands whole in one drawing and the guard reads
//! each member's share of its own count. A subcell whose subtree holds some
//! of a group's units and not all, of a group of capacitors or of MOSFETs,
//! pins every gap between its rows and is of one frame, refused at its
//! `place_rows`: its own guard can't judge a gap that moves its rows and
//! every row beyond it in its placer, which it doesn't see, and its placer
//! sees it as one count. A group of resistors is left as the guard leaves it
//! in one drawing, unguarded: no row of resistors is counted.

use std::collections::BTreeMap;

use circuit_rust_proto::ledare::{device, intent, match_group, module};
use part_rust_proto::ledare::stick::Part;
use placed::Align;
use placed::centroids::{self, Mover, Placement, Size, Uncentred};
use placed_rust_proto::ledare::rows::{align, gap};
use procedural_host::Diagnostic;
use rows::declarations::{CellRow, EMPTY_PLACE};
use rows::native::Native;
use statements::Stated;

use crate::host::Inputs;
use crate::recorder::{Goes, Recorder};

/// The members of each of the block's matched groups that ask for a
/// common centroid or equal second moments, each group once, in the order
/// of the schematic's intents.
fn groups(inputs: &Inputs) -> Vec<Vec<String>> {
    let Some(module::Body::Netlist(netlist)) = &inputs.module().body else {
        return Vec::new();
    };
    let mut found: Vec<Vec<String>> = Vec::new();
    for intent in &netlist.intents {
        let Some(intent::Kind::Match(group)) = &intent.kind else {
            continue;
        };
        let centred = group.geometry.iter().any(|g| {
            matches!(
                g.as_known(),
                Some(
                    match_group::Geometry::COMMON_CENTROID
                        | match_group::Geometry::EQUAL_SECOND_MOMENTS
                )
            )
        });
        if centred && !found.contains(&group.members) {
            found.push(group.members.clone());
        }
    }
    found
}

/// What the guard counts of a device whole, and the word for its units.
#[derive(Clone, Copy)]
struct Whole {
    count: i64,
    word: &'static str,
}

/// The block's capacitors and MOSFETs by name, each with what the guard
/// counts of it whole: a capacitor's units, its multiplier, and a MOSFET's
/// fingers, fingers times multiplier. A resistor is none's, as no row of
/// resistors is counted.
fn units(inputs: &Inputs) -> BTreeMap<String, Whole> {
    let Some(module::Body::Netlist(netlist)) = &inputs.module().body else {
        return BTreeMap::new();
    };
    (netlist.devices.iter())
        .filter_map(|d| {
            let whole = match &d.kind {
                Some(device::Kind::PdkCapacitor(c)) => Whole {
                    count: i64::from(c.multiplier),
                    word: "units",
                },
                Some(device::Kind::Mosfet(m)) => Whole {
                    count: i64::from(m.fingers) * i64::from(m.multiplier),
                    word: "fingers",
                },
                Some(
                    device::Kind::PdkResistor(_)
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
                | None => return None,
            };
            Some((d.name.clone(), whole))
        })
        .collect()
}

/// The block's capacitors and MOSFETs by name, each with its size, by which
/// the guard tells two members of one size (`placed::centroids::Size`): its
/// cell, a finger's width and its length, or a capacitor's width and
/// length, and what [`units`] counts of it.
fn sizes(inputs: &Inputs) -> BTreeMap<String, Size> {
    let Some(module::Body::Netlist(netlist)) = &inputs.module().body else {
        return BTreeMap::new();
    };
    (netlist.devices.iter())
        .filter_map(|d| {
            let size = match &d.kind {
                Some(device::Kind::PdkCapacitor(c)) => Size {
                    cell: c.cell.clone(),
                    width: c.width_nm,
                    length: c.length_nm,
                    units: i64::from(c.multiplier),
                },
                Some(device::Kind::Mosfet(m)) => Size {
                    cell: m.cell.clone(),
                    width: m.finger_width_nm,
                    length: m.length_nm,
                    units: i64::from(m.fingers) * i64::from(m.multiplier),
                },
                Some(
                    device::Kind::PdkResistor(_)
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
                | None => return None,
            };
            Some((d.name.clone(), size))
        })
        .collect()
}

/// What `part`'s subtree draws of `device`, of `whole` units: its count
/// where it draws a capacitor in part (`Part.units`), every unit where it
/// names it whole, or none.
fn subtree(part: &Part, device: &str, whole: i64) -> i64 {
    match part.units.iter().find(|u| u.device == device) {
        Some(units) => units.count,
        None if part.devices.iter().any(|d| d == device) => whole,
        None => 0,
    }
}

/// Of each of `groups` that the subtree of `part`, a subcell's, holds some
/// units of and not all, a group of capacitors or of MOSFETs, of `units`, a
/// refusal at `recorder`'s `place_rows` where a gap between its rows is free,
/// or its frames stand side by side, as the shared guard finds them
/// (`placed::centroids::partial`); and the groups that it refused, which
/// the guard leaves to it.
fn partial(
    part: &Part,
    groups: &[Vec<String>],
    units: &BTreeMap<String, Whole>,
    recorder: &Recorder,
) -> (Vec<Diagnostic>, Vec<usize>) {
    let mut failures = Vec::new();
    let mut refused = Vec::new();
    let Some(placed) = &recorder.placed else {
        return (failures, refused);
    };
    let rows = &placed.rows;
    let names: Vec<&str> = rows.rows.iter().map(|r| r.name.as_str()).collect();
    let row_frames: Vec<&str> = rows.rows.iter().map(|r| r.frame.as_str()).collect();
    let adjacent = row_gaps::adjacent(&row_frames);
    let free: Vec<bool> = (adjacent.iter().zip(&rows.stated))
        .map(|(_, g)| matches!(g.gap, Some(gap::Gap::AtLeast(_))))
        .collect();
    let wholes: BTreeMap<String, i64> = (units.iter())
        .map(|(device, whole)| (device.clone(), whole.count))
        .collect();
    let members: Vec<&[String]> = groups.iter().map(Vec::as_slice).collect();
    let held = |device: &str, whole: i64| subtree(part, device, whole);
    for found in centroids::partial(&members, &wholes, &held, &free, rows.frames.len()) {
        let members = &groups[found.group];
        // A group is of one kind, as the intents' validation holds it.
        let what = units[&members[0]].word;
        let free: Vec<String> = (found.gaps.iter())
            .map(|&k| format!("{} to {}", names[adjacent[k].0], names[adjacent[k].1]))
            .collect();
        let mut moves = Vec::new();
        if !free.is_empty() {
            moves.push(format!(
                "the lowering derives the {} {}",
                if free.len() == 1 { "gap" } else { "gaps" },
                free.join(", ")
            ));
        }
        if found.frames {
            moves.push("it places frames side by side".to_string());
        }
        failures.push(Diagnostic::at(
            &placed.place,
            format!(
                "the subcell `{}` draws {} of the {} {what} of the group {}, some and not all, \
                 and {}, which would move its {what} against the group's others outside it, \
                 where its placer's guard sees it as one count: a subcell that holds some of a \
                 group's units and not all states every gap between its rows (`exact_gap`) and \
                 places one frame",
                part.name,
                found.held,
                found.total,
                circuit_references::group(members),
                moves.join(", and ")
            ),
        ));
        refused.push(found.group);
    }
    (failures, refused)
}

/// The sets of `adjacent`'s gaps, each by its two rows of `names`, that the
/// `alike` statements of `recorder` hold equal, through each other too,
/// each gap in one set, one that none holds alone.
fn together(recorder: &Recorder, names: &[&str], adjacent: &[(usize, usize)]) -> Vec<Vec<usize>> {
    let mut parent: Vec<usize> = (0..adjacent.len()).collect();
    fn find(parent: &[usize], mut gap: usize) -> usize {
        while parent[gap] != gap {
            gap = parent[gap];
        }
        gap
    }
    let index = |(upper, lower): &(String, String)| {
        adjacent
            .iter()
            .position(|&(u, v)| names[u] == upper && names[v] == lower)
    };
    for (statement, stating) in recorder.statements.iter().zip(&recorder.origins) {
        let Stated::Alike(alike) = statement else {
            continue;
        };
        if stating.goes != Goes::Alike {
            continue;
        }
        let held: Vec<usize> = alike.gaps.iter().filter_map(index).collect();
        for pair in held.windows(2) {
            let (x, y) = (find(&parent, pair[0]), find(&parent, pair[1]));
            parent[x.max(y)] = x.min(y);
        }
    }
    let mut sets: BTreeMap<usize, Vec<usize>> = BTreeMap::new();
    for gap in 0..adjacent.len() {
        sets.entry(find(&parent, gap)).or_default().push(gap);
    }
    sets.into_values().collect()
}

/// Every failure of the matched groups' centroids on the rows that
/// `recorder` placed, at the word of the first row that holds a member.
pub(crate) fn check(inputs: &Inputs, recorder: &Recorder) -> Vec<Diagnostic> {
    let Some(placed) = &recorder.placed else {
        return Vec::new();
    };
    let rows = &placed.rows;
    let mut groups = groups(inputs);
    if groups.is_empty() {
        return Vec::new();
    }
    let units = units(inputs);
    // A subcell that holds some of a group's units and not all: refused
    // where a gap between its rows is free, which the guard then leaves.
    let mut failures = Vec::new();
    if let Some(part) = inputs.part() {
        let (found, refused) = partial(part, &groups, &units, recorder);
        failures.extend(found);
        groups = (groups.into_iter().enumerate())
            .filter(|(k, _)| !refused.contains(k))
            .map(|(_, members)| members)
            .collect();
    }
    let at_least =
        |g: &placed_rust_proto::ledare::rows::Gap| matches!(g.gap, Some(gap::Gap::AtLeast(_)));
    let free: Vec<bool> = rows.stated.iter().map(at_least).collect();
    let frames_free: Vec<bool> = rows.frame_gaps.iter().map(at_least).collect();
    let names: Vec<&str> = rows.rows.iter().map(|r| r.name.as_str()).collect();
    let row_frames: Vec<&str> = rows.rows.iter().map(|r| r.frame.as_str()).collect();
    let adjacent = row_gaps::adjacent(&row_frames);
    // As Stick's expansion reads the gaps where the placement states them
    // as its rows' neighbours.
    if adjacent.len() != rows.stated.len() {
        return failures;
    }
    // Each placed row's places of each device: a row of transistors', as
    // its pattern holds them; a row of capacitor units', a capacitor's
    // units, whatever their turn; a row of a capacitor's, its units; and a
    // row of cells', each subcell's subtree's units of each capacitor and
    // fingers of each MOSFET.
    let places: Vec<BTreeMap<String, i64>> = names
        .iter()
        .map(|name| {
            let mut counts = BTreeMap::new();
            match recorder.row(name).map(|d| &d.row) {
                Some(Native::Cell(CellRow::Transistors(row))) => {
                    for device in row.names() {
                        *counts.entry(device.clone()).or_insert(0) += 1;
                    }
                }
                Some(Native::CapacitorUnits(row)) => {
                    for place in row
                        .places
                        .iter()
                        .chain(row.right.iter().flatten())
                        .filter(|p| *p != EMPTY_PLACE)
                    {
                        *counts.entry(place.clone()).or_insert(0) += 1;
                    }
                }
                Some(Native::Capacitors(row)) => {
                    for name in &row.names {
                        let whole = units.get(name).map_or(0, |w| w.count);
                        *counts.entry(name.clone()).or_insert(0) += whole;
                    }
                }
                Some(Native::Instances(_)) => {
                    let parts = (recorder.row(name).into_iter())
                        .flat_map(|d| &d.subcells)
                        .filter_map(|called| inputs.subcell(&called.name))
                        .filter_map(|s| s.part.as_option());
                    for part in parts {
                        for device in &part.devices {
                            let Some(whole) = units.get(device) else {
                                continue;
                            };
                            let held = subtree(part, device, whole.count);
                            if held > 0 {
                                *counts.entry(device.clone()).or_insert(0) += held;
                            }
                        }
                    }
                }
                _ => {}
            }
            counts
        })
        .collect();
    let frame_names: Vec<&str> = rows.frames.iter().map(|f| f.name.as_str()).collect();
    let align = rows.align.as_option().map(|a| match &a.align {
        Some(align::Align::Side(side)) if side.as_known() == Some(align::Side::BOTTOM) => {
            Align::Bottom
        }
        Some(align::Align::Rows(named)) => Align::Named(named.rows.clone()),
        Some(align::Align::Links(links)) => Align::Links(
            links
                .links
                .iter()
                .filter_map(|link| {
                    Some(placed::AlignLink {
                        frame: usize::try_from(link.frame).ok()?,
                        reference: usize::try_from(link.reference).ok()?,
                        row: link.row.clone(),
                        ref_row: link.ref_row.clone(),
                    })
                })
                .collect(),
        ),
        _ => Align::Top,
    });
    let together = together(recorder, &names, &adjacent);
    let sizes = sizes(inputs);
    let placement = Placement {
        names: &names,
        row_frames: &row_frames,
        places: &places,
        adjacent: &adjacent,
        free: &free,
        frame_names: &frame_names,
        frames_free: &frames_free,
        align: align.as_ref(),
        together: &together,
        sizes: &sizes,
    };
    let members: Vec<&[String]> = groups.iter().map(Vec::as_slice).collect();
    let gap_words = |k: usize| format!("{} to {}", names[adjacent[k].0], names[adjacent[k].1]);
    for found in centroids::uncentred(&placement, &members) {
        let (row, words) = match found {
            Uncentred::Rows {
                members,
                top,
                bottom,
                gaps,
            } => {
                let listed: Vec<String> = gaps.iter().map(|&k| gap_words(k)).collect();
                let (which, those) = if gaps.len() == 1 {
                    (format!("gap {}", listed[0]), "that gap")
                } else {
                    (format!("gaps {}", listed.join(", ")), "those gaps")
                };
                (
                    top,
                    format!(
                        "{members} stand in rows `{}` to `{}` in unequal shares, and the lowering \
                         derives the {which}, which could move the members' centroids apart, as no \
                         `alike` holds each with an image that moves them back: state {those} \
                         (`exact_gap`), or place each member alike in each row and its image and \
                         hold each gap that the lowering derives alike with its image (`alike`)",
                        names[top], names[bottom]
                    ),
                )
            }
            Uncentred::Frames {
                members,
                first,
                frame: k,
                movers,
                derived,
            } => {
                let movers: Vec<String> = movers
                    .iter()
                    .map(|m| match *m {
                        Mover::Frames(j) => {
                            format!("frames {} to {}", frame_names[j], frame_names[j + 1])
                        }
                        Mover::Rows(j) => gap_words(j),
                    })
                    .collect();
                let how = if derived {
                    "the lowering derives that gap"
                } else {
                    "the rules between the frames set that pinned gap again at the heights where \
                     the lowering places them"
                };
                (
                    first,
                    format!(
                        "{members} stand on both sides of the gap between frames {} and {} in \
                         unequal shares, and {how}, which could move the members' centroids \
                         apart: state as numbers the gaps that move it ({}), or place each \
                         member's share of its places on each side of it alike",
                        frame_names[k],
                        frame_names[k + 1],
                        movers.join(", ")
                    ),
                )
            }
        };
        match recorder.row(names[row]) {
            Some(declared) => failures.push(Diagnostic::at(&declared.place, words)),
            None => failures.push(Diagnostic::nowhere(words)),
        }
    }
    failures
}

#[cfg(test)]
#[path = "centroids_tests.rs"]
mod tests;
