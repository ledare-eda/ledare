// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! What a net's merged metal lacks against itself: a gap between two shapes
//! of one conductor that no fill closes (`unfilled`), and where it meets
//! itself corner to corner (`corners`).

use std::cell::OnceCell;
use std::collections::{BTreeMap, HashMap};
use std::convert::Infallible;

use failures::{Corner, CornerKind, Lacking, Unfilled};
use geometry::{Rect, covered};
use placing::Footprint;
use shapes::Shape;
use tech::Tech;

use super::separation::{At, Failed, Lacked, lacked};
#[cfg(test)]
use super::testing;

/// What the proof lacks where a net's merged metal on a conductor, its
/// routed shapes, the fills among them, and those drawn before the routing
/// (`base`, each its holder's), meets itself corner to corner nearer than
/// the layer's space outside it or its least width inside it, as the decks
/// find it (the crate `cornered`), at a corner of a routed shape: a lack of
/// the two shapes whose corners meet there, a fill's naming its objects, at
/// the point that the solve chose. Refused, net by net, by layer and then
/// net in sorted order, where the layer's width or space passes the 32
/// bits in which the decks take a distance, or a rectangle grown by the
/// larger of them, and by a nm at least, the 32 bits in which they take a
/// coordinate, where KLayout's checks would raise, give a wrong answer or
/// not return (decisions/routing.md, "The lowering's requests and
/// its results, ... are messages ...").
pub(super) fn corners(
    tech: &Tech,
    footprints: &[Footprint],
    base: &[Footprint],
    at: At,
) -> Result<Vec<Lacked>, Failed> {
    let routed = footprints.len();
    let all: Vec<&Footprint> = footprints.iter().chain(base).collect();
    let mut by: BTreeMap<(&str, &str), Vec<(usize, Rect)>> = BTreeMap::new();
    for (k, f) in all.iter().enumerate() {
        if !f.net.is_empty() && tech.is_conductor(&f.layer) {
            by.entry((f.layer.as_str(), f.net.as_str()))
                .or_default()
                .push((k, at(f).map_err(Failed::Layout)?.rect));
        }
    }
    let mut lacks = Vec::new();
    for (&(layer, net), shapes) in &by {
        if !shapes.iter().any(|&(k, _)| k < routed) {
            continue;
        }
        let (space, least) = (tech.space(layer, None)?, tech.width(layer)?);
        // KLayout, which the decks run, takes a distance in 32 bits
        // unsigned and coordinates in 32 bits, as GDSII does. Its checks
        // reach past each box, a space check by its space, a width check by
        // up to its width and by a nm at least, where its answers are wrong
        // or never come once they pass 32 bits.
        for (what, figure) in [("width", least), ("space", space)] {
            if u32::try_from(figure).is_err() {
                return Err(Failed::Layout(format!(
                    "{layer} ({net}): its least {what}, {figure} nm, past the 32 bits in which \
                     the decks take a distance"
                )));
            }
        }
        let reach = i128::from(least.max(space).max(1));
        let within = |r: &Rect| {
            let low = i128::from(r.x0.min(r.y0)) - reach;
            let high = i128::from(r.x1.max(r.y1)) + reach;
            low >= i128::from(i32::MIN) && high <= i128::from(i32::MAX)
        };
        if let Some((_, r)) = shapes.iter().find(|(_, r)| !within(r)) {
            return Err(Failed::Layout(format!(
                "{layer} ({net}): {r}, with the rules' {reach} nm around it, past the 32 bits in \
                 which the decks take a coordinate"
            )));
        }
        let rects: Vec<Rect> = shapes.iter().map(|&(_, r)| r).collect();
        for meeting in cornered::cornered(&rects, least, space) {
            let ends = [meeting.first, meeting.second].map(|point| {
                let mut on: Vec<usize> = shapes
                    .iter()
                    .filter(|(_, r)| on_boundary(point, r))
                    .map(|&(k, _)| k)
                    .collect();
                // The routed shapes first, each kind in its order (a
                // stable sort): the lack names the first.
                on.sort_by_key(|&k| k >= routed);
                on
            });
            if ends.iter().any(Vec::is_empty) || !ends.iter().flatten().any(|&k| k < routed) {
                continue;
            }
            let (a, mut b) = (ends[0][0], ends[1][0]);
            if a == b {
                // The metal touches itself at a corner of one shape: the
                // other shape there.
                match ends[1].iter().find(|&&k| k != a) {
                    Some(&other) => b = other,
                    None => continue,
                }
            }
            let corner = Corner {
                first: all[a].owner.clone(),
                second: all[b].owner.clone(),
                layer: layer.into(),
                net: net.into(),
                distance: i64::try_from(placing::rounded_root(squared(
                    meeting.first,
                    meeting.second,
                )))
                .expect("a meeting nearer than the rules' 32-bit distances"),
                kind: match meeting.kind {
                    cornered::Kind::Width => CornerKind::Width,
                    cornered::Kind::Space => CornerKind::Space,
                },
                figure: match meeting.kind {
                    cornered::Kind::Width => least,
                    cornered::Kind::Space => space,
                },
            };
            lacks.extend(lacked(all[a], all[b], Lacking::Corner(corner)));
        }
    }
    Ok(lacks)
}

/// The square of the distance between points `a` and `b`, exact: the
/// corners that a meeting of a net's metal with itself stands between.
fn squared(a: (i64, i64), b: (i64, i64)) -> u128 {
    let dx = (i128::from(a.0) - i128::from(b.0)).unsigned_abs();
    let dy = (i128::from(a.1) - i128::from(b.1)).unsigned_abs();
    dx * dx + dy * dy
}

/// Whether `point` is on `r`'s edge.
fn on_boundary(point: (i64, i64), r: &Rect) -> bool {
    let (x, y) = point;
    let inside = r.x0 <= x && x <= r.x1 && r.y0 <= y && y <= r.y1;
    inside && (x == r.x0 || x == r.x1 || y == r.y0 || y == r.y1)
}

/// Each net's metal on each layer as the solve placed it, the routing's
/// footprints, fills among them, and the shapes drawn before the routing,
/// which `unfilled` reads only where two shapes of one conductor face each
/// other across a gap, and so gathers once, at the first.
pub(super) struct Metal<'a> {
    footprints: &'a [Footprint],
    base_shapes: &'a [Shape],
    at: At<'a>,
    by: OnceCell<HashMap<(String, String), Vec<Rect>>>,
}

impl<'a> Metal<'a> {
    pub(super) fn new(
        footprints: &'a [Footprint],
        base_shapes: &'a [Shape],
        at: At<'a>,
    ) -> Metal<'a> {
        Metal {
            footprints,
            base_shapes,
            at,
            by: OnceCell::new(),
        }
    }

    /// The net's metal on `layer` that overlaps `strip`; refused where a
    /// footprint, the first time, passes 64 bits (`Footprint::shape`).
    fn near(&self, layer: &str, net: &str, strip: &Rect) -> Result<Vec<Rect>, Failed> {
        if self.by.get().is_none() {
            let mut by: HashMap<(String, String), Vec<Rect>> = HashMap::new();
            let drawn: Vec<Shape> = self
                .footprints
                .iter()
                .map(|f| (self.at)(f))
                .collect::<Result<_, _>>()
                .map_err(Failed::Layout)?;
            for shape in drawn.into_iter().chain(self.base_shapes.iter().cloned()) {
                by.entry((shape.layer.clone(), shape.net.clone()))
                    .or_default()
                    .push(shape.rect);
            }
            let _ = self.by.set(by);
        }
        let by = self.by.get().expect("set above");
        Ok(by
            .get(&(layer.to_string(), net.to_string()))
            .map(|rects| {
                rects
                    .iter()
                    .filter(|r| r.overlaps(strip))
                    .copied()
                    .collect()
            })
            .unwrap_or_default())
    }
}

/// Nothing, if `a` and `b`, which the proof takes as one conductor, leave
/// no gap between them that the fills don't close; else what it lacks,
/// with what it says of them: where the solve put them, on a conductor,
/// they face each other along x or y across a gap under the layer's space,
/// or the wide metal's, which the net's metal, routed, the fills among it,
/// or drawn before the routing (`metal`), doesn't cover. A width past the
/// 64 bits in which the rules take it is refused before they take it;
/// their common extent across the gap is exact past 64 bits too
/// (`placing::facing_gap`), and narrowed only where it is under the
/// layer's least width, which 64 bits hold.
pub(super) fn unfilled(
    tech: &Tech,
    a: &Footprint,
    b: &Footprint,
    at: At,
    metal: &Metal,
) -> Result<Vec<Lacked>, Failed> {
    let layer = &a.layer;
    if *layer != b.layer || a.net != b.net || !tech.is_conductor(layer) {
        return Ok(Vec::new());
    }
    let (r, s) = (
        at(a).map_err(Failed::Layout)?.rect,
        at(b).map_err(Failed::Layout)?.rect,
    );
    let what = |f: &Footprint, rect: &Rect| {
        #[cfg(test)]
        testing::count(|c| c.labels += 1);
        format!(
            "the proof of {} and {}: {}'s {} {rect}",
            a.owner, b.owner, f.owner, f.layer
        )
    };
    let space = tech
        .space(layer, None)?
        .max(placing::wide_space_of(
            tech,
            layer,
            placing::narrowest(&r),
            || what(a, &r),
        )?)
        .max(placing::wide_space_of(
            tech,
            layer,
            placing::narrowest(&s),
            || what(b, &s),
        )?);
    let Some(found) = placing::facing_gap(&r, &s, space) else {
        return Ok(Vec::new());
    };
    let near = metal.near(layer, &a.net, &found.strip)?;
    if covered(&found.strip, near.into_iter().map(Ok::<Rect, Infallible>))
        .unwrap_or_else(|e| match e {})
    {
        return Ok(Vec::new());
    }
    let least = tech.width(layer)?;
    let unfilled = Unfilled {
        first: a.object().to_string(),
        first_net: a.net.clone(),
        second: b.object().to_string(),
        second_net: b.net.clone(),
        layer: layer.clone(),
        gap: found.gap,
        space,
        fill: (!a.of.is_empty() && !a.is_cover()) || (!b.of.is_empty() && !b.is_cover()),
        across: (found.across < i128::from(least))
            .then(|| i64::try_from(found.across).expect("an extent under a 64-bit width")),
        least,
    };
    Ok(lacked(a, b, Lacking::Unfilled(unfilled)))
}

#[cfg(test)]
#[path = "merged_metal_tests.rs"]
mod tests;
