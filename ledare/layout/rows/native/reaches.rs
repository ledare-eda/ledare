// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The latch-up reaches between a frame's rows and their limits' steps,
//! measured with every gap at its least.

use std::collections::BTreeSet;

use devices::{Rect, mos};
use placed::{Apart, Reach, StepReach, Stepped};
use python_format::{format_g, true_divide};
use tech::Tech;

use super::mixed::{least_measured_mixed, mixed_wells};
use super::prepare::PreparedFrame;
use super::stacked::StackedRows;
use super::{Given, TapDistance, cell_name, raised};
use crate::Result;
use crate::planning;
use crate::stacking::{self, Setter, Stacked};
use crate::taps::{self as row_taps, Held, Hold, Limits};

/// The latch-up distances between the rows, bottom up as `offsets` and
/// `names` are, the offsets with every gap at its least (native.py's
/// `_reaches`).
fn reaches_of(tech: &Tech, held: &[Hold], offsets: &[i64], names: &[String]) -> Vec<Reach> {
    held.iter()
        .map(|hold| {
            let taps: Vec<&str> = hold.taps.iter().map(|&j| names[j].as_str()).collect();
            let rows = if hold.taps.len() == 1 {
                "tap row"
            } else {
                "tap rows"
            };
            let (lower, upper) = (&names[hold.lower], &names[hold.upper]);
            Reach {
                lower: lower.clone(),
                upper: upper.clone(),
                most: offsets[hold.upper] - offsets[hold.lower] + hold.slack,
                reason: format!(
                    "row {} within {}'s latch-up distance, {} um, of {rows} {}: {lower} and \
                     {upper} at most {} um further apart than at their least",
                    names[hold.row],
                    tech.name(),
                    format_g(true_divide(hold.limit, 1000)),
                    taps.join(" and "),
                    format_g(true_divide(hold.slack, 1000)),
                ),
            }
        })
        .collect()
}

/// The least whole y at which `dx * dx + dy * dy` reaches `square`: the
/// integer square root, rounded up.
fn ceil_sqrt(square: i128) -> i128 {
    if square <= 0 {
        return 0;
    }
    // Newton's method from above, on whole numbers.
    let mut x = (square as f64).sqrt() as i128 + 2;
    loop {
        let y = (x + square / x) / 2;
        if y >= x {
            break;
        }
        x = y;
    }
    while x * x > square {
        x -= 1;
    }
    while (x + 1) * (x + 1) <= square {
        x += 1;
    }
    x + i128::from(x * x < square)
}

/// A well as the steps read it: its rectangle, and its bottom's and its
/// top's rows, by their index among the rows of transistors and taps, and
/// where they stand with those rows as placed.
type Well = (Rect, (usize, i64), (usize, i64));

/// What a step's `needs` ask of transistor row `i`, the rows `cells` at
/// their least (native.py's `_apart`); None where the rows' order keeps the
/// two from moving apart.
fn apart_of(
    i: usize,
    needs: &[(i64, i64)],
    cells: &[mos::Row],
    at: &[i64],
    wells: &[Well],
    names: &[String],
) -> Result<Option<Vec<Apart>>> {
    let mut found = Vec::new();
    for &(within, space) in needs {
        let window = cells[i].active.grown(within, within)?;
        for (k, n) in cells.iter().enumerate() {
            let a = n.active;
            if n.kind != "nmos" || a.squared_distance(&window).is_none_or(|d| d > 0) {
                continue;
            }
            let square = i128::from(space) * i128::from(space);
            for &(w, (lo, low_y), (hi, high_y)) in wells {
                if a.squared_distance(&w).is_none_or(|d| d as i128 >= square) {
                    continue;
                }
                let dx = i128::from(0.max(w.x0 - a.x1).max(a.x0 - w.x1));
                let need = ceil_sqrt(square - dx * dx) as i64;
                let why = format!(
                    "row {} at {} um of n-diffusion from an n-well: {}'s and the well",
                    names[i],
                    format_g(true_divide(space, 1000)),
                    names[k]
                );
                if lo > k {
                    let least = (a.y1 - at[k]) + need - (low_y - at[lo]);
                    found.push(Apart {
                        lower: names[k].clone(),
                        upper: names[lo].clone(),
                        least,
                        reason: why,
                    });
                } else if hi < k {
                    let least = (high_y - at[hi]) + need - (a.y0 - at[k]);
                    found.push(Apart {
                        lower: names[hi].clone(),
                        upper: names[k].clone(),
                        least,
                        reason: why,
                    });
                } else {
                    return Ok(None);
                }
            }
        }
    }
    Ok(Some(found))
}

/// What every one of transistor row `row`'s `steps` holds (native.py's
/// `_every_step`).
fn every_step(row: &Limits, steps: &[StepReach], at: &[i64], names: &[String]) -> Vec<Reach> {
    let index = |name: &str| names.iter().position(|n| n == name).expect("a row");
    let lower = steps
        .iter()
        .map(|s| index(&s.reach.lower))
        .max()
        .expect("a step");
    let upper = steps
        .iter()
        .map(|s| index(&s.reach.upper))
        .min()
        .expect("a step");
    if lower >= upper {
        return Vec::new();
    }
    let slack = steps
        .iter()
        .map(|s| s.reach.most - (at[index(&s.reach.upper)] - at[index(&s.reach.lower)]))
        .max()
        .expect("a step");
    vec![Reach {
        lower: names[lower].clone(),
        upper: names[upper].clone(),
        most: at[upper] - at[lower] + slack,
        reason: format!(
            "row {} within its latch-up distance at every step of it: {} and {} at most {} \
             um further apart than at their least",
            names[row.row],
            names[lower],
            names[upper],
            format_g(true_divide(slack, 1000))
        ),
    }]
}

/// The rows' latch-up reaches and their limits' steps, measured with every
/// gap at its least.
pub(super) type Measures = (Vec<Reach>, Vec<Stepped>);

/// The rows' measures with every gap at its least ([`least_limits`]), by a
/// digest of what the rows are placed of but their gaps ([`least_key`]): so
/// that the same rows placed again, as a lowering and its snapshots place
/// them, are measured once, and rows drawn otherwise anew. The latest 256 are kept,
/// more than a layout measures, the oldest dropped first.
static MEASURED: std::sync::Mutex<Vec<((u64, u64), Measures)>> = std::sync::Mutex::new(Vec::new());

const KEPT: usize = 256;

/// How often the rows were measured with every gap at its least, which the
/// tests count.
#[cfg(test)]
pub(crate) static MEASURES: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);

/// A digest of what goes into it, two of SipHash's of fixed keys, which
/// every run computes alike.
pub struct Digest(std::hash::DefaultHasher, std::hash::DefaultHasher);

impl Digest {
    pub fn new() -> Digest {
        use std::hash::Hasher;
        let mut second = std::hash::DefaultHasher::new();
        second.write_u8(1);
        Digest(std::hash::DefaultHasher::new(), second)
    }

    pub fn write(&mut self, bytes: &[u8]) {
        use std::hash::Hasher;
        self.0.write(bytes);
        self.1.write(bytes);
    }

    pub fn finish(&self) -> (u64, u64) {
        use std::hash::Hasher;
        (self.0.finish(), self.1.finish())
    }
}

impl Default for Digest {
    fn default() -> Self {
        Digest::new()
    }
}

/// A digest of what [`least_measured`] reads of the rows of frame
/// `index`: what the rows are placed of but their gaps (`Given::rows`).
fn least_key(given: &Given<'_>, index: usize) -> (u64, u64) {
    let mut digest = Digest::new();
    digest.write(&given.rows.0.to_le_bytes());
    digest.write(&given.rows.1.to_le_bytes());
    digest.write(&index.to_le_bytes());
    digest.finish()
}

/// The rows' measures with every gap at its least
/// ([`least_measured`]'s), the rows of frame `index` measured before not
/// measured again ([`MEASURED`]); native.py's `_least_limits`.
#[allow(clippy::too_many_arguments)]
fn least_limits(
    given: &Given<'_>,
    index: usize,
    planned: &[planning::Row],
    built: &[Stacked],
    groups: &[Option<usize>],
    rising: &BTreeSet<usize>,
    names: &[String],
    offsets: &[i64],
    held: &[Held],
) -> Result<Measures> {
    let key = least_key(given, index);
    let measured = || {
        MEASURED
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
    };
    if let Some((_, found)) = measured().iter().find(|(k, _)| *k == key) {
        return Ok(found.clone());
    }
    #[cfg(test)]
    MEASURES.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let found = least_measured(given, planned, built, groups, rising, names, offsets, held)?;
    let mut kept = measured();
    if !kept.iter().any(|(k, _)| *k == key) {
        if kept.len() >= KEPT {
            kept.remove(0);
        }
        kept.push((key, found.clone()));
    }
    Ok(found)
}

/// The latch-up reaches of the rows `built` (bottom up, `names` theirs)
/// and their limits' steps, measured with every gap at its least, as the
/// placement places them with no gap stated, two passive rows of one
/// `exclude_fill` (`groups`, each row's, bottom up) with no space between
/// their fill exclusions (native.py's `_least_measured`); where the rows
/// stand at their least already (`offsets`), `held`'s measures are lent.
#[allow(clippy::too_many_arguments)]
fn least_measured(
    given: &Given<'_>,
    planned: &[planning::Row],
    built: &[Stacked],
    groups: &[Option<usize>],
    rising: &BTreeSet<usize>,
    names: &[String],
    offsets: &[i64],
    held: &[Held],
) -> Result<Measures> {
    let tech = given.tech;
    let zeros = vec![0; built.len().saturating_sub(1)];
    let least = stacking::native_offsets_abutting(tech, given.least, built, &zeros, &[], groups)?.0;
    let placed: Vec<Stacked> = built
        .iter()
        .zip(&least)
        .map(|(r, &dy)| raised(r, dy))
        .collect();
    let wells = stacking::wells(tech, &placed)?;
    let drawing = row_taps::drawing(tech, &placed)?;
    measures_at(
        tech,
        planned,
        &placed,
        &least,
        wells,
        &[],
        &drawing,
        rising,
        names,
        offsets,
        held,
    )
}

/// [`least_measured`]'s measures of the rows `placed` (bottom up) at their
/// least, `least`, their wells `wells`, each edge by a row, of a ring around
/// a ring's annulus by that ring's tap rows, `seconds` (bottom up, each its
/// bottom and its top), and `drawing` what the tap distance reads of them.
#[allow(clippy::too_many_arguments)]
pub(super) fn measures_at(
    tech: &Tech,
    planned: &[planning::Row],
    placed: &[Stacked],
    least: &[i64],
    wells: Vec<stacking::Edged>,
    seconds: &[(usize, usize)],
    drawing: &::taps::Drawing,
    rising: &BTreeSet<usize>,
    names: &[String],
    offsets: &[i64],
    held: &[Held],
) -> Result<Measures> {
    let (cells, at, cell_of) = cells_of(placed, least);
    let wells: Vec<Well> = wells
        .into_iter()
        .map(|(s, (low, high))| {
            let of = |e: stacking::Edge| {
                let j = match e.row {
                    Setter::Placed(j) => j,
                    Setter::Second(k, end) => {
                        if end == 0 {
                            seconds[k].0
                        } else {
                            seconds[k].1
                        }
                    }
                    Setter::Column(..) => unreachable!("a well's edge is a row's"),
                };
                (cell_of[j].expect("a row of a well"), e.y)
            };
            (s.rect, of(low), of(high))
        })
        .collect();
    let lent: &[Held] = if offsets == least { held } else { &[] };
    let mut reaches = Vec::new();
    let mut stepped = Vec::new();
    for row in row_taps::limits(tech, planned, &cells, drawing, rising, lent)? {
        let mut steps = Vec::new();
        for step in &row.steps {
            if let Some(apart) = apart_of(row.row, &step.needs, &cells, &at, &wells, names)? {
                let mut reach = reaches_of(tech, std::slice::from_ref(&step.hold), &at, names);
                steps.push(StepReach {
                    limit: step.limit,
                    reach: reach.remove(0),
                    apart,
                });
            }
        }
        if steps.len() == 1 && steps[0].apart.is_empty() {
            reaches.push(steps.remove(0).reach);
            continue;
        }
        if !steps.is_empty() {
            reaches.extend(every_step(&row, &steps, &at, names));
        }
        stepped.push(Stepped {
            row: names[row.row].clone(),
            steps,
        });
    }
    Ok((reaches, stepped))
}

/// What a frame's rows of transistors and taps measure of their taps: the
/// latch-up reaches and their limits' steps, with every gap at its least, and
/// each row's tap distance where it stands, by its name.
pub(super) struct Measured {
    pub(super) reaches: Vec<Reach>,
    pub(super) stepped: Vec<Stepped>,
    pub(super) distances: Vec<(String, TapDistance)>,
}

/// The frame's measures, of its rows `stacked`, refused where a row stands
/// further from its taps than the PDK allows.
pub(super) fn measured_rows(
    given: &Given<'_>,
    prepared: &PreparedFrame<'_>,
    stacked: &StackedRows<'_>,
) -> Result<Measured> {
    let tech = given.tech;
    let StackedRows {
        built,
        placed,
        cells: placed_cells,
        offsets,
        columns,
        ..
    } = stacked;
    let PreparedFrame {
        planned,
        cells,
        rising,
        ..
    } = prepared;
    let drawing = match &stacked.plan {
        Some(p) => {
            let (wells, _) = mixed_wells(tech, p, cells, placed, columns)?;
            row_taps::drawing_of(placed, wells.iter().map(|(s, _)| s.rect).collect())?
        }
        None => row_taps::drawing(tech, placed)?,
    };
    let held = row_taps::check_distances(tech, planned, placed_cells, &drawing, rising)?;
    let names: Vec<String> = cells.iter().rev().map(|c| cell_name(c)).collect();
    let (reaches, stepped) = match &stacked.plan {
        Some(p) => least_measured_mixed(
            given, p, planned, built, cells, columns, rising, &names, offsets, &held,
        )?,
        None => least_limits(
            given,
            prepared.index,
            planned,
            built,
            &stacked.groups,
            rising,
            &names,
            offsets,
            &held,
        )?,
    };
    let distances: Vec<(String, TapDistance)> = held
        .iter()
        .map(|h| {
            (
                names[h.row].clone(),
                TapDistance {
                    furthest: h.actual,
                    limit: h.limit,
                    taps: h.sides.iter().map(|&j| names[j].clone()).collect(),
                },
            )
        })
        .collect();
    Ok(Measured {
        reaches,
        stepped,
        distances,
    })
}

/// The rows of transistors and taps of `placed`, their offsets of
/// `offsets`, and by each of `placed` its index among them.
pub(super) fn cells_of(
    placed: &[Stacked],
    offsets: &[i64],
) -> (Vec<mos::Row>, Vec<i64>, Vec<Option<usize>>) {
    let mut cells = Vec::new();
    let mut at = Vec::new();
    let mut of = Vec::new();
    for (r, &dy) in placed.iter().zip(offsets) {
        match r {
            Stacked::Row(r) => {
                of.push(Some(cells.len()));
                cells.push(r.clone());
                at.push(dy);
            }
            Stacked::Drawing(_) | Stacked::Cells(_) => of.push(None),
        }
    }
    (cells, at, of)
}

#[cfg(test)]
#[path = "reaches_tests.rs"]
mod tests;
