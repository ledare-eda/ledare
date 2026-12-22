// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Checks of a cell's pins, made from the drawn cell: that each port's pins
//! reach a requested cell edge (`unreached`), reported in words with lengths in
//! um as Python's `/` and its format "g" write them (`python_format`).

use geometry::{Rect, Side};
use python_format::{format_g, true_divide};

/// The side that an edge's word names: "top", "bottom", "right", or
/// "left", which any other word is taken for, as pinning.py's `unreached`
/// read the last of its cases.
fn side_or_left(word: &str) -> Side {
    match word {
        "top" => Side::Top,
        "bottom" => Side::Bottom,
        "right" => Side::Right,
        _ => Side::Left,
    }
}

/// Whether a side's reach grows outward, as the top's and the right's do.
fn outward(side: Side) -> bool {
    matches!(side, Side::Top | Side::Right)
}

/// The axis across a side, toward it: y for the top and the bottom, x
/// else.
fn across(side: Side) -> &'static str {
    match side {
        Side::Top | Side::Bottom => "y",
        Side::Left | Side::Right => "x",
    }
}

/// A length in nm as Python writes it in um, `f"{nm / 1000:g}"`.
fn um(nm: i64) -> String {
    format_g(true_divide(nm, 1000))
}

/// `items` sorted by their names, as Python's `sorted` of a mapping's
/// items orders them, a str's code points as UTF-8's bytes do.
fn by_name<'a, T: Copy>(items: &[(&'a str, T)]) -> Vec<(&'a str, T)> {
    let mut sorted = items.to_vec();
    sorted.sort_by(|a, b| a.0.cmp(b.0));
    sorted
}

/// The ports of `edges`, each a port's net and the word of the edge where
/// a parent joins it, none of whose `pins`, each its net and rectangle,
/// reaches its edge of a cell that spans `bbox`, each a problem in words,
/// by the ports' names. A port without pins is left out, as a missing pin
/// is a problem of its own.
pub fn unreached(pins: &[(&str, Rect)], bbox: &Rect, edges: &[(&str, &str)]) -> Vec<String> {
    let mut problems = Vec::new();
    for (net, edge) in by_name(edges) {
        let side = side_or_left(edge);
        let reaches = pins
            .iter()
            .filter(|(pin, _)| *pin == net)
            .map(|(_, rect)| rect.reach(side));
        let reached = if outward(side) {
            reaches.max()
        } else {
            reaches.min()
        };
        let Some(reached) = reached else {
            continue;
        };
        let limit = bbox.reach(side);
        let short = if outward(side) {
            reached < limit
        } else {
            reached > limit
        };
        if short {
            let most = if outward(side) { "at most" } else { "at least" };
            let axis = across(side);
            problems.push(format!(
                "port {net}'s pins don't reach the cell's {edge} edge, at {axis} = {} um, \
                 where the schematic says that a parent joins it: they reach {axis} = {} um \
                 {most}",
                um(limit),
                um(reached),
            ));
        }
    }
    problems
}

#[cfg(test)]
#[path = "pinning_tests.rs"]
mod tests;
