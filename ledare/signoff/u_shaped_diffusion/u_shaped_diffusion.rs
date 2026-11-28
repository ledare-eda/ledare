//! The U-shaped diffusion's check of a finished cell: each U of the block's own
//! diffusion and taps, in the sign-off report's findings. The sign-off program
//! runs it on a cell's shapes (signoff/cells, `Cells::u_shaped_diffusion`); its
//! tests of cells read this package's fixtures
//! (u_shaped_diffusion_fixtures_test.rs; proposals/layout_in_rust.md, step
//! 15j).
//!
//! GF180MCU's SH.6 asks for "No U-shaped COMP, especially when X <1.0um and/or
//! Y<0.5um", a guideline. The DRC package's guideline deck reports a U whose
//! walls are at least as deep as its mouth is wide, so that a U whose widths
//! differ by less than its mouth passes unreported, a shallow one, which the
//! guideline counts as especially bad. The check reports every U: wherever the
//! outline of a piece of the cell's COMP, its `diff` and `tap` merged, steps in
//! at two concave corners joined by an edge, the U's floor, its walls of any
//! depth. The rows draw one wherever a group of fingers narrower than its
//! neighbours has a "~" on both sides (decisions/rows.md, "A mark between two
//! neighbours in a row's string states their diffusion: ..."); a block's own
//! `Layout.add` may draw one too. A hole's outline, a ring's inside, is no U's,
//! as a ring is SH.7's, which the deck checks; the outline of a piece around it
//! is held as any other's.
//!
//! It holds the block's own shapes, as a placed block's are its own layout's,
//! which its own sign-off holds. Its item is the devices whose gates stand on
//! the U's floor, joined by "/" in order of their names, "MD1", "M7/MD7", as
//! `fingers` finds them; or, where no gate stands there, the nets of the
//! diffusion on the floor, "vss". The rule states no figure, so a finding has
//! limit and ratio 0, and every one falls short; its value is how many Us its
//! item names, which a decline pins as their exact count, as the redundant
//! cuts' decline pins its single cuts', so that a U more under a declined item
//! fails the decline; its `context` gives each U's mouth and walls. The
//! descriptor's answer says whether it runs: by its rule (`limits`); a hazard
//! that a deck answers is DRC's, and one that is unchecked the report lists
//! without a finding. A finding gives the devices or the nets that its item
//! names, and the middle of its first U's floor, so that the sign-off view
//! can show it.
//!
//! A piece's outline is found on the grid of its rectangles' edges, each cell
//! of it covered or not, as the Python found it, a column at a time: a column's
//! cells are counted from a running difference of the rectangles that start and
//! end there, so that a piece costs its grid, not its grid times its
//! rectangles, as the Python's did (`a_pieces_cells_are_marked_once`), and
//! holds three columns and their rows' differences, each a buffer of the grid's
//! rows, not the grid (`a_pieces_buffers_are_its_rows`). Its loops are walked
//! as the Python's, turning left where two parts meet at a point; a turn is
//! read of its edges' directions, and a loop's way round of its area, exactly,
//! as Python's ints held them at any size. A floor's item is found among the
//! channels and the COMP that meet it (the crate `meeting`'s sweep).
//!
//! The caller, the sign-off program's cells (`signoff_cells::Cells`,
//! signoff/cells/rings.rs), gives the top's own COMP and its own fingers'
//! channels, read of the cells' message. Names are the message's text, compared
//! and ordered as their UTF-8 bytes, which order as their code points do; a
//! finding comes back as its item, value and words, of which the caller makes
//! the report's finding. (Before step 15j the Python called the crate too, its
//! text crossing as "surrogatepass" wrote it, so that no name that the Python
//! read was refused, which is why names are bytes.)

use std::collections::{BTreeMap, BTreeSet, HashSet};

use geometry::Rect;
use num_bigint::BigInt;
use num_traits::{Signed, Zero};
use signoff_rust_proto::ledare::__buffa::oneof::u_shaped_diffusion::Answer;
use signoff_rust_proto::ledare::UShapedDiffusion;

/// The hazard's field in the catalogue.
pub const HAZARD: &str = "u_shaped_diffusion";

type Point = (i64, i64);

/// A name, a net's or a device's, as its bytes, which the program's cells
/// give as the message's text, protobuf's UTF-8.
pub type Text = Vec<u8>;

/// A U of a piece of diffusion: its floor, from `start` to `end` along the
/// outline, which keeps the piece on its left, and its walls' lengths, the
/// edges before and after the floor, in nm.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct U {
    pub start: Point,
    pub end: Point,
    pub walls: (i128, i128),
}

impl U {
    /// The floor's length, the U's mouth's width.
    pub fn mouth(&self) -> i128 {
        length(self.start, self.end)
    }
}

/// A finding of the check: its item, how many Us it names, and its words,
/// of which the Python makes its message; the devices or the nets that its
/// item names, in its order, none of "COMP"; and its first U's floor, by
/// its ends, where the caller places it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Finding {
    pub item: Text,
    pub value: usize,
    pub context: Text,
    pub devices: Vec<Text>,
    pub nets: Vec<Text>,
    pub floor: (Point, Point),
}

/// Each U of the outline of the pieces of `comp`, the COMP's rectangles, by
/// its floor; none of a hole's outline.
pub fn us(comp: &[Rect]) -> Vec<U> {
    let mut out = Vec::new();
    for group in geometry::regions(comp) {
        let piece: Vec<Rect> = group.iter().map(|&i| comp[i]).collect();
        for found in outline(&piece) {
            // A hole's loop, clockwise, is no U's, as a ring is SH.7's.
            if anticlockwise(&found) {
                out.extend(floors(&found));
            }
        }
    }
    out.sort_by_key(|u| (u.start, u.end));
    out
}

/// Which way an edge from `a` to `b` runs, along an axis: its signs in x
/// and y.
fn direction(a: Point, b: Point) -> (i32, i32) {
    (sign(a.0, b.0), sign(a.1, b.1))
}

fn sign(from: i64, to: i64) -> i32 {
    match to.cmp(&from) {
        std::cmp::Ordering::Greater => 1,
        std::cmp::Ordering::Less => -1,
        std::cmp::Ordering::Equal => 0,
    }
}

/// Which way the outline turns at `b`, from `a` to `c`: 1 left, -1 right,
/// 0 on, and -2 back. Its edges run along the axes, so that the cross and
/// the dot of their directions have the signs of theirs.
fn turn(a: Point, b: Point, c: Point) -> i32 {
    let ((ax, ay), (cx, cy)) = (direction(a, b), direction(b, c));
    let cross = ax * cy - ay * cx;
    if cross != 0 {
        return cross.signum();
    }
    if ax * cx + ay * cy > 0 { 0 } else { -2 }
}

/// Counts of the rectangles over a column's cells, by row, made of a
/// running difference of the rows where the rectangles active in the
/// column start and end.
struct Columns<'a> {
    ys: &'a [i64],
    /// Each column's rectangles that start and end at it, by their rows:
    /// +1 where one starts, -1 where one ends.
    events: Vec<(usize, i64, usize, usize)>,
    next: usize,
    difference: Vec<i64>,
}

impl<'a> Columns<'a> {
    fn new(rects: &[Rect], xs: &[i64], ys: &'a [i64]) -> Columns<'a> {
        let place = |values: &[i64], v: i64| values.partition_point(|&e| e < v);
        let mut events = Vec::with_capacity(2 * rects.len());
        for r in rects {
            let (j0, j1) = (place(ys, r.y0), place(ys, r.y1));
            events.push((place(xs, r.x0), 1, j0, j1));
            events.push((place(xs, r.x1), -1, j0, j1));
        }
        events.sort_unstable();
        allocated(ys.len() + 1);
        Columns {
            ys,
            events,
            next: 0,
            difference: vec![0; ys.len() + 1],
        }
    }

    /// Whether each cell of column `i` is covered, the columns read in
    /// order.
    fn column(&mut self, i: usize) -> Vec<bool> {
        while let Some(&(at, delta, j0, j1)) = self.events.get(self.next) {
            if at > i {
                break;
            }
            self.difference[j0] += delta;
            self.difference[j1] -= delta;
            self.next += 1;
        }
        let rows = self.ys.len().saturating_sub(1);
        allocated(rows);
        let mut held = 0;
        (0..rows)
            .map(|j| {
                count();
                held += self.difference[j];
                held > 0
            })
            .collect()
    }
}

/// The loops of the outline of the union of `rects`, each by its corners,
/// the union on its left: anticlockwise around a piece, clockwise around a
/// hole. Where two parts meet at a corner's point alone, the loops turn
/// left there, so that each part has its own.
fn outline(rects: &[Rect]) -> Vec<Vec<Point>> {
    let mut xs: Vec<i64> = rects.iter().flat_map(|r| [r.x0, r.x1]).collect();
    let mut ys: Vec<i64> = rects.iter().flat_map(|r| [r.y0, r.y1]).collect();
    xs.sort_unstable();
    xs.dedup();
    ys.sort_unstable();
    ys.dedup();
    let columns = xs.len().saturating_sub(1);
    let rows = ys.len().saturating_sub(1);
    let mut counted = Columns::new(rects, &xs, &ys);
    // Each side of a covered cell that no covered cell is beside, directed
    // so that the cell is on its left, column by column, each read beside
    // the columns on either side of it.
    let mut leaving: BTreeMap<Point, Vec<Point>> = BTreeMap::new();
    let mut before = vec![false; rows];
    let mut here = if columns > 0 {
        counted.column(0)
    } else {
        Vec::new()
    };
    allocated(rows);
    for i in 0..columns {
        let after = if i + 1 < columns {
            counted.column(i + 1)
        } else {
            vec![false; rows]
        };
        for j in 0..rows {
            if !here[j] {
                continue;
            }
            let (x0, x1, y0, y1) = (xs[i], xs[i + 1], ys[j], ys[j + 1]);
            let sides = [
                (j > 0 && here[j - 1], (x0, y0), (x1, y0)),
                (after[j], (x1, y0), (x1, y1)),
                (j + 1 < rows && here[j + 1], (x1, y1), (x0, y1)),
                (before[j], (x0, y1), (x0, y0)),
            ];
            for (beside, a, b) in sides {
                if !beside {
                    leaving.entry(a).or_default().push(b);
                }
            }
        }
        before = std::mem::replace(&mut here, after);
    }
    let mut loops = Vec::new();
    while let Some((&start, _)) = leaving.first_key_value() {
        let mut points = vec![start];
        let mut at = start;
        let mut previous: Option<Point> = None;
        loop {
            let choices = leaving
                .get_mut(&at)
                .expect("an outline's edge leaves each point");
            let k = match previous {
                Some(before) if choices.len() > 1 => {
                    // The first of the leftmost, as Python's `max` keeps it.
                    let mut best = 0;
                    for (k, &b) in choices.iter().enumerate().skip(1) {
                        if turn(before, at, b) > turn(before, at, choices[best]) {
                            best = k;
                        }
                    }
                    best
                }
                _ => 0,
            };
            let following = choices.remove(k);
            if choices.is_empty() {
                leaving.remove(&at);
            }
            previous = Some(at);
            at = following;
            if at == start {
                break;
            }
            points.push(at);
        }
        loops.push(corners(&points));
    }
    loops
}

/// `points`, a loop's, without those where it runs straight on.
fn corners(points: &[Point]) -> Vec<Point> {
    let n = points.len();
    (0..n)
        .filter(|&k| turn(points[(k + n - 1) % n], points[k], points[(k + 1) % n]) != 0)
        .map(|k| points[k])
        .collect()
}

/// Whether the loop runs anticlockwise: twice its signed area, Python's
/// sum of ints, positive. Each product of two edges of 64 bits holds in
/// 128; their sum, where it passes 128 bits, is summed again exactly.
fn anticlockwise(found: &[Point]) -> bool {
    let n = found.len();
    let terms = (0..n).map(|k| {
        let (a, b) = (found[k], found[(k + 1) % n]);
        (
            i128::from(a.0) * i128::from(b.1),
            i128::from(b.0) * i128::from(a.1),
        )
    });
    let narrow = terms
        .clone()
        .try_fold(0i128, |sum, (p, q)| p.checked_sub(q)?.checked_add(sum));
    match narrow {
        Some(sum) => sum > 0,
        None => {
            let sum = terms.fold(BigInt::zero(), |sum, (p, q)| {
                sum + BigInt::from(p) - BigInt::from(q)
            });
            sum.is_positive()
        }
    }
}

fn length(a: Point, b: Point) -> i128 {
    (i128::from(b.0) - i128::from(a.0)).abs() + (i128::from(b.1) - i128::from(a.1)).abs()
}

/// Each edge of an anticlockwise loop between two concave corners, where
/// it turns right, with the edges before and after it.
fn floors(found: &[Point]) -> Vec<U> {
    let n = found.len();
    if n < 6 {
        return Vec::new();
    }
    let concave: Vec<bool> = (0..n)
        .map(|k| turn(found[(k + n - 1) % n], found[k], found[(k + 1) % n]) < 0)
        .collect();
    (0..n)
        .filter(|&k| concave[k] && concave[(k + 1) % n])
        .map(|k| U {
            start: found[k],
            end: found[(k + 1) % n],
            walls: (
                length(found[(k + n - 1) % n], found[k]),
                length(found[(k + 1) % n], found[(k + 2) % n]),
            ),
        })
        .collect()
}

/// For each U, the names of `named` that have an edge on its floor, as the
/// Python's `lies` read it: an edge on the floor's line, overlapping it
/// along it. The candidates are those whose rectangles meet the floor.
fn on_floors<'a>(found: &[U], named: &'a [(Text, Rect)]) -> Vec<BTreeSet<&'a [u8]>> {
    let floors: Vec<Rect> = found
        .iter()
        .map(|u| {
            let ((x0, y0), (x1, y1)) = (u.start, u.end);
            Rect {
                x0: x0.min(x1),
                y0: y0.min(y1),
                x1: x0.max(x1),
                y1: y0.max(y1),
            }
        })
        .collect();
    let rects: Vec<Rect> = named.iter().map(|(_, r)| *r).collect();
    let (pairs, steps) = meeting::counted(&floors, &rects, 0);
    counted(steps);
    let mut out: Vec<BTreeSet<&[u8]>> = vec![BTreeSet::new(); found.len()];
    for (i, k) in pairs {
        let (f, r) = (&floors[i], &rects[k]);
        let lies = if f.y0 == f.y1 {
            (r.y0 == f.y0 || r.y1 == f.y0) && r.x0 < f.x1 && f.x0 < r.x1
        } else {
            (r.x0 == f.x0 || r.x1 == f.x0) && r.y0 < f.y1 && f.y0 < r.y1
        };
        if lies {
            out[i].insert(named[k].0.as_slice());
        }
    }
    out
}

/// The U-shaped diffusion's findings of a finished cell, of its own COMP,
/// `comp`, each rectangle with its net, and the channels of its own
/// fingers, each by its device: each U of its COMP, by its item, once, in
/// the order of the items; none where the PDK doesn't answer the hazard by
/// its rule. An item is the devices whose gates' channels have an edge on
/// its floor, joined by "/" in order of their names; or, where none has,
/// the nets of the COMP with an edge there, or "COMP"; each finding with
/// them, and with the floor of its first U, the first by its start.
pub fn findings(
    comp: &[(Rect, Text)],
    fingers: &[(Text, Rect)],
    hazard: &UShapedDiffusion,
) -> Vec<Finding> {
    findings_of(comp, fingers, &HashSet::new(), hazard)
}

/// `findings`, where some of `fingers`' devices are `drawn`: dummies that
/// the cell draws and the circuit doesn't have. An item names them, as its
/// words do; a finding's `devices` doesn't, as they name the circuit's
/// devices, which are all that a view of the layout's devices knows. A
/// finding of drawn devices alone names none, and has its floor.
pub fn findings_of(
    comp: &[(Rect, Text)],
    fingers: &[(Text, Rect)],
    drawn: &HashSet<Text>,
    hazard: &UShapedDiffusion,
) -> Vec<Finding> {
    let Some(Answer::Limits(limits)) = &hazard.answer else {
        return Vec::new();
    };
    let rects: Vec<Rect> = comp.iter().map(|(r, _)| *r).collect();
    let found = us(&rects);
    let nets: Vec<(Text, Rect)> = comp
        .iter()
        .filter(|(_, net)| !net.is_empty())
        .map(|(r, net)| (net.clone(), *r))
        .collect();
    let devices = on_floors(&found, fingers);
    let named = on_floors(&found, &nets);
    // Each item's devices, or its nets, and its Us, in the order of their
    // floors.
    type Named = (Vec<Text>, Vec<Text>, Vec<U>);
    let mut by_item: BTreeMap<Text, Named> = BTreeMap::new();
    for ((u, devices), nets) in found.into_iter().zip(devices).zip(named) {
        let gated = !devices.is_empty();
        let on: Vec<Text> = if gated { devices } else { nets }
            .into_iter()
            .map(<[u8]>::to_vec)
            .collect();
        let item = if on.is_empty() {
            b"COMP".to_vec()
        } else {
            on.join(&b'/')
        };
        let (devices, nets) = if gated {
            let circuits = on.into_iter().filter(|d| !drawn.contains(d)).collect();
            (circuits, Vec::new())
        } else {
            (Vec::new(), on)
        };
        by_item
            .entry(item)
            .or_insert_with(|| (devices, nets, Vec::new()))
            .2
            .push(u);
    }
    by_item
        .into_iter()
        .map(|(item, (devices, nets, found))| {
            let mut context = described(&found).into_bytes();
            context.extend_from_slice(b", ");
            context.extend_from_slice(&item);
            context.extend_from_slice(
                format!(
                    "'s diffusion narrower than its neighbours' on both sides; {} advises \
                     against U-shaped COMP",
                    limits.rule
                )
                .as_bytes(),
            );
            Finding {
                value: found.len(),
                item,
                context,
                devices,
                nets,
                floor: (found[0].start, found[0].end),
            }
        })
        .collect()
}

fn um(nm: i128) -> String {
    python_format::format_g(python_format::true_divide_wide(nm, 1000))
}

/// The Us that `found` are, in words: their mouths and their walls.
fn described(found: &[U]) -> String {
    let words: Vec<String> = found
        .iter()
        .map(|u| {
            format!(
                "a mouth {} um wide between walls {} and {} um deep",
                um(u.mouth()),
                um(u.walls.0),
                um(u.walls.1)
            )
        })
        .collect();
    let words = words.join("; ");
    if found.len() == 1 {
        format!("a U of COMP with {words}")
    } else {
        format!("{} Us of COMP, with {words}", found.len())
    }
}

/// How many pieces of the block's own COMP, `comp`, the check holds.
pub fn held(comp: &[Rect]) -> usize {
    geometry::regions(comp).len()
}

#[cfg(test)]
thread_local! {
    /// How many grid cells the check has read, with the steps of the sweep
    /// that finds what meets a floor, for the count tests.
    static COUNT: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
    /// The cells of the largest buffer that it has allocated, a column's or
    /// its rows' differences', for `a_pieces_buffers_are_its_rows`.
    static ALLOCATED: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

fn count() {
    counted(1);
}

#[cfg_attr(not(test), allow(unused_variables))]
fn counted(steps: usize) {
    #[cfg(test)]
    COUNT.with(|c| c.set(c.get() + steps));
}

#[cfg_attr(not(test), allow(unused_variables))]
fn allocated(cells: usize) {
    #[cfg(test)]
    ALLOCATED.with(|c| c.set(c.get().max(cells)));
}

#[cfg(test)]
#[path = "u_shaped_diffusion_tests.rs"]
mod tests;
