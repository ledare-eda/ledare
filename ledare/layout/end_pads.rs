//! G13's reading of the PDK's end-pad guideline at a cut (DMF.5 on
//! gf180mcuD): the ends of narrow lines at the cut, each with the pad that
//! the guideline asks for there (`candidates_at_cut`). One definition, which
//! G13 calls through `_core` (`relaxed_rules.end_pad_candidates_at_cut`) and
//! the routing lowering calls for the rooms that it keeps for the pads
//! (`via_rows::end_room`; decisions/authored_routing.md, "The lowering keeps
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

/// Connected metal polygons at a cut, as the end-pad guideline's deck
/// visits them: each seeded by the first rectangle left that shares area
/// with the cut, and grown by the rectangles that touch it, edges and
/// corners included.
pub fn landing_components(rects: &[Rect], cut: &Rect) -> Vec<Vec<Rect>> {
    let mut remaining: Vec<Rect> = rects.to_vec();
    let mut components = Vec::new();
    while let Some(at) = remaining.iter().position(|r| overlaps(r, cut)) {
        let seed = remaining.remove(at);
        let mut component = vec![seed];
        let mut pending = vec![seed];
        while let Some(near) = pending.pop() {
            let touches =
                |r: &Rect| r.x0 <= near.x1 && near.x0 <= r.x1 && r.y0 <= near.y1 && near.y0 <= r.y1;
            let joined: Vec<Rect> = remaining.iter().copied().filter(touches).collect();
            remaining.retain(|r| !touches(r));
            component.extend(joined.iter().copied());
            pending.extend(joined);
        }
        components.push(component);
    }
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
    let Some(excess) = tech.end_pad_reach(layer, cut_layer)? else {
        return Ok(Vec::new());
    };
    let least = tech.width(layer)?;
    let c = *cut;
    let mut result = Vec::new();
    for rects in landing_components(connected, &c) {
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
