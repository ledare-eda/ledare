// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The rows' own rules ([`native_problems`]), which native
//! rows must keep to be placed at all, before anything is routed. Each
//! broken rule is a [`Problem`] that names the row by its number among the
//! rows of transistors and taps ("rows[k]"), says what is wrong and what
//! would be valid.
//!
//! The rules: at least one row of transistors, each naming at least one,
//! and a mirrored row as many on each side, turned up or down, its dummies
//! a whole number from 0; every name a drawable MOSFET of the schematic, a
//! row's all NMOS or all PMOS; each device's fingers split evenly between
//! its places, mirrored devices of one size and as many fingers per place,
//! each mirrored to one device; each tap row the bulk of NMOS or of PMOS
//! transistors, or a substrate tie ([`substrate_tie`]), and a well's taps in
//! a well with a PMOS row; a row's
//! transistors on one bulk net, a well's rows on one (with its taps), and
//! the rows outside wells on one, the substrate's; a tap row of each
//! transistor row's bulk that reaches it, outside wells for NMOS and in its
//! well for PMOS; a butted row next to no row of its implant, of
//! transistors or taps, nor to another butted row; and each guard ring's
//! taps around rows on its net, or around one ring alone.
//!
//! Native placement's passive rows, of resistors, of a capacitor or of
//! capacitor units, and its rows of cells, which aren't among the rows
//! here, are outside wells, as NMOS rows are, and so end a well's run where
//! they stand (`breaks`). Beside a passive row or a row of cells, rows of no
//! transistors are no problem: each of their tap rows is a substrate tie.
//!
//! The taps and bulks are checked only once every row names devices, a
//! mirrored row as many on each side, all drawable MOSFETs of the schematic, a
//! row's of one polarity. Then the tap rows' nets are checked first; once
//! they are right, the well taps' wells and each row's bulk net; once those
//! are, the bodies' nets; once those agree, the taps' reach, the butted
//! rows and the rings.
//!
//! Before all of these, each tap row's net is one of the schematic's
//! ([`unknown_nets`]), a ring's and a second ring's among them, which the
//! placement checks of every frame as it reads the request.

use std::collections::{BTreeMap, BTreeSet};

use circuit_rust_proto::ledare::{Module, Mosfet, Polarity};
use ledare_literals::quoted;
use python_format::format_g;
use tech::Tech;

use crate::declarations::{CellRow, InOrder, Taps, Transistors, is_sd, taps_repr};

/// What is wrong with one of the rows of transistors and taps (rows/
/// declarations.py's `Problem`): the row's path, "rows[2]", or "" for the
/// rows as a whole; what is wrong; and what would be valid, "" if there is
/// nothing to add.
/// Mirrored: `ledare.layout.rows.declarations.Problem`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Problem {
    pub path: String,
    pub wrong: String,
    pub valid: String,
}

impl Problem {
    fn new(path: impl Into<String>, wrong: impl Into<String>, valid: impl Into<String>) -> Self {
        Problem {
            path: path.into(),
            wrong: wrong.into(),
            valid: valid.into(),
        }
    }
}

/// The schematic's MOSFETs, by name.
pub type Devices = BTreeMap<String, Mosfet>;

/// The module's ground ports, by name (`Port.Role.GROUND`).
pub type Grounds = BTreeSet<String>;

/// Whether a tap row on `net`, which no transistor of its rows has as its
/// bulk, is a substrate tie: a row of the substrate's taps, outside wells,
/// which ties the substrate to `net`, as a block without transistors needs
/// (decisions/rows.md, "Taps are rows. ..."). So it is where `net` is a
/// ground port of the module and no NMOS transistor of the module, whose
/// bulk is the substrate, has another bulk net, which the tie would short
/// to it: a block whose transistors are all PMOS, in their wells, states
/// the tie that names its substrate.
pub fn substrate_tie(net: &str, devices: &Devices, grounds: &Grounds) -> bool {
    grounds.contains(net)
        && devices
            .values()
            .all(|m| polarity(m) != Polarity::NMOS as i32 || m.b == net)
}

/// The rows' tap rows on a net that the block's schematic hasn't, a
/// ring's and a second ring's among them, no net, "", too, each at its
/// row, `rows[k]`, in the words in which the drawing refuses a shape on
/// such a net (`statements::net_problem`, `generated_problem`'s test):
/// "<the module's name> has no net '<net>'". A tap row is checked so before
/// anything else of it, as a second ring's net may be any net's, which the
/// bulk checks ([`native_problems`]) read, against its inner ring's
/// region's bulks, a shared well's and the substrate's, but none of them
/// holds to the schematic's nets, and its
/// taps were placed on it and refused by `finish` alone (decisions/rows.md, "A tap row's net is
/// one of the schematic's, ...").
pub fn unknown_nets(rows: &[CellRow], module: &Module) -> Vec<Problem> {
    rows.iter()
        .enumerate()
        .filter_map(|(k, row)| match row {
            CellRow::Taps(taps) => {
                statements::net_problem(module, &module.name, &taps.net).map(|wrong| {
                    Problem::new(
                        path(k),
                        wrong,
                        "a tap row is on one of the schematic's nets: name it as the schematic \
                         does",
                    )
                })
            }
            CellRow::Transistors(_) => None,
        })
        .collect()
}

/// Whether a row of `kind`, as `mos.Row.kind`, is in an n-well: PMOS rows
/// and well taps.
pub fn in_well(kind: &str) -> bool {
    matches!(kind, "pmos" | "ntap")
}

fn path(k: usize) -> String {
    format!("rows[{k}]")
}

/// A polarity's raw value, as the circuit holds it.
fn polarity(mosfet: &Mosfet) -> i32 {
    mosfet.polarity.to_i32()
}

/// A polarity's name: NMOS, and PMOS for any other.
fn polarity_name(polarity: i32) -> &'static str {
    if polarity == Polarity::NMOS as i32 {
        "NMOS"
    } else {
        "PMOS"
    }
}

/// `names` once each, in the order of their first places.
fn once<'a>(names: impl Iterator<Item = &'a String>) -> Vec<&'a String> {
    let mut found: Vec<&String> = Vec::new();
    for name in names {
        if !found.contains(&name) {
            found.push(name);
        }
    }
    found
}

/// Device, orientation, finger, symmetry and body checks before routing.
///
/// `breaks` are the rows (by index) above which a row of no transistors or
/// taps stands, between them and the row before: native placement's
/// passive rows and rows of cells, which are outside wells, as an NMOS row
/// is, and so end a run of rows in a well, as they are drawn: a well's taps
/// reach only the rows in their well, and a substrate tap the NMOS rows
/// across them.
///
/// `cells` says that the rows stand beside a passive row or a row of cells,
/// which a tap row may stand beside as a substrate tie: then rows of no
/// transistors are no problem, and each tap row of theirs is checked as a
/// tie (decisions/rows.md, "Taps are rows.").
pub fn native_problems(
    tech: &Tech,
    rows: &[CellRow],
    devices: &Devices,
    grounds: &Grounds,
    breaks: &BTreeSet<usize>,
    cells: bool,
) -> Vec<Problem> {
    let mut problems = Vec::new();
    let transistors: Vec<(usize, &Transistors)> = rows
        .iter()
        .enumerate()
        .filter_map(|(k, row)| match row {
            CellRow::Transistors(row) => Some((k, row)),
            CellRow::Taps(_) => None,
        })
        .collect();
    if transistors.is_empty() && !cells {
        problems.push(Problem::new(
            "",
            "no row has transistors",
            "list the schematic's MOSFETs in rows",
        ));
    }
    // Whether every transistor row names some, as many on each side if it
    // is mirrored, all drawable MOSFETs of the schematic and of one polarity.
    let mut drawable = true;
    for &(k, row) in &transistors {
        let path = path(k);
        let right = row.right.as_deref().unwrap_or_default();
        if row.left.is_empty() && right.is_empty() {
            problems.push(Problem::new(
                &path,
                "the row names no transistors",
                "name at least one, or leave the row out",
            ));
            drawable = false;
        } else if let Some(right) = &row.right
            && row.left.len() != right.len()
        {
            problems.push(Problem::new(
                &path,
                format!(
                    "the row names {} left of the axis and {} right of it",
                    count(row.left.len(), "transistor"),
                    right.len()
                ),
                "a mirrored row names as many on each side, each the mirror image of the one at \
                 the mirrored place, or right=None for a row that isn't mirrored",
            ));
            drawable = false;
        }
        if !is_sd(&row.sd) {
            problems.push(Problem::new(
                &path,
                format!("sd is {}", row.sd.literal()),
                "a row's sources and drains are \"up\" or \"down\"",
            ));
        }
        if row.dummies.whole().is_none() {
            problems.push(Problem::new(
                &path,
                format!("dummies is {}", row.dummies.literal()),
                "a row's dummies are a whole number from 0, the dummy fingers at each of its \
                 ends; 0 for none",
            ));
        }
        let found = row_devices(tech, row, devices);
        if !found.is_empty() {
            problems.extend(
                found
                    .into_iter()
                    .map(|(wrong, valid)| Problem::new(&path, wrong, valid)),
            );
            drawable = false;
        }
    }
    // A frame may hold rows of several classes (proposals/mosfet_classes.md,
    // step 6), but no passive row or row of cells beside a transistor of a
    // class with markers: the first such class names the frame's.
    let marked = transistors.iter().find_map(|&(_, row)| {
        row.names().find_map(|n| {
            let cls = devices.get(n)?.device_class.as_str();
            let entry = tech.mos_class_layout(cls)?;
            (!entry.markers.is_empty()).then_some((cls, entry))
        })
    });
    if cells && let Some((cls, entry)) = marked {
        let markers: Vec<&str> = entry.markers.iter().map(String::as_str).collect();
        let noun = if markers.len() == 1 {
            "marker"
        } else {
            "markers"
        };
        problems.push(Problem::new(
            "",
            format!(
                "a frame of {cls} transistors ({noun} {}) cannot also hold passive rows or rows \
                 of cells",
                and(&markers)
            ),
            "put passive rows and rows of cells in a frame of their own",
        ));
        drawable = false;
    }
    problems.extend(fingers(&transistors, devices));
    problems.extend(mirrored(&transistors, devices));
    if drawable && (!transistors.is_empty() || cells) {
        problems.extend(taps(tech, rows, devices, grounds, breaks));
    }
    problems
}

/// If the rows do not draw `device_class` on `tech`, returns `(wrong, valid)`
/// explaining why and which MOSFET classes the PDK's rows draw.
pub(crate) fn undrawable_class(
    tech: &Tech,
    name: &str,
    device_class: &str,
) -> Option<(String, String)> {
    if tech.draws_mos_class(device_class) {
        return None;
    }
    let drawable = tech.drawable_mos_classes();
    let valid = if drawable.is_empty() {
        "its rows draw no MOSFET class".to_string()
    } else {
        format!("its rows draw {}", and(&drawable))
    };
    let wrong = format!(
        "{name} is a {device_class} device, which {}'s layout rules give no layout",
        tech.name()
    );
    Some((wrong, valid))
}

/// What is wrong with the devices that `row` names, and what would be
/// valid: names that aren't drawable MOSFETs of the schematic, devices of
/// both polarities, and devices of more than one class.
fn row_devices(tech: &Tech, row: &Transistors, devices: &Devices) -> Vec<(String, String)> {
    let mut found = Vec::new();
    let names = once(row.names());
    for &name in &names {
        match devices.get(name) {
            None => {
                let mosfets = if devices.is_empty() {
                    "the schematic has no MOSFETs".to_string()
                } else {
                    let all: Vec<&str> = devices.keys().map(String::as_str).collect();
                    format!("the schematic's MOSFETs are {}", and(&all))
                };
                found.push((format!("{name} is not a MOSFET of the schematic"), mosfets));
            }
            Some(mosfet) => {
                if let Some(problem) = undrawable_class(tech, name, &mosfet.device_class) {
                    found.push(problem);
                }
            }
        }
    }
    let known: Vec<&String> = names
        .into_iter()
        .filter(|name| devices.contains_key(*name))
        .collect();
    if let Some(&first) = known.first() {
        let p = polarity(&devices[first]);
        if let Some(other) = known.iter().find(|n| polarity(&devices[**n]) != p) {
            found.push((
                format!(
                    "{first} is {} and {other} {}",
                    polarity_name(p),
                    polarity_name(polarity(&devices[*other]))
                ),
                "a row's transistors are all NMOS or all PMOS, so give them rows of their own"
                    .to_string(),
            ));
        }
        let c = &devices[first].device_class;
        if let Some(&other) = known.iter().find(|n| devices[**n].device_class != *c) {
            found.push((
                format!(
                    "{first} is a {c} device and {other} is a {} device",
                    devices[other].device_class
                ),
                "a row's transistors are all of one class; give each class a row of its own"
                    .to_string(),
            ));
        }
    }
    found
}

/// Each device's number of places in the rows, and the first row it is in,
/// in the order that the rows first name them.
fn places<'a>(transistors: &[(usize, &'a Transistors)]) -> InOrder<&'a String, (i64, usize)> {
    let mut found: InOrder<&String, (i64, usize)> = InOrder::default();
    for &(k, row) in transistors {
        for name in row.names() {
            found.setdefault(name, (0, k)).0 += 1;
        }
    }
    found
}

/// A device's fingers, fingers x multiplier.
fn total(mosfet: &Mosfet) -> i64 {
    i64::from(mosfet.fingers) * i64::from(mosfet.multiplier)
}

/// The devices whose fingers can't be split evenly between their places,
/// each at the first row it is in.
fn fingers(transistors: &[(usize, &Transistors)], devices: &Devices) -> Vec<Problem> {
    let places = places(transistors);
    let mut own: BTreeSet<&String> = BTreeSet::new();
    for &(_, row) in transistors {
        if let Some(right) = &row.right
            && row.left.len() == right.len()
        {
            own.extend(
                row.left
                    .iter()
                    .zip(right.iter().rev())
                    .filter(|(a, b)| a == b)
                    .map(|(a, _)| a),
            );
        }
    }
    let mut problems = Vec::new();
    for (name, (count, first)) in &places.0 {
        let Some(mosfet) = devices.get(*name) else {
            continue;
        };
        let total = total(mosfet);
        if total % count != 0 {
            problems.push(Problem::new(
                path(*first),
                format!(
                    "{name} has {}, which can't be split evenly between its {count} places in the \
                     rows",
                    count_i(total, "finger")
                ),
                split(total, *count, own.contains(name)),
            ));
        }
    }
    problems
}

/// What would split `total` fingers evenly, where `count` places don't;
/// `own` if the device is its own image in a mirrored row, which gives it
/// two places there.
fn split(total: i64, count: i64, own: bool) -> String {
    let divisors: Vec<i64> = (1..=total).filter(|d| total % d == 0).collect();
    if own && total % 2 != 0 {
        let fingers = if count == 2 {
            "an even number of fingers".to_string()
        } else {
            format!("a multiple of {count} fingers")
        };
        let start = format!(
            "as its own image in a mirrored row, it has an even number of places there, so give \
             it {fingers}"
        );
        let more: Vec<i64> = divisors.iter().copied().filter(|&d| d > count).collect();
        let Some(&next) = more.first() else {
            return start;
        };
        if next == count + 1 {
            return format!(
                "{start}, or {} place in a row without an axis",
                ordinal(next)
            );
        }
        return format!("{start}, or {next} places, some in rows without an axis");
    }
    let written: Vec<String> = divisors.iter().map(i64::to_string).collect();
    let written: Vec<&str> = written.iter().map(String::as_str).collect();
    let places = if divisors == [1] { "place" } else { "places" };
    format!(
        "give it a multiple of {count} fingers, or {} {places}",
        or(&written)
    )
}

/// 'a third', 'a fourth', ...: the article and ordinal of place n.
fn ordinal(n: i64) -> String {
    let word = match n {
        3 => "third".to_string(),
        4 => "fourth".to_string(),
        5 => "fifth".to_string(),
        6 => "sixth".to_string(),
        7 => "seventh".to_string(),
        n => format!("{n}th"),
    };
    if word.starts_with(['a', 'e']) {
        format!("an {word}")
    } else {
        format!("a {word}")
    }
}

/// The problems of the mirrored rows' pairs: a device mirrored to two, and
/// mirror images that differ in size or in fingers per place, each at the
/// row where it is found.
fn mirrored(transistors: &[(usize, &Transistors)], devices: &Devices) -> Vec<Problem> {
    let places = places(transistors);
    let places = |name: &String| places.get(&name).map_or(0, |(count, _)| *count);
    let mut found: InOrder<&String, &String> = InOrder::default();
    let mut seen: BTreeSet<(&String, &String)> = BTreeSet::new();
    let mut problems = Vec::new();
    for &(k, row) in transistors {
        let Some(right) = &row.right else {
            continue;
        };
        if row.left.len() != right.len() {
            continue;
        }
        let path = path(k);
        for (a, b) in row.left.iter().zip(right.iter().rev()) {
            let pairs: &[(&String, &String)] = if a == b { &[(a, b)] } else { &[(a, b), (b, a)] };
            for &(x, y) in pairs {
                let known = *found.setdefault(x, y);
                if known != y {
                    problems.push(Problem::new(
                        &path,
                        format!("{x} is mirrored to both {known} and {y}"),
                        "a device is mirrored to one other, or to itself on the axis",
                    ));
                }
            }
            let pair = if a <= b { (a, b) } else { (b, a) };
            if a == b || seen.contains(&pair) {
                continue;
            }
            let (Some(ma), Some(mb)) = (devices.get(a), devices.get(b)) else {
                continue;
            };
            seen.insert(pair);
            let differences = differences(ma, mb);
            if !differences.is_empty() {
                problems.push(Problem::new(
                    &path,
                    format!("{a} and {b} are mirror images but differ in size ({differences})"),
                    "mirrored places hold devices of one size, or one device on the axis",
                ));
                continue;
            }
            // Fingers that can't be split evenly are `fingers`' problem.
            let total = total(ma);
            let (pa, pb) = (places(a), places(b));
            let even = total % pa == 0 && total % pb == 0;
            if pa != pb && even {
                problems.push(Problem::new(
                    &path,
                    format!(
                        "{a} and {b} are mirror images but have {pa} and {pb} places in the \
                         rows, so {} and {} fingers per place",
                        total.div_euclid(pa),
                        total.div_euclid(pb)
                    ),
                    "give them as many places, so that mirrored places hold as many fingers",
                ));
            }
        }
    }
    problems
}

/// A length in nm as Python's format of its value in um with "g" writes it.
fn um(nm: i64) -> String {
    format_g(nm as f64 / 1000.0)
}

/// How two transistors differ in size, "" if they don't.
fn differences(a: &Mosfet, b: &Mosfet) -> String {
    let mut found = Vec::new();
    if a.cell != b.cell {
        found.push(format!("{} and {}", a.cell, b.cell));
    }
    if a.finger_width_nm != b.finger_width_nm {
        found.push(format!(
            "fingers {} and {} um wide",
            um(a.finger_width_nm),
            um(b.finger_width_nm)
        ));
    }
    if a.length_nm != b.length_nm {
        found.push(format!(
            "{} and {} um long",
            um(a.length_nm),
            um(b.length_nm)
        ));
    }
    if a.fingers != b.fingers {
        found.push(format!("{} and {} fingers", a.fingers, b.fingers));
    }
    if a.multiplier != b.multiplier {
        found.push(format!("multipliers {} and {}", a.multiplier, b.multiplier));
    }
    found.join(", ")
}

/// The ring of `rows` named `ring`, by its first tap row: its index.
fn ring_row(rows: &[CellRow], ring: &str) -> Option<usize> {
    rows.iter()
        .position(|row| matches!(row, CellRow::Taps(taps) if taps.ring == ring))
}

/// The problems of the rows' taps and bulks (see the module's
/// documentation), for rows whose devices are all core MOSFETs of the
/// schematic, each row's of one polarity; a run of rows in a well ends at
/// each of `breaks`.
fn taps(
    tech: &Tech,
    rows: &[CellRow],
    devices: &Devices,
    grounds: &Grounds,
    breaks: &BTreeSet<usize>,
) -> Vec<Problem> {
    // The polarities of the transistors on each bulk net.
    let mut polarities: BTreeMap<&str, BTreeSet<i32>> = BTreeMap::new();
    for row in rows {
        if let CellRow::Transistors(row) = row {
            for name in row.names() {
                let mosfet = &devices[name];
                polarities
                    .entry(mosfet.b.as_str())
                    .or_default()
                    .insert(polarity(mosfet));
            }
        }
    }
    let empty = BTreeSet::new();
    let on = |net: &str| polarities.get(net).unwrap_or(&empty);
    let mut problems = Vec::new();
    for (k, row) in rows.iter().enumerate() {
        let CellRow::Taps(row) = row else {
            continue;
        };
        let here = on(&row.net);
        if !row.around.is_empty() {
            // A second ring's taps are the other region's of the ring that
            // it surrounds, whatever transistors' bulk its net is, but not
            // the bulk of transistors of that region.
            let Some(CellRow::Taps(inner)) = ring_row(rows, &row.around).map(|j| &rows[j]) else {
                continue;
            };
            let both: Vec<i32> = here.intersection(on(&inner.net)).copied().collect();
            if let Some(&least) = both.first() {
                problems.push(Problem::new(
                    path(k),
                    format!(
                        "ring {} on {} surrounds ring {} on {}, but {} is the bulk of {} \
                         transistors too, as its ring's are",
                        quoted(&row.ring),
                        row.net,
                        quoted(&row.around),
                        inner.net,
                        row.net,
                        polarity_name(least)
                    ),
                    "a second ring is of the other region's taps: put it on a net of the other \
                     region, or on none's bulk",
                ));
            }
            continue;
        }
        if here.is_empty() && substrate_tie(&row.net, devices, grounds) {
            continue;
        }
        if here.is_empty() {
            let theirs = if polarities.is_empty() {
                "the rows have no transistors".to_string()
            } else {
                bulks_written(&polarities)
            };
            problems.push(Problem::new(
                path(k),
                format!("{} is the bulk of no transistor in the rows", row.net),
                format!(
                    "{theirs}; a tap row of no transistor's bulk ties the substrate, on a ground \
                     port of the module that no NMOS transistor's bulk differs from"
                ),
            ));
        } else if here.len() > 1 {
            problems.push(Problem::new(
                path(k),
                format!(
                    "{} is the bulk of both NMOS and PMOS transistors, so its taps would be both \
                     substrate and well taps",
                    row.net
                ),
                "the substrate is NMOS transistors' bulk and a well PMOS transistors', so give \
                 them different bulk nets",
            ));
        }
    }
    if !problems.is_empty() {
        return problems;
    }
    // Each row's kind, as `mos.Row.kind`, and whether it is in a well.
    let kinds = kinds(rows, devices);
    let wells: Vec<bool> = kinds.iter().map(|kind| in_well(kind)).collect();
    for (k, row) in rows.iter().enumerate() {
        let CellRow::Taps(row) = row else {
            continue;
        };
        if kinds[k] != "ntap" || !row.around.is_empty() {
            continue;
        }
        let (mut low, mut high) = (k, k);
        while low > 0 && wells[low - 1] && !breaks.contains(&low) {
            low -= 1;
        }
        while high + 1 < rows.len() && wells[high + 1] && !breaks.contains(&(high + 1)) {
            high += 1;
        }
        if !kinds[low..=high].contains(&"pmos") {
            let ended = if breaks.is_empty() {
                ""
            } else {
                ", with no passive row between them, which ends a well"
            };
            problems.push(Problem::new(
                path(k),
                format!(
                    "{} is the bulk of PMOS transistors, so these are a well's taps, but no PMOS \
                     row is in their well",
                    row.net
                ),
                format!("put the row next to a PMOS row, or to a well's taps next to one{ended}"),
            ));
        }
    }
    // Each row's bulk net, once each transistor row's devices share one.
    let mut bulks: Vec<&str> = Vec::new();
    for (k, row) in rows.iter().enumerate() {
        let row = match row {
            CellRow::Taps(taps) => {
                bulks.push(&taps.net);
                continue;
            }
            CellRow::Transistors(row) => row,
        };
        let names = once(row.names());
        let first = devices[names[0]].b.as_str();
        if let Some(other) = names.iter().find(|n| devices[**n].b != first) {
            problems.push(Problem::new(
                path(k),
                format!(
                    "{}'s bulk is {first} and {other}'s is {}",
                    names[0], devices[*other].b
                ),
                format!("a row's transistors share a bulk net, so give {other} a row of its own"),
            ));
        }
        bulks.push(first);
    }
    if !problems.is_empty() {
        return problems;
    }
    let checks: [&dyn Fn() -> Vec<Problem>; 5] = [
        &|| bodies(rows, &bulks, &wells, breaks),
        &|| reach(rows, &bulks, &wells, breaks),
        &|| butted(rows, &kinds, breaks),
        &|| rings(rows, &bulks),
        &|| classes(tech, rows, devices, &kinds, breaks),
    ];
    checks
        .iter()
        .map(|check| check())
        .find(|found| !found.is_empty())
        .unwrap_or_default()
}

/// The problems of the rows' guard rings (rows/declarations.py's `ring`):
/// each ring's two taps, its top and its bottom, and between them the rows
/// that it surrounds, each on its net, in no other ring; or, for a ring
/// around a ring (`Taps.around`), that ring alone. A passive row or a row of
/// cells in a ring the placement refuses where it stands among all the rows
/// (rows/native.rs's `ringless`), as these see the rows of transistors and
/// taps alone.
fn rings(rows: &[CellRow], bulks: &[&str]) -> Vec<Problem> {
    let mut problems = Vec::new();
    let mut at: InOrder<&str, Vec<usize>> = InOrder::default();
    for (k, row) in rows.iter().enumerate() {
        if let CellRow::Taps(taps) = row
            && !taps.ring.is_empty()
        {
            at.setdefault(&taps.ring, Vec::new()).push(k);
        }
    }
    let mut held: BTreeMap<usize, &str> = BTreeMap::new();
    for (name, taps) in &at.0 {
        let name = *name;
        if taps.len() != 2 {
            problems.push(Problem::new(
                path(taps[0]),
                format!("ring {} has {}", quoted(name), count(taps.len(), "tap row")),
                "a ring has two, its top and its bottom: state it with ring(...), which states \
                 both",
            ));
            continue;
        }
        let (top, bottom) = (taps[0], taps[1]);
        let CellRow::Taps(outer) = &rows[top] else {
            unreachable!("a ring's rows are taps");
        };
        if !outer.around.is_empty() {
            let ringed = |row: &CellRow| matches!(row, CellRow::Taps(t) if t.ring == outer.around);
            if !(ringed(&rows[top + 1]) && ringed(&rows[bottom - 1])) {
                problems.push(Problem::new(
                    path(top),
                    format!(
                        "ring {} surrounds ring {}, but other rows stand between them",
                        quoted(name),
                        quoted(&outer.around)
                    ),
                    "a ring around a ring surrounds it alone: state it with ring(tap(...), \
                     *ring(...), tap(...), name=...)",
                ));
            }
            continue;
        }
        for k in top + 1..bottom {
            if let Some(other) = held.get(&k) {
                problems.push(Problem::new(
                    path(k),
                    format!("the row is in rings {} and {}", quoted(other), quoted(name)),
                    "rings stand apart: end one before the other begins",
                ));
            }
            held.insert(k, name);
            if bulks[k] != bulks[top] {
                let what = match rows[k] {
                    CellRow::Taps(_) => "taps are",
                    CellRow::Transistors(_) => "bulk is",
                };
                problems.push(Problem::new(
                    path(k),
                    format!(
                        "the row is in ring {} on {}, but its {what} {}",
                        quoted(name),
                        bulks[top],
                        bulks[k]
                    ),
                    "a ring surrounds rows on its net, of the transistors whose bulk it is and \
                     their taps: put the row outside it",
                ));
            }
        }
        for k in [top, bottom] {
            if let Some(other) = held.get(&k) {
                problems.push(Problem::new(
                    path(k),
                    format!("ring {}'s tap is in ring {}", quoted(name), quoted(other)),
                    "rings stand apart: end one before the other begins",
                ));
            }
        }
    }
    problems
}

/// The implant of a row of `kind`.
fn implant(kind: &str) -> &'static str {
    match kind {
        "nmos" | "ntap" => "n+",
        _ => "p+",
    }
}

/// A butted row next to a row of its implant, of transistors or taps, or
/// to another butted row, above or below it with no passive row between
/// them (`breaks`).
fn butted(rows: &[CellRow], kinds: &[&str], breaks: &BTreeSet<usize>) -> Vec<Problem> {
    let is_butted = |row: &CellRow| matches!(row, CellRow::Transistors(row) if row.butted.truthy());
    let mut problems = Vec::new();
    for (k, row) in rows.iter().enumerate() {
        if !is_butted(row) {
            continue;
        }
        let near: Vec<usize> = [k.checked_sub(1), Some(k + 1)]
            .into_iter()
            .flatten()
            .filter(|&j| j < rows.len() && !breaks.contains(&j.max(k)))
            .collect();
        let same: Vec<usize> = near
            .iter()
            .copied()
            .filter(|&j| implant(kinds[j]) == implant(kinds[k]))
            .collect();
        let other: Vec<usize> = near
            .iter()
            .copied()
            .filter(|&j| is_butted(&rows[j]))
            .collect();
        if let Some(&j) = other.first()
            && same.is_empty()
        {
            problems.push(Problem::new(
                path(k),
                format!(
                    "the row is butted, and so is rows[{j}] next to it, whose taps' implant \
                     would meet its own beside its taps"
                ),
                "put a tap row between two butted rows, or butt one of them",
            ));
        }
        if let Some(&j) = same.first() {
            problems.push(Problem::new(
                path(k),
                format!(
                    "the row is butted, and rows[{j}] next to it is a {} row, of its {} implant",
                    kinds[j],
                    implant(kinds[k])
                ),
                "a butted row's neighbours are rows of the other implant, as its taps' are, or a \
                 passive row: put a tap row of its bulk or a row of the other polarity between \
                 them",
            ));
        }
    }
    problems
}

/// The transistors' bulk nets, with their polarities: what a tap row may
/// be of.
fn bulks_written(polarities: &BTreeMap<&str, BTreeSet<i32>>) -> String {
    let named: Vec<String> = polarities
        .iter()
        .map(|(net, polarities)| {
            let names: Vec<&str> = polarities.iter().map(|p| polarity_name(*p)).collect();
            format!("{net} ({})", names.join(" and "))
        })
        .collect();
    if named.len() == 1 {
        return format!("theirs is {}", named[0]);
    }
    let named: Vec<&str> = named.iter().map(String::as_str).collect();
    format!("theirs are {}", and(&named))
}

/// The rows that don't share their body's bulk net: each run of rows in a
/// well, which each of `breaks` ends, is a body, and so are all the rows
/// outside wells, on the substrate; the first row of each, from the top,
/// gives its net.
fn bodies(
    rows: &[CellRow],
    bulks: &[&str],
    wells: &[bool],
    breaks: &BTreeSet<usize>,
) -> Vec<Problem> {
    let mut bodies: Vec<Vec<usize>> = vec![(0..rows.len()).filter(|&k| !wells[k]).collect()];
    for k in 0..rows.len() {
        if wells[k] {
            if k > 0 && wells[k - 1] && !breaks.contains(&k) {
                bodies.last_mut().expect("a body").push(k);
            } else {
                bodies.push(vec![k]);
            }
        }
    }
    let mut problems = Vec::new();
    for (b, body) in bodies.iter().enumerate() {
        for &k in body.iter().skip(1) {
            if bulks[k] == bulks[body[0]] {
                continue;
            }
            let others: BTreeSet<&str> = body
                .iter()
                .map(|&j| bulks[j])
                .filter(|&net| net != bulks[k])
                .collect();
            let others = and(&others.into_iter().collect::<Vec<_>>());
            let (wrong, valid) = if b > 0 {
                (
                    format!(
                        "the rows in a well share a bulk net, and this row's is {} where the \
                         others' in its well are {others}",
                        bulks[k]
                    ),
                    "put a row that isn't in a well between them",
                )
            } else {
                (
                    format!(
                        "the rows outside wells are all on the substrate, so they share a bulk \
                         net, and this row's is {} where the others' are {others}",
                        bulks[k]
                    ),
                    match rows[k] {
                        CellRow::Transistors(_) => "give its transistors the others' bulk",
                        CellRow::Taps(_) => "make it a row of the others' taps, or leave it out",
                    },
                )
            };
            problems.push(Problem::new(path(k), wrong, valid));
        }
    }
    problems
}

/// The transistor rows that no tap row of their bulk reaches: for NMOS, one
/// outside wells with no row in a well between them; for PMOS, one in their
/// well, which each of `breaks` ends.
fn reach(
    rows: &[CellRow],
    bulks: &[&str],
    wells: &[bool],
    breaks: &BTreeSet<usize>,
) -> Vec<Problem> {
    let mut problems = Vec::new();
    for (k, row) in rows.iter().enumerate() {
        if !matches!(row, CellRow::Transistors(_)) {
            continue;
        }
        let reached = rows.iter().enumerate().any(|(j, other)| {
            let (low, high) = (j.min(k), j.max(k));
            matches!(other, CellRow::Taps(taps) if taps.net == bulks[k])
                && (low + 1..high).all(|m| wells[m] == wells[k])
                && !(wells[k] && (low + 1..=high).any(|m| breaks.contains(&m)))
        });
        if reached {
            continue;
        }
        let tap = taps_repr(&Taps::on(bulks[k]));
        let (wrong, valid) = if wells[k] {
            let mut valid =
                format!("add {tap} in their well, next to this row or to another in it");
            if !breaks.is_empty() {
                valid += ", with no passive row between them, which ends a well";
            }
            (
                format!("no {tap} row reaches these PMOS transistors' bulk in their well"),
                valid,
            )
        } else {
            (
                format!(
                    "no {tap} row reaches these NMOS transistors' bulk without crossing a well"
                ),
                format!("add {tap} with no row in a well between it and this row"),
            )
        };
        problems.push(Problem::new(path(k), wrong, valid));
    }
    problems
}

// --- Classes within a frame --------------------------------------------------

/// Each row's kind, as `mos.Row.kind` names it: a row of transistors
/// "nmos" or "pmos", by its first's polarity; a tap row "ptap" where it is
/// the bulk of NMOS transistors or a substrate tie, of no transistor's
/// bulk and no ring's around a ring, else "ntap"; and a ring around a ring
/// the other of the ring's that it surrounds.
pub fn kinds(rows: &[CellRow], devices: &Devices) -> Vec<&'static str> {
    let mut polarities: BTreeMap<&str, BTreeSet<i32>> = BTreeMap::new();
    for row in rows {
        if let CellRow::Transistors(row) = row {
            for mosfet in row.names().filter_map(|n| devices.get(n)) {
                polarities
                    .entry(mosfet.b.as_str())
                    .or_default()
                    .insert(polarity(mosfet));
            }
        }
    }
    let empty = BTreeSet::new();
    let on = |net: &str| polarities.get(net).unwrap_or(&empty);
    let mut kinds: Vec<&'static str> = rows
        .iter()
        .map(|row| match row {
            CellRow::Taps(taps) => {
                let tie = on(&taps.net).is_empty() && taps.around.is_empty();
                if tie || on(&taps.net).contains(&(Polarity::NMOS as i32)) {
                    "ptap"
                } else {
                    "ntap"
                }
            }
            CellRow::Transistors(row) => match row.names().find_map(|n| devices.get(n)) {
                Some(m) if polarity(m) != Polarity::NMOS as i32 => "pmos",
                _ => "nmos",
            },
        })
        .collect();
    for (k, row) in rows.iter().enumerate() {
        if let CellRow::Taps(taps) = row
            && !taps.around.is_empty()
            && let Some(inner) = ring_row(rows, &taps.around)
        {
            kinds[k] = if kinds[inner] == "ptap" {
                "ntap"
            } else {
                "ptap"
            };
        }
    }
    kinds
}

/// Each ring of `rows` by its name, its top tap row and its bottom, and the
/// ring that it surrounds, "" for none, in the order of their top rows.
fn ring_spans(rows: &[CellRow]) -> Vec<(&str, usize, usize, &str)> {
    let mut at: InOrder<&str, Vec<usize>> = InOrder::default();
    for (k, row) in rows.iter().enumerate() {
        if let CellRow::Taps(taps) = row
            && !taps.ring.is_empty()
        {
            at.setdefault(&taps.ring, Vec::new()).push(k);
        }
    }
    at.0.iter()
        .filter(|(_, taps)| taps.len() == 2)
        .map(|(name, taps)| {
            let around = match &rows[taps[0]] {
                CellRow::Taps(t) => t.around.as_str(),
                CellRow::Transistors(_) => "",
            };
            (*name, taps[0], taps[1], around)
        })
        .collect()
}

/// The rows' units, top down, each by its first row and its last
/// (proposals/mosfet_classes.md, "Step 6 design", rule 1): each ring that
/// no other ring surrounds, from its top tap row to its bottom, a ring
/// around a ring with the ring that it surrounds; every other row alone.
pub fn units(rows: &[CellRow]) -> Vec<(usize, usize)> {
    let spans = ring_spans(rows);
    let outermost: Vec<(usize, usize)> = spans
        .iter()
        .filter(|(_, top, bottom, _)| {
            !spans
                .iter()
                .any(|(_, t, b, _)| *t < *top && *bottom < *b)
        })
        .map(|(_, top, bottom, _)| (*top, *bottom))
        .collect();
    let mut found = Vec::new();
    let mut k = 0;
    while k < rows.len() {
        match outermost.iter().find(|(top, _)| *top == k) {
            Some(&(top, bottom)) => {
                found.push((top, bottom));
                k = bottom + 1;
            }
            None => {
                found.push((k, k));
                k += 1;
            }
        }
    }
    found
}

/// Each row's connected n-well, by an index from 0 in the order of their
/// first rows, None for a row outside wells: a run of consecutive rows in
/// wells, which each of `breaks` ends, and the two runs that hold the top
/// and the bottom tap rows of a ring of a well's taps around a ring, whose
/// annulus joins them, one (proposals/mosfet_classes.md, "Step 6 design").
pub fn connected_wells(
    rows: &[CellRow],
    kinds: &[&str],
    breaks: &BTreeSet<usize>,
) -> Vec<Option<usize>> {
    let mut run: Vec<Option<usize>> = vec![None; rows.len()];
    let mut runs = 0;
    for k in 0..rows.len() {
        if !in_well(kinds[k]) {
            continue;
        }
        run[k] = match k.checked_sub(1).and_then(|j| run[j]) {
            Some(id) if !breaks.contains(&k) => Some(id),
            _ => {
                runs += 1;
                Some(runs - 1)
            }
        };
    }
    // The runs that an annulus joins, by a union of their indices.
    let mut parent: Vec<usize> = (0..runs).collect();
    fn root(parent: &mut [usize], mut id: usize) -> usize {
        while parent[id] != id {
            parent[id] = parent[parent[id]];
            id = parent[id];
        }
        id
    }
    for (_, top, bottom, around) in ring_spans(rows) {
        if around.is_empty() || kinds[top] != "ntap" {
            continue;
        }
        if let (Some(a), Some(b)) = (run[top], run[bottom]) {
            let (a, b) = (root(&mut parent, a), root(&mut parent, b));
            parent[a.max(b)] = a.min(b);
        }
    }
    let mut renumbered: BTreeMap<usize, usize> = BTreeMap::new();
    run.iter()
        .map(|id| {
            let id = root(&mut parent, (*id)?);
            let next = renumbered.len();
            Some(*renumbered.entry(id).or_insert(next))
        })
        .collect()
}

/// The markers of a MOSFET class's layout entry, sorted; none for a class
/// that has no entry or whose entry names none.
fn class_markers(tech: &Tech, device_class: &str) -> Vec<String> {
    let mut markers = tech
        .mos_class_layout(device_class)
        .map(|entry| entry.markers.clone())
        .unwrap_or_default();
    markers.sort();
    markers
}

/// The first device of the rows from `first` to `last` of `rows` that are
/// rows of transistors, with its class.
fn first_device<'a>(
    rows: &'a [CellRow],
    devices: &'a Devices,
    first: usize,
    last: usize,
) -> Option<(&'a str, &'a str)> {
    rows[first..=last].iter().find_map(|row| match row {
        CellRow::Transistors(t) => t
            .names()
            .find_map(|n| Some((n.as_str(), devices.get(n)?.device_class.as_str()))),
        CellRow::Taps(_) => None,
    })
}

/// The MOSFET markers over each row of `rows`, sorted, top down, as rules 1
/// to 4 of proposals/mosfet_classes.md's "Step 6 design" give them, for
/// rows that the rows' checks pass: a unit of transistors stands under its
/// class's markers; a tap row outside rings under those that the nearest
/// units of transistors above it and below it both stand under, or under
/// the one's where it has one, the nearest with a row in its own connected
/// well for a well's tap row, the nearest in the frame for a substrate
/// tap row; and every row of a unit under the unit's.
pub fn row_markers(
    tech: &Tech,
    rows: &[CellRow],
    devices: &Devices,
    breaks: &BTreeSet<usize>,
) -> Vec<Vec<String>> {
    let kinds = kinds(rows, devices);
    let wells = connected_wells(rows, &kinds, breaks);
    let units = units(rows);
    let of_unit: Vec<Option<Vec<String>>> = units
        .iter()
        .map(|&(first, last)| {
            first_device(rows, devices, first, last).map(|(_, cls)| class_markers(tech, cls))
        })
        .collect();
    let mut found = vec![Vec::new(); rows.len()];
    for (u, &(first, last)) in units.iter().enumerate() {
        let markers = match &of_unit[u] {
            Some(markers) => markers.clone(),
            None => {
                let well = wells[first];
                let reaches = |v: usize| {
                    of_unit[v].is_some()
                        && (well.is_none()
                            || (units[v].0..=units[v].1).any(|j| wells[j] == well))
                };
                let above = (0..u).rev().find(|&v| reaches(v));
                let below = (u + 1..units.len()).find(|&v| reaches(v));
                match (above, below) {
                    (Some(a), Some(b)) => {
                        let (a, b) = (
                            of_unit[a].as_ref().expect("a unit of transistors"),
                            of_unit[b].as_ref().expect("a unit of transistors"),
                        );
                        a.iter().filter(|m| b.contains(m)).cloned().collect()
                    }
                    (Some(one), None) | (None, Some(one)) => {
                        of_unit[one].clone().expect("a unit of transistors")
                    }
                    (None, None) => Vec::new(),
                }
            }
        };
        for row in found.iter_mut().take(last + 1).skip(first) {
            row.clone_from(&markers);
        }
    }
    found
}

/// The problems of the rows' classes within a frame
/// (proposals/mosfet_classes.md, "Step 6 design"): a ring around no row of
/// transistors, which leaves its columns no row to stand beside; a ring
/// around rows of two classes, whose rows are one unit under one class's
/// markers; and two units of transistors of one connected well under
/// different markers with `own_wells`, which keep their PMOS in wells of
/// their own, as the rows treat two bulk nets in one well (`bodies`).
fn classes(
    tech: &Tech,
    rows: &[CellRow],
    devices: &Devices,
    kinds: &[&str],
    breaks: &BTreeSet<usize>,
) -> Vec<Problem> {
    let mut problems = Vec::new();
    for (name, top, bottom, around) in ring_spans(rows) {
        if !around.is_empty() {
            continue;
        }
        let mut seen: Option<(&str, &str)> = None;
        for row in &rows[top + 1..bottom] {
            let CellRow::Transistors(t) = row else {
                continue;
            };
            for n in t.names() {
                let Some(m) = devices.get(n) else { continue };
                match seen {
                    None => seen = Some((n, m.device_class.as_str())),
                    Some((first, cls)) if cls != m.device_class => {
                        problems.push(Problem::new(
                            path(top),
                            format!(
                                "ring {} surrounds {first}, a {cls} device, and {n}, a {} device",
                                quoted(name),
                                m.device_class
                            ),
                            "a ring's rows are of one class: give each class a ring of its own, \
                             or put one class's rows outside it",
                        ));
                        break;
                    }
                    Some(_) => {}
                }
            }
        }
        if seen.is_none() {
            problems.push(Problem::new(
                path(top),
                format!("ring {} surrounds no row of transistors", quoted(name)),
                "a ring surrounds rows of transistors and their taps",
            ));
        }
    }
    if !problems.is_empty() {
        return problems;
    }
    let wells = connected_wells(rows, kinds, breaks);
    let own = |cls: &str| -> Vec<String> {
        class_markers(tech, cls)
            .into_iter()
            .filter(|m| tech.mos_marker(m).is_some_and(|marker| marker.own_wells))
            .collect()
    };
    let units = units(rows);
    let mut first_of: BTreeMap<usize, (&str, &str)> = BTreeMap::new();
    for &(first, last) in &units {
        let Some((device, cls)) = first_device(rows, devices, first, last) else {
            continue;
        };
        let held: BTreeSet<usize> = (first..=last).filter_map(|k| wells[k]).collect();
        for well in held {
            let Some(&(other, other_cls)) = first_of.get(&well) else {
                first_of.insert(well, (device, cls));
                continue;
            };
            let (a, b) = (own(other_cls), own(cls));
            if a == b {
                continue;
            }
            let differ: Vec<&str> = a
                .iter()
                .filter(|m| !b.contains(m))
                .chain(b.iter().filter(|m| !a.contains(m)))
                .map(String::as_str)
                .collect();
            let verb = if differ.len() == 1 { "keeps" } else { "keep" };
            let row = (first..=last)
                .find(|&k| matches!(rows[k], CellRow::Transistors(_)))
                .unwrap_or(first);
            problems.push(Problem::new(
                path(row),
                format!(
                    "{other} is a {other_cls} device and {device} a {cls} device, whose rows \
                     would share an n-well, and {} {verb} its PMOS in wells of their own",
                    and(&differ)
                ),
                "put a row outside wells between them, an NMOS row or a substrate tap row, and \
                 give each well its taps",
            ));
            return problems;
        }
    }
    problems
}

// --- Messages -----------------------------------------------------------------

fn count(n: usize, word: &str) -> String {
    count_i(n as i64, word)
}

fn count_i(n: i64, word: &str) -> String {
    if n == 1 {
        format!("{n} {word}")
    } else {
        format!("{n} {word}s")
    }
}

/// `items` joined as a list in prose, "a, b and c"; "" for none.
fn and(items: &[&str]) -> String {
    joined(items, "and")
}

/// `items` joined as a choice in prose, "a, b or c"; "" for none.
fn or(items: &[&str]) -> String {
    joined(items, "or")
}

fn joined(items: &[&str], word: &str) -> String {
    match items {
        [] => String::new(),
        [one] => one.to_string(),
        [rest @ .., last] => format!("{} {word} {last}", rest.join(", ")),
    }
}

#[cfg(test)]
#[path = "checking_tests.rs"]
mod tests;
