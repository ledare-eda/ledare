// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! A frame's rows of transistors and taps drawn, each in its own
//! coordinates: the regions that the transistors leave without a contact,
//! the rows upright and turned, the tap rows across them, and the guard
//! rings closed.

use std::collections::BTreeSet;

use devices::{Rect, mos};
use tech::Tech;

use super::images::check_transistor_images;
use super::prepare::PreparedFrame;
use super::tap_rows::{ColumnsByRing, ringed, tap_nets, tap_row};
use super::transistor_rows::{named_heads, untaken_room};
use super::{Failure, Given, Placing, cell_name, refused};
use crate::declarations::{CellRow, located};
use crate::planning::{self, MosRow};
use crate::{Error, Result, building, uncontacted};

/// A frame's rows of transistors and taps as drawn, bottom up, its guard
/// rings' tap rows closed around the rings' columns, and those columns.
#[derive(Default)]
pub(super) struct DrawnRows {
    pub(super) rows: Vec<mos::Row>,
    pub(super) columns: ColumnsByRing,
}

/// Set each planned transistor row's regions without a contact, once its
/// groups are planned: by rules 1 to 7, of the series nodes of the block's
/// `circuit` that no tap row takes, then kept where a matched group would
/// stand contacted unalike (rule 8).
pub(super) fn leave_uncontacted(
    circuit: &uncontacted::Circuit,
    prepared: &mut PreparedFrame<'_>,
) -> Placing<()> {
    if prepared.cells.is_empty() {
        return Ok(());
    }
    let series = uncontacted::untapped(&circuit.series, tap_nets(prepared.rows));
    let mut planned = std::mem::take(&mut prepared.planned);
    let views = prepared.views();
    let mut judged: Vec<&mut MosRow> = Vec::new();
    for (k, plan) in planned.iter_mut().enumerate() {
        if let planning::Row::Mos(plan) = plan {
            plan.uncontacted = uncontacted::joins(views[k], plan, &series)?;
            judged.push(plan);
        }
    }
    uncontacted::alike(&mut judged, &circuit.matched)?;
    prepared.planned = planned;
    Ok(())
}

/// The frame's rows of transistors and taps drawn: upright by their views,
/// turned where a row's sources and drains face down, the tap rows across
/// the others and the guard rings closed; and its rows of transistors that
/// a symmetry statement pairs held to be each other's images.
pub(super) fn drawn_rows(given: &Given<'_>, prepared: &PreparedFrame<'_>) -> Placing<DrawnRows> {
    let cells = &prepared.cells;
    if cells.is_empty() {
        return Ok(DrawnRows::default());
    }
    let views = prepared.views();
    let upright = upright_rows(given, prepared, &views)?;
    let turning = building::facing(&prepared.planned, upright.len())?;
    let mut built: Vec<mos::Row> = Vec::with_capacity(upright.len());
    for (row, turn) in upright.into_iter().zip(turning) {
        built.push(if turn { building::turned(&row)? } else { row });
    }
    let (left, right) = tap_span(prepared, &built)?;
    let matched_nets: BTreeSet<String> = built
        .iter()
        .flat_map(|r| {
            r.terminals
                .iter()
                .filter(|t| t.matched)
                .map(|t| t.net.clone())
        })
        .collect();
    let (x0, x1) = (given.tech.snap_down(left)?, given.tech.snap_up(right)?);
    let mut tapped = Vec::with_capacity(built.len());
    for (k, (r, declaration)) in built.iter().zip(cells.iter().rev()).enumerate() {
        tapped.push(match declaration {
            CellRow::Taps(t) => tap_row(
                &Given {
                    tech: views[k],
                    ..*given
                },
                r,
                t,
                x0,
                x1,
                &prepared.rail_widths,
                matched_nets.contains(&r.net),
            )?,
            CellRow::Transistors(_) => r.clone(),
        });
    }
    let (rows, columns) = ringed(
        given,
        cells,
        tapped,
        &prepared.rail_widths,
        &matched_nets,
        prepared.mixed.as_ref(),
    )?;
    check_transistor_images(
        given,
        prepared.rows,
        &prepared.images,
        cells,
        &rows,
        &prepared.what,
    )?;
    Ok(DrawnRows { rows, columns })
}

/// Each row upright, bottom up, by its view of `views`, a head that a
/// statement of single cuts names with one cut; refused where a contact
/// that no wire, rail or strap takes lacks room among the whole row's metal.
fn upright_rows(
    given: &Given<'_>,
    prepared: &PreparedFrame<'_>,
    views: &[&Tech],
) -> Placing<Vec<mos::Row>> {
    let planned = &prepared.planned;
    let widths: Vec<building::Widths> = planned
        .iter()
        .filter_map(|r| match r {
            planning::Row::Mos(r) => Some(building::Widths::of(r)),
            planning::Row::Tap(_) => None,
        })
        .collect();
    // Each planned row's untaken nets, by its name, as the plans and the
    // declarations stand in reverse.
    let declared: Vec<&CellRow> = prepared.cells.iter().rev().copied().collect();
    let names: Vec<String> = declared.iter().map(|c| cell_name(c)).collect();
    let untaken: Vec<Vec<String>> = names
        .iter()
        .map(|name| given.untaken.get(name).cloned().unwrap_or_default())
        .collect();
    let mut upright =
        building::upright_by(views, given.least, planned, given.single, &widths, &untaken)?;
    // The heads that the statements of single cuts name by their pins,
    // each row that has one drawn again with them one cut.
    let heads = named_heads(
        &upright,
        planned,
        &names,
        given.single_at,
        given.single,
        |k, words| Failure::Error(Error::Rows(after_source(declared[k], &words))),
    )?;
    let mut transistor_rows = 0;
    for (k, plan) in planned.iter().enumerate() {
        let planning::Row::Mos(plan) = plan else {
            continue;
        };
        let row_widths = &widths[transistor_rows];
        transistor_rows += 1;
        if heads[k].is_empty() {
            continue;
        }
        let nets = untaken.get(k).map_or(&[][..], Vec::as_slice);
        upright[k] = building::build_mos_with(
            views[k],
            given.least,
            plan,
            given.single,
            row_widths,
            nets,
            &heads[k],
        )?;
    }
    for (k, (built, nets)) in upright.iter().zip(&untaken).enumerate() {
        let room = untaken_room(views[k], given.least, built, nets, &names[k], given.script)?;
        if let Some(words) = room {
            return refused(after_source(declared[k], &words));
        }
    }
    Ok(upright)
}

/// `words` of `row`, after its source and its code.
fn after_source(row: &CellRow, words: &str) -> String {
    let source = match row {
        CellRow::Taps(t) => &t.source,
        CellRow::Transistors(t) => &t.source,
    };
    located(source, &format!("{}: {words}", row.code()))
}

/// From where to where across the tap rows reach, of the frame's rows of
/// transistors and taps as `built`: they span the rows of transistors, or in
/// a frame with none, each tap a substrate tie, the rows of cells, or where
/// there are none, the passive rows, on the frame's axis: as far either side
/// of it as their farther edge, as a passive row stands centred by its own
/// figures, not by its box (an empty place, a capacitor's cuts beside its
/// top plates).
fn tap_span(prepared: &PreparedFrame<'_>, built: &[mos::Row]) -> Result<(i64, i64)> {
    let transistors: Vec<&mos::Row> = built.iter().filter(|r| r.rail.is_none()).collect();
    let (span, centred): (Vec<Rect>, bool) = if !transistors.is_empty() {
        (Vec::new(), false)
    } else if !prepared.instance_rows.is_empty() {
        (
            prepared
                .instance_rows
                .iter()
                .map(|r| r.drawn.bbox())
                .collect::<Result<_>>()?,
            false,
        )
    } else {
        (
            prepared
                .drawings
                .iter()
                .map(|(_, d)| d.bbox())
                .collect::<std::result::Result<_, devices::Error>>()?,
            true,
        )
    };
    if span.is_empty() {
        let only: Vec<&mos::Row> = if transistors.is_empty() {
            built.iter().collect()
        } else {
            transistors
        };
        return Ok((
            crate::least(only.iter().map(|r| r.extent().x0))?,
            crate::most(only.iter().map(|r| r.extent().x1))?,
        ));
    }
    let (left, right) = (
        crate::least(span.iter().map(|r| r.x0))?,
        crate::most(span.iter().map(|r| r.x1))?,
    );
    if centred {
        let half = right.max(-left);
        Ok((-half, half))
    } else {
        Ok((left, right))
    }
}
