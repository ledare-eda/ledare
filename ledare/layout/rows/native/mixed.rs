// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! A frame whose rows stand under two sets of MOSFET markers or more
//! (proposals/done/mosfet_classes.md, "Step 6 design"): each row's view, its
//! wells, its plan of bands and bounds before its rows are stacked, its
//! latch-up measures and its bands where they stand.

use std::collections::BTreeSet;

use devices::{Rect, Shape, mos};
use placed::{Apart, Edges};
use tech::{LeastRows, Tech};

use super::reaches::{Measures, measures_at};
use super::tap_rows::ring_taps;
use super::{ByShape, Failure, Given, Placing, cell_name, raised, refused};
use crate::checking::{self, Devices};
use crate::declarations::CellRow;
use crate::planning;
use crate::stacking::{self, Second, Setter, Stacked};
use crate::taps::{self as row_taps, Held};
use crate::{Error, Result, rings, runs};

/// What native placement reads of a mixed frame's rows of transistors and
/// taps, `cells`, top down (proposals/done/mosfet_classes.md, "Step 6 design"):
/// each one's MOSFET markers, sorted (`checking::row_markers`); each
/// distinct set of markers' view, in the order of their first rows; each
/// row's view, by its index among those; and each row's connected n-well,
/// None outside wells (`checking::connected_wells`).
#[derive(Clone)]
pub(super) struct MixedFrame {
    pub(super) markers: Vec<Vec<String>>,
    views: Vec<Tech>,
    view_of: Vec<usize>,
    pub(super) wells: Vec<Option<usize>>,
}

impl MixedFrame {
    /// Of the rows of `cells`, top down, their markers and views, where they
    /// stand under two sets of markers or more; None otherwise.
    pub(super) fn of(
        tech: &Tech,
        cells: &[CellRow],
        devices: &Devices,
        breaks: &BTreeSet<usize>,
    ) -> Result<Option<MixedFrame>> {
        let markers = checking::row_markers(tech, cells, devices, breaks);
        let distinct: BTreeSet<&Vec<String>> = markers.iter().collect();
        if distinct.len() < 2 {
            return Ok(None);
        }
        let mut sets: Vec<Vec<String>> = Vec::new();
        let mut view_of = Vec::with_capacity(markers.len());
        for m in &markers {
            let at = match sets.iter().position(|s| s == m) {
                Some(at) => at,
                None => {
                    sets.push(m.clone());
                    sets.len() - 1
                }
            };
            view_of.push(at);
        }
        let views = sets
            .iter()
            .map(|m| tech.under(m.iter().map(String::as_str)))
            .collect::<std::result::Result<Vec<_>, _>>()?;
        let kinds = checking::kinds(cells, devices);
        let wells = checking::connected_wells(cells, &kinds, breaks);
        Ok(Some(MixedFrame {
            markers,
            views,
            view_of,
            wells,
        }))
    }

    /// The view of the row at `k` among `cells`, top down.
    pub(super) fn view(&self, k: usize) -> &Tech {
        &self.views[self.view_of[k]]
    }

    /// The views of the rows of the connected well of the row at `k`, top
    /// down, each once: none outside wells.
    pub(super) fn well_views(&self, k: usize) -> Vec<&Tech> {
        let Some(well) = self.wells[k] else {
            return Vec::new();
        };
        let mut found: Vec<usize> = Vec::new();
        for (j, w) in self.wells.iter().enumerate() {
            if *w == Some(well) && !found.contains(&self.view_of[j]) {
                found.push(self.view_of[j]);
            }
        }
        found.into_iter().map(|v| &self.views[v]).collect()
    }
}

/// A mixed frame's plan of its bands and bounds (proposals/done/mosfet_classes.md,
/// "Step 6 design"), its rows of transistors and taps bottom up: their
/// names, rows, views, connected wells' views and indices, and markers;
/// the stacking that holds every bound, between neighbours in their gaps
/// and beyond a neighbour by raising rows; and each run's band's edges'
/// constants.
pub(super) struct MixedPlan<'a> {
    pub(super) names: Vec<String>,
    rows: Vec<mos::Row>,
    views: Vec<&'a Tech>,
    wells: Vec<Vec<&'a Tech>>,
    well_of: Vec<Option<usize>>,
    markers: Vec<Vec<String>>,
    outward: Vec<stacking::Outward>,
    pub(super) stacking: stacking::Mixed<'a>,
    bands: Vec<runs::Band>,
}

impl MixedPlan<'_> {
    /// The frame as the runs read it.
    fn frame<'p>(&'p self, tech: &'p Tech, least: LeastRows) -> runs::MarkedRows<'p> {
        runs::MarkedRows {
            tech,
            least,
            rows: &self.rows,
            names: &self.names,
            views: &self.views,
            wells: &self.wells,
            well_of: &self.well_of,
            markers: &self.markers,
            outward: &self.outward,
        }
    }

    /// How far the `k`th ring around a ring's well, which its tap rows
    /// `rows` (bottom up, its bottom and its top) stand in or around,
    /// encloses the taps of its ring or of the ring that it surrounds: its
    /// connected well's enclosure of taps, the base figure where neither
    /// stands in a well.
    pub(super) fn annulus(&self, tech: &Tech, rows: (usize, usize)) -> Result<i64> {
        let (low, _) = rows;
        let mut found = stacking::well_enclosure(&self.wells[low], "tap")?;
        if let Some(inner) = self.wells.get(low + 1) {
            found = found.max(stacking::well_enclosure(inner, "tap")?);
        }
        if found == 0 {
            found = tech.enclosure("nwell", "tap")?.sides;
        }
        Ok(found)
    }
}

/// A ring around a ring's bottom and top tap rows, by their index bottom up.
pub(super) type TapRowsOf = Vec<(usize, usize)>;

/// Of the rings around rings of `cells` (top down), where the rows `placed`
/// (bottom up) stand and `columns` stand their columns, each as `edged`
/// draws its well ([`Second`]), and its bottom and top tap rows by their
/// index bottom up, as native placement gives them once it has placed the
/// rings (`placed_rings`).
fn seconds_at(
    cells: &[&CellRow],
    placed: &[Stacked],
    columns: &[(String, rings::Columns)],
) -> Result<(Vec<Second>, TapRowsOf)> {
    let n = cells.len();
    let row = |k: usize| -> Result<mos::Row> {
        match &placed[n - 1 - k] {
            Stacked::Row(r) => Ok(r.clone()),
            Stacked::Drawing(_) | Stacked::Cells(_) => Err(Error::Assertion(String::new())),
        }
    };
    let spans = ring_taps(cells);
    let found_of = |name: &str| -> Result<&rings::Columns> {
        columns
            .iter()
            .find(|(n, _)| n == name)
            .map(|(_, c)| c)
            .ok_or_else(|| Error::Devices(devices::Error::Key(name.to_string())))
    };
    // A ring's columns' taps, from its net's lowest tap row's tap to its
    // highest's, as `placed_rings` gives them.
    let columns_of = |name: &str, top: usize, bottom: usize| -> Result<(Rect, Rect)> {
        let found = found_of(name)?;
        let taps: Vec<mos::Row> = (top..=bottom)
            .filter(|&k| matches!(cells[k], CellRow::Taps(t) if t.net == found.net))
            .map(row)
            .collect::<Result<_>>()?;
        let y0 = crate::least(taps.iter().map(|t| t.active.y0))?;
        let y1 = crate::most(taps.iter().map(|t| t.active.y1))?;
        Ok((
            Rect::checked(found.left, y0, found.left + found.width, y1)?,
            Rect::checked(found.right, y0, found.right + found.width, y1)?,
        ))
    };
    let mut seconds = Vec::new();
    let mut rows_of = Vec::new();
    for (name, (top, bottom)) in &spans {
        let CellRow::Taps(declaration) = cells[*top] else {
            continue;
        };
        if declaration.around.is_empty() {
            continue;
        }
        let Some((_, (inner_top, inner_bottom))) =
            spans.iter().find(|(n, _)| *n == declaration.around)
        else {
            continue;
        };
        let inner_columns = columns_of(&declaration.around, *inner_top, *inner_bottom)?;
        let mut around = vec![inner_columns.0, inner_columns.1];
        around.push(row(*inner_top)?.active);
        around.push(row(*inner_bottom)?.active);
        let low = row(*bottom)?;
        seconds.push(Second {
            kind: low.kind.clone(),
            columns: columns_of(name, *top, *bottom)?,
            taps: (low, row(*top)?),
            inner: devices::bounding(around)?,
        });
        rows_of.push((n - 1 - bottom, n - 1 - top));
    }
    Ok((seconds, rows_of))
}

/// A mixed frame's wells where its rows stand, `placed` (bottom up): every
/// piece of its connected wells, each span and each ring around a ring's
/// annulus, with its edges, by its rows' wells' figures; and its rings
/// around rings' tap rows (bottom up), by which the annuli's edges stand.
pub(super) fn mixed_wells(
    tech: &Tech,
    plan: &MixedPlan<'_>,
    cells: &[&CellRow],
    placed: &[Stacked],
    columns: &[(String, rings::Columns)],
) -> Result<(Vec<stacking::Edged>, TapRowsOf)> {
    let (seconds, rows_of) = seconds_at(cells, placed, columns)?;
    let edged = stacking::edged_by(
        tech,
        placed,
        &[],
        &seconds,
        &|i, r| plan.stacking.reach(i, r),
        &|k| plan.annulus(tech, rows_of[k]),
    )?;
    let wells = edged
        .into_iter()
        .filter(|(s, _)| s.layer == "nwell")
        .collect();
    Ok((wells, rows_of))
}

/// The items that a band reads of `wells`, a mixed frame's well pieces
/// where its rows stand at `offsets` (bottom up), each edge by a row, an
/// annulus's by its ring's tap rows, `seconds`, each with its connected
/// well, `well_of`'s of the row that sets its bottom.
fn well_items(
    wells: &[stacking::Edged],
    seconds: &[(usize, usize)],
    offsets: &[i64],
    well_of: &[Option<usize>],
) -> Vec<runs::Item> {
    let row = |e: &stacking::Edge| -> usize {
        match e.row {
            Setter::Placed(i) => i,
            Setter::Second(k, end) => {
                if end == 0 {
                    seconds[k].0
                } else {
                    seconds[k].1
                }
            }
            Setter::Column(..) => unreachable!("a well's edge is a row's"),
        }
    };
    wells
        .iter()
        .map(|(s, (low, high))| {
            let (lo, hi) = (row(low), row(high));
            runs::Item {
                layer: s.layer.clone(),
                kind: runs::Kind::Well,
                rect: s.rect,
                low: (lo, low.y - offsets[lo]),
                high: (hi, high.y - offsets[hi]),
                well: well_of[lo],
            }
        })
        .collect()
}

/// A mixed frame's plan of its bands and bounds (proposals/done/mosfet_classes.md,
/// "Step 6 design"), of `m`, its rows' markers and views, `cells` (top
/// down), `built` (bottom up), stacked with the gaps `gaps` (bottom up),
/// and its rings' `columns`: its wells' bounds, which need no band;
/// a provisional placement, the rows stacked with those, where the
/// contributors' edges stand, each a row and a constant that no gap
/// changes; each run's band's constants; and every bound, of the five
/// kinds, between neighbours part of their gap and beyond a neighbour
/// raising its upper row.
pub(super) fn plan_mixed<'a>(
    given: &Given<'_>,
    m: &'a MixedFrame,
    cells: &[&CellRow],
    built: &[Stacked],
    gaps: &[i64],
    columns: &[(String, rings::Columns)],
) -> Placing<MixedPlan<'a>> {
    let tech = given.tech;
    let n = built.len();
    let rows: Vec<mos::Row> = built
        .iter()
        .map(|r| match r {
            Stacked::Row(r) => Ok(r.clone()),
            Stacked::Drawing(_) | Stacked::Cells(_) => Err(Error::Assertion(
                "a mixed frame holds rows of transistors and taps alone".into(),
            )),
        })
        .collect::<Result<_>>()?;
    let mut plan = MixedPlan {
        names: cells.iter().rev().map(|c| cell_name(c)).collect(),
        rows,
        views: (0..n).map(|i| m.view(n - 1 - i)).collect(),
        wells: (0..n).map(|i| m.well_views(n - 1 - i)).collect(),
        well_of: (0..n).map(|i| m.wells[n - 1 - i]).collect(),
        markers: (0..n).map(|i| m.markers[n - 1 - i].clone()).collect(),
        outward: vec![(None, None); n],
        stacking: stacking::Mixed::default(),
        bands: Vec::new(),
    };
    // Each ring around a ring of a well's taps draws an annulus whose caps
    // reach past its outer tap rows to the n-well's least width, which may
    // be further than the well's enclosure of its taps (`stacking::annulus`).
    for (_, (top, bottom)) in ring_taps(cells) {
        let CellRow::Taps(declaration) = cells[top] else {
            continue;
        };
        let (low, high) = (n - 1 - bottom, n - 1 - top);
        if declaration.around.is_empty() || !crate::checking::in_well(&plan.rows[low].kind) {
            continue;
        }
        let least_width = tech.width("nwell")?;
        let enclosure = plan.annulus(tech, (low, high))?;
        let reach = |r: &mos::Row| {
            stacking::annulus_reach(enclosure, least_width, r.active.y1 - r.active.y0)
        };
        plan.outward[low].0 = Some(reach(&plan.rows[low]));
        plan.outward[high].1 = Some(reach(&plan.rows[high]));
    }
    let gaps_n = n.saturating_sub(1);
    let (neighbours, beyond) = runs::split(plan.frame(tech, given.least).well_bounds()?, gaps_n);
    plan.stacking = stacking::Mixed {
        views: plan.views.clone(),
        wells: plan.wells.clone(),
        neighbours,
        beyond,
        outward: plan.outward.clone(),
    };
    // The provisional placement, where the contributors' edges are read.
    let offsets = stacking::native_offsets_mixed(tech, given.least, built, gaps, &plan.stacking)?;
    let placed: Vec<Stacked> = built
        .iter()
        .zip(&offsets)
        .map(|(r, &dy)| raised(r, dy))
        .collect();
    let (wells, seconds) = mixed_wells(tech, &plan, cells, &placed, columns)?;
    let mut items = runs::owned_items(&plan.rows, &offsets);
    items.extend(well_items(&wells, &seconds, &offsets, &plan.well_of));
    let frame = plan.frame(tech, given.least);
    let bands = frame.constants(&frame.runs(), &items)?;
    let bounds = frame.bounds(&bands, &items)?;
    let (neighbours, beyond) = runs::split(bounds, gaps_n);
    plan.bands = bands;
    plan.stacking.neighbours = neighbours;
    plan.stacking.beyond = beyond;
    Ok(plan)
}

/// A mixed frame's latch-up reaches and their limits' steps, measured with
/// every gap at its least as the lowering reads it, `Rows.least`, which
/// no bound beyond a neighbour raises, every piece of its wells, a ring
/// around a ring's annulus among them, as the tap distance reads them
/// (proposals/done/mosfet_classes.md, "Step 6 design").
#[allow(clippy::too_many_arguments)]
pub(super) fn least_measured_mixed(
    given: &Given<'_>,
    plan: &MixedPlan<'_>,
    planned: &[planning::Row],
    built: &[Stacked],
    cells: &[&CellRow],
    columns: &[(String, rings::Columns)],
    rising: &BTreeSet<usize>,
    names: &[String],
    offsets: &[i64],
    held: &[Held],
) -> Result<Measures> {
    let tech = given.tech;
    let (leasts, _) = stacking::least_mixed(tech, given.least, built, &plan.stacking)?;
    let mut least = vec![0];
    for gap in &leasts {
        least.push(least[least.len() - 1] + gap);
    }
    let placed: Vec<Stacked> = built
        .iter()
        .zip(&least)
        .map(|(r, &dy)| raised(r, dy))
        .collect();
    let (wells, seconds) = mixed_wells(tech, plan, cells, &placed, columns)?;
    let drawing = row_taps::drawing_of(&placed, wells.iter().map(|(s, _)| s.rect).collect())?;
    measures_at(
        tech, planned, &placed, &least, wells, &seconds, &drawing, rising, names, offsets, held,
    )
}

/// A mixed frame's bands where its rows stand, `offsets` (bottom up), from
/// `shapes`, its shapes so far, by their `owners` and `edges`, each added
/// to `shapes` with its edges by its run's outer rows; and step 3's bounds
/// that keep each contributor inside its band, run by run, each by its two
/// rows' names; or a refusal of a contributor that the rows leave outside
/// its band.
pub(super) fn mixed_bands(
    given: &Given<'_>,
    plan: &MixedPlan<'_>,
    shapes: &mut Vec<Shape>,
    owners: &ByShape<String>,
    edges: &mut ByShape<Edges>,
    offsets: &[i64],
) -> Placing<Vec<Apart>> {
    let index_of = |name: &str| -> usize {
        plan.names
            .iter()
            .position(|n| n == name)
            .expect("a row of the frame")
    };
    let mut items = Vec::new();
    for s in shapes.iter() {
        let Some(kind) = runs::kind_of(&s.layer) else {
            continue;
        };
        let (low, high) = if let Some(((lo, lo_c), (hi, hi_c))) = edges.get(s) {
            ((index_of(lo), *lo_c), (index_of(hi), *hi_c))
        } else if let Some(owner) = owners.get(s) {
            let i = index_of(owner);
            ((i, s.rect.y0 - offsets[i]), (i, s.rect.y1 - offsets[i]))
        } else {
            return Err(Failure::Error(Error::Assertion(format!(
                "contributor {} {} has neither owner nor edges",
                s.layer, s.rect
            ))));
        };
        items.push(runs::Item {
            layer: s.layer.clone(),
            kind,
            rect: s.rect,
            low,
            high,
            well: (kind == runs::Kind::Well)
                .then(|| plan.well_of[low.0])
                .flatten(),
        });
    }
    let frame = plan.frame(given.tech, given.least);
    let (bands, bounds) = match frame.drawn(&plan.bands, &items, offsets)? {
        Ok(found) => found,
        Err(words) => return refused(words),
    };
    for (band, (lo, lo_c), (hi, hi_c)) in bands {
        edges.insert(
            &band,
            (
                (plan.names[lo].clone(), lo_c),
                (plan.names[hi].clone(), hi_c),
            ),
        );
        shapes.push(band);
    }
    Ok(bounds
        .into_iter()
        .map(|(b, reason)| Apart {
            lower: plan.names[b.lower].clone(),
            upper: plan.names[b.upper].clone(),
            least: b.least,
            reason,
        })
        .collect())
}
