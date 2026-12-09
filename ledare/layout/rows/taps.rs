// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The tap rows that reach a transistor row ([`reaching`]), and the check,
//! once the rows are placed, that each transistor row is within the PDK's
//! latch-up distance of its taps ([`check_distances`]), by the tap
//! distance that the sign-off check holds a finished cell to, the crate
//! `taps` (ledare/layout/rows/taps/taps.py calls it), so that the rows draw
//! their taps by the rule that the check holds them to; how far apart the
//! rows may move before a row isn't held ([`holds`]), and at each step of
//! its limit ([`limits`]).
//!
//! The rows are bottom up, planned (`planning`) and drawn: a drawn row's
//! kind (`mos::Row::kind`) says whether it is in an n-well
//! (`checking::in_well`), a run of neighbouring rows in one shares it, as
//! `stacking` draws it, and the rows outside wells are all on the
//! substrate. A tap row reaches a transistor row if it is on the row's bulk
//! net and no row between them is in a well if the row isn't, or outside
//! one if it is (SKY130's LU.2 measures the distance around wells).
//!
//! Before the rows are placed, their bulk nets are checked: that they share
//! them as the substrate and the wells join them, and that a tap row
//! reaches every transistor row (`checking::native_problems`). Once the
//! rows are placed, native placement checks each transistor row by the
//! sign-off check's measure ([`drawing`], [`check_distances`]): the
//! furthest point of its diffusion from the contacts of the nearest tap row
//! that reaches it on either side, alone or both together, around the
//! wells that `stacking` draws, within what the PDK's rules allow its
//! devices at its space to an n-well (`Tech::tap_distance`, which a PDK
//! must give). And it says how far apart the rows may move before a row
//! isn't ([`holds`]), for a lowering that widens the gaps between them, at
//! each step of the limit that a wider space to an n-well reaches,
//! measured with every gap at its least ([`limits`]). Errors start with the
//! row's source: the line of code that declared it, or, in the tests, a
//! picture's "line 4".
//!
//! Every answer is that of the Python that this replaced
//! (proposals/done/rows_in_rust.md): the tap distance's floats are the
//! crate `taps`'s; a slack is the floor of the float that [`holds`]
//! computes from the limit, the tolerance and the distances in the order
//! that its docs write them ([`left`]); and an error is its words.

use std::collections::BTreeSet;

use ::taps::{Distances, Drawing, Furthest};
use devices::{Rect, mos};
use python_format::{format_fixed, format_g, true_divide};
use tech::{TapError, Tech};

use crate::checking::in_well;
use crate::declarations::{located, tap_item};
use crate::planning::Row;
use crate::stacking::{self, Stacked};
use crate::{Error, Result};

/// The tap rows of `bulk` that reach transistor row `i`, by index, bottom
/// up, in the rows as `placed`: in the same well, or outside wells as the
/// row is, with no row of the other kind between them, a well ending below
/// each of `breaks`.
pub fn reaching(
    rows: &[Row],
    placed: &[mos::Row],
    i: usize,
    bulk: &str,
    breaks: &BTreeSet<usize>,
) -> Result<Vec<usize>> {
    let well = in_well(&placed.get(i).ok_or_else(out_of_range)?.kind);
    let mut found = Vec::new();
    for (j, other) in rows.iter().enumerate() {
        let Row::Tap(other) = other else { continue };
        if other.net != bulk {
            continue;
        }
        let (lo, hi) = (i.min(j), i.max(j));
        // Python's `placed[lo + 1 : hi]`, clamped to the rows as a slice is.
        let start = (lo + 1).min(placed.len());
        let between = &placed[start..hi.min(placed.len()).max(start)];
        if between.iter().any(|p| in_well(&p.kind) != well) {
            continue;
        }
        if well && (lo + 1..=hi).any(|m| breaks.contains(&m)) {
            continue;
        }
        found.push(j);
    }
    Ok(found)
}

/// What the tap distance reads of the rows as `placed`, bottom up, as
/// native placement draws them: the n-wells that stacking draws over them,
/// a passive row ending a well's run; the contacts of their tap rows; and
/// their NMOS rows' diffusion, n-type outside the wells.
pub fn drawing(tech: &Tech, placed: &[Stacked]) -> Result<Drawing> {
    let wells = stacking::wells(tech, placed)?
        .into_iter()
        .map(|(s, _)| s.rect)
        .collect();
    drawing_of(placed, wells)
}

/// [`drawing`], its n-wells `wells`: of a mixed frame, every piece of its
/// connected wells, a ring around a ring's annulus among them
/// (proposals/done/mosfet_classes.md, "Step 6 design").
pub fn drawing_of(placed: &[Stacked], wells: Vec<Rect>) -> Result<Drawing> {
    let rows: Vec<&mos::Row> = placed
        .iter()
        .filter_map(|r| match r {
            Stacked::Row(r) => Some(r),
            Stacked::Drawing(_) | Stacked::Cells(_) => None,
        })
        .collect();
    Ok(Drawing {
        wells,
        contacts: rows
            .iter()
            .filter(|r| r.rail.is_some())
            .flat_map(|r| contacts(r))
            .collect(),
        ncomp: rows
            .iter()
            .filter(|r| r.kind == "nmos")
            .map(|r| r.active)
            .collect(),
    })
}

/// A row's contacts.
fn contacts(row: &mos::Row) -> Vec<Rect> {
    row.shapes
        .iter()
        .filter(|s| s.layer == "contact")
        .map(|s| s.rect)
        .collect()
}

/// How transistor row `row` (an index, bottom up) is held within its
/// latch-up distance, `limit` (nm): `sides`, the nearest tap row that
/// reaches it below it and above it, each with how far its furthest point
/// is from that tap row's contacts alone (`alone`); where there are two and
/// neither holds it alone, how far it is from both together (`both`), and,
/// where both hold it, the greatest sum of a point's distances to each
/// (`summed`); and `actual`, the nearest of all `sides` together,
/// regardless of the limit, for the row's description, which doesn't choose
/// its hold.
#[derive(Clone, Debug, PartialEq)]
pub struct Held {
    pub row: usize,
    pub limit: i64,
    pub sides: Vec<usize>,
    pub alone: Vec<Furthest>,
    pub both: Option<Furthest>,
    pub summed: Option<Furthest>,
    pub actual: Furthest,
}

/// The index of the nearest of `alone`, the first of equals, as Python's
/// `min` by distance takes it.
fn nearest(alone: &[Furthest]) -> Result<usize> {
    let mut best: Option<usize> = None;
    for (k, f) in alone.iter().enumerate() {
        if best.is_none_or(|b| f.distance < alone[b].distance) {
            best = Some(k);
        }
    }
    best.ok_or_else(|| Error::value("min() iterable argument is empty"))
}

/// How far `held`'s furthest point is from the tap rows that hold it: the
/// nearer alone, or both together where that is nearer.
pub fn furthest(held: &Held) -> Result<Furthest> {
    let near = held.alone[nearest(&held.alone)?];
    Ok(match held.both {
        Some(both) if both.distance < near.distance => both,
        _ => near,
    })
}

/// The tap distances of the rows' drawing to the contacts of some tap rows
/// alone, kept by those rows as found, and how often a furthest point was
/// solved for (`solves`).
struct Alone<'a> {
    drawn: &'a Drawing,
    placed: &'a [mos::Row],
    found: Vec<(Vec<usize>, Distances)>,
    solves: usize,
}

impl<'a> Alone<'a> {
    fn new(drawn: &'a Drawing, placed: &'a [mos::Row]) -> Self {
        Alone {
            drawn,
            placed,
            found: Vec::new(),
            solves: 0,
        }
    }

    fn of(&mut self, taps: &[usize]) -> &Distances {
        let at = match self.found.iter().position(|(t, _)| t == taps) {
            Some(at) => at,
            None => {
                let only = Drawing {
                    wells: self.drawn.wells.clone(),
                    contacts: taps
                        .iter()
                        .flat_map(|&j| contacts(&self.placed[j]))
                        .collect(),
                    ncomp: self.drawn.ncomp.clone(),
                };
                self.found.push((taps.to_vec(), Distances::new(only)));
                self.found.len() - 1
            }
        };
        &self.found[at].1
    }

    fn furthest(&mut self, i: usize, taps: &[usize]) -> Furthest {
        let active = self.placed[i].active;
        self.solves += 1;
        self.of(taps).furthest(&active)
    }

    fn widest_sum(&mut self, lower: &[usize], upper: &[usize], active: &Rect) -> Result<Furthest> {
        self.of(lower);
        self.of(upper);
        let a = &self.found[self
            .found
            .iter()
            .position(|(t, _)| t == lower)
            .expect("found")]
        .1;
        let b = &self.found[self
            .found
            .iter()
            .position(|(t, _)| t == upper)
            .expect("found")]
        .1;
        ::taps::widest_sum(a, b, active).map_err(|other| Error::Assertion(other.to_string()))
    }
}

/// Python's `IndexError` of a list.
fn out_of_range() -> Error {
    Error::Devices(devices::Error::Index("list index out of range".into()))
}

/// A rule's error, or a window grown empty, as Python's.
fn tapped(error: TapError<geometry::Empty>) -> Error {
    match error {
        TapError::Tech(error) => error.into(),
        TapError::WellSpace(empty) => empty.into(),
    }
}

/// The nearest tap rows that reach transistor row `i` below it and above
/// it, the lower first.
fn sides(
    rows: &[Row],
    placed: &[mos::Row],
    i: usize,
    bulk: &str,
    breaks: &BTreeSet<usize>,
) -> Result<Vec<usize>> {
    let reach = reaching(rows, placed, i, bulk, breaks)?;
    let below = reach.iter().filter(|&&j| j < i).max();
    let above = reach.iter().filter(|&&j| j > i).min();
    Ok(below.into_iter().chain(above).copied().collect())
}

/// Checks that each transistor row of the `placed` rows is within the
/// PDK's latch-up distance for its devices, as the sign-off check measures
/// it in `drawn`, the rows' [`drawing`]: the furthest point of its
/// diffusion from the contacts of the nearest tap row that reaches it below
/// it or above it, alone, or of both together, around the wells, within
/// what the rules allow at its space to an n-well, which the rows' whole
/// `drawn` gives. As the tap rows span the rows, a further one on one side
/// holds no point nearer, so this is the check's measure with every tap
/// row of the rows that reaches it, or more. Returns how each transistor
/// row is held, bottom up; a `RowsError` names the first that isn't. The
/// rows must have passed the checks of their taps and bulks
/// (`checking::native_problems`).
pub fn check_distances(
    tech: &Tech,
    rows: &[Row],
    placed: &[mos::Row],
    drawn: &Drawing,
    breaks: &BTreeSet<usize>,
) -> Result<Vec<Held>> {
    check_by(tech, rows, placed, breaks, &mut Alone::new(drawn, placed))
}

/// [`check_distances`], measured by `alone`.
fn check_by(
    tech: &Tech,
    rows: &[Row],
    placed: &[mos::Row],
    breaks: &BTreeSet<usize>,
    alone: &mut Alone<'_>,
) -> Result<Vec<Held>> {
    let spaces = Distances::new(alone.drawn.clone());
    let mut found = Vec::new();
    for (i, row) in rows.iter().enumerate() {
        let Row::Mos(row) = row else { continue };
        let active = placed.get(i).ok_or_else(out_of_range)?.active;
        let first = row.groups.first().ok_or_else(out_of_range)?;
        let limit = ::taps::limit(tech, &spaces, &active, &first.device_class).map_err(tapped)?;
        let (allowed, space) = (limit.allowed, limit.space);
        let bulk = row.bulk().ok_or_else(out_of_range)?;
        let sides = sides(rows, placed, i, bulk, breaks)?;
        if sides.is_empty() {
            continue;
        }
        let each: Vec<Furthest> = sides.iter().map(|&j| alone.furthest(i, &[j])).collect();
        let (mut both, mut summed) = (None, None);
        let closest = each
            .iter()
            .map(|f| f.distance)
            .fold(f64::INFINITY, f64::min);
        if sides.len() == 2 && closest > allowed as f64 {
            let together = alone.furthest(i, &sides);
            both = Some(together);
            if together.distance <= allowed as f64 {
                summed = Some(alone.widest_sum(&sides[..1], &sides[1..], &active)?);
            }
        }
        // Feasibility and widening keep their existing one-sided choice.
        // The description needs the actual nearest-tap distance even when
        // either tap holds alone. Reuse the joint solve where needed above.
        let actual = if sides.len() == 2 {
            both.unwrap_or_else(|| alone.furthest(i, &sides))
        } else {
            each[0]
        };
        let held = Held {
            row: i,
            limit: allowed,
            sides,
            alone: each,
            both,
            summed,
            actual,
        };
        let far = furthest(&held)?;
        found.push(held);
        if far.distance > allowed as f64 {
            let why = match space {
                Some((space, within)) => format!(" ({})", ::taps::describe_space(space, within)),
                None => String::new(),
            };
            return Err(Error::Rows(located(
                &row.source,
                &format!(
                    "the furthest point of its diffusion, ({}, {}) um, is {} um from the \
                     contacts of the nearest tap rows that reach it, around n-wells; {} \
                     allows {} um{why}. Add a `{}` row nearer.",
                    format_g(far.x / 1000.0),
                    format_g(far.y / 1000.0),
                    format_fixed(far.distance / 1000.0, 3),
                    tech.name(),
                    format_g(true_divide(allowed, 1000)),
                    tap_item(&first.b),
                ),
            )));
        }
    }
    Ok(found)
}

/// What holds transistor row `row` within its latch-up distance as the
/// rows move apart: tap rows `lower` and `upper` (indices, bottom up), one
/// of which is the row itself where one tap row holds it alone, may move at
/// most `slack` nm further apart than they are placed. `taps` are the tap
/// rows that hold it, and `limit` its latch-up distance (nm).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Hold {
    pub row: usize,
    pub lower: usize,
    pub upper: usize,
    pub slack: i64,
    pub taps: Vec<usize>,
    pub limit: i64,
}

/// `room`, in whole nm, none where it is less than none: the floor of the
/// float that [`holds`] computes, from the limit, the tolerance and the
/// tap distances, in the order that [`holds`]' docs write them; Python's
/// errors where `math.floor` has no int of it.
fn left(room: f64) -> Result<i64> {
    if room.is_nan() {
        return Err(Error::value("cannot convert float NaN to integer"));
    }
    if room.is_infinite() {
        return Err(Error::Overflow(
            "cannot convert float infinity to integer".to_string(),
        ));
    }
    // A float that past 2^63 has no fraction; one that far, which no
    // limit reaches, saturates.
    Ok((room.floor() as i64).max(0))
}

/// What holds each transistor row within its latch-up distance, L, as the
/// gaps between the rows widen, from how it is held as placed
/// ([`check_distances`]), each reach keeping the row's distance, measured
/// again, within L - t, t the tolerance that the measure carries
/// (`Furthest::tolerance`), by which its measure may exceed the furthest
/// point's distance: the nearer tap row's alone, or `both`'s. Derived from
/// the premise that a point's distance to a tap row grows by no more than
/// the gaps between them widen, which the rows' wells keep
/// (decisions/rows.md, "As a lowering spreads the rows, ..."):
/// - The tap row that holds it nearer alone, where that is within its
///   distance: the two rows may move apart by L - t - d, d its furthest
///   point's distance from the tap row (the lower of two as near).
/// - Else the tap rows either side, which hold it together: they may move
///   apart by the more of L - t - F, F its furthest point's distance from
///   both together, and 2(L - t) - S, S the greatest sum of a point's
///   distances to each. Widened by s1 below the row and s2 above it, a
///   point's distance from both is at most min(dA + s1, dB + s2), which is
///   at most min(dA, dB) + s1 + s2 and at most (dA + dB + s1 + s2) / 2, so
///   within L - t where s1 + s2 <= L - t - F, or where (S + s1 + s2) / 2 <=
///   L - t.
/// - Else the row and the nearer may move no further apart.
///
/// Each slack is the floor, in whole nm, of the float computed from the
/// limit, the tolerance and the tap distances in that order ([`left`]),
/// and none where that is less than none.
pub fn holds(held: &[Held]) -> Result<Vec<Hold>> {
    let mut found = Vec::new();
    for h in held {
        if h.alone.len() != h.sides.len() {
            return Err(Error::value(if h.alone.len() < h.sides.len() {
                "zip() argument 2 is longer than argument 1"
            } else {
                "zip() argument 2 is shorter than argument 1"
            }));
        }
        // The least (distance, side), as Python's `min` of tuples, with
        // its measure.
        let mut best: Option<(&Furthest, usize)> = None;
        for (f, &j) in h.alone.iter().zip(&h.sides) {
            let d = f.distance;
            let less = match best {
                None => true,
                Some((b, bj)) => {
                    if d == b.distance {
                        j < bj
                    } else {
                        d < b.distance
                    }
                }
            };
            if less {
                best = Some((f, j));
            }
        }
        let (near, j) = best.ok_or_else(|| Error::value("min() iterable argument is empty"))?;
        let (lower, upper) = (h.row.min(j), h.row.max(j));
        let limit = h.limit as f64;
        if near.distance <= limit {
            found.push(Hold {
                row: h.row,
                lower,
                upper,
                slack: left(limit - near.tolerance - near.distance)?,
                taps: vec![j],
                limit: h.limit,
            });
        } else if let Some(both) = h.both {
            let [below, above] = h.sides[..] else {
                return Err(Error::value(if h.sides.len() > 2 {
                    "too many values to unpack (expected 2)".to_string()
                } else {
                    format!(
                        "not enough values to unpack (expected 2, got {})",
                        h.sides.len()
                    )
                }));
            };
            let mut slack = left(limit - both.tolerance - both.distance)?;
            // The sum's reach keeps the two's furthest point, measured
            // again as `both` is, within the limit, so it leaves out
            // `both`'s tolerance, not the sum's.
            if let Some(summed) = h.summed
                && summed.distance.is_finite()
            {
                slack = slack.max(left(2.0 * (limit - both.tolerance) - summed.distance)?);
            }
            found.push(Hold {
                row: h.row,
                lower: below,
                upper: above,
                slack,
                taps: h.sides.clone(),
                limit: h.limit,
            });
        } else {
            found.push(Hold {
                row: h.row,
                lower,
                upper,
                slack: 0,
                taps: vec![j],
                limit: h.limit,
            });
        }
    }
    Ok(found)
}

/// A step of a transistor row's latch-up limit ([`limits`]): what the
/// rules allow at it (`limit`, nm), the spaces from an n-well that it needs
/// beyond the rows' as measured (`needs`, (reach, space) pairs, none for
/// the first), and what holds the row there as the rows move apart
/// (`hold`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Step {
    pub limit: i64,
    pub needs: Vec<(i64, i64)>,
    pub hold: Hold,
}

/// Transistor row `row`'s steps of its latch-up limit as the rows move
/// apart, from the least limit up.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Limits {
    pub row: usize,
    pub steps: Vec<Step>,
}

/// Each transistor row's steps of its latch-up limit as the rows move
/// apart from `placed` (`Tech::tap_limits`), measured in `drawn`, the
/// rows' [`drawing`], as [`check_distances`] measures them; `held`,
/// [`check_distances`]'s of the same rows as placed, lends its measures
/// where given: at each step, the tap rows that [`holds`] gives at its
/// limit, from the nearer of the nearest tap rows either side alone, else
/// both together, a step at which none holds the row left out
/// (decisions/rows.md, "As a lowering spreads the rows, ..."). It refuses
/// no row, as [`check_distances`] refuses the rows as placed.
pub fn limits(
    tech: &Tech,
    rows: &[Row],
    placed: &[mos::Row],
    drawn: &Drawing,
    breaks: &BTreeSet<usize>,
    held: &[Held],
) -> Result<Vec<Limits>> {
    limits_by(
        tech,
        rows,
        placed,
        breaks,
        held,
        &mut Alone::new(drawn, placed),
    )
}

/// [`limits`], measured by `alone`.
fn limits_by(
    tech: &Tech,
    rows: &[Row],
    placed: &[mos::Row],
    breaks: &BTreeSet<usize>,
    held: &[Held],
    alone: &mut Alone<'_>,
) -> Result<Vec<Limits>> {
    let spaces = Distances::new(alone.drawn.clone());
    let mut found = Vec::new();
    for (i, row) in rows.iter().enumerate() {
        let Row::Mos(row) = row else { continue };
        let active = placed.get(i).ok_or_else(out_of_range)?.active;
        let first = row.groups.first().ok_or_else(out_of_range)?;
        let steps = tech
            .tap_limits(&first.device_class, &mut |within| {
                spaces.well_space(&active, within)
            })
            .map_err(tapped)?;
        // The last of `held` of the row, as Python's dict of them by row.
        let lent = held.iter().rev().find(|h| h.row == i).cloned();
        let measured = match lent {
            Some(h) => Some(h),
            None => {
                let bulk = row.bulk().ok_or_else(out_of_range)?;
                measured(rows, placed, i, bulk, breaks, alone)?
            }
        };
        let Some(measured) = measured else { continue };
        let (sides, each) = (&measured.sides, &measured.alone);
        let (mut both, mut summed) = (measured.both, measured.summed);
        let closest = each
            .iter()
            .map(|f| f.distance)
            .fold(f64::INFINITY, f64::min);
        let lowest = steps.first().ok_or_else(out_of_range)?.0;
        if both.is_none() && sides.len() == 2 && closest > lowest as f64 {
            both = Some(alone.furthest(i, sides));
        }
        let highest = steps.last().ok_or_else(out_of_range)?.0;
        if summed.is_none()
            && let Some(b) = both
            && b.distance <= highest as f64
        {
            let split = sides.len().min(1);
            summed = Some(alone.widest_sum(&sides[..split], &sides[split..], &active)?);
        }
        found.push(Limits {
            row: i,
            steps: self::steps(i, &steps, sides, each, both, summed)?,
        });
    }
    Ok(found)
}

/// Transistor row `i`'s nearest tap rows that reach it below and above it,
/// and its furthest point's distance from each alone (`Held`), but from
/// both together, for [`limits`]; None where none reaches it.
fn measured(
    rows: &[Row],
    placed: &[mos::Row],
    i: usize,
    bulk: &str,
    breaks: &BTreeSet<usize>,
    alone: &mut Alone<'_>,
) -> Result<Option<Held>> {
    let sides = sides(rows, placed, i, bulk, breaks)?;
    if sides.is_empty() {
        return Ok(None);
    }
    let each: Vec<Furthest> = sides.iter().map(|&j| alone.furthest(i, &[j])).collect();
    let actual = each[0];
    Ok(Some(Held {
        row: i,
        limit: 0,
        sides,
        alone: each,
        both: None,
        summed: None,
        actual,
    }))
}

/// A step of a limit, as `Tech::tap_limits` gives it: the distance, and the
/// spaces from an n-well that it needs.
pub type TapStep = (i64, Vec<(i64, i64)>);

/// Row `i`'s `steps`, each with the tap rows that hold it at its limit
/// ([`holds`]), from the measures of [`limits`]: the nearer of `sides`
/// alone, else both together; a step at which neither holds it left out.
pub fn steps(
    i: usize,
    steps: &[TapStep],
    sides: &[usize],
    each: &[Furthest],
    both: Option<Furthest>,
    summed: Option<Furthest>,
) -> Result<Vec<Step>> {
    let mut found = Vec::new();
    let closest = each.iter().map(|f| f.distance).reduce(f64::min);
    for (limit, needs) in steps {
        let at = *limit as f64;
        let together = both.filter(|b| b.distance <= at);
        let closest = closest.ok_or_else(|| Error::value("min() iterable argument is empty"))?;
        if closest > at && together.is_none() {
            continue;
        }
        let joint = if together.is_some() { summed } else { None };
        let out_of_range =
            || Error::Devices(devices::Error::Index("tuple index out of range".into()));
        let held = Held {
            row: i,
            limit: *limit,
            sides: sides.to_vec(),
            alone: each.to_vec(),
            both: together,
            summed: joint,
            actual: *each.first().ok_or_else(out_of_range)?,
        };
        let hold = holds(&[held])?.pop().expect("a hold for a row");
        found.push(Step {
            limit: *limit,
            needs: needs.clone(),
            hold,
        });
    }
    Ok(found)
}

#[cfg(test)]
#[path = "taps_tests.rs"]
mod tests;
