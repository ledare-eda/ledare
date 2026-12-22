// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! A frame's guard rings where its rows stand, and the implants and wells
//! over them: the shapes that no row owns, and which rows set their edges.

use devices::{Shape, mos};
use placed::Edges;

use super::mixed::{MixedFrame, TapRowsOf};
use super::prepare::PreparedFrame;
use super::stacked::StackedRows;
use super::tap_rows::placed_rings;
use super::{ByShape, Failure, Given, Placing, Ring, cell_name};
use crate::declarations::CellRow;
use crate::rings;
use crate::stacking::{self, Second, Setter, Stacked};

/// A frame's guard rings, implants and wells as its rows stand.
pub(super) struct PlacedRings {
    pub(super) rings: Vec<Ring>,
    /// The rings' conductor pieces whose tops stand at the row above's
    /// bottom, each with that row's name.
    tops: Vec<(Shape, String)>,
    /// Each ring's bottom and top tap rows, by their index bottom up.
    column_rows: TapRowsOf,
    /// Those of each ring around a ring.
    second_rows: TapRowsOf,
    /// The implants and the wells, each with its edges.
    pub(super) implants: Vec<stacking::Edged>,
}

impl PlacedRings {
    /// The frame's, of its rows `stacked`, each conductor piece of a ring
    /// owned by the row beside it (`owners`).
    pub(super) fn of(
        given: &Given<'_>,
        prepared: &PreparedFrame<'_>,
        stacked: &StackedRows<'_>,
        owners: &mut ByShape<String>,
    ) -> Placing<PlacedRings> {
        let tech = given.tech;
        let placed = &stacked.placed;
        let mut tops = Vec::new();
        let rings = placed_rings(
            given,
            &prepared.cells,
            &stacked.cells,
            &stacked.columns,
            owners,
            &mut tops,
            prepared.mixed.as_ref(),
        )?;
        // A ring's bottom and top tap rows, by their index bottom up, and as
        // they stand.
        let ends = |ring: &Ring| {
            (
                prepared.index_of(&ring.taps.1),
                prepared.index_of(&ring.taps.0),
            )
        };
        let tap_row = |i: usize| -> mos::Row {
            match &placed[i] {
                Stacked::Row(r) => r.clone(),
                Stacked::Drawing(_) | Stacked::Cells(_) => unreachable!("a ring's tap row"),
            }
        };
        let mut ring_columns = Vec::new();
        let mut column_rows = Vec::new();
        for ring in &rings {
            let (low, high) = ends(ring);
            let found = &stacked
                .columns
                .iter()
                .find(|(n, _)| *n == ring.name)
                .expect("a ring's columns")
                .1;
            ring_columns.push(stacking::RingColumns {
                taps: ring.columns,
                layer: stacking::implant_of(&ring.kind).to_string(),
                meeting: rings::meeting(found, tech)?,
                rows: (tap_row(low), tap_row(high)),
            });
            column_rows.push((low, high));
        }
        let mut seconds = Vec::new();
        let mut second_rows = Vec::new();
        for ring in rings.iter().filter(|r| !r.around.is_empty()) {
            let inner = rings
                .iter()
                .find(|r| r.name == ring.around)
                .ok_or_else(|| Failure::Raised("StopIteration", String::new()))?;
            let (low, high) = ends(ring);
            let mut around = vec![inner.columns.0, inner.columns.1];
            for name in [&inner.taps.0, &inner.taps.1] {
                if let Stacked::Row(r) = &placed[prepared.index_of(name)] {
                    around.push(r.active);
                }
            }
            seconds.push(Second {
                kind: ring.kind.clone(),
                columns: ring.columns,
                taps: (tap_row(low), tap_row(high)),
                inner: devices::bounding(around)?,
            });
            second_rows.push((low, high));
        }
        let implants = match &stacked.plan {
            Some(p) => stacking::edged_by(
                tech,
                placed,
                &ring_columns,
                &seconds,
                &|i, r| p.stacking.reach(i, r),
                &|k| p.annulus(tech, second_rows[k]),
            )?,
            None => stacking::edged(tech, placed, &ring_columns, &seconds)?,
        };
        Ok(PlacedRings {
            rings,
            tops,
            column_rows,
            second_rows,
            implants,
        })
    }

    /// Each edge of the implants, the wells, the rings' column taps and their
    /// conductor pieces, by the row that sets it, by name, and how far above
    /// its offset it stands, `owners` the rows that own the pieces.
    pub(super) fn edges(
        &self,
        prepared: &PreparedFrame<'_>,
        stacked: &StackedRows<'_>,
        owners: &ByShape<String>,
    ) -> ByShape<Edges> {
        let rows = prepared.rows;
        let at = |setter: Setter, y: i64| -> (String, i64) {
            let of = |(low, high): (usize, usize), end: usize| if end == 0 { low } else { high };
            let i = match setter {
                Setter::Placed(i) => i,
                Setter::Column(k, end) => of(self.column_rows[k], end),
                Setter::Second(k, end) => of(self.second_rows[k], end),
            };
            (rows[rows.len() - 1 - i].name(), y - stacked.offsets[i])
        };
        let mut edges: ByShape<Edges> = ByShape::default();
        for (s, (low, high)) in &self.implants {
            edges.insert(s, (at(low.row, low.y), at(high.row, high.y)));
        }
        for (ring, &(low, high)) in self.rings.iter().zip(&self.column_rows) {
            for s in ring.shapes.iter().filter(|s| s.layer == "tap") {
                edges.insert(
                    s,
                    (
                        at(Setter::Placed(low), s.rect.y0),
                        at(Setter::Placed(high), s.rect.y1),
                    ),
                );
            }
        }
        // A ring's conductor piece: its bottom by the row that owns it, its top
        // by the row above, at whose bottom it stands. No reader of the edges
        // but the lowering's moving shapes takes them of a shape that a row
        // owns, so the seams and the stacking read the piece as before.
        for (piece, above) in &self.tops {
            let own = owners.get(piece).expect("a ring's piece's owner");
            edges.insert(
                piece,
                (
                    at(Setter::Placed(prepared.index_of(own)), piece.rect.y0),
                    at(Setter::Placed(prepared.index_of(above)), piece.rect.y1),
                ),
            );
        }
        edges
    }

    /// Of `mixed`, a mixed frame of the rows of transistors and taps `cells`,
    /// top down, the rows whose views each well and each ring's column tap
    /// are read by (`Rows.viewed`), top down.
    pub(super) fn viewed(&self, mixed: &MixedFrame, cells: &[&CellRow]) -> ByShape<Vec<String>> {
        let n = cells.len();
        let mut viewed: ByShape<Vec<String>> = ByShape::default();
        for (s, (low, _)) in self.implants.iter().filter(|(s, _)| s.layer == "nwell") {
            let at = match low.row {
                Setter::Placed(i) => i,
                Setter::Second(k, _) => self.second_rows[k].0,
                Setter::Column(k, _) => self.column_rows[k].0,
            };
            if let Some(well) = mixed.wells[n - 1 - at] {
                let names: Vec<String> = (0..n)
                    .filter(|&k| mixed.wells[k] == Some(well))
                    .map(|k| cell_name(cells[k]))
                    .collect();
                viewed.insert(s, names);
            }
        }
        for (ring, &(low, high)) in self.rings.iter().zip(&self.column_rows) {
            let names: Vec<String> = (n - 1 - high..=n - 1 - low)
                .map(|j| cell_name(cells[j]))
                .collect();
            for s in ring.shapes.iter().filter(|s| s.layer == "tap") {
                viewed.insert(s, names.clone());
            }
        }
        viewed
    }
}
