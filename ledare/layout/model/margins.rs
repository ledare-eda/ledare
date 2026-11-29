// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! How far a cell's shapes keep from an edge where it abuts a neighbour, as
//! abutment.py's `margins` found it (proposals/done/lowering_in_rust.md,
//! "Helpers outside the package"): the lowering keeps the margin where it
//! places the edges that its wires reach, and `finish` checks the drawn
//! cell by it (finishing_techniques.rs's `abutment`). Canonical Rust, which
//! the drawing program and the lowering link, on the rules
//! of the crate `tech` and the spacing of the crate `spacing`, at the rows'
//! figures that the layout keeps at the least (`LeastRows`, Python's
//! `Tech.least_rows`).

use spacing::{Shape, layer_space, obstacles_of};
use tech::{Error, LeastRows, Tech};

/// How far each of `shapes` keeps from an edge where the cell abuts a
/// neighbour, in order, on the grid: far enough that a neighbour's shape
/// across the edge, keeping its own margin, is as far from it as the rules
/// want (`spacing::obstacles_of`). A shape that needs no more than its
/// layer's spacing keeps half of it; one that needs more (wide metal; a MIM
/// capacitor's bottom plate, which `shapes` shows under its top plate)
/// keeps what it needs less the half that a neighbour's narrow shape keeps.
/// 0 on a layer that has no spacing (markers), or that the descriptor
/// lacks. An error of the rules' where the Python's raises one.
pub fn margins(tech: &Tech, shapes: &[Shape<'_>], least: LeastRows) -> Result<Vec<i64>, Error> {
    let halves = shapes
        .iter()
        .map(|shape| half(tech, shape.layer, least))
        .collect::<Result<Vec<_>, _>>()?;
    let spaced: Vec<Shape<'_>> = shapes
        .iter()
        .zip(&halves)
        .filter(|&(_, &half)| half != 0)
        .map(|(shape, _)| *shape)
        .collect();
    // The obstacles of the spaced shapes, in their order, before the top
    // plates' projections, which no margin reads.
    let obstacles = obstacles_of(tech, &spaced, least)?;
    let mut needs = obstacles.iter().map(|o| o.space);
    halves
        .iter()
        .map(|&half| {
            if half == 0 {
                return Ok(0);
            }
            let need = needs.next().expect("an obstacle of each spaced shape");
            tech.snap_up(half.max(need - half))
        })
        .collect()
}

/// Half `layer`'s spacing, rounded up, on the grid, its drawn space on a
/// metal (`Tech::drawn_space`), as two cells' shapes across the edge are
/// two nets' that the layout places; 0 if it has none, or if the
/// descriptor has no such layer, where the Python's `TechError`, a
/// `ValueError`, gives 0 (`_half`).
fn half(tech: &Tech, layer: &str, least: LeastRows) -> Result<i64, Error> {
    let mut space = match layer_space(tech, layer, layer) {
        Ok(space) => space,
        Err(Error::Rules(_)) => return Ok(0),
        // No other error of `layer_space`'s yet; the Python's `_half`
        // catches none but a `ValueError`.
        Err(other) => return Err(other),
    };
    if tech.is_metal(layer) {
        space = tech.drawn_space(layer, None, least)?;
    }
    // Python's `-(-space // 2)`, by a positive divisor.
    tech.snap_up(-(-space).div_euclid(2))
}

#[cfg(test)]
#[path = "margins_tests.rs"]
mod tests;
