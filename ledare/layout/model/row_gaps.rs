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
