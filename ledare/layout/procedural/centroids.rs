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

use std::collections::BTreeMap;

use circuit_rust_proto::ledare::{intent, match_group, module};
use placed::Align;
use placed::centroids::{self, Mover, Placement, Uncentred};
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
    let groups = groups(inputs);
    if groups.is_empty() {
        return Vec::new();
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
        return Vec::new();
    }
    // Each placed row's places of each device: a row of transistors', as
    // its pattern holds them, and a row of capacitor units', a capacitor's
    // units, whatever their turn.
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
        _ => Align::Top,
    });
    let together = together(recorder, &names, &adjacent);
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
    };
    let members: Vec<&[String]> = groups.iter().map(Vec::as_slice).collect();
    let gap_words = |k: usize| format!("{} to {}", names[adjacent[k].0], names[adjacent[k].1]);
    let mut failures = Vec::new();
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
