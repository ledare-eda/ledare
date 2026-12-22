// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Whether the gaps that a lowering derives could move a matched group's
//! centroids apart (decisions/routing.md, "A group in several rows across a
//! derived gap is declared symmetric top to bottom."): one implementation,
//! which Stick's expansion reads
//! of a diagram (expansion/symmetry/centroids.rs, `check_centroids`) and the
//! procedural layouts' host of a script, each wording what it finds in its
//! own words, as a diagram and a script say the remedy differently.
//!
//! A gap that widens moves the rows on one side of it against the others,
//! and the members' centroids by each one's share of its places there,
//! apart where the shares differ. Gaps that the layout holds equal, as each
//! other's images (`Alike`), widen together, by the shares summed, and a
//! pinned one holds its images. Where frames stand side by side, a gap
//! between a frame's rows moves its rows away from its aligned row against
//! every other frame's, and a gap between frames moves the frames right of
//! it, where the lowering may widen it or any gap that moves it, as a
//! pinned one is set again between the frames at their new heights.
//!
//! The guard holds the centroids, not the second moments: where widening a
//! gap by w moves the places on one side of it whole, every member of a
//! group having the same share f of its area among them, each member's
//! centroid and the group's move by fw, and each member's second moment
//! about the group's centroid along the motion changes by
//! f(1 - f)(w² + 2wd), d the signed distance along the motion from the
//! member's centroid among the places that stay to its centroid among those
//! that move, while its second moment across the motion stays; so the gap
//! changes the difference between members whose d differ, as the matching
//! test measures at each size that it draws.
//!
//! A group of two members of one size, each in a single row of its own, is
//! not judged: its centroids stand a row's or a frame's distance apart
//! whatever the gaps, which the matching test reports at every size, and a
//! gap moves each member, whole with its row or frame, as far from the
//! group's centroid as the other, so the difference of their second
//! moments about it stays as drawn (the matching test's figure divides
//! that difference by the group's mean squared distance from its centroid,
//! which the gaps change).

use std::collections::{BTreeMap, BTreeSet};

use crate::{Align, align_links};

/// The placed rows as the guard reads them.
pub struct Placement<'a> {
    /// The rows' names, top to bottom, frame by frame.
    pub names: &'a [&'a str],
    /// Each row's frame, "" where one frame is placed.
    pub row_frames: &'a [&'a str],
    /// Each row's places of each device: how many times its pattern holds
    /// it.
    pub places: &'a [BTreeMap<String, i64>],
    /// The gaps between neighbouring rows of one frame (`adjacent`), each
    /// its two rows, top first.
    pub adjacent: &'a [(usize, usize)],
    /// Whether each of `adjacent` is one that the lowering may widen, at
    /// least a length rather than pinned.
    pub free: &'a [bool],
    /// The frames, left to right, none where one frame is placed.
    pub frame_names: &'a [&'a str],
    /// Whether each gap between neighbouring frames may widen.
    pub frames_free: &'a [bool],
    /// Where frames side by side are aligned.
    pub align: Option<&'a Align>,
    /// The sets of `adjacent`'s gaps, by their places among them, that move
    /// together, each gap in one set.
    pub together: &'a [Vec<usize>],
    /// Each device's size, by its name, where its front end knows it.
    pub sizes: &'a BTreeMap<String, Size>,
}

/// A device's size, as the guard tells two members of one size: its cell,
/// one unit's width and length, nm (a MOSFET's finger's, a capacitor's
/// unit's), and its count of units, fingers times multiplier or a
/// capacitor's multiplier. Two of one size draw one area.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Size {
    /// Its cell.
    pub cell: String,
    /// One unit's width.
    pub width: i64,
    /// One unit's length.
    pub length: i64,
    /// Its units.
    pub units: i64,
}

/// What a lowering may move between rows or frames.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Mover {
    /// The gap between frames `k` and `k + 1`.
    Frames(usize),
    /// The gap `adjacent[k]` between two rows of a frame.
    Rows(usize),
}

/// A matched group whose centroids the derived gaps could move apart.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Uncentred {
    /// Gaps between rows that move its members in unequal shares: the
    /// members, joined by `+`; the first and the last row that holds one,
    /// by their places among the rows; and the gaps, by their places among
    /// `adjacent`, sorted.
    Rows {
        members: String,
        top: usize,
        bottom: usize,
        gaps: Vec<usize>,
    },
    /// The gap between frames `frame` and `frame + 1`, which its members
    /// stand on both sides of in unequal shares: the members, joined by
    /// `+`; the first row that holds one; the gaps that a lowering may
    /// widen that move it; and whether the lowering derives that gap
    /// itself, else the rules between the frames set that pinned gap
    /// again.
    Frames {
        members: String,
        first: usize,
        frame: usize,
        movers: Vec<Mover>,
        derived: bool,
    },
}

/// Each of `groups`, the members of matched groups that ask for a common
/// centroid or equal second moments, in their order, whose centroids the
/// gaps that the lowering derives on `placement` could move apart; a group
/// at most once, the gaps between its rows before those between frames.
/// A group of two members of one size, each in a single row of its own, is
/// none: no gap could bring their centroids together, and a gap changes
/// both members' second moments about the group's centroid alike, as it
/// moves each as far from it as the other.
pub fn uncentred(placement: &Placement, groups: &[&[String]]) -> Vec<Uncentred> {
    let Placement {
        names,
        row_frames,
        places,
        adjacent,
        free,
        frame_names,
        frames_free,
        align,
        together,
        sizes,
    } = *placement;
    let mut found = Vec::new();
    if !free.iter().chain(frames_free).any(|&f| f) {
        return found;
    }
    let rows = names.len();
    // `align_links` returns links in topological order (parent before child).
    let links: Vec<(usize, usize, usize, usize)> = match align {
        Some(align) if frame_names.len() > 1 => {
            align_links(frame_names, row_frames, names, Some(align)).unwrap_or_default()
        }
        _ => Vec::new(),
    };
    let frame_idx: BTreeMap<&str, usize> = frame_names
        .iter()
        .enumerate()
        .map(|(i, &f)| (f, i))
        .collect();
    for members in groups {
        let total =
            |m: &str| -> i64 { places.iter().map(|p| p.get(m).copied().unwrap_or(0)).sum() };
        let totals: Vec<i64> = members.iter().map(|m| total(m)).collect();
        let with: Vec<usize> = (0..rows)
            .filter(|&i| {
                members
                    .iter()
                    .any(|m| places[i].get(m).is_some_and(|&n| n > 0))
            })
            .collect();
        if with.len() < 2 || totals.contains(&0) {
            continue;
        }
        // Two members of one size, each in a single row, two rows as `with`
        // holds two: no gap brings their centroids together, and a gap
        // changes their second moments alike.
        let single = |m: &str| {
            (0..rows)
                .filter(|&r| places[r].get(m).is_some_and(|&n| n > 0))
                .count()
                == 1
        };
        if let [a, b] = &members[..]
            && single(a)
            && single(b)
            && sizes.get(a).is_some_and(|size| sizes.get(b) == Some(size))
        {
            continue;
        }
        // Each member's signed vertical displacement when gap `k` widens by 1:
        // rows above `k` in its frame move by +1 relative to rows below it, and
        // where frames stand side by side each linked frame shifts across the
        // alignment tree so its aligned row stays level with its reference row.
        let away = |k: usize, m: &str| -> i64 {
            let (upper, _) = adjacent[k];
            let frame = row_frames[upper];
            let local_dy = |r: usize| -> i64 {
                if row_frames[r] == frame && r <= upper {
                    1
                } else {
                    0
                }
            };
            if frame_names.len() <= 1 || links.is_empty() {
                return (0..=upper)
                    .filter(|&r| row_frames[r] == frame)
                    .map(|r| places[r].get(m).copied().unwrap_or(0))
                    .sum();
            }
            let mut shift = vec![0i64; frame_names.len()];
            for &(f, reference, own_row, ref_row) in &links {
                shift[f] = shift[reference] + local_dy(ref_row) - local_dy(own_row);
            }
            (0..rows)
                .map(|r| {
                    let dy = frame_idx.get(row_frames[r]).map_or(0, |&f| shift[f]) + local_dy(r);
                    dy * places[r].get(m).copied().unwrap_or(0)
                })
                .sum()
        };
        // Whether the members' shares, each `moved / total`, differ.
        let unequal = |moved: &dyn Fn(&str) -> i64| -> bool {
            let shares: Vec<(i64, i64)> = members
                .iter()
                .zip(&totals)
                .map(|(m, &t)| (moved(m), t))
                .collect();
            shares
                .windows(2)
                .any(|w| w[0].0 * w[1].1 != w[1].0 * w[0].1)
        };
        let mut moving: Vec<usize> = together
            .iter()
            .filter(|set| set.iter().all(|&k| free[k]))
            .filter(|set| unequal(&|m| set.iter().map(|&k| away(k, m)).sum()))
            .flatten()
            .copied()
            .collect();
        moving.sort();
        let joined = circuit_references::group(members.iter());
        if !moving.is_empty() {
            found.push(Uncentred::Rows {
                members: joined,
                top: with[0],
                bottom: with[with.len() - 1],
                gaps: moving,
            });
            continue;
        }
        // Across the frames: the members' shares right of each gap between
        // frames.
        for k in 0..frame_names.len().saturating_sub(1) {
            let after: BTreeSet<&str> = frame_names[k + 1..].iter().copied().collect();
            let right = |m: &str| -> i64 {
                (0..rows)
                    .filter(|&r| after.contains(row_frames[r]))
                    .map(|r| places[r].get(m).copied().unwrap_or(0))
                    .sum()
            };
            if !unequal(&right) {
                continue;
            }
            // The gaps that a lowering may widen which move this one.
            let mut movers: Vec<Mover> = (0..=k)
                .filter(|&j| frames_free.get(j).copied().unwrap_or(false))
                .map(Mover::Frames)
                .collect();
            let up_to: BTreeSet<&str> = frame_names[..(k + 2).min(frame_names.len())]
                .iter()
                .copied()
                .collect();
            movers.extend(
                adjacent
                    .iter()
                    .zip(free)
                    .enumerate()
                    .filter(|&(_, (&(u, _), &loose))| loose && up_to.contains(row_frames[u]))
                    .map(|(j, _)| Mover::Rows(j)),
            );
            if movers.is_empty() {
                continue;
            }
            found.push(Uncentred::Frames {
                members: joined,
                first: with[0],
                frame: k,
                movers,
                derived: frames_free.get(k).copied().unwrap_or(false),
            });
            break;
        }
    }
    found
}

/// A matched group that a subcell's subtree holds some units of and not all,
/// where a gap between its rows may widen or its frames stand side by side,
/// which it pins (decisions/routing.md, "A group in several rows across a
/// derived gap is declared symmetric top to bottom."): its own guard can't
/// judge a gap that moves its rows and every row beyond it in its placer,
/// which it doesn't see, and its placer sees it as one count. Each front end
/// words it at its own place: the procedural host at the subcell's
/// `place_rows`, Stick's expansion at its diagram's frame.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Partial {
    /// The group, by its place among those given.
    pub group: usize,
    /// The units of its members that the subtree holds.
    pub held: i64,
    /// Its members' units, every one.
    pub total: i64,
    /// The gaps between the subcell's rows that may widen, by their places
    /// among the rows' neighbouring pairs (`adjacent`).
    pub gaps: Vec<usize>,
    /// Whether its frames stand side by side.
    pub frames: bool,
}

/// Each of `groups`, each its members, that a subcell holds some of and not
/// all, where it must pin its gaps ([`Partial`]): a group whose members
/// `wholes` all count, each its whole count, a capacitor's units or a
/// MOSFET's fingers, of which `held` gives the subtree's share of each
/// member, some and not all of the group's, where `free`, each of the rows'
/// neighbouring pairs' gap, has one that may widen or `frames`, the
/// subcell's frames, are more than one. A group of a member that `wholes`
/// doesn't count, a resistor, is none's, as no row of resistors is counted.
pub fn partial(
    groups: &[&[String]],
    wholes: &BTreeMap<String, i64>,
    held: &dyn Fn(&str, i64) -> i64,
    free: &[bool],
    frames: usize,
) -> Vec<Partial> {
    let gaps: Vec<usize> = (free.iter().enumerate())
        .filter(|(_, f)| **f)
        .map(|(k, _)| k)
        .collect();
    let frames = frames > 1;
    if gaps.is_empty() && !frames {
        return Vec::new();
    }
    let mut found = Vec::new();
    for (group, members) in groups.iter().enumerate() {
        let Some(counts) = (members.iter())
            .map(|m| wholes.get(m).copied())
            .collect::<Option<Vec<i64>>>()
        else {
            continue;
        };
        let total: i64 = counts.iter().sum();
        let held: i64 = (members.iter().zip(&counts))
            .map(|(m, &whole)| held(m, whole))
            .sum();
        if held == 0 || held >= total {
            continue;
        }
        found.push(Partial {
            group,
            held,
            total,
            gaps: gaps.clone(),
            frames,
        });
    }
    found
}

#[cfg(test)]
#[path = "centroids_tests.rs"]
mod tests;
