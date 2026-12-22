// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The MOSFET markers' bands of a frame whose rows stand under one set of
//! markers, and the bounds that keep its shapes inside them ([`super::mixed`]
//! has those of any other frame).

use devices::{Rect, Shape};
use placed::{Apart, Edges};
use python_format::{format_g, true_divide};
use tech::Tech;

use super::prepare::PreparedFrame;
use super::stacked::StackedRows;
use super::{ByShape, Failure, Given, Placing, refused};
use crate::Error;
use crate::stacking;

/// Assemble one marker band rectangle per MOSFET marker of the frame's
/// `Tech::markers` around the frame's contributors (diffusion, taps, poly,
/// wells; never implants), append each band to `shapes` with its outer-row
/// `edges`, check that every contributor stays enclosed where the rows stand,
/// and return the deduplicated contributor bounds (`Rows.marker_bounds`).
pub(super) fn assemble_marker_bands(
    given: &Given<'_>,
    prepared: &PreparedFrame<'_>,
    stacked: &StackedRows<'_>,
    shapes: &mut Vec<Shape>,
    owners: &ByShape<String>,
    edges: &mut ByShape<Edges>,
) -> Placing<Vec<Apart>> {
    let tech = given.tech;
    if tech.markers().is_empty() || prepared.rows.is_empty() {
        return Ok(Vec::new());
    }
    let frame = BandedFrame::of(given, prepared, stacked)?;
    let contributors = frame.contributors(shapes, owners, edges)?;
    if contributors.is_empty() {
        return Ok(Vec::new());
    }
    let mut bands: Vec<(Shape, Edges)> = Vec::new();
    let mut bounds: Vec<Apart> = Vec::new();
    for marker in tech.markers() {
        let enclosures = Enclosures::of(tech, marker, frame.cap_growth);
        let band = frame.band(marker, &enclosures, &contributors)?;
        for c in &contributors {
            frame.check_enclosed(marker, &enclosures, &band, c, &mut bounds)?;
        }
        bands.push((
            band.shape,
            (
                (frame.row_name(frame.bottom), band.bottom),
                (frame.row_name(frame.top), band.top),
            ),
        ));
    }
    for (band, band_edges) in bands {
        edges.insert(&band, band_edges);
        shapes.push(band);
    }
    Ok(bounds)
}

/// What a marker encloses, each kind by a figure of its own.
#[derive(Clone, Copy)]
enum Kind {
    Diffusion,
    Poly,
    Well,
}

/// A shape that a band encloses: its bottom and its top, each by the row
/// that sets it, by its index bottom up, and how far above that row's offset
/// it stands.
struct Contributor<'a> {
    layer: &'a str,
    rect: Rect,
    kind: Kind,
    low: (usize, i64),
    high: (usize, i64),
}

/// How far a marker's band reaches past what it encloses.
struct Enclosures {
    diffusion: i64,
    poly: i64,
    /// How much longer than the least a gate's end cap may be drawn.
    cap_growth: i64,
}

impl Enclosures {
    fn of(tech: &Tech, marker: &str, cap_growth: i64) -> Enclosures {
        let marker = tech.mos_marker(marker).expect("active MOSFET marker");
        Enclosures {
            diffusion: marker.diffusion_enclosure_nm,
            poly: marker.poly_enclosure_nm,
            cap_growth,
        }
    }

    /// Left and right of a contributor of `kind`.
    fn across(&self, kind: Kind) -> i64 {
        match kind {
            Kind::Diffusion => self.diffusion,
            Kind::Poly => self.poly,
            Kind::Well => 0,
        }
    }

    /// Above and below a contributor of `kind`.
    fn up(&self, kind: Kind) -> i64 {
        match kind {
            Kind::Diffusion => self.diffusion,
            Kind::Poly => self.poly + self.cap_growth,
            Kind::Well => 0,
        }
    }
}

/// A marker's band, and how far above its outer rows' offsets its bottom and
/// its top stand.
struct Band {
    shape: Shape,
    bottom: i64,
    top: i64,
}

/// A frame whose rows stand under one set of markers, as its bands read it:
/// its outer rows, by their index bottom up, and the least distance between
/// their offsets.
struct BandedFrame<'f> {
    tech: &'f Tech,
    prepared: &'f PreparedFrame<'f>,
    offsets: &'f [i64],
    bottom: usize,
    top: usize,
    least_span: i64,
    cap_growth: i64,
}

impl<'f> BandedFrame<'f> {
    fn of(
        given: &Given<'f>,
        prepared: &'f PreparedFrame<'f>,
        stacked: &'f StackedRows<'_>,
    ) -> Placing<BandedFrame<'f>> {
        let tech = given.tech;
        let (bottom, top) = (0, prepared.rows.len() - 1);
        // Outer rows' least distance: depends only on `built` (independent of
        // stated or solved gaps) so band edges depend on outer rows alone and
        // re-placing after a solve reproduces the exact band.
        let zeros = vec![0; stacked.built.len().saturating_sub(1)];
        let least_offsets = stacking::native_offsets_abutting(
            tech,
            given.least,
            &stacked.built,
            &zeros,
            &[],
            &stacked.groups,
        )?
        .0;
        let least_cap = tech.extension("poly", "diff")?;
        let cap_growth = tech
            .relaxed_end_cap()?
            .map_or(0, |relaxed| (relaxed - least_cap).max(0));
        Ok(BandedFrame {
            tech,
            prepared,
            offsets: &stacked.offsets,
            bottom,
            top,
            least_span: least_offsets[top] - least_offsets[bottom],
            cap_growth,
        })
    }

    /// The name of the row at `i`, bottom up.
    fn row_name(&self, i: usize) -> String {
        let rows = self.prepared.rows;
        rows[rows.len() - 1 - i].name()
    }

    /// Those of `shapes` that the bands enclose, by their `owners` and
    /// `edges`.
    fn contributors<'a>(
        &self,
        shapes: &'a [Shape],
        owners: &ByShape<String>,
        edges: &ByShape<Edges>,
    ) -> Placing<Vec<Contributor<'a>>> {
        let index_of = |name: &str| self.prepared.index_of(name);
        let mut contributors: Vec<Contributor<'_>> = Vec::new();
        for s in shapes {
            let kind = match s.layer.as_str() {
                "diff" | "tap" => Kind::Diffusion,
                "poly" => Kind::Poly,
                "nwell" => Kind::Well,
                _ => continue,
            };
            let (low, high) = if let Some(((lo, lo_c), (hi, hi_c))) = edges.get(s) {
                ((index_of(lo), *lo_c), (index_of(hi), *hi_c))
            } else if let Some(owner) = owners.get(s) {
                let i = index_of(owner);
                (
                    (i, s.rect.y0 - self.offsets[i]),
                    (i, s.rect.y1 - self.offsets[i]),
                )
            } else {
                return Err(Failure::Error(Error::Assertion(format!(
                    "contributor {} {} has neither owner nor edges",
                    s.layer, s.rect
                ))));
            };
            contributors.push(Contributor {
                layer: s.layer.as_str(),
                rect: s.rect,
                kind,
                low,
                high,
            });
        }
        Ok(contributors)
    }

    /// The band of `marker_name` over `contributors`, at least its layer's
    /// least width across and up.
    fn band(
        &self,
        marker_name: &str,
        enclosures: &Enclosures,
        contributors: &[Contributor<'_>],
    ) -> Placing<Band> {
        let tech = self.tech;
        let min_width = tech.layer(marker_name)?.min_width_nm;
        let raw_x0 = contributors
            .iter()
            .map(|c| c.rect.x0 - enclosures.across(c.kind))
            .min()
            .expect("non-empty contributors");
        let raw_x1 = contributors
            .iter()
            .map(|c| c.rect.x1 + enclosures.across(c.kind))
            .max()
            .expect("non-empty contributors");
        let mut x0 = tech.snap_down(raw_x0)?;
        let mut x1 = tech.snap_up(raw_x1)?;
        if x1 - x0 < min_width {
            let short = min_width - (x1 - x0);
            let grow = tech.snap_up(devices::ceil(short, 2)?)?;
            x0 -= grow;
            x1 += grow;
        }

        let raw_bottom = contributors
            .iter()
            .filter(|c| c.low.0 == self.bottom)
            .map(|c| c.low.1 - enclosures.up(c.kind))
            .min()
            .ok_or_else(|| {
                Failure::Error(Error::Assertion(format!(
                    "bottom row {} has no contributor for marker {marker_name}",
                    self.row_name(self.bottom)
                )))
            })?;
        let raw_top = contributors
            .iter()
            .filter(|c| c.high.0 == self.top)
            .map(|c| c.high.1 + enclosures.up(c.kind))
            .max()
            .ok_or_else(|| {
                Failure::Error(Error::Assertion(format!(
                    "top row {} has no contributor for marker {marker_name}",
                    self.row_name(self.top)
                )))
            })?;
        let mut bottom = tech.snap_down(raw_bottom)?;
        let mut top = tech.snap_up(raw_top)?;
        let min_height = self.least_span + top - bottom;
        if min_height < min_width {
            let short = min_width - min_height;
            let grow = tech.snap_up(devices::ceil(short, 2)?)?;
            bottom -= grow;
            top += grow;
        }

        let y0 = self.offsets[self.bottom] + bottom;
        let y1 = self.offsets[self.top] + top;
        Ok(Band {
            shape: Shape::new(marker_name, Rect::checked(x0, y0, x1, y1)?, ""),
            bottom,
            top,
        })
    }

    /// Refuse `band`, `marker_name`'s, where the rows leave its contributor
    /// `c` outside it, and record the bounds that keep `c` inside it as the
    /// rows move apart ([`record_bound`]).
    fn check_enclosed(
        &self,
        marker_name: &str,
        enclosures: &Enclosures,
        band: &Band,
        c: &Contributor<'_>,
        bounds: &mut Vec<Apart>,
    ) -> Placing<()> {
        let (bottom_name, top_name) = (self.row_name(self.bottom), self.row_name(self.top));
        let enc = enclosures.up(c.kind);
        if c.low.0 != self.bottom {
            let need = band.bottom - c.low.1 + enc;
            let actual_dist = self.offsets[c.low.0] - self.offsets[self.bottom];
            let row_name = self.row_name(c.low.0);
            if actual_dist < need {
                let shortfall = need - actual_dist;
                return refused(format!(
                    "row {row_name}'s {} shape {} breaks marker {marker_name}'s bottom edge \
                     by {shortfall} nm (needs {need} nm above bottom row {bottom_name}, \
                     placed at {actual_dist} nm)",
                    c.layer, c.rect
                ));
            }
            let reason = format!(
                "row {row_name} at least {} um above row {bottom_name}: keep {} inside \
                 marker {marker_name}'s bottom edge",
                format_g(true_divide(need, 1000)),
                c.layer
            );
            record_bound(bounds, bottom_name, row_name, need, reason);
        }
        if c.high.0 != self.top {
            let need = c.high.1 + enc - band.top;
            let actual_dist = self.offsets[self.top] - self.offsets[c.high.0];
            let row_name = self.row_name(c.high.0);
            if actual_dist < need {
                let shortfall = need - actual_dist;
                return refused(format!(
                    "row {row_name}'s {} shape {} breaks marker {marker_name}'s top edge by \
                     {shortfall} nm (needs {need} nm below top row {top_name}, placed at \
                     {actual_dist} nm)",
                    c.layer, c.rect
                ));
            }
            let reason = format!(
                "row {top_name} at least {} um above row {row_name}: keep {} inside marker \
                 {marker_name}'s top edge",
                format_g(true_divide(need, 1000)),
                c.layer
            );
            record_bound(bounds, row_name, top_name, need, reason);
        }
        Ok(())
    }
}

/// Record in `bounds` that row `upper` stands at least `need` above row
/// `lower`, one bound for each two rows, the largest.
fn record_bound(bounds: &mut Vec<Apart>, lower: String, upper: String, need: i64, reason: String) {
    if let Some(existing) = bounds
        .iter_mut()
        .find(|b| b.lower == lower && b.upper == upper)
    {
        if need > existing.least {
            existing.least = need;
            existing.reason = reason;
        }
    } else {
        bounds.push(Apart {
            lower,
            upper,
            least: need,
            reason,
        });
    }
}
