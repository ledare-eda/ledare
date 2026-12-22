// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! A frame's rows stacked: every row as drawn, bottom up, where the gaps and
//! the rules between the rows put it, the meets between rows of cells
//! checked there, and each gap's least.

use devices::mos;
use placed::{Apart, Gap};
use python_format::{format_g, true_divide};
use tech::Tech;

use super::drawn_rows::DrawnRows;
use super::fill::fill_groups;
use super::meets::{MetPins, joined, met_pins, touching};
use super::mixed::{MixedPlan, plan_mixed};
use super::prepare::PreparedFrame;
use super::reaches::cells_of;
use super::tap_rows::ColumnsByRing;
use super::{Given, Native, Placing, raised};
use crate::Result;
use crate::stacking::{self, Stacked};

/// A frame's rows stacked, bottom up.
pub(super) struct StackedRows<'p> {
    /// Each row in its own coordinates.
    pub(super) built: Vec<Stacked>,
    /// Each row where it stands.
    pub(super) placed: Vec<Stacked>,
    /// The rows of transistors and taps among `placed`.
    pub(super) cells: Vec<mos::Row>,
    /// How far up each row moved.
    pub(super) offsets: Vec<i64>,
    /// Of each gap, whether its two rows of cells abut across it.
    abutted: Vec<bool>,
    /// Each passive row's `exclude_fill`: two of one, whose fill exclusions
    /// the layout merges, keep no space between them.
    pub(super) groups: Vec<Option<usize>>,
    /// The guard rings' columns.
    pub(super) columns: ColumnsByRing,
    /// A mixed frame's bands and bounds, planned before its rows are stacked
    /// with them (proposals/done/mosfet_classes.md, "Step 6 design").
    pub(super) plan: Option<MixedPlan<'p>>,
}

/// The frame's rows stacked at its gaps, `drawn` its rows of transistors and
/// taps, refused where its meets' pins or their metal don't join there.
pub(super) fn stack<'p>(
    given: &Given<'_>,
    prepared: &'p PreparedFrame<'_>,
    drawn: DrawnRows,
) -> Placing<StackedRows<'p>> {
    let tech = given.tech;
    let columns = drawn.columns;
    // Of each row of cells, the pins of it that each meet joins, by the
    // meet's index, whose metal keeps no space from the other row's.
    let met_pins = met_pins(prepared.meets, &prepared.pairs, &prepared.instance_rows);
    let built = built_rows(tech, prepared, &met_pins, drawn.rows)?;
    let gaps: Vec<i64> = prepared.actual.iter().rev().copied().collect();
    // Two rows of cells abut, edge to edge, only across a gap that a
    // statement pins at 0, which no lowering widens.
    let pinned: Vec<bool> = (prepared.stated.iter().rev())
        .map(|g| *g == Gap::Pinned(0))
        .collect();
    let groups = fill_groups(given, prepared.rows);
    let plan = match &prepared.mixed {
        Some(m) => Some(plan_mixed(
            given,
            m,
            &prepared.cells,
            &built,
            &gaps,
            &columns,
        )?),
        None => None,
    };
    let (offsets, abutted) = match &plan {
        Some(p) => (
            stacking::native_offsets_mixed(tech, given.least, &built, &gaps, &p.stacking)?,
            vec![false; built.len().saturating_sub(1)],
        ),
        None => {
            stacking::native_offsets_abutting(tech, given.least, &built, &gaps, &pinned, &groups)?
        }
    };
    let placed: Vec<Stacked> = built
        .iter()
        .zip(&offsets)
        .map(|(r, &dy)| raised(r, dy))
        .collect();
    touching(given, prepared, &met_pins, &offsets)?;
    joined(given, prepared, &offsets)?;
    let (cells, _, _) = cells_of(&placed, &offsets);
    Ok(StackedRows {
        built,
        placed,
        cells,
        offsets,
        abutted,
        groups,
        columns,
        plan,
    })
}

/// The frame's rows as drawn, bottom up, as the stacking reads them: its
/// passive rows' drawings, its rows of cells, each with its pins of
/// `met_pins`, and `cell_rows`, its rows of transistors and taps, in turn.
fn built_rows(
    tech: &Tech,
    prepared: &PreparedFrame<'_>,
    met_pins: &[MetPins],
    cell_rows: Vec<mos::Row>,
) -> Result<Vec<Stacked>> {
    let mut stacked_cells: Vec<(String, Stacked)> =
        Vec::with_capacity(prepared.instance_rows.len());
    for (r, pins) in prepared.instance_rows.iter().zip(met_pins) {
        let found = r.drawn.stacked(tech, pins)?;
        stacked_cells.push((r.name.clone(), Stacked::Cells(found)));
    }
    let mut cell_rows = cell_rows.into_iter();
    let mut built: Vec<Stacked> = Vec::with_capacity(prepared.rows.len());
    for r in prepared.rows.iter().rev() {
        built.push(if r.passives().is_some() {
            Stacked::Drawing(prepared.drawing(&r.name()).clone())
        } else if let Native::Instances(_) = r {
            let name = r.name();
            stacked_cells
                .iter()
                .find(|(n, _)| *n == name)
                .map(|(_, d)| d.clone())
                .expect("a row of cells as placed")
        } else {
            Stacked::Row(cell_rows.next().expect("a row as built"))
        });
    }
    Ok(built)
}

impl StackedRows<'_> {
    /// Each gap's least, bottom up, and the bounds that the gaps' leasts
    /// don't hold (`Placement::beyond`), each by its rows' names: a mixed
    /// frame's, which hold whatever the gaps stated; any other frame's as
    /// `stacking::least_apart` gives them.
    pub(super) fn leasts(
        &self,
        given: &Given<'_>,
        prepared: &PreparedFrame<'_>,
    ) -> Result<(Vec<i64>, Vec<Apart>)> {
        let tech = given.tech;
        if let Some(p) = &self.plan {
            let (leasts, given_bounds) =
                stacking::least_mixed(tech, given.least, &self.built, &p.stacking)?;
            let beyond: Vec<Apart> = given_bounds
                .into_iter()
                .map(|k| {
                    let (b, reason) = &p.stacking.beyond[k];
                    Apart {
                        lower: p.names[b.lower].clone(),
                        upper: p.names[b.upper].clone(),
                        least: b.least,
                        reason: reason.clone(),
                    }
                })
                .collect();
            return Ok((leasts, beyond));
        }
        let (leasts, bounds) = stacking::least_apart(
            tech,
            given.least,
            &self.built,
            &self.offsets,
            &self.abutted,
            &self.groups,
            &prepared.stated.iter().rev().cloned().collect::<Vec<Gap>>(),
        )?;
        // `built` is bottom up, `rows` top down.
        let rows = prepared.rows;
        let beyond: Vec<Apart> = bounds
            .into_iter()
            .map(|b| {
                let (lower, upper) = (
                    rows[rows.len() - 1 - b.lower].name(),
                    rows[rows.len() - 1 - b.upper].name(),
                );
                let reason = format!(
                    "row {upper} at least {} um above row {lower}: the rules that a passive row \
                     keeps beyond its neighbour",
                    format_g(true_divide(b.least, 1000))
                );
                Apart {
                    lower,
                    upper,
                    least: b.least,
                    reason,
                }
            })
            .collect();
        Ok((leasts, beyond))
    }
}
