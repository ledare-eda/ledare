// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The room that the pads which G13 draws at a via's cuts take on a metal
//! (`end_room`), by the wires that leave the via there and the routing that
//! they lead to (`Leaving`).

use exact::floor_div_wide;
use geometry::Rect;
use graph_rust_proto::ledare::routing::Via;
use placing::Region;
use results::Way;
use shapes::Shape;
use tech::Tech;

use crate::Error;

/// A wire that leaves a via on a metal (`Leaving`), as the IR states it
/// before the solve: the axis that it runs along, whether it leaves forward,
/// right or up, and its width, exact where a width states it and else its
/// layer's least; and the routing that it leads to on the metal, which may
/// stand at G13's far station wherever the solve sets it (`far`, `open`;
/// decisions/routing.md, "The lowering keeps the room of the end
/// pad ..."): the spans across the line of the metal that holds the line
/// there, about the via's point, the vias' pads and the lines that go on
/// along it; and whether metal of its own may reach any distance below and
/// above the line there (`open`), as a line that turns off it, or native
/// metal, does.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Leaving {
    pub along: Way,
    pub forward: bool,
    pub width: i64,
    pub far: Vec<(i64, i64)>,
    pub open: (bool, bool),
}

/// How far past a cut the end-pad guideline's reading looks for the line
/// that goes on (`end_pads::REMOTE`).
const REMOTE: i64 = end_pads::REMOTE;

/// The most spans of the routing that a wire leads to that `end_room`
/// reads each subset of; past it, the metal may reach anywhere.
const SUBSETS: usize = 6;

/// A rectangle `along` and `across` `axis`.
fn rect_of(axis: Way, along: (i64, i64), across: (i64, i64)) -> Rect {
    if axis == Way::X {
        Rect::new(along.0, across.0, along.1, across.1)
    } else {
        Rect::new(across.0, along.0, across.1, along.1)
    }
}

/// A rectangle's span along `axis` and across it.
fn rect_spans(r: &Rect, axis: Way) -> ((i64, i64), (i64, i64)) {
    if axis == Way::X {
        ((r.x0, r.x1), (r.y0, r.y1))
    } else {
        ((r.y0, r.y1), (r.x0, r.x1))
    }
}

/// A span `width` wide about 0, its extra nanometer high, as a wire about
/// its point is drawn.
fn about(width: i64) -> (i64, i64) {
    (-width.div_euclid(2), width - width.div_euclid(2))
}

/// The room of the pads that G13 draws at `via`'s cuts on `layer`
/// (`end_room`), among the via's shapes about its point at one of its rooms
/// for its cuts (`pads`, its pads and cuts), with the wires that the IR
/// says leave it there and the routing that they lead to (`leaving`): the
/// box of its pads on the layer and of each pad that G13's reading
/// (`end_pads::candidates_at_cut`, which G13 calls too) asks at a cut of the
/// via's whose metal the PDK's end-pad guideline names, at every metal that
/// may stand at the reading's far station, 500 nm past the cut, on a side
/// where a wire leaves. The via's pads stand as they are, and each wire
/// from the via's point on, as drawn and as G13 widens it where it is the
/// least wide (`Tech::relaxed_width`), past the station; at the station,
/// each subset of the spans of the routing that the wires lead to, and
/// where that routing may reach off the line, a span from the line as far
/// as the reading pads, twice the cut's width from the lower of the cut's
/// centre and the drawn wire's edge: every metal through the cut's centre
/// at the station holds the line (a wire there holds the drawn wire, as
/// the lowering draws a wire past its ends by half its width, or the wider
/// wire that turns off at its end, or a via's pads about its point on the
/// line), so that no wider span of it is padded. The room is that box
/// grown on every side by as much as G13's width pass widens each edge of
/// a least-wide line of the layer toward the pad (`Tech::end_room_growth`),
/// before it reads the pads, so that a line of another net that it widens
/// toward the pad still leaves the pad its space; rounded out to the grid.
/// None where G13 asks for no pad, or the via has no pad on the layer. No
/// room for G13's relaxed enclosures, nor for its relaxed widths elsewhere
/// along the line, which are later stages; nor for metal of the net's that
/// no wire of the via leads to, as a loop of its routing that comes back to
/// the via's far station or to the station on its other side
/// (decisions/routing.md, "The lowering keeps the room of the end
/// pad ...").
pub fn end_room(
    tech: &Tech,
    via: &Via,
    pads: &[Shape],
    layer: &str,
    leaving: &[Leaving],
) -> Result<Option<Shape>, Error> {
    let on: Vec<&Shape> = pads.iter().filter(|s| s.layer == layer).collect();
    let Some(first) = on.first() else {
        return Ok(None);
    };
    let net = first.net.clone();
    let own: Vec<Rect> = on.iter().map(|s| s.rect).collect();
    let mut rects: Vec<Rect> = own.clone();
    let least = tech.width(layer)?;
    let relaxed = tech.relaxed_width(layer)?.unwrap_or(least);
    let grid = i128::from(tech.grid());
    let widening = widening(tech, layer)?;
    // Past every pad of the via's and its far stations.
    let reach_out = pads
        .iter()
        .flat_map(|s| [s.rect.x0, s.rect.y0, s.rect.x1, s.rect.y1])
        .map(i64::abs)
        .max()
        .unwrap_or(0)
        + 2 * REMOTE
        + 1000;
    // Each wire as drawn and as G13 widens it.
    let widths = |w: &Leaving, widened: bool| -> i64 {
        if widened && w.width == least {
            relaxed
        } else {
            w.width
        }
    };
    let wire = |w: &Leaving, widened: bool| -> Rect {
        let width = widths(w, widened);
        let (low, high) = about(width);
        let along = if w.forward {
            (low, reach_out)
        } else {
            (-reach_out, high)
        };
        rect_of(w.along, along, (low, high))
    };
    let mut padded = false;
    let cuts = &tech.pdk().layout.cuts;
    for index in tech.stack(&via.bottom, &via.top)? {
        let cut = &cuts[index];
        if tech.end_pad_reach(layer, &cut.name)?.is_none() {
            continue;
        }
        for c in pads.iter().filter(|s| s.layer == cut.name) {
            for widened in [false, true] {
                let mut base = own.clone();
                base.extend(leaving.iter().map(|w| wire(w, widened)));
                let mut configurations = vec![base.clone()];
                for axis in [Way::X, Way::Y] {
                    let ((low, high), (across_low, across_high)) = rect_spans(&c.rect, axis);
                    let center = (across_low + across_high).div_euclid(2);
                    let wide = 2 * (across_high - across_low);
                    for forward in [false, true] {
                        let side: Vec<&Leaving> = leaving
                            .iter()
                            .filter(|w| w.along == axis && w.forward == forward)
                            .collect();
                        if side.is_empty() {
                            continue;
                        }
                        let station = if forward { high + REMOTE } else { low - REMOTE };
                        let at = (station, station + 1);
                        // The drawn wire that the station's metal holds at
                        // least, the narrowest of the side's.
                        let held = side
                            .iter()
                            .map(|w| about(w.width))
                            .fold((i64::MIN, i64::MAX), |(l, h), (low, high)| {
                                (l.max(low), h.min(high))
                            });
                        let mut far: Vec<(i64, i64)> = Vec::new();
                        let (mut open_low, mut open_high) = (false, false);
                        for w in &side {
                            for &(l, h) in &w.far {
                                let span = (l.min(0), h.max(0));
                                if !far.contains(&span) {
                                    far.push(span);
                                }
                            }
                            open_low |= w.open.0;
                            open_high |= w.open.1;
                        }
                        if far.len() > SUBSETS {
                            (open_low, open_high) = (true, true);
                            far.clear();
                        }
                        for subset in 1..(1usize << far.len()) {
                            let mut config = base.clone();
                            for (k, &span) in far.iter().enumerate() {
                                if subset & (1 << k) != 0 {
                                    config.push(rect_of(axis, at, span));
                                }
                            }
                            configurations.push(config);
                        }
                        if open_high {
                            let from = held.0.min(center);
                            let mut config = base.clone();
                            config.push(rect_of(axis, at, (from, from + wide)));
                            configurations.push(config);
                        }
                        if open_low {
                            let to = held.1.max(center);
                            let mut config = base.clone();
                            config.push(rect_of(axis, at, (to - wide, to)));
                            configurations.push(config);
                        }
                    }
                }
                for config in &configurations {
                    for found in
                        end_pads::candidates_at_cut(tech, &cut.name, &c.rect, layer, config)?
                    {
                        padded = true;
                        let r = Region::of(&found.pad);
                        let grown = Region {
                            x0: r.x0 - widening,
                            y0: r.y0 - widening,
                            x1: r.x1 + widening,
                            y1: r.y1 + widening,
                        };
                        rects.push(held_rect(via, layer, &grown)?);
                    }
                }
            }
        }
    }
    if !padded {
        return Ok(None);
    }
    let bounds = Rect::bounding(rects).expect("the via's pads on the layer");
    let out = |value: i64, low: bool| -> i128 {
        let value = i128::from(value);
        if low {
            floor_div_wide(value, grid) * grid
        } else {
            -floor_div_wide(-value, grid) * grid
        }
    };
    let snapped = Region {
        x0: out(bounds.x0, true),
        y0: out(bounds.y0, true),
        x1: out(bounds.x1, false),
        y1: out(bounds.y1, false),
    };
    Ok(Some(Shape::new(
        layer,
        held_rect(via, layer, &snapped)?,
        &net,
    )))
}

/// How far a room of an end pad on `layer` reaches past the pad
/// (`Tech::end_room_growth`), as the rooms' arithmetic takes it.
pub fn widening(tech: &Tech, layer: &str) -> Result<i128, Error> {
    Ok(i128::from(tech.end_room_growth(layer)?))
}

/// `region`, a room of `via`'s end pads on `layer`, as a rectangle:
/// refused past the 64 bits in which a shape holds its rectangle, a
/// restriction of the input (decisions/routing.md, "The
/// lowering's requests and its results, ... are messages ...").
fn held_rect(via: &Via, layer: &str, region: &Region) -> Result<Rect, Error> {
    let edge = |value: i128| {
        i64::try_from(value).map_err(|_| {
            Error::Layout(format!(
                "{}: the room of its end pads on {layer}, an edge at {value} nm, past the 64 \
                 bits in which a shape holds its rectangle",
                via.name
            ))
        })
    };
    Ok(Rect::new(
        edge(region.x0)?,
        edge(region.y0)?,
        edge(region.x1)?,
        edge(region.y1)?,
    ))
}

#[cfg(test)]
#[path = "end_rooms_tests.rs"]
mod tests;
