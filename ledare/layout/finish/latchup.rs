//! The junctions that a block states its circuit may forward-bias, as its
//! layout draws them, of latchup.py, which calls them through
//! ledare.layout._core for `Layout.finish` (proposals/layout_in_rust.md,
//! step 3): GF180MCU's 14.3 asks that "those diffusions must be marked by
//! the "Latchup_MK" layer with zero overlap to that diffusion and follow
//! the I/O latchup rules", whose IO.1 (a1) and IO.3 (a1) surround the
//! diffusion by its region's own taps.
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
//! The words are latchup.py's, and the orders its: where the Python read
//! a set of rectangles in its order, sorted by their lower left corners,
//! the rectangles tied there come in the order that CPython's set iterated
//! them (`set_order`).

use std::collections::{BTreeSet, HashMap, HashSet};

use circuit_rust_proto::ledare::Mosfet;
use geometry::Rect;
use pdk_rust_proto::ledare::SecondRing;
use python_format::{format_fixed, format_g, repr, true_divide, true_divide_wide};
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

/// Why a check stopped, as latchup.py raised it.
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

/// Python's `hash` of a `Rect`, its edges' tuple's.
fn rect_hash(r: &Rect) -> i64 {
    python_hash::tuple(&[
        python_hash::int(r.x0),
        python_hash::int(r.y0),
        python_hash::int(r.x1),
        python_hash::int(r.y1),
    ])
}

/// The order in which Python's set of `keys`, added in their order, each
/// with its hash, iterates, as the hermetic interpreter's set does
/// (CPython 3.12's setobject.c): each key's slot in the table by linear
/// probes and perturbation, the table growing to four times what it holds
/// once three fifths of it are full, and its slots in order. A key equal
/// to one held is left out. rows/text.rs's `set_order` is of ints; this,
/// the same table, is of any key whose hash its caller gives.
fn set_order<K: Eq + Clone>(keys: impl IntoIterator<Item = (i64, K)>) -> Vec<K> {
    const LINEAR_PROBES: usize = 9;
    const PERTURB_SHIFT: u32 = 5;
    fn insert_clean<K>(table: &mut [Option<(u64, K)>], hash: u64, key: K) {
        let mask = table.len() - 1;
        let mut perturb = hash;
        let mut i = (hash as usize) & mask;
        loop {
            if table[i].is_none() {
                table[i] = Some((hash, key));
                return;
            }
            if i + LINEAR_PROBES <= mask {
                for j in 1..=LINEAR_PROBES {
                    if table[i + j].is_none() {
                        table[i + j] = Some((hash, key));
                        return;
                    }
                }
            }
            perturb >>= PERTURB_SHIFT;
            i = (i
                .wrapping_mul(5)
                .wrapping_add(1)
                .wrapping_add(perturb as usize))
                & mask;
        }
    }
    let mut table: Vec<Option<(u64, K)>> = vec![None; 8];
    let mut used = 0usize;
    for (signed, key) in keys {
        let hash = signed as u64;
        let mask = table.len() - 1;
        let mut perturb = hash;
        let mut i = (hash as usize) & mask;
        let slot = 'found: loop {
            let probes = if i + LINEAR_PROBES <= mask {
                LINEAR_PROBES
            } else {
                0
            };
            for j in 0..=probes {
                match &table[i + j] {
                    None => break 'found Some(i + j),
                    Some((h, k)) if *h == hash && *k == key => break 'found None,
                    Some(_) => {}
                }
            }
            perturb >>= PERTURB_SHIFT;
            i = (i
                .wrapping_mul(5)
                .wrapping_add(1)
                .wrapping_add(perturb as usize))
                & mask;
        };
        let Some(slot) = slot else {
            continue;
        };
        table[slot] = Some((hash, key));
        used += 1;
        // No key is ever removed, so the table's fill is what it holds.
        if used * 5 < mask * 3 {
            continue;
        }
        let least = if used > 50000 { used * 2 } else { used * 4 };
        let mut size = 8;
        while size <= least {
            size <<= 1;
        }
        let mut grown: Vec<Option<(u64, K)>> = vec![None; size];
        for (h, k) in table.into_iter().flatten() {
            insert_clean(&mut grown, h, k);
        }
        table = grown;
    }
    table.into_iter().flatten().map(|(_, k)| k).collect()
}

/// Rectangles as Python's `sorted(set(rects), key=lambda r: (r.y0, r.x0))`
/// gives them: each once, by their lower left corners, those tied there
/// in the set's order.
fn sorted_set(rects: impl IntoIterator<Item = Rect>) -> Vec<Rect> {
    let mut found = set_order(rects.into_iter().map(|r| (rect_hash(&r), r)));
    found.sort_by_key(|r| (r.y0, r.x0));
    found
}

/// Whether `a` and `b` overlap or touch along an edge (latchup.py's
/// `_meets`).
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

/// `nm` in um, as latchup.py's `_um` writes an int of them.
fn um(nm: i64) -> String {
    format_g(true_divide(nm, 1000))
}

/// `nm` in um, as latchup.py's `_um` writes an int of them, of 128 bits.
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

/// `nm` in um, as latchup.py's `_um` writes a float of them.
fn um_float(nm: f64) -> String {
    format_g(nm / 1000.0)
}

/// The marker over the runs of diffusion, among a cell's own `shapes`,
/// that hold the channels of the `stated` devices of `mosfets`: each
/// diffusion shape that joins such a run, so that the markers' union is
/// the run's, at zero overlap, by their lower left corners
/// (latchup.py's `marks`).
pub fn marks(
    shapes: &[Shape],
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
    let channels: Vec<Rect> = fingers::channels_at(shapes, &candidates)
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
/// its region's taps, as GF180MCU's IO.1 (a1) and IO.3 (a1) ask of a
/// diffusion that a circuit may forward-bias: a row that holds it, each of
/// them where its fingers span several, stands in no ring, or no row of
/// the rows draws it (latchup.py's `unringed`).
pub fn unringed(native: Option<&Native>, stated: &[String]) -> Vec<String> {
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
                problems.push(format!(
                    "{device} is stated forward-biased (ForwardBiased), and its row {} stands in \
                     no guard ring, which GF180MCU's I/O latch-up rules ask of a forward-biased \
                     diffusion (IO.1 a1, IO.3 a1): state ring(...) around it",
                    repr(&row.name)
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
/// of the bound that it covers whole (latchup.py's `_sides`).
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
/// short of `figures`' width and contacts (latchup.py's
/// `_width_and_contacts`), its lengths and areas of 128 bits.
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
            repr(&ring.name),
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
            repr(&ring.name),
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
/// side (latchup.py's `second_rings`).
pub fn second_rings(
    shapes: &[Shape],
    native: Option<&Native>,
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
        let marked = marks(shapes, mosfets, &alone);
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
                    repr(&inner.name),
                    repr(name),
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
                    repr(name),
                    um_wide(space),
                    repr(&outer.name),
                    figures.source,
                    um(figures.space_nm)
                ));
            }
        }
    }
    Ok(problems)
}

/// `regions` of diffusion joined into runs, each of the shapes that meet,
/// from the bottom left, as latchup.py's `_runs` joined them.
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
/// around n-wells (latchup.py's `near_taps`).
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
    let mut problems = Vec::new();
    let mut found: HashSet<Vec<Rect>> = HashSet::new();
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
        for run in runs(&regions) {
            if found.contains(&run)
                || in_well(&run[0]) != nmos
                || !run
                    .iter()
                    .any(|p| sources.iter().any(|m| at_most(distance(p, m), within)))
            {
                continue;
            }
            let mut furthest = f64::NEG_INFINITY;
            for piece in &run {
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
            found.insert(run);
        }
    }
    problems
}

#[cfg(test)]
#[path = "latchup_tests.rs"]
mod tests;
