// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Runs of MOSFET classes within a frame (proposals/done/mosfet_classes.md,
//! "Step 6 design"): of a frame whose rows of transistors and taps stand
//! under two sets of markers or more, each marker's runs, the longest
//! sequences of consecutive rows under it, each with one band of the
//! marker; the constants of each band's edges, each by its run's outer row
//! ([`constants`]), as step 3 gives a frame's; and the bounds between two
//! rows that hold the bands and the frame's wells wherever the rows stand
//! ([`plan`]): a shape outside a band its marker's space from it, two bands
//! of runs that share no row their space apart, a contributor inside its
//! band (step 3's), a row inside its well span by its connected well's
//! enclosure, and two wells their space apart. Each is a function of the
//! rows alone, so that native placement, run again on a solve's gaps,
//! draws the same bands.

use std::collections::BTreeSet;

use devices::{Rect, Shape, mos};
use pdk_rust_proto::ledare::MosMarker;
use python_format::{format_g, true_divide};
use tech::{LeastRows, Tech};

use crate::checking::in_well;
use crate::stacking::{
    self, Bound, Mixed, Outward, Stacked, well_enclosure, well_space, well_space_to,
};
use crate::{Error, Result};

/// What a band reads of a shape's layer: diffusion and taps, which it
/// encloses by its marker's diffusion enclosure; poly, by its poly
/// enclosure and the relaxed end cap's growth; and n-wells, by nothing
/// more.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Diffusion,
    Poly,
    Well,
}

/// The kind of a band's contributor on `layer`, none for any other layer.
pub fn kind_of(layer: &str) -> Option<Kind> {
    match layer {
        "diff" | "tap" => Some(Kind::Diffusion),
        "poly" => Some(Kind::Poly),
        "nwell" => Some(Kind::Well),
        _ => None,
    }
}

/// A shape on a layer that a band reads: its layer and kind, its rectangle
/// where the rows stand, its bottom and top edges, each by a row (by its
/// index bottom up) and how far above that row's offset it stands, and of
/// an n-well its connected well.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Item {
    pub layer: String,
    pub kind: Kind,
    pub rect: Rect,
    pub low: (usize, i64),
    pub high: (usize, i64),
    pub well: Option<usize>,
}

/// A run of a marker, its bottom row and its top, bottom up.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Run {
    pub marker: String,
    pub bottom: usize,
    pub top: usize,
}

/// A run with its band's edges' constants: how far above its bottom row's
/// offset its bottom edge stands, and its top edge above its top row's.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Band {
    pub run: Run,
    pub below: i64,
    pub above: i64,
}

/// A mixed frame's rows of transistors and taps as the runs read them,
/// bottom up: the base rules; the rows' figures of least spaces; the rows,
/// their names, their views, their connected wells' views and indices,
/// and their markers.
pub struct MarkedRows<'t> {
    pub tech: &'t Tech,
    pub least: LeastRows,
    pub rows: &'t [mos::Row],
    pub names: &'t [String],
    pub views: &'t [&'t Tech],
    pub wells: &'t [Vec<&'t Tech>],
    pub well_of: &'t [Option<usize>],
    pub markers: &'t [Vec<String>],
    // Of each row, how far an annulus draws its well's edge past its
    // diffusion, down and up, where that is past its well's enclosure.
    pub outward: &'t [Outward],
}

/// Where a shape stands with a run: its contributor, a well that crosses
/// its band, or outside it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Member {
    Own,
    Crossing,
    Outside,
}

impl MarkedRows<'_> {
    /// Every marker's runs, by marker name and then from the bottom up.
    pub fn runs(&self) -> Vec<Run> {
        let markers: BTreeSet<&String> = self.markers.iter().flatten().collect();
        let mut found = Vec::new();
        for marker in markers {
            let mut start: Option<usize> = None;
            for i in 0..=self.rows.len() {
                let under = i < self.rows.len() && self.markers[i].contains(marker);
                match (under, start) {
                    (true, None) => start = Some(i),
                    (false, Some(bottom)) => {
                        found.push(Run {
                            marker: marker.clone(),
                            bottom,
                            top: i - 1,
                        });
                        start = None;
                    }
                    _ => {}
                }
            }
        }
        found
    }

    /// How far the well of row `i` reaches past its diffusion: its
    /// connected well's enclosure of it.
    fn reach(&self, i: usize) -> Result<i64> {
        well_enclosure(&self.wells[i], active_layer(&self.rows[i].kind))
    }

    /// How `item` stands with `run`: an n-well by its connected well, the
    /// run's where every row of it is the run's, crossing it where some
    /// are; any other shape the run's where the rows that set its edges are
    /// the run's.
    fn member(&self, run: &Run, item: &Item) -> Member {
        let inside = |i: usize| run.bottom <= i && i <= run.top;
        if let Some(well) = item.well {
            let rows: Vec<usize> = (0..self.rows.len())
                .filter(|&i| self.well_of[i] == Some(well))
                .collect();
            let held = rows.iter().filter(|&&i| inside(i)).count();
            return if held == 0 {
                Member::Outside
            } else if held == rows.len() {
                Member::Own
            } else {
                Member::Crossing
            };
        }
        if inside(item.low.0) && inside(item.high.0) {
            Member::Own
        } else if item.high.0 < run.bottom || item.low.0 > run.top {
            Member::Outside
        } else {
            Member::Crossing
        }
    }

    /// How far a band reaches up and down past a contributor of `kind` on
    /// row `row`: the marker's enclosure, poly's with the relaxed end cap's
    /// growth by the row's view.
    fn reach_y(&self, marker: &MosMarker, kind: Kind, row: usize) -> Result<i64> {
        Ok(match kind {
            Kind::Diffusion => marker.diffusion_enclosure_nm,
            Kind::Poly => {
                let view = self.views[row];
                let least_cap = view.extension("poly", "diff")?;
                let growth = view
                    .relaxed_end_cap()?
                    .map_or(0, |relaxed| (relaxed - least_cap).max(0));
                marker.poly_enclosure_nm + growth
            }
            Kind::Well => 0,
        })
    }

    /// A run's least span: how far apart its outer rows stand with no gap
    /// stated, the run's rows stacked by themselves, by the rules between
    /// neighbours and a new well's space where both wells are the run's,
    /// and by no band's bound. Every placement keeps those constraints, so
    /// the outer rows stand at least that far apart wherever the rows stand.
    pub fn least_span(&self, run: &Run) -> Result<i64> {
        let range = run.bottom..=run.top;
        let built: Vec<Stacked> = self.rows[range.clone()]
            .iter()
            .cloned()
            .map(Stacked::Row)
            .collect();
        let beyond = self
            .well_bounds()?
            .into_iter()
            .filter(|(b, _)| range.contains(&b.lower) && range.contains(&b.upper))
            .map(|(b, why)| {
                (
                    Bound {
                        lower: b.lower - run.bottom,
                        upper: b.upper - run.bottom,
                        least: b.least,
                    },
                    why,
                )
            })
            .collect();
        let mixed = Mixed {
            outward: self
                .outward
                .get(range.clone())
                .map(<[_]>::to_vec)
                .unwrap_or_default(),
            views: self.views[range.clone()].to_vec(),
            wells: self.wells[range].to_vec(),
            neighbours: vec![None; built.len().saturating_sub(1)],
            beyond,
        };
        let gaps = vec![0; built.len().saturating_sub(1)];
        let offsets = stacking::native_offsets_mixed(self.tech, self.least, &built, &gaps, &mixed)?;
        Ok(offsets[offsets.len() - 1] - offsets[0])
    }

    /// Each run's band's edges' constants, from `items`, the frame's shapes
    /// that bands read, as step 3 gives a frame's band's: its bottom edge
    /// past the contributors whose bottom its bottom row sets, its top past
    /// those whose top its top row sets, each rounded outwards to the grid,
    /// and both moved out about their rows to the marker's least width at
    /// the run's least span.
    pub fn constants(&self, runs: &[Run], items: &[Item]) -> Result<Vec<Band>> {
        let mut found = Vec::with_capacity(runs.len());
        for run in runs {
            let marker = self
                .tech
                .mos_marker(&run.marker)
                .ok_or_else(|| Error::Assertion(format!("no MOSFET marker {}", run.marker)))?;
            let min_width = self.tech.layer(&run.marker)?.min_width_nm;
            let mut bottom: Option<i64> = None;
            let mut top: Option<i64> = None;
            for item in items.iter().filter(|i| self.member(run, i) == Member::Own) {
                if item.low.0 == run.bottom {
                    let y = item.low.1 - self.reach_y(marker, item.kind, item.low.0)?;
                    bottom = Some(bottom.map_or(y, |b| b.min(y)));
                }
                if item.high.0 == run.top {
                    let y = item.high.1 + self.reach_y(marker, item.kind, item.high.0)?;
                    top = Some(top.map_or(y, |t| t.max(y)));
                }
            }
            let (Some(bottom), Some(top)) = (bottom, top) else {
                return Err(Error::Assertion(format!(
                    "the run of marker {} from row {} to row {} has no contributor at an end",
                    run.marker, self.names[run.bottom], self.names[run.top]
                )));
            };
            let mut below = self.tech.snap_down(bottom)?;
            let mut above = self.tech.snap_up(top)?;
            let span = self.least_span(run)?;
            if span + above - below < min_width {
                let short = min_width - (span + above - below);
                let grow = self.tech.snap_up(devices::ceil(short, 2)?)?;
                below -= grow;
                above += grow;
            }
            found.push(Band {
                run: run.clone(),
                below,
                above,
            });
        }
        Ok(found)
    }

    /// The bounds of the frame's wells, each with its reason: in a connected
    /// well whose rows stand under two views or more, each row of a well
    /// span inside the span's edges by the connected well's enclosure of
    /// its diffusion, against each of the span's end rows (the fourth kind);
    /// and a new well's first row above the last well's top row below it by
    /// the two spans' reaches and the larger of the two connected wells'
    /// spaces (the fifth).
    pub fn well_bounds(&self) -> Result<Vec<(Bound, String)>> {
        let n = self.rows.len();
        let welled = |i: usize| in_well(&self.rows[i].kind);
        let mut found = Vec::new();
        // The well spans, each its first row and its last.
        let mut spans: Vec<(usize, usize)> = Vec::new();
        for i in 0..n {
            if !welled(i) {
                continue;
            }
            match spans.last_mut() {
                Some((_, last)) if *last + 1 == i => *last = i,
                _ => spans.push((i, i)),
            }
        }
        for &(first, last) in &spans {
            if self.wells[first].len() < 2 {
                continue;
            }
            let (f, l) = (&self.rows[first], &self.rows[last]);
            let (bottom, top) = (
                f.active.y0 - self.reach(first)?,
                l.active.y1 + self.reach(last)?,
            );
            for k in first..=last {
                let row = &self.rows[k];
                let reach = self.reach(k)?;
                if k != first {
                    let least = bottom - (row.active.y0 - reach);
                    if least > 0 {
                        found.push((
                            Bound {
                                lower: first,
                                upper: k,
                                least,
                            },
                            self.inside_words(k, first, least),
                        ));
                    }
                }
                if k != last {
                    let least = row.active.y1 + reach - top;
                    if least > 0 {
                        found.push((
                            Bound {
                                lower: k,
                                upper: last,
                                least,
                            },
                            self.inside_words(last, k, least),
                        ));
                    }
                }
            }
        }
        // A well's edge as drawn: an annulus's where it grows past the
        // well's enclosure. When a same-well row stands outside a ring's
        // cap tap, the annulus cap can still reach past that boundary row,
        // so both exterior outside-well rows and the neighbouring well span
        // keep clearance from every grown cap edge inside the span too.
        let up = |k: usize| -> Result<i64> {
            let grown = self.outward.get(k).and_then(|o| o.1);
            Ok(self.reach(k)?.max(grown.unwrap_or(i64::MIN)))
        };
        let down = |k: usize| -> Result<i64> {
            let grown = self.outward.get(k).and_then(|o| o.0);
            Ok(self.reach(k)?.max(grown.unwrap_or(i64::MIN)))
        };
        for &(first, last) in &spans {
            for k in first..=last {
                if let Some(reach_down) = self.outward.get(k).and_then(|o| o.0) {
                    let mut out = first;
                    while out > 0 {
                        out -= 1;
                        if welled(out) {
                            break;
                        }
                        if k == first && out + 1 == first {
                            continue;
                        }
                        let outside = active_layer(&self.rows[out].kind);
                        let space = well_space_to(&self.wells[k], outside)?
                            .max(well_space_to(&[self.views[out]], outside)?);
                        let least =
                            self.rows[out].active.y1 + space + reach_down - self.rows[k].active.y0;
                        found.push((
                            Bound {
                                lower: out,
                                upper: k,
                                least,
                            },
                            format!(
                                "row {} at least {} um above row {}: keep {} {} um from the \
                                 n-well's annulus",
                                self.names[k],
                                format_g(true_divide(least, 1000)),
                                self.names[out],
                                outside,
                                format_g(true_divide(space, 1000)),
                            ),
                        ));
                    }
                }
                if let Some(reach_up) = self.outward.get(k).and_then(|o| o.1) {
                    for out in (last + 1)..n {
                        if welled(out) {
                            break;
                        }
                        if k == last && out == last + 1 {
                            continue;
                        }
                        let outside = active_layer(&self.rows[out].kind);
                        let space = well_space_to(&self.wells[k], outside)?
                            .max(well_space_to(&[self.views[out]], outside)?);
                        let least =
                            self.rows[k].active.y1 + reach_up + space - self.rows[out].active.y0;
                        found.push((
                            Bound {
                                lower: k,
                                upper: out,
                                least,
                            },
                            format!(
                                "row {} at least {} um above row {}: keep {} {} um from the \
                                 n-well's annulus",
                                self.names[out],
                                format_g(true_divide(least, 1000)),
                                self.names[k],
                                outside,
                                format_g(true_divide(space, 1000)),
                            ),
                        ));
                    }
                }
            }
        }
        for w in spans.windows(2) {
            let ((f0, j), (i, l1)) = (w[0], w[1]);
            let space = well_space(&self.wells[j])?.max(well_space(&self.wells[i])?);
            let mut lower_edges = vec![(j, up(j)?)];
            for k in f0..j {
                if let Some(reach_up) = self.outward.get(k).and_then(|o| o.1) {
                    lower_edges.push((k, reach_up));
                }
            }
            let mut upper_edges = vec![(i, down(i)?)];
            for k in (i + 1)..=l1 {
                if let Some(reach_down) = self.outward.get(k).and_then(|o| o.0) {
                    upper_edges.push((k, reach_down));
                }
            }
            for &(lo, lo_reach) in &lower_edges {
                for &(hi, hi_reach) in &upper_edges {
                    let (c, b) = (&self.rows[lo], &self.rows[hi]);
                    let least = c.active.y1 + lo_reach + space + hi_reach - b.active.y0;
                    found.push((
                        Bound {
                            lower: lo,
                            upper: hi,
                            least,
                        },
                        format!(
                            "row {} at least {} um above row {}: keep two n-wells {} um apart",
                            self.names[hi],
                            format_g(true_divide(least, 1000)),
                            self.names[lo],
                            format_g(true_divide(space, 1000)),
                        ),
                    ));
                }
            }
        }
        Ok(found)
    }

    /// The reason of a bound that keeps a row inside its well span.
    fn inside_words(&self, upper: usize, lower: usize, least: i64) -> String {
        format!(
            "row {} at least {} um above row {}: keep the rows inside their n-well by its \
             enclosure",
            self.names[upper],
            format_g(true_divide(least, 1000)),
            self.names[lower],
        )
    }

    /// The bounds that keep the frame's bands and wells wherever its rows
    /// stand, each with its reason (proposals/done/mosfet_classes.md, "Step 6
    /// design"), of `bands`, every run's, and `items`, the frame's shapes
    /// that bands read: each shape outside a band its marker's space from it
    /// (the first kind), each two bands of runs that share no row their
    /// space apart (the second), and the wells' ([`MarkedRows::well_bounds`]).
    pub fn bounds(&self, bands: &[Band], items: &[Item]) -> Result<Vec<(Bound, String)>> {
        let mut found = Vec::new();
        for band in bands {
            let run = &band.run;
            for item in items {
                if self.member(run, item) != Member::Outside {
                    continue;
                }
                let space = self.tech.marker_space(&run.marker, &item.layer)?;
                if space <= 0 {
                    continue;
                }
                if item.low.0 > run.top {
                    let least = band.above + space - item.low.1;
                    found.push((
                        Bound {
                            lower: run.top,
                            upper: item.low.0,
                            least,
                        },
                        format!(
                            "row {} at least {} um above row {}: keep {} {} um outside marker \
                             {}'s top edge",
                            self.names[item.low.0],
                            format_g(true_divide(least, 1000)),
                            self.names[run.top],
                            item.layer,
                            format_g(true_divide(space, 1000)),
                            run.marker,
                        ),
                    ));
                } else if item.high.0 < run.bottom {
                    let least = item.high.1 + space - band.below;
                    found.push((
                        Bound {
                            lower: item.high.0,
                            upper: run.bottom,
                            least,
                        },
                        format!(
                            "row {} at least {} um above row {}: keep {} {} um outside marker \
                             {}'s bottom edge",
                            self.names[run.bottom],
                            format_g(true_divide(least, 1000)),
                            self.names[item.high.0],
                            item.layer,
                            format_g(true_divide(space, 1000)),
                            run.marker,
                        ),
                    ));
                }
            }
            for other in bands {
                let upper = &other.run;
                if upper.bottom <= run.top {
                    continue;
                }
                let space = self.tech.marker_space(&run.marker, &upper.marker)?;
                let least = band.above + space - other.below;
                found.push((
                    Bound {
                        lower: run.top,
                        upper: upper.bottom,
                        least,
                    },
                    format!(
                        "row {} at least {} um above row {}: keep marker {}'s band {} um from \
                         marker {}'s",
                        self.names[upper.bottom],
                        format_g(true_divide(least, 1000)),
                        self.names[run.top],
                        upper.marker,
                        format_g(true_divide(space, 1000)),
                        run.marker,
                    ),
                ));
            }
        }
        found.extend(self.well_bounds()?);
        Ok(found)
    }

    /// Each band's rectangle where the rows stand, `offsets`, bottom up,
    /// with its edges by its run's outer rows, from `items`, the frame's
    /// shapes that bands read where the rows stand; and step 3's bounds that
    /// keep each contributor inside its band, run by run, by marker name and
    /// each marker's runs from the top down, the larger of two on one pair
    /// of rows, with their reasons; or a refusal's words, of a contributor
    /// that the rows as they stand leave outside its band.
    #[allow(clippy::type_complexity)]
    pub fn drawn(
        &self,
        bands: &[Band],
        items: &[Item],
        offsets: &[i64],
    ) -> Result<
        std::result::Result<
            (
                Vec<(Shape, (usize, i64), (usize, i64))>,
                Vec<(Bound, String)>,
            ),
            String,
        >,
    > {
        let mut shapes = Vec::with_capacity(bands.len());
        let mut bounds: Vec<(Bound, String)> = Vec::new();
        let mut record = |bound: Bound, why: String| match bounds
            .iter_mut()
            .find(|(b, _)| (b.lower, b.upper) == (bound.lower, bound.upper))
        {
            Some((kept, words)) => {
                if bound.least > kept.least {
                    *kept = bound;
                    *words = why;
                }
            }
            None => bounds.push((bound, why)),
        };
        // By marker name, each marker's runs from the top down.
        let mut order: Vec<&Band> = bands.iter().collect();
        order.sort_by(|a, b| {
            (&a.run.marker, std::cmp::Reverse(a.run.top))
                .cmp(&(&b.run.marker, std::cmp::Reverse(b.run.top)))
        });
        for band in order {
            let run = &band.run;
            let marker = self
                .tech
                .mos_marker(&run.marker)
                .ok_or_else(|| Error::Assertion(format!("no MOSFET marker {}", run.marker)))?;
            let min_width = self.tech.layer(&run.marker)?.min_width_nm;
            let own: Vec<&Item> = items
                .iter()
                .filter(|i| self.member(run, i) == Member::Own)
                .collect();
            let reach_x = |kind: Kind| match kind {
                Kind::Diffusion => marker.diffusion_enclosure_nm,
                Kind::Poly => marker.poly_enclosure_nm,
                Kind::Well => 0,
            };
            let raw_x0 = own
                .iter()
                .map(|c| c.rect.x0 - reach_x(c.kind))
                .min()
                .ok_or_else(|| {
                    Error::Assertion(format!("marker {}'s run has no shape", run.marker))
                })?;
            let raw_x1 = own
                .iter()
                .map(|c| c.rect.x1 + reach_x(c.kind))
                .max()
                .ok_or_else(|| {
                    Error::Assertion(format!("marker {}'s run has no shape", run.marker))
                })?;
            let mut x0 = self.tech.snap_down(raw_x0)?;
            let mut x1 = self.tech.snap_up(raw_x1)?;
            if x1 - x0 < min_width {
                let short = min_width - (x1 - x0);
                let grow = self.tech.snap_up(devices::ceil(short, 2)?)?;
                x0 -= grow;
                x1 += grow;
            }
            let (bottom_name, top_name) = (&self.names[run.bottom], &self.names[run.top]);
            for c in &own {
                if c.low.0 != run.bottom {
                    let enc = self.reach_y(marker, c.kind, c.low.0)?;
                    let need = band.below - c.low.1 + enc;
                    let actual = offsets[c.low.0] - offsets[run.bottom];
                    let row_name = &self.names[c.low.0];
                    if actual < need {
                        return Ok(Err(format!(
                            "row {row_name}'s {} shape {} breaks marker {}'s bottom edge by {} nm \
                             (needs {need} nm above bottom row {bottom_name}, placed at {actual} \
                             nm)",
                            c.layer,
                            c.rect,
                            run.marker,
                            need - actual
                        )));
                    }
                    record(
                        Bound {
                            lower: run.bottom,
                            upper: c.low.0,
                            least: need,
                        },
                        format!(
                            "row {row_name} at least {} um above row {bottom_name}: keep {} \
                             inside marker {}'s bottom edge",
                            format_g(true_divide(need, 1000)),
                            c.layer,
                            run.marker
                        ),
                    );
                }
                if c.high.0 != run.top {
                    let enc = self.reach_y(marker, c.kind, c.high.0)?;
                    let need = c.high.1 + enc - band.above;
                    let actual = offsets[run.top] - offsets[c.high.0];
                    let row_name = &self.names[c.high.0];
                    if actual < need {
                        return Ok(Err(format!(
                            "row {row_name}'s {} shape {} breaks marker {}'s top edge by {} nm \
                             (needs {need} nm below top row {top_name}, placed at {actual} nm)",
                            c.layer,
                            c.rect,
                            run.marker,
                            need - actual
                        )));
                    }
                    record(
                        Bound {
                            lower: c.high.0,
                            upper: run.top,
                            least: need,
                        },
                        format!(
                            "row {top_name} at least {} um above row {row_name}: keep {} inside \
                             marker {}'s top edge",
                            format_g(true_divide(need, 1000)),
                            c.layer,
                            run.marker
                        ),
                    );
                }
            }
            let y0 = offsets[run.bottom] + band.below;
            let y1 = offsets[run.top] + band.above;
            shapes.push((
                Shape::new(&run.marker, Rect::checked(x0, y0, x1, y1)?, ""),
                (run.bottom, band.below),
                (run.top, band.above),
            ));
        }
        Ok(Ok((shapes, bounds)))
    }
}

/// One of two rows that [`pair_gap`] stacks as neighbours: its view, the
/// MOSFET markers over it, sorted, and the row.
pub type Side<'a> = (&'a Tech, &'a [String], &'a mos::Row);

/// The least gap between the envelopes of two rows, `lower` and `upper`
/// above it, stacked as neighbours, read of the pair alone
/// (proposals/done/mosfet_classes.md, "Step 6 design"): each figure of a rule
/// between their shapes the larger of their two views'; an n-well's
/// enclosure of whichever of the two stands in it under that one's own
/// view, and its space to the other under the larger of the two; and, for
/// each marker over one of them and not the other, the band that a run of
/// that one alone would have past it, by the marker's enclosures and the
/// relaxed end cap's growth of its own shapes and without the least
/// width's growth, kept at the marker's spaces from the other's shapes; and
/// for a marker over each alone, the two such bands' space. Nothing of a
/// third row enters it, so it never asks more than the rows' stacking of
/// the two as neighbours does.
pub fn pair_gap(tech: &Tech, least: LeastRows, lower: Side<'_>, upper: Side<'_>) -> Result<i64> {
    let (va, ma, a) = lower;
    let (vb, mb, b) = upper;
    let well_a: Vec<&Tech> = if in_well(&a.kind) {
        vec![va]
    } else {
        Vec::new()
    };
    let well_b: Vec<&Tech> = if in_well(&b.kind) {
        vec![vb]
    } else {
        Vec::new()
    };
    let mixed = Mixed {
        views: vec![va, vb],
        wells: vec![well_a, well_b],
        neighbours: vec![None],
        beyond: Vec::new(),
        outward: Vec::new(),
    };
    let mut gap = mixed.least_gap(least, 0, a, b)?;
    // How far a band of `marker` reaches past `row`'s own contributors,
    // down (`below`) or up, by `view`'s cap growth.
    let reach =
        |marker: &MosMarker, view: &Tech, row: &mos::Row, below: bool| -> Result<Option<i64>> {
            let least_cap = view.extension("poly", "diff")?;
            let growth = view
                .relaxed_end_cap()?
                .map_or(0, |relaxed| (relaxed - least_cap).max(0));
            let mut found: Option<i64> = None;
            for s in &row.shapes {
                let enc = match kind_of(&s.layer) {
                    Some(Kind::Diffusion) => marker.diffusion_enclosure_nm,
                    Some(Kind::Poly) => marker.poly_enclosure_nm + growth,
                    _ => continue,
                };
                let y = if below {
                    s.rect.y0 - enc
                } else {
                    s.rect.y1 + enc
                };
                found = Some(match found {
                    None => y,
                    Some(f) if below => f.min(y),
                    Some(f) => f.max(y),
                });
            }
            Ok(found)
        };
    // Two rows in wells stacked as neighbours stand in one well, which
    // crosses a band of one of them and keeps nothing from it; a well
    // outside the other's band only where one of them stands outside wells.
    let shared_well = in_well(&a.kind) && in_well(&b.kind);
    // Each contributor-layer shape's edge of `row` that faces the other
    // row, its well's among them where the other stands outside it.
    let facing = |view: &Tech, row: &mos::Row, top: bool| -> Result<Vec<(String, i64)>> {
        let mut found: Vec<(String, i64)> = (row.shapes.iter())
            .filter(|s| kind_of(&s.layer).is_some())
            .map(|s| (s.layer.clone(), if top { s.rect.y1 } else { s.rect.y0 }))
            .collect();
        if in_well(&row.kind) && !shared_well {
            let enclosure = view.enclosure("nwell", active_layer(&row.kind))?.sides;
            found.push((
                "nwell".to_string(),
                if top {
                    row.active.y1 + enclosure
                } else {
                    row.active.y0 - enclosure
                },
            ));
        }
        Ok(found)
    };
    // The gap at which a point `y_up` of the upper row stands `space` above
    // a point `y_low` of the lower row.
    let apart = |y_low: i64, y_up: i64, space: i64| y_low + space - y_up + b.bottom - a.top;
    let alone_a: Vec<&String> = ma.iter().filter(|m| !mb.contains(m)).collect();
    let alone_b: Vec<&String> = mb.iter().filter(|m| !ma.contains(m)).collect();
    let mut tops: Vec<(&String, i64)> = Vec::new();
    for m in &alone_a {
        let Some(marker) = tech.mos_marker(m) else {
            continue;
        };
        let Some(top) = reach(marker, va, a, false)? else {
            continue;
        };
        let top = tech.snap_up(top)?;
        tops.push((m, top));
        for (layer, y) in facing(vb, b, false)? {
            let space = tech.marker_space(m, &layer)?;
            if space > 0 {
                gap = gap.max(apart(top, y, space));
            }
        }
    }
    for m in &alone_b {
        let Some(marker) = tech.mos_marker(m) else {
            continue;
        };
        let Some(bottom) = reach(marker, vb, b, true)? else {
            continue;
        };
        let bottom = tech.snap_down(bottom)?;
        for (layer, y) in facing(va, a, true)? {
            let space = tech.marker_space(m, &layer)?;
            if space > 0 {
                gap = gap.max(apart(y, bottom, space));
            }
        }
        for (lower_marker, top) in &tops {
            let space = tech.marker_space(lower_marker, m)?;
            gap = gap.max(apart(*top, bottom, space));
        }
    }
    Ok(gap)
}

/// A row's diffusion's layer, by its kind.
fn active_layer(kind: &str) -> &'static str {
    if kind == "ptap" || kind == "ntap" {
        "tap"
    } else {
        "diff"
    }
}

/// Of `bounds`, each between two rows bottom up, those between neighbours
/// as each gap's least, bottom up, the larger where two fall on one gap;
/// and the rest, the bounds beyond a neighbour, the larger of two on one
/// pair of rows, in their order.
pub fn split(
    bounds: Vec<(Bound, String)>,
    gaps: usize,
) -> (Vec<Option<i64>>, Vec<(Bound, String)>) {
    let mut neighbours: Vec<Option<i64>> = vec![None; gaps];
    let mut beyond: Vec<(Bound, String)> = Vec::new();
    for (bound, why) in bounds {
        if bound.upper == bound.lower + 1 {
            let at = &mut neighbours[bound.lower];
            *at = Some(at.map_or(bound.least, |n| n.max(bound.least)));
            continue;
        }
        match beyond
            .iter_mut()
            .find(|(b, _)| (b.lower, b.upper) == (bound.lower, bound.upper))
        {
            Some((kept, words)) => {
                if bound.least > kept.least {
                    *kept = bound;
                    *words = why;
                }
            }
            None => beyond.push((bound, why)),
        }
    }
    (neighbours, beyond)
}

/// The items of the rows `rows`, bottom up, standing at `offsets`, that a
/// band reads of their own shapes: each on diffusion, taps or poly.
pub fn owned_items(rows: &[mos::Row], offsets: &[i64]) -> Vec<Item> {
    let mut found = Vec::new();
    for (i, (row, &dy)) in rows.iter().zip(offsets).enumerate() {
        for s in &row.shapes {
            let Some(kind) = kind_of(&s.layer).filter(|k| *k != Kind::Well) else {
                continue;
            };
            found.push(Item {
                layer: s.layer.clone(),
                kind,
                rect: Rect::new(s.rect.x0, s.rect.y0 + dy, s.rect.x1, s.rect.y1 + dy),
                low: (i, s.rect.y0),
                high: (i, s.rect.y1),
                well: None,
            });
        }
    }
    found
}

#[cfg(test)]
#[path = "runs_tests.rs"]
mod tests;
