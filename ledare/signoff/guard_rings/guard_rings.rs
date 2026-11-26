//! The guard rings' check of a finished cell (proposals/layout_in_rust.md,
//! step 15d): of each ring that a block states, the contacts of its sides
//! against those that fit, whether its metal is closed, and the room beside
//! its sides for wider metal and another row of contacts, which the sign-off
//! program's cells (`signoff_cells::Cells`, signoff/cells/rings.rs) ask of
//! each ring in turn and word.
//!
//! The caller gives the cell's shapes, flat, each net as the cells' tree's
//! `Nets` name it, read of the cells' message, for each frame of rings: the
//! cell's own, and each flattened subcell's, with its placement, whose
//! inverse takes the shapes into its frame (`frame`). The PDK's rules, and
//! how many contacts fit in a region, are asked of the caller where the
//! Python first asked for them (`Pdk`), which reads them of the descriptor's
//! rules as the Python's `Tech` and `primitives.cuts` read them, so that each
//! is read, and refused, as the Python read it; the caller words each ring's
//! findings as each check gives them. A side's metal is read by a sweep
//! along it, its stretches' bands of the shapes that cover each
//! (`a_sides_stops_read_their_own_metal`); a column's tap rows' contacts by
//! their centres' height (`a_columns_rows_read_their_own_contacts`); and a
//! strip's room for metal of the conductors that meet it, by the crate
//! `meeting`'s sweep. Each ring reads the frame's shapes in a few passes,
//! as the Python did.
//!
//! Names are bytes, which the caller gives as the message's text, protobuf's
//! UTF-8, compared as their bytes. A rectangle that the Python made and
//! refused, empty or past 64 bits, is given back as its edges, of which the
//! caller words the error that Python's `Rect` raised. (Before step 15j the
//! Python, guard_rings.py, called the crate too, its text crossing as
//! "surrogatepass" wrote it, and made such a rectangle again so that it
//! raised its own error; which is why names are bytes.)

use std::collections::BTreeMap;

use geometry::{Rect, Transform};

/// The hazard's field in the catalogue.
pub const HAZARD: &str = "guard_rings";

/// What `widths` says of a side with no m1 over its tap along part of its
/// span, in place of where the room is.
pub const MISSING: &str = "missing";

/// A name, a layer's or a net's, as its bytes, which the program's cells
/// give as the message's text, protobuf's UTF-8.
pub type Text = Vec<u8>;

/// A shape of the cell, flat, in the top cell's frame.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Shape {
    pub layer: Text,
    pub rect: Rect,
    pub net: Text,
}

/// A guard ring that a block states (cell.py's `GuardRingStatement`): its
/// taps' net, whether they are a well's, its sides' taps, and the rows of
/// contacts across them.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Ring {
    pub net: Text,
    pub well: bool,
    pub top: Rect,
    pub bottom: Rect,
    pub left: Rect,
    pub right: Rect,
    pub contact_rows: i128,
}

impl Ring {
    /// Its sides' taps, by side, in the Python's order.
    fn sides(&self) -> [(&'static str, Rect); 4] {
        [
            ("top", self.top),
            ("bottom", self.bottom),
            ("left", self.left),
            ("right", self.right),
        ]
    }

    fn bound(&self) -> Rect {
        Rect::bounding(self.sides().map(|(_, r)| r)).expect("four sides")
    }
}

/// A tap row that a cell records: its tap and its rail's height.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TapRow {
    pub tap: Rect,
    pub rail_height: i128,
}

/// What the check asks of the PDK where the Python asked it: a rule's
/// values by its name, as the Python's `_rule` read them of `Tech`,
/// and how many contacts fit in a region, as its `_fit` counts
/// `primitives.cuts`; either refused as the Python refused it
/// (`Error::Raised`), the caller holding the error.
pub trait Pdk {
    fn rule(&mut self, name: &str) -> Result<Vec<i128>, Error>;
    fn fit(&mut self, region: &Rect, space: Option<i128>) -> Result<i128, Error>;

    fn one(&mut self, name: &str) -> Result<i128, Error> {
        Ok(self.rule(name)?.first().copied().unwrap_or(0))
    }
}

/// What the check refuses where the Python raised: what the caller's PDK
/// refused; a rectangle that the Python made, by its edges, or grew, by its
/// edges and the growth, which it refused; a placement past 64 bits.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Error {
    Raised,
    Made([i128; 4]),
    Grown(Rect, i128),
    PastBits,
}

/// A rectangle as the Python's `Rect` made it, or refused.
fn made(x0: i128, y0: i128, x1: i128, y1: i128) -> Result<Rect, Error> {
    let edges = [x0, y0, x1, y1].map(i64::try_from);
    match edges {
        [Ok(x0), Ok(y0), Ok(x1), Ok(y1)] if x0 < x1 && y0 < y1 => Ok(Rect { x0, y0, x1, y1 }),
        _ => Err(Error::Made([x0, y0, x1, y1])),
    }
}

fn wide(r: &Rect) -> [i128; 4] {
    [r.x0, r.y0, r.x1, r.y1].map(i128::from)
}

/// Whether `distance`, a float as Python's `Rect.distance` gives it, is at
/// least `n`, an int, compared exactly, as Python compares them; a distance
/// past 128 bits' square is past any.
fn at_least(distance: Option<f64>, n: i128) -> bool {
    let Some(f) = distance else {
        return true;
    };
    let g = n as f64;
    if f != g { f > g } else { f as i128 >= n }
}

fn is(layer: &[u8], name: &str) -> bool {
    layer == name.as_bytes()
}

fn centre_in(rect: &Rect, area: &Rect) -> bool {
    let (cx, cy) = (rect.cx(), rect.cy());
    area.x0 < cx && cx < area.x1 && area.y0 < cy && cy < area.y1
}

/// The cuts of a ring's net by their centres' height, to find those within
/// a row or a span of a column.
struct Centres {
    by_y: Vec<(i64, i64, Rect)>,
}

impl Centres {
    fn of(cuts: &[Rect]) -> Centres {
        let mut by_y: Vec<(i64, i64, Rect)> = cuts.iter().map(|c| (c.cy(), c.cx(), *c)).collect();
        by_y.sort_by_key(|&(cy, cx, _)| (cy, cx));
        Centres { by_y }
    }

    /// The cuts whose centres lie within `area`, its edges excluded.
    fn within<'a>(&'a self, area: &'a Rect) -> impl Iterator<Item = &'a Rect> + 'a {
        let from = self.by_y.partition_point(|&(cy, ..)| cy <= area.y0);
        let to = self.by_y.partition_point(|&(cy, ..)| cy < area.y1);
        self.by_y[from..to.max(from)]
            .iter()
            .filter(move |&&(_, cx, _)| {
                count();
                area.x0 < cx && cx < area.x1
            })
            .map(|(.., c)| c)
    }
}

/// Each of `ring`'s sides, by side, with the contacts that it holds and
/// those that fit in it, of the frame's `shapes`.
pub fn contacts(
    pdk: &mut impl Pdk,
    ring: &Ring,
    shapes: &[Shape],
) -> Result<Vec<(&'static str, i128, i128)>, Error> {
    let cuts: Vec<Rect> = shapes
        .iter()
        .filter(|s| is(&s.layer, "contact") && s.net == ring.net)
        .map(|s| s.rect)
        .collect();
    let enclosure = pdk.rule("enclosure tap contact")?;
    let (ends, sides) = (enclosure[0], enclosure[1]);
    let mut out = Vec::new();
    for (side, tap) in [("top", ring.top), ("bottom", ring.bottom)] {
        let [x0, y0, x1, y1] = wide(&tap);
        let region = made(x0 + ends, y0 + sides, x1 - ends, y1 - sides)?;
        let drawn = cuts.iter().filter(|c| centre_in(c, &tap)).count();
        let fit = pdk.fit(&region, None)?;
        out.push((side, drawn as i128, fit));
    }
    let centres = Centres::of(&cuts);
    // A column's spans, between the tap rows on the ring's net that cross
    // it, bottom up.
    for (side, column) in [("left", ring.left), ("right", ring.right)] {
        let (column_width, _) = column.spans();
        let mut rows: Vec<Rect> = shapes
            .iter()
            .filter(|s| {
                let r = &s.rect;
                is(&s.layer, "tap")
                    && s.net == ring.net
                    && r.x0 <= column.x0
                    && column.x1 <= r.x1
                    && r.spans().0 > column_width
                    && ring.bottom.y0 <= r.y0
                    && r.y1 <= ring.top.y1
            })
            .map(|s| s.rect)
            .collect();
        rows.sort_by_key(|r| r.y0);
        let (mut drawn, mut fitted) = (0i128, 0i128);
        for pair in rows.windows(2) {
            let (lower, upper) = (&pair[0], &pair[1]);
            let below = centres.within(lower).map(|c| c.y1).max();
            let above = centres.within(upper).map(|c| c.y0).min();
            let (Some(top_of_below), Some(bottom_of_above)) = (below, above) else {
                continue;
            };
            let rows_key = ring.contact_rows;
            let arrayed = pdk
                .rule(&format!("ring space {rows_key}"))?
                .first()
                .copied();
            let space = pdk.one(&format!("ring gap {rows_key}"))?;
            let lo = i128::from(top_of_below) + space;
            let hi = i128::from(bottom_of_above) - space;
            let [x0, _, x1, _] = wide(&column);
            let region = made(x0 + sides, lo, x1 - sides, hi)?;
            if region.spans().1 >= pdk.one("cut contact")? {
                fitted += pdk.fit(&region, arrayed)?;
            }
            let span = made(x0, top_of_below.into(), x1, bottom_of_above.into())?;
            drawn += centres.within(&span).count() as i128;
        }
        out.push((side, drawn, fitted));
    }
    Ok(out)
}

/// Whether `ring`'s m1 on its net, of the frame's `shapes`, is closed
/// around the rows within it, its sides' inside.
pub fn closed(ring: &Ring, shapes: &[Shape]) -> Result<bool, Error> {
    let inside = made(
        ring.left.x1.into(),
        ring.bottom.y1.into(),
        ring.right.x0.into(),
        ring.top.y0.into(),
    )?;
    let bound = ring.bound();
    let metal: Vec<Rect> = shapes
        .iter()
        .filter(|s| is(&s.layer, "m1") && s.net == ring.net && s.rect.overlaps(&bound))
        .map(|s| s.rect)
        .collect();
    Ok(geometry::encloses(&metal, &inside))
}

/// Where along `ring`'s `side` the ring's own other sides cross it: of a
/// top or a bottom, its columns' taps; of a left or a right, the rails of
/// the tap rows that span it, each centred on its tap, and at least it.
pub fn footprints(ring: &Ring, side: &str, tap_rows: &[TapRow]) -> Vec<(i128, i128)> {
    if side == "top" || side == "bottom" {
        return vec![
            (ring.left.x0.into(), ring.left.x1.into()),
            (ring.right.x0.into(), ring.right.x1.into()),
        ];
    }
    let column = if side == "left" {
        ring.left
    } else {
        ring.right
    };
    tap_rows
        .iter()
        .filter(|row| row.tap.x0 <= column.x0 && column.x1 <= row.tap.x1)
        .map(|row| {
            let tap = &row.tap;
            // Python's -(-h // 2), the ceiling of half, of a height that
            // the Python held within 2^100 for it.
            let h = row.rail_height;
            let half = h.div_euclid(2) + h.rem_euclid(2);
            let middle = (i128::from(tap.y0) + i128::from(tap.y1)).div_euclid(2);
            (
                i128::from(tap.y0).min(middle - half),
                i128::from(tap.y1).max(middle + half),
            )
        })
        .collect()
}

/// A ring side's metal, its bands along it: the span of `tap` sliced into
/// stretches of the ring's net's m1, `own`, clipped to the span, each with
/// its band, the widest across that overlaps the tap, but along it
/// `outside`, the ring's own other sides' footprints; None where a stretch
/// has no m1 over the tap.
pub fn metal(
    tap: &Rect,
    horizontal: bool,
    own: &[Rect],
    outside: &[(i128, i128)],
) -> Option<Vec<Rect>> {
    let clipped: Vec<Rect> = own
        .iter()
        .filter(|r| {
            if horizontal {
                r.x0 < tap.x1 && tap.x0 < r.x1
            } else {
                r.y0 < tap.y1 && tap.y0 < r.y1
            }
        })
        .map(|r| {
            if horizontal {
                Rect {
                    x0: r.x0.max(tap.x0),
                    x1: r.x1.min(tap.x1),
                    ..*r
                }
            } else {
                Rect {
                    y0: r.y0.max(tap.y0),
                    y1: r.y1.min(tap.y1),
                    ..*r
                }
            }
        })
        .collect();
    sections(tap, horizontal, &clipped, outside)
}

/// The stretches of a ring side's metal, `clipped` to its tap's span, swept
/// along it: at each stretch between two stops, the metal that covers it
/// whole is held by where it lies across, so that its bands are their
/// union, and the band is the widest that overlaps the tap, the first of
/// the widest (the Python's `_sections` and `_widest`).
fn sections(
    tap: &Rect,
    horizontal: bool,
    clipped: &[Rect],
    outside: &[(i128, i128)],
) -> Option<Vec<Rect>> {
    let along = |r: &Rect| -> (i128, i128) {
        if horizontal {
            (r.x0.into(), r.x1.into())
        } else {
            (r.y0.into(), r.y1.into())
        }
    };
    let across = |r: &Rect| -> (i128, i128) {
        if horizontal {
            (r.y0.into(), r.y1.into())
        } else {
            (r.x0.into(), r.x1.into())
        }
    };
    let (start, end) = along(tap);
    let (low, high) = across(tap);
    let mut stops: Vec<i128> = vec![start, end];
    for r in clipped {
        let (a, b) = along(r);
        stops.extend([a, b]);
    }
    for &(a, b) in outside {
        stops.extend([a, b]);
    }
    let mut stops: Vec<i128> = stops.into_iter().map(|e| e.min(end).max(start)).collect();
    stops.sort_unstable();
    stops.dedup();
    // The metal's starts and ends along, to hold what covers each stretch.
    let mut starts: Vec<(i128, usize)> = clipped
        .iter()
        .enumerate()
        .map(|(k, r)| (along(r).0, k))
        .collect();
    starts.sort_unstable();
    // The footprints by where they start, each with the furthest that
    // those up to it end, so that a stretch within one is found by a
    // search.
    let mut footprints: Vec<(i128, i128)> = outside.to_vec();
    footprints.sort_unstable();
    let mut furthest: Vec<i128> = Vec::with_capacity(footprints.len());
    for &(_, hi) in &footprints {
        furthest.push(furthest.last().map_or(hi, |&f: &i128| f.max(hi)));
    }
    let within_footprint = |a: i128, b: i128| -> bool {
        count();
        let upto = footprints.partition_point(|&(lo, _)| lo <= a);
        upto > 0 && furthest[upto - 1] >= b
    };
    let mut next = 0;
    let mut active: BTreeMap<(i128, i128, usize), ()> = BTreeMap::new();
    let mut runs: Vec<(i128, i128, (i128, i128))> = Vec::new();
    for pair in stops.windows(2) {
        let (a, b) = (pair[0], pair[1]);
        while let Some(&(at, k)) = starts.get(next) {
            if at > a {
                break;
            }
            let (lo, hi) = across(&clipped[k]);
            active.insert((lo, hi, k), ());
            next += 1;
        }
        if within_footprint(a, b) {
            continue;
        }
        // Those that cover the stretch whole, in order across; those that
        // ended before it are dropped as they are met.
        let mut bands: Vec<(i128, i128)> = Vec::new();
        let mut gone: Vec<(i128, i128, usize)> = Vec::new();
        for &(lo, hi, k) in active.keys() {
            count();
            let (_, until) = along(&clipped[k]);
            if until < b {
                if until <= a {
                    gone.push((lo, hi, k));
                }
                continue;
            }
            match bands.last_mut() {
                Some(last) if lo <= last.1 => last.1 = last.1.max(hi),
                _ => bands.push((lo, hi)),
            }
        }
        for key in gone {
            active.remove(&key);
        }
        let mut band: Option<(i128, i128)> = None;
        for &(lo, hi) in bands.iter().filter(|&&(lo, hi)| lo < high && low < hi) {
            if band.is_none_or(|(blo, bhi)| hi - lo > bhi - blo) {
                band = Some((lo, hi));
            }
        }
        let band = band?;
        match runs.last_mut() {
            Some(last) if last.2 == band && last.1 == a => last.1 = b,
            _ => runs.push((a, b, band)),
        }
    }
    let narrow = |v: i128| i64::try_from(v).expect("within the tap and the metal");
    Some(
        runs.into_iter()
            .map(|(a, b, (lo, hi))| {
                let (a, b, lo, hi) = (narrow(a), narrow(b), narrow(lo), narrow(hi));
                if horizontal {
                    Rect {
                        x0: a,
                        y0: lo,
                        x1: b,
                        y1: hi,
                    }
                } else {
                    Rect {
                        x0: lo,
                        y0: a,
                        x1: hi,
                        y1: b,
                    }
                }
            })
            .collect(),
    )
}

/// The strip `pitch` wide beside `tap`, on the side that `sign` says, up or
/// right for 1, along it, as the Python's `Rect` made it.
fn strip(tap: &Rect, horizontal: bool, sign: i32, pitch: i128) -> Result<Rect, Error> {
    // Of 128 bits, past which no pitch of 64 bits' sums reaches.
    let [x0, y0, x1, y1] = wide(tap);
    match (horizontal, sign > 0) {
        (true, true) => made(x0, y1, x1, y1.saturating_add(pitch)),
        (true, false) => made(x0, y0.saturating_sub(pitch), x1, y0),
        (false, true) => made(x1, y0, x1.saturating_add(pitch), y1),
        (false, false) => made(x0.saturating_sub(pitch), y0, x0, y1),
    }
}

fn inside(rect: &Rect, bound: &Rect) -> bool {
    bound.x0 <= rect.x0 && rect.x1 <= bound.x1 && bound.y0 <= rect.y0 && rect.y1 <= bound.y1
}

fn outward(side: &str) -> i32 {
    match side {
        "top" | "right" => 1,
        _ => -1,
    }
}

/// How far from a strip the sweep looks for what may stand within `space`
/// of it, as Python's `Rect.distance` reads it: past `space` by what its
/// float's rounding may take off a gap, so that `at_least` decides.
fn sweep_reach(space: i128) -> i128 {
    let space = space.max(0);
    space.saturating_add(space >> 40).saturating_add(8)
}

/// Each of `ring`'s sides beside whose metal the frame, of `shapes` within
/// `bound`, leaves room for a strip of m1 of its least width, by side, with
/// where; or `MISSING`, where the side has no m1 over its tap along part of
/// its span. The strips of bands wide enough are swept against the other
/// nets' m1 near them, each strip marked where one stands within m1's
/// space of it, as `Rect.distance` reads it.
pub fn widths(
    pdk: &mut impl Pdk,
    ring: &Ring,
    shapes: &[Shape],
    bound: &Rect,
    tap_rows: &[TapRow],
) -> Result<Vec<(&'static str, String)>, Error> {
    let width = pdk.one("width m1")?;
    let space = pdk.one("space m1")?;
    let own: Vec<Rect> = shapes
        .iter()
        .filter(|s| is(&s.layer, "m1") && s.net == ring.net)
        .map(|s| s.rect)
        .collect();
    let others: Vec<Rect> = shapes
        .iter()
        .filter(|s| is(&s.layer, "m1") && s.net != ring.net)
        .map(|s| s.rect)
        .collect();
    let sides: Vec<(&str, bool, Option<Vec<Rect>>)> = ring
        .sides()
        .iter()
        .map(|&(side, tap)| {
            let horizontal = side == "top" || side == "bottom";
            let footprints = footprints(ring, side, tap_rows);
            (side, horizontal, metal(&tap, horizontal, &own, &footprints))
        })
        .collect();
    let wide_enough = |band: &Rect, horizontal: bool| {
        let (w, h) = band.spans();
        (if horizontal { w } else { h }) >= width
    };
    // Each wide enough band's strips, both ways, where made, within the
    // frame's extent: those that the Python held to the other nets' m1,
    // each taken out of the sweep at its first blocker, as the Python's
    // `all` stopped there.
    let mut strips: Vec<Rect> = Vec::new();
    let mut strip_of: std::collections::HashMap<(usize, usize, i32), Option<usize>> =
        Default::default();
    for (s, (side, horizontal, bands)) in sides.iter().enumerate() {
        for (b, band) in bands.iter().flatten().enumerate() {
            if !wide_enough(band, *horizontal) {
                continue;
            }
            for sign in [outward(side), -outward(side)] {
                if let Ok(made) = strip(band, *horizontal, sign, width) {
                    let held = inside(&made, bound).then(|| {
                        strips.push(made);
                        strips.len() - 1
                    });
                    strip_of.insert((s, b, sign), held);
                }
            }
        }
    }
    let mut blocked = vec![false; strips.len()];
    let steps = meeting::each_taking(&strips, &others, sweep_reach(space), |i, k| {
        counted(1);
        blocked[i] = !at_least(others[k].distance(&strips[i]), space);
        blocked[i]
    });
    counted(steps);
    let mut out = Vec::new();
    for (s, (side, horizontal, bands)) in sides.iter().enumerate() {
        let Some(bands) = bands else {
            out.push((*side, MISSING.to_owned()));
            continue;
        };
        let mut found: Vec<&str> = Vec::new();
        for (sign, place) in [(outward(side), "beyond"), (-outward(side), "within")] {
            for (b, band) in bands.iter().enumerate() {
                if !wide_enough(band, *horizontal) {
                    continue;
                }
                let Some(&held) = strip_of.get(&(s, b, sign)) else {
                    // The Python's `Rect` refused it: made again, it raises.
                    strip(band, *horizontal, sign, width)?;
                    unreachable!("a strip refused once is refused again");
                };
                // Out of the frame's extent, no room, as the Python's
                // `_inside` read first.
                if held.is_some_and(|k| !blocked[k]) {
                    found.push(place);
                    break;
                }
            }
        }
        if !found.is_empty() {
            out.push((*side, found.join(" and ")));
        }
    }
    Ok(out)
}

/// Whether `strip`, as more of `ring`'s tap and its metal, stands within
/// the frame's extent `bound` and keeps the PDK's spaces from the frame's
/// other `shapes`, read in their order, each rule where the Python first
/// read it, its sums of 128 bits as Python's ints held them.
fn room(
    pdk: &mut impl Pdk,
    ring: &Ring,
    strip: &Rect,
    shapes: &[Shape],
    bound: &Rect,
) -> Result<bool, Error> {
    if !inside(strip, bound) {
        return Ok(false);
    }
    let implants = pdk
        .one("enclosure nplus diff")?
        .saturating_add(pdk.one("enclosure pplus tap")?);
    let mut wells: Vec<Rect> = Vec::new();
    for s in shapes {
        count();
        let layer = s.layer.as_slice();
        if is(layer, "nwell") {
            wells.push(s.rect);
            continue;
        }
        if s.net == ring.net && !is(layer, "diff") {
            continue;
        }
        let need = if is(layer, "diff") || is(layer, "tap") || is(layer, "poly") {
            let name = std::str::from_utf8(layer).expect("one of three");
            let need = pdk.one(&format!("space tap {name}"))?;
            if is(layer, "diff") {
                need.max(implants)
            } else {
                need
            }
        } else if is(layer, "m1") {
            pdk.one("space m1")?
        } else {
            0
        };
        if need != 0 && !at_least(s.rect.distance(strip), need) {
            return Ok(false);
        }
    }
    if ring.well {
        let reach = pdk.one("enclosure nwell tap")?;
        let grown = i64::try_from(reach)
            .ok()
            .and_then(|by| strip.checked_grown(by, by))
            .and_then(Result::ok)
            .ok_or(Error::Grown(*strip, reach))?;
        let covered = geometry::covered::<()>(&grown, wells.iter().map(|w| Ok(*w)));
        return Ok(covered.unwrap_or(false));
    }
    let space = pdk.one("space nwell tap")?;
    Ok(wells.iter().all(|w| at_least(w.distance(strip), space)))
}

/// Each of `ring`'s sides beside which the frame, of `shapes` within
/// `bound`, leaves room for another row of contacts, by side, with where.
pub fn rooms(
    pdk: &mut impl Pdk,
    ring: &Ring,
    shapes: &[Shape],
    bound: &Rect,
) -> Result<Vec<(&'static str, &'static str)>, Error> {
    let c = pdk.rule("cut contact")?;
    let pitch = c[0].saturating_add(c[1]);
    let mut out = Vec::new();
    for (side, tap) in ring.sides() {
        let horizontal = side == "top" || side == "bottom";
        for (sign, place) in [(outward(side), "beyond"), (-outward(side), "within")] {
            let strip = strip(&tap, horizontal, sign, pitch)?;
            if room(pdk, ring, &strip, shapes, bound)? {
                out.push((side, place));
            }
        }
    }
    Ok(out)
}

/// The cell's `shapes` in a frame: the cell's own as they are, a flattened
/// subcell's taken back by the inverse of its placement, `placed`, all of
/// them, as the Python took them, refused past 64 bits.
pub fn frame(shapes: Vec<Shape>, placed: Option<Transform>) -> Result<Vec<Shape>, Error> {
    let Some(placed) = placed else {
        return Ok(shapes);
    };
    let back = placed.checked_inverse().ok_or(Error::PastBits)?;
    shapes
        .into_iter()
        .map(|s| {
            let rect = back.checked_rect(&s.rect).ok_or(Error::PastBits)?;
            Ok(Shape { rect, ..s })
        })
        .collect()
}

#[cfg(test)]
thread_local! {
    /// How many cuts, stretches' metal and shapes the check has read, for
    /// the count tests.
    static COUNT: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

fn count() {
    counted(1);
}

#[cfg_attr(not(test), allow(unused_variables))]
fn counted(steps: usize) {
    #[cfg(test)]
    COUNT.with(|c| c.set(c.get() + steps));
}

#[cfg(test)]
#[path = "guard_rings_tests.rs"]
mod tests;
