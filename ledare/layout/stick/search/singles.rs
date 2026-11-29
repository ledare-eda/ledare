// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Single edits from a strict draw's geometry: the search's second
//! proposer, beside the freed solves, and what pruning reads its proposals
//! by (proposals/done/stick_blocks.md, step 6b).
//!
//! Of each list of the diagram, its neighbours alone, so that their number
//! grows with the tracks, not with their pairs:
//!
//! - **a swap** of each two neighbours that stand, the lower moved above
//!   the upper;
//! - **a merge** of each two neighbours whose wires don't pass each other
//!   on a layer, their x-extents overlapping, at whatever heights they
//!   stand, their wires ordered by their left ends;
//! - **a split** of each track whose wires stand at two heights or more,
//!   those below its highest to a new track below it.
//!
//! Each with its image under the symmetry statements that turn the frame
//! top to bottom (`mirror_y`, `half_turn`), which a track that has another
//! as its image is edited with in one sequence (stick_format.md, "Editing
//! tracks"): the image of a move above a track is the image track's move
//! below that track's image; of a merge, the merge of the two images, the
//! lower's image above; of a split below, the image's split above. A
//! single edit of a track without an image, of tracks that are each other's
//! images, or of one that is its own, needs none. What the freed solves
//! proposed already, in a write-back that `stick_frontend::edit` accepts,
//! is left out by the caller.

use std::collections::{BTreeMap, BTreeSet};

use stick_frontend::variant::{Def, SymmetryKind};
use stick_frontend::{Document, Edit, Place, Variant, Which};

use crate::report::DrawReport;
use crate::writeback::{Placed, fresh_labels, merge_order, placed_lists};

/// The single edits of `document`'s lists, by where `report`, a strict
/// draw of it, stood their tracks (the module's rules), each a sequence
/// with its image's edit where `images`, each track's image track by its
/// label, gives it another; lists in the order of the text, and each
/// list's swaps, merges and splits in its order.
pub fn singles(
    document: &Document,
    report: &DrawReport,
    images: &BTreeMap<String, String>,
) -> Vec<Vec<Edit>> {
    let mut fresh = fresh_labels(document);
    let lists = placed_lists(document, report);
    let placed: BTreeMap<&str, &Placed> = lists
        .iter()
        .flatten()
        .flat_map(|list| &list.tracks)
        .map(|track| (track.label.as_str(), track))
        .collect();
    let image = |label: &str| -> String { images.get(label).cloned().unwrap_or(label.to_string()) };
    let mut found = Vec::new();
    for list in lists.iter().flatten() {
        let standing: Vec<&Placed> = list
            .tracks
            .iter()
            .filter(|t| t.heights().is_some())
            .collect();
        for pair in standing.windows(2) {
            let (upper, lower) = (pair[0], pair[1]);
            let (iu, il) = (image(&upper.label), image(&lower.label));
            // An edit has an image where both its tracks have images, other
            // than the pair itself; a track without one stands where no
            // statement turns it.
            let imaged = images.contains_key(&upper.label) && images.contains_key(&lower.label);
            let own = !imaged || (iu == lower.label && il == upper.label);
            let mut swap = vec![Edit::Move {
                track: lower.label.clone(),
                to: Place::Above(upper.label.clone()),
            }];
            if !own {
                swap.push(Edit::Move {
                    track: il.clone(),
                    to: Place::Below(iu.clone()),
                });
            }
            found.push(swap);
            if let Some(order) = merge_order(upper, lower, false) {
                let mut merge = vec![Edit::Merge {
                    upper: upper.label.clone(),
                    lower: lower.label.clone(),
                    order,
                }];
                let imaged = match (placed.get(il.as_str()), placed.get(iu.as_str())) {
                    (Some(a), Some(b)) => merge_order(a, b, false),
                    _ => None,
                };
                match (own, imaged) {
                    (true, _) => found.push(merge),
                    (false, Some(order)) => {
                        merge.push(Edit::Merge {
                            upper: il.clone(),
                            lower: iu.clone(),
                            order,
                        });
                        found.push(merge);
                    }
                    // Its image can't merge: a merge alone, which `edit`
                    // refuses, is no candidate.
                    (false, None) => {}
                }
            }
        }
        for track in &standing {
            let Some((low, high)) = track.heights() else {
                continue;
            };
            if low == high {
                continue;
            }
            let wires: Vec<usize> = track
                .wires
                .iter()
                .enumerate()
                .filter(|(_, at)| at.as_ref().is_some_and(|at| at.y < high))
                .map(|(i, _)| i)
                .collect();
            let mut split = vec![Edit::Split {
                track: track.label.clone(),
                wires,
                new: Which::Lower,
                label: fresh(&track.label),
            }];
            let it = image(&track.label);
            if it != track.label {
                // The image's split above: its wires above its lowest.
                let Some(other) = placed.get(it.as_str()) else {
                    continue;
                };
                let Some((low, _)) = other.heights() else {
                    continue;
                };
                let wires: Vec<usize> = other
                    .wires
                    .iter()
                    .enumerate()
                    .filter(|(_, at)| at.as_ref().is_some_and(|at| at.y > low))
                    .map(|(i, _)| i)
                    .collect();
                if wires.is_empty() {
                    continue;
                }
                split.push(Edit::Split {
                    track: it.clone(),
                    wires,
                    new: Which::Upper,
                    label: fresh(&it),
                });
            }
            found.push(split);
        }
    }
    found
}

/// Each track's image track, by their labels, under the symmetry statements
/// of `variants` that turn a frame top to bottom (`mirror_y`, `half_turn`),
/// as `resolve` judges their lines (`Judged::lines`); a track that is its own
/// image, or that the variants give two images, has none here.
pub fn images(variants: &[Variant]) -> BTreeMap<String, String> {
    let mut found: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
    for variant in variants {
        let track = |id| match (&variant.thing(id).def, &variant.thing(id).label) {
            (Def::Track(_), Some(label)) => Some(label.clone()),
            _ => None,
        };
        for &frame in &variant.frames {
            for symmetry in &variant.frame(frame).symmetry {
                if !matches!(
                    symmetry.kind,
                    SymmetryKind::MirrorY | SymmetryKind::HalfTurn
                ) {
                    continue;
                }
                for &(a, b) in &symmetry.judged.lines {
                    if let (Some(a), Some(b)) = (track(a), track(b))
                        && a != b
                    {
                        found.entry(a.clone()).or_default().insert(b.clone());
                        found.entry(b).or_default().insert(a);
                    }
                }
            }
        }
    }
    found
        .into_iter()
        .filter(|(_, images)| images.len() == 1)
        .map(|(track, images)| (track, images.into_iter().next().expect("one")))
        .collect()
}
