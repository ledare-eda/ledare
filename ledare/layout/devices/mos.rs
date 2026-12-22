// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Rows of transistors and taps, drawn from a PDK's rules, of mos.py, which
//! calls them and whose docstring says how a row is drawn: a sequence of
//! finger groups, sources and drains up and gates down, each source, drain
//! and gate strap ending at the row's edge as a terminal.

use std::collections::BTreeSet;

use tech::{LeastRows, Tech};

use crate::heads;
use crate::primitives::{self, cut, cut_between, first_via};
use crate::{
    Error, Rect, Result, Shape, Sized, Unit, alone, as_own, at, bounding, ceil, floor, grown,
    height_of, least as fewest, minus, most, negated, plus, put, times, width_of,
};

/// circuit.proto's `NMOS`, of a MOSFET's `Polarity`.
pub const NMOS: i32 = 1;

/// The marks between neighbouring groups in a row (`shares`): none, which
/// shares their diffusion where their facing ends are on one net and their
/// fingers of one width; SHARE, which shares it at any widths; BREAK, which
/// never does; and KEEP, which shares it as SHARE does and keeps the shared
/// region's contact, which the rows' rule would draw without one
/// (decisions/rows.md, "A row draws a shared region without a contact where
/// its net is a series node that nothing else joins, ...").
pub const SHARE: &str = "~";
pub const BREAK: &str = "/";
pub const KEEP: &str = ".";
pub const MARKS: [&str; 4] = ["", SHARE, BREAK, KEEP];

/// Whether `mark` states that its neighbours share diffusion, at any
/// widths: SHARE, and KEEP, which is SHARE with the region's contact kept.
/// Planning turns their groups to put one net between them, or refuses the
/// row, as of either.
pub fn sharing(mark: &str) -> bool {
    mark == SHARE || mark == KEEP
}

/// Some fingers of one schematic device side by side: mos.py's `Group`, of
/// what the drawing reads of its MOSFET, and what a dummy beside it copies.
/// A dummy group is a row's dummy fingers, of no schematic device.
///
/// Mirrored: `ledare.layout.devices.mos.Group`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Group {
    pub device: String,
    pub d: String,
    pub g: String,
    pub s: String,
    pub b: String,
    pub cell: String,
    pub device_class: String,
    pub polarity: i32,
    /// The fingers' width, the MOSFET's `finger_width_nm`.
    pub width: i64,
    pub length: i64,
    pub fingers: i64,
    pub flipped: bool,
    pub dummy: bool,
    pub matched: bool,
}

impl Group {
    /// The net of the source or drain region `index` from the left: the
    /// drain at the left end if flipped, else the source, alternately.
    /// Python's `regions[index]`, of `fingers + 1` regions, which reads
    /// from the right for an index below 0.
    pub fn region(&self, index: i64) -> Result<&str> {
        let count = self.fingers + 1;
        let index = if index < 0 { index + count } else { index };
        if index < 0 || index >= count {
            return Err(Error::Index("list index out of range".to_string()));
        }
        let (first, second) = if self.flipped {
            (&self.d, &self.s)
        } else {
            (&self.s, &self.d)
        };
        Ok(if index % 2 == 0 { first } else { second })
    }

    /// Python's `regions[0]`.
    pub fn first(&self) -> Result<&str> {
        self.region(0)
    }

    /// Python's `regions[-1]`.
    pub fn last(&self) -> Result<&str> {
        self.region(-1)
    }

    /// What holds region `index` from the left, as a size record names it
    /// (`Sized`): the device and its terminal there, "source" or "drain",
    /// as `region` reads the index; of a dummy group of no device, "" and
    /// "dummy".
    pub fn owner(&self, index: i64) -> Result<(String, &'static str)> {
        let count = self.fingers + 1;
        let index = if index < 0 { index + count } else { index };
        if index < 0 || index >= count {
            return Err(Error::Index("list index out of range".to_string()));
        }
        if self.device.is_empty() {
            return Ok((String::new(), "dummy"));
        }
        let first = index % 2 == 0;
        let source = first != self.flipped;
        Ok((self.device.clone(), if source { "source" } else { "drain" }))
    }

    /// The group turned the other way, its drain at the left end if it
    /// wasn't: Python's `flip`.
    pub fn flip(&self) -> Group {
        Group {
            flipped: !self.flipped,
            ..self.clone()
        }
    }
}

/// `fingers` dummy fingers beside group `end`, sharing its region on `net`:
/// of its finger width, length and cell, their sources and drains on `net`
/// and their gates on its bulk; a MOSFET of this group's fields, as mos.py
/// makes one of a row's dummies, is of a multiplier of one.
pub fn dummy(end: &Group, net: &str, fingers: i64) -> Group {
    Group {
        device: String::new(),
        d: net.to_string(),
        g: end.b.clone(),
        s: net.to_string(),
        b: end.b.clone(),
        cell: end.cell.clone(),
        device_class: end.device_class.clone(),
        polarity: end.polarity,
        width: end.width,
        length: end.length,
        fingers,
        flipped: false,
        dummy: true,
        matched: false,
    }
}

/// Whether neighbouring groups `a` and `b`, left to right, share the
/// diffusion between them, as the mark between them (`MARKS`) says: with
/// none, where their facing ends are on one net and their fingers of one
/// width; with SHARE or KEEP, where their facing ends are on one net,
/// stepped where the widths differ; with BREAK, never.
pub fn shares(a: &Group, b: &Group, mark: &str) -> Result<bool> {
    shares_lazily(
        mark,
        || a.last(),
        || b.first(),
        || Ok(a.width),
        || Ok(b.width),
    )
}

/// `shares` of what the closures read, each as late as Python read it: the
/// left group's last region, the right one's first, then their widths;
/// nothing with BREAK, and no width with SHARE or KEEP or where the facing
/// nets differ.
pub(crate) fn shares_lazily<L: AsRef<str>, F: AsRef<str>, E>(
    mark: &str,
    last: impl FnOnce() -> std::result::Result<L, E>,
    first: impl FnOnce() -> std::result::Result<F, E>,
    left: impl FnOnce() -> std::result::Result<i64, E>,
    right: impl FnOnce() -> std::result::Result<i64, E>,
) -> std::result::Result<bool, E> {
    if mark == BREAK {
        return Ok(false);
    }
    let facing = last()?.as_ref() == first()?.as_ref();
    if sharing(mark) || !facing {
        return Ok(facing);
    }
    Ok(left()? == right()?)
}

/// The end of a strap on "m1" at a row's edge, for routing to extend, on
/// the source and drain side ("sd") or the gate side ("gate").
///
/// Mirrored: `ledare.layout.devices.mos.Terminal`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Terminal {
    pub net: String,
    pub side: &'static str,
    pub strap: Rect,
    pub matched: bool,
}

/// A dummy group that a row drew: one of the groups it was given, by its
/// index among them, whose MOSFET is the caller's, or one that it made at
/// an end (`RowOptions::dummies`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Dummy {
    Given(usize),
    Made(Group),
}

/// A row's shapes, in its own coordinates (sources and drains up): mos.py's
/// `Row`.
///
/// Mirrored: `ledare.layout.devices.mos.Row`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Row {
    pub shapes: Vec<Shape>,
    pub terminals: Vec<Terminal>,
    pub bottom: i64,
    pub top: i64,
    pub active: Rect,
    pub kind: String,
    pub device_class: String,
    pub net: String,
    pub rail: Option<Rect>,
    pub contact_rows: i64,
    /// Fingers drawn per device, in the order first drawn.
    pub fingers: Vec<(String, i64)>,
    /// Its dummy groups, in the row's order: those that it was given, and
    /// those that its `dummies` drew at its ends (`dummy`).
    pub dummies: Vec<Dummy>,
    pub end: i64,
    pub butts: Vec<Rect>,
    /// The cuts that stand alone on their layer of a stack whose count its
    /// device's size sets, its sources', drains', butted taps' and taps',
    /// where they stand in the row (`Sized`).
    pub sized: Vec<Sized>,
    /// The cuts of each head that it was given to draw with one cut
    /// (`RowOptions::heads`), where they stand in the row, each with its
    /// head's terminal's strap ([`HeadCut`]).
    pub heads: Vec<HeadCut>,
    /// Each channel that it drew, a finger's diffusion under its gate, with
    /// the device of the group that it is a finger of, "" of a dummy group's,
    /// where it stands in the row, in the order drawn (`Unit`; cell.proto's
    /// `Geometry.fingers`): its group's finger width across the gate by its
    /// length along it. None of a row of taps.
    pub channels: Vec<Unit>,
}

/// A cut of a head that a row was given to draw with one cut
/// (`RowOptions::heads`), of any of the PDK's cut layers of its stack up to
/// "m1", with the strap of the head's terminal, whose net is the cut's: the
/// rows name the head by its terminal's pin, and the cell records its cuts
/// by that name, which the statement of single cuts that named it covers.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct HeadCut {
    pub strap: Rect,
    pub cut: Shape,
}

impl HeadCut {
    /// The record with its strap and its cut moved as `moved` moves a
    /// rectangle.
    pub fn moved<E>(
        &self,
        moved: impl Fn(&Rect) -> std::result::Result<Rect, E>,
    ) -> std::result::Result<HeadCut, E> {
        Ok(HeadCut {
            strap: moved(&self.strap)?,
            cut: Shape {
                rect: moved(&self.cut.rect)?,
                ..self.cut.clone()
            },
        })
    }
}

impl Row {
    /// Its diffusion and its butted taps, across which its implant and
    /// well reach and its tap rows span: mos.py's `Row.extent`.
    pub fn extent(&self) -> Rect {
        Rect::bounding(std::iter::once(self.active).chain(self.butts.iter().copied()))
            .unwrap_or(self.active)
    }
}

/// The pitches of a PDK's transistor rows: mos.py's `Dimensions`, its
/// dicts as (layer, figure) pairs in their order.
///
/// Mirrored: `ledare.layout.devices.mos.Dimensions`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Dimensions {
    pub contact: i64,
    pub contact_to_gate: i64,
    pub diff_sides: i64,
    pub diff_ends: i64,
    pub straps: Vec<String>,
    pub strap_widths: Vec<(String, i64)>,
    pub shared: i64,
    pub end: i64,
    pub gap: i64,
    pub room: Vec<(String, i64)>,
}

impl Dimensions {
    /// Python's `strap_widths[layer]`, a KeyError where it has none.
    pub fn strap_width(&self, layer: &str) -> Result<i64> {
        at(&self.strap_widths, layer).copied()
    }
}

fn mos_error(message: String) -> Error {
    Error::Mos(message)
}

/// The width of a strap on `layer` that can take the cuts below and above
/// it along its length.
fn strap_width(tech: &Tech, layer: &str) -> Result<i64> {
    let mut width = tech.width(layer)?;
    for cut in &tech.pdk().layout.cuts {
        if cut.above == layer || cut.below.iter().any(|b| b == layer) {
            width = width.max(cut.size_nm + 2 * tech.enclosure(layer, &cut.name)?.sides);
        }
    }
    Ok(tech.snap_up(width)?)
}

/// `d`, of rows of gates `length` long, for a row with a matched group
/// (mos.py's `_matched_dimensions`).
pub fn matched_dimensions(
    tech: &Tech,
    least: LeastRows,
    d: &Dimensions,
    length: i64,
) -> Result<Dimensions> {
    let mut widths = d.strap_widths.clone();
    for (index, layer) in d.straps.iter().enumerate() {
        let mut cuts = vec![if index == 0 {
            "contact".to_string()
        } else {
            cut_between(tech, &d.straps[index - 1], layer)?.name.clone()
        }];
        if index + 1 < d.straps.len() {
            cuts.push(cut_between(tech, layer, &d.straps[index + 1])?.name.clone());
        }
        for cut_name in &cuts {
            let around =
                cut(tech, cut_name)?.size_nm + 2 * tech.matched_enclosure(layer, cut_name)?;
            let wide = (*at(&widths, layer)?).max(tech.snap_up(around)?);
            put(&mut widths, layer, wide);
        }
    }
    let mut room: Vec<(String, i64)> = Vec::new();
    let top = d
        .straps
        .last()
        .ok_or_else(|| Error::Index("tuple index out of range".to_string()))?;
    let conductors = tech.conductors();
    let above = conductors
        .iter()
        .position(|layer| layer == top)
        .ok_or_else(|| Error::Value("tuple.index(x): x not in tuple".to_string()))?
        + 1;
    if above < conductors.len() {
        let via = cut_between(tech, top, conductors[above])?;
        let figure = tech.snap_up(tech.matched_enclosure(top, &via.name)?)?;
        if figure != 0 && via.size_nm + 2 * figure > *at(&widths, top)? {
            put(&mut room, top, via.size_nm + 2 * figure);
        }
    }
    let mut shared = d.shared;
    for layer in &d.straps {
        let width = *at(&widths, layer)?;
        let wide = crate::get(&room, layer).copied().unwrap_or(width);
        shared = shared.max(wide + tech.drawn_space(layer, None, least)? - length);
    }
    let even = 2 * tech.grid();
    shared = ceil(shared, even)? * even;
    let end = d
        .end
        .max(tech.snap_up(floor(shared + d.contact, 2)? + d.diff_sides)?);
    Ok(Dimensions {
        strap_widths: widths,
        shared,
        end,
        room,
        ..d.clone()
    })
}

/// How far the strap on `layer` of a region at the end of a diffusion
/// reaches past the diffusion's end, in `d`'s straps, or the room that it
/// keeps for its first via's pad: below 0 where it ends within it.
fn past(d: &Dimensions, layer: &str) -> Result<i64> {
    let strap = d.strap_width(layer)?;
    let width = crate::get(&d.room, layer).copied().unwrap_or(strap);
    Ok(width - floor(width, 2)? - (d.diff_sides + floor(d.contact, 2)?))
}

/// The space between the diffusion of neighbouring groups that don't share
/// it, whose end regions' straps are `left`'s and `right`'s: `d`'s, or as
/// far apart as keeps those straps their layers' space, where they reach
/// further.
#[allow(clippy::too_many_arguments)]
fn apart(
    tech: &Tech,
    least: LeastRows,
    d: &Dimensions,
    left: &Dimensions,
    left_group: &Group,
    right: &Dimensions,
    right_group: &Group,
) -> Result<i64> {
    let mut gap = d.gap;
    for layer in &d.straps {
        gap = gap
            .max(tech.drawn_space(layer, None, least)? + past(left, layer)? + past(right, layer)?);
    }
    let head_need = separate_head_spacing(tech, least, d, left, left_group, right, right_group)?;
    gap = gap.max(minus(minus(head_need, left.end)?, right.end)?);
    let even = 2 * tech.grid();
    Ok(ceil(gap, even)? * even)
}

/// The narrowest finger width that holds a column of `contact`-sized
/// contacts with `enclosure` on both ends (`contact + 2 * enclosure`).
fn contact_column_width(contact: i64, enclosure: i64) -> Result<i64> {
    plus(contact, times(2, enclosure)?)
}

/// The effective contact enclosure in a butted diffusion run or tap: the
/// layer's own contact end enclosure or the butted implant-to-contact space,
/// whichever is larger.
fn butted_enclosure(enclosure: i64, rules: &pdk_rust_proto::ledare::ButtedTapLayout) -> i64 {
    enclosure.max(rules.contact_space_nm)
}

/// The narrowest finger width that holds a contact column on `tech`:
/// a contact's size and diffusion's end enclosure on both sides.
pub fn least_contact_width(tech: &Tech) -> Result<i64> {
    let contact = cut(tech, "contact")?.size_nm;
    let ends = tech.enclosure("diff", "contact")?.ends;
    contact_column_width(contact, ends)
}

/// The least finger widths that a butted row requires on `tech`: the run's
/// contact column, the butting edge length, and the butted tap's own contact
/// enclosure and column.
struct ButtedWidthLimits {
    run: i64,
    edge: i64,
    tap_ends: i64,
    tap_contacts: i64,
}

fn butted_width_limits(tech: &Tech) -> Result<ButtedWidthLimits> {
    let rules = butted_rules(tech)?;
    let contact = cut(tech, "contact")?.size_nm;
    let diff_ends = butted_enclosure(tech.enclosure("diff", "contact")?.ends, rules);
    let tap_ends = butted_enclosure(tech.enclosure("tap", "contact")?.ends, rules);
    Ok(ButtedWidthLimits {
        run: contact_column_width(contact, diff_ends)?,
        edge: rules.edge_length_nm,
        tap_ends,
        tap_contacts: contact_column_width(contact, tap_ends)?,
    })
}

/// Verify that a butted row has PDK rules for butted taps and at least one
/// outer end on its body net `bulk`, matching `mos_row`'s own refusals.
pub fn check_butted_row(tech: &Tech, groups: &[Group], dummies: i64, has_axis: bool) -> Result<()> {
    butted_rules(tech)?;
    check_butted_ends(groups, dummies, has_axis)
}

/// Verify that a butted row has at least one outer end on its body net.
/// When `dummies != 0`, outer ends are synthesized dummies (reported as
/// `"the dummies' on {net}"`, matching `mos_row`).
fn check_butted_ends(groups: &[Group], dummies: i64, has_axis: bool) -> Result<()> {
    if groups.is_empty() {
        return Ok(());
    }
    let bulk = &groups[0].b;
    let mut ends: Vec<(&Group, &str)> = vec![(&groups[0], groups[0].first()?)];
    if !has_axis {
        ends.push((&groups[groups.len() - 1], groups[groups.len() - 1].last()?));
    }
    if ends.iter().all(|(_, net)| *net != bulk) {
        let named: Vec<String> = ends
            .iter()
            .map(|(g, net)| {
                if dummies != 0 || g.device.is_empty() {
                    format!("the dummies' on {net}")
                } else {
                    format!("{}'s on {net}", g.device)
                }
            })
            .collect();
        return Err(Error::Mos(format!(
            "a butted row's outer ends are {}; a butted tap butts a source on its body's net, {bulk}, at an outer end",
            named.join(" and ")
        )));
    }
    Ok(())
}

/// Each group's diffusion run in `groups` (separated by `between`) and the
/// runs that butt a tap when `butted` is true: the first run where the left
/// end is on the bulk, and the last where the right end is and there is no
/// symmetry axis.
fn diffusion_runs(
    groups: &[Group],
    between: &[String],
    butted: bool,
    has_axis: bool,
) -> Result<(Vec<usize>, BTreeSet<usize>, bool, bool)> {
    let count = groups.len();
    let mut runs: Vec<usize> = vec![0];
    for k in 1..count {
        let sharing = shares(&groups[k - 1], &groups[k], &between[k - 1])?;
        runs.push(runs[k - 1] + usize::from(!sharing));
    }
    let mut butted_runs: BTreeSet<usize> = BTreeSet::new();
    let mut left_butted = false;
    let mut right_butted = false;
    if butted {
        let bulk = &groups[0].b;
        if groups[0].first()? == bulk {
            left_butted = true;
            butted_runs.insert(0);
        }
        if !has_axis && groups[count - 1].last()? == bulk {
            right_butted = true;
            butted_runs.insert(runs[count - 1]);
        }
    }
    Ok((runs, butted_runs, left_butted, right_butted))
}

/// Minimum contacted diffusion height (`pad_h`) for a single source/drain
/// region given the PDK's ordinary contact-column width (`ordinary`),
/// optional butted width limits, whether the region is in a butted diffusion
/// run (`is_butted_run`), and whether it is an outer end physically butting
/// a tap (`is_tap_butting_end`).
fn region_pad_height(
    ordinary: i64,
    butted_limits: Option<&ButtedWidthLimits>,
    is_butted_run: bool,
    is_tap_butting_end: bool,
) -> i64 {
    let mut pad_h = ordinary;
    if let Some(limits) = butted_limits {
        if is_butted_run {
            pad_h = pad_h.max(limits.run);
        }
        if is_tap_butting_end {
            pad_h = pad_h.max(limits.tap_contacts).max(limits.edge);
        }
    }
    pad_h
}

/// The pre-flare straight contact-column / butted-tap minimum width for each
/// group in `groups`, matching each group's diffusion run and outer-end role.
pub fn group_min_widths(
    tech: &Tech,
    groups: &[Group],
    marks: &[String],
    butted: bool,
    has_axis: bool,
) -> Result<Vec<i64>> {
    if groups.is_empty() {
        return Ok(Vec::new());
    }
    let owned;
    let between: &[String] = if marks.is_empty() {
        owned = vec![String::new(); groups.len() - 1];
        &owned
    } else if marks.len() + 1 == groups.len() {
        marks
    } else {
        return Err(Error::Mos(format!(
            "marks has {} entries, need {}",
            marks.len(),
            groups.len() - 1
        )));
    };
    let ordinary = least_contact_width(tech)?;
    let butted_limits = if butted {
        Some(butted_width_limits(tech)?)
    } else {
        None
    };
    let (runs, butted_runs, left_butted, right_butted) =
        diffusion_runs(groups, between, butted, has_axis)?;
    let last = groups.len() - 1;
    Ok((0..groups.len())
        .map(|k| {
            let is_butted_run = butted_runs.contains(&runs[k]);
            let is_butted_end = (k == 0 && left_butted) || (k == last && right_butted);
            region_pad_height(
                ordinary,
                butted_limits.as_ref(),
                is_butted_run,
                is_butted_end,
            )
        })
        .collect())
}

/// Whether the last group of `groups` belongs to a butted diffusion run.
pub fn last_in_butted_run(
    groups: &[Group],
    marks: &[String],
    butted: bool,
    has_axis: bool,
) -> Result<bool> {
    if !butted || groups.is_empty() {
        return Ok(false);
    }
    let owned;
    let between: &[String] = if marks.is_empty() {
        owned = vec![String::new(); groups.len() - 1];
        &owned
    } else if marks.len() + 1 == groups.len() {
        marks
    } else {
        return Err(Error::Mos(format!(
            "marks has {} entries, need {}",
            marks.len(),
            groups.len() - 1
        )));
    };
    let (runs, butted_runs, _, _) = diffusion_runs(groups, between, butted, has_axis)?;
    Ok(butted_runs.contains(&runs[groups.len() - 1]))
}

/// Why a group's finger width in a planned row is too narrow on a PDK, with
/// the strictest width limit that applies to that group's place in the row.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NarrowFinger {
    pub group: usize,
    pub device: String,
    pub width: i64,
    pub least: i64,
    pub reason: String,
}

/// Every group in `groups` whose fingers are narrower than the PDK's minimum
/// diffusion width, in group order. Also validates that the PDK supplies the
/// contact, diffusion-over-contact, poly-to-diffusion, and (when `butted`)
/// butted-tap rules needed to draw contacted / flared diffusion.
pub fn narrow_fingers(
    tech: &Tech,
    groups: &[Group],
    marks: &[String],
    butted: bool,
    has_axis: bool,
) -> Result<Vec<NarrowFinger>> {
    if groups.is_empty() {
        return Ok(Vec::new());
    }
    let owned;
    let between: &[String] = if marks.is_empty() {
        owned = vec![String::new(); groups.len() - 1];
        &owned
    } else if marks.len() + 1 == groups.len() {
        marks
    } else {
        return Err(Error::Mos(format!(
            "marks has {} entries, need {}",
            marks.len(),
            groups.len() - 1
        )));
    };
    let _ = least_contact_width(tech)?;
    let _ = tech.drawn_space("poly", Some("diff"), LeastRows::default())?;
    if butted {
        let _ = butted_width_limits(tech)?;
    }
    let _ = diffusion_runs(groups, between, butted, has_axis)?;
    let min_diff = tech.width("diff")?;
    let mut found: Vec<NarrowFinger> = Vec::new();
    for (k, g) in groups.iter().enumerate() {
        if g.width < min_diff {
            found.push(NarrowFinger {
                group: k,
                device: g.device.clone(),
                width: g.width,
                least: min_diff,
                reason: format!(
                    "narrower than minimum diffusion width on {} (at least {min_diff} nm)",
                    tech.name()
                ),
            });
        }
    }
    Ok(found)
}

/// Default unbutted flared ("dog-bone") source/drain geometry for fingers
/// narrower than `width_nm`, derived from `Tech` rules.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FlaredDimensions {
    pub width_nm: i64,
    pub neck_nm: i64,
    pub end_nm: i64,
    pub shared_nm: i64,
}

/// Effective dimensions for a contacted non-tap-butting region of `dims` at
/// finger width `width` against required pad height `run_pad_h`: unchanged
/// when `width >= run_pad_h`, or widened for the flared neck and step-corner
/// contact clearance (`g_to_c = max(contact_to_gate, neck + diff_sides)`)
/// when `width < run_pad_h`.
fn effective_dimensions(
    tech: &Tech,
    least: LeastRows,
    dims: &Dimensions,
    width: i64,
    run_pad_h: i64,
) -> Result<Dimensions> {
    if width >= run_pad_h {
        return Ok(dims.clone());
    }
    let neck = tech.drawn_space("poly", Some("diff"), least)?;
    let g_to_c = dims.contact_to_gate.max(plus(neck, dims.diff_sides)?);
    let end = dims
        .end
        .max(tech.snap_up(plus(plus(g_to_c, dims.contact)?, dims.diff_sides)?)?);
    let even = times(2, tech.grid())?;
    let shared = times(
        ceil(
            dims.shared.max(plus(times(2, g_to_c)?, dims.contact)?),
            even,
        )?,
        even,
    )?;
    Ok(Dimensions {
        shared,
        end,
        ..dims.clone()
    })
}

/// Default unbutted flared source/drain geometry for rows of gates `length`
/// long on `tech`: `width_nm` is the ordinary contact-column width, `neck_nm`
/// is `tech.drawn_space("poly", Some("diff"), least)`, and `end_nm` /
/// `shared_nm` are `effective_dimensions`'s flared region lengths.
pub fn flared_dimensions(tech: &Tech, least: LeastRows, length: i64) -> Result<FlaredDimensions> {
    let d = dimensions(tech, least, length)?;
    let width_nm = contact_column_width(d.contact, d.diff_ends)?;
    let neck_nm = tech.drawn_space("poly", Some("diff"), least)?;
    let eff = effective_dimensions(tech, least, &d, width_nm - 1, width_nm)?;
    Ok(FlaredDimensions {
        width_nm,
        neck_nm,
        end_nm: eff.end,
        shared_nm: eff.shared,
    })
}

/// The pitches of rows of gates `length` long.
pub fn dimensions(tech: &Tech, least: LeastRows, length: i64) -> Result<Dimensions> {
    let contact = cut(tech, "contact")?.size_nm;
    pitches(tech, least, length, contact).map_err(|error| as_own(error, mos_error))
}

fn pitches(tech: &Tech, least: LeastRows, length: i64, contact: i64) -> Result<Dimensions> {
    let contact_to_gate = tech.pdk().layout.mos.contact_to_gate_nm;
    if contact_to_gate == 0 {
        return Err(Error::Tech(tech::Error::Rules(format!(
            "{} has no contact_to_gate_nm",
            tech.name()
        ))));
    }
    let enclosure = tech.enclosure("diff", "contact")?;
    let mut straps: Vec<String> = Vec::new();
    for layer in tech.conductors() {
        straps.push(layer.to_string());
        if layer == "m1" {
            break;
        }
    }
    let mut widths: Vec<(String, i64)> = Vec::new();
    for layer in &straps {
        let width = strap_width(tech, layer)?;
        put(&mut widths, layer, width);
    }
    // A gate's length is a declaration's, which may be any: past 64 bits,
    // refused (commit 33a6db512: a length of i64::MIN).
    let mut shared = plus(contact, times(2, contact_to_gate)?)?;
    for layer in &straps {
        let reach = plus(*at(&widths, layer)?, tech.drawn_space(layer, None, least)?)?;
        shared = shared.max(minus(reach, length)?);
    }
    shared = shared
        .max(tech.space("poly", None)?)
        .max(tech.uncontacted_nm());
    let even = times(2, tech.grid())?;
    // Even, so that contacts centred in shared regions are on the grid.
    shared = times(ceil(shared, even)?, even)?;
    let end = tech.snap_up(plus(plus(contact_to_gate, contact)?, enclosure.sides)?)?;
    let gap = times(ceil(tech.space("diff", None)?, even)?, even)?;
    Ok(Dimensions {
        contact,
        contact_to_gate,
        diff_sides: enclosure.sides,
        diff_ends: enclosure.ends,
        straps,
        strap_widths: widths,
        shared,
        end,
        gap,
        room: Vec::new(),
    })
}

/// Contacts in a column centred on x, over diffusion `width` tall.
fn contact_column(
    tech: &Tech,
    x: i64,
    width: i64,
    d: &Dimensions,
    net: &str,
) -> Result<Vec<Shape>> {
    let least = contact_column_width(d.contact, d.diff_ends)?;
    if width < least {
        return Err(Error::Mos(format!(
            "fingers {width} nm wide are too narrow for contacts on {} (at least {least} nm)",
            tech.name()
        )));
    }
    let x0 = minus(x, floor(d.contact, 2)?)?;
    let region = Rect::checked(
        x0,
        d.diff_ends,
        plus(x0, d.contact)?,
        minus(width, d.diff_ends)?,
    )?;
    primitives::cuts(tech, "contact", &region, net, None)
}

/// The conductors over a run of contacts, from the first one up to "m1",
/// with the cuts between them: the shapes and the "m1" pad (mos.py's
/// `_strap_stack`). Each strap takes its final extent here, before the cuts
/// above it are drawn, so that a stack's cuts between two straps are drawn
/// in this one place, from the straps as they stay.
///
/// Each strap is a pad over the cuts below it, as their enclosures ask, run
/// along the stack from end to end of `along` where given, a tap's ends.
/// The cuts between two straps stand in as many rows across the stack as
/// the strap below holds by its enclosure of them, which the strap above,
/// a pad over them, then encloses; along it, they are as many as fit within
/// both straps from end to end of `along`, by the larger of their ends'
/// enclosures, or those within the pad below, which may reach further,
/// where those are as many or more. Without `along` a strap's pad is its
/// final extent in the row, a source's, a drain's or a head's: the "m1"
/// above it, which the routing runs on to the row's edge, gains no room
/// for a cut, as the strap below bounds them.
#[allow(clippy::too_many_arguments)]
pub(crate) fn strap_stack(
    tech: &Tech,
    contacts: &[Shape],
    d: &Dimensions,
    net: &str,
    vertical: bool,
    matched: bool,
    least: i64,
    along: Option<(i64, i64)>,
) -> Result<(Vec<Shape>, Rect)> {
    let mut shapes: Vec<Shape> = Vec::new();
    let mut below: Vec<Shape> = contacts.to_vec();
    let mut pad = bounding(contacts.iter().map(|c| c.rect))?;
    // A pad run along the stack over `along`.
    let run = |pad: Rect| -> Result<Rect> {
        Ok(match along {
            Some((lo, hi)) if vertical => {
                Rect::checked(pad.x0, pad.y0.min(lo), pad.x1, pad.y1.max(hi))?
            }
            Some((lo, hi)) => Rect::checked(pad.x0.min(lo), pad.y0, pad.x1.max(hi), pad.y1)?,
            None => pad,
        })
    };
    for (index, layer) in d.straps.iter().enumerate() {
        // "m1" is extended into a strap or rail where the routing takes it,
        // so its pad needn't have the minimum area itself; one that nothing
        // takes `mos_row` draws at it after (`untaken_pads`).
        let last = index == d.straps.len() - 1;
        pad = primitives::enclose(tech, layer, &below, Some(!vertical), !last)?;
        if matched {
            pad = pad.union(&around(tech, layer, &below)?);
        }
        let width = d.strap_width(layer)?;
        if vertical && width_of(&pad)? < width {
            pad = grown(&pad, floor(plus(minus(width, width_of(&pad)?)?, 1)?, 2)?, 0)?;
        }
        if !vertical && height_of(&pad)? < width {
            pad = grown(
                &pad,
                0,
                floor(plus(minus(width, height_of(&pad)?)?, 1)?, 2)?,
            )?;
        }
        if index + 1 < d.straps.len() {
            let upper = &d.straps[index + 1];
            let cut_name = cut_between(tech, layer, upper)?.name.clone();
            // A strap's enclosure of the cut, its sides and its ends.
            let enclosure_of = |conductor: &str| -> Result<(i64, i64)> {
                let enclosure = tech.enclosure(conductor, &cut_name)?;
                let (sides, ends) = (enclosure.sides, enclosure.ends);
                if !matched {
                    return Ok((sides, ends));
                }
                let figure = tech.matched_enclosure(conductor, &cut_name)?;
                Ok((sides.max(figure), ends.max(figure)))
            };
            let (sides, ends) = enclosure_of(layer)?;
            let mut inner = if vertical {
                grown(&pad, negated(sides)?, negated(ends)?)?
            } else {
                grown(&pad, negated(ends)?, negated(sides)?)?
            };
            inner = at_least_cut(tech, &cut_name, &inner)?;
            let mut above = primitives::cuts(tech, &cut_name, &inner, net, None)?;
            if let Some((lo, hi)) = along {
                // Both straps run from end to end of `along`, the one above
                // over its pad around these cuts.
                let ends = ends.max(enclosure_of(upper)?.1);
                let (start, stop) = (
                    tech.snap_up(plus(lo, ends)?)?,
                    tech.snap_down(minus(hi, ends)?)?,
                );
                if start < stop {
                    let fill = if vertical {
                        Rect::checked(inner.x0, start, inner.x1, stop)?
                    } else {
                        Rect::checked(start, inner.y0, stop, inner.y1)?
                    };
                    let filled = primitives::cuts(tech, &cut_name, &fill, net, None)?;
                    if filled.len() > above.len() {
                        above = filled;
                    }
                }
            }
            if (above.len() as i64) < least {
                // Down, so that the pad's top, nearest the diffusion, stays.
                let c = cut(tech, &cut_name)?;
                let tall = plus(
                    times(least, c.size_nm)?,
                    times(minus(least, 1)?, c.space_nm)?,
                )?;
                inner = Rect::checked(inner.x0, minus(inner.y1, tall)?, inner.x1, inner.y1)?;
                above = primitives::cuts(tech, &cut_name, &inner, net, None)?;
                pad = pad.union(&primitives::enclose(
                    tech,
                    layer,
                    &above,
                    Some(!vertical),
                    false,
                )?);
            }
            if matched {
                pad = pad.union(&around(tech, layer, &above)?);
            }
            pad = run(pad)?;
            shapes.push(Shape::new(layer, pad, net));
            shapes.extend(above.iter().cloned());
            below = above;
        } else {
            pad = run(pad)?;
            shapes.push(Shape::new(layer, pad, net));
        }
    }
    Ok((shapes, pad))
}

/// The least rectangle on `layer` that encloses `cuts` on every side by the
/// PDK's figure for a matched device's cuts, on the grid.
pub(crate) fn around(tech: &Tech, layer: &str, cuts: &[Shape]) -> Result<Rect> {
    let first = cuts
        .first()
        .ok_or_else(|| Error::Index("list index out of range".to_string()))?;
    let enclosure = tech.snap_up(tech.matched_enclosure(layer, &first.layer)?)?;
    grown(
        &bounding(cuts.iter().map(|c| c.rect))?,
        enclosure,
        enclosure,
    )
}

/// `rect`, grown about its centre to hold at least one `cut`.
fn at_least_cut(tech: &Tech, cut_name: &str, rect: &Rect) -> Result<Rect> {
    let size = cut(tech, cut_name)?.size_nm;
    let grow_x = floor(plus(minus(size, width_of(rect)?)?, 1)?, 2)?.max(0);
    let grow_y = floor(plus(minus(size, height_of(rect)?)?, 1)?, 2)?.max(0);
    grown(rect, grow_x, grow_y)
}

fn butted_rules(tech: &Tech) -> Result<&pdk_rust_proto::ledare::ButtedTapLayout> {
    tech.pdk()
        .layout
        .mos
        .butted
        .as_option()
        .ok_or_else(|| Error::Mos(format!("{} gives no rules for butted taps", tech.name())))
}

/// `d`, of a butted row (`mos_row`'s `butted`): every contact on its
/// diffusion within it by the PDK's figure for a butted tap's contacts on
/// every side, and so a diffusion's end as long as holds its column so. A
/// MosError where the PDK gives no rules for butted taps.
pub fn butted_dimensions(tech: &Tech, d: &Dimensions) -> Result<Dimensions> {
    let rules = butted_rules(tech)?;
    let sides = butted_enclosure(d.diff_sides, rules);
    Ok(Dimensions {
        diff_sides: sides,
        diff_ends: butted_enclosure(d.diff_ends, rules),
        end: d
            .end
            .max(tech.snap_up(d.contact_to_gate + d.contact + sides)?),
        ..d.clone()
    })
}

/// How a row's outer end butts a tap: the tap's length from the butting
/// edge, the source region's from it to the end gate, and each column of
/// contacts' space to it.
#[derive(Clone, Copy, Debug)]
struct Butt {
    tap: i64,
    region: i64,
    space: i64,
}

/// The PDK's butted taps for rows of dimensions `d` (mos.py's `_butt`).
fn butt(tech: &Tech, least: LeastRows, d: &Dimensions) -> Result<Butt> {
    let rules = butted_rules(tech)?;
    let mut space = rules.contact_space_nm.max(d.diff_sides);
    let layers = std::iter::once("contact").chain(d.straps.iter().map(String::as_str));
    for (layer, above) in layers.zip(d.straps.iter()) {
        let c = if layer == "contact" {
            cut(tech, "contact")?
        } else {
            cut_between(tech, layer, above)?
        };
        space = space.max(ceil(c.size_nm + c.space_nm - d.contact, 2)?);
    }
    let space = tech.snap_up(space)?;
    let far = tech
        .enclosure("tap", "contact")?
        .sides
        .max(rules.contact_space_nm);
    let poly_to_tap = tech.drawn_space("poly", Some("tap"), least)?;
    Ok(Butt {
        tap: tech.snap_up(rules.tap_length_nm.max(space + d.contact + far))?,
        region: tech.snap_up(
            rules
                .gate_space_nm
                .max(space + d.contact + d.contact_to_gate)
                .max(poly_to_tap),
        )?,
        space,
    })
}

/// A tap on `net`, `width` tall, butted against a source region's diffusion
/// at x = `edge`, to its left if `left`, with its contacts and straps, each
/// joined to the source region's strap on its layer, which `region`, the
/// region's shapes, holds (mos.py's `_butted_tap`), its cuts that stand
/// alone on their layers recorded in `sized` as `device`'s butted tap's.
/// Returns the tap.
#[allow(clippy::too_many_arguments)]
fn butted_tap(
    tech: &Tech,
    shapes: &mut Vec<Shape>,
    sized: &mut Vec<Sized>,
    device: &str,
    d: &Dimensions,
    butt: &Butt,
    edge: i64,
    left: bool,
    width: i64,
    net: &str,
    region: &[Shape],
) -> Result<Rect> {
    let limits = butted_width_limits(tech)?;
    let min_tap = tech.width("tap")?;
    if width < min_tap || butt.tap < min_tap {
        let short = width.min(butt.tap);
        return Err(Error::Mos(format!(
            "a butted tap on {} would be {short} nm wide, below the tap minimum width of {min_tap} nm",
            tech.name()
        )));
    }
    if width < limits.edge {
        return Err(Error::Mos(format!(
            "fingers {width} nm wide are too narrow to butt a tap on {} (a butting edge is at least {} nm)",
            tech.name(),
            limits.edge
        )));
    }
    let enclosure = limits.tap_ends;
    if width < limits.tap_contacts {
        return Err(Error::Mos(format!(
            "fingers {width} nm wide are too narrow for a butted tap's contacts on {} (at least {} nm)",
            tech.name(),
            limits.tap_contacts
        )));
    }
    let x0 = if left {
        minus(minus(edge, butt.space)?, d.contact)?
    } else {
        plus(edge, butt.space)?
    };
    let column = Rect::checked(
        x0,
        enclosure,
        plus(x0, d.contact)?,
        minus(width, enclosure)?,
    )?;
    let contacts = primitives::cuts(tech, "contact", &column, net, None)?;
    let (stack, _) = strap_stack(tech, &contacts, d, net, true, false, 1, None)?;
    let held: Vec<Shape> = contacts.iter().chain(&stack).cloned().collect();
    sized.extend(alone(tech, device, "butted tap", &held));
    shapes.extend(contacts.iter().cloned());
    shapes.extend(stack.iter().cloned());
    for layer in &d.straps {
        let pads: Vec<Rect> = stack
            .iter()
            .chain(region)
            .filter(|s| &s.layer == layer)
            .map(|s| s.rect)
            .collect();
        let joined = Rect::checked(
            fewest(pads.iter().map(|r| r.x0))?,
            most(pads.iter().map(|r| r.y0))?,
            most(pads.iter().map(|r| r.x1))?,
            fewest(pads.iter().map(|r| r.y1))?,
        )?;
        shapes.push(Shape::new(layer, joined, net));
    }
    let tap = if left {
        Rect::checked(minus(edge, butt.tap)?, 0, edge, width)?
    } else {
        Rect::checked(edge, 0, plus(edge, butt.tap)?, width)?
    };
    shapes.push(Shape::new("tap", tap, net));
    Ok(tap)
}

/// What a row asks besides its groups (`mos_row`'s arguments).
#[derive(Clone, Debug, Default)]
pub struct RowOptions {
    /// "shared" or "gap" for the left half of a symmetric row.
    pub axis: Option<String>,
    pub join: bool,
    pub clearance: i64,
    pub dummies: i64,
    /// The nets whose heads keep single cuts.
    pub single: Vec<String>,
    /// The heads that keep one cut besides those on the nets of `single`,
    /// each by its gate net and its place among the heads of that net with
    /// a terminal, left to right from 0, as the row draws them: a head that
    /// a statement of single cuts names by its pin
    /// (rows/native/transistor_rows.rs's `named_heads`).
    pub heads: Vec<(String, usize)>,
    /// The marks between the groups, one fewer than the groups, or none.
    pub marks: Vec<String>,
    pub butted: bool,
    /// The groups' unique widths in the order the caller gives them
    /// (ascending from `rows::building::Widths`), which says the first too
    /// narrow for its contacts.
    pub widths: Vec<i64>,
    /// The nets whose sources' and drains' contacts in the row no wire,
    /// rail or strap of the layout takes, whose top straps the row draws at
    /// their layer's least area where their regions hold it
    /// (`untaken_pads`).
    pub untaken: Vec<String>,
    /// The joins between neighbouring groups that it was given, each by the
    /// left one's index among them, whose shared region the row draws
    /// without a contact, its straps or a terminal ([`uncontacted_joins`]
    /// keeps those that share at one width; none where the PDK's
    /// descriptor gives no length for such a region).
    pub uncontacted: Vec<usize>,
    /// Where its heads stand and how long its regions without a contact
    /// are, as the rows placed a mirrored row's over both halves
    /// ([`placed_halves`]); None for a row that places its own.
    pub placed: Option<Placed>,
    /// For a mirrored row with `axis == Some("shared")`, propagate butted-run
    /// classification to the axis-touching diffusion run so both halves agree
    /// on the shared central island.
    pub axis_butted: bool,
    /// For a mirrored row with `axis == Some("shared")`, treat the central
    /// shared-axis region as matched (including `head_spacing` when `!join`
    /// and `sd(...)`) so both halves emit identical central shapes.
    pub axis_matched: bool,
    /// Unified gate-head contact top (`y` coordinate, <= 0) supplied by
    /// mirrored assembly when joining gate heads across `axis == Some("shared")`.
    pub head_contact_top: Option<i64>,
}

/// Reflected geometry of a mirrored half's joined axis gate head, used by
/// `build_halves` to verify that both halves emit identical joined-head shapes.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct JoinedHead {
    pub span_to_axis: i64,
    pub contact_top: i64,
    pub matched: bool,
    pub cuts: i64,
    pub tied: bool,
}

/// Where a row's heads stand and how long its regions drawn without a
/// contact are ([`placed_halves`]): by join, as `RowOptions::uncontacted`
/// numbers them, its region's length; and by head, left to right, its
/// offset from the centre of its run of gates, 0 for a head beyond them.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Placed {
    pub lengths: Vec<(usize, i64)>,
    pub offsets: Vec<i64>,
}

/// A head per run of groups: its gate net, its x span, its end where only
/// dummies', whether a matched group's, and how far it stands off the
/// centre of its run of gates.
#[derive(Clone, Debug)]
struct Head {
    net: String,
    x0: i64,
    x1: i64,
    end: Option<usize>,
    matched: bool,
    offset: i64,
}

/// The tuple per group that mos.py's `heads` kept.
#[derive(Clone, Debug)]
struct GroupHead {
    net: String,
    x0: i64,
    x1: i64,
    joined: bool,
    end: Option<usize>,
    matched: bool,
}

/// Python's repr of a tuple of strs.
fn tuple_repr(items: &[String]) -> String {
    match items {
        [one] => format!("({},)", tech::quoted(one)),
        _ => format!(
            "({})",
            items
                .iter()
                .map(|item| tech::quoted(item))
                .collect::<Vec<_>>()
                .join(", ")
        ),
    }
}

/// A row of `groups`, left to right, starting at x = 0, `options.marks` the
/// marks between them (`MARKS`, as [`shares`] reads them), one fewer than the
/// groups, or none, which is no mark anywhere.
///
/// If `options.axis` is given, the row is the left half of a symmetric row
/// whose right half the caller mirrors: `axis` is "shared" if the last region
/// continues across the axis (it is drawn whole, centred on the row's right
/// end), or "gap" if the diffusion ends before it (half the space between
/// diffusion is left after it). With "shared", `options.join` says that the
/// last group's gate net is its own mirror image, so its head reaches the axis
/// and joins its image's; otherwise the region is long enough to keep the heads
/// apart. With "gap", the straps nearest the axis are at least
/// `options.clearance` from it, so that their mirror images' tracks can share
/// an index.
///
/// `options.dummies` dummy fingers ([`dummy`]) stand at the row's left end, and
/// at its right end unless it is half a symmetric row, whose right end is the
/// axis: each end's share the end group's region there, on net E, as a
/// neighbouring group would, their head is their own unless the end group's
/// gate is on the bulk, and their sources and drains are on E. The regions that
/// are only the dummies' get no terminal: a strap on "m1" across the tops of
/// their pads joins them to the shared region's, which routing joins to E. A
/// dummy head of its own is tied where it is if E is the bulk, so that the
/// dummies need nothing routed: "m1" from its pad to the outermost region's,
/// round the row's end below the diffusion. Otherwise its gate is a terminal on
/// the bulk, which routing joins to the bulk's rail or track as any gate. The
/// row reports each end's dummies (`Row.dummies`), and not among its `fingers`.
///
/// If `options.butted`, a tap of the other implant on the row's bulk butts each
/// outer end of its diffusion whose region is on the bulk, a source tied to its
/// body, of the left end, and the right end unless it is half a symmetric row:
/// as tall as the end region and abutting it, its column of contacts and the
/// region's each the PDK's space from the butting edge, the region at least as
/// long as the PDK's space from its gate to the edge, and its column at least
/// as far from the gate as the group's own end would stand it, and their
/// straps joined
/// ([`butt`], `MosRules.butted`); and every contact on a run of diffusion that
/// a tap butts within it by the PDK's figure ([`butted_dimensions`]), the row's
/// other runs as they were. A row none of whose outer ends is on the bulk is a
/// `Error::Mos`, Python's MosError. The row reports the taps (`Row.butts`)
/// apart from its diffusion (`Row.active`).
///
/// The shared regions of `options.uncontacted`'s joins that
/// [`uncontacted_joins`] keeps are drawn without a contact, straps or
/// terminal, their diffusion of the net between their groups, as long as
/// the descriptor's `source_drain.uncontacted_nm` or as the heads beside
/// them need, its heads placed as one problem over the row ([`heads`]):
/// where `options.placed` gives where, as a mirrored row's halves are, else
/// placed here, which a half of a mirrored row isn't (an `Error::Mos`). A
/// row of no such region places every head centred on its run of gates.
pub fn mos_row(
    tech: &Tech,
    least: LeastRows,
    groups: &[Group],
    options: &RowOptions,
) -> Result<Row> {
    let joins = uncontacted_joins(tech, groups, &options.marks, &options.uncontacted)?;
    if joins.is_empty() {
        return Ok(drawn(tech, least, groups, options, &[], None)?.0);
    }
    let placed = match &options.placed {
        Some(placed) => placed.clone(),
        None if options.axis.is_some() => {
            return Err(Error::Mos(
                "a mirrored row's heads beside its regions without a contact are placed over \
                 both halves (`placed_halves`)"
                    .to_string(),
            ));
        }
        None => {
            let sketch = sketched(tech, least, groups, options, &joins)?;
            let mut found = placed_sketches(tech, least, &[&sketch], &joins)?;
            found.remove(0)
        }
    };
    Ok(drawn(tech, least, groups, options, &joins, Some(&placed))?.0)
}

/// Of `joins`, the joins between neighbouring `groups`, each by the left
/// one's index, between which `marks` (`MARKS`, none for no mark anywhere)
/// leave them sharing diffusion at one width, neither a dummy group, and
/// not marked KEEP: those whose region a row draws without a contact,
/// sorted, each once; none where the PDK's descriptor gives no length for
/// such a region (`uncontacted_nm`), so that a row of a descriptor without
/// it draws every region contacted. A region that the groups step between
/// two widths keeps its contact, a geometry of its own, as does one that a
/// dummy shares or that a KEEP marks; a join that no two groups make is an
/// `Error::Mos`.
pub fn uncontacted_joins(
    tech: &Tech,
    groups: &[Group],
    marks: &[String],
    joins: &[usize],
) -> Result<Vec<usize>> {
    if joins.is_empty() || tech.uncontacted_nm() <= 0 {
        return Ok(Vec::new());
    }
    let mut found: Vec<usize> = Vec::new();
    for &join in joins {
        let (Some(a), Some(b)) = (groups.get(join), groups.get(join + 1)) else {
            return Err(Error::Mos(format!(
                "a row of {} groups has no join {join} to draw without a contact",
                groups.len()
            )));
        };
        let mark = marks.get(join).map_or("", String::as_str);
        let alike = a.width == b.width && !a.dummy && !b.dummy && mark != KEEP;
        if alike && shares(a, b, mark)? && !found.contains(&join) {
            found.push(join);
        }
    }
    found.sort_unstable();
    Ok(found)
}

/// The row drawn as [`mos_row`] draws it, its regions of `joins` without a
/// contact and its heads where `placed` says, or every region contacted
/// and every head centred where `joins` are none; and what [`heads`]
/// reads of it, its sketch.
fn drawn(
    tech: &Tech,
    least: LeastRows,
    groups: &[Group],
    options: &RowOptions,
    joins: &[usize],
    placed: Option<&Placed>,
) -> Result<(Row, Sketch)> {
    if groups.is_empty() {
        return Err(Error::Mos("a row needs transistors".to_string()));
    }
    let axis = options.axis.as_deref();
    let mut between: Vec<String> = if options.marks.is_empty() {
        vec![String::new(); groups.len() - 1]
    } else {
        options.marks.clone()
    };
    if between.len() != groups.len() - 1 || between.iter().any(|m| !MARKS.contains(&m.as_str())) {
        let marks: Vec<String> = MARKS.iter().map(|m| m.to_string()).collect();
        return Err(Error::Mos(format!(
            "a row of {} groups has {} marks between them, each one of {}, not {}",
            groups.len(),
            groups.len() - 1,
            tuple_repr(&marks),
            tuple_repr(&options.marks)
        )));
    }
    for ((a, b), mark) in groups.iter().zip(&groups[1..]).zip(&between) {
        if sharing(mark) && a.last()? != b.first()? {
            return Err(Error::Mos(format!(
                "{} and {} are marked to share diffusion, but their facing ends are on {} and {}",
                a.device,
                b.device,
                a.last()?,
                b.first()?
            )));
        }
    }
    let device_class = groups[0].device_class.clone();
    if let Some(other) = groups.iter().find(|g| g.device_class != device_class) {
        return Err(Error::Mos(format!(
            "a row's transistors must all be of one class: {} is {} and {} is {}; give each \
             class a row of its own",
            groups[0].device, device_class, other.device, other.device_class
        )));
    }
    let mut groups: Vec<Group> = groups.to_vec();
    let holds_matched = tech.holds_matched_cuts()?;
    if groups.iter().any(|g| g.matched) && !holds_matched {
        // The PDK holds a matched transistor's cuts to nothing more: they are
        // drawn as any other's.
        for group in &mut groups {
            group.matched = false;
        }
    }
    let given = groups.len();
    // Each group's index among those given, or None for one made here.
    let mut origins: Vec<Option<usize>> = (0..given).map(Some).collect();
    if options.dummies != 0 {
        let lead_net = groups[0].first()?.to_string();
        let trail_net = groups[given - 1].last()?.to_string();
        let lead = dummy(&groups[0], &lead_net, options.dummies);
        let trail = dummy(&groups[given - 1], &trail_net, options.dummies);
        groups.insert(0, lead);
        origins.insert(0, None);
        between.insert(0, String::new());
        if axis.is_none() {
            groups.push(trail);
            origins.push(None);
            between.push(String::new());
        }
    }
    let groups = groups;
    let between = between;
    let count = groups.len();
    let polarity = groups[0].polarity;
    if groups.iter().any(|g| g.polarity != polarity) {
        let devices: Vec<&str> = groups.iter().map(|g| g.device.as_str()).collect();
        return Err(Error::Mos(format!(
            "a row's transistors must all be NMOS or all PMOS: {}",
            devices.join(", ")
        )));
    }
    let length = fewest(groups.iter().map(|g| g.length))?;
    let d = dimensions(tech, least, length)?;
    let min_diff = tech.width("diff")?;
    if let Some(&narrow) = options.widths.iter().find(|&&w| w < min_diff) {
        return Err(Error::Mos(format!(
            "fingers {narrow} nm wide are narrower than minimum diffusion width on {} (at least {min_diff} nm)",
            tech.name()
        )));
    }
    if let Some(narrow) = groups.iter().find(|g| g.width < min_diff) {
        return Err(Error::Mos(format!(
            "fingers {} nm wide are narrower than minimum diffusion width on {} (at least {min_diff} nm)",
            narrow.width,
            tech.name()
        )));
    }
    let axis_matched_override = axis == Some("shared") && options.axis_matched && holds_matched;
    // The straps of a matched group's regions and heads, and the regions
    // between gates of a row with one.
    let any_matched = groups.iter().any(|g| g.matched) || axis_matched_override;
    let m = if any_matched {
        matched_dimensions(tech, least, &d, length)?
    } else {
        d.clone()
    };

    let bulk = groups[0].b.clone();
    // Each group's run of diffusion, and whether a tap butts it: the first
    // run where the left end is on the bulk, the last where the right end
    // is, but at an axis.
    let (runs, mut butted_runs, _, _) =
        diffusion_runs(&groups, &between, options.butted, axis.is_some())?;
    if options.butted && axis == Some("shared") && options.axis_butted {
        butted_runs.insert(runs[count - 1]);
    }
    let butted_limits = if options.butted {
        Some(butted_width_limits(tech)?)
    } else {
        None
    };
    let ordinary_pad_h = contact_column_width(d.contact, d.diff_ends)?;
    let tap_pad_h = region_pad_height(ordinary_pad_h, butted_limits.as_ref(), true, true);
    let bd = if options.butted {
        butted_dimensions(tech, &d)?
    } else {
        d.clone()
    };
    let bm = if options.butted {
        butted_dimensions(tech, &m)?
    } else {
        m.clone()
    };
    // The pre-flare dimensions of a group's regions, `index`'s among the
    // groups: a matched group's straps where `matched`, and in a run of
    // diffusion that a tap butts every contact within it by the PDK's figure.
    let dims = |matched: bool, index: Option<usize>| -> &Dimensions {
        let butted = index.is_some_and(|i| butted_runs.contains(&runs[i]));
        match (butted, matched) {
            (true, true) => &bm,
            (true, false) => &bd,
            (false, true) => &m,
            (false, false) => &d,
        }
    };
    let run_pad_h: Vec<i64> = (0..count)
        .map(|i| {
            region_pad_height(
                ordinary_pad_h,
                butted_limits.as_ref(),
                butted_runs.contains(&runs[i]),
                false,
            )
        })
        .collect();
    let eff_dims: Vec<Dimensions> = (0..count)
        .map(|i| {
            effective_dimensions(
                tech,
                least,
                dims(groups[i].matched, Some(i)),
                groups[i].width,
                run_pad_h[i],
            )
        })
        .collect::<Result<_>>()?;
    let neck = tech.drawn_space("poly", Some("diff"), least)?;

    let mut butt_found: Option<Butt> = None;
    if options.butted {
        butt_found = Some(butt(tech, least, &bd)?);
    }
    // A butted end region holds its contacts' column at least as far from
    // its gate as the group's own end would, a matched group's as far as its
    // straps' pads need to keep their space across the gate from the next
    // region's (`matched_dimensions`' `end`), as the tap's own figures don't.
    let butt_matched: Option<Butt> = match butt_found {
        Some(b) => Some(Butt {
            region: b.region.max(tech.snap_up(b.space + m.end - m.diff_sides)?),
            ..b
        }),
        None => None,
    };
    let butt_of = |matched: bool| -> Option<Butt> {
        if matched {
            butt_matched
        } else {
            butt_found.map(|b| Butt {
                region: b.region.max(d.end - d.diff_sides + b.space),
                ..b
            })
        }
    };
    let butt_for = |matched: bool, index: usize, width: i64| -> Result<Option<Butt>> {
        let Some(mut b) = butt_of(matched) else {
            return Ok(None);
        };
        if width < tap_pad_h {
            let d_end = dims(matched, Some(index));
            let g_to_c = d_end.contact_to_gate.max(plus(neck, d_end.diff_sides)?);
            b.region = b
                .region
                .max(tech.snap_up(plus(plus(g_to_c, d_end.contact)?, b.space)?)?);
        }
        Ok(Some(b))
    };
    if butt_found.is_some() {
        check_butted_ends(&groups, 0, axis.is_some())?;
    }
    let mut butts: Vec<Rect> = Vec::new();

    let mut shapes: Vec<Shape> = Vec::new();
    let mut terminals: Vec<Terminal> = Vec::new();
    let mut sized: Vec<Sized> = Vec::new();
    let mut channels: Vec<Unit> = Vec::new();
    let mut fingers: Vec<(String, i64)> = Vec::new();
    let mut row_dummies: Vec<Dummy> = Vec::new();
    let endcap = tech.extension("poly", "diff")?;
    let poly_contact = tech.enclosure("poly", "contact")?;
    // The join after each group, by the given groups' numbering, where both
    // it and the next are given.
    let given_join = |index: usize| -> Option<usize> {
        match (origins[index], origins.get(index + 1).copied().flatten()) {
            (Some(a), Some(b)) if b == a + 1 => Some(a),
            _ => None,
        }
    };
    // Collect actually flared regions `(pad_h, is_butted_run, region_matched)`
    // so `head_contact_top` checks vertical clearance against every flared
    // contact stack without moving any straight row.
    let mut flared_keys: Vec<(i64, bool, bool)> = Vec::new();
    let mut note_flared = |pad_h: i64, is_butted: bool, is_matched: bool| {
        let key = (pad_h, is_butted, is_matched);
        if !flared_keys.contains(&key) {
            flared_keys.push(key);
        }
    };
    for (index, group) in groups.iter().enumerate() {
        let is_butted = butted_runs.contains(&runs[index]);
        let sharing_prev = if index > 0 {
            shares(&groups[index - 1], group, &between[index - 1])?
        } else {
            false
        };
        if !sharing_prev {
            let outer = butt_found.is_some() && index == 0 && group.first()? == bulk;
            let pad_h = region_pad_height(ordinary_pad_h, butted_limits.as_ref(), is_butted, outer);
            if group.width < pad_h {
                note_flared(pad_h, is_butted, group.matched);
            }
        }
        if group.fingers > 1 && group.width < run_pad_h[index] {
            note_flared(run_pad_h[index], is_butted, group.matched);
        }
        let following = groups.get(index + 1);
        let shared_next = match following {
            Some(following) => shares(group, following, &between[index])?,
            None => false,
        };
        let without = if shared_next {
            given_join(index).filter(|join| joins.contains(join))
        } else {
            None
        };
        if without.is_some() {
            // Bare uncontacted joins do not flare.
        } else if let (true, Some(following)) = (shared_next, following) {
            let region_matched = group.matched || following.matched;
            let pad_h = run_pad_h[index];
            if group.width.max(following.width) < pad_h {
                note_flared(pad_h, is_butted, region_matched);
            }
        } else if axis == Some("shared") && following.is_none() {
            let axis_matched = group.matched || axis_matched_override;
            let pad_h = run_pad_h[index];
            if group.width < pad_h {
                note_flared(pad_h, is_butted, axis_matched);
            }
        } else {
            let outer = butt_found.is_some()
                && following.is_none()
                && axis.is_none()
                && group.last()? == bulk;
            let pad_h = region_pad_height(ordinary_pad_h, butted_limits.as_ref(), is_butted, outer);
            if group.width < pad_h {
                note_flared(pad_h, is_butted, group.matched);
            }
        }
    }
    let flared_samples: Vec<(i64, &Dimensions, bool)> = flared_keys
        .into_iter()
        .map(|(pad_h, is_butted, is_matched)| {
            let region_dims = match (is_butted, is_matched) {
                (true, true) => &bm,
                (true, false) => &bd,
                (false, true) => &m,
                (false, false) => &d,
            };
            (pad_h, region_dims, is_matched)
        })
        .collect();
    let head_contact_top = match options.head_contact_top {
        Some(top) => top,
        None => head_contact_top(
            tech,
            least,
            &d,
            &options.widths,
            if any_matched { Some(&m) } else { None },
            &flared_samples,
            options.butted,
        )?,
    };
    let head_top = plus(head_contact_top, poly_contact.sides)?;
    let head_bottom = minus(minus(head_contact_top, d.contact)?, poly_contact.sides)?
        .min(tech.snap_down(minus(head_top, tech.width("poly")?)?)?);
    let mut heads: Vec<GroupHead> = Vec::new();
    // By end, in the order first reached: the "m1" pads of the regions that
    // are only the dummies', left to right, and of the region they share
    // with the end group; and the terminals of the former, by index, which
    // are dropped.
    let mut own: Vec<(usize, Vec<Rect>)> = Vec::new();
    let mut shared: Vec<(usize, Rect)> = Vec::new();
    let mut dropped: BTreeSet<usize> = BTreeSet::new();
    fn own_of(own: &mut Vec<(usize, Vec<Rect>)>, end: usize) -> &mut Vec<Rect> {
        let index = match own.iter().position(|(e, _)| *e == end) {
            Some(index) => index,
            None => {
                own.push((end, Vec::new()));
                own.len() - 1
            }
        };
        &mut own[index].1
    }
    fn set_shared(shared: &mut Vec<(usize, Rect)>, end: usize, pad: Rect) {
        match shared.iter_mut().find(|(e, _)| *e == end) {
            Some((_, p)) => *p = pad,
            None => shared.push((end, pad)),
        }
    }
    let end_of = |index: usize| usize::from(index != 0);

    let mut x: i64 = 0;
    let mut diff_start: i64 = 0;
    let mut active_regions: Vec<Rect> = Vec::new();
    let mut active_bounds: Vec<Rect> = Vec::new();
    let mut explicit_diff: Vec<Shape> = Vec::new();
    let mut flared_boxes: std::collections::HashMap<usize, Rect> = std::collections::HashMap::new();
    // Regions drawn without a contact, each its x span and net.
    let mut bare: Vec<(i64, i64, String)> = Vec::new();
    for (index, group) in groups.iter().enumerate() {
        let previous = if index > 0 {
            Some(&groups[index - 1])
        } else {
            None
        };
        let sharing = match previous {
            Some(previous) => shares(previous, group, &between[index - 1])?,
            None => false,
        };
        if !sharing {
            if let Some(previous) = previous {
                if diff_start < x {
                    let strip = Rect::checked(diff_start, 0, x, previous.width)?;
                    active_regions.push(strip);
                    active_bounds.push(strip);
                }
                x = plus(
                    x,
                    apart(
                        tech,
                        least,
                        &d,
                        &eff_dims[index - 1],
                        previous,
                        &eff_dims[index],
                        group,
                    )?,
                )?;
            }
            let outer = match butt_found {
                Some(_) => index == 0 && group.first()? == bulk,
                None => false,
            };
            let is_butted = butted_runs.contains(&runs[index]);
            let pad_h = region_pad_height(ordinary_pad_h, butted_limits.as_ref(), is_butted, outer);
            let flared = group.width < pad_h;
            let butt = if outer {
                butt_for(group.matched, index, group.width)?
            } else {
                None
            };
            if let Some(butt) = butt {
                x = plus(x, butt.tap)?;
            }
            diff_start = x;
            // The left end region.
            let column = match butt {
                Some(butt) => plus(plus(x, butt.space)?, floor(d.contact, 2)?)?,
                None => plus(plus(x, eff_dims[index].diff_sides)?, floor(d.contact, 2)?)?,
            };
            let contact_h = if flared { pad_h } else { group.width };
            let first = shapes.len();
            sd(
                tech,
                &mut shapes,
                &mut terminals,
                &mut sized,
                group.owner(0)?,
                dims(group.matched, Some(index)),
                column,
                contact_h,
                group.first()?,
                group.matched,
            )?;
            if let Some(butt) = butt {
                let region: Vec<Shape> = shapes[first..].to_vec();
                let tap = butted_tap(
                    tech,
                    &mut shapes,
                    &mut sized,
                    &group.device,
                    &d,
                    &butt,
                    x,
                    true,
                    contact_h,
                    &bulk,
                    &region,
                )?;
                butts.push(tap);
            }
            if group.dummy {
                own_of(&mut own, end_of(index)).push(terminals[terminals.len() - 1].strap);
                dropped.insert(terminals.len() - 1);
            }
            let region_len = match butt {
                Some(butt) => butt.region,
                None => eff_dims[index].end,
            };
            let region_x1 = plus(x, region_len)?;
            if flared {
                let base = Rect::checked(x, 0, region_x1, group.width)?;
                let pad = Rect::checked(x, 0, minus(region_x1, neck)?, pad_h)?;
                explicit_diff.push(Shape::new("diff", base, group.first()?));
                explicit_diff.push(Shape::new("diff", pad, group.first()?));
                active_bounds.push(base);
                active_bounds.push(pad);
                flared_boxes.insert(terminals.len() - 1, Rect::checked(x, 0, region_x1, pad_h)?);
                diff_start = region_x1;
            }
            x = region_x1;
        }
        let group_x0 = x;
        for finger in 0..group.fingers {
            // A gate's length is a declaration's or a recorded cell's, which
            // may be any: past 64 bits, refused (commit 3824282e1).
            let gx = x;
            let gate_x1 = plus(gx, group.length)?;
            shapes.push(Shape::new(
                "poly",
                Rect::checked(gx, head_bottom, gate_x1, plus(group.width, endcap)?)?,
                &group.g,
            ));
            let channel = Rect::checked(gx, 0, gate_x1, group.width)?;
            shapes.push(Shape::new("diff", channel, ""));
            // Recorded with its group's device, a dummy group's of none,
            // whether made at an end or given, as a dummy is the cell's
            // (`Geometry.dummies`), named only at `finish`.
            let device = if group.dummy { "" } else { &group.device };
            channels.push(Unit::new(device, channel));
            x = gate_x1;
            let net = group.region(finger + 1)?;
            let last = finger == group.fingers - 1;
            let following = groups.get(index + 1);
            let shared_next = match following {
                Some(following) if last => shares(group, following, &between[index])?,
                _ => false,
            };
            let without = if last && shared_next {
                given_join(index).filter(|join| joins.contains(join))
            } else {
                None
            };
            if let Some(join) = without {
                // A region without a contact: the diffusion between the
                // gates alone, as long as the placement of its heads says.
                let length = placed
                    .and_then(|p| p.lengths.iter().find(|(j, _)| *j == join))
                    .map(|(_, length)| *length)
                    .ok_or_else(|| {
                        Error::Mos(format!(
                            "the region of join {join} is drawn without a contact, but its \
                             heads' placement gives it no length"
                        ))
                    })?;
                bare.push((x, plus(x, length)?, net.to_string()));
                x = plus(x, length)?;
            } else if !last || shared_next {
                // A region between gates is as long as a matched strap
                // needs where it is a matched group's, and as an unmatched
                // one's elsewhere, an unmatched group's in the row too.
                let region_matched =
                    group.matched || (shared_next && following.is_some_and(|f| f.matched));
                let base_region_dims = dims(region_matched, Some(index));
                let pad_h = run_pad_h[index];
                // A region that two groups share is the one's whose width
                // sets its column, the wider's (`height`), as widening the
                // other alone adds no cut; of a dummy of no device and a
                // device, the device's; of two as wide, the left's.
                let owner = match following {
                    Some(following)
                        if shared_next
                            && (group.device.is_empty()
                                || (!following.device.is_empty()
                                    && following.width > group.width)) =>
                    {
                        following.owner(0)?
                    }
                    _ => group.owner(finger + 1)?,
                };
                let spacing;
                if let (true, Some(following)) = (shared_next, following)
                    && following.width != group.width
                {
                    if diff_start < x {
                        let strip = Rect::checked(diff_start, 0, x, group.width)?;
                        active_regions.push(strip);
                        active_bounds.push(strip);
                    }
                    let w_min = group.width.min(following.width);
                    let w_max = group.width.max(following.width);
                    let head_sp = head_spacing(
                        tech,
                        least,
                        &d,
                        &eff_dims[index],
                        group,
                        Some((&eff_dims[index + 1], following)),
                        base_region_dims.shared,
                    )?;
                    if w_max >= pad_h {
                        // Case A: wider side holds the contact column using
                        // exact `stepped(...)` geometry.
                        let (step_spacing, column, pieces) = stepped(
                            tech,
                            least,
                            base_region_dims,
                            x,
                            head_sp,
                            group.width,
                            following.width,
                        )?;
                        spacing = step_spacing;
                        let first_sd = shapes.len();
                        sd(
                            tech,
                            &mut shapes,
                            &mut terminals,
                            &mut sized,
                            owner,
                            base_region_dims,
                            column,
                            w_max,
                            net,
                            region_matched,
                        )?;
                        let narrow_misses = !shapes[first_sd..]
                            .iter()
                            .any(|s| s.layer == "contact" && pieces[1].overlaps(&s.rect));
                        if w_min < pad_h || narrow_misses {
                            for piece in pieces {
                                explicit_diff.push(Shape::new("diff", piece, net));
                                active_bounds.push(piece);
                            }
                        } else {
                            active_regions.extend(pieces.iter().copied());
                            active_bounds.extend(pieces);
                        }
                        diff_start = plus(x, spacing)?;
                    } else {
                        // Case B: both sides narrower than `pad_h` flare into a
                        // centered pad preserving step reach and neck clearance.
                        let eff_region =
                            effective_dimensions(tech, least, base_region_dims, w_max, pad_h)?;
                        let even = times(2, tech.grid())?;
                        let step_len = times(
                            ceil(
                                plus(tech.relaxed_step_end(base_region_dims.end, least)?, neck)?,
                                even,
                            )?,
                            even,
                        )?;
                        spacing = head_sp.max(eff_region.shared).max(step_len);
                        let column = plus(x, floor(spacing, 2)?)?;
                        sd(
                            tech,
                            &mut shapes,
                            &mut terminals,
                            &mut sized,
                            owner,
                            base_region_dims,
                            column,
                            pad_h,
                            net,
                            region_matched,
                        )?;
                        let x1 = plus(x, spacing)?;
                        let base = Rect::checked(x, 0, x1, w_min)?;
                        let wide_step = if group.width > following.width {
                            Rect::checked(x, 0, minus(x1, neck)?, w_max)?
                        } else {
                            Rect::checked(plus(x, neck)?, 0, x1, w_max)?
                        };
                        let pad = Rect::checked(plus(x, neck)?, 0, minus(x1, neck)?, pad_h)?;
                        for piece in [base, wide_step, pad] {
                            explicit_diff.push(Shape::new("diff", piece, net));
                            active_bounds.push(piece);
                        }
                        flared_boxes.insert(terminals.len() - 1, Rect::checked(x, 0, x1, pad_h)?);
                        diff_start = x1;
                    }
                } else {
                    let eff_region =
                        effective_dimensions(tech, least, base_region_dims, group.width, pad_h)?;
                    let mut sp = eff_region.shared;
                    if let (true, Some(following)) = (shared_next, following) {
                        sp = head_spacing(
                            tech,
                            least,
                            &d,
                            &eff_dims[index],
                            group,
                            Some((&eff_dims[index + 1], following)),
                            sp,
                        )?;
                    }
                    spacing = sp;
                    let column = plus(x, floor(spacing, 2)?)?;
                    let flared = group.width < pad_h;
                    let contact_h = if flared { pad_h } else { group.width };
                    sd(
                        tech,
                        &mut shapes,
                        &mut terminals,
                        &mut sized,
                        owner,
                        base_region_dims,
                        column,
                        contact_h,
                        net,
                        region_matched,
                    )?;
                    if flared {
                        if diff_start < x {
                            let strip = Rect::checked(diff_start, 0, x, group.width)?;
                            active_regions.push(strip);
                            active_bounds.push(strip);
                        }
                        let x1 = plus(x, spacing)?;
                        let base = Rect::checked(x, 0, x1, group.width)?;
                        let pad = Rect::checked(plus(x, neck)?, 0, minus(x1, neck)?, pad_h)?;
                        explicit_diff.push(Shape::new("diff", base, net));
                        explicit_diff.push(Shape::new("diff", pad, net));
                        active_bounds.push(base);
                        active_bounds.push(pad);
                        flared_boxes.insert(terminals.len() - 1, Rect::checked(x, 0, x1, pad_h)?);
                        diff_start = x1;
                    }
                }
                let pad = terminals[terminals.len() - 1].strap;
                let into = if shared_next { following } else { None };
                if group.dummy && into.is_none_or(|i| i.dummy) {
                    own_of(&mut own, end_of(index)).push(pad);
                    dropped.insert(terminals.len() - 1);
                } else if group.dummy {
                    set_shared(&mut shared, end_of(index), pad);
                } else if into.is_some_and(|i| i.dummy) {
                    set_shared(&mut shared, 1, pad);
                }
                x = plus(x, spacing)?;
            } else if axis == Some("shared") && following.is_none() {
                // Continues across the axis: the region is centred on the
                // row's right end, and drawn whole.
                let axis_matched = group.matched || axis_matched_override;
                let base_axis_dims = dims(axis_matched, Some(index));
                let pad_h = run_pad_h[index];
                let eff_axis_dims =
                    effective_dimensions(tech, least, base_axis_dims, group.width, pad_h)?;
                let mut axis_region = eff_axis_dims.shared;
                if !options.join {
                    let mut axis_group = group.clone();
                    axis_group.matched = axis_matched;
                    axis_region = head_spacing(
                        tech,
                        least,
                        &d,
                        &eff_axis_dims,
                        &axis_group,
                        None,
                        axis_region,
                    )?;
                }
                let half_axis = floor(axis_region, 2)?;
                let column = plus(x, half_axis)?;
                let flared = group.width < pad_h;
                let contact_h = if flared { pad_h } else { group.width };
                sd(
                    tech,
                    &mut shapes,
                    &mut terminals,
                    &mut sized,
                    group.owner(finger + 1)?,
                    base_axis_dims,
                    column,
                    contact_h,
                    net,
                    axis_matched,
                )?;
                if flared {
                    if diff_start < x {
                        let strip = Rect::checked(diff_start, 0, x, group.width)?;
                        active_regions.push(strip);
                        active_bounds.push(strip);
                    }
                    let x1 = plus(x, axis_region)?;
                    let base = Rect::checked(x, 0, x1, group.width)?;
                    let pad = Rect::checked(plus(x, neck)?, 0, minus(x1, neck)?, pad_h)?;
                    explicit_diff.push(Shape::new("diff", base, net));
                    explicit_diff.push(Shape::new("diff", pad, net));
                    active_bounds.push(base);
                    active_bounds.push(pad);
                    flared_boxes.insert(terminals.len() - 1, Rect::checked(x, 0, x1, pad_h)?);
                    diff_start = x1;
                }
                x = plus(x, half_axis)?;
            } else {
                let outer =
                    butt_found.is_some() && following.is_none() && axis.is_none() && net == bulk;
                let is_butted = butted_runs.contains(&runs[index]);
                let pad_h =
                    region_pad_height(ordinary_pad_h, butted_limits.as_ref(), is_butted, outer);
                let flared = group.width < pad_h;
                let butt = if outer {
                    butt_for(group.matched, index, group.width)?
                } else {
                    None
                };
                let region_len = match butt {
                    Some(butt) => butt.region,
                    None => eff_dims[index].end,
                };
                let region_x1 = plus(x, region_len)?;
                let column = match butt {
                    Some(butt) => minus(minus(region_x1, butt.space)?, floor(d.contact, 2)?)?,
                    None => minus(
                        minus(region_x1, eff_dims[index].diff_sides)?,
                        floor(d.contact, 2)?,
                    )?,
                };
                let contact_h = if flared { pad_h } else { group.width };
                let first = shapes.len();
                sd(
                    tech,
                    &mut shapes,
                    &mut terminals,
                    &mut sized,
                    group.owner(finger + 1)?,
                    dims(group.matched, Some(index)),
                    column,
                    contact_h,
                    net,
                    group.matched,
                )?;
                if group.dummy {
                    own_of(&mut own, end_of(index)).push(terminals[terminals.len() - 1].strap);
                    dropped.insert(terminals.len() - 1);
                }
                if let Some(butt) = butt {
                    let region: Vec<Shape> = shapes[first..].to_vec();
                    let tap = butted_tap(
                        tech,
                        &mut shapes,
                        &mut sized,
                        &group.device,
                        &d,
                        &butt,
                        region_x1,
                        false,
                        contact_h,
                        &bulk,
                        &region,
                    )?;
                    butts.push(tap);
                }
                if flared {
                    if diff_start < x {
                        let strip = Rect::checked(diff_start, 0, x, group.width)?;
                        active_regions.push(strip);
                        active_bounds.push(strip);
                    }
                    let base = Rect::checked(x, 0, region_x1, group.width)?;
                    let pad = Rect::checked(plus(x, neck)?, 0, region_x1, pad_h)?;
                    explicit_diff.push(Shape::new("diff", base, net));
                    explicit_diff.push(Shape::new("diff", pad, net));
                    active_bounds.push(base);
                    active_bounds.push(pad);
                    flared_boxes
                        .insert(terminals.len() - 1, Rect::checked(x, 0, region_x1, pad_h)?);
                    diff_start = region_x1;
                }
                x = region_x1;
            }
        }
        let end = if group.dummy {
            Some(end_of(index))
        } else {
            None
        };
        heads.push(GroupHead {
            net: group.g.clone(),
            x0: group_x0,
            x1: plus(group_x0, span(group, &eff_dims[index])?)?,
            joined: sharing,
            end,
            matched: group.matched,
        });
        if group.dummy {
            row_dummies.push(match origins[index] {
                Some(given) => Dummy::Given(given),
                None => Dummy::Made(group.clone()),
            });
        } else {
            let drawn = crate::get(&fingers, &group.device).copied().unwrap_or(0);
            put(&mut fingers, &group.device, drawn + group.fingers);
        }
    }
    let width_last = groups[count - 1].width;
    if axis == Some("shared") {
        let last_head = heads[heads.len() - 1].x1;
        let active_end = minus(times(2, x)?, last_head)?;
        if diff_start < active_end {
            let strip = Rect::checked(diff_start, 0, active_end, width_last)?;
            active_regions.push(strip);
            active_bounds.push(strip);
        }
    } else {
        if diff_start < x {
            let strip = Rect::checked(diff_start, 0, x, width_last)?;
            active_regions.push(strip);
            active_bounds.push(strip);
        }
        if axis == Some("gap") {
            let last = &eff_dims[count - 1];
            let strap = plus(last.diff_sides, floor(d.contact, 2)?)?;
            let mut half = floor(d.gap, 2)?.max(tech.snap_up(minus(options.clearance, strap)?)?);
            // The last region's straps keep half their layers' space from
            // the axis, as their mirror images do.
            for layer in &d.straps {
                half = half.max(tech.snap_up(plus(
                    ceil(tech.drawn_space(layer, None, least)?, 2)?,
                    past(last, layer)?,
                )?)?);
            }
            let head_need = separate_head_spacing(
                tech,
                least,
                &d,
                last,
                &groups[count - 1],
                last,
                &groups[count - 1],
            )?;
            let two_ends = times(2, last.end)?;
            if head_need > two_ends {
                half = half.max(tech.snap_up(ceil(minus(head_need, two_ends)?, 2)?)?);
            }
            x = plus(x, half)?;
        }
    }
    // Shared regions' diffusion between gates, followed by directly-emitted
    // flared / narrow-step diffusion shapes.
    let diffusion = regions_diff(&active_regions, &shapes, &bare)?;
    shapes.extend(diffusion);
    shapes.extend(explicit_diff);
    // The heads: one per run of neighbouring groups on the same gate net,
    // each with its end if it is only dummies'; and the head of each group.
    let mut merged: Vec<Head> = Vec::new();
    let mut head_of: Vec<usize> = Vec::with_capacity(count);
    for head in &heads {
        match merged.last_mut() {
            Some(before) if head.joined && before.net == head.net => {
                before.x1 = head.x1;
                if before.end != head.end {
                    before.end = None;
                }
                before.matched = before.matched || head.matched;
            }
            _ => merged.push(Head {
                net: head.net.clone(),
                x0: head.x0,
                x1: head.x1,
                end: head.end,
                matched: head.matched,
                offset: 0,
            }),
        }
        head_of.push(merged.len() - 1);
    }
    let joined_axis = axis == Some("shared") && options.join;
    if joined_axis {
        // One head across the axis, joining the mirror image's: drawn whole
        // and symmetric about the axis, so that the mirror image draws the
        // same shapes.
        let last = merged.len() - 1;
        merged[last].x1 = minus(times(2, x)?, merged[last].x0)?;
    }
    if let Some(placed) = placed {
        for (head, offset) in merged.iter_mut().zip(&placed.offsets) {
            head.offset = *offset;
        }
    }
    let ends = [&groups[0], &groups[count - 1]];
    let m1_width = d.strap_width("m1")?;
    let mut sketch = Sketch {
        heads: Vec::with_capacity(merged.len()),
        head_of,
        joins: (0..count.saturating_sub(1)).map(given_join).collect(),
        contact_top: head_contact_top,
        m1_width,
        axis: None,
    };
    // Whether each head is one that the row was given to draw with one cut
    // (`RowOptions::heads`), by its place among its net's heads with a
    // terminal: a dummies' head tied to its end region's pad has none.
    let mut named: Vec<bool> = Vec::with_capacity(merged.len());
    let mut counted: Vec<(&str, usize)> = Vec::new();
    for head in &merged {
        let tied = match head.end {
            Some(end) => head.net == ends[end].first()?,
            None => false,
        };
        if tied {
            named.push(false);
            continue;
        }
        let place = match counted.iter_mut().find(|(net, _)| *net == head.net) {
            Some((_, seen)) => {
                *seen += 1;
                *seen - 1
            }
            None => {
                counted.push((&head.net, 1));
                0
            }
        };
        named.push(
            options
                .heads
                .iter()
                .any(|(net, at)| *net == head.net && *at == place),
        );
    }
    let head_cuts = |k: usize, net: &str| -> i64 {
        if named[k] || options.single.iter().any(|n| n == net) {
            1
        } else {
            2
        }
    };
    for (k, head) in merged.iter().enumerate() {
        let tied = match head.end {
            Some(end) => head.net == ends[end].first()?,
            None => false,
        };
        sketch.heads.push(Sketched {
            x0: head.x0,
            x1: head.x1,
            dims: dims(head.matched, None).clone(),
            matched: head.matched,
            cuts: head_cuts(k, &head.net),
            tied,
            fixed: head.matched || (joined_axis && k + 1 == merged.len()),
        });
    }
    if axis.is_some() && !joined_axis {
        sketch.axis = Some(minus(x, merged[merged.len() - 1].x1)?);
    }
    // The dummies' own regions joined to the region they share, across the
    // tops of their pads. Each end's dummies are on the net of their
    // group's regions.
    for (end, pads) in &own {
        let Some((_, joined_pad)) = shared.iter().find(|(e, _)| e == end) else {
            return Err(Error::KeyInt(*end as i64));
        };
        let mut joined: Vec<Rect> = pads.clone();
        joined.push(*joined_pad);
        let top_y = pads[0].y1;
        let bar = Rect::checked(
            fewest(joined.iter().map(|p| p.x0))?,
            minus(top_y, d.strap_width("m1")?)?,
            most(joined.iter().map(|p| p.x1))?,
            top_y,
        )?;
        shapes.push(Shape::new("m1", bar, ends[*end].first()?));
    }
    let mut bottom = head_bottom;
    let mut head_contacts: Vec<Rect> = Vec::new();
    let mut heads_named: Vec<HeadCut> = Vec::new();
    let cut_layers = &tech.pdk().layout.cuts;
    for (k, head) in merged.iter().enumerate() {
        let cuts = head_cuts(k, &head.net);
        let centre = plus(head_centre(tech, head.x0, head.x1)?, head.offset)?;
        let (head_shapes, pad) = draw_head_at(
            tech,
            dims(head.matched, None),
            &head.net,
            (head.x0, head.x1),
            head_contact_top,
            head.matched,
            cuts,
            centre,
        )?;
        head_contacts.extend(
            head_shapes
                .iter()
                .filter(|s| s.layer == "contact")
                .map(|s| s.rect),
        );
        bottom = bottom.min(fewest(head_shapes.iter().map(|s| s.rect.y0))?);
        // A named head's cuts, its contacts' and its stack's up to "m1",
        // which the strap below names; a tied head is never named.
        let own_cuts: Vec<Shape> = if named[k] {
            head_shapes
                .iter()
                .filter(|s| cut_layers.iter().any(|c| c.name == s.layer))
                .cloned()
                .collect()
        } else {
            Vec::new()
        };
        shapes.extend(head_shapes);
        if let Some(end) = head.end
            && head.net == ends[end].first()?
        {
            // Dummies whose regions are on their gates' net, the bulk: the
            // head tied to the outermost region's pad where it is, below
            // the diffusion and round the row's end.
            let pads = own
                .iter()
                .find(|(e, _)| *e == end)
                .map(|(_, pads)| pads.as_slice())
                .unwrap_or(&[]);
            let outer = if end == 0 { pads.first() } else { pads.last() }
                .ok_or_else(|| Error::Index("list index out of range".to_string()))?;
            let down = Rect::checked(outer.x0, pad.y0, outer.x1, outer.y1)?;
            let across = Rect::checked(outer.x0.min(pad.x0), pad.y0, outer.x1.max(pad.x1), pad.y1)?;
            shapes.push(Shape::new("m1", down, &head.net));
            shapes.push(Shape::new("m1", across, &head.net));
            continue;
        }
        let x0 = minus(centre, floor(m1_width, 2)?)?;
        let strap = Rect::checked(x0, bottom, plus(x0, m1_width)?, pad.y1)?;
        heads_named.extend(own_cuts.into_iter().map(|cut| HeadCut { strap, cut }));
        terminals.push(Terminal {
            net: head.net.clone(),
            side: "gate",
            strap,
            matched: head.matched,
        });
    }
    if tech.has("npc") {
        // One cut over all the contacts on poly, which would otherwise be
        // too close together; in half a symmetric row, reaching the axis
        // if it would be too close to its mirror image (npc.2).
        let enclosure = tech.enclosure("npc", "contact")?.sides;
        let mut npc = grown(
            &bounding(head_contacts.iter().copied())?,
            enclosure,
            enclosure,
        )?;
        if axis.is_some() && times(2, minus(x, npc.x1)?)? < tech.space("npc", None)? {
            npc = Rect::checked(npc.x0, npc.y0, npc.x1.max(x), npc.y1)?;
        }
        shapes.push(Shape::new("npc", npc, ""));
    }
    untaken_pads(
        tech,
        least,
        &d,
        &mut shapes,
        &terminals,
        &dropped,
        &options.untaken,
        &flared_boxes,
    )?;
    // S/D straps start at their contacts; they reach the top later.
    let active_box = bounding(active_bounds.iter().copied())?;
    let max_sd_strap_y1 = terminals
        .iter()
        .filter(|t| t.side == "sd")
        .map(|t| t.strap.y1)
        .max()
        .unwrap_or(i64::MIN);
    let top = plus(most(groups.iter().map(|g| g.width))?, endcap)?
        .max(active_box.y1)
        .max(max_sd_strap_y1);
    let mut reaching: Vec<Terminal> = Vec::new();
    for (k, t) in terminals.iter().enumerate() {
        if dropped.contains(&k) {
            continue;
        }
        let strap = if t.side == "sd" {
            Rect::checked(t.strap.x0, t.strap.y0, t.strap.x1, top)?
        } else {
            Rect::checked(t.strap.x0, bottom, t.strap.x1, t.strap.y1)?
        };
        reaching.push(Terminal { strap, ..t.clone() });
    }
    let end = match butts.last() {
        Some(last) if last.x0 == x => last.x1,
        _ => x,
    };
    let row = Row {
        shapes,
        terminals: reaching,
        bottom,
        top,
        active: active_box,
        kind: if polarity == NMOS { "nmos" } else { "pmos" }.to_string(),
        device_class,
        net: String::new(),
        rail: None,
        contact_rows: 1,
        fingers,
        dummies: row_dummies,
        end,
        butts,
        sized,
        heads: heads_named,
        channels,
    };
    Ok((row, sketch))
}

/// A head of a row as [`heads`] reads it ([`Sketch`]): its run of gates'
/// span, the dimensions that it is drawn by, whether matched, its cuts,
/// whether a dummies' head tied to its end region's pad, which has no
/// terminal, and whether it may not move: a matched head, whose straps and
/// surroundings stay alike, or one drawn across a mirrored row's axis.
#[derive(Clone, Debug)]
struct Sketched {
    x0: i64,
    x1: i64,
    dims: Dimensions,
    matched: bool,
    cuts: i64,
    tied: bool,
    fixed: bool,
}

/// What [`heads`] reads of a row as drawn: its heads, left to right; the
/// head of each group, its dummies among them; by join between two groups,
/// its number among the given groups' joins, where both were given; the
/// top of the heads' contacts and the width of a gate's terminal strap;
/// and, of a mirrored row's half whose last head isn't drawn across the
/// axis, how far its last head's run stands from the axis.
#[derive(Clone, Debug)]
struct Sketch {
    heads: Vec<Sketched>,
    head_of: Vec<usize>,
    joins: Vec<Option<usize>>,
    contact_top: i64,
    m1_width: i64,
    axis: Option<i64>,
}

/// The row of `groups` as [`mos_row`] draws it with its regions of `joins`
/// without a contact, each at the descriptor's length on the grid, as every
/// length that [`heads`] gives them is, so that each head stands a whole
/// number of grid steps from where the row draws it at last and reaches
/// there as it does here, and every head centred, sketched for [`heads`].
fn sketched(
    tech: &Tech,
    least: LeastRows,
    groups: &[Group],
    options: &RowOptions,
    joins: &[usize],
) -> Result<Sketch> {
    let figure = tech.snap_up(tech.uncontacted_nm())?;
    let provisional = Placed {
        lengths: joins.iter().map(|&j| (j, figure)).collect(),
        offsets: Vec::new(),
    };
    Ok(drawn(tech, least, groups, options, joins, Some(&provisional))?.1)
}

fn sketch_of(
    tech: &Tech,
    least: LeastRows,
    groups: &[Group],
    options: &RowOptions,
) -> Result<(Row, Sketch)> {
    let joins = uncontacted_joins(tech, groups, &options.marks, &options.uncontacted)?;
    if joins.is_empty() {
        return drawn(tech, least, groups, options, &[], None);
    }
    let figure = tech.snap_up(tech.uncontacted_nm())?;
    let provisional = Placed {
        lengths: joins.iter().map(|&j| (j, figure)).collect(),
        offsets: Vec::new(),
    };
    drawn(tech, least, groups, options, &joins, Some(&provisional))
}

/// The `head_contact_top` coordinate (`<= 0`) computed for `groups` under
/// `options` (ignoring any `options.head_contact_top` override).
pub fn row_head_contact_top(
    tech: &Tech,
    least: LeastRows,
    groups: &[Group],
    options: &RowOptions,
) -> Result<i64> {
    let mut probe = options.clone();
    probe.head_contact_top = None;
    Ok(sketch_of(tech, least, groups, &probe)?.1.contact_top)
}

/// The reflected joined-head geometry of a mirrored half whose `options.axis`
/// is `Some("shared")` and `options.join` is `true`.
pub fn joined_head_spec(
    tech: &Tech,
    least: LeastRows,
    groups: &[Group],
    options: &RowOptions,
) -> Result<JoinedHead> {
    let (row, sketch) = sketch_of(tech, least, groups, options)?;
    let head = sketch
        .heads
        .last()
        .ok_or_else(|| Error::Mos("a row of no head".to_string()))?;
    Ok(JoinedHead {
        span_to_axis: minus(row.end, head.x0)?,
        contact_top: sketch.contact_top,
        matched: head.matched,
        cuts: head.cuts,
        tied: head.tied,
    })
}

/// The joins drawn without a contact in common between a mirrored row's two
/// halves (`uncontacted_joins` kept by both halves).
pub fn shared_uncontacted_joins(
    tech: &Tech,
    left: (&[Group], &RowOptions),
    right: (&[Group], &RowOptions),
) -> Result<Vec<usize>> {
    let of_left = uncontacted_joins(tech, left.0, &left.1.marks, &left.1.uncontacted)?;
    let of_right = uncontacted_joins(tech, right.0, &right.1.marks, &right.1.uncontacted)?;
    Ok(of_left
        .iter()
        .copied()
        .filter(|j| of_right.contains(j))
        .collect())
}

/// Where the heads of a mirrored row's two halves stand, and how long
/// their regions without a contact are, placed as one problem over both
/// ([`heads`]): `left` and `right`, each a half's groups and options, as
/// [`mos_row`] draws them, of one set of joins drawn without a contact,
/// which [`uncontacted_joins`] keeps of either half's options where it
/// keeps them of both. None where they draw no region without a contact,
/// each half's heads centred as today.
pub fn placed_halves(
    tech: &Tech,
    least: LeastRows,
    left: (&[Group], &RowOptions),
    right: (&[Group], &RowOptions),
) -> Result<Option<(Placed, Placed)>> {
    let joins = shared_uncontacted_joins(tech, left, right)?;
    if joins.is_empty() {
        return Ok(None);
    }
    let sketches = [
        sketched(tech, least, left.0, left.1, &joins)?,
        sketched(tech, least, right.0, right.1, &joins)?,
    ];
    let mut found = placed_sketches(tech, least, &[&sketches[0], &sketches[1]], &joins)?;
    let right_placed = found.pop();
    let left_placed = found.pop();
    match (left_placed, right_placed) {
        (Some(l), Some(r)) => Ok(Some((l, r))),
        _ => Err(Error::Mos(
            "a mirrored row's heads placed as no two halves".to_string(),
        )),
    }
}

/// The places of `head` of `sketch` on the grid, by [`heads`]'s order: its
/// centre, then a grid step left and right, two, and so on, each while its
/// poly still covers its gates: drawn centred, its poly reaches past its run
/// by its contacts' enclosure on each side, which may differ by a grid step
/// where the centre snaps, so it moves left by no more than it reaches past
/// its run on the right, and right by no more than it reaches past it on the
/// left; its centre alone where it may not move.
fn head_offsets(tech: &Tech, sketch: &Sketch, head: &Sketched) -> Result<Vec<i64>> {
    let mut offsets = vec![0];
    if head.fixed {
        return Ok(offsets);
    }
    let (shapes, _) = draw_head_at(
        tech,
        &head.dims,
        "",
        (head.x0, head.x1),
        sketch.contact_top,
        head.matched,
        head.cuts,
        head_centre(tech, head.x0, head.x1)?,
    )?;
    let contacts = bounding(
        shapes
            .iter()
            .filter(|s| s.layer == "contact")
            .map(|s| s.rect),
    )?;
    let ends = tech.enclosure("poly", "contact")?.ends;
    let left = minus(head.x0, minus(contacts.x0, ends)?)?;
    let right = minus(plus(contacts.x1, ends)?, head.x1)?;
    let grid = tech.grid();
    let mut step = grid;
    while step <= left.max(right) {
        if step <= right {
            offsets.push(-step);
        }
        if step <= left {
            offsets.push(step);
        }
        step = plus(step, grid)?;
    }
    Ok(offsets)
}

/// How far the shapes of `head` of `sketch`, its run from `x0` to `x1`,
/// drawn `offset` off its run's centre, reach past its run on the left and
/// on the right on each of `layers`, None on a layer that it draws nothing
/// on: its poly, its contacts' straps and, but for a tied dummies' head,
/// its terminal's strap on "m1". Poly reaches no less than 0, as its gates
/// stand at its run's ends.
fn head_reaches(
    tech: &Tech,
    sketch: &Sketch,
    head: &Sketched,
    (x0, x1): (i64, i64),
    offset: i64,
    layers: &[String],
) -> Result<Vec<Option<(i64, i64)>>> {
    let centre = plus(head_centre(tech, x0, x1)?, offset)?;
    let (mut shapes, _) = draw_head_at(
        tech,
        &head.dims,
        "",
        (x0, x1),
        sketch.contact_top,
        head.matched,
        head.cuts,
        centre,
    )?;
    if !head.tied {
        let left = minus(centre, floor(sketch.m1_width, 2)?)?;
        shapes.push(Shape::new(
            "m1",
            Rect::checked(left, 0, plus(left, sketch.m1_width)?, 1)?,
            "",
        ));
    }
    layers
        .iter()
        .map(|layer| {
            let on: Vec<&Rect> = shapes
                .iter()
                .filter(|s| &s.layer == layer)
                .map(|s| &s.rect)
                .collect();
            if on.is_empty() {
                return Ok(None);
            }
            let mut before = minus(x0, fewest(on.iter().map(|r| r.x0))?)?;
            let mut past = minus(most(on.iter().map(|r| r.x1))?, x1)?;
            if layer == "poly" {
                (before, past) = (before.max(0), past.max(0));
            }
            Ok(Some((before, past)))
        })
        .collect()
}

/// The placements of the heads of `sketches`, a row's, or a mirrored row's
/// two halves', each half's in its own frame, of the regions of `joins`
/// without a contact, placed as one problem ([`heads`]): each half's
/// placement, its regions' lengths, the same in both halves, and its heads'
/// offsets. A head whose run spans one of the regions where the other
/// half's heads stand on either side of it may not move, its span longer
/// than its contacts need (an `Error::Mos` where it isn't), and is held to
/// the most that it reaches at any length of the region up to what the
/// other half's heads could need of it, so that whatever length they take
/// its reach is within what was held.
fn placed_sketches(
    tech: &Tech,
    least: LeastRows,
    sketches: &[&Sketch],
    joins: &[usize],
) -> Result<Vec<Placed>> {
    let figure = tech.uncontacted_nm();
    let grid = tech.grid();
    let Some(first) = sketches.first() else {
        return Ok(Vec::new());
    };
    let places = first.head_of.len();
    if sketches
        .iter()
        .any(|s| s.head_of.len() != places || s.joins != first.joins)
    {
        return Err(Error::Mos(
            "a mirrored row's halves have their groups at unlike places".to_string(),
        ));
    }
    let straps = &first
        .heads
        .first()
        .ok_or_else(|| Error::Mos("a row of no head".to_string()))?
        .dims
        .straps;
    let mut layers = vec!["poly".to_string()];
    layers.extend(straps.iter().cloned());
    let mut spaces = vec![tech.space("poly", None)?];
    for layer in straps {
        spaces.push(tech.drawn_space(layer, None, least)?);
    }
    let region = |place: usize| -> Option<usize> {
        first.joins[place].and_then(|join| joins.iter().position(|&j| j == join))
    };
    let free: Vec<Option<usize>> = (0..places.saturating_sub(1)).map(region).collect();
    // By half, by head, whether its span holds a region whose length the
    // other half's heads may set, and how many such regions.
    let coupled = |half: usize, head: usize| -> usize {
        (0..places.saturating_sub(1))
            .filter(|&p| {
                free[p].is_some()
                    && sketches[half].head_of[p] == head
                    && sketches[half].head_of[p + 1] == head
                    && sketches
                        .iter()
                        .enumerate()
                        .any(|(other, s)| other != half && s.head_of[p] != s.head_of[p + 1])
            })
            .count()
    };
    // The most that any head that isn't coupled reaches on any layer at any
    // of its places, which bounds what a region's length may grow past the
    // figure by.
    let mut widest: i64 = 0;
    let mut halves: Vec<heads::Half> = Vec::with_capacity(sketches.len());
    let mut pending: Vec<(usize, usize, usize)> = Vec::new();
    for (k, sketch) in sketches.iter().enumerate() {
        let mut found: Vec<heads::Head> = Vec::with_capacity(sketch.heads.len());
        for (h, head) in sketch.heads.iter().enumerate() {
            let span = minus(head.x1, head.x0)?;
            let many = coupled(k, h);
            if many > 0 {
                if span_overhang(tech, &head.dims, span)? > 0 {
                    return Err(Error::Mos(format!(
                        "a head whose gates stand on both sides of a region without a contact \
                         is {span} nm long, shorter than its contacts need on {}",
                        tech.name()
                    )));
                }
                pending.push((k, h, many));
                found.push(heads::Head {
                    offsets: vec![0],
                    reaches: vec![Vec::new()],
                    matched: head.matched,
                });
                continue;
            }
            let offsets = head_offsets(tech, sketch, head)?;
            let mut reaches = Vec::with_capacity(offsets.len());
            for &offset in &offsets {
                let reached =
                    head_reaches(tech, sketch, head, (head.x0, head.x1), offset, &layers)?;
                for (before, past) in reached.iter().flatten() {
                    widest = widest.max(*before).max(*past);
                }
                reaches.push(reached);
            }
            found.push(heads::Head {
                offsets,
                reaches,
                matched: head.matched,
            });
        }
        halves.push(heads::Half {
            heads: found,
            head_of: sketch.head_of.clone(),
            joins: (0..places.saturating_sub(1))
                .map(|p| {
                    let (a, b) = (sketch.head_of[p], sketch.head_of[p + 1]);
                    if a == b {
                        Ok(heads::Join::Within)
                    } else if free[p].is_some() {
                        Ok(heads::Join::Between(None))
                    } else {
                        Ok(heads::Join::Between(Some(minus(
                            sketch.heads[b].x0,
                            sketch.heads[a].x1,
                        )?)))
                    }
                })
                .collect::<Result<_>>()?,
            axis: sketch.axis,
        });
    }
    // A coupled head's reach: the most at any span that its regions may
    // give it, each up to what two heads that reach the most could need.
    let most_space = spaces.iter().copied().max().unwrap_or(0);
    let growth = plus(most_space, times(2, plus(widest, times(2, grid)?)?)?)?;
    for &(k, h, many) in &pending {
        let head = &sketches[k].heads[h];
        let mut reached: Vec<Option<(i64, i64)>> = vec![None; layers.len()];
        let longest = plus(minus(head.x1, head.x0)?, times(many as i64, growth)?)?;
        let mut x1 = head.x1;
        while minus(x1, head.x0)? <= longest {
            let at = head_reaches(tech, sketches[k], head, (head.x0, x1), 0, &layers)?;
            for (slot, found) in reached.iter_mut().zip(at) {
                *slot = match (*slot, found) {
                    (Some((a, b)), Some((c, e))) => Some((a.max(c), b.max(e))),
                    (known, None) => known,
                    (None, found) => found,
                };
            }
            x1 = plus(x1, grid)?;
        }
        halves[k].heads[h].reaches = vec![reached];
    }
    let problem = heads::Problem {
        halves,
        free,
        spaces,
        figure,
        grid,
    };
    let placement = heads::placed(&problem).map_err(|heads::Unplaced(words)| Error::Mos(words))?;
    // Each coupled head's regions within what its reach was held over.
    if !pending.is_empty()
        && placement
            .lengths
            .iter()
            .any(|&l| minus(l, figure).is_ok_and(|g| g > growth))
    {
        return Err(Error::Mos(format!(
            "a region without a contact grew past the {growth} nm over {figure} nm that a head \
             across its image was held over"
        )));
    }
    Ok(placement
        .offsets
        .into_iter()
        .map(|offsets| Placed {
            lengths: joins
                .iter()
                .copied()
                .zip(placement.lengths.iter().copied())
                .collect(),
            offsets,
        })
        .collect())
}

/// The top straps of the sources' and drains' regions on the nets of
/// `untaken`, whose contacts nothing takes, each drawn at its layer's least
/// area where its piece of that layer in the row is under it, in place: a
/// pad is extended into a strap or a rail where the routing takes it
/// (`strap_stack`), which leaves alone one that it doesn't. The regions that
/// are only dummies', whose terminals the row drops (`dropped`), keep their
/// pads, which a strap joins to the shared region's. Each pad grows to the
/// first rectangle that [`untaken_pad`] finds within the box of the pad and
/// its region of diffusion, the rectangle of diffusion that holds the pad's
/// middle (of a `~` step's region, the side that the pad stands on), that
/// holds the area and keeps its space: Ledare's drawn space from each of the
/// half row's other shapes of its layer on another net, the pads that grew
/// before it as they grew, as every shape that the rows draw keeps it; and
/// the layer's space from those of its own net, which it doesn't touch, so
/// that it leaves no notch and no neck with them. A block's `allow_min_space`
/// changes neither: it is a statement of nets that the lowering and G13's
/// pass read, and the rows draw their own metal at the drawn space whatever
/// it states (layout_library.md, "The layout draws two nets' metal at
/// Ledare's relaxed space, ..."). A pad that it finds none for, or whose
/// piece some of its own net's metal already joins under the area, stays as
/// drawn, which the rows refuse at the row, as they refuse a pad that stands
/// nearer the whole row's other metal, across its axis among it, than those
/// spaces (rows/native/transistor_rows.rs, `untaken_room`). The growth reads
/// the pad, its region, the half row's shapes and the half's untaken nets, so a
/// mirrored row's halves grow alike where they give it the same of each, and
/// may differ otherwise, as where a join takes a net in one half alone or one
/// side's pads are drawn larger; a turned row grows as its own.
#[allow(clippy::too_many_arguments)]
fn untaken_pads(
    tech: &Tech,
    least: LeastRows,
    d: &Dimensions,
    shapes: &mut [Shape],
    terminals: &[Terminal],
    dropped: &BTreeSet<usize>,
    untaken: &[String],
    flared_boxes: &std::collections::HashMap<usize, Rect>,
) -> Result<()> {
    if untaken.is_empty() {
        return Ok(());
    }
    let Some(layer) = d.straps.last() else {
        return Ok(());
    };
    let area = tech.area(layer)?;
    if area <= 0 {
        return Ok(());
    }
    let grid = tech.grid();
    let drawn = tech.drawn_space(layer, None, least)?;
    let space = tech.space(layer, None)?;
    // The layer's shapes, by their places among `shapes`, and an index of
    // them as drawn, so that a rectangle is held to those near it alone; a
    // pad that grows is held as it grew, and found through the index as it
    // was, by a query that reaches as much further as any pad has grown
    // (`near_grown`). Each pad is found by its net and rectangle, and each
    // net's diffusion is read once.
    let on: Vec<usize> = (0..shapes.len())
        .filter(|&k| shapes[k].layer == *layer)
        .collect();
    let rects: Vec<Rect> = on.iter().map(|&k| shapes[k].rect).collect();
    let index = cut_connections::Index::new(&rects);
    let mut pads: std::collections::HashMap<(String, Rect), usize> =
        std::collections::HashMap::new();
    for (j, &k) in on.iter().enumerate() {
        pads.entry((shapes[k].net.clone(), shapes[k].rect))
            .or_insert(j);
    }
    let mut diffusion: std::collections::HashMap<String, Vec<Rect>> =
        std::collections::HashMap::new();
    for s in shapes.iter().filter(|s| s.layer == "diff") {
        diffusion.entry(s.net.clone()).or_default().push(s.rect);
    }
    let named: std::collections::HashSet<&str> = untaken.iter().map(String::as_str).collect();
    let mut current: Vec<Rect> = rects.clone();
    let mut slack: i64 = 0;
    let reach = drawn.max(space);
    for (k, t) in terminals.iter().enumerate() {
        if t.side != "sd" || dropped.contains(&k) || !named.contains(t.net.as_str()) {
            continue;
        }
        let pad = t.strap;
        let Some(&at) = pads.get(&(t.net.clone(), pad)) else {
            continue;
        };
        // The pad's piece of the layer among the row's own metal of its net:
        // grown where the pad stands alone under the area.
        let joined = near_grown(&index, &pad, 1, slack)?
            .into_iter()
            .any(|j| j != at && shapes[on[j]].net == t.net && pad.touches(&current[j]));
        if joined {
            continue;
        }
        let (cx, cy) = (
            floor(plus(pad.x0, pad.x1)?, 2)?,
            floor(plus(pad.y0, pad.y1)?, 2)?,
        );
        let Some(region) = flared_boxes.get(&k).copied().or_else(|| {
            diffusion.get(&t.net).and_then(|held| {
                held.iter()
                    .find(|r| r.x0 <= cx && cx <= r.x1 && r.y0 <= cy && cy <= r.y1)
                    .copied()
            })
        }) else {
            continue;
        };
        let clear = |candidate: &Rect| -> Result<bool> {
            let near = near_grown(&index, candidate, reach, slack)?;
            Ok(near.into_iter().all(|j| {
                if j == at {
                    return true;
                }
                let by = if shapes[on[j]].net == t.net {
                    space
                } else {
                    drawn
                };
                keeps(candidate, &current[j], by)
            }))
        };
        if let Some(found) = untaken_pad(&pad, &region, area, grid, clear)? {
            shapes[on[at]].rect = found;
            current[at] = found;
            slack = slack
                .max(minus(pad.x0, found.x0)?)
                .max(minus(found.x1, pad.x1)?)
                .max(minus(pad.y0, found.y0)?)
                .max(minus(found.y1, pad.y1)?);
        }
    }
    Ok(())
}

/// The shapes of `index` that may stand within `reach` of `candidate` now,
/// some of them grown since it indexed them: those whose rectangles as
/// indexed stand within `reach` and `slack` of it, `slack` the most that any
/// has grown past its indexed rectangle on any side, so that one grown to
/// stand within `reach` is found through its rectangle as indexed.
pub(crate) fn near_grown(
    index: &cut_connections::Index,
    candidate: &Rect,
    reach: i64,
    slack: i64,
) -> Result<Vec<usize>> {
    let far = plus(reach, slack)?;
    Ok(index.near(&grown(candidate, far, far)?))
}

/// Whether `candidate`, a pad that grows, keeps `by` from `other`, another
/// shape of its layer: touching it nowhere, as a pad that touched its own
/// net's metal could leave a notch or a neck with it, and standing at least
/// `by` from it, corner to corner as the decks measure a space.
pub(crate) fn keeps(candidate: &Rect, other: &Rect, by: i64) -> bool {
    let (gx, gy) = candidate.gaps(other);
    let squared = u128::from(gx) * u128::from(gx) + u128::from(gy) * u128::from(gy);
    !candidate.touches(other) && squared >= u128::from(by.unsigned_abs()).pow(2)
}

/// The first rectangle on a grid of `grid` nm that holds `pad` within the
/// box of `pad` and `region` and at least `area` nm^2, of which `clear`
/// holds, as [`untaken_pads`] grows a pad; None where it tries none that
/// `clear` holds. It tries first the pad grown along y alone, at its own
/// width, as tall as holds the area, at each place, its middle nearest the
/// pad's first; then rectangles by height, from the pad's own up to
/// the box's, a grid step at a time; at each, of the least width that holds
/// the area that grows the pad alike on both sides, then of the least width
/// at all where that is narrower; and of each, at each place within the box
/// that holds the pad, along y and then along x, its middle nearest the
/// pad's first, the lower first of two as near: the centre is preferred
/// within each size that it tries, not across them, so that the pad grown
/// along may be found where a centred pad grown across would keep its space
/// too. The search reads nothing but its arguments, and a mirrored row's
/// right half is drawn as a half of its own, which the caller mirrors
/// ([`mos_row`]); so two halves that give the search the same pad, region
/// and `clear` find the same rectangle, and their pads are mirror images
/// whichever place it is. Where `clear`
/// holds of every rectangle within one that it holds of, as it does where a
/// rectangle need only stand apart from other shapes, every rectangle of the
/// box that holds the pad and the area and that `clear` holds of holds one
/// that it tries, so that it finds one wherever the box holds one.
pub(crate) fn untaken_pad(
    pad: &Rect,
    region: &Rect,
    area: i64,
    grid: i64,
    mut clear: impl FnMut(&Rect) -> Result<bool>,
) -> Result<Option<Rect>> {
    let (low_x, high_x) = (region.x0.min(pad.x0), region.x1.max(pad.x1));
    let (low_y, high_y) = (region.y0.min(pad.y0), region.y1.max(pad.y1));
    // The lower ends on the grid of a span `length` long that holds
    // [lo, hi] within [low, high], its middle nearest [lo, hi]'s first, the
    // lower first of two as near.
    let places = |lo: i64, hi: i64, low: i64, high: i64, length: i64| -> Result<Vec<i64>> {
        let first = low.max(minus(hi, length)?);
        let last = lo.min(minus(high, length)?);
        let mut found: Vec<i64> = Vec::new();
        let mut at = plus(first, (lo - first).rem_euclid(grid))?;
        while at <= last {
            found.push(at);
            at = plus(at, grid)?;
        }
        let twice = |a: i64| -> i128 {
            (2 * i128::from(a) + i128::from(length) - i128::from(lo) - i128::from(hi)).abs()
        };
        found.sort_by_key(|&a| (twice(a), a));
        Ok(found)
    };
    let (pad_width, mut height) = (width_of(pad)?, height_of(pad)?);
    // Along the fingers first, at the pad's own width, where its region holds
    // that: a pad as wide as before narrows no lane beside it, where a
    // neighbour's access lands, as one grown across may.
    let along = times(ceil(ceil(area, pad_width)?, grid)?, grid)?;
    if along <= minus(high_y, low_y)? {
        for y0 in places(pad.y0, pad.y1, low_y, high_y, along)? {
            let candidate = Rect::checked(pad.x0, y0, pad.x1, plus(y0, along)?)?;
            if clear(&candidate)? {
                return Ok(Some(candidate));
            }
        }
    }
    while height <= minus(high_y, low_y)? {
        let least = times(ceil(ceil(area, height)?, grid)?, grid)?.max(pad_width);
        let even = plus(
            pad_width,
            times(
                ceil(minus(least, pad_width)?, times(2, grid)?)?,
                times(2, grid)?,
            )?,
        )?;
        let mut widths = vec![even];
        if least != even {
            widths.push(least);
        }
        for width in widths {
            if width > minus(high_x, low_x)? {
                continue;
            }
            for y0 in places(pad.y0, pad.y1, low_y, high_y, height)? {
                for x0 in places(pad.x0, pad.x1, low_x, high_x, width)? {
                    let candidate = Rect::checked(x0, y0, plus(x0, width)?, plus(y0, height)?)?;
                    if clear(&candidate)? {
                        return Ok(Some(candidate));
                    }
                }
            }
        }
        height = plus(height, grid)?;
    }
    Ok(None)
}

/// The top of the heads' contacts, below the diffusion (mos.py's
/// `_head_contact_top`), over source and drain regions of `widths`, checked
/// in the order given, plus each actually flared region `(pad_h, dims, matched)`.
fn head_contact_top(
    tech: &Tech,
    least: LeastRows,
    d: &Dimensions,
    widths: &[i64],
    matched: Option<&Dimensions>,
    flared_samples: &[(i64, &Dimensions, bool)],
    butted: bool,
) -> Result<i64> {
    let d = matched.unwrap_or(d);
    let held = matched.is_some();
    let poly_contact = tech.enclosure("poly", "contact")?;
    let rules = &tech.pdk().layout.mos;
    let mut poly_clearance = tech.drawn_space("poly", Some("diff"), least)?;
    if butted {
        poly_clearance = poly_clearance.max(tech.drawn_space("poly", Some("tap"), least)?);
    }
    let mut below = rules
        .poly_contact_to_diff_nm
        .max(poly_clearance + poly_contact.sides);
    let clearance = rules.poly_contact_to_pplus_nm;
    if clearance != 0 {
        below = below.max(clearance + tech.enclosure("pplus", "diff")?.sides);
    }
    // The head's shapes with its contacts' top at y = 0, of one row of
    // contacts and of two, whose pads reach up past their top contacts by
    // as much as their straps ask, which differs, and the lowest source or
    // drain shapes, by layer.
    let mut tops: Vec<(String, i64)> = Vec::new();
    for cuts in [1, 2] {
        let (head, _) = draw_head(tech, d, "", 0, 1, 0, held, cuts)?;
        for shape in &head {
            let top = crate::get(&tops, &shape.layer)
                .copied()
                .unwrap_or(shape.rect.y1)
                .max(shape.rect.y1);
            put(&mut tops, &shape.layer, top);
        }
    }
    let mut spaces: Vec<(String, i64)> = Vec::new();
    for layer in &d.straps {
        put(&mut spaces, layer, tech.drawn_space(layer, None, least)?);
    }
    put(&mut spaces, "contact", cut(tech, "contact")?.space_nm);
    let ordinary_pad_h = contact_column_width(d.contact, d.diff_ends)?;
    let mut clear_against = |width: i64, region_d: &Dimensions, region_held: bool| -> Result<()> {
        let contacts = contact_column(tech, 0, width, region_d, "")?;
        let (straps, _) = strap_stack(tech, &contacts, region_d, "", true, region_held, 1, None)?;
        let mut bottoms: Vec<(String, i64)> = Vec::new();
        for shape in contacts.iter().chain(&straps) {
            let y = shape.rect.y0;
            let low = crate::get(&bottoms, &shape.layer)
                .copied()
                .unwrap_or(y)
                .min(y);
            put(&mut bottoms, &shape.layer, low);
        }
        for (layer, space) in &spaces {
            below = below.max(at(&tops, layer)? + space - at(&bottoms, layer)?);
        }
        Ok(())
    };
    for &width in widths {
        clear_against(width.max(ordinary_pad_h), d, held)?;
    }
    for &(pad_h, region_d, region_held) in flared_samples {
        clear_against(pad_h, region_d, region_held)?;
    }
    Ok(-tech.snap_up(below)?)
}

/// The length of a group's gates and the regions between them, refused
/// past 64 bits.
fn span(group: &Group, d: &Dimensions) -> Result<i64> {
    plus(
        times(group.fingers, group.length)?,
        times(minus(group.fingers, 1)?, d.shared)?,
    )
}

/// The least length of a region stepped between groups of two widths
/// (`stepped`): the wider group's end region, as long as at a diffusion's
/// end (`Dimensions::end`, which keeps the diffusion's extension past a
/// gate, SKY130's poly.7 and GF180MCU's DF.6), and poly's space to
/// diffusion beyond it to the narrower gate, whose end cap stands beside
/// the step (SKY130's poly.4, GF180MCU's PL.5b), both at the drawn figures
/// (`Tech::relaxed_step_end`, `Tech::drawn_space`: GF180MCU's DFM.11 and
/// DFM.8).
pub fn step_room(tech: &Tech, least: LeastRows, d: &Dimensions) -> Result<i64> {
    Ok(tech.snap_up(
        tech.relaxed_step_end(d.end, least)? + tech.drawn_space("poly", Some("diff"), least)?,
    )?)
}

/// A region shared between a group of fingers `left` nm wide, whose last
/// gate ends at `x`, and one of fingers `right` nm wide: its length, the
/// x of its contacts' column, and its diffusion (mos.py's `_stepped`).
fn stepped(
    tech: &Tech,
    least: LeastRows,
    d: &Dimensions,
    x: i64,
    spacing: i64,
    left: i64,
    right: i64,
) -> Result<(i64, i64, Vec<Rect>)> {
    let length = spacing.max(step_room(tech, least, d)?);
    let narrow = Rect::checked(x, 0, plus(x, length)?, left.min(right))?;
    // The wider gate stands its end region from the step, lengthened as
    // GF180MCU's DFM.11 asks, its contacts' column where a diffusion's end
    // puts them, the least end from the gate.
    let end = tech.relaxed_step_end(d.end, least)?;
    let (column, wide) = if left > right {
        (
            minus(minus(plus(x, d.end)?, d.diff_sides)?, floor(d.contact, 2)?)?,
            Rect::checked(x, 0, plus(x, end)?, left)?,
        )
    } else {
        let far = plus(x, length)?;
        (
            plus(
                plus(minus(far, d.end)?, d.diff_sides)?,
                floor(d.contact, 2)?,
            )?,
            Rect::checked(minus(far, end)?, 0, far, right)?,
        )
    };
    Ok((length, column, vec![wide, narrow]))
}

/// The gate-to-gate spacing required for two separately drawn heads (`a` and
/// `b`, with effective dimensions `own_a` and `own_b`) to clear each other on
/// poly and (when matched) on the row's strap layers.
fn separate_head_spacing(
    tech: &Tech,
    least: LeastRows,
    d: &Dimensions,
    own_a: &Dimensions,
    a: &Group,
    own_b: &Dimensions,
    b: &Group,
) -> Result<i64> {
    let mut need =
        tech.space("poly", None)? + overhang(tech, own_a, a)? + overhang(tech, own_b, b)?;
    if a.matched || b.matched {
        for layer in &d.straps {
            need = need.max(
                tech.drawn_space(layer, None, least)?
                    + strap_overhang(tech, own_a, a, layer)?
                    + strap_overhang(tech, own_b, b, layer)?,
            );
        }
    }
    let even = 2 * tech.grid();
    Ok(ceil(need, even)? * even)
}

/// The length of the region shared by groups `a` (effective dimensions `own_a`)
/// and `b` (effective dimensions `own_b`), of a row whose strap layers are `d.straps`:
/// enough for their heads to be apart, if they are on different gate nets.
/// Without `b`, `a` and its own mirror image.
fn head_spacing(
    tech: &Tech,
    least: LeastRows,
    d: &Dimensions,
    own_a: &Dimensions,
    a: &Group,
    b: Option<(&Dimensions, &Group)>,
    spacing: i64,
) -> Result<i64> {
    if let Some((_, b)) = b
        && a.g == b.g
    {
        return Ok(spacing);
    }
    let (own_other, other) = b.unwrap_or((own_a, a));
    let need = separate_head_spacing(tech, least, d, own_a, a, own_other, other)?;
    Ok(spacing.max(need))
}

/// How far a group's head reaches past its outer gates.
fn overhang(tech: &Tech, d: &Dimensions, group: &Group) -> Result<i64> {
    span_overhang(tech, d, span(group, d)?)
}

/// How far a head over a run of gates `span` long reaches past its outer
/// gates, centred on them, on either side.
fn span_overhang(tech: &Tech, d: &Dimensions, span: i64) -> Result<i64> {
    let enclosure = tech.enclosure("poly", "contact")?;
    let raw_head = plus(d.contact, times(2, enclosure.ends)?)?;
    let base_overhang = tech
        .snap_up(floor(plus(minus(raw_head, span)?, 1)?, 2)?)?
        .max(0);
    if raw_head >= tech.width("poly")? {
        return Ok(base_overhang);
    }
    let (shapes, _) = draw_head(tech, d, "", 0, span, 0, false, 1)?;
    let reach = most(
        shapes
            .iter()
            .filter(|s| s.layer == "poly")
            .map(|s| (-s.rect.x0).max(s.rect.x1 - span)),
    )?;
    Ok(base_overhang.max(reach).max(0))
}

/// How far a group's head's strap on `layer` reaches past its outer gates,
/// a grid step more for where the head's middle snaps to.
fn strap_overhang(tech: &Tech, own: &Dimensions, group: &Group, layer: &str) -> Result<i64> {
    let span = span(group, own)?;
    let (shapes, _) = draw_head(tech, own, "", 0, span, 0, group.matched, 2)?;
    let rects: Vec<Rect> = shapes
        .iter()
        .filter(|s| s.layer == layer)
        .map(|s| s.rect)
        .collect();
    let reach = most(rects.iter().map(|r| -r.x0))?.max(most(rects.iter().map(|r| r.x1 - span))?);
    Ok((reach + tech.grid()).max(0))
}

/// A source or drain region's contacts and strap, centred on `column`, a
/// matched transistor's if `matched`, its cuts that stand alone on their
/// layers recorded in `sized` as `owner`'s, a device and its terminal
/// (`Group::owner`).
#[allow(clippy::too_many_arguments)]
fn sd(
    tech: &Tech,
    shapes: &mut Vec<Shape>,
    terminals: &mut Vec<Terminal>,
    sized: &mut Vec<Sized>,
    owner: (String, &str),
    d: &Dimensions,
    column: i64,
    width: i64,
    net: &str,
    matched: bool,
) -> Result<()> {
    let contacts = contact_column(tech, column, width, d, net)?;
    shapes.extend(contacts.iter().cloned());
    let (stack, pad) = strap_stack(tech, &contacts, d, net, true, matched, 1, None)?;
    let held: Vec<Shape> = contacts.iter().chain(&stack).cloned().collect();
    sized.extend(alone(tech, &owner.0, owner.1, &held));
    shapes.extend(stack);
    terminals.push(Terminal {
        net: net.to_string(),
        side: "sd",
        strap: pad,
        matched,
    });
    Ok(())
}

/// Python's repr of a set of strs, its items sorted, as Python's own order
/// isn't one.
fn set_repr(items: &BTreeSet<&str>) -> String {
    if items.is_empty() {
        return "set()".to_string();
    }
    let written: Vec<String> = items.iter().map(|item| tech::quoted(item)).collect();
    format!("{{{}}}", written.join(", "))
}

/// The diffusion of source and drain regions: each diffusion rectangle
/// minus the gates' channels, with the net of the contacts in it, or of a
/// region of `bare`, drawn without a contact, the net that it carries,
/// where it spans that region's x span and holds no contact.
fn regions_diff(
    active: &[Rect],
    shapes: &[Shape],
    bare: &[(i64, i64, String)],
) -> Result<Vec<Shape>> {
    let channels: Vec<Rect> = shapes
        .iter()
        .filter(|s| s.layer == "diff")
        .map(|s| s.rect)
        .collect();
    let contacts: Vec<&Shape> = shapes.iter().filter(|s| s.layer == "contact").collect();
    let mut found: Vec<Shape> = Vec::new();
    for rect in active {
        let mut cuts: Vec<Rect> = channels
            .iter()
            .filter(|c| c.x0 >= rect.x0 && c.x1 <= rect.x1)
            .copied()
            .collect();
        cuts.sort();
        cuts.push(Rect::checked(rect.x1, rect.y0, plus(rect.x1, 1)?, rect.y1)?);
        let mut x = rect.x0;
        for channel in &cuts {
            if channel.x0 > x {
                let region = Rect::checked(x, rect.y0, channel.x0, rect.y1)?;
                let mut nets: BTreeSet<&str> = contacts
                    .iter()
                    .filter(|c| region.overlaps(&c.rect))
                    .map(|c| c.net.as_str())
                    .collect();
                if nets.is_empty()
                    && let Some((_, _, net)) = bare
                        .iter()
                        .find(|(x0, x1, _)| *x0 == region.x0 && *x1 == region.x1)
                {
                    nets.insert(net.as_str());
                }
                if nets.len() != 1 {
                    return Err(Error::Mos(format!(
                        "diffusion region {} has nets {}",
                        region,
                        set_repr(&nets)
                    )));
                }
                let net = nets.into_iter().next().unwrap_or_default();
                found.push(Shape::new("diff", region, net));
            }
            x = channel.x1;
        }
    }
    Ok(found)
}

/// A poly head joining gates from x0 to x1 below the diffusion, with
/// contacts and the conductors up to an "m1" pad: the shapes and the pad
/// (mos.py's `_head`).
#[allow(clippy::too_many_arguments)]
fn draw_head(
    tech: &Tech,
    d: &Dimensions,
    net: &str,
    x0: i64,
    x1: i64,
    contact_top: i64,
    matched: bool,
    cuts: i64,
) -> Result<(Vec<Shape>, Rect)> {
    let centre = head_centre(tech, x0, x1)?;
    draw_head_at(tech, d, net, (x0, x1), contact_top, matched, cuts, centre)
}

/// The centre of a head over gates from x0 to x1, on the grid, where its
/// contacts stand centred on its gates.
fn head_centre(tech: &Tech, x0: i64, x1: i64) -> Result<i64> {
    Ok(tech.snap_down(floor(plus(x0, x1)?, 2)?)?)
}

/// [`draw_head`]'s head with its contacts centred on `centre`, which the
/// rows move off its gates' centre beside a region without a contact
/// ([`heads`]): its poly reaches over its gates from x0 to x1 whichever way
/// it stands.
#[allow(clippy::too_many_arguments)]
fn draw_head_at(
    tech: &Tech,
    d: &Dimensions,
    net: &str,
    (x0, x1): (i64, i64),
    contact_top: i64,
    matched: bool,
    cuts: i64,
    centre: i64,
) -> Result<(Vec<Shape>, Rect)> {
    let enclosure = tech.enclosure("poly", "contact")?;
    let contact = d.contact;
    let length = minus(minus(x1, x0)?, times(2, enclosure.ends)?)?.max(contact);
    let left = minus(centre, floor(length, 2)?)?;
    let mut region = Rect::checked(
        left,
        minus(contact_top, contact)?,
        plus(left, length)?,
        contact_top,
    )?;
    let mut contacts = primitives::cuts(tech, "contact", &region, net, None)?;
    if (contacts.len() as i64) < cuts {
        let tall = plus(
            times(cuts, contact)?,
            times(minus(cuts, 1)?, cut(tech, "contact")?.space_nm)?,
        )?;
        region = Rect::checked(region.x0, minus(contact_top, tall)?, region.x1, contact_top)?;
        contacts = primitives::cuts(tech, "contact", &region, net, None)?;
    }
    let min_poly = tech.width("poly")?;
    let bounds = bounding(contacts.iter().map(|c| c.rect))?;
    let head_y1 = plus(bounds.y1, enclosure.sides)?;
    let head_y0 =
        minus(bounds.y0, enclosure.sides)?.min(tech.snap_down(minus(head_y1, min_poly)?)?);
    let mut head_x0 = x0.min(minus(bounds.x0, enclosure.ends)?);
    let mut head_x1 = x1.max(plus(bounds.x1, enclosure.ends)?);
    let head_w = minus(head_x1, head_x0)?;
    if head_w < min_poly {
        let grow = tech.snap_up(floor(plus(minus(min_poly, head_w)?, 1)?, 2)?)?;
        head_x0 = minus(head_x0, grow)?;
        head_x1 = plus(head_x1, grow)?;
    }
    let head = Rect::checked(head_x0, head_y0, head_x1, head_y1)?;
    let mut shapes = vec![Shape::new("poly", head, net)];
    shapes.extend(contacts.iter().cloned());
    let (stack, pad) = strap_stack(tech, &contacts, d, net, false, matched, cuts, None)?;
    shapes.extend(stack);
    Ok((shapes, pad))
}

/// What a tap row asks besides its kind, net and ends (`tap_row`'s
/// arguments).
#[derive(Clone, Copy, Debug, Default)]
pub struct TapOptions {
    pub rail_width: i64,
    pub contact_rows: i64,
    pub array_across: bool,
    pub height: i64,
}

/// A tap from x0 to x1, from y = 0, with `options.contact_rows` rows of
/// contacts along it and a rail on the conductors up to "m1":
/// `options.rail_width` tall, about the tap's middle, where it states one (at
/// least the least that it draws, an even number of grid steps, as a wire that
/// continues it is centred on the rail's middle), else the least that holds its
/// contacts and a via's pad either way. The contacts keep their space, and
/// their array space both ways where the PDK has an array rule (GF180MCU's
/// CO.2b) and the rows and the columns at that space are both as many as it
/// counts; where the rows are that many and the columns are only at the
/// contacts' space, the columns are one fewer, at that space, no array. The tap
/// is as tall as holds the rows so spaced and its enclosure of them, or its
/// least width where that is more. With `options.array_across`, where the rows
/// are as many as an array counts, the contacts keep the array's space both
/// ways, however long the tap: a guard ring's column (`mos::tap_column`) keeps
/// one geometry across along all its spans, short or long, so that it is as
/// wide in each as where it stands, and its contacts, which may join its tap
/// rows' in one array as the PDK's deck reads one, keep the array's space along
/// it too. The tap is at least `options.height` tall, a tap of a width
/// (`Taps.width`), its rows of contacts in its middle.
#[allow(clippy::too_many_arguments)]
pub fn tap_row(
    tech: &Tech,
    least: LeastRows,
    kind: &str,
    net: &str,
    x0: i64,
    x1: i64,
    options: TapOptions,
) -> Result<Row> {
    let contact_rows = options.contact_rows;
    if contact_rows < 1 {
        return Err(Error::Mos(format!(
            "tap {net}: {contact_rows} rows of contacts; a tap has one or more"
        )));
    }
    let c = cut(tech, "contact")?;
    let contact = c.size_nm;
    let enclosure = tech.enclosure("tap", "contact")?;
    let space = c.space_nm;
    let array_cuts = i64::from(c.array_cuts);
    let arrayed = c.array_space_nm != 0 && contact_rows >= array_cuts;
    let forced = arrayed && options.array_across;
    let mut across = if forced { c.array_space_nm } else { space };
    let (mut inner_x0, mut inner_x1) = (plus(x0, enclosure.ends)?, minus(x1, enclosure.ends)?);
    if arrayed
        && !forced
        && primitives::cut_count(tech, "contact", minus(inner_x1, inner_x0)?)? >= array_cuts
    {
        let pitch = plus(contact, c.array_space_nm)?;
        if floor(plus(minus(inner_x1, inner_x0)?, c.array_space_nm)?, pitch)? >= array_cuts {
            across = c.array_space_nm;
        } else {
            // Room for an array's columns at the contacts' space alone: as
            // many as stay short of one, as many contacts as the array's
            // space would draw, in a tap less tall.
            let columns = array_cuts - 1;
            let wide = plus(times(columns, contact)?, times(columns - 1, space)?)?;
            inner_x0 = tech.snap_down(floor(minus(plus(inner_x0, inner_x1)?, wide)?, 2)?)?;
            inner_x1 = plus(inner_x0, wide)?;
        }
    }
    // Exact, as a count of rows that a declaration states may be any: a
    // span past 2^53 nm, far beyond any layout, is refused, so that the
    // tap's sums of it stay within 64 bits.
    let span = contact_rows
        .checked_mul(contact)
        .zip((contact_rows - 1).checked_mul(across))
        .and_then(|(rows, gaps)| rows.checked_add(gaps))
        .filter(|span| *span <= 1 << 53)
        .ok_or_else(|| {
            Error::Mos(format!(
                "tap {net}: {contact_rows} rows of contacts span more than 2^53 nm, beyond any \
                 layout; a tap has a few"
            ))
        })?;
    let height = tech.snap_up(
        tech.width("tap")?
            .max(plus(span, times(2, enclosure.sides)?)?)
            .max(options.height),
    )?;
    let tap = Rect::checked(x0, 0, x1, height)?;
    let low = tech.snap_down(floor(minus(height, span)?, 2)?)?;
    let region = Rect::checked(
        tech.snap_down(inner_x0)?,
        low,
        tech.snap_down(inner_x1)?,
        plus(low, span)?,
    )?;
    let ring = if forced {
        primitives::ring_space(tech, contact_rows)?
    } else {
        None
    };
    let contacts = primitives::cuts(tech, "contact", &region, net, ring)?;
    let d = dimensions(tech, least, tech.width("poly")?)?;
    // Strips on every strap layer from end to end of the tap, with as many
    // cuts between two as fit along them (`strap_stack`'s `along`). The "m1"
    // strip, the rail, is tall enough to hold a via's pad either way round,
    // so that columns can join it anywhere: as it grows across, the cuts
    // below it stay as many as the strip below holds.
    let (stack, mut rail) = strap_stack(tech, &contacts, &d, net, false, false, 1, Some((x0, x1)))?;
    let held: Vec<Shape> = contacts.iter().chain(&stack).cloned().collect();
    // Named by the row's caller (`crate::named`).
    let sized = alone(tech, "", "tap", &held);
    let mut shapes = vec![Shape::new("tap", tap, net)];
    shapes.extend(contacts);
    shapes.extend(stack);
    let via1 = first_via(tech)?;
    let pad = plus(
        via1.size_nm,
        times(2, tech.enclosure("m1", &via1.name)?.ends)?,
    )?;
    if height_of(&rail)? < pad {
        let grow = tech.snap_up(floor(plus(minus(pad, height_of(&rail)?)?, 1)?, 2)?)?;
        rail = grown(&rail, 0, grow)?;
        shapes.retain(|s| s.layer != "m1");
        shapes.push(Shape::new("m1", rail, net));
    }
    let rail_width = options.rail_width;
    if rail_width != 0 {
        let odd = || -> Result<bool> {
            let steps = times(2, tech.grid())?;
            Ok(minus(rail_width, times(floor(rail_width, steps)?, steps)?)? != 0)
        };
        let tall = height_of(&rail)?;
        if rail_width < tall || odd()? {
            return Err(Error::Mos(format!(
                "tap {net}: a rail_width of {rail_width} nm; a rail is at least {} nm tall, the least that holds its contacts and a via's pad either way, and an even number of {}'s {} nm grid steps, as a wire that continues it is centred on its middle",
                tall,
                tech.name(),
                tech.grid()
            )));
        }
        let below = tech.snap_down(floor(minus(rail_width, tall)?, 2)?)?;
        let y0 = minus(rail.y0, below)?;
        rail = Rect::checked(rail.x0, y0, rail.x1, plus(y0, rail_width)?)?;
        shapes.retain(|s| s.layer != "m1");
        shapes.push(Shape::new("m1", rail, net));
    }
    let bottom = fewest(shapes.iter().map(|s| s.rect.y0))?;
    let top = most(shapes.iter().map(|s| s.rect.y1))?;
    Ok(Row {
        shapes,
        terminals: Vec::new(),
        bottom,
        top,
        active: tap,
        kind: kind.to_string(),
        device_class: String::new(),
        net: net.to_string(),
        rail: Some(rail),
        contact_rows,
        fingers: Vec::new(),
        dummies: Vec::new(),
        end: 0,
        butts: Vec::new(),
        sized,
        heads: Vec::new(),
        channels: Vec::new(),
    })
}

/// How many rows of contacts a tap `width` wide holds, one at least.
pub fn contact_rows_within(tech: &Tech, width: i64) -> Result<i64> {
    let c = cut(tech, "contact")?;
    let sides = tech.enclosure("tap", "contact")?.sides;
    let mut rows = 1;
    loop {
        let more = rows + 1;
        let space = if c.array_space_nm != 0 && more >= i64::from(c.array_cuts) {
            c.array_space_nm
        } else {
            c.space_nm
        };
        if more * c.size_nm + (more - 1) * space + 2 * sides > width {
            return Ok(rows);
        }
        rows = more;
    }
}

/// Python's repr of a dict of layers' extents.
fn extents_repr(extents: &[(String, (i64, i64))]) -> String {
    let written: Vec<String> = extents
        .iter()
        .map(|(layer, (lo, hi))| format!("{}: ({lo}, {hi})", tech::quoted(layer)))
        .collect();
    format!("{{{}}}", written.join(", "))
}

/// A guard ring's column of taps: a tap row (`tap_row`) turned upright, its
/// tap from x0 as wide as a tap row of `options.contact_rows` and at least
/// `options.height` is tall, with its contacts and the strap stack over
/// them in each of `spans` (bottom and top, from which a tap row's contacts
/// keep its enclosure), none where a span is too short for one, and its tap
/// and each conductor over it, by layer, from the bottom to the top that
/// `reach` gives, so that they join the ring's tap rows at its corners; the
/// spans and the reaches in the order given. `options.rail_width` is the
/// column's rail's, across it, as a tap row's height. Every span is drawn
/// at one geometry across, the array's space where its rows are as many as
/// an array counts (`TapOptions::array_across`), and a span that isn't is
/// an error. Where the array's space across needs a taller rail than its
/// tap rows' `rail_width`, as a short tap row's contacts keep the contacts'
/// space, the column's is the least that it needs.
#[allow(clippy::too_many_arguments)]
pub fn tap_column(
    tech: &Tech,
    least: LeastRows,
    kind: &str,
    net: &str,
    x0: i64,
    reach: &[(String, (i64, i64))],
    spans: &[(i64, i64)],
    options: TapOptions,
) -> Result<Vec<Shape>> {
    let shortest = least_tap(tech)?;
    let c = cut(tech, "contact")?;
    let arrayed = c.array_space_nm != 0 && options.contact_rows >= i64::from(c.array_cuts);
    let tapped = |lo: i64, hi: i64, rail_width: i64| {
        tap_row(
            tech,
            least,
            kind,
            net,
            lo,
            hi,
            TapOptions {
                rail_width,
                contact_rows: options.contact_rows,
                array_across: arrayed,
                height: options.height,
            },
        )
    };
    let own = tapped(0, shortest, 0)?
        .rail
        .ok_or_else(|| Error::Value("a tap row without a rail".to_string()))?;
    let rail_width = if options.rail_width < height_of(&own)? {
        0
    } else {
        options.rail_width
    };
    let mut pieces: Vec<Row> = Vec::new();
    for (lo, hi) in spans {
        if minus(*hi, *lo)? >= shortest {
            pieces.push(tapped(*lo, *hi, rail_width)?);
        }
    }
    let template = tapped(0, shortest, rail_width)?;
    let upright = |r: &Rect| -> Result<Rect> {
        Ok(Rect::checked(plus(x0, r.y0)?, r.x0, plus(x0, r.y1)?, r.x1)?)
    };
    let extents = |row: &Row| -> Result<Vec<(String, (i64, i64))>> {
        let mut out: Vec<(String, (i64, i64))> = Vec::new();
        for shape in &row.shapes {
            if !tech.is_cut(&shape.layer) {
                let rect = upright(&shape.rect)?;
                let (lo, hi) = crate::get(&out, &shape.layer)
                    .copied()
                    .unwrap_or((rect.x0, rect.x1));
                put(&mut out, &shape.layer, (lo.min(rect.x0), hi.max(rect.x1)));
            }
        }
        Ok(out)
    };
    let same = |a: &[(String, (i64, i64))], b: &[(String, (i64, i64))]| {
        a.len() == b.len() && a.iter().all(|(layer, e)| crate::get(b, layer) == Some(e))
    };
    // One geometry across for every span, which placement measured.
    let across = extents(&template)?;
    for piece in &pieces {
        let found = extents(piece)?;
        if !same(&found, &across) {
            return Err(Error::Mos(format!(
                "tap {net}: a guard ring's column of {} rows of contacts is {} across in one span and {} where it stands",
                options.contact_rows,
                extents_repr(&found),
                extents_repr(&across)
            )));
        }
    }
    let mut shapes: Vec<Shape> = Vec::new();
    for piece in &pieces {
        for shape in &piece.shapes {
            if tech.is_cut(&shape.layer) {
                shapes.push(Shape::new(&shape.layer, upright(&shape.rect)?, net));
            }
        }
    }
    for (layer, (lo, hi)) in &across {
        if let Some((bottom, top)) = crate::get(reach, layer) {
            shapes.push(Shape::new(
                layer,
                Rect::checked(*lo, *bottom, *hi, *top)?,
                net,
            ));
        }
    }
    Ok(shapes)
}

/// The least length of a tap that holds a contact, by its enclosure.
fn least_tap(tech: &Tech) -> Result<i64> {
    plus(
        cut(tech, "contact")?.size_nm,
        times(2, tech.enclosure("tap", "contact")?.ends)?,
    )
}
