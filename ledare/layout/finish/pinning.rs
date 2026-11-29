// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Checks of a cell's pins, made from the drawn cell: that each port's pins
//! reach the edge where its schematic says that a parent joins it
//! (`unreached`), and that they stand along it where the layout states
//! (`misplaced`, `Layout.pins_at`), which the drawing program's `finish`
//! calls (draw/finishing_checks.rs; proposals/done/layout_in_rust.md,
//! step 3; decisions/layout_library.md, "`finish` checks the pins from the
//! drawn cell.").
//!
//! The edge where a parent joins a port, the cell's top, bottom, left or
//! right, is intent, which the schematic declares on the port; where along
//! it the pin stands is technique, which the block's parameters may state.
//! Both are checked from the cell's pins, given as each one's net and
//! rectangle, not from the code that drew them, so that they hold whoever
//! chose the technique. The words are those pinning.py wrote, lengths in um as
//! Python's `/` and its format "g" write them (`python_format`).

use geometry::{Rect, Side};
use python_format::{format_g, true_divide, true_divide_wide};

/// An edge's word that isn't one of the four, where a port's pins at its
/// edge are looked for: Python's KeyError of the word.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct UnknownEdge(pub String);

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

/// The side that an edge's word names, or the error of a word of none.
fn side(word: &str) -> Result<Side, UnknownEdge> {
    match word {
        "top" => Ok(Side::Top),
        "bottom" => Ok(Side::Bottom),
        "left" => Ok(Side::Left),
        "right" => Ok(Side::Right),
        _ => Err(UnknownEdge(word.to_owned())),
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

/// The axis along a side: x for the top and the bottom, y else.
fn along(side: Side) -> &'static str {
    match side {
        Side::Top | Side::Bottom => "x",
        Side::Left | Side::Right => "y",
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
/// the schematic says that a parent joins it, none of whose `pins`, each
/// its net and rectangle, reaches its edge of a cell that spans `bbox`,
/// each a problem in words, by the ports' names. A port without pins is
/// left out, as a missing pin is a problem of its own.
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

/// The ports whose pins at their edge aren't where `positions` states, each
/// a port's net and its place in nm: along the edge that `edges` says that
/// the schematic joins each at, the centre of one of its `pins` that reach
/// that edge of a cell spanning `bbox` must be at the stated x (top and
/// bottom) or y (left and right). Each a problem in words, by the ports'
/// names. A port without pins at its edge is left out, as `unreached`
/// reports it, and a port without an edge too; an edge's word of none of
/// the four is an error where a pin of its port is read, as pinning.py's
/// lookup of it was.
pub fn misplaced(
    pins: &[(&str, Rect)],
    bbox: &Rect,
    edges: &[(&str, &str)],
    positions: &[(&str, i64)],
) -> Result<Vec<String>, UnknownEdge> {
    let mut problems = Vec::new();
    for (net, position) in by_name(positions) {
        let Some(&(_, edge)) = edges.iter().find(|(port, _)| *port == net) else {
            continue;
        };
        let mut reaching = Vec::new();
        for (pin, rect) in pins {
            if *pin != net {
                continue;
            }
            let side = side(edge)?;
            let limit = bbox.reach(side);
            let reach = rect.reach(side);
            if (outward(side) && reach >= limit) || (!outward(side) && reach <= limit) {
                reaching.push((*rect, side));
            }
        }
        let Some(&(_, side)) = reaching.first() else {
            continue;
        };
        let axis = along(side);
        // Each centre doubled, exact in 128 bits, as Python's ints held it.
        let twice: Vec<i128> = reaching
            .iter()
            .map(|(r, _)| match side {
                Side::Top | Side::Bottom => i128::from(r.x0) + i128::from(r.x1),
                Side::Left | Side::Right => i128::from(r.y0) + i128::from(r.y1),
            })
            .collect();
        if twice.contains(&(2 * i128::from(position))) {
            continue;
        }
        let at = twice
            .iter()
            .map(|&t| format_g(true_divide_wide(t, 2000)))
            .collect::<Vec<_>>()
            .join(", ");
        problems.push(format!(
            "port {net}'s pins at the cell's {edge} edge are centred at {axis} = {at} um, \
             but the parameters state {axis} = {} um (Layout.pins_at)",
            um(position),
        ));
    }
    Ok(problems)
}

#[cfg(test)]
#[path = "pinning_tests.rs"]
mod tests;
