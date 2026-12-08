// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Planning the rows: the transistor rows' finger
//! groups, which way they are turned, and the tap rows' kinds ([`plan`]).
//!
//! Rows are bottom up: row 0 is the last row declared. A transistor row
//! ([`MosRow`]) holds its groups left to right, each some fingers of one
//! device (`devices::mos::Group`), turned to share diffusion with its
//! neighbours; a mirrored row holds its left half's groups, and its right
//! half's as the left half's images, in the same order and turned the same
//! way. A tap row's kind ([`TapRow`]) is "ptap" or "ntap", from the bulks of
//! the transistor rows, and a substrate tie's, of no transistor's bulk,
//! "ptap" (`checking::substrate_tie`).
//!
//! Of the ways of turning a row that share as often, [`flips`] takes the one
//! with the most groups unflipped; where a matched group asks for the same
//! current direction, the rows that hold its members are turned another of
//! those ways, the whole row, where one makes its members' fractions of
//! fingers with their source on the left nearer ([`parallel`]).
//!
//! Every answer is Python's: each search compares the tuples that
//! the Python planning that this replaced compared, in its order, the first of equals winning as
//! Python's `max` and a strict `<` keep it; the fractions are whole numbers
//! over the least common multiple of the finger counts ([`scale`]), of any
//! size, as Python's ints; and
//! each dict is in the order that Python filled it.

use std::collections::{BTreeMap, BTreeSet};

use circuit_rust_proto::ledare::Mosfet;
use devices::mos::{self, Group, MARKS, NMOS, SHARE, sharing};
use tech::Tech;

use crate::checking::{Devices, Grounds, in_well, substrate_tie, undrawable_class};
use crate::declarations::{CellRow, InOrder, Source, Transistors, located, tap_item};
use crate::text::Value;

/// A row of transistors as planned.
///
/// Mirrored: `ledare.layout.rows.native.MosRow`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MosRow {
    pub source: Source,
    /// The groups of the row, or of its left half if it is symmetric.
    pub groups: Vec<Group>,
    pub symmetric: bool,
    /// For a symmetric row, the groups of its right half before mirroring:
    /// the left half's images, turned the same way.
    pub images: Vec<Group>,
    /// Sources and drains up (true) or down.
    pub up: bool,
    pub dummies: i64,
    pub butted: bool,
    /// The marks between the groups, one fewer than the groups, or none.
    pub marks: Vec<String>,
    /// The joins between neighbouring groups, each by the left one's index,
    /// of its left half's where it is mirrored, with their images, whose
    /// shared region the row draws without a contact, sorted
    /// (`mos::RowOptions::uncontacted`): none where it draws every region
    /// contacted, as planning leaves it; the placement sets them where its
    /// declarations name them (native.rs, `uncontacted_of`).
    pub uncontacted: Vec<usize>,
}

impl MosRow {
    /// The bulk net of the row's transistors, None where it has none, where
    /// native.py's `MosRow.bulk` raises its IndexError.
    pub fn bulk(&self) -> Option<&str> {
        self.groups.first().map(|g| g.b.as_str())
    }
}

/// A row of taps as planned.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TapRow {
    pub source: Source,
    pub net: String,
    /// "ptap" or "ntap".
    pub kind: String,
    pub ring: String,
    pub around: String,
}

/// A row as planned.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Row {
    Mos(MosRow),
    Tap(TapRow),
}

/// What planning raises, as Python raised it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Error {
    /// A `RowsError`, with its words.
    Rows(String),
    /// A `KeyError`, with its key: a name that a mapping given lacks.
    Key(String),
    /// An `IndexError`, with its words: a group of no regions, or a row of
    /// no groups.
    Index(String),
    /// A `ValueError`, with its words: `zip(..., strict=True)`'s.
    Value(String),
    /// A `StopIteration`: a ring around a ring that no tap row is.
    StopIteration,
    /// `_flips`'s `_Unshared`: the groups before `index`, and that one,
    /// which a sharing mark joins, can't be turned to put one net between
    /// them; `facing` are the nets, sorted, that the marks before let the
    /// group before it end on, beside it.
    Unshared { index: usize, facing: Vec<String> },
}

pub type Result<T> = std::result::Result<T, Error>;

impl From<devices::Error> for Error {
    fn from(error: devices::Error) -> Self {
        match error {
            devices::Error::Index(words) => Error::Index(words),
            other => Error::Value(other.to_string()),
        }
    }
}

fn out_of_range() -> Error {
    Error::Index("list index out of range".to_string())
}

/// The most groups in a row, or in a mirrored row's left half, of which
/// [`turnings`] tries every way of turning (2 ** 12 = 4096 ways), and the
/// most ways of turning the rows together that [`parallel`] tries.
pub const MOST_GROUPS: usize = 12;
pub const MOST_WAYS: usize = 4096;

/// By device, of its fingers that conduct: (those with their source on the
/// left, all), as [`directions`] counts them, in the order of a dict that
/// Python fills.
pub type Counts = Vec<(String, (i64, i64))>;

/// Counts by device, where only a device's count is read.
type Totals = BTreeMap<String, (i64, i64)>;

/// A way of turning the groups so far: ((shares, ends on the bulk, groups
/// unflipped), each group's option).
type State = ((i64, i64, i64), Vec<usize>);

/// A row's group of `fingers` fingers of `device`, the schematic's
/// `mosfet`, as `mos.Group(device, mosfet, fingers, flipped,
/// matched=matched)` makes it.
pub fn group(device: &str, mosfet: &Mosfet, fingers: i64, flipped: bool, matched: bool) -> Group {
    Group {
        device: device.to_string(),
        d: mosfet.d.clone(),
        g: mosfet.g.clone(),
        s: mosfet.s.clone(),
        b: mosfet.b.clone(),
        cell: mosfet.cell.clone(),
        device_class: mosfet.device_class.clone(),
        polarity: mosfet.polarity.to_i32(),
        width: mosfet.finger_width_nm,
        length: mosfet.length_nm,
        fingers,
        flipped,
        dummy: false,
        matched,
    }
}

/// The marks between `count` groups: `marks`, or as many empty ones as
/// there are neighbours where there are none (Python's
/// `list(marks) or [""] * (count - 1)`).
fn between(marks: &[String], count: usize) -> Vec<&str> {
    if marks.is_empty() {
        vec![""; count.saturating_sub(1)]
    } else {
        marks.iter().map(String::as_str).collect()
    }
}

/// The neighbouring pairs of `half` with the marks between them, as
/// `zip(half[:-1], half[1:], between, strict=True)` gives them, or its
/// `ValueError`.
fn pairs<'a>(
    half: &'a [Group],
    between: &[&'a str],
) -> Result<Vec<(&'a Group, &'a Group, &'a str)>> {
    let neighbours = half.len().saturating_sub(1);
    if between.len() != neighbours {
        let way = if between.len() < neighbours {
            "shorter"
        } else {
            "longer"
        };
        return Err(Error::Value(format!(
            "zip() argument 3 is {way} than arguments 1-2"
        )));
    }
    Ok(half
        .iter()
        .zip(half.iter().skip(1))
        .zip(between)
        .map(|((a, b), mark)| (a, b, *mark))
        .collect())
}

/// A state's score as `_flips` ranks it: ends on the bulk first where the
/// row is butted.
fn rank(score: (i64, i64, i64), ends_first: bool) -> (i64, i64, i64) {
    let (shares, ends, unflipped) = score;
    if ends_first {
        (ends, shares, unflipped)
    } else {
        (shares, ends, unflipped)
    }
}

/// Of `states`, the first that ranks highest, as Python's `max` with a key
/// takes it; None of none.
fn highest(states: impl IntoIterator<Item = State>, ends_first: bool) -> Option<State> {
    let mut found: Option<State> = None;
    for state in states {
        if found
            .as_ref()
            .is_none_or(|best| rank(state.0, ends_first) > rank(best.0, ends_first))
        {
            found = Some(state);
        }
    }
    found
}

/// `groups`, each turned to share diffusion with its neighbours as often as
/// possible, as the marks between them say (`mos::shares`): those with a
/// sharing mark between them always, turned to put one net there, which is
/// [`Error::Unshared`] where no way of turning them does; those with a break
/// mark never. If `axis_net` is given, the groups are the left half of a
/// mirrored row, and the last group's right end prefers it.
///
/// With `bulk`, the row has dummies at its outer ends, which share the end
/// regions' nets: of the ways that share as often, counting the axis as
/// shared wherever the net there is its own image (`own`), the row then
/// ends on its bulk at as many of those ends as it can. Without dummies,
/// the axis counts as shared only where the net is `axis_net`. With
/// `ends_first`, as a butted row's taps need its outer ends on the bulk,
/// the most of those ends on it come first, then the most shares. Of the
/// ways that rank alike, the one with the most groups unflipped, and of
/// those the first, as the Python planning's `_flips` chose.
pub fn flips(
    groups: &[Group],
    axis_net: Option<&str>,
    bulk: Option<&str>,
    own: &BTreeSet<String>,
    marks: &[String],
    ends_first: bool,
) -> Result<Vec<Group>> {
    let options: Vec<[Group; 2]> = groups.iter().map(|g| [g.clone(), g.flip()]).collect();
    let between = between(marks, groups.len());
    let on_bulk = |group: &Group, region: i64| -> Result<i64> {
        Ok(match bulk {
            Some(bulk) => i64::from(group.region(region)? == bulk),
            None => 0,
        })
    };
    let first = options.first().ok_or_else(out_of_range)?;
    // best[i][k]: ((shares, ends, unflipped), choices) for groups[..=i]
    // with option k last, or None where the sharing marks before it leave
    // no way.
    let mut best: Vec<[Option<State>; 2]> = vec![[
        Some(((0, on_bulk(&first[0], 0)?, 1), vec![0])),
        Some(((0, on_bulk(&first[1], 0)?, 0), vec![1])),
    ]];
    for i in 1..options.len() {
        let mut row: [Option<State>; 2] = [None, None];
        for (k, slot) in row.iter_mut().enumerate() {
            let mut candidates: Vec<State> = Vec::new();
            for j in 0..2 {
                let Some(((shares, ends, unflipped), choices)) = &best[i - 1][j] else {
                    continue;
                };
                let (previous, current) = (&options[i - 1][j], &options[i][k]);
                let mark = *between.get(i - 1).ok_or_else(out_of_range)?;
                if sharing(mark) && previous.last()? != current.first()? {
                    continue;
                }
                let shares = shares + i64::from(mos::shares(previous, current, mark)?);
                let mut choices = choices.clone();
                choices.push(k);
                candidates.push(((shares, *ends, unflipped + 1 - k as i64), choices));
            }
            *slot = highest(candidates, ends_first);
        }
        if row.iter().all(Option::is_none) {
            let mut facing = BTreeSet::new();
            for j in 0..2 {
                if best[i - 1][j].is_some() {
                    facing.insert(options[i - 1][j].last()?.to_string());
                }
            }
            return Err(Error::Unshared {
                index: i,
                facing: facing.into_iter().collect(),
            });
        }
        best.push(row);
    }
    let last_options = &options[options.len() - 1];
    let mut ends_of: Vec<State> = Vec::new();
    for (k, state) in best[best.len() - 1].iter().enumerate() {
        let Some(((shares, ends, unflipped), choices)) = state else {
            continue;
        };
        let last = last_options[k].last()?;
        let score = match bulk {
            None => {
                let preferred = i64::from(axis_net == Some(last));
                (shares + preferred, 0, *unflipped)
            }
            Some(_) => {
                let shared = i64::from(axis_net.is_some() && own.contains(last));
                let right = if axis_net.is_none() {
                    on_bulk(&last_options[k], -1)?
                } else {
                    0
                };
                (shares + shared, ends + right, *unflipped)
            }
        };
        ends_of.push((score, choices.clone()));
    }
    let (_, choices) = highest(ends_of, ends_first).ok_or_else(out_of_range)?;
    Ok(choices
        .iter()
        .enumerate()
        .map(|(i, &k)| options[i][k].clone())
        .collect())
}

/// How [`flips`] rates the groups turned as `turned`, but for the groups
/// that it leaves unflipped: (shares, ends on the bulk), with the axis
/// counted as `flips` counts it; None where a sharing mark's neighbours
/// don't face one net.
pub fn score(
    turned: &[Group],
    axis_net: Option<&str>,
    bulk: Option<&str>,
    own: &BTreeSet<String>,
    marks: &[String],
) -> Result<Option<(i64, i64)>> {
    let between = between(marks, turned.len());
    let mut shares = 0;
    for (a, b, mark) in pairs(turned, &between)? {
        if sharing(mark) && a.last()? != b.first()? {
            return Ok(None);
        }
        shares += i64::from(mos::shares(a, b, mark)?);
    }
    let last = turned.last().ok_or_else(out_of_range)?.last()?;
    let Some(bulk) = bulk else {
        return Ok(Some((shares + i64::from(axis_net == Some(last)), 0)));
    };
    let mut ends = i64::from(turned[0].first()? == bulk);
    if axis_net.is_none() {
        ends += i64::from(last == bulk);
    }
    Ok(Some((
        shares + i64::from(axis_net.is_some() && own.contains(last)),
        ends,
    )))
}

/// Every way of turning `groups`, as [`flips`] takes them, that it rates as
/// high as the way that it chooses but for the groups unflipped, with
/// `ends_first` as it takes it, in the order of `itertools.product`'s
/// flips, the first group's slowest; none for a row of more than
/// [`MOST_GROUPS`] groups.
pub fn turnings(
    groups: &[Group],
    axis_net: Option<&str>,
    bulk: Option<&str>,
    own: &BTreeSet<String>,
    marks: &[String],
    ends_first: bool,
) -> Result<Vec<Vec<Group>>> {
    let count = groups.len();
    if count > MOST_GROUPS {
        return Ok(Vec::new());
    }
    let key = |(shares, ends): (i64, i64)| {
        if ends_first {
            (ends, shares)
        } else {
            (shares, ends)
        }
    };
    let mut rated: Vec<((i64, i64), Vec<Group>)> = Vec::new();
    for way in 0..1usize << count {
        let turned: Vec<Group> = groups
            .iter()
            .enumerate()
            .map(|(i, g)| {
                if way >> (count - 1 - i) & 1 == 1 {
                    g.flip()
                } else {
                    g.clone()
                }
            })
            .collect();
        if let Some(score) = score(&turned, axis_net, bulk, own, marks)? {
            rated.push((key(score), turned));
        }
    }
    let best = rated.iter().map(|(score, _)| *score).max();
    Ok(rated
        .into_iter()
        .filter(|(score, _)| Some(*score) == best)
        .map(|(_, turned)| turned)
        .collect())
}

/// What a row's images are made of: the schematic's devices, each device's
/// fingers per place, each device's image and the matched devices.
struct Images<'a> {
    devices: &'a Devices,
    fingers: &'a BTreeMap<String, i64>,
    device_image: &'a BTreeMap<String, String>,
    matched: &'a BTreeSet<String>,
}

/// The groups of `row`'s right half, before mirroring, if it is mirrored:
/// the images of `groups`, its left half's, turned the same way; none if
/// it isn't.
fn images(row: &Transistors, groups: &[Group], of: &Images<'_>) -> Result<Vec<Group>> {
    if row.right.is_none() {
        return Ok(Vec::new());
    }
    let mut images: Vec<Group> = Vec::new();
    for g in groups {
        let image = of
            .device_image
            .get(&g.device)
            .ok_or_else(|| Error::Key(g.device.clone()))?;
        let fingers = *of
            .fingers
            .get(image)
            .ok_or_else(|| Error::Key(image.clone()))?;
        if fingers != g.fingers {
            return Err(Error::Rows(located(
                &row.source,
                &format!(
                    "{} and {image} are mirror images but have {} and {fingers} fingers per place",
                    g.device, g.fingers
                ),
            )));
        }
        let mosfet = of
            .devices
            .get(image)
            .ok_or_else(|| Error::Key(image.clone()))?;
        images.push(group(
            image,
            mosfet,
            g.fingers,
            g.flipped,
            of.matched.contains(image),
        ));
    }
    for (k, mark) in row.marks.iter().enumerate() {
        let left = images.get(k).ok_or_else(out_of_range)?;
        let right = images.get(k + 1).ok_or_else(out_of_range)?;
        if sharing(mark) && left.last()? != right.first()? {
            let (a, b) = (&groups[k].device, &groups[k + 1].device);
            let (l, r) = (&left.device, &right.device);
            return Err(Error::Rows(located(
                &row.source,
                &format!(
                    "{r} {mark} {l}, the image of {a} {mark} {b}: turned as {a} and {b} are, \
                     {r}'s end beside {l} is on {}, and {l}'s beside {r} on {}, so they can't \
                     share diffusion there: {r}'s source and drain are the other way round from \
                     {b}'s, or {l}'s from {a}'s",
                    right.first()?,
                    left.last()?,
                ),
            )));
        }
    }
    Ok(images)
}

/// How often a row of `groups`, the left half of a mirrored row whose
/// right half is `images` mirrored if there are any, shares diffusion as
/// drawn: between neighbouring groups (`mos::shares`) in each half, a right
/// half's between its images by the same marks, and at the axis, where
/// both halves end on one net at one width.
pub fn shared(groups: &[Group], images: &[Group], marks: &[String]) -> Result<i64> {
    let between = between(marks, groups.len());
    let mut count = 0;
    let halves: &[&[Group]] = if images.is_empty() {
        &[groups]
    } else {
        &[groups, images]
    };
    for half in halves {
        for (a, b, mark) in pairs(half, &between)? {
            count += i64::from(mos::shares(a, b, mark)?);
        }
    }
    if !images.is_empty() {
        let last = groups.last().ok_or_else(out_of_range)?;
        let image = &images[images.len() - 1];
        count += i64::from(last.last()? == image.last()? && last.width == image.width);
    }
    Ok(count)
}

/// By device, the fingers of `row` that conduct, their source and drain on
/// two nets, as drawn: (those with their source on the left, all). A
/// group's fingers alternate, its first with its source on the left unless
/// it is flipped; a mirrored row's right half is drawn as its images
/// mirrored, which turns each of their fingers the other way. A row turned
/// over keeps its left and right.
pub fn directions(groups: &[Group], images: &[Group]) -> Counts {
    let mut out: InOrder<String, (i64, i64)> = InOrder::default();
    for (half, mirrored) in [(groups, false), (images, true)] {
        for g in half {
            if g.s == g.d {
                continue;
            }
            let mut left = if g.flipped {
                g.fingers.div_euclid(2)
            } else {
                (g.fingers + 1).div_euclid(2)
            };
            if mirrored {
                left = g.fingers - left;
            }
            let (before, total) = out.get(&g.device).copied().unwrap_or((0, 0));
            out.insert(g.device.clone(), (before + left, total + g.fingers));
        }
    }
    out.0
}

/// `counts` added up, device by device.
fn added<'a>(counts: impl IntoIterator<Item = &'a Totals>) -> Totals {
    let mut out = Totals::new();
    for each in counts {
        for (device, (left, total)) in each {
            let sum = out.entry(device.clone()).or_insert((0, 0));
            *sum = (sum.0 + left, sum.1 + total);
        }
    }
    out
}

/// A whole number from 0 of any size, as Python's int holds the scaled
/// fractions that [`apart`] adds up: its 64-bit digits, the least first,
/// none for 0. The least common multiple of many finger counts passes
/// i128 at a few hundred fingers a device (25 pairs of `2 * p` fingers, p
/// each odd prime to 101).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
struct Whole(Vec<u64>);

impl Whole {
    fn of(n: u64) -> Whole {
        Whole(if n == 0 { Vec::new() } else { vec![n] })
    }

    fn is_zero(&self) -> bool {
        self.0.is_empty()
    }

    /// Without its leading zero digits.
    fn trimmed(mut self) -> Whole {
        while self.0.last() == Some(&0) {
            self.0.pop();
        }
        self
    }

    fn times(&self, m: u64) -> Whole {
        let mut out = Vec::with_capacity(self.0.len() + 1);
        let mut carry: u128 = 0;
        for &digit in &self.0 {
            let product = u128::from(digit) * u128::from(m) + carry;
            out.push(product as u64);
            carry = product >> 64;
        }
        out.push(carry as u64);
        Whole(out).trimmed()
    }

    /// The quotient by `d`, from 1, and the remainder.
    fn divided(&self, d: u64) -> (Whole, u64) {
        let mut out = vec![0; self.0.len()];
        let mut rest: u128 = 0;
        for (k, &digit) in self.0.iter().enumerate().rev() {
            let part = rest << 64 | u128::from(digit);
            out[k] = (part / u128::from(d)) as u64;
            rest = part % u128::from(d);
        }
        (Whole(out).trimmed(), rest as u64)
    }

    fn plus(&self, other: &Whole) -> Whole {
        let mut out = Vec::with_capacity(self.0.len().max(other.0.len()) + 1);
        let mut carry = 0u128;
        for k in 0..self.0.len().max(other.0.len()) {
            let sum = u128::from(self.0.get(k).copied().unwrap_or(0))
                + u128::from(other.0.get(k).copied().unwrap_or(0))
                + carry;
            out.push(sum as u64);
            carry = sum >> 64;
        }
        out.push(carry as u64);
        Whole(out).trimmed()
    }

    /// `self` less `other`, which is no greater.
    fn minus(&self, other: &Whole) -> Whole {
        assert!(other <= self, "{other:?} is greater than {self:?}");
        let mut out = Vec::with_capacity(self.0.len());
        let mut borrow = false;
        for (k, &digit) in self.0.iter().enumerate() {
            let (less, under) = digit.overflowing_sub(other.0.get(k).copied().unwrap_or(0));
            let (less, again) = less.overflowing_sub(u64::from(borrow));
            out.push(less);
            borrow = under || again;
        }
        Whole(out).trimmed()
    }
}

impl Ord for Whole {
    fn cmp(&self, other: &Self) -> std::cmp::Ordering {
        self.0
            .len()
            .cmp(&other.0.len())
            .then_with(|| self.0.iter().rev().cmp(other.0.iter().rev()))
    }
}

impl PartialOrd for Whole {
    fn partial_cmp(&self, other: &Self) -> Option<std::cmp::Ordering> {
        Some(self.cmp(other))
    }
}

fn gcd(mut a: u64, mut b: u64) -> u64 {
    while b != 0 {
        (a, b) = (b, a % b);
    }
    a
}

/// A count of fingers, which planning finds from 0: a group of fewer has no
/// regions, which it refuses before it counts any.
fn fingers(n: i64) -> u64 {
    u64::try_from(n).expect("a count of fingers from 0")
}

/// The least common multiple of `numbers`, as Python's `math.lcm` gives it:
/// 1 of none, and 0 where one is 0.
fn lcm(numbers: impl IntoIterator<Item = u64>) -> Whole {
    let mut out = Whole::of(1);
    for n in numbers {
        if out.is_zero() || n == 0 {
            out = Whole::default();
            continue;
        }
        let (_, rest) = out.divided(n);
        out = out.divided(gcd(n, rest)).0.times(n);
    }
    out
}

/// The least common multiple of the counts of fingers of `current`'s
/// members, by `counts`, by which [`apart`] scales their fractions to whole
/// numbers. A way of turning a row turns its fingers and moves none, so
/// one scale serves every way that [`parallel`] tries.
fn scale(counts: &Totals, current: &[Vec<String>]) -> Whole {
    lcm(current
        .iter()
        .flatten()
        .filter_map(|m| counts.get(m))
        .map(|(_, total)| fingers(*total)))
}

/// How far apart the groups of `current` are in the fractions of their
/// members' fingers, by `counts`, that have their source on the left: how
/// many groups' fractions differ, and the differences, the highest less
/// the lowest, added up, times `scale`. A member with no fingers counted
/// is left out. Whether a group's fractions differ is found by multiplying
/// across, exact in 128 bits; only a group's that do are scaled. A scale of
/// 0, where a member counted has no fingers, scales them all to 0, as
/// Python's did, so that none differ.
fn apart(counts: &Totals, current: &[Vec<String>], scale: &Whole) -> (i64, Whole) {
    let (mut differ, mut spread) = (0, Whole::default());
    if scale.is_zero() {
        return (differ, spread);
    }
    for members in current {
        let counted: Vec<(u64, u64)> = members
            .iter()
            .filter_map(|m| counts.get(m))
            .filter(|(_, total)| *total != 0)
            .map(|(left, total)| (fingers(*left), fingers(*total)))
            .collect();
        let Some(&(first, of)) = counted.first() else {
            continue;
        };
        let same = |&(left, total): &(u64, u64)| {
            u128::from(left) * u128::from(of) == u128::from(first) * u128::from(total)
        };
        if counted.iter().all(same) {
            continue;
        }
        let scaled: Vec<Whole> = counted
            .iter()
            .map(|&(left, total)| {
                let (each, rest) = scale.divided(total);
                assert!(rest == 0, "{total} fingers don't divide the scale");
                each.times(left)
            })
            .collect();
        let high = scaled.iter().max().expect("a member counted");
        let low = scaled.iter().min().expect("a member counted");
        differ += 1;
        spread = spread.plus(&high.minus(low));
    }
    (differ, spread)
}

/// A row's counts, for adding.
fn totals(row: &Row) -> Totals {
    match row {
        Row::Mos(row) => directions(&row.groups, &row.images).into_iter().collect(),
        Row::Tap(_) => Totals::new(),
    }
}

/// A way of turning a row's groups, with its images.
pub type Way = (Vec<Group>, Vec<Group>);

/// A row's way as [`parallel`] weighs it: what it costs (turned otherwise
/// than `flips` turned it, less the groups unflipped), its index in the
/// row's ways, and the counts that it gives.
type Choice = ((i64, i64), usize, Totals);

/// How [`parallel`] ranks ways together: the groups whose fractions
/// differ, the differences scaled, the rows turned otherwise than `flips`
/// turned them, less the groups unflipped.
type Rank = (i64, Whole, i64, i64);

/// Turn the rows of `planned` that hold members of the groups of `current`
/// another of their `ways`, each a way of turning its groups that shares as
/// often, the first `flips`'s, where the groups' fractions of fingers with
/// their source on the left differ as `flips` turned them: the ways
/// together that make the fewest groups' fractions differ, and by the
/// least; of those, the fewest rows turned otherwise than `flips` turned
/// them, and then the most groups unflipped, the first of equals in
/// `itertools.product`'s order. Rows whose ways together are more than
/// [`MOST_WAYS`] keep `flips`'s.
fn parallel(planned: &mut [Row], ways: &BTreeMap<usize, Vec<Way>>, current: &[Vec<String>]) {
    let counts: Vec<Totals> = planned.iter().map(totals).collect();
    let all = added(&counts);
    let scale = scale(&all, current);
    if apart(&all, current, &scale).0 == 0 {
        return;
    }
    // Each row's ways, one for each count of its devices' fingers that they
    // give: `flips`'s where it gives that count, else the one with the most
    // groups unflipped; each with what it costs, its index in the row's
    // ways and the count, in the order of a dict keyed by the counts.
    let mut options: Vec<(usize, Vec<Choice>)> = Vec::new();
    for (&i, turnings) in ways {
        let mut by_counts: InOrder<Counts, Choice> = InOrder::default();
        for (k, (groups, images)) in turnings.iter().enumerate() {
            let found: Totals = directions(groups, images).into_iter().collect();
            let unflipped = groups.iter().filter(|g| !g.flipped).count() as i64;
            let cost = (i64::from(k != 0), -unflipped);
            let key: Counts = found.clone().into_iter().collect();
            match by_counts.get(&key) {
                Some((known, _, _)) if *known <= cost => {}
                _ => by_counts.insert(key, (cost, k, found)),
            }
        }
        options.push((i, by_counts.0.into_iter().map(|(_, v)| v).collect()));
    }
    let product = options
        .iter()
        .try_fold(1usize, |ways, (_, o)| ways.checked_mul(o.len()));
    if options.is_empty() || product.is_none_or(|ways| ways > MOST_WAYS) {
        return;
    }
    let fixed = added(
        counts
            .iter()
            .enumerate()
            .filter(|(i, _)| !ways.contains_key(i))
            .map(|(_, c)| c),
    );
    // itertools.product's order: the last row's options fastest.
    let mut chosen = vec![0usize; options.len()];
    let mut best: Option<(Rank, Vec<usize>)> = None;
    'ways: loop {
        let picked: Vec<&Choice> = options
            .iter()
            .zip(&chosen)
            .map(|((_, o), &c)| &o[c])
            .collect();
        let (differ, spread) = apart(
            &added(std::iter::once(&fixed).chain(picked.iter().map(|(_, _, f)| f))),
            current,
            &scale,
        );
        let rank = (
            differ,
            spread,
            picked.iter().map(|(cost, _, _)| cost.0).sum(),
            picked.iter().map(|(cost, _, _)| cost.1).sum(),
        );
        if best.as_ref().is_none_or(|(known, _)| rank < *known) {
            best = Some((rank, picked.iter().map(|(_, k, _)| *k).collect()));
        }
        let mut digit = options.len();
        loop {
            if digit == 0 {
                break 'ways;
            }
            digit -= 1;
            chosen[digit] += 1;
            if chosen[digit] < options[digit].1.len() {
                break;
            }
            chosen[digit] = 0;
        }
    }
    let (_, ks) = best.expect("a way of turning the rows");
    for ((i, _), k) in options.iter().zip(ks) {
        let (groups, images) = &ways[i][k];
        if let Row::Mos(row) = &mut planned[*i] {
            row.groups = groups.clone();
            row.images = images.clone();
        }
    }
}

/// What a planning is given beside the rows.
pub struct Given<'a> {
    /// The PDK's layout rules, which say which MOSFET classes rows draw.
    pub tech: &'a Tech,
    /// The schematic's MOSFETs, by name.
    pub devices: &'a Devices,
    /// Each net's mirror image.
    pub net_image: &'a BTreeMap<String, String>,
    /// Each device's mirror image.
    pub device_image: &'a BTreeMap<String, String>,
    /// The schematic's matched transistors.
    pub matched: &'a BTreeSet<String>,
    /// The matched groups, by their members, that ask for the same current
    /// direction.
    pub current: &'a [Vec<String>],
    /// The module's ground ports, which a tap row of no transistor's bulk
    /// ties the substrate to (`checking::substrate_tie`).
    pub grounds: &'a Grounds,
}

/// Python's repr of a tuple of strs.
fn strs_repr(items: &[&str]) -> String {
    Value::Tuple(items.iter().map(|&m| Value::from(m)).collect()).repr()
}

/// The planned rows of `rows` (from the top down), bottom up, one for each,
/// with their groups, turned as their declarations say, those of the
/// devices in `matched` matched. `current`'s rows are turned for the same
/// current direction where turning them can ([`parallel`]).
pub fn plan(rows: &[CellRow], given: &Given<'_>) -> Result<Vec<Row>> {
    let devices = given.devices;
    let mut counts: InOrder<&str, i64> = InOrder::default();
    for row in rows {
        if let CellRow::Transistors(row) = row {
            for name in row.names() {
                *counts.setdefault(name.as_str(), 0) += 1;
            }
        }
    }
    for (name, _) in &counts.0 {
        if !devices.contains_key(*name) {
            return Err(Error::Rows(format!(
                "{name} is not a MOSFET of the schematic"
            )));
        }
    }
    let mut fingers: BTreeMap<String, i64> = BTreeMap::new();
    for &(name, count) in &counts.0 {
        let m = &devices[name];
        let total = i64::from(m.fingers) * i64::from(m.multiplier);
        if total.rem_euclid(count) != 0 {
            return Err(Error::Rows(format!(
                "{name} has {total} fingers, which can't be split evenly between its {count} \
                 places in the rows"
            )));
        }
        fingers.insert(name.to_string(), total.div_euclid(count));
        if let Some((wrong, valid)) = undrawable_class(given.tech, name, &m.device_class) {
            return Err(Error::Rows(format!("{wrong}; {valid}")));
        }
    }
    let mut frame_class: Option<(&str, &str)> = None;
    for row in rows {
        let CellRow::Transistors(row) = row else {
            continue;
        };
        let mut row_class: Option<(&str, &str)> = None;
        for name in row.names() {
            let cls = devices[name].device_class.as_str();
            match row_class {
                None => row_class = Some((name.as_str(), cls)),
                Some((first_dev, first_cls)) if cls != first_cls => {
                    return Err(Error::Rows(located(
                        &row.source,
                        &format!(
                            "{first_dev} is a {first_cls} device and {name} is a {cls} device; a \
                             row's transistors are all of one class; each class takes a frame of \
                             its own"
                        ),
                    )));
                }
                Some(_) => {}
            }
        }
        if let Some((dev, cls)) = row_class {
            match frame_class {
                None => frame_class = Some((dev, cls)),
                Some((first_dev, first_cls)) if cls != first_cls => {
                    return Err(Error::Rows(located(
                        &row.source,
                        &format!(
                            "{first_dev} is a {first_cls} device and {dev} is a {cls} device; a \
                             frame's transistors are all of one class; each class takes a frame \
                             of its own"
                        ),
                    )));
                }
                Some(_) => {}
            }
        }
    }
    let of = Images {
        devices,
        fingers: &fingers,
        device_image: given.device_image,
        matched: given.matched,
    };
    let own: BTreeSet<String> = given
        .net_image
        .iter()
        .filter(|(net, other)| net == other)
        .map(|(net, _)| net.clone())
        .collect();
    let mut planned: Vec<Row> = Vec::new();
    // By a transistor row's index in `planned`, the ways of turning its
    // groups that `parallel` chooses between, each with its images, the one
    // that `flips` chose first.
    let mut ways: BTreeMap<usize, Vec<Way>> = BTreeMap::new();
    for row in rows.iter().rev() {
        let row = match row {
            CellRow::Taps(taps) => {
                planned.push(Row::Tap(TapRow {
                    source: taps.source.clone(),
                    net: taps.net.clone(),
                    kind: String::new(),
                    ring: taps.ring.clone(),
                    around: taps.around.clone(),
                }));
                continue;
            }
            CellRow::Transistors(row) => row,
        };
        let Some(dummies) = row.dummies.whole() else {
            return Err(Error::Rows(located(
                &row.source,
                &format!(
                    "dummies is {}; a row's dummies are a whole number from 0, the dummy \
                     fingers at each of its ends",
                    row.dummies.repr()
                ),
            )));
        };
        let unturned: Vec<Group> = row
            .left
            .iter()
            .map(|n| group(n, &devices[n], fingers[n], false, given.matched.contains(n)))
            .collect();
        let symmetric = row.right.is_some();
        let mut axis_net: Option<&str> = None;
        if symmetric {
            // The last group's right end can share diffusion across the
            // axis if its net is its own image.
            let last = unturned.last().ok_or_else(out_of_range)?;
            for net in [&last.s, &last.d] {
                if given.net_image.get(net) == Some(net) {
                    axis_net = Some(net);
                    break;
                }
            }
        }
        let marks = &row.marks;
        if !marks.is_empty()
            && (marks.len() as i64 != unturned.len() as i64 - 1
                || marks.iter().any(|m| !MARKS.contains(&m.as_str())))
        {
            let marks: Vec<&str> = marks.iter().map(String::as_str).collect();
            return Err(Error::Rows(located(
                &row.source,
                &format!(
                    "its marks are {}; a row has one between each two neighbouring devices of \
                     its left half, each one of {}, or none",
                    strs_repr(&marks),
                    strs_repr(&MARKS)
                ),
            )));
        }
        let butted = row.butted.truthy();
        let bulk = if row.dummies.truthy() || butted {
            Some(unturned.first().ok_or_else(out_of_range)?.b.as_str())
        } else {
            None
        };
        let groups = match flips(&unturned, axis_net, bulk, &own, marks, butted) {
            Err(Error::Unshared { index, facing }) => {
                return Err(Error::Rows(located(
                    &row.source,
                    &unshared(&unturned, marks, index, &facing)?,
                )));
            }
            other => other?,
        };
        let mirrored = images(row, &groups, &of)?;
        let asks = groups
            .iter()
            .chain(&mirrored)
            .any(|g| given.current.iter().any(|m| m.contains(&g.device)));
        if asks {
            // The other ways of turning the row that `flips` rates as high:
            // those whose right half's marks hold, and which share as often
            // as drawn, the whole row's, its right half's and the axis too.
            let mut found: Vec<Way> = vec![(groups.clone(), mirrored.clone())];
            for turned in turnings(&unturned, axis_net, bulk, &own, marks, butted)? {
                if turned == groups {
                    continue;
                }
                let images = match images(row, &turned, &of) {
                    Err(Error::Rows(_)) => continue,
                    other => other?,
                };
                if shared(&turned, &images, marks)? >= shared(&groups, &mirrored, marks)? {
                    found.push((turned, images));
                }
            }
            ways.insert(planned.len(), found);
        }
        planned.push(Row::Mos(MosRow {
            source: row.source.clone(),
            groups,
            symmetric,
            images: mirrored,
            up: row.sd.str() != Some("down"),
            dummies,
            butted,
            marks: marks.clone(),
            uncontacted: Vec::new(),
        }));
    }
    parallel(&mut planned, &ways, given.current);
    kinds(&mut planned, given)?;
    Ok(planned)
}

/// The tap rows' kinds, from the bulk nets of the transistor rows, a
/// substrate tie's, of no transistor's bulk, the substrate's, and a ring's
/// around a ring, after, the other of that ring's; then each well tap
/// checked to have a PMOS row in its well.
fn kinds(planned: &mut [Row], given: &Given<'_>) -> Result<()> {
    for i in 0..planned.len() {
        let Row::Tap(row) = &planned[i] else {
            continue;
        };
        if !row.around.is_empty() {
            continue;
        }
        let mut found: BTreeSet<&str> = BTreeSet::new();
        for other in planned.iter() {
            if let Row::Mos(other) = other {
                for g in &other.groups {
                    if g.b == row.net {
                        found.insert(if g.polarity == NMOS { "ptap" } else { "ntap" });
                    }
                }
            }
        }
        let kind = match found.iter().collect::<Vec<_>>()[..] {
            [kind] => kind.to_string(),
            [] if substrate_tie(&row.net, given.devices, given.grounds) => "ptap".to_string(),
            _ => {
                return Err(Error::Rows(located(
                    &row.source,
                    &format!(
                        "{} must be the bulk of NMOS or of PMOS transistors in the rows",
                        tap_item(&row.net)
                    ),
                )));
            }
        };
        if let Row::Tap(row) = &mut planned[i] {
            row.kind = kind;
        }
    }
    for i in 0..planned.len() {
        let Row::Tap(row) = &planned[i] else {
            continue;
        };
        if row.around.is_empty() {
            continue;
        }
        let inner = planned
            .iter()
            .find_map(|r| match r {
                Row::Tap(r) if r.ring == row.around => Some(r),
                _ => None,
            })
            .ok_or(Error::StopIteration)?;
        let kind = if inner.kind == "ptap" { "ntap" } else { "ptap" };
        if let Row::Tap(row) = &mut planned[i] {
            row.kind = kind.to_string();
        }
    }
    // A well's taps are for the PMOS rows in it; a second ring's are the
    // ring's own.
    let kinds: Vec<&str> = planned
        .iter()
        .map(|row| match row {
            Row::Tap(row) => row.kind.as_str(),
            Row::Mos(row) => kind(row),
        })
        .collect();
    for (i, row) in planned.iter().enumerate() {
        let Row::Tap(row) = row else {
            continue;
        };
        if row.kind != "ntap" || !row.around.is_empty() {
            continue;
        }
        let (mut j, mut k) = (i, i);
        while j > 0 && in_well(kinds[j - 1]) {
            j -= 1;
        }
        while k + 1 < planned.len() && in_well(kinds[k + 1]) {
            k += 1;
        }
        if !kinds[j..=k].contains(&"pmos") {
            return Err(Error::Rows(located(
                &row.source,
                &format!(
                    "{} is a well's tap, but no PMOS row is in its well: put it next to one",
                    tap_item(&row.net)
                ),
            )));
        }
    }
    Ok(())
}

/// Why the sharing mark before `groups[index]`, `~` or `.`, can't be met:
/// the two groups' nets, or, where they alone could be turned to meet it,
/// the sharing marks before it, which pin the turning of the group before
/// it to end on `facing`.
fn unshared(groups: &[Group], marks: &[String], index: usize, facing: &[String]) -> Result<String> {
    let (a, b) = (&groups[index - 1], &groups[index]);
    let mark = marks.get(index - 1).map_or(SHARE, String::as_str);
    let head = format!(
        "{a} {mark} {b}: no way of turning the row's devices puts one net between {a} and {b}, \
         so they can't share diffusion there: ",
        a = a.device,
        b = b.device
    );
    let (flipped_a, flipped_b) = (a.flip(), b.flip());
    let ends: BTreeSet<&str> = [a.last()?, flipped_a.last()?].into_iter().collect();
    let starts: BTreeSet<&str> = [b.first()?, flipped_b.first()?].into_iter().collect();
    if ends.is_disjoint(&starts) {
        return Ok(format!(
            "{head}{}'s ends are on {}, {}'s on {}",
            a.device,
            self::ends(a)?,
            b.device,
            self::ends(b)?
        ));
    }
    let mut first = index - 1;
    while first > 0 && sharing(&marks[first - 1]) {
        first -= 1;
    }
    // The chain as the row's string writes it, each sharing mark between
    // its neighbours.
    let mut chain = groups[first].device.clone();
    for k in first + 1..index {
        chain.push_str(&format!(" {} {}", marks[k - 1], groups[k].device));
    }
    Ok(format!(
        "{head}{} puts {}'s end beside {} on {}, and {}'s ends are on {}",
        chain,
        a.device,
        b.device,
        facing.join(" or "),
        b.device,
        self::ends(b)?
    ))
}

/// The nets that `group`'s ends can be on, either way it is turned: "a and
/// b" for an odd number of fingers, "a or b" for an even one.
fn ends(group: &Group) -> Result<String> {
    let (first, second) = (group.first()?, group.last()?);
    if first == second {
        let flipped = group.flip();
        let other = flipped.first()?;
        return Ok(if other == first {
            first.to_string()
        } else {
            format!("{first} or {other}")
        });
    }
    Ok(format!("{first} and {second}"))
}

/// A transistor row's kind, "nmos" or "pmos", by its first group.
fn kind(row: &MosRow) -> &'static str {
    match row.groups.first() {
        Some(g) if g.polarity == NMOS => "nmos",
        _ => "pmos",
    }
}

#[cfg(test)]
#[path = "planning_tests.rs"]
mod tests;
