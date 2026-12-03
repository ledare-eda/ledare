// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Which rows a gap between rows lies between: the gaps of a layout's
//! native rows, as the statements, the rows' placement, the routing
//! lowering and the drawing's hosts each read them of the rows' frames
//! (rows/placed.py's `adjacent`).
//!
//! A function of the rows' frames' names alone, it is here, before every
//! reader in the proposal's order, so that the statements' checks, which
//! come before the rows (proposals/done/layout_in_rust.md, "Its rules", 1), read
//! it without the rows' crate.

#[cfg(test)]
#[path = "row_gaps_tests.rs"]
mod tests;

/// The rows of each gap between rows, the one above and the one below it,
/// by their index among rows top to bottom, frame by frame, whose frames
/// are `frames`: each two neighbours of one frame (placed.py's
/// `adjacent`).
pub fn adjacent(frames: &[impl AsRef<str>]) -> Vec<(usize, usize)> {
    frames
        .windows(2)
        .enumerate()
        .filter(|(_, pair)| pair[0].as_ref() == pair[1].as_ref())
        .map(|(i, _)| (i, i + 1))
        .collect()
}

/// A row as a gap's floor reads it (`Row`): its name, its offset, and its
/// envelope's bottom and top where it stands.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Row<'a> {
    pub name: &'a str,
    pub offset: i64,
    pub bottom: i64,
    pub top: i64,
}

/// How the layout states a gap, as its floor reads it (`Stated`): pinned,
/// or free from at least `nm` between the rows' envelopes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Stated {
    Pinned,
    AtLeast(i64),
}

/// Which gaps of `adjacent` stand between the two rows of a bound beyond a
/// neighbour (`bounded`), each bound by its rows' names, the upper's then
/// the lower's, `rows` top to bottom: each gap whose two rows stand from the
/// bound's upper row down to its lower. A bound that names a row that isn't
/// among `rows` bounds no gap.
pub fn bounded(
    rows: &[Row<'_>],
    adjacent: &[(usize, usize)],
    bounds: &[(&str, &str)],
) -> Vec<bool> {
    let at = |name: &str| rows.iter().position(|r| r.name == name);
    let spans: Vec<(usize, usize)> = bounds
        .iter()
        .filter_map(|&(upper, lower)| Some((at(upper)?, at(lower)?)))
        .collect();
    adjacent
        .iter()
        .map(|&(u, v)| spans.iter().any(|&(top, bottom)| top <= u && v <= bottom))
        .collect()
}

/// How far above the lower row's offset the upper row's of a gap stands at
/// least after a lowering's discovery (`floor`), `upper` above `lower`: as
/// placed; but where the gap is free, `stated` at least a length, and stands
/// between the two rows of a bound beyond a neighbour that the lowering
/// keeps itself (`bounded`), at least `least`, the gap's least, and its
/// stated length between the envelopes, which the placement may have
/// widened to hold the bound (decisions/routing.md, "A passive row's bound
/// beyond its neighbour is the lowering's, ..."). Where no least is given,
/// as placed.
pub fn floor(
    upper: &Row<'_>,
    lower: &Row<'_>,
    stated: Option<Stated>,
    least: Option<i64>,
    bounded: bool,
) -> i128 {
    let apart = i128::from(upper.offset) - i128::from(lower.offset);
    let (Some(Stated::AtLeast(nm)), Some(least), true) = (stated, least, bounded) else {
        return apart;
    };
    // The stated gap between the envelopes, as a distance between the
    // offsets.
    let stated = i128::from(nm) + (i128::from(lower.top) - i128::from(lower.offset))
        - (i128::from(upper.bottom) - i128::from(upper.offset));
    stated.max(i128::from(least))
}

/// The width between the envelopes of a gap whose rows' offsets stand
/// `apart` (`width_at`), `upper` above `lower`: what [`floor`] gives, as a
/// gap's width, as the rows' checks compare gaps.
pub fn width_at(upper: &Row<'_>, lower: &Row<'_>, apart: i128) -> i128 {
    apart + (i128::from(upper.bottom) - i128::from(upper.offset))
        - (i128::from(lower.top) - i128::from(lower.offset))
}
