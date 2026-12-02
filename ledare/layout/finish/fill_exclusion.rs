// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The foundry's fill kept out of a cell's MIM capacitors and of the areas
//! that its block states fill-sensitive, and out of nothing else, which
//! the drawing program's `finish` runs (draw/finishing_checks.rs;
//! proposals/done/layout_in_rust.md, step 3;
//! decisions/layout_library.md, "A block states where the foundry's fill is
//! kept out, ...").
//!
//! Each check is a function of plain data, which its caller reads
//! from its cell, its blocks and its PDK's rules: the cell's shapes, each
//! block that it places as its name, its cell's name, its box, the layers
//! that it leaves open and what of it the check reads, and each area that
//! the block states as its statement's words and its rectangle. The words
//! are those fill_exclusion.py wrote, a rectangle as Python's `str` of a `Rect`
//! writes it, lengths in um as Python's `/` and its formats "g" and ".3f"
//! write them (`python_format`).

use std::collections::HashMap;
use std::convert::Infallible;

use geometry::{Rect, Transform};
use python_format::{format_fixed, format_g, true_divide};

/// An area that a block states fill-sensitive (`Layout.exclude_fill`): its
/// statement's words, as Python's `str` of its `FillExclusion` wrote
/// them, and its rectangle.
#[derive(Clone, Copy, Debug)]
pub struct Area<'a> {
    pub statement: &'a str,
    pub rect: Rect,
}

/// A shape of the cell's own: its layer and its rectangle.
#[derive(Clone, Copy, Debug)]
pub struct Shape<'a> {
    pub layer: &'a str,
    pub rect: Rect,
}

/// A block that the cell places: its instance's name, its cell's name and
/// the layers that it leaves open (`Layout.leave_open`). Its box is what
/// reads it (`Reserving`, `Reaching`), as an empty block has none, which
/// `open_over_blocks` doesn't ask for.
#[derive(Clone, Copy, Debug)]
pub struct Block<'a> {
    pub name: &'a str,
    pub cell: &'a str,
    pub opened: &'a [&'a str],
}

impl Block<'_> {
    /// Whether the block leaves `layer` open.
    fn leaves_open(&self, layer: &str) -> bool {
        self.opened.contains(&layer)
    }

    /// Whether the block has fill of its own on a layer of `filled`, one
    /// that it doesn't leave open.
    fn fills_any(&self, filled: &[(&str, i64)]) -> bool {
        filled.iter().any(|(layer, _)| !self.leaves_open(layer))
    }
}

/// What `over_reserved` reads of a block: the block, its box in the cell,
/// the transform that places its cell, its cell's shapes, flat, each its
/// layer and its rectangle in its cell, and its pins where the cell that
/// places it has them, each its layer and its rectangle.
#[derive(Clone, Copy, Debug)]
pub struct Reserving<'a> {
    pub block: Block<'a>,
    pub bbox: Rect,
    pub transform: Transform,
    pub shapes: &'a [(&'a str, Rect)],
    pub pins: &'a [(&'a str, Rect)],
}

/// What `reaching_fill` reads of a block: the block, its box in the cell,
/// and the areas that it states fill-sensitive, where they are in the cell
/// that places it (`stated_areas`).
#[derive(Clone, Copy, Debug)]
pub struct Reaching<'a> {
    pub block: Block<'a>,
    pub bbox: Rect,
    pub stated: &'a [Rect],
}

/// Where `over_reserved` grows a block's box by a negative ring past what
/// Python's `Rect.grown` takes, which it raised as an OverflowError: the
/// ring's negation past an int of 64 bits, its argument, or an edge of the
/// box grown past them.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Overflow {
    Negated,
    Grown,
}

/// A shape of a finished cell, flat, as `Cell.flat` gives it: the path of
/// the instance that it is in, "" for the cell's own, its layer and its
/// rectangle.
#[derive(Clone, Copy, Debug)]
pub struct Flat<'a> {
    pub path: &'a str,
    pub layer: &'a str,
    pub rect: Rect,
}

/// Whether the union of `rects` covers `rect`, of those that overlap it, in
/// their order (the crate `geometry`'s `covered`).
fn covered_by<'a>(rect: &Rect, rects: impl IntoIterator<Item = &'a Rect>) -> bool {
    let near = rects
        .into_iter()
        .filter(|r| r.overlaps(rect))
        .map(|r| Ok::<Rect, Infallible>(*r));
    match geometry::covered(rect, near) {
        Ok(covered) => covered,
    }
}

/// Where `a` and `b` overlap, which they do.
fn intersection(a: &Rect, b: &Rect) -> Rect {
    Rect::new(
        a.x0.max(b.x0),
        a.y0.max(b.y0),
        a.x1.min(b.x1),
        a.y1.min(b.y1),
    )
}

/// A length in nm, in um, as Python's `/` and its format "g" write it.
fn um(nm: i64) -> String {
    format_g(true_divide(nm, 1000))
}

/// One of `unexcluded`'s layers: its name, what it is to cover, each by its
/// words, and those words together.
type Check<'a> = (&'a str, &'a [(String, Rect)], &'a str);

/// What is wrong with the fill exclusions of a cell's own `shapes`, on a
/// PDK whose layer that keeps fill out of every MIM capacitor's bottom
/// plate and the stated areas is `fill_exclusion` and whose layers that
/// keep it out of the stated areas alone are `stated_layers`, given its
/// MIM capacitors' bottom `plates` and the `areas` that its block states: a
/// bottom plate that the first doesn't cover, or a stated area that one of
/// them doesn't; and a shape of one beyond what it is to cover. A layer
/// that the PDK doesn't have, "", holds nothing (as fill_exclusion.py's
/// `unexcluded` did).
pub fn unexcluded(
    shapes: &[(&str, Rect)],
    fill_exclusion: &str,
    stated_layers: &[&str],
    plates: &[Rect],
    areas: &[Area<'_>],
) -> Vec<String> {
    let plates: Vec<(String, Rect)> = plates
        .iter()
        .map(|rect| (format!("the bottom plate at {rect}"), *rect))
        .collect();
    let stated: Vec<(String, Rect)> = areas
        .iter()
        .map(|area| {
            (
                format!("{}'s area, {}", area.statement, area.rect),
                area.rect,
            )
        })
        .collect();
    let both: Vec<(String, Rect)> = plates.iter().chain(&stated).cloned().collect();
    let mut checks: Vec<Check<'_>> = vec![(
        fill_exclusion,
        &both,
        "MIM capacitors' bottom plates and the areas that the block states",
    )];
    for layer in stated_layers {
        checks.push((layer, &stated, "the areas that the block states"));
    }
    let mut problems = Vec::new();
    for (layer, covers, what) in checks {
        if layer.is_empty() {
            continue;
        }
        let drawn: Vec<Rect> = shapes
            .iter()
            .filter(|(on, _)| *on == layer)
            .map(|(_, rect)| *rect)
            .collect();
        for (name, rect) in covers {
            if !covered_by(rect, &drawn) {
                problems.push(format!("{layer} doesn't cover {name}"));
            }
        }
        let allowed: Vec<Rect> = covers.iter().map(|(_, rect)| *rect).collect();
        for rect in &drawn {
            if !covered_by(rect, &allowed) {
                problems.push(format!(
                    "{layer} at {rect} reaches beyond {what}, the only places where the \
                     fill is kept out (state an area with Layout.exclude_fill)"
                ));
            }
        }
    }
    problems
}

/// What of a cell's own `shapes` stands over a block that it places, of
/// `placed`, on a layer that the PDK fills, of `edges`, but those of
/// `crossed`, and the block doesn't leave open, where the block's own fill
/// may be: inside its box, beyond the ring at its edge that its fill keeps
/// clear, `edges` nm wide by layer, and beyond its own shapes and pins on
/// that layer; and each two blocks whose boxes overlap, of which either has
/// fill of its own (as fill_exclusion.py's `over_reserved` did). `edges` are
/// a dict's items, a layer once each. `crossed` are the metals that blocks
/// route on (`LayoutRules.metals`, `m1` to `m5`), over which a parent's
/// shape stands on a block's fill, which gives way to it in the parent's
/// layout (decisions/layout_library.md, "A placed block's fill gives way to
/// the metal that its placers draw over it, ..."): a short with the block's
/// own shapes there is the connection check's, and a space to them DRC's.
/// The fill that the extraction leaves out, the dummy diffusion and poly,
/// and sky130A's `li`, which no parent routes on, stay held. So does the
/// bottom plate's metal of a MIM capacitor that the block draws, of
/// `plates`, each a capacitor's top plate's layer and its bottom plate's
/// (`CapacitorLayout.plate`, `.bottom`), where the block draws a shape of
/// that top plate's: a parent's metal there within the block, but on its
/// own shapes and pins, could join two capacitors' bottom plates into one,
/// which gf180mcuD's MIMTM.11 caps at 10,000 um^2 of top plate, as the
/// row's bound held it off the block until a parent routed over blocks on
/// `m1` to `m5` (decisions/layout_library.md, "A block carries its own
/// fill, ..."). A ring is a width, which a PDK gives of 0 or more; one less
/// than 0 grows the box, as Python's `Rect.grown` did, which refused one
/// past 64 bits (`Overflow`).
pub fn over_reserved(
    shapes: &[Shape<'_>],
    placed: &[Reserving<'_>],
    edges: &[(&str, i64)],
    crossed: &[&str],
    plates: &[(&str, &str)],
) -> Result<Vec<String>, Overflow> {
    let mut problems = Vec::new();
    for instance in placed {
        let block = &instance.block;
        let bbox = instance.bbox;
        // The bottom plates' metals of the capacitors that the block draws.
        let bottoms: Vec<&str> = plates
            .iter()
            .filter(|(plate, _)| instance.shapes.iter().any(|(layer, _)| layer == plate))
            .map(|(_, bottom)| *bottom)
            .collect();
        // The layers where the block's fill holds a parent's shape off it:
        // those that it fills, but the metals that blocks route on, where
        // its fill gives way to the parent's metal, other than its
        // capacitors' bottom plates' metal.
        let reserved: HashMap<&str, i64> = edges
            .iter()
            .filter(|(layer, _)| {
                !block.leaves_open(layer) && (!crossed.contains(layer) || bottoms.contains(layer))
            })
            .map(|(layer, edge)| (*layer, *edge))
            .collect();
        let mut own: HashMap<&str, Vec<Rect>> = HashMap::new();
        for (layer, rect) in instance.shapes {
            if reserved.contains_key(layer) {
                own.entry(layer)
                    .or_default()
                    .push(instance.transform.rect(rect));
            }
        }
        for (layer, rect) in instance.pins {
            own.entry(layer).or_default().push(*rect);
        }
        for shape in shapes {
            let Some(&edge) = reserved.get(shape.layer) else {
                continue;
            };
            if !shape.rect.overlaps(&bbox) {
                continue;
            }
            // A block narrower than twice the ring has no fill on the layer:
            // its spans exact, as Python's ints took them, either past 64
            // bits.
            let (width, height) = bbox.spans();
            if width.min(height) <= 2 * i128::from(edge) {
                continue;
            }
            let by = edge.checked_neg().ok_or(Overflow::Negated)?;
            let inner = bbox
                .checked_grown(by, by)
                .ok_or(Overflow::Grown)?
                .expect("a box wider than twice its ring keeps area within it");
            if !shape.rect.overlaps(&inner) {
                continue;
            }
            let inside = intersection(&shape.rect, &inner);
            if covered_by(&inside, own.get(shape.layer).into_iter().flatten()) {
                continue;
            }
            if crossed.contains(&shape.layer) {
                problems.push(format!(
                    "{layer} at {rect} is over {name} ({cell}), whose MIM capacitor's bottom \
                     plate is on {layer}: within the block a parent's {layer} stands only on \
                     its own shapes and pins, as it would join that plate to other metal of \
                     the plate's, another capacitor's plate among it, into one, which the \
                     decks cap (gf180mcuD's MIMTM.11): land on the block's pins from another \
                     layer, or route beside the block",
                    layer = shape.layer,
                    rect = shape.rect,
                    name = block.name,
                    cell = block.cell,
                ));
                continue;
            }
            problems.push(format!(
                "{layer} at {rect} is over {name} ({cell}), whose own fill is on {layer}, \
                 which gives way to a parent's metal only on the metals that blocks route \
                 on: route over a block on those, or on a layer that it leaves open \
                 (Layout.leave_open)",
                layer = shape.layer,
                rect = shape.rect,
                name = block.name,
                cell = block.cell,
            ));
        }
    }
    for (k, a) in placed.iter().enumerate() {
        for b in &placed[k + 1..] {
            let fills = a.block.fills_any(edges) || b.block.fills_any(edges);
            if fills && a.bbox.overlaps(&b.bbox) {
                problems.push(format!(
                    "{} ({}) and {} ({}) overlap, each with its own fill",
                    a.block.name, a.block.cell, b.block.name, b.block.cell
                ));
            }
        }
    }
    Ok(problems)
}

/// Each layer that the PDK fills, of `filled`, that a cell leaves open, of
/// `opened`, while a block among `placed` fills it, by the layers' names
/// and then the blocks' order (as fill_exclusion.py's `open_over_blocks` did).
pub fn open_over_blocks(opened: &[&str], placed: &[Block<'_>], filled: &[&str]) -> Vec<String> {
    let mut layers: Vec<&str> = opened
        .iter()
        .copied()
        .filter(|layer| filled.contains(layer))
        .collect();
    layers.sort_unstable();
    layers.dedup();
    let mut problems = Vec::new();
    for layer in layers {
        for block in placed {
            if !block.leaves_open(layer) {
                problems.push(format!(
                    "it leaves {layer} open, but {name} ({cell}) has its own fill on \
                     {layer}, which what places this cell could route over: leave it open \
                     in {name} too (Layout.leave_open), or not here",
                    name = block.name,
                    cell = block.cell,
                ));
            }
        }
    }
    problems
}

/// Whether `a` and `b` stand nearer each other than `space`, their
/// Euclidean distance under it, 0 where they touch: their gaps' squares
/// summed, exactly, against the space's square, as rows.md's "The placement
/// computes as another language can" compares a distance with a length.
/// fill_exclusion.py's `_apart` raised the square, as a float, to 0.5 by
/// the C library's `pow`, which rounds as each platform's library does
/// (glibc's and Apple's differ past 2^62 nm, the crate's test of `bridges`
/// at 64 bits); the exact comparison is the same as glibc's for any space
/// under `EXACT_SPACE`, and a PDK's is 20 um, so no layout moves.
fn nearer(a: &Rect, b: &Rect, space: i64) -> bool {
    let gap = |x: i64, y: i64| -> u128 {
        let found = i128::from(x) - i128::from(y);
        if found > 0 { found.unsigned_abs() } else { 0 }
    };
    if space <= 0 {
        return false;
    }
    let dx = gap(b.x0, a.x1).max(gap(a.x0, b.x1));
    let dy = gap(b.y0, a.y1).max(gap(a.y0, b.y1));
    let space = space.unsigned_abs() as u128;
    // Each gap is under 2^64, so its square fits; a sum past 128 bits is
    // past the space's square, under 2^126.
    (dx * dx)
        .checked_add(dy * dy)
        .is_some_and(|squared| squared < space * space)
}

/// The space, 2^26 nm (67 mm), under which comparing a distance with it
/// exactly is proven to give what glibc's `pow` gave of its float, within
/// 0.52 ulp and exact of a perfect square, where the fill exclusions drawn
/// hold it: at it and above, a square one short of the space's is a
/// distance that `pow` rounds to the space (gaps of 67,117,698 and 11,586
/// nm, at a space of 67,117,699 nm; commit 6873e8e68).
pub const EXACT_SPACE: i64 = 1 << 26;

/// Where a statement of blocks alone draws the PDK's fill exclusions over
/// `areas`: the box of each cluster of more than one of them, an area or a
/// cluster joining another where its box stands nearer the other's than
/// `space`, transitively, the first such pair in the clusters' order each
/// time (as fill_exclusion.py's `bridges` did). Refused, in words, where two areas
/// are compared at a space of `EXACT_SPACE` or more, which no PDK's is,
/// rather than answered otherwise than glibc's `pow` answered.
pub fn bridges(areas: &[Rect], space: i64) -> Result<Vec<Rect>, String> {
    if areas.len() > 1 && space >= EXACT_SPACE {
        return Err(format!(
            "the fill exclusion's space, {space} nm, is 2^26 nm or more, where a distance \
             compared with it exactly isn't proven the same as glibc's pow measured it, \
             which the fill exclusions drawn hold"
        ));
    }
    let mut found: Vec<Vec<Rect>> = areas.iter().map(|a| vec![*a]).collect();
    let bounding = |c: &[Rect]| Rect::bounding(c.iter().copied()).expect("a cluster has an area");
    loop {
        let mut joined = None;
        'search: for i in 0..found.len() {
            for j in i + 1..found.len() {
                if nearer(&bounding(&found[i]), &bounding(&found[j]), space) {
                    joined = Some((i, j));
                    break 'search;
                }
            }
        }
        let Some((i, j)) = joined else {
            break;
        };
        let taken = found.remove(j);
        found[i].extend(taken);
    }
    Ok(found
        .iter()
        .filter(|c| c.len() > 1)
        .map(|c| bounding(c))
        .collect())
}

/// What breaks the fill exclusion's space, `space` on its layer, `layer`,
/// in a finished cell's `shapes`, as `Cell.flat` gives them, its
/// statements' `areas` among them: two of the layer's shapes that face
/// each other across a gap under the space that what is drawn doesn't all
/// cover, and the merged layer meeting itself corner to corner under it,
/// each naming the statement whose box is one of the two, or the instances
/// whose markers they are, each problem once, in the order found. Nothing
/// where `layer` is "" or `space` 0 (as fill_exclusion.py's `crowded` did). The
/// corners are the decks' space check as the crate `cornered` computes it,
/// whose arguments are the caller's to read as KLayout, which the decks
/// run, reads them: a side within 32 bits, and `space` as KLayout's
/// `space_check` reads its argument, `corner_space`.
pub fn crowded(
    shapes: &[Flat<'_>],
    areas: &[Area<'_>],
    layer: &str,
    space: i64,
    corner_space: i64,
) -> Vec<String> {
    if layer.is_empty() || space == 0 {
        return Vec::new();
    }
    let marked: Vec<(&str, Rect)> = shapes
        .iter()
        .filter(|s| s.layer == layer)
        .map(|s| (s.path, s.rect))
        .collect();
    let rects: Vec<Rect> = marked.iter().map(|(_, r)| *r).collect();
    // A dict of the areas by their rectangles: the last statement of a
    // rectangle stands for it, as a later key's value replaces an earlier.
    let mut boxes: HashMap<Rect, &str> = HashMap::new();
    for area in areas {
        boxes.insert(area.rect, area.statement);
    }
    let is_box = |k: usize| marked[k].0.is_empty() && boxes.contains_key(&marked[k].1);
    let name = |k: usize| -> String {
        let (path, rect) = marked[k];
        if is_box(k) {
            return format!(
                "the {layer} that {} draws over its members' areas, at {rect}",
                boxes[&rect]
            );
        }
        let whose = if path.is_empty() {
            "the cell's own"
        } else {
            path
        };
        format!("{layer} at {rect} of {whose}")
    };
    // A shape at `point`, a statement's box before any other, then the
    // first.
    let holding = |point: (i64, i64)| -> usize {
        let (x, y) = point;
        (0..rects.len())
            .filter(|&k| {
                let r = &rects[k];
                r.x0 <= x && x <= r.x1 && r.y0 <= y && y <= r.y1
            })
            .min_by_key(|&k| (!is_box(k), k))
            .expect("a corner stands on a shape of the layer")
    };
    let said = format!(
        "under {layer}'s space, {} um, which fill exclusions keep wherever they don't \
         merge, a notch within one too",
        um(space)
    );
    let mut problems: Vec<String> = Vec::new();
    for (i, a) in rects.iter().enumerate() {
        for (j, b) in rects.iter().enumerate().skip(i + 1) {
            let Some(found) = a.facing_gap(b, space) else {
                continue;
            };
            if covered_by(&found.strip, &rects) {
                continue;
            }
            problems.push(format!(
                "{} and {} face each other {} um apart, {said}",
                name(i),
                name(j),
                um(found.gap)
            ));
        }
    }
    for meeting in cornered::cornered(&rects, 0, corner_space) {
        if meeting.kind != cornered::Kind::Space {
            continue;
        }
        problems.push(format!(
            "{} and {} meet corner to corner {} um apart, {said}",
            name(holding(meeting.first)),
            name(holding(meeting.second)),
            format_fixed(meeting.distance / 1000.0, 3)
        ));
    }
    let mut seen = std::collections::HashSet::new();
    problems.retain(|p| seen.insert(p.clone()));
    problems
}

/// Each stated area of `areas` that reaches where a block among `placed`
/// may stand its own fill: inside its box, beyond the areas that it states
/// and the strips between them and its box's edge, or across a strip
/// deeper, from the edge toward the area, than the least of the rings,
/// `rings` nm by layer, that its fill keeps inside its box on the layers
/// that it doesn't leave open (as fill_exclusion.py's `reaching_fill` did).
/// `rings` are a dict's items, a layer once each.
pub fn reaching_fill(
    areas: &[Area<'_>],
    placed: &[Reaching<'_>],
    rings: &[(&str, i64)],
) -> Vec<String> {
    let mut problems = Vec::new();
    for area in areas {
        for instance in placed {
            let block = &instance.block;
            let bbox = instance.bbox;
            if !area.rect.overlaps(&bbox) {
                continue;
            }
            let Some(ring) = rings
                .iter()
                .filter(|(layer, _)| !block.leaves_open(layer))
                .map(|(_, ring)| *ring)
                .min()
            else {
                continue;
            };
            let mut allowed: Vec<Rect> = instance.stated.to_vec();
            for a in instance.stated {
                // Each strip with its depth, from the box's edge toward the
                // area: across x for the left and right ones, across y for
                // the bottom and top ones, whatever its length along it.
                let depth = |far: i64, near: i64| i128::from(far) - i128::from(near);
                for (x0, y0, x1, y1, deep) in [
                    (bbox.x0, a.y0, a.x0, a.y1, depth(a.x0, bbox.x0)),
                    (a.x1, a.y0, bbox.x1, a.y1, depth(bbox.x1, a.x1)),
                    (a.x0, bbox.y0, a.x1, a.y0, depth(a.y0, bbox.y0)),
                    (a.x0, a.y1, a.x1, bbox.y1, depth(bbox.y1, a.y1)),
                ] {
                    if x0 < x1 && y0 < y1 && deep <= i128::from(ring) {
                        allowed.push(Rect::new(x0, y0, x1, y1));
                    }
                }
            }
            let inside = intersection(&area.rect, &bbox);
            if !covered_by(&inside, &allowed) {
                problems.push(format!(
                    "{statement}'s area, {rect}, reaches into {name} ({cell}) where its own \
                     fill may stand: beyond the areas that it states and the strips, no wider \
                     than its fill's ring, {ring} um, between them and its edge",
                    statement = area.statement,
                    rect = area.rect,
                    name = block.name,
                    cell = block.cell,
                    ring = um(ring),
                ));
            }
        }
    }
    problems
}

#[cfg(test)]
#[path = "fill_exclusion_tests.rs"]
mod tests;
