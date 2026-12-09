// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Checks of the techniques that a cell's rows state, made from the drawn cell,
//! which `finish` runs on every cell that has rows
//! (proposals/done/layout_in_rust.md, step 3): the dummy fingers at the native
//! rows' ends (`undummied`), the taps butted against them (`unbutted`), and the
//! marks between neighbours that share their diffusion or don't
//! (`unmarked_sharing`), each found among the rows' bands of diffusion and taps
//! (`bands`); the metal that a cell's statements state (`stated_metal`); the
//! metal over matched devices' gates (`matched_gates`); the dummy switches
//! beside their switches (`dummy_switches`); and the guard rings closed around
//! their rows (`rings`).
//!
//! A technique is chosen by a block's author, an agent or a solver, and the
//! library or the lowering draws it by its rules. These checks don't trust
//! either: they read the cell's shapes, as LVS reads them for the connections
//! and `pinning` for the pins, and compare them with what was stated.
//! `finish` runs them on every cell that has rows, in milliseconds, as it
//! checks the pins.
//!
//! The rows' axis is at x = 0, and their rows are the bands of diffusion and
//! taps that stack from the top of the rows down, one per row of transistors or
//! taps. A transistor's finger is a "diff" shape without a net, its channel
//! (cell.proto), whose gate is the net of the "poly" over it, and whose source
//! and drain are the nets of the "diff" shapes beside it: a device's fingers
//! are the channels with its gate, and its source and drain beside them, as
//! the fingers' recognition (the crate `fingers`) recognises them.
//!
//! The words, orders and corners are the Python's: channels sorted by
//! their left edges, stably, nets sorted by their names, a row named by
//! its words, which the caller gives where a problem is written alone
//! (`words`, its `repr`, as the Python's f-string read it), lengths in um as
//! Python's `/` and format "g" write them, an index of a list as Python's
//! is, a negative one from its end, and past it an IndexError
//! (`Refusal::Index`), and a rectangle that Python's `Rect` refuses as
//! empty a ValueError in its words (`Refusal::Empty`).

use circuit_rust_proto::ledare::Mosfet;
use geometry::{Empty, Rect};
use python_format::{format_g, true_divide, true_divide_wide};
use std::collections::{BTreeSet, HashMap};

pub mod dummy_switches;
mod index;
pub mod matched_gates;
pub mod rings;
pub mod stated_metal;

/// What a check refuses where the Python raised.
#[derive(Clone, Debug, PartialEq)]
pub enum Refusal<E> {
    /// A rectangle that Python's `Rect` refuses as empty: its ValueError.
    Empty(Empty),
    /// An index past a list's or a tuple's end: Python's IndexError, in its
    /// words, "list index out of range" or "tuple index out of range".
    Index(&'static str),
    /// What a reading that the caller gives raised: the figures that
    /// `unmarked_sharing` reads, or a row's or a statement's words.
    Raised(E),
    /// What the rules or a via's pads raised, as Python's `Tech` and
    /// primitives.py raised it (`stated_metal`).
    Drawn(devices::Error),
    /// Python's ValueError in its words, of a layer that isn't a metal, as
    /// `tuple.index` raised it (`stated_metal`).
    Value(String),
    /// An edge past the 64 bits that a `Rect` holds, Python's
    /// OverflowError (`stated_metal`).
    Overflow,
    /// The layer of the shape at this place among those given, whose name
    /// isn't valid Unicode, where the Python read it as text: the
    /// UnicodeEncodeError of encoding it (`stated_metal::Metal`).
    UnreadableLayer(usize),
    /// The net of the shape at this place among those given, likewise.
    UnreadableNet(usize),
    /// Python's KeyError of a name that a mapping lacks, as a member that
    /// the circuit's MOSFETs don't hold, or a row that a ring names
    /// (`matched_gates`, `rings`).
    Key(String),
    /// What the shares' arithmetic raised, as the statements' crate gives
    /// it (`matched_gates`).
    Arithmetic(statements::Arithmetic),
}

impl<E> From<Empty> for Refusal<E> {
    fn from(empty: Empty) -> Self {
        Refusal::Empty(empty)
    }
}

/// A shape of the cell's, as these read it: its layer, rectangle and net,
/// "" for none, and the identities of the shape and of its rectangle, as
/// Python's `is` tells two values apart.
#[derive(Clone, Copy, Debug)]
pub struct Shape<'a> {
    pub layer: &'a str,
    pub rect: Rect,
    pub net: &'a str,
    pub id: usize,
    pub rect_id: usize,
}

/// A row of transistors, as these read its declaration (`Transistors`):
/// its devices, left and, of a mirrored row, right; its dummies at each
/// outer end, its marks between neighbours, and whether it states its
/// taps butted.
#[derive(Clone, Debug)]
pub struct Transistors<'a> {
    pub left: Vec<&'a str>,
    pub right: Option<Vec<&'a str>>,
    pub dummies: i64,
    pub marks: Vec<&'a str>,
    pub butted: bool,
}

/// A row of the native rows, from the top down: of a row of transistors,
/// its declaration; a row of taps has none. Its words, which a problem
/// names it by, the checks ask of the caller (`words`), by its place.
#[derive(Clone, Debug)]
pub struct Row<'a> {
    pub transistors: Option<Transistors<'a>>,
}

/// The words of row `k`, its `repr`, which a check asks where it writes a
/// problem of the row's, and only there, as the Python's f-string read it;
/// what it raises is the check's refusal (`Refusal::Raised`).
pub type Words<'w, E> = dyn FnMut(usize) -> Result<String, E> + 'w;

/// How a check names the rows: their places among the rows as declared,
/// where the passive rows were left out (`indices`), and the frame's place
/// among the frames side by side (`frame`).
#[derive(Clone, Copy, Debug, Default)]
pub struct Naming<'a> {
    pub indices: Option<&'a [i64]>,
    /// Whether `indices` is a tuple, whose IndexError Python words so.
    pub indices_tuple: bool,
    pub frame: Option<i64>,
}

impl Naming<'_> {
    /// Row `k`'s name, "rows[k]", within its frame where frames stand side
    /// by side.
    fn row<E>(&self, k: usize) -> Result<String, Refusal<E>> {
        let index = match self.indices {
            None => k as i64,
            Some(indices) => *indices.get(k).ok_or(Refusal::Index(if self.indices_tuple {
                TUPLE
            } else {
                LIST
            }))?,
        };
        let row = format!("rows[{index}]");
        Ok(match self.frame {
            Some(frame) => format!("frames[{frame}].{row}"),
            None => row,
        })
    }
}

/// A length in nm as Python writes it in um, `f"{nm / 1000:g}"`.
pub fn um(nm: i64) -> String {
    format_g(true_divide(nm, 1000))
}

/// A length in nm, of any sum of two of 64 bits, as Python writes it in um.
fn um_wide(nm: i128) -> String {
    format_g(true_divide_wide(nm, 1000))
}

/// A rectangle's width and height, exactly, as Python's ints give them.
fn width(rect: &Rect) -> i128 {
    i128::from(rect.x1) - i128::from(rect.x0)
}

fn height(rect: &Rect) -> i128 {
    i128::from(rect.y1) - i128::from(rect.y0)
}

/// Whether `rect` stands inside `extent`, edges included (`_inside`).
pub fn inside(rect: &Rect, extent: &Rect) -> bool {
    extent.x0 <= rect.x0 && rect.x1 <= extent.x1 && extent.y0 <= rect.y0 && rect.y1 <= extent.y1
}

/// The rows' active layers, whose bands are the rows (`_ACTIVE`).
const ACTIVE: [&str; 2] = ["diff", "tap"];

/// The y extents of the rows within `rows`, from the top down: the
/// `shapes` of diffusion and taps inside it, joined where their extents in
/// y overlap or touch (`bands`).
pub fn bands(shapes: &[Shape<'_>], rows: &Rect) -> Vec<(i64, i64)> {
    let mut spans: Vec<(i64, i64)> = (shapes.iter())
        .filter(|s| ACTIVE.contains(&s.layer) && inside(&s.rect, rows))
        .map(|s| (s.rect.y0, s.rect.y1))
        .collect();
    spans.sort_unstable();
    let mut joined: Vec<(i64, i64)> = Vec::new();
    for (y0, y1) in spans {
        match joined.last_mut() {
            Some(last) if y0 <= last.1 => last.1 = last.1.max(y1),
            _ => joined.push((y0, y1)),
        }
    }
    joined.reverse();
    joined
}

/// The problem where the bands aren't as many as the rows, which `what`
/// can't then be found in.
fn miscounted(found: usize, rows: &Rect, cells: usize, what: &str) -> String {
    format!(
        "the rows' diffusion and taps are in {found} bands from y = {} to {} um, but \
         {cells} rows are placed, so the rows' {what} can't be found",
        um(rows.y0),
        um(rows.y1)
    )
}

/// The rows of transistors among `cells`, with their places.
fn stated<'a, 'b>(cells: &'b [Row<'a>]) -> Vec<(usize, &'b Row<'a>, &'b Transistors<'a>)> {
    (cells.iter().enumerate())
        .filter_map(|(k, row)| row.transistors.as_ref().map(|t| (k, row, t)))
        .collect()
}

/// `devices` by name, as Python's dict looks a name up, once for a check.
fn by_name(devices: &[(String, Mosfet)]) -> HashMap<&str, &Mosfet> {
    devices.iter().map(|(n, m)| (n.as_str(), m)).collect()
}

/// `devices`' device `name`, as Python's dict lookup of a name finds it.
fn device<'b>(devices: &HashMap<&str, &'b Mosfet>, name: &str) -> Option<&'b Mosfet> {
    devices.get(name).copied()
}

/// The band of row `k` of `found`, across `rows`.
fn band(rows: &Rect, found: &[(i64, i64)], k: usize) -> Result<Rect, Empty> {
    let (y0, y1) = found[k];
    Rect::checked(rows.x0, y0, rows.x1, y1)
}

/// The channels inside `band`, the "diff" shapes without a net, sorted by
/// their left edges, stably, as Python's `sorted` by `x0` keeps them.
fn channels<'a>(shapes: &[Shape<'a>], band: &Rect) -> Vec<Shape<'a>> {
    let mut found: Vec<Shape<'a>> = (shapes.iter())
        .filter(|s| s.layer == "diff" && s.net.is_empty() && inside(&s.rect, band))
        .copied()
        .collect();
    found.sort_by_key(|s| s.rect.x0);
    found
}

/// The diffusion of a net inside `band`, in the shapes' order.
fn regions<'a>(shapes: &[Shape<'a>], band: &Rect) -> Vec<Shape<'a>> {
    (shapes.iter())
        .filter(|s| s.layer == "diff" && !s.net.is_empty() && inside(&s.rect, band))
        .copied()
        .collect()
}

/// Python's IndexError's words, of a list and of a tuple.
const LIST: &str = "list index out of range";
const TUPLE: &str = "tuple index out of range";

/// `items[index]`, as Python indexes a list: a negative index from its
/// end, and past either end an IndexError.
fn at<T: Copy, E>(items: &[T], index: impl Into<i128>) -> Result<T, Refusal<E>> {
    let (index, len) = (index.into(), items.len() as i128);
    let at = if index < 0 { index + len } else { index };
    if (0..len).contains(&at) {
        Ok(items[at as usize])
    } else {
        Err(Refusal::Index(LIST))
    }
}

fn plural(count: usize, one: &'static str, many: &'static str) -> &'static str {
    if count == 1 { one } else { many }
}

/// The nets of the poly over `channel`, sorted (`_gates`).
fn gates<'a>(channel: &Rect, polys: &[Shape<'a>]) -> Vec<&'a str> {
    let found: BTreeSet<&str> = (polys.iter())
        .filter(|p| p.rect.overlaps(channel))
        .map(|p| p.net)
        .collect();
    found.into_iter().collect()
}

/// The nets of the diffusion beside `channel`, sorted (`_beside`).
fn beside<'a>(channel: &Rect, regions: &[Shape<'a>]) -> Vec<&'a str> {
    let found: BTreeSet<&str> = (regions.iter())
        .filter(|r| r.rect.touches(channel))
        .map(|r| r.net)
        .collect();
    found.into_iter().collect()
}

fn joined_or(names: &[&str], none: &str) -> String {
    if names.is_empty() {
        none.to_owned()
    } else {
        names.join(" and ")
    }
}

/// How the dummy fingers that native rows `cells` (from the top down) drew,
/// within `rows`, their extent, differ from what their declarations state
/// (`Transistors.dummies`), from the cell's `shapes`: each row of transistors
/// has as many at each of its outer ends as it states, and no more, none where
/// it states none. They are the outermost fingers of its band (`bands`), each
/// with its gate on the row's bulk (the bulk of its `devices`) and diffusion of
/// one net on both sides. The next finger in is the row's end finger, of the
/// device that the row puts at that end (at a mirrored row's right end, its
/// right half's last): it has that device's gate, and its source and drain
/// beside it, and shares its diffusion with the innermost dummy. (Whether a
/// channel of the right nets is a dummy or a schematic device, which LVS tells,
/// the fingers' recognition (the crate `fingers`) decides: a schematic device on a
/// dummy's nets at a row's end, as the mirror bank's MD is, is the row's end
/// device here.) `indices` keeps the original row numbers where passive rows
/// have been filtered out, and `frame` names the frame's place in
/// `place_frames`. Neither changes band matching.
pub fn undummied<E>(
    shapes: &[Shape<'_>],
    rows: &Rect,
    cells: &[Row<'_>],
    devices: &[(String, Mosfet)],
    naming: Naming<'_>,
    words: &mut Words<'_, E>,
) -> Result<Vec<String>, Refusal<E>> {
    let devices = by_name(devices);
    let stated = stated(cells);
    if stated.is_empty() {
        return Ok(Vec::new());
    }
    let found = bands(shapes, rows);
    if found.len() != cells.len() {
        return Ok(vec![miscounted(found.len(), rows, cells.len(), "dummies")]);
    }
    let polys: Vec<Shape<'_>> = (shapes.iter())
        .filter(|s| s.layer == "poly" && !s.net.is_empty())
        .copied()
        .collect();
    let mut problems = Vec::new();
    for (k, _, transistors) in stated {
        let band = band(rows, &found, k)?;
        let order: Vec<Rect> = channels(shapes, &band).iter().map(|s| s.rect).collect();
        let regions = regions(shapes, &band);
        let first = *transistors.left.first().ok_or(Refusal::Index(TUPLE))?;
        let bulk = device(&devices, first).map_or("", |m| m.b.as_str());
        let right = match &transistors.right {
            None => *transistors.left.last().ok_or(Refusal::Index(TUPLE))?,
            Some(right) => *right.last().ok_or(Refusal::Index(TUPLE))?,
        };
        let reversed: Vec<Rect> = order.iter().rev().copied().collect();
        for (side, order, name) in [("left", &order, first), ("right", &reversed, right)] {
            let mut wrong = end(order, transistors.dummies, bulk, &regions, &polys)?;
            if wrong.is_empty()
                && let Some(device) = device(&devices, name)
            {
                let channel = at(order, transistors.dummies)?;
                wrong = end_finger(
                    &channel,
                    transistors.dummies,
                    name,
                    device,
                    &regions,
                    &polys,
                );
            }
            if !wrong.is_empty() {
                let row = naming.row(k)?;
                let said = words(k).map_err(Refusal::Raised)?;
                problems.push(format!("{row}, {said}: at its {side} end, {wrong}"));
            }
        }
    }
    Ok(problems)
}

/// What is wrong with the `count` dummies at one end of a row whose
/// channels are `order`, from that end inwards; "" if nothing is (`_end`).
fn end<E>(
    order: &[Rect],
    count: i64,
    bulk: &str,
    regions: &[Shape<'_>],
    polys: &[Shape<'_>],
) -> Result<String, Refusal<E>> {
    if order.len() as i64 <= count {
        let dummies = if count == 1 { "dummy" } else { "dummies" };
        return Ok(format!(
            "it has {} {}, too few for {count} {dummies} and an end finger",
            order.len(),
            plural(order.len(), "finger", "fingers")
        ));
    }
    for j in 0..count.max(0) {
        let channel = at(order, j)?;
        let gates = gates(&channel, polys);
        let beside = beside(&channel, regions);
        let where_ = format!("the finger at x = {} um", um(channel.x0));
        if gates != [bulk] {
            return Ok(format!(
                "{where_} has its gate on {}, not the bulk, {bulk}",
                joined_or(&gates, "nothing")
            ));
        }
        if beside.len() != 1 {
            return Ok(format!(
                "{where_} has diffusion of {} beside it, not of one net",
                joined_or(&beside, "none")
            ));
        }
    }
    if count == 0 {
        return Ok(String::new());
    }
    let (inner, end) = (at(order, i128::from(count) - 1)?, at(order, count)?);
    if !(regions.iter()).any(|r| r.rect.touches(&inner) && r.rect.touches(&end)) {
        return Ok(format!(
            "the dummy at x = {} um shares no diffusion with the end finger at x = {} um",
            um(inner.x0),
            um(end.x0)
        ));
    }
    Ok(String::new())
}

/// What is wrong with `channel`, the finger next in from a row's `count`
/// dummies at one end, which is the row's end finger, of `device`, named
/// `name`; "" if nothing is (`_end_finger`).
fn end_finger(
    channel: &Rect,
    count: i64,
    name: &str,
    device: &Mosfet,
    regions: &[Shape<'_>],
    polys: &[Shape<'_>],
) -> String {
    let gates = gates(channel, polys);
    let beside = beside(channel, regions);
    let terminals: Vec<&str> = BTreeSet::from([device.d.as_str(), device.s.as_str()])
        .into_iter()
        .collect();
    if gates == [device.g.as_str()] && beside == terminals {
        return String::new();
    }
    let dummies = format!("{count} {}", if count == 1 { "dummy" } else { "dummies" });
    let where_ = if count != 0 {
        format!("the finger next in from its {dummies}")
    } else {
        "its outer finger".to_owned()
    };
    format!(
        "{where_}, at x = {} um, has its gate on {} and diffusion of {} beside it, so it \
         isn't the end finger, {name}'s, with its gate on {} and diffusion of {} beside it: \
         the row has other than {dummies} at that end",
        um(channel.x0),
        joined_or(&gates, "nothing"),
        joined_or(&beside, "none"),
        device.g,
        terminals.join(" and ")
    )
}

/// How the taps butted against the diffusion of native rows `cells` (from the
/// top down), within `rows`, their extent, differ from what their declarations
/// state (`Transistors.butted`), from the cell's `shapes`: a butted row has a
/// tap touching each of the outermost regions of its band (`bands`) that is on
/// its bulk, a source tied to its body, outside the region's outer edge, on
/// that net, and none elsewhere; a tap touches no region on another net; and a
/// row that doesn't state it has no tap touching its diffusion. `indices` and
/// `frame` are as `undummied`'s.
pub fn unbutted<E>(
    shapes: &[Shape<'_>],
    rows: &Rect,
    cells: &[Row<'_>],
    devices: &[(String, Mosfet)],
    naming: Naming<'_>,
    words: &mut Words<'_, E>,
) -> Result<Vec<String>, Refusal<E>> {
    let devices = by_name(devices);
    let stated = stated(cells);
    if stated.is_empty() {
        return Ok(Vec::new());
    }
    let found = bands(shapes, rows);
    if found.len() != cells.len() {
        return Ok(vec![miscounted(
            found.len(),
            rows,
            cells.len(),
            "butted taps",
        )]);
    }
    let mut problems = Vec::new();
    for (k, _, transistors) in stated {
        let band = band(rows, &found, k)?;
        let mut regions = regions(shapes, &band);
        regions.sort_by_key(|s| s.rect.x0);
        let taps: Vec<Shape<'_>> = (shapes.iter())
            .filter(|s| s.layer == "tap" && inside(&s.rect, &band))
            .copied()
            .collect();
        let first = *transistors.left.first().ok_or(Refusal::Index(TUPLE))?;
        let bulk = device(&devices, first).map_or("", |m| m.b.as_str());
        let row = naming.row(k)?;
        // The taps abutting `region` outside its left or right edge, or
        // either where `side` is None.
        let butting = |region: &Shape<'_>, side: Option<&str>| -> Vec<Shape<'_>> {
            let r = &region.rect;
            (taps.iter())
                .filter(|t| {
                    ((side != Some("right") && t.rect.x1 == r.x0)
                        || (side != Some("left") && t.rect.x0 == r.x1))
                        && t.rect.y0 < r.y1
                        && r.y0 < t.rect.y1
                })
                .copied()
                .collect()
        };
        for region in &regions {
            for tap in butting(region, None) {
                if tap.net != region.net || region.net != bulk {
                    let said = words(k).map_err(Refusal::Raised)?;
                    problems.push(format!(
                        "{row}, {said}: a tap on {} butts its diffusion on {} at x = {} to {} um, \
                         where a butted tap butts a source on its body's net, {bulk}",
                        tap.net,
                        region.net,
                        um(region.rect.x0),
                        um(region.rect.x1)
                    ));
                }
            }
        }
        let (Some(left_x0), Some(right_x1)) = (
            regions.iter().map(|r| r.rect.x0).min(),
            regions.iter().map(|r| r.rect.x1).max(),
        ) else {
            continue;
        };
        let left_ends: Vec<&Shape<'_>> = regions.iter().filter(|r| r.rect.x0 == left_x0).collect();
        let right_ends: Vec<&Shape<'_>> =
            regions.iter().filter(|r| r.rect.x1 == right_x1).collect();
        for (side, ends) in [("left", &left_ends), ("right", &right_ends)] {
            if transistors.butted
                && ends.iter().any(|r| r.net == bulk)
                && !ends
                    .iter()
                    .any(|r| r.net == bulk && !butting(r, Some(side)).is_empty())
            {
                let said = words(k).map_err(Refusal::Raised)?;
                problems.push(format!(
                    "{row}, {said}: at its {side} end, no tap butts its source on {bulk}, its bulk, \
                     outside it, which the row states butted"
                ));
            }
        }
        if !transistors.butted {
            let inner: Vec<Shape<'_>> = regions.iter().flat_map(|r| butting(r, None)).collect();
            if let Some(first) = inner.first() {
                let said = words(k).map_err(Refusal::Raised)?;
                problems.push(format!(
                    "{row}, {said}: a tap on {} butts its diffusion, which the row doesn't state \
                     butted",
                    first.net
                ));
            }
            continue;
        }
        // A butted row's taps stand outside its outer ends alone.
        for region in &regions {
            for (side, outer) in [
                ("left", region.rect.x0 == left_x0),
                ("right", region.rect.x1 == right_x1),
            ] {
                if !outer && !butting(region, Some(side)).is_empty() {
                    let x = if side == "left" {
                        region.rect.x0
                    } else {
                        region.rect.x1
                    };
                    let said = words(k).map_err(Refusal::Raised)?;
                    problems.push(format!(
                        "{row}, {said}: a tap butts its diffusion on {} at its {side} edge, x = {} \
                         um, where the rows butt none, only outside its outer ends",
                        region.net,
                        um(x)
                    ));
                }
            }
        }
    }
    Ok(problems)
}

/// The marks between neighbouring devices (mos.rs's `MARKS`): "~" that
/// they share their diffusion, stepped where their widths differ, "/"
/// that they don't, and "." that they share it as "~" says, the shared
/// region keeping its contact.
const SHARE: &str = "~";
const BREAK: &str = "/";
const KEEP: &str = ".";

/// How the diffusion between neighbouring places of native rows `cells` (from
/// the top down), within `rows`, their extent, differs from what their marks
/// state (`Transistors.marks`), from the cell's `shapes`: neighbours marked "~"
/// or "." share it, and those marked "/" don't; a step, where neighbours of two
/// widths share it, stands only where a "~" or a "." marks them, the wider
/// finger's diffusion
/// reaching a diffusion end's length past its gate (`Dimensions.end`, as the
/// rows draw a diffusion's end, which keeps SKY130's poly.7 and GF180MCU's
/// DF.6) and the narrower gate at least poly's space to diffusion from it
/// (SKY130's poly.4, which its own deck doesn't hold at a gate's end cap, and
/// GF180MCU's PL.5b). The places are each row's devices, left to right, each
/// with its fingers (fingers x multiplier, split evenly between its places in
/// `cells`), after the dummies at the band's ends (`bands`); the neighbours are
/// a place's last channel and the next place's first, and they share where
/// diffusion of a net covers the region between them, where both are. A row
/// whose band, within its dummies, has other than its places' fingers is a
/// problem too, as its marks can't be checked there. `indices` and `frame` name
/// the rows as `undummied` names them.
///
/// `figures` gives a diffusion end's length past its gate and poly's space to
/// diffusion of a row whose first device is of the class that it is given,
/// read once the rows' bands are found, each row by its own class's, as a
/// frame may hold rows of several (proposals/done/mosfet_classes.md, "Step 6
/// design"); what they refuse is refused.
pub fn unmarked_sharing<E>(
    shapes: &[Shape<'_>],
    rows: &Rect,
    cells: &[Row<'_>],
    devices: &[(String, Mosfet)],
    naming: Naming<'_>,
    mut figures: impl FnMut(&str) -> Result<(i64, i64), E>,
    words: &mut Words<'_, E>,
) -> Result<Vec<String>, Refusal<E>> {
    let devices = by_name(devices);
    let stated = stated(cells);
    if stated.is_empty() {
        return Ok(Vec::new());
    }
    let found = bands(shapes, rows);
    if found.len() != cells.len() {
        return Ok(Vec::new());
    }
    // Each device's places among the rows, as Python's dict counts them.
    let mut places: HashMap<&str, i64> = HashMap::new();
    for (_, _, transistors) in &stated {
        let right = transistors.right.as_deref().unwrap_or(&[]);
        for name in transistors.left.iter().chain(right) {
            *places.entry(name).or_insert(0) += 1;
        }
    }
    // Read once the bands are found, of the first row's class, as before a
    // frame held rows of several classes, so that what they refuse is
    // refused whether or not a row's devices are found.
    let first = (stated.iter())
        .find_map(|(_, _, t)| t.left.first().and_then(|n| device(&devices, n)))
        .map_or("", |m| m.device_class.as_str());
    figures(first).map_err(Refusal::Raised)?;
    let mut problems = Vec::new();
    for (k, _, transistors) in stated {
        let band = band(rows, &found, k)?;
        let mut channels: Vec<Shape<'_>> = channels(shapes, &band);
        let regions: Vec<Rect> = regions(shapes, &band).iter().map(|s| s.rect).collect();
        let right = transistors.right.as_deref().unwrap_or(&[]);
        let names: Vec<&str> = transistors.left.iter().chain(right).copied().collect();
        let Some(mosfets) = (names.iter())
            .map(|n| device(&devices, n))
            .collect::<Option<Vec<&Mosfet>>>()
        else {
            continue;
        };
        let (end, space) = figures(&mosfets[0].device_class).map_err(Refusal::Raised)?;
        let counts: Vec<i128> = (names.iter().zip(&mosfets))
            .map(|(n, m)| {
                let placed = places.get(n).copied().unwrap_or(1);
                (i128::from(m.fingers) * i128::from(m.multiplier)).div_euclid(i128::from(placed))
            })
            .collect();
        let row = naming.row(k)?;
        if transistors.dummies != 0 {
            let dummies = i128::from(transistors.dummies);
            channels = python_slice(&channels, dummies, channels.len() as i128 - dummies);
        }
        let total: i128 = counts.iter().sum();
        if channels.len() as i128 != total {
            let said = words(k).map_err(Refusal::Raised)?;
            problems.push(format!(
                "{row}, {said}: its band has {} fingers within its dummies, where its devices' places \
                 have {total}, so the diffusion between them can't be checked against its marks",
                channels.len()
            ));
            continue;
        }
        let marks: Vec<&str> = if transistors.marks.is_empty() {
            vec![""; transistors.left.len().saturating_sub(1)]
        } else {
            transistors.marks.clone()
        };
        // Each boundary between neighbouring places of a half: the places'
        // index and its mark, a mirrored row's right half's the left's at
        // the mirrored places.
        let mut boundaries: Vec<(usize, &str)> = marks.iter().copied().enumerate().collect();
        if transistors.right.is_some() {
            let first = transistors.left.len();
            boundaries.extend(marks.iter().rev().enumerate().map(|(j, m)| (first + j, *m)));
        }
        let starts = offsets(&counts);
        for (p, mark) in boundaries {
            let start = at(&starts, p as i128 + 1)?;
            let a = at(&channels, start - 1)?;
            let b = at(&channels, start)?;
            let wrong = sharing(&a, &b, mark, &regions, end, space)?;
            if !wrong.is_empty() {
                let (left, right) = (at(&names, p as i128)?, at(&names, p as i128 + 1)?);
                let said = words(k).map_err(Refusal::Raised)?;
                problems.push(format!(
                    "{row}, {said}: between {left} and {right}, {wrong}"
                ));
            }
        }
    }
    Ok(problems)
}

/// Each place's first finger among a row's, the counts' sums before it, and
/// all of them last: `[sum(counts[:p]) for p in range(len(counts) + 1)]`,
/// in one pass, a running sum, where the Python summed each prefix anew,
/// quadratic in the places (commit 03c406a0d). The tests count its additions.
fn offsets(counts: &[i128]) -> Vec<i128> {
    let mut found = Vec::with_capacity(counts.len() + 1);
    let mut sum = 0;
    found.push(sum);
    for count in counts {
        #[cfg(test)]
        tests::ADDED.with(|added| added.set(added.get() + 1));
        sum += count;
        found.push(sum);
    }
    found
}

/// `items[start:stop]`, as Python slices a list.
fn python_slice<T: Copy>(items: &[T], start: i128, stop: i128) -> Vec<T> {
    let len = items.len() as i128;
    let bound = |i: i128| if i < 0 { (i + len).max(0) } else { i.min(len) };
    let (start, stop) = (bound(start), bound(stop));
    if start >= stop {
        return Vec::new();
    }
    items[start as usize..stop as usize].to_vec()
}

/// What is wrong with the diffusion between neighbouring channels `a` and
/// `b`, left to right, as the mark between them states it; "" if nothing
/// is (`_sharing`).
fn sharing<E>(
    a: &Shape<'_>,
    b: &Shape<'_>,
    mark: &str,
    regions: &[Rect],
    end: i64,
    space: i64,
) -> Result<String, Refusal<E>> {
    let (ar, br) = (&a.rect, &b.rect);
    let (y0, y1) = (ar.y0.max(br.y0), ar.y1.min(br.y1));
    let shared = y0 < y1 && covers(&Rect::checked(ar.x1, y0, br.x0, y1)?, regions);
    let stepped = (ar.y0, ar.y1) != (br.y0, br.y1);
    if mark == BREAK {
        return Ok(if shared {
            "marked \"/\" not to, they share their diffusion".to_owned()
        } else {
            String::new()
        });
    }
    if !shared {
        return Ok(if mark.is_empty() {
            String::new()
        } else {
            format!("marked \"{mark}\" to share their diffusion, they don't")
        });
    }
    if !stepped {
        return Ok(String::new());
    }
    if mark != SHARE && mark != KEEP {
        return Ok(format!(
            "where no \"~\" marks it, their diffusion steps between their widths, {} and {} um",
            um_wide(height(ar)),
            um_wide(height(br))
        ));
    }
    // The wider channel's, as Python's `is` tells `a` apart.
    let wide_is_a = height(ar) > height(br) || a.rect_id == b.rect_id;
    let (wide, narrow) = if wide_is_a { (ar, br) } else { (br, ar) };
    // The wider channel's height beyond the narrower one's: the step's.
    let beyond = if wide.y0 < narrow.y0 {
        Rect::checked(ar.x1, wide.y0, br.x0, narrow.y0)?
    } else {
        Rect::checked(ar.x1, narrow.y1, br.x0, wide.y1)?
    };
    let reach = reach(&beyond, regions, wide_is_a)?;
    if reach < i128::from(end) {
        return Ok(format!(
            "the wider finger's diffusion reaches {} um past its gate where the narrower's \
             doesn't, less than a diffusion end's {} um",
            um_wide(reach),
            um(end)
        ));
    }
    if width(&beyond) - reach < i128::from(space) {
        return Ok(format!(
            "the step stands {} um from the narrower finger's gate, less than poly's space to \
             diffusion, {} um",
            um_wide(width(&beyond) - reach),
            um(space)
        ));
    }
    Ok(String::new())
}

/// How far from its left end (or its right, if not `from_left`) `regions`
/// cover `strip` across its whole height without a gap (`_reach`).
fn reach<E>(strip: &Rect, regions: &[Rect], from_left: bool) -> Result<i128, Refusal<E>> {
    let mut edges: BTreeSet<i64> = BTreeSet::from([strip.x0, strip.x1]);
    for r in regions.iter().filter(|r| r.overlaps(strip)) {
        for x in [r.x0, r.x1] {
            edges.insert(strip.x1.min(strip.x0.max(x)));
        }
    }
    let mut edges: Vec<i64> = edges.into_iter().collect();
    if !from_left {
        edges.reverse();
    }
    let first = edges[0];
    let mut reached = first;
    for &x in &edges[1..] {
        let piece = Rect::checked(reached.min(x), strip.y0, reached.max(x), strip.y1)?;
        if !covers(&piece, regions) {
            break;
        }
        reached = x;
    }
    Ok((i128::from(reached) - i128::from(first)).abs())
}

/// Whether the union of `regions` covers `rect` (geometry's `covered`).
fn covers(rect: &Rect, regions: &[Rect]) -> bool {
    geometry::covered::<std::convert::Infallible>(rect, regions.iter().copied().map(Ok))
        .unwrap_or_else(|never| match never {})
}

#[cfg(test)]
#[path = "techniques_tests.rs"]
mod tests;
