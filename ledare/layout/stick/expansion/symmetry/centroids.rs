// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The refusal of a matched group whose centroids the gaps that the lowering
//! derives could move apart, and of a subcell that holds a part of one.

use std::collections::{BTreeMap, BTreeSet};

use placed::centroids;
use placed_rust_proto::ledare::rows::{Rows, gap};
use stick_frontend::variant::{Def, Id};
use stick_frontend::{DeviceKind, Facts, Span};

use super::Expander;
use crate::gaps;

impl Expander<'_> {
    /// Refuses each matched group that asks for a common centroid or equal
    /// second moments whose centroids the gaps that the lowering derives on
    /// `rows` could move apart: a gap that widens moves the rows on one
    /// side of it against the others, and the members' centroids by each
    /// one's share of its places there, apart where the shares differ. Gaps
    /// that the statements keep each other's images ([`gaps::together`])
    /// widen together, as the lowering holds them equal, by the shares
    /// summed, and a pinned one holds its images. Where frames stand side by
    /// side, a gap between a frame's rows moves its rows away from its
    /// aligned row against every other frame's, and a gap between frames
    /// moves the frames right of it, where the lowering may widen it or any
    /// gap that moves it, as a pinned one is set again between the frames
    /// at their new heights. A group of two members of one size, each in a
    /// single row of its own, is not judged (`centroids::uncentred`).
    pub(in crate::expand) fn check_centroids(&mut self, rows: &Rows, facts: &Facts) {
        let variant = self.variant;
        let placed = &rows.rows;
        let free: Vec<bool> = rows
            .stated
            .iter()
            .map(|g| matches!(g.gap, Some(gap::Gap::AtLeast(_))))
            .collect();
        let frames_free: Vec<bool> = rows
            .frame_gaps
            .iter()
            .map(|g| matches!(g.gap, Some(gap::Gap::AtLeast(_))))
            .collect();
        // A subcell that holds some of a group's units and not all is
        // refused apart from the shares across its gaps, which its own
        // guard can't judge, even where its rows hold the group in one row.
        self.check_partial(rows, facts, &free);
        if !free.iter().chain(&frames_free).any(|&f| f) {
            return;
        }
        // Each placed row's band, and the places of each device in it.
        let bands: BTreeMap<String, Id> = variant
            .frames
            .iter()
            .flat_map(|&frame| gaps::bands(variant, frame))
            .filter_map(|band| variant.thing(band).label.clone().map(|l| (l, band)))
            .collect();
        // Each row's count of each device, as the procedural host's guard
        // counts it (layout/procedural/centroids.rs): a row of transistors'
        // places; a row of capacitor units' its occupied places; a row of a
        // capacitor its units; and a row of cells that places a subcell,
        // its part's subtree's, a MOSFET's fingers and a capacitor's units,
        // its part's count of one that it draws in part, some units and not
        // all, and every unit of one that it draws whole, as the guard reads
        // each member's share of its own count.
        let places: Vec<BTreeMap<String, i64>> = placed
            .iter()
            .map(|row| {
                let mut counts = BTreeMap::new();
                match bands.get(&row.name).map(|&b| &variant.thing(b).def) {
                    Some(Def::Row(r)) => {
                        for device in r.pattern.devices() {
                            *counts.entry(device.clone()).or_insert(0) += 1;
                        }
                    }
                    // A row of capacitor units' occupied places, each one
                    // unit, whatever its turn, as the host's guard counts
                    // them, not each capacitor's whole multiplier.
                    Some(Def::CapacitorUnits(u)) => {
                        for place in u
                            .pattern
                            .devices()
                            .filter(|p| p.as_str() != rows::declarations::EMPTY_PLACE)
                        {
                            *counts.entry(place.clone()).or_insert(0) += 1;
                        }
                    }
                    Some(Def::Capacitors(c)) => {
                        let names: BTreeSet<&String> = c.pattern.devices().collect();
                        for name in names {
                            let whole = facts.units.get(name).copied().unwrap_or(0);
                            *counts.entry(name.clone()).or_insert(0) += whole;
                        }
                    }
                    Some(Def::Cells(cells)) => {
                        let part = cells.subcell.as_deref().and_then(|s| variant.callee(s));
                        if let Some(part) = part {
                            for device in &part.devices {
                                let Some(&whole) = facts.units.get(device) else {
                                    continue;
                                };
                                let held = part.holds(device, whole);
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
        let row_frames: Vec<&str> = placed.iter().map(|r| r.frame.as_str()).collect();
        let names: Vec<&str> = placed.iter().map(|r| r.name.as_str()).collect();
        let Some((adjacent, together)) = self.placed_together(rows) else {
            return;
        };
        let frame_names: Vec<&str> = rows.frames.iter().map(|f| f.name.as_str()).collect();
        let align = rows.align.as_option().map(align_of);
        let groups: Vec<&[String]> = facts
            .groups
            .iter()
            .filter(|g| g.common_centroid || g.equal_second_moments)
            .map(|g| g.members.as_slice())
            .collect();
        // Each counted device's size, from the circuit, as the host's guard
        // reads it (layout/procedural/centroids.rs, `sizes`).
        let sizes: BTreeMap<String, centroids::Size> = (facts.unit_sizes.iter())
            .filter_map(|(name, unit)| {
                let units = *facts.units.get(name)?;
                let size = centroids::Size {
                    cell: unit.cell.clone(),
                    width: unit.width,
                    length: unit.length,
                    units,
                };
                Some((name.clone(), size))
            })
            .collect();
        let placement = centroids::Placement {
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
        let range_of = |row: usize| {
            bands
                .get(&placed[row].name)
                .map_or(Span::default(), |&b| variant.thing(b).range)
        };
        let mut refused: Vec<(Span, String)> = Vec::new();
        for found in centroids::uncentred(&placement, &groups) {
            match found {
                centroids::Uncentred::Rows {
                    members,
                    top,
                    bottom,
                    gaps,
                } => {
                    let (top_name, bottom_name) = (&placed[top].name, &placed[bottom].name);
                    let listed: Vec<String> = gaps
                        .iter()
                        .map(|&k| {
                            format!(
                                "{} to {}",
                                placed[adjacent[k].0].name, placed[adjacent[k].1].name
                            )
                        })
                        .collect();
                    let (which, those) = if gaps.len() == 1 {
                        (format!("gap {}", listed[0]), "that gap")
                    } else {
                        (format!("gaps {}", listed.join(", ")), "those gaps")
                    };
                    refused.push((
                        range_of(top),
                        format!(
                            "{members} stand in rows `{top_name}` to `{bottom_name}` in unequal \
                             shares, and the lowering derives the {which}, which could move the \
                             members' centroids apart, as no symmetry statement pairs each with \
                             an image that moves them back: state {those} (`exact_gap`), or place \
                             each member alike in each row and its image and state `mirror_y` (or \
                             `half_turn`) within [{top_name}, {bottom_name}] over points drawn \
                             alike, which keeps the gaps that it derives each other's images"
                        ),
                    ));
                }
                centroids::Uncentred::Frames {
                    members,
                    first,
                    frame: k,
                    movers,
                    derived,
                } => {
                    let movers: Vec<String> = movers
                        .iter()
                        .map(|m| match *m {
                            centroids::Mover::Frames(j) => {
                                format!("frames {} to {}", frame_names[j], frame_names[j + 1])
                            }
                            centroids::Mover::Rows(j) => format!(
                                "{} to {}",
                                placed[adjacent[j].0].name, placed[adjacent[j].1].name
                            ),
                        })
                        .collect();
                    let how = if derived {
                        "the lowering derives that gap"
                    } else {
                        "the rules between the frames set that pinned gap again at the heights \
                         where the lowering places them"
                    };
                    refused.push((
                        range_of(first),
                        format!(
                            "{members} stand on both sides of the gap between frames {} and {} in \
                             unequal shares, and {how}, which could move the members' centroids \
                             apart: state as numbers the gaps that move it ({}), or place each \
                             member's share of its places on each side of it alike",
                            frame_names[k],
                            frame_names[k + 1],
                            movers.join(", ")
                        ),
                    ));
                }
            }
        }
        for (range, message) in refused {
            self.fail(range, message);
        }
    }
}

impl Expander<'_> {
    /// Refuses this diagram, a subcell's, where its part holds some of a
    /// matched group's units and not all, a group that asks for a common
    /// centroid or equal second moments whose members are MOSFETs or
    /// capacitors, and a gap between its rows may widen or its frames stand
    /// side by side, as the procedural host refuses a script's subcell
    /// (layout/procedural/centroids.rs, `partial`), both by the shared
    /// guard's calculation (`placed::centroids::partial`): its own guard can't
    /// judge a gap that moves its rows and every row beyond it in its
    /// placer, which it doesn't see, and its placer sees it as one count.
    /// What its subtree holds of a member is its part's count of a
    /// capacitor that it draws in part, some units and not all, and every
    /// unit or finger of one that its part names whole (`Part::holds`).
    fn check_partial(&mut self, rows: &Rows, facts: &Facts, free: &[bool]) {
        let variant = self.variant;
        let Some(part) = variant.part.as_ref() else {
            return;
        };
        let placed = &rows.rows;
        let row_frames: Vec<&str> = placed.iter().map(|r| r.frame.as_str()).collect();
        let adjacent = row_gaps::adjacent(&row_frames);
        let free: Vec<bool> = adjacent.iter().zip(free).map(|(_, &f)| f).collect();
        let groups: Vec<&[String]> = (facts.groups.iter())
            .filter(|g| g.common_centroid || g.equal_second_moments)
            .map(|g| g.members.as_slice())
            .collect();
        let held = |device: &str, whole: i64| part.holds(device, whole);
        let range = variant
            .frames
            .first()
            .map_or(Span::default(), |&f| variant.thing(f).range);
        let mut refused = Vec::new();
        for found in centroids::partial(&groups, &facts.units, &held, &free, rows.frames.len()) {
            let members = groups[found.group];
            // A group is of one kind, as the intents' validation holds it.
            let what = match facts.devices.get(&members[0]).map(|d| d.kind) {
                Some(DeviceKind::Capacitor) => "units",
                _ => "fingers",
            };
            let gaps: Vec<String> = (found.gaps.iter())
                .map(|&k| {
                    format!(
                        "{} to {}",
                        placed[adjacent[k].0].name, placed[adjacent[k].1].name
                    )
                })
                .collect();
            let mut moves = Vec::new();
            if !gaps.is_empty() {
                moves.push(format!(
                    "the lowering derives the {} {}",
                    if gaps.len() == 1 { "gap" } else { "gaps" },
                    gaps.join(", ")
                ));
            }
            if found.frames {
                moves.push("its frames stand side by side".to_string());
            }
            refused.push(format!(
                "the subcell `{}` draws {} of the {} {what} of the group {}, some and not all, and \
                 {}, which would move its {what} against the group's others outside it, where \
                 its placer's guard sees it as one count: a subcell that holds some of a group's \
                 units and not all states every gap between its rows (`exact_gap`) and has one \
                 frame",
                part.name,
                found.held,
                found.total,
                circuit_references::group(members),
                moves.join(", and ")
            ));
        }
        for message in refused {
            self.fail(range, message);
        }
    }
}

/// The placed rows' alignment as the rows' crate reads it.
fn align_of(align: &placed_rust_proto::ledare::rows::Align) -> placed::Align {
    use placed_rust_proto::ledare::rows::align;
    match &align.align {
        Some(align::Align::Side(side)) if side.as_known() == Some(align::Side::BOTTOM) => {
            placed::Align::Bottom
        }
        Some(align::Align::Rows(named)) => placed::Align::Named(named.rows.clone()),
        Some(align::Align::Links(links)) => placed::Align::Links(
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
        _ => placed::Align::Top,
    }
}

#[cfg(test)]
#[path = "centroids_tests.rs"]
mod tests;
