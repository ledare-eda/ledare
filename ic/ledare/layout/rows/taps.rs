//! The tap rows that reach a transistor row ([`reaching`]), and the check,
//! once the rows are placed, that each transistor row is within the PDK's
//! latch-up distance of its taps ([`check_distances`]), by the tap
//! distance that the sign-off check holds a finished cell to, the crate
//! `taps` (rows/taps.py, whose docstring says what the rows rely on and
//! what this guarantees); how far apart the rows may move before a row
//! isn't held ([`holds`]), and at each step of its limit ([`limits`]).
//!
//! Every answer is Python's: the tap distance's floats are the crate
//! `taps`'s, which taps.py's are; a slack is the floor of the float that
//! [`holds`] computes from the limit, the tolerance and the distances in
//! the order that rows/taps.py wrote them ([`left`]); and an error is its
//! words.

use std::collections::BTreeSet;

use ::taps::{Distances, Drawing, Furthest, TOLERANCE_NM};
use devices::{Rect, mos};
use python_format::{format_fixed, format_g, true_divide};
use tech::{TapError, Tech};

use crate::checking::in_well;
use crate::declarations::{located, tap_item};
use crate::planning::Row;
use crate::stacking::{self, Stacked};
use crate::{Error, Result};

/// The layers of a row's shapes that [`drawing`], [`check_distances`] and
/// [`limits`] read, of its tap rows, those with a rail, alone: their
/// contacts, nothing else of their shapes, nor of a transistor row's or a
/// passive row's; and [`reaching`] reads none. The extension reads no more
/// of the rows that it gives them.
pub const TAP_LAYERS: [&str; 1] = ["contact"];

/// The tap rows of `bulk` that reach transistor row `i`, by index, bottom
/// up, in the rows as `placed`: in the same well, or outside wells as the
/// row is, with no row of the other kind between them, a well ending below
/// each of `breaks` (rows/taps.py's `reaching`).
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
    let rows: Vec<&mos::Row> = placed
        .iter()
        .filter_map(|r| match r {
            Stacked::Row(r) => Some(r),
            Stacked::Drawing(_) => None,
        })
        .collect();
    Ok(Drawing {
        wells: stacking::wells(tech, placed)?
            .into_iter()
            .map(|(s, _)| s.rect)
            .collect(),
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
/// (`summed`); and `actual`, the nearest of all `sides` together.
///
/// Mirrored: `ic.ledare.layout.rows.taps.Held`.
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
/// nearer alone, or both together where that is nearer (rows/taps.py's
/// `Held.furthest`).
pub fn furthest(held: &Held) -> Result<Furthest> {
    let near = held.alone[nearest(&held.alone)?];
    Ok(match held.both {
        Some(both) if both.distance < near.distance => both,
        _ => near,
    })
}

/// The tap rows whose contacts [`furthest`] measures from: the nearer
/// alone, or both together where neither holds it alone (rows/taps.py's
/// `Held.holding`).
pub fn holding(held: &Held) -> Result<Vec<usize>> {
    let j = nearest(&held.alone)?;
    Ok(match held.both {
        Some(both) if both.distance < held.alone[j].distance => held.sides.clone(),
        _ => vec![held.sides[j]],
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
/// what the rules allow at its space to an n-well (rows/taps.py's
/// `check_distances`). Returns how each transistor row is held, bottom up;
/// a `RowsError` names the first that isn't.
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
///
/// Mirrored: `ic.ledare.layout.rows.taps.Hold`.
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
/// tap distances, in the order that rows/taps.py writes them; Python's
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
/// ([`check_distances`]), as rows/taps.py's `holds` says.
pub fn holds(held: &[Held]) -> Result<Vec<Hold>> {
    let t = TOLERANCE_NM;
    let mut found = Vec::new();
    for h in held {
        if h.alone.len() != h.sides.len() {
            return Err(Error::value(if h.alone.len() < h.sides.len() {
                "zip() argument 2 is longer than argument 1"
            } else {
                "zip() argument 2 is shorter than argument 1"
            }));
        }
        // The least (distance, side), as Python's `min` of tuples.
        let mut best: Option<(f64, usize)> = None;
        for (f, &j) in h.alone.iter().zip(&h.sides) {
            let d = f.distance;
            let less = match best {
                None => true,
                Some((bd, bj)) => {
                    if d == bd {
                        j < bj
                    } else {
                        d < bd
                    }
                }
            };
            if less {
                best = Some((d, j));
            }
        }
        let (far, j) = best.ok_or_else(|| Error::value("min() iterable argument is empty"))?;
        let (lower, upper) = (h.row.min(j), h.row.max(j));
        let limit = h.limit as f64;
        if far <= limit {
            found.push(Hold {
                row: h.row,
                lower,
                upper,
                slack: left(limit - t - far)?,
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
            let mut slack = left(limit - t - both.distance)?;
            if let Some(summed) = h.summed
                && summed.distance.is_finite()
            {
                slack = slack.max(left(2.0 * (limit - t) - summed.distance)?);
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
///
/// Mirrored: `ic.ledare.layout.rows.taps.Step`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Step {
    pub limit: i64,
    pub needs: Vec<(i64, i64)>,
    pub hold: Hold,
}

/// Transistor row `row`'s steps of its latch-up limit as the rows move
/// apart, from the least limit up.
///
/// Mirrored: `ic.ledare.layout.rows.taps.Limits`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Limits {
    pub row: usize,
    pub steps: Vec<Step>,
}

/// Each transistor row's steps of its latch-up limit as the rows move
/// apart from `placed` (`Tech::tap_limits`), measured in `drawn`, the
/// rows' [`drawing`], as [`check_distances`] measures them; `held`,
/// [`check_distances`]'s of the same rows as placed, lends its measures
/// where given (rows/taps.py's `limits`).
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
/// alone, else both together; a step at which neither holds it left out
/// (rows/taps.py's `_steps`).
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
