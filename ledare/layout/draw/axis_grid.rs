// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Whether a subcell's own axis stands on the grid (decisions/routing.md, "A
//! subcell's axis stands on the grid where a gap can put it there, ...").
//!
//! A subcell that is its own image top to bottom about an axis is placed in
//! a frame that may stand level at it with a line of another frame, which,
//! where that line stands on the grid, takes an axis that does. What gives
//! the axis stands on it, a rail or a row that is its own image, or stands
//! either side of it, two rows that are each other's images, whose gaps then
//! move it by half of what they grow by. Where the lowering chooses one of
//! those gaps, its request asks it to stand the axis on the grid
//! ([`request`], the request's `GridAxis`). Where nothing that it chooses
//! moves the axis, the subcell's cell says what put it between two grid
//! points, and what would move it ([`off_grid`], `Geometry.axis_off_grid`),
//! for its placer's refusal to quote.

use std::collections::BTreeSet;

use draw_rows::row_cells::{OwnAxis, RowCell};
use draw_rows::{Drawing, Object};
use expansion_rust_proto::ledare::stick::{AxisHeight, Expanded};
use graph_rust_proto::ledare::routing::correspondence::Axis;
use lowering_rust_proto::ledare::lowering::{GridAxis, RowsMidway};
use placed_rust_proto::ledare::rows::{Rows, gap};
use statements_rust_proto::ledare::statement;

use crate::strips;

/// What sets the height of a subcell's own axis.
#[derive(Clone, Debug, PartialEq)]
enum Setter {
    /// A gap that the lowering chooses, between rows that are each other's
    /// images: what the request asks of it.
    Chosen(GridAxis),
    /// Gaps that the layout pins, any one of which moves the axis, the only
    /// ones that do.
    Pinned(Vec<PinnedGap>),
    /// Gaps that the layout pins and holds equal to each other, or to the one
    /// that the axis halves, which move it together.
    Together(Vec<PinnedGap>),
    /// The rail `row`, its own image, `tall` nm tall.
    Rail { row: String, tall: i64 },
    /// The row of this name, its own image, by the sizes of what it holds.
    Row(String),
    /// The contacts of this one row that it is centred between.
    Contacts(String),
    /// The own axis of the subcell in this row of cells.
    Subcell(String),
    /// A coordinate of the lowering's, which stands on the grid.
    Centre,
    /// The sizes of the rows, no one of which stands on the axis.
    Sizes,
}

/// The gap between the rows `upper` and `lower`, which the layout pins at
/// `nm`, and which stands at `placed`, wider where the rules ask for more.
#[derive(Clone, Debug, PartialEq, Eq)]
struct PinnedGap {
    upper: String,
    lower: String,
    nm: i64,
    placed: i64,
}

/// Two rows that are each other's images about the axis, by their places, the
/// upper first, and twice the height midway between them as placed.
struct Pair {
    upper: usize,
    lower: usize,
    twice: i128,
}

/// What sets the height of the axis that the statements `asked` ask for, which
/// all their sources give: what stands on it, where one says that something
/// does, before the gaps between rows either side of it. None where they ask
/// for no axis, or `rows` hold too little to tell.
fn setter(asked: &[AxisHeight], expanded: &Expanded, rows: &Rows) -> Option<Setter> {
    let mut pairs: Vec<Pair> = Vec::new();
    for axis in asked {
        if let Some(rail) = axis.rails.first() {
            return own_image(rows, place(rows, rail)?);
        }
        if let Some(row) = axis.cells.first() {
            return Some(Setter::Subcell(row.clone()));
        }
        if !axis.correspondence.is_empty() {
            let name = axis.correspondence.as_str();
            let graph = expanded.graph.as_option()?;
            let held = graph.correspondences.iter().find(|c| c.name == name)?;
            if held.free.iter().any(|a| a.as_known() == Some(Axis::Y)) {
                return Some(Setter::Centre);
            }
            let [first, second] = strips::about_windows(name, expanded, rows).ok()?;
            let row_of = |pin: &str| {
                let anchor = rows.anchors.iter().find(|a| a.name == pin)?;
                place(rows, &anchor.row)
            };
            let (one, two) = (row_of(&first.0)?, row_of(&second.0)?);
            if one == two {
                let row = rows.rows.get(one)?.name.clone();
                return Some(Setter::Contacts(row));
            }
            let twice = [&first, &second]
                .iter()
                .map(|(_, rect)| i128::from(rect.y0) + i128::from(rect.y1))
                .sum::<i128>();
            if twice % 2 != 0 {
                // Off every grid, whatever the gaps.
                return Some(Setter::Sizes);
            }
            pairs.push(Pair {
                upper: one.min(two),
                lower: one.max(two),
                twice: twice / 2,
            });
        }
        for image in &axis.images {
            let (upper, lower) = (place(rows, &image.upper)?, place(rows, &image.lower)?);
            if upper == lower {
                return own_image(rows, upper);
            }
            let above = strips::netted(rows, &image.upper).ok()?;
            let below = strips::netted(rows, &image.lower).ok()?;
            pairs.push(Pair {
                upper: upper.min(lower),
                lower: upper.max(lower),
                twice: i128::from(above.y0) + i128::from(below.y1),
            });
        }
    }
    let name = asked
        .first()
        .map(|axis| match axis.correspondence.as_str() {
            "" => axis.statement.as_str(),
            named => named,
        })?;
    midway(name, &pairs, &alike(expanded, rows), rows)
}

/// The place of the row `name` among `rows`, top to bottom.
fn place(rows: &Rows, name: &str) -> Option<usize> {
    rows.rows.iter().position(|row| row.name == name)
}

/// What sets an axis through the middle of the row at `at`, its own image.
fn own_image(rows: &Rows, at: usize) -> Option<Setter> {
    let row = rows.rows.get(at)?;
    let rail = (row.rail.as_option())
        .filter(|_| row.contacts.is_empty())
        .and_then(|rail| rail.shape.as_option()?.rect.as_option());
    Some(match rail {
        Some(rect) => Setter::Rail {
            row: row.name.clone(),
            tall: rect.y1 - rect.y0,
        },
        None => Setter::Row(row.name.clone()),
    })
}

/// The sets of gaps that the expansion's statements hold equal, each gap by
/// the place of the row above it.
fn alike(expanded: &Expanded, rows: &Rows) -> Vec<Vec<usize>> {
    (expanded.statements.iter())
        .filter_map(|statement| match &statement.kind {
            Some(statement::Kind::Alike(alike)) => Some(
                (alike.gaps.iter())
                    .filter_map(|gap| place(rows, &gap.upper))
                    .collect(),
            ),
            _ => None,
        })
        .collect()
}

/// The gap below the row at `k`, where the layout pins it.
fn pinned(rows: &Rows, k: usize) -> Option<PinnedGap> {
    let Some(gap::Gap::Nm(nm)) = rows.stated.get(k)?.gap else {
        return None;
    };
    let (above, below) = (rows.rows.get(k)?, rows.rows.get(k + 1)?);
    Some(PinnedGap {
        upper: above.name.clone(),
        lower: below.name.clone(),
        nm,
        placed: above.envelope.as_option()?.y0 - below.envelope.as_option()?.y1,
    })
}

/// What sets an axis midway between the rows of each of `pairs`, with the
/// gaps of each of `alike` held equal, `name` what states it to the lowering.
///
/// The innermost pair says it, whose gaps the others hold between their rows
/// too. Twice the height midway between two rows is the sum of their heights,
/// which grows by a gap between them as the gap does, and by one below both by
/// twice as much: so whether it is an even number of grid steps, which stands
/// the axis on the grid, turns on the gaps between them, one of a set held
/// equal counted as often as the set has gaps there. A set that counts an even
/// number of times, as the gaps either side of a rail on the axis do, moves
/// the axis by whole steps.
fn midway(name: &str, pairs: &[Pair], alike: &[Vec<usize>], rows: &Rows) -> Option<Setter> {
    let inner = pairs.iter().min_by_key(|pair| pair.lower - pair.upper)?;
    // Pairs about other heights as placed are the lowering's to bring to one,
    // as it widens the gaps held equal to the widest of them, and the drawing's
    // to refuse where it doesn't, naming each height: the innermost alone is
    // asked of then.
    let pairs = if pairs.iter().any(|pair| pair.twice != inner.twice) {
        std::slice::from_ref(inner)
    } else {
        pairs
    };
    // The set of each gap between any two rows: those that it is equal to, a
    // gap of no set in one of its own; those either side of a pair within
    // another, which the one axis of both holds equal; and the pinned gaps
    // either side of the middle that stand as wide, which move nothing between
    // them either.
    let mut set: Vec<usize> = (0..rows.rows.len()).collect();
    let mut join = |one: usize, two: usize| {
        let (kept, gone) = (set[one], set[two]);
        for at in set.iter_mut().filter(|at| **at == gone) {
            *at = kept;
        }
    };
    for gaps in alike {
        for pair in gaps.windows(2) {
            join(pair[0], pair[1]);
        }
    }
    let mut nested: Vec<&Pair> = pairs.iter().collect();
    nested.sort_by_key(|pair| pair.lower - pair.upper);
    for pair in nested.windows(2) {
        let (within, around) = (pair[0], pair[1]);
        if around.upper + 1 == within.upper && within.lower + 1 == around.lower {
            join(around.upper, within.lower);
        }
    }
    for k in inner.upper..inner.lower {
        let image = inner.lower - 1 - (k - inner.upper);
        if let (Some(one), Some(two)) = (pinned(rows, k), pinned(rows, image))
            && one.placed == two.placed
        {
            join(k, image);
        }
    }
    let turning: Vec<usize> = (inner.upper..inner.lower)
        .filter(|&k| {
            let counted = (inner.upper..inner.lower).filter(|&g| set[g] == set[k]);
            counted.count() % 2 == 1
        })
        .collect();
    let held = |k: usize| (0..set.len()).any(|g| set[g] == set[k] && pinned(rows, g).is_some());
    if turning.iter().any(|&k| !held(k)) {
        let midway = |pair: &Pair| {
            let (upper, lower) = (rows.rows.get(pair.upper)?, rows.rows.get(pair.lower)?);
            let offsets = i128::from(upper.offset) + i128::from(lower.offset);
            Some(RowsMidway {
                upper: upper.name.clone(),
                lower: lower.name.clone(),
                twice_nm: i64::try_from(pair.twice - offsets).ok()?,
                ..Default::default()
            })
        };
        return Some(Setter::Chosen(GridAxis {
            name: name.to_string(),
            midway: pairs.iter().map(midway).collect::<Option<_>>()?,
            ..Default::default()
        }));
    }
    if !turning.is_empty() {
        let sets: BTreeSet<usize> = turning.iter().map(|&k| set[k]).collect();
        let within = |s: usize| -> Vec<(usize, PinnedGap)> {
            (0..set.len())
                .filter(|&g| set[g] == s)
                .filter_map(|g| Some((g, pinned(rows, g)?)))
                .collect()
        };
        let mut found: Vec<Vec<(usize, PinnedGap)>> = sets.into_iter().map(within).collect();
        if let [gaps] = &mut found[..] {
            let halved = matches!(&gaps[..], [(g, _)] if 2 * g + 1 == inner.upper + inner.lower);
            let gaps: Vec<PinnedGap> = gaps.drain(..).map(|(_, gap)| gap).collect();
            return Some(if halved {
                Setter::Pinned(gaps)
            } else {
                Setter::Together(gaps)
            });
        }
        // Of each set the first, which the others that it is equal to follow.
        let first = |gaps: Vec<(usize, PinnedGap)>| Some(gaps.into_iter().next()?.1);
        return Some(Setter::Pinned(
            found.into_iter().filter_map(first).collect(),
        ));
    }
    // Every gap has an equal one across the middle, where a row stands.
    let middle = usize::midpoint(inner.upper, inner.lower);
    let across = |k: usize| set[k] == set[inner.lower - 1 - (k - inner.upper)];
    if (inner.upper..inner.lower).all(across) {
        own_image(rows, middle)
    } else {
        Some(Setter::Sizes)
    }
}

/// What the lowering's request asks so that the axis of a subcell of the
/// statements `asked` (`Expanded.top_to_bottom_axes`) stands on `grid`, with
/// its rows as placed, `rows`: none where they ask for no axis, or where no
/// gap that the lowering chooses moves it.
pub fn request(
    asked: &[AxisHeight],
    expanded: &Expanded,
    rows: &Rows,
    grid: i64,
) -> Option<GridAxis> {
    match setter(asked, expanded, rows)? {
        Setter::Chosen(axis) => {
            let whole = axis.midway.iter().all(|rows| rows.twice_nm % grid == 0);
            whole.then_some(axis)
        }
        _ => None,
    }
}

/// Whether `twice`, twice a height in nm, is the height of no point of `grid`.
pub fn is_off(twice: i128, grid: i64) -> bool {
    twice.rem_euclid(2 * i128::from(grid)) != 0
}

/// What stands the axis of a subcell of the statements `asked` between two
/// points of `grid`, and what would move it, in the words of
/// `Geometry.axis_off_grid`: what a refusal says after naming the subcell.
/// `rows` are its rows where they finally stand, and `drawing` holds the
/// subcells that they place.
pub fn off_grid(
    asked: &[AxisHeight],
    expanded: &Expanded,
    rows: &Rows,
    drawing: &Drawing,
    grid: i64,
) -> String {
    match setter(asked, expanded, rows) {
        Some(Setter::Pinned(gaps)) => pinned_words(&gaps, grid),
        Some(Setter::Together(gaps)) => format!(
            "it moves with gaps that its layout holds equal and {} {}: make {} {} nm",
            listed(&gaps, " and "),
            if gaps.len() == 1 { "pins" } else { "pin" },
            if gaps.len() == 1 {
                "that gap"
            } else {
                "each of those gaps"
            },
            gaps.iter()
                .map(|gap| gap.nm.max(gap.placed))
                .max()
                .unwrap_or_default()
                + grid
        ),
        Some(Setter::Rail { row, tall }) if tall % (2 * grid) != 0 => format!(
            "it is the middle of the rail `{row}`, which is {tall} nm tall, an odd number of \
             grid steps: give the rail a `width` of {} nm",
            tall + grid
        ),
        Some(Setter::Row(row)) => format!(
            "it is the middle of the row `{row}`, whose height is set by what the row holds, so \
             no gap moves it: make that a grid step taller or shorter (a device's width, or a \
             cell that the row places), or align the frames at another line"
        ),
        Some(Setter::Contacts(row)) => format!(
            "it is centred on contacts of its row `{row}`, which move together, so no gap moves \
             it: make what the row holds a grid step taller or shorter (a device's width, or a \
             cell that the row places), or align the frames at another line"
        ),
        Some(Setter::Subcell(row)) => {
            let placed = (drawing.rows.row_cells.iter()).find_map(|o| match o {
                Object::RowCell(cell) if cell.row == row => Some(&**cell),
                _ => None,
            });
            match placed {
                Some(RowCell {
                    name,
                    own_axis: OwnAxis::Subcell { off_grid, .. },
                    ..
                }) if !off_grid.is_empty() => {
                    format!("it is the axis of its own subcell `{name}`, where {off_grid}")
                }
                _ => format!("it is the axis of the subcell in its row `{row}`"),
            }
        }
        _ => "its rows' sizes put it there: change the size of one, or a gap that its layout \
              pins between them, by a grid step"
            .to_string(),
    }
}

/// `gap` as its layout states it.
fn stated(gap: &PinnedGap) -> String {
    format!("`exact_gap({}, {}, {})`", gap.upper, gap.lower, gap.nm)
}

/// `gaps` as their layout states them, joined by `by`.
fn listed(gaps: &[PinnedGap], by: &str) -> String {
    gaps.iter().map(stated).collect::<Vec<_>>().join(by)
}

/// What an axis that the pinned `gaps` set, each alone, is said to be set by,
/// and what to write instead.
fn pinned_words(gaps: &[PinnedGap], grid: i64) -> String {
    let [gap] = gaps else {
        let changed: Vec<String> = (gaps.iter())
            .map(|gap| {
                format!(
                    "the gap from `{}` to `{}` {} nm",
                    gap.upper,
                    gap.lower,
                    gap.nm.max(gap.placed) + grid
                )
            })
            .collect();
        return format!(
            "it is midway between two rows whose gaps {} pin in its layout: make {}",
            listed(gaps, " and "),
            changed.join(", or ")
        );
    };
    let PinnedGap {
        upper,
        lower,
        nm,
        placed,
    } = gap;
    if placed > nm {
        return format!(
            "it halves the gap between its rows `{upper}` and `{lower}`, which the rules hold at \
             {placed} nm where its layout's {} asks for less: make that gap {} nm",
            stated(gap),
            placed + grid
        );
    }
    let nearer = if *nm >= grid {
        format!(" or, where the rules allow it, {} nm", nm - grid)
    } else {
        String::new()
    };
    format!(
        "it halves the gap that {} pins in its layout: make that gap {} nm{nearer}",
        stated(gap),
        nm + grid
    )
}

#[cfg(test)]
#[path = "axis_grid_tests.rs"]
mod tests;
