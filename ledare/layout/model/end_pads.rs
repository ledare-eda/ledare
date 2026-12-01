// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! G13's reading of the PDK's end-pad guideline at a cut (DMF.5 on
//! gf180mcuD): the ends of narrow lines at the cut, each with the pad that
//! the guideline asks for there (`candidates_at_cut`). One definition, which
//! G13's end pads read (the crate `relaxed_fill`'s `end_pad_candidates`) and
//! the routing lowering calls for the rooms that it keeps for the pads
//! (`via_rows::end_room`; decisions/routing.md, "The lowering keeps
//! the room of the end pad ..."), so that the two read the guideline alike.
//!
//! What the reading can ask, whatever metal stands at its stations, is what
//! the rooms rest on: a pad stands along the line over the cut, by the
//! reach (`Tech::end_pad_reach`) either side, and across it over the
//! line's span at its far station, by the reach either side, a span that
//! holds the cut's centre and is at most twice the cut's width.

use geometry::Rect;
use tech::{Error, Tech};

/// How far past a cut the reading looks for the line that goes on
/// (`REMOTE`); from how near the cut, on the other side, the line's metal
/// must keep away (`CORRIDOR`), out to `REMOTE`; and how far beside the cut
/// the corridor reaches (`BESIDE`).
pub const REMOTE: i64 = 500;
pub const CORRIDOR: i64 = 150;
pub const BESIDE: i64 = 1000;

/// The end of a narrow line at a cut that the guideline reads (`line`), and
/// the pad that it asks for there (`pad`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Candidate {
    pub line: Rect,
    pub pad: Rect,
}

/// The merged conductor span through a cut's centre at one station: one
/// whose edge is at the centre is through it, as the deck's span is, so
/// that a gate whose edge stands under its head's contact's centre is the
/// contact's line on either side of the cell's mirror axis.
pub fn span_at(rects: &[Rect], center: i64, station: i64, vertical: bool) -> Option<(i64, i64)> {
    let mut intervals: Vec<(i64, i64)> = rects
        .iter()
        .filter(|r| {
            if vertical {
                r.y0 <= station && station < r.y1
            } else {
                r.x0 <= station && station < r.x1
            }
        })
        .map(|r| if vertical { (r.x0, r.x1) } else { (r.y0, r.y1) })
        .collect();
    intervals.sort();
    let mut merged: Vec<(i64, i64)> = Vec::new();
    for (low, high) in intervals {
        match merged.last_mut() {
            Some(last) if low <= last.1 => last.1 = last.1.max(high),
            _ => merged.push((low, high)),
        }
    }
    merged
        .into_iter()
        .find(|&(low, high)| low <= center && center <= high)
}

/// Whether two rectangles share area.
fn overlaps(a: &Rect, b: &Rect) -> bool {
    a.x0 < b.x1 && b.x0 < a.x1 && a.y0 < b.y1 && b.y0 < a.y1
}

/// Whether two rectangles touch, edges and corners included.
fn touches(a: &Rect, b: &Rect) -> bool {
    a.x0 <= b.x1 && b.x0 <= a.x1 && a.y0 <= b.y1 && b.y0 <= a.y1
}

#[cfg(test)]
thread_local! {
    /// The steps that `landing_components` took on this thread: the
    /// sweep's, each pair of boxes that it found, and each rectangle that a
    /// box's taking read, which the tests count.
    pub(crate) static LOOKS: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

/// Counts `steps` of `landing_components`' work (`LOOKS`).
fn looked(_steps: usize) {
    #[cfg(test)]
    LOOKS.with(|looks| looks.set(looks.get() + _steps));
}

/// Connected metal polygons at a cut, as the end-pad guideline's deck
/// visits them: each seeded by the first rectangle left that shares area
/// with the cut, and grown by the rectangles that touch it, edges and
/// corners included, each component's in the order in which they were
/// found, those that a rectangle adds in their order. The ordinary
/// rectangles left that touch one are taken from an index of them
/// (`meeting::Taking`), each once, so that the work is bounded by the
/// rectangles, a few lookups of its trees each, however much they overlap:
/// where a scan of every rectangle left for each one made a large net's
/// reading cubic, a grid's squares read each rectangle in them for each
/// (commit 6ccc798ba), and the sweep's pairs of rectangles that all meet were
/// every pair (its re-check). An inverted rectangle, as `Rect::new` allows,
/// touches what covers its span, which the index's boxes don't read: the
/// inverted are kept apart, a list that each rectangle reached reads by the
/// touch predicate, and one reached reads the ordinary that meet its span,
/// taking those that cover it, so that no pair of them is held.
pub fn landing_components(rects: &[Rect], cut: &Rect) -> Vec<Vec<Rect>> {
    let seeds: Vec<usize> = (0..rects.len())
        .filter(|&place| overlaps(&rects[place], cut))
        .collect();
    let mut components = Vec::new();
    // Nothing built where nothing seeds a component.
    if seeds.is_empty() {
        return components;
    }
    let inverted = |r: &Rect| r.x0 > r.x1 || r.y0 > r.y1;
    let ordinary: Vec<usize> = (0..rects.len())
        .filter(|&place| !inverted(&rects[place]))
        .collect();
    let mut id_of: Vec<Option<usize>> = vec![None; rects.len()];
    for (id, &place) in ordinary.iter().enumerate() {
        id_of[place] = Some(id);
    }
    let boxes: Vec<Rect> = ordinary.iter().map(|&place| rects[place]).collect();
    let mut taking = meeting::Taking::new(&boxes);
    let mut apart: Vec<usize> = (0..rects.len())
        .filter(|&place| inverted(&rects[place]))
        .collect();
    let mut left = vec![true; rects.len()];
    for seed in seeds {
        if !std::mem::replace(&mut left[seed], false) {
            continue;
        }
        if let Some(id) = id_of[seed] {
            taking.remove(id);
        }
        let mut component = vec![rects[seed]];
        let mut pending = vec![seed];
        while let Some(near) = pending.pop() {
            let r = rects[near];
            let mut joined: Vec<usize> = Vec::new();
            if inverted(&r) {
                for id in taking.meeting(&meeting::spanned(&r)) {
                    let place = ordinary[id];
                    if touches(&rects[place], &r) {
                        taking.remove(id);
                        left[place] = false;
                        joined.push(place);
                    }
                }
            } else {
                for id in taking.take(&r) {
                    left[ordinary[id]] = false;
                    joined.push(ordinary[id]);
                }
            }
            looked(apart.len());
            apart.retain(|&place| {
                if touches(&rects[place], &r) {
                    left[place] = false;
                    joined.push(place);
                }
                left[place]
            });
            joined.sort_unstable();
            component.extend(joined.iter().map(|&place| rects[place]));
            pending.extend(joined);
        }
        components.push(component);
    }
    looked(taking.steps());
    components
}

/// The ends of narrow lines of `layer` at the cut `cut` of layer
/// `cut_layer`, among `connected`, the cut's net's metal of `layer`, as the
/// PDK's end-pad guideline reads them, each with the pad that it asks for
/// there: the end of a line at most twice the cut's width, its span at the
/// station `REMOTE` past the cut on one side alone, through the cut's
/// centre, and the line's metal on the other side keeping `CORRIDOR` from
/// the cut; its pad the cut along the line and the span across it, each
/// widened by the cut's end enclosure on each side (`Tech::end_pad_reach`),
/// and at least the layer's least wide. None where the guideline asks for
/// no pad of `layer` at the cut.
pub fn candidates_at_cut(
    tech: &Tech,
    cut_layer: &str,
    cut: &Rect,
    layer: &str,
    connected: &[Rect],
) -> Result<Vec<Candidate>, Error> {
    candidates_among(tech, cut_layer, cut, layer, || {
        landing_components(connected, cut)
    })
}

/// `candidates_at_cut` among the components at the cut that `components`
/// gives, as `landing_components` grows them, in its order: the reading
/// reads each component's spans and whether any of it stands in the
/// corridor, not its rectangles' order, so a caller that holds its net's
/// components, as the pads' rounds do, gives them as it holds them, and
/// no component is grown again at each cut. Asked for only where the
/// guideline asks a pad of `layer` at the cut.
pub fn candidates_among(
    tech: &Tech,
    cut_layer: &str,
    cut: &Rect,
    layer: &str,
    components: impl FnOnce() -> Vec<Vec<Rect>>,
) -> Result<Vec<Candidate>, Error> {
    let Some(excess) = tech.end_pad_reach(layer, cut_layer)? else {
        return Ok(Vec::new());
    };
    let least = tech.width(layer)?;
    let c = *cut;
    let mut result = Vec::new();
    for rects in components() {
        for vertical in [true, false] {
            let center = if vertical { c.cx() } else { c.cy() };
            let at = if vertical { c.cy() } else { c.cx() };
            let first = if vertical {
                c.y0 - REMOTE
            } else {
                c.x0 - REMOTE
            };
            let last = if vertical {
                c.y1 + REMOTE
            } else {
                c.x1 + REMOTE
            };
            let near = span_at(&rects, center, at, vertical);
            let remote = [
                span_at(&rects, center, first, vertical),
                span_at(&rects, center, last, vertical),
            ];
            let Some(near) = near else {
                continue;
            };
            let span = match remote {
                [Some(span), None] | [None, Some(span)] => span,
                _ => continue,
            };
            let cut_width = if vertical { c.width() } else { c.height() };
            if span.1 - span.0 > 2 * cut_width {
                continue;
            }
            if span.0 - near.0 >= excess && near.1 - span.1 >= excess {
                continue;
            }
            // The far side must end within 150 nm of the cut, as the
            // package's end-landing reading requires.
            let continuing_after = remote[0].is_some();
            let end = if continuing_after { first } else { last };
            let (corridor, line, pad) = if vertical {
                (
                    if continuing_after {
                        Rect::new(c.x0 - BESIDE, c.y1 + CORRIDOR, c.x1 + BESIDE, c.y1 + REMOTE)
                    } else {
                        Rect::new(c.x0 - BESIDE, c.y0 - REMOTE, c.x1 + BESIDE, c.y0 - CORRIDOR)
                    },
                    Rect::new(span.0, c.y0.min(end), span.1, c.y1.max(end)),
                    Rect::new(
                        span.0 - excess,
                        c.y0 - excess,
                        span.1 + excess,
                        c.y1 + excess,
                    ),
                )
            } else {
                (
                    if continuing_after {
                        Rect::new(c.x1 + CORRIDOR, c.y0 - BESIDE, c.x1 + REMOTE, c.y1 + BESIDE)
                    } else {
                        Rect::new(c.x0 - REMOTE, c.y0 - BESIDE, c.x0 - CORRIDOR, c.y1 + BESIDE)
                    },
                    Rect::new(c.x0.min(end), span.0, c.x1.max(end), span.1),
                    Rect::new(
                        c.x0 - excess,
                        span.0 - excess,
                        c.x1 + excess,
                        span.1 + excess,
                    ),
                )
            };
            if rects.iter().any(|r| overlaps(r, &corridor)) {
                continue;
            }
            let mut pad = pad;
            if pad.width() < least {
                pad = centered(pad.cx(), pad.cy(), least, pad.height());
            }
            if pad.height() < least {
                pad = centered(pad.cx(), pad.cy(), pad.width(), least);
            }
            result.push(Candidate { line, pad });
        }
    }
    Ok(result)
}

/// A rectangle of a positive size centred on (x, y), as Python's
/// `Rect.centered` makes it.
fn centered(x: i64, y: i64, width: i64, height: i64) -> Rect {
    Rect::centered(x, y, width, height).expect("a pad of a positive size")
}

#[cfg(test)]
#[path = "end_pads_tests.rs"]
mod tests;
