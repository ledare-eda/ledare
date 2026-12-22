// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The rows' shapes: each transistor row drawn by the
//! devices' `mos_row` in its own coordinates, centred on x = 0 with its
//! sources and drains up ([`build_mos`]), and each tap row 1 um wide from x
//! = 0 ([`upright`], both); then turned over for sources and drains down
//! ([`turned`], and [`facing`] for every row as its declaration turns it)
//! and moved into place ([`shifted`]).
//!
//! A row that isn't mirrored is centred on the middle of its diffusion,
//! rounded down to the grid. A symmetric row is drawn half by half, each
//! from its own transistors and ending at x = 0, the axis, and the right
//! half is mirrored (x to -x): the halves' shapes are mirror images, with
//! each half's own nets. Where the halves' diffusion doesn't meet at the
//! axis, their straps nearest it keep [`axis_clearance`] from it. A row's
//! dummies stand at its outer ends. A mirrored row's regions drawn without
//! a contact and their images take one length, and its heads beside them
//! are placed as one problem over both halves.
//!
//! Every answer is Python's: the shapes, terminals and fingers in the order
//! that the Python building that this replaced made them, its divisions rounded down as Python's `//`
//! rounds, and its errors its words.

use std::collections::BTreeSet;

use devices::mos::{self, Dummy, Group, RowOptions, TapOptions, Terminal};
use devices::{Rect, Shape, ceil, floor, primitives};
use tech::{LeastRows, Tech};

use crate::planning::{MosRow, Row};
use crate::{Error, Result, difference, strictly, sum};

/// How far from the axis the straps of a mirrored row's halves keep, where
/// their diffusion doesn't meet at it: far enough for "m2" tracks that
/// reach half a via pad past mirror images' straps, x and -x, towards the
/// axis to keep the space of "m2" across it, on the grid. A `matched`
/// strap's first via1 has its "m2" pad enclose it by the PDK's figure for a
/// matched device's cuts (`Tech::matched_enclosure`), as the lowering draws
/// it, which reaches further where the figure is the larger.
pub fn axis_clearance(tech: &Tech, least: LeastRows, matched: bool) -> Result<i64> {
    let via1 = primitives::via_pad(tech, "m2", "via1", true)?;
    let via2 = primitives::via_pad(tech, "m2", "via2", true)?;
    let mut widest = via1.width().max(via2.width());
    if matched && tech.holds_matched_cuts()? {
        let figure = tech.snap_up(tech.matched_enclosure("m2", "via1")?)?;
        widest = widest.max(tech.cut("via1")?.size_nm + 2 * figure);
    }
    let space = tech.drawn_space("m2", None, least)?;
    Ok(tech.snap_up(floor(widest, 2)? + ceil(space, 2)?)?)
}

/// `r` mirrored about x = 0.
fn mirrored_rect(r: &Rect) -> Result<Rect> {
    Ok(Rect::checked(-r.x1, r.y0, -r.x0, r.y1)?)
}

/// `r` turned over about y = 0.
fn flipped_rect(r: &Rect) -> Result<Rect> {
    Ok(Rect::checked(r.x0, -r.y1, r.x1, -r.y0)?)
}

fn mirrored(shapes: &[Shape]) -> Result<Vec<Shape>> {
    shapes
        .iter()
        .map(|s| {
            Ok(Shape {
                layer: s.layer.clone(),
                rect: mirrored_rect(&s.rect)?,
                net: s.net.clone(),
            })
        })
        .collect()
}

/// `shapes` without those equal to one before them.
fn unique(shapes: Vec<Shape>) -> Vec<Shape> {
    let mut seen: std::collections::HashSet<(String, Rect, String)> =
        std::collections::HashSet::new();
    shapes
        .into_iter()
        .filter(|s| seen.insert((s.layer.clone(), s.rect, s.net.clone())))
        .collect()
}

/// What a row asks of its widths besides its groups: the groups' sorted
/// unique widths (`RowOptions::widths`), of a row's groups and of its
/// images, used to size gate-head clearance and as the low-level contact
/// guard (placement checks all rows' finger widths up front and lists
/// every offending device).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Widths {
    pub groups: Vec<i64>,
    pub images: Vec<i64>,
}

impl Widths {
    /// The sorted unique finger widths of `row`'s groups and of its images.
    pub fn of(row: &MosRow) -> Self {
        let sorted = |groups: &[Group]| -> Vec<i64> {
            groups
                .iter()
                .map(|g| g.width)
                .collect::<BTreeSet<_>>()
                .into_iter()
                .collect()
        };
        Self {
            groups: sorted(&row.groups),
            images: sorted(&row.images),
        }
    }
}

/// Each of `rows` drawn in its own coordinates: transistor rows centred on
/// x = 0 with their sources and drains up ([`build_mos`]), their heads on
/// the nets of `single` one cut, and tap rows 1 um wide from x = 0. Each
/// transistor row's widths are `widths`', in its order among them, and the
/// nets whose contacts in it nothing takes `untaken`'s at its index among
/// `rows`, none where `untaken` stops short of it.
pub fn upright(
    tech: &Tech,
    least: LeastRows,
    rows: &[Row],
    single: &[String],
    widths: &[Widths],
    untaken: &[Vec<String>],
) -> Result<Vec<mos::Row>> {
    let views = vec![tech; rows.len()];
    upright_by(&views, least, rows, single, widths, untaken)
}

/// [`upright`], each of `rows` drawn by its own view, `views`' at its index:
/// a mixed frame's (proposals/done/mosfet_classes.md, "Step 6 design"), a row
/// of transistors by its class's, a tap row by the view under its markers.
pub fn upright_by(
    views: &[&Tech],
    least: LeastRows,
    rows: &[Row],
    single: &[String],
    widths: &[Widths],
    untaken: &[Vec<String>],
) -> Result<Vec<mos::Row>> {
    let mut widths = widths.iter();
    rows.iter()
        .enumerate()
        .map(|(k, row)| match row {
            Row::Mos(row) => {
                let found = widths
                    .next()
                    .ok_or_else(|| Error::value("a transistor row's widths"))?;
                let nets = untaken.get(k).map_or(&[][..], Vec::as_slice);
                build_mos(views[k], least, row, single, found, nets)
            }
            Row::Tap(row) => Ok(mos::tap_row(
                views[k],
                least,
                &row.kind,
                &row.net,
                0,
                1000,
                TapOptions {
                    rail_width: 0,
                    contact_rows: 1,
                    array_across: false,
                    height: 0,
                },
            )?),
        })
        .collect()
}

/// A transistor row, centred on x = 0, sources and drains up, its heads on
/// the nets of `single` one cut, the top straps of the regions on the nets
/// of `untaken`, whose contacts nothing takes, at their least area where
/// their regions hold it (`mos::mos_row`), and the regions of its plan's
/// joins `uncontacted` without a contact, its heads beside them placed as
/// one problem over the row, a mirrored row's over both halves, each
/// half's in its own frame (`mos::placed_halves`): a region and its image
/// both without a contact, of one length, where both share diffusion at one
/// width, and both with one otherwise. A dummy group that it was given
/// stands by its index among the row's groups and then its images.
pub fn build_mos(
    tech: &Tech,
    least: LeastRows,
    row: &MosRow,
    single: &[String],
    widths: &Widths,
    untaken: &[String],
) -> Result<mos::Row> {
    build_mos_with(tech, least, row, single, widths, untaken, &[])
}

/// [`build_mos`], `heads` too drawn with one cut, each by its gate net and
/// its place among the row's gate terminals of that net, left to right from
/// 0, as the rows number them where they name the row's pins: of a mirrored
/// row, each half draws those of its own heads that are named, a head
/// joined across the axis by both, so the row is drawn once for its
/// terminals and again with them ([`half_heads`]).
pub fn build_mos_with(
    tech: &Tech,
    least: LeastRows,
    row: &MosRow,
    single: &[String],
    widths: &Widths,
    untaken: &[String],
    heads: &[(String, usize)],
) -> Result<mos::Row> {
    let options = |widths: &[i64]| RowOptions {
        axis: None,
        join: false,
        clearance: 0,
        dummies: row.dummies,
        single: single.to_vec(),
        heads: Vec::new(),
        marks: row.marks.clone(),
        butted: row.butted,
        widths: widths.to_vec(),
        untaken: untaken.to_vec(),
        uncontacted: row.uncontacted.clone(),
        placed: None,
        axis_butted: false,
        axis_matched: false,
        head_contact_top: None,
    };
    if !row.symmetric {
        let mut asked = options(&widths.groups);
        asked.heads = heads.to_vec();
        let built = mos::mos_row(tech, least, &row.groups, &asked)?;
        let shift = -tech.snap_down(floor(built.active.x0 + built.active.x1, 2)?)?;
        return Ok(shifted(&built, shift, 0));
    }
    let (built, places) = build_halves(tech, least, row, widths, &options, [&[], &[]])?;
    if heads.is_empty() {
        return Ok(built);
    }
    let named = half_heads(&built, &places, heads);
    Ok(build_halves(tech, least, row, widths, &options, [&named[0], &named[1]])?.0)
}

/// Each head of a half among a mirrored row's gate terminals: its net, its
/// place among the half's heads of that net with a terminal, left to right
/// in the half's own frame, and its terminal's strap's x0 and x1 in the
/// row's ([`build_halves`]).
type HalfPlaces = [Vec<(String, usize, (i64, i64))>; 2];

/// Of `heads`, places among `built`'s gate terminals of their nets, left to
/// right ([`build_mos_with`]), each half's own, by its place among its
/// heads ([`HalfPlaces`]): a head that both halves draw, joined across the
/// axis, is both's.
fn half_heads(
    built: &mos::Row,
    places: &HalfPlaces,
    heads: &[(String, usize)],
) -> [Vec<(String, usize)>; 2] {
    // The row's gate terminals of `net`, left to right, by x0 and x1.
    let row_of = |net: &str| -> Vec<(i64, i64)> {
        let mut found: Vec<(i64, i64)> = (built.terminals.iter())
            .filter(|t| t.side == "gate" && t.net == net)
            .map(|t| (t.strap.x0, t.strap.x1))
            .collect();
        found.sort_by_key(|&(x0, x1)| x0 + x1);
        found
    };
    places.clone().map(|half| {
        half.into_iter()
            .filter(|(net, _, strap)| {
                let place = row_of(net).iter().position(|s| s == strap);
                place.is_some_and(|at| heads.iter().any(|(n, k)| n == net && *k == at))
            })
            .map(|(net, k, _)| (net, k))
            .collect()
    })
}

/// Whether `row` contains any group whose finger width is below its pre-flare
/// straight contact-column / butted-tap minimum width (on either half of a
/// mirrored row), matching `mos::group_min_widths`.
pub(crate) fn newly_admitted(tech: &Tech, row: &MosRow) -> Result<bool> {
    let left_mins =
        mos::group_min_widths(tech, &row.groups, &row.marks, row.butted, row.symmetric)?;
    if row
        .groups
        .iter()
        .zip(&left_mins)
        .any(|(g, &min)| g.width < min)
    {
        return Ok(true);
    }
    if row.symmetric {
        let right_mins = mos::group_min_widths(tech, &row.images, &row.marks, row.butted, true)?;
        if row
            .images
            .iter()
            .zip(&right_mins)
            .any(|(g, &min)| g.width < min)
        {
            return Ok(true);
        }
    }
    Ok(false)
}

/// A mirrored row ([`build_mos`]), each half drawing `heads[i]`, its own
/// heads that keep one cut, by their places among its own
/// (`RowOptions::heads`); and its halves' heads among its gate terminals
/// ([`HalfPlaces`]).
fn build_halves(
    tech: &Tech,
    least: LeastRows,
    row: &MosRow,
    widths: &Widths,
    options: &dyn Fn(&[i64]) -> RowOptions,
    heads: [&[(String, usize)]; 2],
) -> Result<(mos::Row, HalfPlaces)> {
    // Each half from its own devices, the right one mirrored: the halves'
    // shapes are mirror images, with each half's own nets, where they share
    // diffusion alike (they may not where nets have no image). Across the
    // axis, the diffusion is shared if both halves end on one net, and the
    // heads are joined if both end on one gate net with as many groups on
    // their last head: a joined head is symmetric about the axis, so one
    // longer on one side would reach over the other side's other gates.
    let (last, image_last) = match (row.groups.last(), row.images.last()) {
        (Some(last), Some(image_last)) => (last, image_last),
        _ => {
            return Err(Error::Devices(devices::Error::Index(
                "list index out of range".into(),
            )));
        }
    };
    let axis = if last.last()? == image_last.last()? && last.width == image_last.width {
        "shared"
    } else {
        "gap"
    };
    let join = last.g == image_last.g
        && head_run(&row.groups, &row.marks)? == head_run(&row.images, &row.marks)?;
    let clearance = axis_clearance(tech, least, last.matched || image_last.matched)?;
    let asked = |widths: &[i64], heads: &[(String, usize)]| {
        let mut asked = options(widths);
        asked.axis = Some(axis.to_string());
        asked.join = join;
        asked.clearance = clearance;
        asked.heads = heads.to_vec();
        asked
    };
    let mut asked = [
        asked(&widths.groups, heads[0]),
        asked(&widths.images, heads[1]),
    ];
    let is_newly_admitted = newly_admitted(tech, row)?;
    if axis == "shared" && is_newly_admitted {
        let axis_butted = row.butted
            && (mos::last_in_butted_run(&row.groups, &row.marks, true, true)?
                || mos::last_in_butted_run(&row.images, &row.marks, true, true)?);
        let axis_matched = last.matched || image_last.matched;
        for a in &mut asked {
            a.axis_butted = axis_butted;
            a.axis_matched = axis_matched;
        }
        if join {
            let common = mos::shared_uncontacted_joins(
                tech,
                (&row.groups, &asked[0]),
                (&row.images, &asked[1]),
            )?;
            asked[0].uncontacted = common.clone();
            asked[1].uncontacted = common;
            let left_top = mos::row_head_contact_top(tech, least, &row.groups, &asked[0])?;
            let right_top = mos::row_head_contact_top(tech, least, &row.images, &asked[1])?;
            let unified_top = left_top.min(right_top);
            asked[0].head_contact_top = Some(unified_top);
            asked[1].head_contact_top = Some(unified_top);
            let left_head = mos::joined_head_spec(tech, least, &row.groups, &asked[0])?;
            let right_head = mos::joined_head_spec(tech, least, &row.images, &asked[1])?;
            if left_head != right_head {
                for a in &mut asked {
                    a.join = false;
                    a.head_contact_top = None;
                }
            }
        }
    }
    // The halves' heads beside their regions without a contact, placed as
    // one problem over both, each half's in its own frame.
    if let Some((left, right)) = mos::placed_halves(
        tech,
        least,
        (&row.groups, &asked[0]),
        (&row.images, &asked[1]),
    )? {
        for (asked, placed) in asked.iter_mut().zip([left, right]) {
            asked.uncontacted = placed.lengths.iter().map(|&(join, _)| join).collect();
            asked.placed = Some(placed);
        }
    } else {
        asked[0].uncontacted.clear();
        asked[1].uncontacted.clear();
    }
    let mut halves = Vec::with_capacity(2);
    for (groups, asked) in [&row.groups, &row.images].into_iter().zip(&asked) {
        let half = mos::mos_row(tech, least, groups, asked)?;
        let end = half.end;
        halves.push(shifted(&half, -end, 0));
    }
    let right = halves.pop().expect("two halves");
    let left = halves.pop().expect("two halves");
    let mut shapes = left.shapes.clone();
    shapes.extend(mirrored(&right.shapes)?);
    let mut shapes = unique(shapes);
    // Each half's nitride poly cut keeps apart from its own mirror image
    // (npc.2); where the halves differ, they may be too close to each other.
    let cuts: Vec<Rect> = shapes
        .iter()
        .filter(|s| s.layer == "npc")
        .map(|s| s.rect)
        .collect();
    if cuts.len() == 2 && !cuts[0].touches(&cuts[1]) {
        let space = u128::from(tech.space("npc", None)?.unsigned_abs());
        let near = cuts[0]
            .squared_distance(&cuts[1])
            .is_some_and(|squared| squared < space * space);
        if near {
            shapes.retain(|s| s.layer != "npc");
            let bound = devices::bounding(cuts)?;
            shapes.push(Shape::new("npc", bound, ""));
        }
    }
    // A half whose heads hold their two cuts in a row ends higher than one
    // whose heads hold them in two (`mos::_head`): its gates' straps reach
    // down to the row's edge all the same, as each half's do to its own.
    // On newly admitted mirrored rows whose halves differ in `top`, normalize
    // S/D terminals to the unified `top` as well so a shared central terminal
    // deduplicates cleanly.
    let bottom = left.bottom.min(right.bottom);
    let top = left.top.max(right.top);
    let mut terminals: Vec<Terminal> = Vec::new();
    let sides = left
        .terminals
        .iter()
        .map(|t| (t, false))
        .chain(right.terminals.iter().map(|t| (t, true)));
    for (t, image) in sides {
        let r = t.strap;
        let (x0, x1) = if image { (-r.x1, -r.x0) } else { (r.x0, r.x1) };
        let y0 = if t.side == "gate" { bottom } else { r.y0 };
        let y1 = if is_newly_admitted && t.side == "sd" {
            top
        } else {
            r.y1
        };
        let placed = Terminal {
            strap: Rect::checked(x0, y0, x1, y1)?,
            ..t.clone()
        };
        if !terminals.contains(&placed) {
            terminals.push(placed);
        }
    }
    let mut fingers: Vec<(String, i64)> = Vec::new();
    for half in [&left, &right] {
        for (device, count) in &half.fingers {
            match fingers.iter_mut().find(|(d, _)| d == device) {
                Some((_, total)) => *total += count,
                None => fingers.push((device.clone(), *count)),
            }
        }
    }
    let active = Rect::checked(
        left.active.x0.min(-right.active.x1),
        left.active.y0.min(right.active.y0),
        left.active.x1.max(-right.active.x0),
        left.active.y1.max(right.active.y1),
    )?;
    // The right half's dummy groups that it was given stand by their index
    // among the images, after the groups.
    let given = row.groups.len();
    let mut dummies = left.dummies.clone();
    dummies.extend(right.dummies.iter().map(|d| match d {
        Dummy::Given(i) => Dummy::Given(given + i),
        made => made.clone(),
    }));
    let mut butts = left.butts.clone();
    for r in &right.butts {
        butts.push(mirrored_rect(r)?);
    }
    // Each half's records, the right half's mirrored, once where the
    // halves' shapes are one, as `unique` keeps them.
    let mut sized = left.sized.clone();
    for record in &right.sized {
        let mirrored = record.at(mirrored_rect(&record.cut.rect)?);
        if !sized.iter().any(|s| s.cut == mirrored.cut) {
            sized.push(mirrored);
        }
    }
    // Each half's channels, the right half's mirrored: no channel stands
    // in both, as neither half's gates reach the axis.
    let mut channels = left.channels.clone();
    for unit in &right.channels {
        channels.push(unit.at(mirrored_rect(&unit.rect)?));
    }
    let mut named = left.heads.clone();
    for record in &right.heads {
        let mirrored = record.moved(mirrored_rect)?;
        if !named.iter().any(|h| h.cut == mirrored.cut) {
            named.push(mirrored);
        }
    }
    // Each half's heads with a terminal, in the order that it drew them,
    // left to right in its own frame, numbered by net.
    let places = [(&left, false), (&right, true)].map(|(half, image)| {
        let mut counted: Vec<(String, usize)> = Vec::new();
        let mut found = Vec::new();
        for t in half.terminals.iter().filter(|t| t.side == "gate") {
            let k = match counted.iter_mut().find(|(net, _)| *net == t.net) {
                Some((_, seen)) => {
                    *seen += 1;
                    *seen - 1
                }
                None => {
                    counted.push((t.net.clone(), 1));
                    0
                }
            };
            let strap = if image {
                (-t.strap.x1, -t.strap.x0)
            } else {
                (t.strap.x0, t.strap.x1)
            };
            found.push((t.net.clone(), k, strap));
        }
        found
    });
    let built = mos::Row {
        shapes,
        terminals,
        bottom,
        top,
        active,
        kind: left.kind.clone(),
        device_class: left.device_class.clone(),
        net: String::new(),
        rail: None,
        contact_rows: 1,
        fingers,
        dummies,
        end: 0,
        butts,
        sized,
        heads: named,
        channels,
    };
    Ok((built, places))
}

/// How many groups at the end of a row share the last one's head: as
/// `mos::mos_row` joins them, neighbours that share diffusion, as the marks
/// between them say (`mos::shares`), and a gate net.
fn head_run(groups: &[Group], marks: &[String]) -> Result<usize> {
    let none = vec![String::new(); groups.len().saturating_sub(1)];
    let between = if marks.is_empty() { &none } else { marks };
    let mut count = 1;
    while count < groups.len() {
        let (a, b) = (
            &groups[groups.len() - count - 1],
            &groups[groups.len() - count],
        );
        let mark = between.get(groups.len() - count - 1).ok_or_else(|| {
            Error::Devices(devices::Error::Index("list index out of range".into()))
        })?;
        if !(mos::shares(a, b, mark)? && a.g == b.g) {
            break;
        }
        count += 1;
    }
    Ok(count)
}

/// `row` moved by (dx, dy), its coordinates moved and every other field
/// kept, a tap's rows of contacts among them; it panics where an edge
/// passes 64 bits ([`checked_shifted`]).
pub fn shifted(row: &mos::Row, dx: i64, dy: i64) -> mos::Row {
    checked_shifted(row, dx, dy).expect(crate::PAST_64_BITS)
}

/// [`shifted`], or the refusal of an edge that the move puts past 64 bits
/// ([`Error::past_64_bits`]): of its shapes, its terminals' straps, its
/// diffusion, its rail, its butted taps, its extent and its end.
pub fn checked_shifted(row: &mos::Row, dx: i64, dy: i64) -> Result<mos::Row> {
    let moved = |r: &Rect| r.checked_moved(dx, dy).ok_or_else(Error::past_64_bits);
    Ok(mos::Row {
        shapes: row
            .shapes
            .iter()
            .map(|s| {
                Ok(Shape {
                    layer: s.layer.clone(),
                    rect: moved(&s.rect)?,
                    net: s.net.clone(),
                })
            })
            .collect::<Result<_>>()?,
        terminals: row
            .terminals
            .iter()
            .map(|t| {
                Ok(Terminal {
                    strap: moved(&t.strap)?,
                    ..t.clone()
                })
            })
            .collect::<Result<_>>()?,
        bottom: sum(row.bottom, dy)?,
        top: sum(row.top, dy)?,
        active: moved(&row.active)?,
        rail: row.rail.as_ref().map(moved).transpose()?,
        end: sum(row.end, dx)?,
        butts: row.butts.iter().map(moved).collect::<Result<_>>()?,
        sized: row
            .sized
            .iter()
            .map(|s| Ok(s.at(moved(&s.cut.rect)?)))
            .collect::<Result<_>>()?,
        heads: row
            .heads
            .iter()
            .map(|h| h.moved(moved))
            .collect::<Result<_>>()?,
        channels: row
            .channels
            .iter()
            .map(|u| Ok(u.at(moved(&u.rect)?)))
            .collect::<Result<_>>()?,
        ..row.clone()
    })
}

/// `row` turned over (y to -y): sources and drains down, every other field
/// kept, a tap's rows of contacts among them.
pub fn turned(row: &mos::Row) -> Result<mos::Row> {
    Ok(mos::Row {
        shapes: row
            .shapes
            .iter()
            .map(|s| {
                Ok(Shape {
                    layer: s.layer.clone(),
                    rect: flipped_rect(&s.rect)?,
                    net: s.net.clone(),
                })
            })
            .collect::<Result<_>>()?,
        terminals: row
            .terminals
            .iter()
            .map(|t| {
                Ok(Terminal {
                    strap: flipped_rect(&t.strap)?,
                    ..t.clone()
                })
            })
            .collect::<Result<_>>()?,
        bottom: -row.top,
        top: -row.bottom,
        active: flipped_rect(&row.active)?,
        rail: row.rail.as_ref().map(flipped_rect).transpose()?,
        butts: row.butts.iter().map(flipped_rect).collect::<Result<_>>()?,
        sized: row
            .sized
            .iter()
            .map(|s| Ok(s.at(flipped_rect(&s.cut.rect)?)))
            .collect::<Result<_>>()?,
        heads: row
            .heads
            .iter()
            .map(|h| h.moved(flipped_rect))
            .collect::<Result<_>>()?,
        channels: row
            .channels
            .iter()
            .map(|u| Ok(u.at(flipped_rect(&u.rect)?)))
            .collect::<Result<_>>()?,
        ..row.clone()
    })
}

/// Which of `rows`, as `drawn` upright, `drawn` of them, are turned over
/// ([`turned`]): each transistor row whose sources and drains face down;
/// the rest stand as drawn.
pub fn facing(rows: &[Row], drawn: usize) -> Result<Vec<bool>> {
    strictly(rows.len(), drawn)?;
    Ok(rows
        .iter()
        .map(|row| matches!(row, Row::Mos(row) if !row.up))
        .collect())
}

/// The transistor row of `row`, a plan that a cell records, drawn again as
/// the rows draw it ([`build_mos`]), of its sorted unique widths
/// ([`Widths::of`]), its heads on the nets of `single` one cut, turned
/// over where its sources and drains face down ([`turned`]), and moved so
/// that its diffusion's lower left corner stands at (`x0`, `y0`)
/// ([`checked_shifted`], refused where an edge would pass 64 bits): as
/// sign-off's check of a source's distance to its taps draws again a row
/// that a cell records (ledare/signoff/source_taps/source_taps.py).
pub fn redrawn(
    tech: &Tech,
    least: LeastRows,
    row: &MosRow,
    single: &[String],
    (x0, y0): (i64, i64),
) -> Result<mos::Row> {
    let widths = Widths::of(row);
    // A row that a cell records is drawn again for its diffusion and its
    // taps, which the pads of its contacts don't change.
    let mut built = build_mos(tech, least, row, single, &widths, &[])?;
    if !row.up {
        built = turned(&built)?;
    }
    let (dx, dy) = (
        difference(x0, built.active.x0)?,
        difference(y0, built.active.y0)?,
    );
    checked_shifted(&built, dx, dy)
}

/// A dummy MOSFET's nets and size, which [`gathered`] gathers by: its d, g,
/// s, b, cell, device class, polarity, finger width and length.
pub type DummyKey = (
    String,
    String,
    String,
    String,
    String,
    String,
    i64,
    i64,
    i64,
);

/// Of `dummies`, each by its key and its fingers, those of one key as one,
/// in the order of Python's str of their keys: the first of each, by its
/// index, and their fingers added up.
pub fn gathered(dummies: &[(DummyKey, i64)]) -> Vec<(usize, i64)> {
    let mut found: Vec<(&DummyKey, usize, i64)> = Vec::new();
    for (i, (key, fingers)) in dummies.iter().enumerate() {
        match found.iter_mut().find(|(k, _, _)| *k == key) {
            Some((_, _, total)) => *total += fingers,
            None => found.push((key, i, *fingers)),
        }
    }
    let mut keyed: Vec<(String, usize, i64)> = found
        .into_iter()
        .map(|(key, i, total)| (key_str(key), i, total))
        .collect();
    // A stable sort, as Python's `sorted(found, key=str)`.
    keyed.sort_by(|a, b| a.0.cmp(&b.0));
    keyed.into_iter().map(|(_, i, total)| (i, total)).collect()
}

/// A key as Python's str of its tuple writes it.
fn key_str(key: &DummyKey) -> String {
    let (d, g, s, b, cell, class, polarity, width, length) = key;
    let words = [d, g, s, b, cell, class].map(|w| ledare_literals::quoted(w));
    format!("({}, {polarity}, {width}, {length})", words.join(", "))
}

#[cfg(test)]
#[path = "building_tests.rs"]
mod tests;
