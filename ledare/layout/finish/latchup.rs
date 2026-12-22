// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The junctions that a block states its circuit may forward-bias, as its
//! layout draws them, which the drawing program's `finish` runs
//! (draw/finishing_checks.rs; proposals/done/layout_in_rust.md,
//! step 3). In GF180MCU §14.3, Latchup_MK coincides with the diffusion.
//! Rules IO.1(a1) and IO.3(a1) require the surrounding taps to be of the
//! diffusion's own region.
//!
//! `finish` draws the PDK's marker over each run of diffusion that holds a
//! stated device's fingers, every diffusion shape that joins it, so that
//! the marker coincides with the COMP polygon (`marks`), and refuses a
//! stated device whose row no guard ring surrounds (`unringed`). Where the
//! PDK gives a second ring's figures, it refuses one whose ring no second
//! ring of the other region's taps surrounds, and holds the finished cell
//! to them (`second_rings`), and the tap distance of the other polarity's
//! diffusion near a marked one, on the assembled cell (`near_taps`).
//!
//! The words are those latchup.py wrote: sets of rectangles are ordered
//! deterministically by `(y0, x0, y1, x1)` (lower left corner first, then
//! upper right).

use std::collections::{BTreeSet, HashMap, HashSet};

use circuit_rust_proto::ledare::Mosfet;
use geometry::Rect;
use ledare_literals::quoted;
use pdk_rust_proto::ledare::SecondRing;
use python_format::{format_fixed, format_g, true_divide, true_divide_wide};
use spacing::Shape;

/// A row of the native rows, as the checks read it: its declaration's
/// name, its active rectangle, and, of a row of transistors, its devices,
/// left and then right.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Row {
    pub name: String,
    pub active: Rect,
    pub devices: Option<Vec<String>>,
}

/// A guard ring of the native rows, as the checks read it: its name, its
/// taps' net, its top and bottom tap rows' names, the rows that it
/// surrounds, its columns, and the ring that it surrounds, if any.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Ring {
    pub name: String,
    pub net: String,
    pub taps: Vec<String>,
    pub rows: Vec<String>,
    pub columns: Vec<Rect>,
    pub around: String,
}

/// The native rows, as the checks read them (rows/native.py's
/// `NativeRows`, its rows and rings).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Native {
    pub rows: Vec<Row>,
    pub rings: Vec<Ring>,
}

/// Why a check stopped, as latchup.py once raised it.
#[derive(Debug, PartialEq, Eq)]
pub enum Refusal {
    /// A ring's tap row that no row names: the Python's `KeyError` of its
    /// name.
    NoRow(String),
    /// A second ring of neither columns nor tap rows, whose bound is of
    /// nothing, as Python's `Rect.bounding` refused it.
    NoBound,
    /// A second ring's hole grown empty, as Python's `Rect` refused it.
    Emptied(geometry::Empty),
    /// An edge past the 64 bits that a `Rect` holds, of the second ring's
    /// hole, its value, as Python's `Rect` refused it.
    Edge(i128),
    /// An area past 128 bits, as Python's `union_area` refused it.
    Area,
}

/// `rects` deduplicated and ordered deterministically by `(y0, x0, y1, x1)`
/// (lower left corner first, then upper right).
fn sorted_set(rects: impl IntoIterator<Item = Rect>) -> Vec<Rect> {
    let mut found: Vec<Rect> = rects.into_iter().collect();
    found.sort_by_key(|r| (r.y0, r.x0, r.y1, r.x1));
    found.dedup();
    found
}

/// Whether `a` and `b` overlap or touch along an edge (as latchup.py's
/// `_meets` did).
fn meets(a: &Rect, b: &Rect) -> bool {
    a.x0 <= b.x1
        && b.x0 <= a.x1
        && a.y0 <= b.y1
        && b.y0 <= a.y1
        && (a.x1.min(b.x1) > a.x0.max(b.x0) || a.y1.min(b.y1) > a.y0.max(b.y0))
}

/// What the fingers read of a MOSFET, as fingers.py gave the crate them
/// (`_core.finger_channels`): its terminals but the body, its polarity and
/// its fingers' width and length.
fn finger_view(m: &Mosfet) -> Mosfet {
    Mosfet {
        d: m.d.clone(),
        g: m.g.clone(),
        s: m.s.clone(),
        polarity: m.polarity,
        finger_width_nm: m.finger_width_nm,
        length_nm: m.length_nm,
        ..Default::default()
    }
}

/// `nm` in um, as latchup.py's `_um` wrote an int of them.
fn um(nm: i64) -> String {
    format_g(true_divide(nm, 1000))
}

/// `nm` in um, as latchup.py's `_um` wrote an int of them, of 128 bits.
fn um_wide(nm: i128) -> String {
    format_g(true_divide_wide(nm, 1000))
}

/// Whether a float is at most an int, as Python compares them, exactly,
/// not by the int rounded to a float.
fn at_most(x: f64, n: i64) -> bool {
    if x.is_nan() {
        return false;
    }
    if x == f64::INFINITY {
        return false;
    }
    if x == f64::NEG_INFINITY {
        return true;
    }
    let floor = x.floor();
    // Past the ints of 64 bits either way.
    if floor < -9_223_372_036_854_775_808.0 {
        return true;
    }
    if floor >= 9_223_372_036_854_775_808.0 {
        return false;
    }
    let whole = floor as i64;
    whole < n || (whole == n && x == floor)
}

/// `100 * contacts / area` correctly rounded, as Python's true division of
/// its ints gives it, without the product, which may pass 128 bits where
/// its factors don't: the quotient and the remainder of `contacts` by
/// `area`, times 100 by doubling and adding them, then rounded as
/// python_format's `true_divide_wide` rounds. None where the quotient
/// passes 128 bits, which no layout's taps reach.
fn percent(contacts: i128, area: i128) -> Option<f64> {
    let (a, b) = (contacts.unsigned_abs(), area.unsigned_abs());
    if a == 0 {
        return Some(0.0);
    }
    let double = |(q, r): (u128, u128)| -> Option<(u128, u128)> {
        // r < b <= 2^127, so 2r fits.
        let (r, carry) = if r << 1 >= b {
            ((r << 1) - b, 1)
        } else {
            (r << 1, 0)
        };
        Some((q.checked_mul(2)?.checked_add(carry)?, r))
    };
    let add = |(q1, r1): (u128, u128), (q2, r2): (u128, u128)| -> Option<(u128, u128)> {
        let (r, carry) = if r1 + r2 >= b {
            (r1 + r2 - b, 1)
        } else {
            (r1 + r2, 0)
        };
        Some((q1.checked_add(q2)?.checked_add(carry)?, r))
    };
    // 100 = 64 + 32 + 4.
    let one = (a / b, a % b);
    let four = double(double(one)?)?;
    let thirty_two = double(double(double(four)?)?)?;
    let sixty_four = double(thirty_two)?;
    let (mut q, mut r) = add(add(sixty_four, thirty_two)?, four)?;
    let mut exponent = 0i32;
    while 128 - q.leading_zeros() < 55 {
        r <<= 1;
        let bit = r >= b;
        if bit {
            r -= b;
        }
        q = (q << 1) | u128::from(bit);
        exponent -= 1;
    }
    let shift = (128 - q.leading_zeros()) - 53;
    let kept = q >> shift;
    let rest = q & ((1 << shift) - 1);
    let half = 1 << (shift - 1);
    let up = rest > half || (rest == half && (r != 0 || kept & 1 == 1));
    let power = shift as i32 + exponent;
    let two_to_power = f64::from_bits(((1023 + power) as u64) << 52);
    let magnitude = (kept + u128::from(up)) as f64 * two_to_power;
    Some(if (contacts < 0) != (area < 0) {
        -magnitude
    } else {
        magnitude
    })
}

/// `nm` in um, as latchup.py's `_um` wrote a float of them.
fn um_float(nm: f64) -> String {
    format_g(nm / 1000.0)
}

/// The marker over the runs of diffusion, among a cell's own `shapes`,
/// that hold the channels of the `stated` devices of `mosfets`, as `record`,
/// the fingers that the cell's rows drew, gives them: each
/// diffusion shape that joins such a run, so that the markers' union is
/// the run's, at zero overlap, ordered by `(y0, x0, y1, x1)`
/// (as latchup.py's `marks` did).
pub fn marks(
    shapes: &[Shape],
    record: &[(Rect, String)],
    mosfets: &[(String, Mosfet)],
    stated: &HashSet<String>,
) -> Vec<Rect> {
    let regions: Vec<Rect> = shapes
        .iter()
        .filter(|s| s.layer == "diff")
        .map(|s| s.rect)
        .collect();
    let candidates: Vec<(String, Mosfet)> = mosfets
        .iter()
        .map(|(name, m)| (name.clone(), finger_view(m)))
        .collect();
    let channels: Vec<Rect> = fingers::channels_at(shapes, record, &candidates)
        .into_iter()
        .filter(|(device, _)| stated.contains(device))
        .map(|(_, k)| shapes[k].rect)
        .collect();
    let mut marked: HashSet<Rect> = HashSet::new();
    let mut added: Vec<Rect> = Vec::new();
    let mut frontier: Vec<Rect> = regions
        .iter()
        .filter(|r| channels.iter().any(|c| meets(r, c)))
        .copied()
        .collect();
    while let Some(rect) = frontier.pop() {
        if !marked.insert(rect) {
            continue;
        }
        added.push(rect);
        frontier.extend(
            regions
                .iter()
                .filter(|r| !marked.contains(r) && meets(r, &rect))
                .copied(),
        );
    }
    sorted_set(added)
}

/// The rows of `native` that hold `device`'s fingers, top down.
fn rows_of<'n>(native: Option<&'n Native>, device: &str) -> Vec<&'n Row> {
    native.map_or(Vec::new(), |native| {
        native
            .rows
            .iter()
            .filter(|r| {
                r.devices
                    .as_ref()
                    .is_some_and(|d| d.iter().any(|n| n == device))
            })
            .collect()
    })
}

/// `stated`, sorted, as Python's `sorted` of its strs, each occurrence:
/// a list's or a tuple's twice where it is there twice.
fn sorted_names(stated: &[String]) -> Vec<&str> {
    let mut names: Vec<&str> = stated.iter().map(String::as_str).collect();
    names.sort();
    names
}

/// Why the rows don't surround each `stated` device by a guard ring of
/// its region's taps, as a PDK's latch-up rules ask of a
/// diffusion that a circuit may forward-bias: a row that holds it, each of
/// them where its fingers span several, stands in no ring, or no row of
/// the rows draws it (as latchup.py's `unringed` did). `source` names the
/// PDK's rule source (e.g. `LayoutRules.second_ring.source` or
/// `LayoutRules.latchup_mark_source`); when empty, a PDK-neutral wording
/// is used.
pub fn unringed(native: Option<&Native>, stated: &[String], source: &str) -> Vec<String> {
    let mut problems = Vec::new();
    let ringed: HashSet<&str> = native.map_or(HashSet::new(), |n| {
        n.rings
            .iter()
            .flat_map(|r| r.rows.iter().map(String::as_str))
            .collect()
    });
    for device in sorted_names(stated) {
        let rows = rows_of(native, device);
        if rows.is_empty() {
            problems.push(format!(
                "{device} is stated forward-biased (ForwardBiased), but no row draws it, which a \
                 guard ring could surround: draw it in a row(...) within a ring(...)"
            ));
        }
        for row in rows {
            if !ringed.contains(row.name.as_str()) {
                let reason = if source.is_empty() {
                    "which a forward-biased diffusion needs for latch-up protection".to_owned()
                } else {
                    format!(
                        "which a forward-biased diffusion needs for latch-up protection \
                         ({source})"
                    )
                };
                problems.push(format!(
                    "{device} is stated forward-biased (ForwardBiased), and its row {} stands in \
                     no guard ring, {reason}: state ring(...) around it",
                    quoted(&row.name)
                ));
            }
        }
    }
    problems
}

/// Whether the union of `pieces` covers `strip` whole, by their areas: an
/// area past 128 bits refused, as Python's `union_area` refused it.
fn whole(pieces: &[Rect], strip: &Rect) -> Result<bool, Refusal> {
    let clipped: Vec<Rect> = pieces
        .iter()
        .filter(|r| r.overlaps(strip))
        .map(|r| {
            Rect::new(
                r.x0.max(strip.x0),
                r.y0.max(strip.y0),
                r.x1.min(strip.x1),
                r.y1.min(strip.y1),
            )
        })
        .collect();
    let area = (i128::from(strip.x1) - i128::from(strip.x0))
        .checked_mul(i128::from(strip.y1) - i128::from(strip.y0))
        .ok_or(Refusal::Area)?;
    Ok(geometry::union_area(&clipped).ok_or(Refusal::Area)? == area)
}

/// How wide the tap `drawn` is on each side of a ring whose bound is
/// `bound`, left, right, bottom and top: the widest strip along that edge
/// of the bound that it covers whole (as latchup.py's `_sides` did).
fn sides(drawn: &[Rect], bound: &Rect) -> Result<(i128, i128, i128, i128), Refusal> {
    let xs: BTreeSet<i64> = drawn.iter().flat_map(|r| [r.x0, r.x1]).collect();
    let ys: BTreeSet<i64> = drawn.iter().flat_map(|r| [r.y0, r.y1]).collect();
    let mut widest = [0i128; 4];
    for &x in &xs {
        if x > bound.x0 && whole(drawn, &Rect::new(bound.x0, bound.y0, x, bound.y1))? {
            widest[0] = widest[0].max(i128::from(x) - i128::from(bound.x0));
        }
    }
    for &x in &xs {
        if x < bound.x1 && whole(drawn, &Rect::new(x, bound.y0, bound.x1, bound.y1))? {
            widest[1] = widest[1].max(i128::from(bound.x1) - i128::from(x));
        }
    }
    for &y in &ys {
        if y > bound.y0 && whole(drawn, &Rect::new(bound.x0, bound.y0, bound.x1, y))? {
            widest[2] = widest[2].max(i128::from(y) - i128::from(bound.y0));
        }
    }
    for &y in &ys {
        if y < bound.y1 && whole(drawn, &Rect::new(bound.x0, y, bound.x1, bound.y1))? {
            widest[3] = widest[3].max(i128::from(bound.y1) - i128::from(y));
        }
    }
    Ok((widest[0], widest[1], widest[2], widest[3]))
}

/// What a second ring, `ring`, its tap `drawn` with `sides` wide, falls
/// short of `figures`' width and contacts (as latchup.py's
/// `_width_and_contacts` did), its lengths and areas of 128 bits.
fn width_and_contacts(
    shapes: &[Shape],
    ring: &Ring,
    drawn: &[Rect],
    sides: (i128, i128, i128, i128),
    figures: &SecondRing,
) -> Result<Vec<String>, Refusal> {
    let mut problems = Vec::new();
    let narrowest = sides.0.min(sides.1).min(sides.2).min(sides.3);
    if narrowest < i128::from(figures.width_nm) {
        problems.push(format!(
            "second ring {} on {} is {} um wide on a side, where {} ask {} um at least: leave its \
             taps' width to the rows, which draw it so",
            quoted(&ring.name),
            ring.net,
            um_wide(narrowest),
            figures.source,
            um(figures.width_nm)
        ));
    }
    let area = geometry::union_area(drawn).ok_or(Refusal::Area)?;
    let mut contacts: i128 = 0;
    for s in shapes {
        if s.layer == "contact" && drawn.iter().any(|t| t.contains(&s.rect)) {
            let own = (i128::from(s.rect.x1) - i128::from(s.rect.x0))
                .checked_mul(i128::from(s.rect.y1) - i128::from(s.rect.y0))
                .ok_or(Refusal::Area)?;
            contacts = contacts.checked_add(own).ok_or(Refusal::Area)?;
        }
    }
    if area != 0 && true_divide_wide(contacts, area) <= figures.contact_ratio {
        problems.push(format!(
            "second ring {} on {}: its contacts are {} % of its tap's area, where {} ask more \
             than {} %",
            quoted(&ring.name),
            ring.net,
            format_fixed(percent(contacts, area).ok_or(Refusal::Area)?, 1),
            figures.source,
            format_g(100.0 * figures.contact_ratio)
        ));
    }
    Ok(problems)
}

/// What of the PDK's second ring `figures` the cell's own `shapes` fall
/// short of around each `stated` device, in each row that holds it whose
/// ring surrounds it: that ring stands in a second ring, of the other
/// region's taps, each of whose sides is at least `width_nm` wide and
/// whose contacts are more than `contact_ratio` of its tap's area, each
/// measured once however many rows it surrounds; and the device's marked
/// runs in the row are at most `space_nm` from that second ring on each
/// side (as latchup.py's `second_rings` did). `record` is the fingers that
/// the cell's rows drew, as [`marks`] reads it.
pub fn second_rings(
    shapes: &[Shape],
    native: Option<&Native>,
    record: &[(Rect, String)],
    mosfets: &[(String, Mosfet)],
    stated: &[String],
    figures: &SecondRing,
) -> Result<Vec<String>, Refusal> {
    let Some(rows_given) = native else {
        return Ok(Vec::new());
    };
    let rows: HashMap<&str, &Row> = rows_given
        .rows
        .iter()
        .map(|r| (r.name.as_str(), r))
        .collect();
    let mut problems = Vec::new();
    let mut held: HashSet<&str> = HashSet::new();
    for device in sorted_names(stated) {
        let alone = HashSet::from([device.to_owned()]);
        let marked = marks(shapes, record, mosfets, &alone);
        for row in rows_of(native, device) {
            let name = row.name.as_str();
            let Some(inner) = rows_given
                .rings
                .iter()
                .find(|r| r.around.is_empty() && r.rows.iter().any(|n| n == name))
            else {
                continue;
            };
            let Some(outer) = rows_given.rings.iter().find(|r| r.around == inner.name) else {
                problems.push(format!(
                    "{device} is stated forward-biased (ForwardBiased), and the ring {} around \
                     its row {} stands in no second ring of the other region's taps, which {} \
                     ask around it: state ring(tap(...), *ring(...), tap(...), name=...) around it",
                    quoted(&inner.name),
                    quoted(name),
                    figures.source
                ));
                continue;
            };
            let mut bounded: Vec<Rect> = outer.columns.clone();
            for tap in &outer.taps {
                let Some(row) = rows.get(tap.as_str()) else {
                    return Err(Refusal::NoRow(tap.clone()));
                };
                bounded.push(row.active);
            }
            let bound = Rect::bounding(bounded).ok_or(Refusal::NoBound)?;
            let drawn: Vec<Rect> = shapes
                .iter()
                .filter(|s| s.layer == "tap" && s.net == outer.net && s.rect.overlaps(&bound))
                .map(|s| s.rect)
                .collect();
            let wide = sides(&drawn, &bound)?;
            if held.insert(outer.name.as_str()) {
                problems.extend(width_and_contacts(shapes, outer, &drawn, wide, figures)?);
            }
            let own: Vec<Rect> = marked
                .iter()
                .filter(|m| m.overlaps(&row.active))
                .copied()
                .collect();
            if own.is_empty() {
                continue;
            }
            // The hole's edges, each within the 64 bits that a `Rect` holds,
            // as Python's `Rect` refused one past them, in its order.
            let edge = |value: i128| i64::try_from(value).map_err(|_| Refusal::Edge(value));
            let hole = Rect::checked(
                edge(i128::from(bound.x0) + wide.0)?,
                edge(i128::from(bound.y0) + wide.2)?,
                edge(i128::from(bound.x1) - wide.1)?,
                edge(i128::from(bound.y1) - wide.3)?,
            )
            .map_err(Refusal::Emptied)?;
            let extent = Rect::bounding(own).expect("marked runs");
            let space = (i128::from(extent.x0) - i128::from(hole.x0))
                .max(i128::from(hole.x1) - i128::from(extent.x1))
                .max(i128::from(extent.y0) - i128::from(hole.y0))
                .max(i128::from(hole.y1) - i128::from(extent.y1));
            if space > i128::from(figures.space_nm) {
                problems.push(format!(
                    "{device}'s marked diffusion in row {} stands {} um from its second ring {} \
                     on a side, where {} ask at most {} um: bring the ring nearer, or the device \
                     to its edge",
                    quoted(name),
                    um_wide(space),
                    quoted(&outer.name),
                    figures.source,
                    um(figures.space_nm)
                ));
            }
        }
    }
    Ok(problems)
}

/// `regions` of diffusion joined into runs, each of the shapes that meet,
/// from the bottom left, as latchup.py's `_runs` once joined them.
fn runs(regions: &[Rect]) -> Vec<Vec<Rect>> {
    let mut left = sorted_set(regions.iter().copied());
    let mut found = Vec::new();
    while !left.is_empty() {
        let mut run = vec![left.remove(0)];
        let mut grown = true;
        while grown {
            grown = false;
            for r in left.clone() {
                if run.iter().any(|p| meets(&r, p)) {
                    run.push(r);
                    let at = left.iter().position(|l| *l == r).expect("left holds it");
                    left.remove(at);
                    grown = true;
                }
            }
        }
        found.push(run);
    }
    found
}

/// The distance between two rectangles, as Python's `Rect.distance`; one
/// past 2^64, which no figure's reach is near, infinite.
fn distance(a: &Rect, b: &Rect) -> f64 {
    a.distance(b).unwrap_or(f64::INFINITY)
}

/// What of the near figures of `figures` the assembled cell's `shapes`,
/// flat, fall short of: of each run of diffusion that the PDK's marker
/// `layer` marks, whoever drew it, an NMOS's outside n-wells or a PMOS's in
/// one, each run of the other polarity's diffusion within the near
/// figure's reach of it, at its furthest point within its distance of its
/// region's taps' contacts, as the tap distance measures (taps::Distances),
/// around n-wells (as latchup.py's `near_taps` did). A run whose rectangles'
/// midpoints fall on both sides of an n-well edge is checked as both
/// polarities, each side's rectangles against its own region's taps, so
/// its verdict does not depend on rectangle order (GF180MCU's DF.4c
/// separately flags well-straddling diffusion as a DRC error).
pub fn near_taps(shapes: &[Shape], layer: &str, figures: &SecondRing) -> Vec<String> {
    let marked: Vec<Rect> = shapes
        .iter()
        .filter(|s| s.layer == layer)
        .map(|s| s.rect)
        .collect();
    if marked.is_empty() {
        return Vec::new();
    }
    let layered: Vec<(taps::Layer, Rect)> = shapes
        .iter()
        .filter_map(|s| taps::Layer::of(s.layer).map(|l| (l, s.rect)))
        .collect();
    let read = taps::read(&layered);
    let picked = |indices: &[usize]| indices.iter().map(|&i| layered[i].1).collect::<Vec<_>>();
    let distances = taps::Distances::new(taps::Drawing {
        wells: picked(&read.wells),
        contacts: picked(&read.contacts),
        ncomp: picked(&read.ncomp),
    });
    let in_well = |rect: &Rect| distances.region(rect).is_some();
    let diffusion: Vec<&Shape> = shapes.iter().filter(|s| s.layer == "diff").collect();
    let regions: Vec<Rect> = diffusion.iter().map(|s| s.rect).collect();
    let diffusion_runs = runs(&regions);
    let mut problems = Vec::new();
    for nmos in [true, false] {
        let near = if nmos {
            figures.near_nmos.as_option()
        } else {
            figures.near_pmos.as_option()
        };
        let (within, reach) = near.map_or((0, 0), |n| (n.within_nm, n.distance_nm));
        let sources: Vec<Rect> = marked
            .iter()
            .filter(|m| in_well(m) != nmos)
            .copied()
            .collect();
        if reach == 0 || sources.is_empty() {
            continue;
        }
        for run in &diffusion_runs {
            if !run.iter().any(|p| in_well(p) == nmos)
                || !run
                    .iter()
                    .any(|p| sources.iter().any(|m| at_most(distance(p, m), within)))
            {
                continue;
            }
            let mut furthest = f64::NEG_INFINITY;
            for piece in run.iter().filter(|p| in_well(p) == nmos) {
                let d = distances.furthest(piece).distance;
                if d > furthest {
                    furthest = d;
                }
            }
            if at_most(furthest, reach) {
                continue;
            }
            let nets: BTreeSet<&str> = diffusion
                .iter()
                .filter(|s| run.contains(&s.rect) && !s.net.is_empty())
                .map(|s| s.net)
                .collect();
            let nets: Vec<&str> = nets.into_iter().collect();
            let region = if nmos { "n-well's" } else { "substrate's" };
            let bound = Rect::bounding(run.iter().copied()).expect("a run");
            problems.push(format!(
                "the diffusion on {} from ({}, {}) to ({}, {}) um, within {} um of a marked {}'s \
                 diffusion, is {} um at its furthest point from the contacts of its {region} \
                 nearest tap, where {} ask at most {} um: draw its row between two tap rows of \
                 its {region} taps, a tap on each side of its fingers, or its fingers narrower",
                if nets.is_empty() {
                    "no net".to_owned()
                } else {
                    nets.join(", ")
                },
                um(bound.x0),
                um(bound.y0),
                um(bound.x1),
                um(bound.y1),
                um(within),
                if nmos { "NMOS" } else { "PMOS" },
                um_float(furthest),
                figures.source,
                um(reach)
            ));
        }
    }
    problems
}

#[cfg(test)]
#[path = "latchup_tests.rs"]
mod tests;
