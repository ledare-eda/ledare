// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The gaps between rows that the symmetry statements keep each other's images:
//! the statements that hold them equal (`Alike`), and the refusal of pinned
//! ones that the rows place at other widths.

use std::collections::BTreeMap;

use placed_rust_proto::ledare::rows::{Rows, gap};
use statements_rust_proto::ledare::{Alike, AlikeGap, Statement, statement};
use stick_frontend::Span;
use stick_frontend::variant::{Id, Symmetry};

use super::Expander;
use crate::gaps;

/// Why the gaps that a statement keeps images are held equal, which the
/// sign-off table lists.
const ALIKE_WHY: &str = "the diagram's symmetry statements keep the gaps each other's images";

impl Expander<'_> {
    /// The gaps that the symmetry statements keep each other's images, each
    /// set of two or more held equal, by the rows' names, frame by frame.
    pub(in crate::expand) fn alike(&self) -> Vec<Statement> {
        let variant = self.variant;
        let mut found = Vec::new();
        for &frame in &variant.frames {
            let bands = gaps::bands(variant, frame);
            let name = |k: usize| variant.thing(bands[k]).label.clone().unwrap_or_default();
            for images in gaps::together(variant, frame, &bands, |s| self.paired(s)) {
                if images.len() < 2 {
                    continue;
                }
                let gaps = images
                    .iter()
                    .map(|&k| AlikeGap {
                        upper: name(k),
                        lower: name(k + 1),
                        ..Default::default()
                    })
                    .collect();
                found.push(Statement {
                    kind: Some(statement::Kind::Alike(Box::new(Alike {
                        gaps,
                        why: ALIKE_WHY.to_string(),
                        ..Default::default()
                    }))),
                    ..Default::default()
                });
            }
        }
        found
    }

    /// Whether `s`'s correspondence pairs nodes, which holds the gaps that it
    /// keeps each other's images.
    pub(super) fn paired(&self, s: &Symmetry) -> bool {
        self.paired.contains(&s.range)
    }

    /// The gaps between `rows`' rows, each by the rows above and below it
    /// (`row_gaps::adjacent`), and the sets of them that move together
    /// ([`gaps::together`]), by their places among those gaps; `None` where
    /// the placement states them otherwise.
    #[allow(clippy::type_complexity)]
    pub(super) fn placed_together(
        &self,
        rows: &Rows,
    ) -> Option<(Vec<(usize, usize)>, Vec<Vec<usize>>)> {
        let variant = self.variant;
        let placed = &rows.rows;
        let row_frames: Vec<&str> = placed.iter().map(|r| r.frame.as_str()).collect();
        let adjacent = row_gaps::adjacent(&row_frames);
        if adjacent.len() != rows.stated.len() {
            return None;
        }
        let index: BTreeMap<(usize, usize), usize> = adjacent
            .iter()
            .enumerate()
            .map(|(k, &pair)| (pair, k))
            .collect();
        let at: BTreeMap<&str, usize> = placed
            .iter()
            .enumerate()
            .map(|(i, r)| (r.name.as_str(), i))
            .collect();
        let mut together: Vec<Vec<usize>> = Vec::new();
        for &frame in &variant.frames {
            let frame_bands = gaps::bands(variant, frame);
            let row_of = |k: usize| {
                let label = variant.thing(frame_bands[k]).label.clone()?;
                at.get(label.as_str()).copied()
            };
            for images in gaps::together(variant, frame, &frame_bands, |s| self.paired(s)) {
                let set: Vec<usize> = images
                    .iter()
                    .filter_map(|&k| index.get(&(row_of(k)?, row_of(k + 1)?)).copied())
                    .collect();
                if !set.is_empty() {
                    together.push(set);
                }
            }
        }
        Some((adjacent, together))
    }

    /// Refuses each set of gaps that the statements keep each other's images
    /// that holds a pinned one, where the rows place its pinned gaps at
    /// different widths, or another wider than the pinned: the rows place a pinned gap at the
    /// greater of its length and what the rules ask, so two pinned images of
    /// different lengths may stand alike, and the widths as placed are what
    /// is compared. The lowering holds the others, held equal (`Alike`), as
    /// wide as the pinned one. Of a free gap between the two rows of a bound
    /// that a passive row keeps beyond its neighbour, which the lowering
    /// keeps itself (`Rows.beyond`), its least width after the lowering's
    /// discovery is compared (`row_gaps::floor`), not its width as placed,
    /// which the placement may have widened to hold the bound: the lowering
    /// holds the bound with every gap between its rows. And it refuses each
    /// such bound whose gaps the layout holds every one at a width, pinned or
    /// the image of a pinned one, too near together for the bound
    /// (decisions/routing.md, "A passive row's bound beyond its neighbour is
    /// the lowering's, ...").
    pub(in crate::expand) fn check_pinned(&mut self, rows: &Rows) {
        let variant = self.variant;
        let placed = &rows.rows;
        let Some((adjacent, together)) = self.placed_together(rows) else {
            return;
        };
        let width = |k: usize| {
            let (u, v) = adjacent[k];
            let top = placed[u].envelope.as_option().map_or(0, |e| e.y0);
            let bottom = placed[v].envelope.as_option().map_or(0, |e| e.y1);
            top - bottom
        };
        let pinned = |k: usize| matches!(rows.stated[k].gap, Some(gap::Gap::Nm(_)));
        let name = |k: usize| {
            let (u, v) = adjacent[k];
            format!(
                "the gap between `{}` and `{}`",
                placed[u].name, placed[v].name
            )
        };
        let gap_rows: Vec<row_gaps::Row<'_>> = placed
            .iter()
            .map(|r| {
                let e = r.envelope.as_option();
                row_gaps::Row {
                    name: &r.name,
                    offset: r.offset,
                    bottom: e.map_or(0, |e| e.y0),
                    top: e.map_or(0, |e| e.y1),
                }
            })
            .collect();
        let bounds: Vec<(&str, &str)> = rows
            .beyond
            .iter()
            .map(|b| (b.upper.as_str(), b.lower.as_str()))
            .collect();
        let bounded = row_gaps::bounded(&gap_rows, &adjacent, &bounds);
        // The least width of a gap after the lowering's discovery: as placed,
        // but a free one between a passive row's bound's two rows at least
        // its least and its stated least.
        let least_width = |k: usize| -> i64 {
            let (u, v) = adjacent[k];
            let stated = match rows.stated[k].gap {
                Some(gap::Gap::AtLeast(nm)) => Some(row_gaps::Stated::AtLeast(nm)),
                _ => Some(row_gaps::Stated::Pinned),
            };
            let (upper, lower) = (&gap_rows[u], &gap_rows[v]);
            let floor =
                row_gaps::floor(upper, lower, stated, rows.least.get(k).copied(), bounded[k]);
            i64::try_from(row_gaps::width_at(upper, lower, floor)).unwrap_or(i64::MAX)
        };
        // Where a gap is stated, or, of one that isn't, the statement of the
        // symmetry that holds it.
        let place = |k: usize| -> Span {
            let (u, v) = adjacent[k];
            let names = [placed[u].name.as_str(), placed[v].name.as_str()];
            variant
                .statements
                .iter()
                .find(|st| match st.kind {
                    stick_frontend::variant::StatementKind::LeastGap { a, b, .. }
                    | stick_frontend::variant::StatementKind::ExactGap { a, b, .. } => {
                        let label = |id: Id| {
                            variant
                                .thing(self.lines.band(id))
                                .label
                                .clone()
                                .unwrap_or_default()
                        };
                        let (x, y) = (label(a), label(b));
                        names.contains(&x.as_str()) && names.contains(&y.as_str()) && x != y
                    }
                    _ => false,
                })
                .map(|st| st.range)
                .unwrap_or_default()
        };
        let mut refused: Vec<(Span, String)> = Vec::new();
        for images in together.iter().filter(|images| images.len() > 1) {
            let held: Vec<usize> = images.iter().copied().filter(|&k| pinned(k)).collect();
            let Some(&first) = held.first() else {
                continue;
            };
            let at = width(first);
            if let Some(&other) = held.iter().find(|&&k| width(k) != at) {
                refused.push((
                    place(other),
                    format!(
                        "the symmetry statements keep {} and {} each other's images, but the rows \
                         place them {} nm and {at} nm apart, which the layout pins: state both \
                         {} nm, or each at least that",
                        name(other),
                        name(first),
                        width(other),
                        width(other).max(at)
                    ),
                ));
                continue;
            }
            for &k in images {
                if !pinned(k) && least_width(k) > at {
                    refused.push((
                        place(k),
                        format!(
                            "the rows place {} {} nm apart, by the rules or its `least_gap`, wider \
                             than its image under the symmetry statements, {}, which the layout \
                             pins at {at} nm: state that one at least {} nm, or let this one widen",
                            name(k),
                            least_width(k),
                            name(first),
                            least_width(k)
                        ),
                    ));
                }
            }
        }
        // Each passive row's bound beyond its neighbour whose gaps the layout
        // holds every one at a width, pinned or the image of a pinned one:
        // the rows between at those widths must stand its two rows as far
        // apart as it asks, as no gap between them may widen to hold it.
        let fixed = |k: usize| -> Option<(i64, usize)> {
            if pinned(k) {
                return Some((width(k), k));
            }
            together
                .iter()
                .find(|images| images.contains(&k))
                .and_then(|images| {
                    let first = *images.iter().find(|&&j| pinned(j))?;
                    Some((width(first), first))
                })
        };
        let at = |name: &str| gap_rows.iter().position(|r| r.name == name);
        for bound in &rows.beyond {
            let (Some(upper), Some(lower)) = (at(&bound.upper), at(&bound.lower)) else {
                continue;
            };
            let span: Vec<usize> = (0..adjacent.len())
                .filter(|&k| upper <= adjacent[k].0 && adjacent[k].1 <= lower)
                .collect();
            let held: Option<Vec<(i64, usize)>> = span.iter().map(|&k| fixed(k)).collect();
            let Some(held) = held.filter(|h| !h.is_empty()) else {
                continue;
            };
            let heights: i128 = (upper + 1..lower)
                .map(|r| i128::from(gap_rows[r].top) - i128::from(gap_rows[r].bottom))
                .sum();
            let have = held.iter().map(|&(w, _)| i128::from(w)).sum::<i128>() + heights;
            let need =
                row_gaps::width_at(&gap_rows[upper], &gap_rows[lower], i128::from(bound.least));
            if have < need {
                let (_, pin) = held[0];
                refused.push((
                    place(pin),
                    format!(
                        "the layout pins every gap between `{}` and `{}`, or holds it the image \
                         of a pinned one, {have} nm between them in all, where {}, {need} nm: \
                         let one of those gaps widen, or pin them wider",
                        bound.upper, bound.lower, bound.reason
                    ),
                ));
            }
        }
        for (range, message) in refused {
            self.fail(range, message);
        }
    }
}
