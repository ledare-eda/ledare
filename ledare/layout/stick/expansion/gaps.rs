// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The gaps between a frame's bands that its symmetry statements keep each
//! other's images (proposals/done/stick_blocks.md, "Correspondences"): a statement that turns the
//! rows top to bottom (`mirror_y`, `half_turn`) and whose correspondence
//! pairs nodes keeps the gap between two bands the image of the gap between
//! their images, turned over; one that pairs nothing keeps nothing, as a
//! symmetry statement compares points, not rows (stick_format.md,
//! "Symmetry").
//!
//! The expansion ([`crate::expand`]) states each set of gaps that it finds
//! held equal (`Alike`), refuses a set whose pinned gaps the rows place at
//! different widths, or whose other gap they place wider than a pinned one,
//! and refuses a matched group whose centroids the gaps that the lowering
//! derives could move apart.

use std::collections::BTreeMap;

use stick_frontend::variant::{Def, Id, Symmetry, Variant};

/// The bands of frame `frame` as the rows' declarations declare them, top
/// to bottom: its rows, passive rows, rows of cells and rails, a row of
/// resistors' or of a diode's body in its row, and no track.
pub(crate) fn bands(variant: &Variant, frame: Id) -> Vec<Id> {
    let rows = &variant.frame(frame).rows;
    let bodies: Vec<Id> = rows
        .iter()
        .filter_map(|&id| match &variant.thing(id).def {
            Def::Resistors(row) => Some(row.body),
            Def::Diodes(row) => Some(row.body),
            _ => None,
        })
        .collect();
    rows.iter()
        .copied()
        .filter(|id| !bodies.contains(id))
        .filter(|&id| {
            matches!(
                variant.thing(id).def,
                Def::Row(_)
                    | Def::Rail(_)
                    | Def::Resistors(_)
                    | Def::Capacitors(_)
                    | Def::CapacitorUnits(_)
                    | Def::Diodes(_)
                    | Def::Cells(_)
            )
        })
        .collect()
}

/// The gaps between `bands`, frame `frame`'s, gap `k` between `bands[k]`
/// and `bands[k + 1]`, that move together, as each the image of another
/// under a statement that `pairs`, whose correspondence pairs nodes: each
/// gap in one set, a gap that no statement pairs alone in its own, the sets
/// in the order of their first gaps.
pub(crate) fn together(
    variant: &Variant,
    frame: Id,
    bands: &[Id],
    pairs: impl Fn(&Symmetry) -> bool,
) -> Vec<Vec<usize>> {
    let count = bands.len().saturating_sub(1);
    let mut parent: Vec<usize> = (0..count).collect();
    fn find(parent: &[usize], mut gap: usize) -> usize {
        while parent[gap] != gap {
            gap = parent[gap];
        }
        gap
    }
    let place: BTreeMap<Id, usize> = bands.iter().enumerate().map(|(k, &b)| (b, k)).collect();
    for s in &variant.frame(frame).symmetry {
        if !s.kind.swaps_y() || !pairs(s) {
            continue;
        }
        let mut image: BTreeMap<Id, Id> = BTreeMap::new();
        for &(a, b) in &s.judged.lines {
            image.insert(a, b);
            image.insert(b, a);
        }
        let at = |band: Id| image.get(&band).and_then(|i| place.get(i)).copied();
        // The gap between two bands, the one above and the one below, is
        // the image of the one between their images, turned over.
        for k in 0..count {
            if let (Some(a), Some(b)) = (at(bands[k]), at(bands[k + 1]))
                && b + 1 == a
            {
                let (x, y) = (find(&parent, k), find(&parent, b));
                parent[x.max(y)] = x.min(y);
            }
        }
    }
    let mut sets: BTreeMap<usize, Vec<usize>> = BTreeMap::new();
    for gap in 0..count {
        sets.entry(find(&parent, gap)).or_default().push(gap);
    }
    sets.into_values().collect()
}
