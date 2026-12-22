// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! G13's pads at cuts, but for their rounds (the old relaxed_rules.py's
//! `end_pads`): the landings that the end-pad guideline and the relaxed
//! enclosures read at a cut (`end_pad_candidates`, `enclosure_candidates`),
//! where another drawing's metal draws a landing (`landings`), what stops a
//! pad (`pad_blocker`), and the same-net fill that closes the notches that a
//! pad would leave beside more of its net (`notch_fill`), with the readings
//! that it shares with the end caps and the pads' rounds (`notched`,
//! `same_near`, `poly_blocked`, `over_gate`, `on_pin`). The drawing program's
//! passes call these (draw/finishing_relaxed/passes.rs), and the sign-off's
//! records its `draws_end` (proposals/done/layout_in_rust.md, step 4; decisions/
//! layout_library.md, "A finished cell draws G13's wider metal lines ...").
//!
//! Each answer is the old relaxed_rules.py's on the same shapes, its words and its
//! order. A shape that the room keeps is the crate `relaxed_room`'s `Kept`,
//! which compares as Python's `Shape` does, its source aside; of shapes that
//! `_shape_key` orders alike, a drawn one comes before a relaxed strip,
//! where Python's set gave them in its hash's order, which changes from one
//! process to the next (`same_near`).

use std::cmp::Ordering;
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};

use geometry::{Rect, Side};
use joined::{Joined, Pieces, Token};
use meeting::spanned;
use relaxed_room::{
    Failure, Kept, Metal, Near, PLATE_SPACE, Room, WIDE_STUB_SPACE, argument, edge, offsets, reach,
    rect, squared, strip,
};
use tech::Tech;

/// Why a pad goes without, beside the measured blockers.
pub const COVERED: &str = "already covered";

/// How far past `cut` a shape of a conductor may stand and still satisfy
/// `draws_end` for an end of a narrow line at `cut`: `REMOTE` (500 nm) along
/// the line, and up to twice the cut's span across it (since a narrow line
/// holds the cut's centre and is at most twice the cut's width).
pub fn end_pad_reach(cut: &Rect) -> i128 {
    let span = cut.spans().0.max(cut.spans().1);
    i128::from(end_pads::REMOTE).max(2 * span)
}

/// How far from `cut` an added same-net shape can directly alter an end-pad
/// reading (far station, narrow-line width, or opposite-side corridor).
pub fn end_pad_window(cut: &Rect) -> i128 {
    end_pad_reach(cut).max(i128::from(end_pads::BESIDE))
}
pub const POLY_TO_COMP: &str = "poly-to-diffusion spacing";
/// Why the same-net fill doesn't close a pad's notch, each a clause that
/// follows the old relaxed_rules.py's `NOTCH`.
pub const CORNER_NOTCH: &str = ", at a corner, which no fill of the gap closes";
pub const NARROW_NOTCH: &str = ", over a run narrower than a line, too short to fill";
pub const FILL_NOTCH: &str = ", whose fill would leave notches of its own";
pub const FILL_NECK: &str = ", whose fill would make a narrow corner";
pub const FILL_ROOM: &str = ", whose fill has no room beside other nets";
pub const FILL_COMP: &str = ", whose fill would stand too near diffusion";
pub const FILL_PLATE: &str = ", beside a capacitor's bottom plate, which a fill would join";
pub const FILL_PLATE_SPACE: &str = ", whose fill would stand within the MIM plate's space";
pub const FILL_WIDE_STUB_SPACE: &str = ", whose fill would stand within the wide metal's space";
pub const FILL_GATE: &str = ", whose fill would stand over a transistor's gate";
pub const FILL_APART: &str = ", beside more of its net that its layer doesn't join it to, which \
                              a fill would join there";

/// A shape as the joined pieces read it.
fn joined_shape(k: &Kept) -> joined::Shape {
    joined::Shape {
        layer: k.layer.clone(),
        rect: k.rect,
        net: k.net.clone(),
        relaxed_strip: k.relaxed_strip,
    }
}

/// `_shape_key`'s order of two kept shapes, a drawn one before a relaxed
/// strip where it ties.
fn key_order(a: &Kept, b: &Kept) -> Ordering {
    joined_shape(a)
        .key_order(&joined_shape(b))
        .then(a.relaxed_strip.cmp(&b.relaxed_strip))
}

/// The metal of a cut's net that a reading of its landings reads, each
/// layer's in its order: a list of shapes, read whole (`Among`), or a
/// caller's index of them, as the pads' rounds keep one, which gives only
/// those that the reading reads, so that a cut among a net's thousands of
/// shapes reads the few about it.
pub trait NetMetal {
    /// Whether the net has metal of `layer`.
    fn any(&self, layer: &str) -> bool;
    /// The rectangles of `layer`, in their order, among them every one
    /// that overlaps `near`.
    fn near(&self, layer: &str, near: &Rect) -> Vec<Rect>;
    /// The components of `layer`'s rectangles that `end_pads::
    /// landing_components` grows at `cut`, in its order: each of every
    /// rectangle that one that overlaps the cut reaches by rectangles that
    /// touch, edges and corners included, its rectangles in any order,
    /// which the reading doesn't read.
    fn components_at(&self, layer: &str, cut: &Rect) -> Vec<Vec<Rect>>;
}

/// The metal of `net` among `shapes`, read whole.
pub struct Among<'s, 'm> {
    pub net: &'s str,
    pub shapes: &'s [Metal<'m>],
}

impl Among<'_, '_> {
    fn on(&self, layer: &str) -> Vec<Rect> {
        self.shapes
            .iter()
            .filter(|s| s.layer == layer && s.net == self.net)
            .map(|s| s.rect)
            .collect()
    }
}

impl NetMetal for Among<'_, '_> {
    fn any(&self, layer: &str) -> bool {
        self.shapes
            .iter()
            .any(|s| s.layer == layer && s.net == self.net)
    }

    fn near(&self, layer: &str, _near: &Rect) -> Vec<Rect> {
        self.on(layer)
    }

    fn components_at(&self, layer: &str, cut: &Rect) -> Vec<Vec<Rect>> {
        end_pads::landing_components(&self.on(layer), cut)
    }
}

/// The view of `tech` under MOSFET markers in `shapes` covering `rect`, or
/// `None` when none cover it (or `tech` declares no MOSFET markers).
fn view_under_metals(
    tech: &Tech,
    rect: &Rect,
    shapes: &[Metal<'_>],
) -> Result<Option<Tech>, Failure> {
    if tech.mos_markers().is_empty() {
        return Ok(None);
    }
    let mut markers = Vec::new();
    for m in tech.mos_markers() {
        let covering: Vec<Rect> = shapes
            .iter()
            .filter(|s| s.layer == m.layer && s.rect.overlaps(rect))
            .map(|s| s.rect)
            .collect();
        if !covering.is_empty()
            && geometry::covered(rect, covering.iter().map(|r| Ok::<Rect, Failure>(*r)))?
        {
            markers.push(m.layer.as_str());
        }
    }
    if markers.is_empty() {
        return Ok(None);
    }
    Ok(Some(tech.under(markers)?))
}

/// The landings of `cut` that the end-pad guideline reads, on the
/// conductors that it names for the cut, each with the pad that it asks
/// for there (the old relaxed_rules.py's `end_pad_candidates_at_cut`, the crate
/// `end_pads`' reading): each its layer, the line's end and the pad.
pub fn end_pad_candidates(
    tech: &Tech,
    cut: Metal<'_>,
    shapes: &[Metal<'_>],
) -> Result<Vec<(String, Rect, Rect)>, Failure> {
    let view = view_under_metals(tech, &cut.rect, shapes)?;
    end_pad_candidates_in(
        view.as_ref().unwrap_or(tech),
        cut,
        &Among {
            net: cut.net,
            shapes,
        },
    )
}

/// `end_pad_candidates` among `metal`: the guideline reads only the
/// components of the line's metal at the cut, which `metal` gives.
pub fn end_pad_candidates_in(
    tech: &Tech,
    cut: Metal<'_>,
    metal: &impl NetMetal,
) -> Result<Vec<(String, Rect, Rect)>, Failure> {
    end_pad_candidates_in_layers(tech, cut, metal, |_| true)
}

/// `end_pad_candidates_in` restricted to conductors for which `include_layer`
/// holds, skipping ineligible conductors before reading their components.
pub fn end_pad_candidates_in_layers(
    tech: &Tech,
    cut: Metal<'_>,
    metal: &impl NetMetal,
    mut include_layer: impl FnMut(&str) -> bool,
) -> Result<Vec<(String, Rect, Rect)>, Failure> {
    let mut result = Vec::new();
    for layer in tech.end_pad_layers(cut.layer)? {
        if !include_layer(layer) {
            continue;
        }
        let components = || metal.components_at(layer, &cut.rect);
        for found in end_pads::candidates_among(tech, cut.layer, &cut.rect, layer, components)? {
            result.push((layer.clone(), found.line, found.pad));
        }
    }
    Ok(result)
}

/// Whether `connected` (on `layer`) produces an end-pad candidate at `cut`
/// along the requested orientation (`vertical`).
pub fn has_end(
    tech: &Tech,
    cut_layer: &str,
    cut: &Rect,
    layer: &str,
    connected: &[Rect],
    vertical: bool,
) -> Result<bool, Failure> {
    Ok(
        end_pads::candidates_at_cut(tech, cut_layer, cut, layer, connected)?
            .into_iter()
            .any(|c| (c.line.height() > c.line.width()) == vertical),
    )
}

/// Whether `metal` is of the metal from which the end-pad reading takes
/// `line`, the end of a narrow line at `cut` (the old relaxed_rules.py's
/// `draws_end`): it stands at the line's far station, past the cut along
/// the line, across the line's span there.
pub fn draws_end(metal: &Rect, line: &Rect, cut: &Rect) -> bool {
    if line.spans().1 > line.spans().0 {
        let station = if line.y0 < cut.y0 { line.y0 } else { line.y1 };
        return metal.y0 <= station
            && station < metal.y1
            && metal.x0 < line.x1
            && line.x0 < metal.x1;
    }
    let station = if line.x0 < cut.x0 { line.x0 } else { line.x1 };
    metal.x0 <= station && station < metal.x1 && metal.y0 < line.y1 && line.y0 < metal.y1
}

const SIDES: [Side; 4] = [Side::Left, Side::Right, Side::Bottom, Side::Top];

/// How far `rects` cover the strip beyond `cut`'s `side`, along the whole
/// side: the furthest of their edges beyond it to which the strip is
/// covered (the old relaxed_rules.py's `_cover_past`).
fn cover_past(cut: &Rect, rects: &[Rect], side: Side) -> Result<i128, Failure> {
    let mut ends: Vec<i128> = rects
        .iter()
        .map(|r| match side {
            Side::Left => i128::from(cut.x0) - i128::from(r.x0),
            Side::Right => i128::from(r.x1) - i128::from(cut.x1),
            Side::Bottom => i128::from(cut.y0) - i128::from(r.y0),
            Side::Top => i128::from(r.y1) - i128::from(cut.y1),
        })
        .filter(|e| *e > 0)
        .collect();
    ends.sort_unstable();
    ends.dedup();
    let mut found = 0;
    for d in ends {
        let s = strip(cut, side, d)?;
        if !geometry::covered(&s, rects.iter().map(|r| Ok::<Rect, Failure>(*r)))? {
            break;
        }
        found = d;
    }
    Ok(found)
}

/// The landings of `cut` on the metals that enclose it whose enclosure
/// falls short of the relaxed figure on a side, or at both of each pair of
/// opposite sides, the ends, each with the pad that relaxes it there
/// (the old relaxed_rules.py's `enclosure_candidates_at_cut`): each the landing,
/// the metal of the cut's net about it, how far it covers past each side,
/// and the pad, the cut grown by the relaxed ends' figure on the pair that
/// needs the less and by the sides' elsewhere, spanning what the landing
/// covers within the ends' figure, at least the layer's width, outward onto
/// the grid.
pub fn enclosure_candidates(
    tech: &Tech,
    cut: Metal<'_>,
    shapes: &[Metal<'_>],
) -> Result<Vec<(String, Rect, Rect)>, Failure> {
    let view = view_under_metals(tech, &cut.rect, shapes)?;
    enclosure_candidates_in(
        view.as_ref().unwrap_or(tech),
        cut,
        &Among {
            net: cut.net,
            shapes,
        },
    )
}

/// `enclosure_candidates` among `metal`: a landing reads only the metal
/// that overlaps the cut grown by its reach, which `metal` gives.
pub fn enclosure_candidates_in(
    tech: &Tech,
    cut: Metal<'_>,
    metal: &impl NetMetal,
) -> Result<Vec<(String, Rect, Rect)>, Failure> {
    enclosure_candidates_in_layers(tech, cut, metal, |_| true)
}

/// `enclosure_candidates_in` restricted to conductors for which `include_layer`
/// holds, skipping ineligible conductors before querying `metal`.
pub fn enclosure_candidates_in_layers(
    tech: &Tech,
    cut: Metal<'_>,
    metal: &impl NetMetal,
    mut include_layer: impl FnMut(&str) -> bool,
) -> Result<Vec<(String, Rect, Rect)>, Failure> {
    let mut result = Vec::new();
    let c = cut.rect;
    for layer in tech.connects(cut.layer)? {
        if !include_layer(layer) {
            continue;
        }
        let Some(relaxed) = tech.relaxed_enclosure(layer, cut.layer)? else {
            continue;
        };
        // Python's sum, which may pass 64 bits, and its `Rect.grown`, which
        // refused such a reach, and a rectangle past them, each where a
        // shape of the landing's layer and net asked for it.
        let reach = i128::from(relaxed.ends) + i128::from(tech.space(layer, None)?);
        let grown = || -> Result<Rect, Failure> {
            let by = argument(reach)?;
            Ok(c.checked_grown(by, by).ok_or(Failure::Past64Bits)??)
        };
        let mut rects: Vec<Rect> = Vec::new();
        if metal.any(layer) {
            let grown = grown()?;
            rects.extend(
                metal
                    .near(layer, &grown)
                    .into_iter()
                    .filter(|r| r.overlaps(&grown)),
            );
        }
        if !geometry::covered(&c, rects.iter().map(|r| Ok::<Rect, Failure>(*r)))? {
            continue;
        }
        let mut past = [0i128; 4];
        for (i, side) in SIDES.into_iter().enumerate() {
            past[i] = cover_past(&c, &rects, side)?;
        }
        let [left, right, bottom, top] = past;
        let ends = i128::from(relaxed.ends);
        let sides = i128::from(relaxed.sides);
        let across = (ends - left).max(0) + (ends - right).max(0);
        let along = (ends - bottom).max(0) + (ends - top).max(0);
        let ends_across = across <= along;
        let figure = |i: usize| -> i128 {
            let is_end = if ends_across { i < 2 } else { i >= 2 };
            if is_end { ends } else { sides }
        };
        if (0..4).all(|i| past[i] >= figure(i)) {
            continue;
        }
        let landing = rect(
            i128::from(c.x0) - left,
            i128::from(c.y0) - bottom,
            i128::from(c.x1) + right,
            i128::from(c.y1) + top,
        )?;
        // As wide as the landing within the ends' figure of the cut, so that
        // it leaves no stub narrower than the metal that it grows, but copies
        // no more of a wide landing than that.
        let bound = c
            .checked_grown(relaxed.ends, relaxed.ends)
            .ok_or(Failure::Past64Bits)??;
        let mut pad = rect(
            (i128::from(c.x0) - figure(0)).min(i128::from(landing.x0.max(bound.x0))),
            (i128::from(c.y0) - figure(2)).min(i128::from(landing.y0.max(bound.y0))),
            (i128::from(c.x1) + figure(1)).max(i128::from(landing.x1.min(bound.x1))),
            (i128::from(c.y1) + figure(3)).max(i128::from(landing.y1.min(bound.y1))),
        )?;
        let least = tech.width(layer)?;
        let (w, h) = pad.spans();
        if w < i128::from(least) {
            pad = Rect::checked_centered(pad.cx(), pad.cy(), least, edge(h)?)
                .ok_or(Failure::Past64Bits)??;
        }
        let (w, h) = pad.spans();
        if h < i128::from(least) {
            pad = Rect::checked_centered(pad.cx(), pad.cy(), edge(w)?, least)
                .ok_or(Failure::Past64Bits)??;
        }
        // Outward onto the grid, as a cut may stand off it.
        let pad = rect(
            i128::from(tech.snap_down(pad.x0)?),
            i128::from(tech.snap_down(pad.y0)?),
            i128::from(tech.snap_up(pad.x1)?),
            i128::from(tech.snap_up(pad.y1)?),
        )?;
        result.push((layer.to_string(), landing, pad));
    }
    Ok(result)
}

/// The landings that a cell reads at a cut: the end-pad guideline's or the
/// relaxed enclosures'.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Reading {
    EndPads,
    Enclosures,
}

/// The conductors on which `reading` reads `cut`'s landings, the only
/// shapes of the cut's net that it reads: the end-pad guideline's
/// (`Tech::end_pad_layers`), or the cut's conductors that the rules give a
/// relaxed enclosure of it, none on a PDK without one. Where they fail to
/// give one, all the cut's conductors, so that the reading meets the
/// failure where it did.
pub fn landing_layers<'t>(
    tech: &'t Tech,
    reading: Reading,
    cut: &str,
) -> Result<Vec<&'t str>, Failure> {
    Ok(match reading {
        Reading::EndPads => tech
            .end_pad_layers(cut)?
            .iter()
            .map(String::as_str)
            .collect(),
        Reading::Enclosures => {
            let connects = tech.connects(cut)?;
            let mut relaxed = Vec::new();
            for &layer in &connects {
                match tech.relaxed_enclosure(layer, cut) {
                    Ok(Some(_)) => relaxed.push(layer),
                    Ok(None) => {}
                    Err(_) => return Ok(connects),
                }
            }
            relaxed
        }
    })
}

/// The metal of the cell and of what it places, by layer and net, each
/// piece with the path of the drawing that drew it, "" for the cell's own,
/// which a landing never reads; and each layer and net's pieces filed by
/// their spans (the room's `Near`), so that a landing reads the pieces
/// about its line or its cut, where it scanned every piece of its layer and
/// net (commit 6ccc798ba).
#[derive(Debug, Default)]
pub struct Drawn {
    pieces: HashMap<(String, String), Filed>,
}

/// A layer and net's pieces, each a path and its rectangle, in their
/// order, and their places filed by their spans.
type Filed = (Vec<(String, Rect)>, Near);

#[cfg(test)]
thread_local! {
    /// The pieces that `Drawn::scope` inspected on this thread, which the
    /// tests count.
    pub(crate) static SCOPES: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

impl Drawn {
    pub fn new() -> Drawn {
        Drawn::default()
    }

    /// Adds a piece of `layer` and `net`, drawn by the drawing at `path`,
    /// after those before.
    pub fn push(&mut self, layer: &str, net: &str, path: String, rect: Rect) {
        let (pieces, near) = self
            .pieces
            .entry((layer.to_string(), net.to_string()))
            .or_default();
        near.add(Kept {
            layer: String::new(),
            rect: spanned(&rect),
            net: String::new(),
            relaxed_strip: false,
        });
        pieces.push((path, rect));
    }

    /// The drawing that draws a landing's `line` at `cut`, of `layer` and
    /// `net`: of the pieces of other drawings than the cell's own that, if
    /// `directed`, stand at the line's far station (`draws_end`), else meet
    /// the cut, the first path by its order; "" where none does. The pieces
    /// read are those filed about the line, or the cut, which hold every
    /// one that does.
    pub fn scope(&self, layer: &str, net: &str, line: &Rect, cut: &Rect, directed: bool) -> String {
        let Some((pieces, near)) = self.pieces.get(&(layer.to_string(), net.to_string())) else {
            return String::new();
        };
        let about = if directed { line } else { cut };
        let (places, _inspected) = near.inspected(&[""], &spanned(about), 0);
        #[cfg(test)]
        SCOPES.with(|scopes| scopes.set(scopes.get() + _inspected));
        places
            .into_iter()
            .map(|place| &pieces[place])
            .filter(|(path, metal)| {
                !path.is_empty()
                    && if directed {
                        draws_end(metal, line, cut)
                    } else {
                        metal.overlaps(cut)
                    }
            })
            .map(|(path, _)| path.as_str())
            .min()
            .unwrap_or("")
            .to_string()
    }
}

/// `reading`'s landings at `cut` among `shapes`, each its layer, its line,
/// its pad and the path of the drawing that draws it, "" where the cell's
/// own metal draws it alone (the old relaxed_rules.py's `Landings`): a drawing
/// draws a landing where, if `directed`, its metal stands at the line's far
/// station (`draws_end`), else where its metal meets the cut; of several
/// other drawings, the first path by its order.
pub fn landings(
    tech: &Tech,
    reading: Reading,
    drawn: &Drawn,
    directed: bool,
    cut: Metal<'_>,
    shapes: &[Metal<'_>],
) -> Result<Vec<(String, Rect, Rect, String)>, Failure> {
    let among = Among {
        net: cut.net,
        shapes,
    };
    landings_in(tech, reading, drawn, directed, cut, &among)
}

/// `landings` among `metal` (`NetMetal`).
pub fn landings_in(
    tech: &Tech,
    reading: Reading,
    drawn: &Drawn,
    directed: bool,
    cut: Metal<'_>,
    metal: &impl NetMetal,
) -> Result<Vec<(String, Rect, Rect, String)>, Failure> {
    landings_in_layers(tech, reading, drawn, directed, cut, metal, |_| true)
}

/// `landings_in` restricted to conductors for which `include_layer` holds,
/// skipping ineligible conductors before reading their shapes or components.
pub fn landings_in_layers(
    tech: &Tech,
    reading: Reading,
    drawn: &Drawn,
    directed: bool,
    cut: Metal<'_>,
    metal: &impl NetMetal,
    include_layer: impl FnMut(&str) -> bool,
) -> Result<Vec<(String, Rect, Rect, String)>, Failure> {
    let read = match reading {
        Reading::EndPads => end_pad_candidates_in_layers(tech, cut, metal, include_layer)?,
        Reading::Enclosures => enclosure_candidates_in_layers(tech, cut, metal, include_layer)?,
    };
    Ok(read
        .into_iter()
        .map(|(layer, line, pad)| {
            let others = drawn.scope(&layer, cut.net, &line, &cut.rect, directed);
            (layer, line, pad, others)
        })
        .collect())
}

/// The room between two rectangles that stand apart: across their gap over
/// the run along which they face each other, or the box between their
/// nearest corners; None where it has no area (the old relaxed_rules.py's
/// `_between`).
fn between(a: &Rect, b: &Rect) -> Option<Rect> {
    let (dx, dy) = offsets(a, b);
    let (x0, x1) = if dx != 0 {
        (a.x1.min(b.x1), a.x0.max(b.x0))
    } else {
        (a.x0.max(b.x0), a.x1.min(b.x1))
    };
    let (y0, y1) = if dy != 0 {
        (a.y1.min(b.y1), a.y0.max(b.y0))
    } else {
        (a.y0.max(b.y0), a.y1.min(b.y1))
    };
    (x0 < x1 && y0 < y1).then(|| Rect::new(x0, y0, x1, y1))
}

/// The space that two shapes of one net keep where they stand apart: `space`,
/// or their layer's wide metal's, or a capacitor's bottom plate's
/// (the old relaxed_rules.py's `_same_space`).
fn same_space_of(
    tech: &Tech,
    room: &Room,
    a: Metal<'_>,
    b: Metal<'_>,
    space: i64,
) -> Result<i64, Failure> {
    let (aw, ah) = a.rect.spans();
    let wide_a = tech.wide_space(a.layer, argument(aw.min(ah))?)?;
    let (bw, bh) = b.rect.spans();
    let wide_b = tech.wide_space(b.layer, argument(bw.min(bh))?)?;
    Ok(space
        .max(wide_a)
        .max(wide_b)
        .max(room.base(a.layer, &a.rect))
        .max(room.base(b.layer, &b.rect)))
}

/// Whether two shapes of one net on a layer leave a notch between them, as
/// the PDK's space rule reads one: apart, nearer than the layer's space,
/// and the room between them not wholly covered by `metal`, the net's metal
/// there (the old relaxed_rules.py's `_notched`).
pub fn notched(
    tech: &Tech,
    room: &Room,
    a: Metal<'_>,
    b: Metal<'_>,
    metal: &[Rect],
) -> Result<bool, Failure> {
    let space = tech.space(a.layer, None)?;
    notched_with_space(tech, room, a, b, metal, space)
}

/// [`notched`] using `space` as the pair's layer spacing (e.g., the larger of
/// the two shapes' independent covering-marker views).
pub fn notched_with_space(
    tech: &Tech,
    room: &Room,
    a: Metal<'_>,
    b: Metal<'_>,
    metal: &[Rect],
    space: i64,
) -> Result<bool, Failure> {
    let (dx, dy) = offsets(&a.rect, &b.rect);
    if (dx, dy) == (0, 0)
        || !relaxed_room::nearer(dx, dy, same_space_of(tech, room, a, b, space)?.into())
    {
        return Ok(false);
    }
    match between(&a.rect, &b.rect) {
        None => Ok(true),
        Some(gap) => Ok(!geometry::covered(
            &gap,
            metal.iter().map(|r| Ok::<Rect, Failure>(*r)),
        )?),
    }
}

/// The shapes of `near`, by their places there, of the net of `shapes` and
/// on their layer, within the reach of a notch of theirs, each shape once,
/// in `_shape_key`'s order, a drawn one before a relaxed strip where it
/// ties, the first place of two equal ones (the old relaxed_rules.py's
/// `_same_near`).
pub fn same_near(
    tech: &Tech,
    room: &Room,
    shapes: &[Metal<'_>],
    near: &Near,
) -> Result<Vec<usize>, Failure> {
    let mut found: Vec<usize> = Vec::new();
    for shape in shapes {
        let distance = reach(
            tech,
            room,
            shape.layer,
            relaxed_room::max_layer_space(tech, shape.layer)?.into(),
        )?;
        for i in near.indices(&[shape.layer], &shape.rect, distance) {
            if near.shapes()[i].net == shape.net {
                found.push(i);
            }
        }
    }
    let all = near.shapes();
    found.sort_by(|&a, &b| key_order(&all[a], &all[b]).then(a.cmp(&b)));
    found.dedup_by(|a, b| all[*a] == all[*b]);
    Ok(found)
}

/// Whether `shape` stands over a transistor's gate, poly over diffusion,
/// of its cell or a child's (the old relaxed_rules.py's `_over_gate`).
pub fn over_gate(shape: &Rect, near: &Near) -> bool {
    for poly in near.near(&["poly"], shape, 0) {
        if !poly.rect.overlaps(shape) {
            continue;
        }
        for diff in near.near(&["diff"], shape, 0) {
            let r = &diff.rect;
            if r.overlaps(shape) && r.overlaps(&poly.rect) {
                let x0 = r.x0.max(poly.rect.x0).max(shape.x0);
                let x1 = r.x1.min(poly.rect.x1).min(shape.x1);
                let y0 = r.y0.max(poly.rect.y0).max(shape.y0);
                let y1 = r.y1.min(poly.rect.y1).min(shape.y1);
                if x0 < x1 && y0 < y1 {
                    return true;
                }
            }
        }
    }
    false
}

/// Whether a poly shape stands nearer to diffusion or a tap than the space
/// at which the layout draws poly from them, or covers either, which would
/// make a gate (the old relaxed_rules.py's `_poly_blocked`).
pub fn poly_blocked(
    tech: &Tech,
    room: &Room,
    shape: Metal<'_>,
    near: &Near,
) -> Result<bool, Failure> {
    if shape.layer != "poly" {
        return Ok(false);
    }
    if tech.mos_markers().is_empty() {
        for layer in ["diff", "tap"] {
            if !tech.has(layer) {
                continue;
            }
            let space = tech.drawn_space("poly", Some(layer), room.least)?;
            let blocked = near
                .near(&[layer], &shape.rect, space)
                .into_iter()
                .any(|other| relaxed_room::closer(&shape.rect, &other.rect, space));
            if blocked {
                return Ok(true);
            }
        }
        return Ok(false);
    }
    let shape_view = relaxed_room::view_under(tech, &shape.rect, near)?;
    let shape_tech = shape_view.as_ref().unwrap_or(tech);
    for layer in ["diff", "tap"] {
        if !tech.has(layer) {
            continue;
        }
        let own_space = shape_tech.drawn_space("poly", Some(layer), room.least)?;
        let mut max_space = own_space.max(tech.drawn_space("poly", Some(layer), room.least)?);
        for m in tech.mos_markers() {
            let view = tech.under([m.layer.as_str()])?;
            max_space = max_space.max(view.drawn_space("poly", Some(layer), room.least)?);
        }
        for other in near.near(&[layer], &shape.rect, max_space) {
            let other_view = relaxed_room::view_under(tech, &other.rect, near)?;
            let other_tech = other_view.as_ref().unwrap_or(tech);
            let space = own_space.max(other_tech.drawn_space("poly", Some(layer), room.least)?);
            if relaxed_room::closer(&shape.rect, &other.rect, space) {
                return Ok(true);
            }
        }
    }
    Ok(false)
}

/// Whether one of `shapes` overlaps a pin of its net on its layer
/// (the old relaxed_rules.py's `_on_pin`).
pub fn on_pin(room: &Room, shapes: &[Metal<'_>]) -> bool {
    shapes.iter().any(|shape| {
        room.pins.iter().any(|pin| {
            pin.net == shape.net && pin.layer == shape.layer && pin.rect.overlaps(&shape.rect)
        })
    })
}

/// What stops `pad` among the shapes `near` it, "" if nothing does, but
/// the notches that it leaves beside more of its net, which a fill closes
/// (`notch_fill`), and a MIM plate's space, which its callers judge after
/// the rest (the old relaxed_rules.py's `_pad_blocker`).
pub fn pad_blocker(
    tech: &Tech,
    room: &Room,
    pad: Metal<'_>,
    near: &Near,
) -> Result<String, Failure> {
    pad_blocker_with_origin(tech, room, pad.rect, pad, near)
}

/// Like [`pad_blocker`], carrying the originating conductor rectangle `origin`
/// into the checked abutting-edge margin test.
pub fn pad_blocker_with_origin(
    tech: &Tech,
    room: &Room,
    origin: Rect,
    pad: Metal<'_>,
    near: &Near,
) -> Result<String, Failure> {
    let pad_view = relaxed_room::view_under(tech, &pad.rect, near)?;
    let pad_tech = pad_view.as_ref().unwrap_or(tech);
    let space = pad_tech.space(pad.layer, None)?;
    let same: Vec<&Kept> = near
        .near(&[pad.layer], &pad.rect, space)
        .into_iter()
        .filter(|s| s.net == pad.net)
        .collect();
    if geometry::covered(&pad.rect, same.iter().map(|s| Ok::<Rect, Failure>(s.rect)))? {
        return Ok(COVERED.into());
    }
    if !room.bbox.contains(&pad.rect) {
        return Ok("cell boundary".into());
    }
    if same
        .iter()
        .any(|other| relaxed_room::narrow_corner(&pad.rect, &other.rect))
    {
        return Ok("same-net corner neck".into());
    }
    // A MIM plate's space and a wide piece's stub space are judged last, with
    // the pad's fill, so that what else stops the pad keeps its words.
    let why = relaxed_room::blocker_with_origin(
        tech,
        room,
        origin,
        pad,
        &[pad.rect],
        near,
        space.into(),
        false,
    )?;
    if !why.is_empty() && why != PLATE_SPACE && why != WIDE_STUB_SPACE {
        return Ok("metal or cut spacing, or abutment".into());
    }
    // A poly pad keeps the PDK's poly-to-diffusion space from diffusion and
    // taps alike, and never covers either, which would make a gate.
    if poly_blocked(tech, room, pad, near)? {
        return Ok(POLY_TO_COMP.into());
    }
    Ok(String::new())
}

/// A kept shape's reading.
fn metal(k: &Kept) -> Metal<'_> {
    k.metal()
}

/// Resolves the originating pre-finishing conductor rectangle for a notch
/// `fill` when checked abutting-edge gating is active on `room`: returns a
/// nearby same-layer, same-net existing shape owned by a matching eligible
/// end and edge-attached to `fill.rect`, or `fill.rect` itself otherwise.
fn fill_checked_origin(room: &Room, fill: &Kept, near: &Near) -> Rect {
    let Some(checked) = room.checked_abutment.as_ref() else {
        return fill.rect;
    };
    for &side in &room.abutting {
        let edge = room.bbox.reach(side);
        for end in checked.matching(side, edge, &fill.layer, &fill.net) {
            if !end.allows_attached(&fill.rect, side) {
                continue;
            }
            for s in near.near(&[&fill.layer], &fill.rect, 0) {
                if s.net == fill.net
                    && !s.relaxed_strip
                    && relaxed_room::rects_edge_connected(&s.rect, &fill.rect)
                    && end.owns(&s.rect, side)
                {
                    return s.rect;
                }
            }
            if relaxed_room::rects_edge_connected(&end.strip, &fill.rect) {
                return end.strip;
            }
        }
    }
    fill.rect
}

/// The fill of each net's metal that closes the notches that `new`, shapes
/// to be drawn, would leave beside their net's metal on their layer `near`
/// them and between one another, with "", or no fill and why none closes
/// them, a clause that follows the old relaxed_rules.py's `NOTCH`
/// (the old relaxed_rules.py's `_notch_fill`). Each notch is filled with the room
/// between its two shapes where they face each other across the gap, over a
/// run at least as wide as the layer's least width; a notch at a corner, or
/// over a shorter run, isn't, nor is one between pieces of the net that the
/// layer doesn't join (`joined`). The nearest notches are filled first, all
/// those as near at once. A fill that leaves a notch of its own is filled
/// once more. The fill keeps every other net's space, pins, cuts and gates,
/// as a pad does, and the space from the other nets' shapes of `new` and
/// their fills, makes no narrow corner with its net's metal, joins no
/// capacitor's bottom plate and stands over no transistor's gate. Each fill
/// is a relaxed strip.
pub fn notch_fill(
    tech: &Tech,
    room: &Room,
    new: &[Kept],
    near: &Near,
    joined: &mut Joined,
) -> Result<(Vec<Kept>, String), Failure> {
    let (fills, why) = notch_fill_inner(tech, room, new, near, joined)?;
    if !why.is_empty() {
        return Ok((Vec::new(), why));
    }
    Ok((fills, why))
}

/// [`notch_fill`], retaining the proposed fills when a single net stops only
/// for the deferred plate or wide-metal space so a multi-net caller can still
/// detect ordinary cross-net blockers before returning the deferred refusal.
fn notch_fill_inner(
    tech: &Tech,
    room: &Room,
    new: &[Kept],
    near: &Near,
    joined: &mut Joined,
) -> Result<(Vec<Kept>, String), Failure> {
    if new.is_empty() {
        return Ok((Vec::new(), String::new()));
    }
    let mut nets: BTreeMap<(String, String), Vec<Kept>> = BTreeMap::new();
    for shape in new {
        nets.entry((shape.layer.clone(), shape.net.clone()))
            .or_default()
            .push(shape.clone());
    }
    if nets.len() > 1 {
        let mut each: Vec<Kept> = Vec::new();
        let mut deferred_plate = false;
        let mut deferred_wide = false;
        for shapes in nets.values() {
            let (fills, why) = notch_fill_inner(tech, room, shapes, near, joined)?;
            if !why.is_empty() {
                if why == FILL_PLATE_SPACE {
                    deferred_plate = true;
                    each.extend(fills);
                    continue;
                }
                if why == FILL_WIDE_STUB_SPACE {
                    deferred_wide = true;
                    each.extend(fills);
                    continue;
                }
                return Ok((Vec::new(), why));
            }
            each.extend(fills);
        }
        let mut cross_plate = deferred_plate;
        let mut cross_wide = deferred_wide;
        for fill in &each {
            if tech.mos_markers().is_empty() {
                let mut others = Near::new();
                for s in new.iter().chain(&each) {
                    if s.net != fill.net {
                        others.add(s.clone());
                    }
                }
                let fill_origin = fill_checked_origin(room, fill, near);
                let why = relaxed_room::blocker_with_origin(
                    tech,
                    room,
                    fill_origin,
                    fill.metal(),
                    &[fill.rect],
                    &others,
                    tech.space(&fill.layer, None)?.into(),
                    false,
                )?;
                if !why.is_empty() && why != WIDE_STUB_SPACE {
                    if why == PLATE_SPACE {
                        cross_plate = true;
                    } else {
                        return Ok((Vec::new(), FILL_ROOM.into()));
                    }
                } else if !cross_wide {
                    for s in new.iter().chain(&each) {
                        if s.net != fill.net
                            && relaxed_room::pair_wide_stub(
                                tech,
                                room,
                                fill.metal(),
                                s.metal(),
                                near,
                            )?
                        {
                            cross_wide = true;
                            break;
                        }
                    }
                }
            } else {
                for s in new.iter().chain(&each) {
                    if s.net == fill.net {
                        continue;
                    }
                    let why =
                        relaxed_room::pair_blocker(tech, room, fill.metal(), s.metal(), near)?;
                    if !why.is_empty() {
                        if why == PLATE_SPACE {
                            cross_plate = true;
                        } else if why == WIDE_STUB_SPACE {
                            cross_wide = true;
                        } else {
                            return Ok((Vec::new(), FILL_ROOM.into()));
                        }
                    }
                }
            }
        }
        if cross_plate {
            return Ok((Vec::new(), FILL_PLATE_SPACE.into()));
        }
        if cross_wide {
            return Ok((Vec::new(), FILL_WIDE_STUB_SPACE.into()));
        }
        return Ok((each, String::new()));
    }
    let (layer, net) = (new[0].layer.clone(), new[0].net.clone());
    let mut fills: Vec<Kept> = Vec::new();
    for attempt in 0..3 {
        let drawn: Vec<Kept> = new.iter().chain(&fills).cloned().collect();
        let metals: Vec<Metal<'_>> = drawn.iter().map(metal).collect();
        let own: HashSet<&Kept> = drawn.iter().collect();
        let existing: Vec<Kept> = same_near(tech, room, &metals, near)?
            .into_iter()
            .map(|i| near.shapes()[i].clone())
            .filter(|s| !own.contains(s))
            .collect();
        let pieces_drawn: Vec<joined::Shape> = drawn.iter().map(joined_shape).collect();
        let pieces_existing: Vec<joined::Shape> = existing.iter().map(joined_shape).collect();
        let pieces = Pieces::new(joined, &pieces_drawn, &pieces_existing);
        // The pairs of shapes that may leave a notch, by how near they
        // stand: the square of the distance between them.
        let mut found: BTreeMap<(u128, u128), Vec<(Kept, Kept)>> = BTreeMap::new();
        for (i, shape) in drawn.iter().enumerate() {
            for other in drawn[i + 1..].iter().chain(&existing) {
                let (dx, dy) = offsets(&shape.rect, &other.rect);
                found
                    .entry(squared(dx, dy))
                    .or_default()
                    .push((shape.clone(), other.clone()));
            }
        }
        let mut added = false;
        // The net's metal there, which the fills join as they are added:
        // Python's list of it, read afresh for each distance, as a set.
        let mut rects: Vec<Rect> = existing
            .iter()
            .chain(&drawn)
            .chain(&fills)
            .map(|s| s.rect)
            .collect();
        for pairs in found.values() {
            // Each gap once, in the order of its edges, as Python's dict of
            // them sorted.
            let mut gaps: BTreeSet<(i64, i64, i64, i64)> = BTreeSet::new();
            for (shape, other) in pairs {
                let pair_space =
                    relaxed_room::pair_layer_space(tech, &layer, &shape.rect, &other.rect, near)?;
                if !notched_with_space(
                    tech,
                    room,
                    shape.metal(),
                    other.metal(),
                    &rects,
                    pair_space,
                )? {
                    continue;
                }
                let gap = between(&shape.rect, &other.rect);
                let (dx, dy) = offsets(&shape.rect, &other.rect);
                let mut piece = |s: &Kept| pieces.find(joined, &joined_shape(s), Token::Asked).0;
                if piece(shape) != piece(other) {
                    return Ok((Vec::new(), FILL_APART.into()));
                }
                let Some(gap) = gap.filter(|_| dx == 0 || dy == 0) else {
                    return Ok((Vec::new(), CORNER_NOTCH.into()));
                };
                let run = if dx != 0 {
                    gap.spans().1
                } else {
                    gap.spans().0
                };
                let pair_width = if tech.mos_markers().is_empty() {
                    tech.width(&layer)?
                } else {
                    let view_a = relaxed_room::view_under(tech, &shape.rect, near)?;
                    let tech_a = view_a.as_ref().unwrap_or(tech);
                    let view_b = relaxed_room::view_under(tech, &other.rect, near)?;
                    let tech_b = view_b.as_ref().unwrap_or(tech);
                    tech_a.width(&layer)?.max(tech_b.width(&layer)?)
                };
                if run < i128::from(pair_width) {
                    return Ok((Vec::new(), NARROW_NOTCH.into()));
                }
                gaps.insert((gap.x0, gap.y0, gap.x1, gap.y1));
            }
            for (x0, y0, x1, y1) in gaps {
                let gap = Rect::new(x0, y0, x1, y1);
                rects.push(gap);
                fills.push(Kept {
                    layer: layer.clone(),
                    rect: gap,
                    net: net.clone(),
                    relaxed_strip: true,
                });
                added = true;
            }
        }
        if !added {
            break;
        }
        if attempt == 2 {
            return Ok((Vec::new(), FILL_NOTCH.into()));
        }
    }
    let metals: Vec<Metal<'_>> = fills.iter().map(metal).collect();
    let existing: Vec<Kept> = same_near(tech, room, &metals, near)?
        .into_iter()
        .map(|i| near.shapes()[i].clone())
        .collect();
    // A MIM plate's space and a wide piece's stub space are the fill's last
    // reasons, after every other, as they are a line's and a pad's.
    let mut plate = false;
    let mut wide_stub = false;
    for fill in &fills {
        // A capacitor's bottom plate, by its layer and rectangle, as
        // Python's dict of them is keyed.
        if existing.iter().any(|other| {
            room.capacitor_bases
                .get(&other.layer, &other.rect)
                .is_some()
                && other.rect.touches(&fill.rect)
        }) {
            return Ok((Vec::new(), FILL_PLATE.into()));
        }
        if existing
            .iter()
            .any(|other| relaxed_room::narrow_corner(&fill.rect, &other.rect))
        {
            return Ok((Vec::new(), FILL_NECK.into()));
        }
        let fill_view = relaxed_room::view_under(tech, &fill.rect, near)?;
        let fill_tech = fill_view.as_ref().unwrap_or(tech);
        let fill_origin = fill_checked_origin(room, fill, near);
        let why = relaxed_room::blocker_with_origin(
            tech,
            room,
            fill_origin,
            fill.metal(),
            &[fill.rect],
            near,
            fill_tech.space(&layer, None)?.into(),
            false,
        )?;
        if !why.is_empty() && why != PLATE_SPACE && why != WIDE_STUB_SPACE {
            return Ok((Vec::new(), FILL_ROOM.into()));
        }
        plate |= why == PLATE_SPACE;
        wide_stub |= why == WIDE_STUB_SPACE;
        if poly_blocked(tech, room, fill.metal(), near)? {
            return Ok((Vec::new(), FILL_COMP.into()));
        }
        if over_gate(&fill.rect, near) {
            return Ok((Vec::new(), FILL_GATE.into()));
        }
    }
    if plate {
        return Ok((fills, FILL_PLATE_SPACE.into()));
    }
    if wide_stub {
        return Ok((fills, FILL_WIDE_STUB_SPACE.into()));
    }
    Ok((fills, String::new()))
}

#[cfg(test)]
#[path = "relaxed_fill_tests.rs"]
mod tests;
