// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The checks of the metal over matched devices' gates that a cell's statements
//! of the same metal state: the gates that each drawing draws of a statement's
//! members (`drawn_gates`), the metal over them by coverage "none"
//! (`covered_gates`), and their shares alike by coverage "equal"
//! (`unequal_metal`).
//!
//! The words, orders and corners are the Python's: a statement named by its
//! words, which the caller gives where a problem is written alone (`words`,
//! its `str`), a member's gates in the drawings' order, nets sorted by their
//! names, a share as Python's `/` of the ints and its `.3g` write it, and a
//! member that `mosfets` lacks Python's KeyError (`Refusal::Key`). Where
//! the Python clipped every covering shape against every gate of a member,
//! by coverage "none", each shape reads the gates that its box meets alone
//! (`index::near`), and their union's area is the index's sweep's; a gate
//! area is summed exactly, as Python's ints, and a share is its quotient.

use std::collections::BTreeSet;

use circuit_rust_proto::ledare::Mosfet;
use geometry::Rect;
use num_bigint::BigInt;
use python_format::format_general;
use spacing::Shape as Drawn;
use statements::{Arithmetic, COVERING, Coverage, SameMetal};

use crate::index::{self, near};
use crate::stated_metal::Metal;
use crate::{Refusal, Words};

/// A statement of the same metal as the checks read it: its members, as
/// given, and its coverage, as given, which "equal" asks the members'
/// shares alike, and any other none over their gates.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Stated {
    pub members: Vec<String>,
    pub coverage: String,
}

/// `items[name]`, the last of a name, as a Python dict built from them
/// holds it.
fn lookup<'v, T>(items: &'v [(String, T)], name: &str) -> Option<&'v T> {
    items.iter().rev().find(|(n, _)| n == name).map(|(_, v)| v)
}

/// The members, each once, in the order first named, as a dict of them
/// holds them.
fn once(members: &[String]) -> Vec<&str> {
    let mut found: Vec<&str> = Vec::new();
    for member in members {
        if !found.contains(&member.as_str()) {
            found.push(member);
        }
    }
    found
}

/// The first of `shapes` whose layer's name, or else net's, isn't valid
/// Unicode, as the Python read each shape's layer and then its net as text
/// (`_core.gates`, `counts_over_gate`), by its place among them after
/// `offset` others.
fn unread<E>(shapes: &[Metal<'_>], offset: usize) -> Result<(), Refusal<E>> {
    for (i, s) in shapes.iter().enumerate() {
        if !s.layer_read {
            return Err(Refusal::UnreadableLayer(offset + i));
        }
        if !s.net_read {
            return Err(Refusal::UnreadableNet(offset + i));
        }
    }
    Ok(())
}

/// `shapes` as the statements' crate reads them.
fn drawn<'a>(shapes: &[Metal<'a>]) -> Vec<Drawn<'a>> {
    (shapes.iter())
        .map(|s| Drawn {
            layer: s.layer,
            rect: s.rect,
            net: s.net,
        })
        .collect()
}

/// Each member's gates, by member, each the place of its shape, the
/// drawing's and the shape's.
pub type Places = Vec<(String, Vec<(usize, usize)>)>;

/// Each member's gates, by member.
type Gates = Vec<(String, Vec<Rect>)>;

/// The gates of `statement`'s members, by member, in the statement's order,
/// each a place, the drawing's and the shape's, among `drawings`: each
/// drawing's own, in their order (`drawn_gates`), each a finger of the
/// device that `record`, the fingers that the drawings' rows drew, gives it
/// (`fingers::channels_at`). For each drawing in its
/// turn, as the Python's `gates` read it: a shape's name that isn't valid
/// Unicode refused, by its place among all the drawings' shapes, and then
/// `checked()`, which raises where the statement fails its own check.
pub fn drawn_gates<E>(
    drawings: &[Vec<Metal<'_>>],
    statement: &Stated,
    record: &[(Rect, String)],
    mosfets: &[(String, Mosfet)],
    checked: &mut dyn FnMut() -> Result<(), E>,
) -> Result<Places, Refusal<E>> {
    let mut found: Places = (once(&statement.members).into_iter())
        .map(|m| (m.to_owned(), Vec::new()))
        .collect();
    let stated = SameMetal {
        members: statement.members.clone(),
        coverage: Coverage::Nothing,
    };
    let mut offset = 0;
    for (d, shapes) in drawings.iter().enumerate() {
        unread(shapes, offset)?;
        offset += shapes.len();
        checked().map_err(Refusal::Raised)?;
        for (member, at) in statements::gates_at(&drawn(shapes), &stated, record, mosfets) {
            if let Some((_, into)) = found.iter_mut().find(|(m, _)| *m == member) {
                into.extend(at.into_iter().map(|i| (d, i)));
            }
        }
    }
    Ok(found)
}

/// How many fingers `device` has: its fingers times its multiplier, as
/// Python's ints multiply them.
fn count(device: &Mosfet) -> i128 {
    i128::from(device.fingers) * i128::from(device.multiplier)
}

/// The gates of a placed block's member, by its path, where the layout puts
/// them, and how many fingers it has (`placed_gates.placed_groups`).
pub type Placed = (String, (Vec<Rect>, i64));

/// How the metal over matched devices' gates breaks `statements`: for coverage
/// "none", the shapes of `metal` (the cell's, with its subcells' and its placed
/// blocks', by the nets that the cell names: every drawing's, as the finished
/// group holds them) on each conductor of `COVERING` that cover any of each
/// member's gates, layer by layer, with their nets and the share of the
/// member's gate area under them, as the matching test's same metal measures it
/// on each layer; and a member with other than its fingers times its multiplier
/// in the cell, which the gates would leave out. A member of the block's own
/// has its gates among `drawings` (`drawn_gates`), the shapes of each drawing
/// of the layout's own, the cell's and its subcells', whose rows drew the
/// fingers `record`; one of a placed block's,
/// named by its path ("XC/M1"), has them in `placed`, with its fingers, where
/// the layout puts them (`placed_gates.placed_groups`).
///
/// By coverage "equal", the members' shares unalike are the problem.
/// `checked(k)` raises where statement `k` fails its own check, as the Python's
/// `gates` read it for each drawing; `words(k)` gives its words. A name that
/// isn't valid Unicode is refused where the Python read it as text: a drawing's
/// shape's as `drawn_gates` reads it, and the metal's, by its place after all
/// the drawings' shapes, where a statement first reads which of them cover
/// gates.
#[allow(clippy::too_many_arguments)]
pub fn covered_gates<E>(
    drawings: &[Vec<Metal<'_>>],
    metal: &[Metal<'_>],
    statements: &[Stated],
    record: &[(Rect, String)],
    mosfets: &[(String, Mosfet)],
    placed: &[Placed],
    checked: &mut dyn FnMut(usize) -> Result<(), E>,
    words: &mut Words<'_, E>,
) -> Result<Vec<String>, Refusal<E>> {
    let mut problems = Vec::new();
    for (k, statement) in statements.iter().enumerate() {
        let members = once(&statement.members);
        let (found, counts): (Gates, Vec<(String, i128)>) =
            if statement.members.iter().any(|m| statements::by_path(m)) {
                // A member that no record gives and whose block's cell gives
                // no gates: the statement can't be checked.
                let unread: Vec<&str> = (statement.members.iter())
                    .map(String::as_str)
                    .filter(|m| lookup(placed, m).is_none_or(|(_, count)| *count <= 0))
                    .collect();
                if !unread.is_empty() {
                    let (has, it) = if unread.len() == 1 {
                        ("has", "it")
                    } else {
                        ("have", "them")
                    };
                    let said = words(k).map_err(Refusal::Raised)?;
                    problems.push(format!(
                        "{said}: {} {has} no gates that the layout reads: no row of cells records \
                         {it}, and the block's cell gives none, as a cell drawn elsewhere, so \
                         nothing measures the metal over them",
                        unread.join(" and ")
                    ));
                    continue;
                }
                let held = |m: &str| lookup(placed, m).expect("every member is placed");
                (
                    members
                        .iter()
                        .map(|m| (m.to_string(), held(m).0.clone()))
                        .collect(),
                    members
                        .iter()
                        .map(|m| (m.to_string(), i128::from(held(m).1)))
                        .collect(),
                )
            } else {
                let at = drawn_gates(drawings, statement, record, mosfets, &mut || checked(k))?;
                let found = (at.into_iter())
                    .map(|(m, at)| {
                        (
                            m,
                            at.into_iter().map(|(d, i)| drawings[d][i].rect).collect(),
                        )
                    })
                    .collect();
                let counts = (members.iter())
                    .map(|m| match lookup(mosfets, m) {
                        Some(device) => Ok((m.to_string(), count(device))),
                        None => Err(Refusal::Key(m.to_string())),
                    })
                    .collect::<Result<_, _>>()?;
                (found, counts)
            };
        let short: Vec<String> = (statement.members.iter())
            .filter_map(|m| {
                let held = lookup(&found, m).map_or(0, Vec::len);
                let count = lookup(&counts, m).copied().unwrap_or(0);
                (held as i128 != count).then(|| format!("{m} has {held} of its {count} fingers"))
            })
            .collect();
        if !short.is_empty() {
            let said = words(k).map_err(Refusal::Raised)?;
            problems.push(format!("{said}: {} in the cell", short.join("; ")));
            continue;
        }
        unread(metal, drawings.iter().map(Vec::len).sum())?;
        let covering: Vec<Drawn<'_>> = (drawn(metal).into_iter())
            .filter(|s| statements::counts_over_gate(s.layer, s.net, None))
            .collect();
        if statement.coverage == "equal" {
            // Each line after the statement's words, which the Python's
            // f-string read for each.
            for line in unequal_metal(&found, &covering).map_err(Refusal::Arithmetic)? {
                let said = words(k).map_err(Refusal::Raised)?;
                problems.push(format!("{said}: {line}"));
            }
            continue;
        }
        let mut parts: Vec<String> = Vec::new();
        for (member, channels) in &found {
            // Exactly, as Python's ints sum them: a gate of the whole range
            // of coordinates passes 128 bits.
            let area: BigInt = (channels.iter())
                .map(|c| {
                    let (width, height) = c.spans();
                    BigInt::from(width) * BigInt::from(height)
                })
                .sum();
            for layer in COVERING {
                let mut nets: BTreeSet<&str> = BTreeSet::new();
                let mut covered: Vec<Rect> = Vec::new();
                // The layer's shapes, each with the gates that its box meets,
                // by the index's sweep.
                let on: Vec<&Drawn<'_>> = covering.iter().filter(|s| s.layer == layer).collect();
                let rects: Vec<Rect> = on.iter().map(|s| s.rect).collect();
                for (s, meets) in on.iter().zip(near(&rects, channels, 0)) {
                    index::count(meets.len());
                    let clipped: Vec<Rect> = (meets.into_iter())
                        .filter_map(|g| statements::clipped(&s.rect, &channels[g]))
                        .collect();
                    if !clipped.is_empty() {
                        nets.insert(if s.net.is_empty() { "no net" } else { s.net });
                        covered.extend(clipped);
                    }
                }
                if covered.is_empty() {
                    continue;
                }
                // The union's sweep counted as the index's work, and apart,
                // for the crate's tests.
                let (union, steps) = geometry::union_area_steps(&covered);
                index::count_union(steps);
                let union = union.ok_or(Refusal::Arithmetic(Arithmetic::Overflow(
                    "an area past 128 bits",
                )))?;
                let share = statements::checked_quotient(&BigInt::from(union), &area)
                    .map_err(Refusal::Arithmetic)?
                    * 100.0;
                let nets: Vec<&str> = nets.into_iter().collect();
                parts.push(format!(
                    "{layer} of {} over {} % of {member}'s gate area",
                    nets.join(" and "),
                    format_general(share, 3)
                ));
            }
        }
        if !parts.is_empty() {
            let said = words(k).map_err(Refusal::Raised)?;
            problems.push(format!("{said}: {}", parts.join("; ")));
        }
    }
    Ok(problems)
}

/// How equal coverage breaks a statement whose members' gates are `found`:
/// each conductor on which their shares under `covering` are further apart
/// than the same metal allows (`unequal_metal`, the statements' crate's
/// `checked_unequal_shares`), each line after the statement's words, which
/// the caller writes: the shapes clipped to the gates as the Python streamed
/// them, gate by gate, in memory bounded by the shapes over one gate.
pub fn unequal_metal(
    found: &[(String, Vec<Rect>)],
    covering: &[Drawn<'_>],
) -> Result<Vec<String>, Arithmetic> {
    statements::checked_unequal_shares(found, covering)
}

#[cfg(test)]
#[path = "matched_gates_tests.rs"]
mod tests;
