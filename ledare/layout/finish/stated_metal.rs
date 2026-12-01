// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The checks of the metal that a cell's statements state, the stated metal:
//! rows kept clear of other nets' metal (`uncleared_rows`), nets kept apart
//! (`unspaced_nets`) and nets' wires drawn wide (`narrow_wires`), with the kind
//! of a row's declaration that the statements' checks read (`row_kind`).
//!
//! The words, orders and corners are the Python's: a statement named by
//! its words, which the caller gives where a problem is written alone
//! (`words`, its `str`, as the Python's f-string read it), nets sorted by
//! their names, a layer's nearest pair and its narrowest wire named as the
//! Python's `min` and stable `sorted` chose them, and what the rules, a
//! via's pads or a statement's rows raised where the Python raised it, in
//! the order in which the Python read them: a rule's error
//! (`Refusal::Drawn`), a layer that isn't a metal (`Refusal::Value`), an
//! edge past 64 bits (`Refusal::Overflow`), and the rows' errors as MR 1's
//! checks give them.
//!
//! Where the Python compared every shape with every other of a net's, or
//! of two sets', these find the pairs that come near each other by a sweep
//! of their boxes (the crate's `index::meeting`), and group a pad's cuts by
//! the near ones alone, so that a cell's many shapes cost what they hold
//! and the pairs of them that meet, whatever their sizes and places; the
//! Python's answers and errors are unchanged, as each reads what reaches
//! its outcome.

use std::collections::{BTreeMap, BTreeSet, HashMap};

use circuit_rust_proto::ledare::Mosfet;
use devices::primitives::{self, Stack};
use geometry::Rect;
use rows::native::own_nets_of;
use statements::{Cleared, NoRows, Row as StatedRow, RowKind, Spaced, Widened};
use tech::Tech;

use crate::index::{Corners, meeting, near};
use crate::{Refusal, Shape, Words, bands, inside, plural, um, um_wide};

/// What a row's own nets are of, which `Cell` gives: the rows' crate's.
pub use rows::native::Own;

/// The class of a native row's declaration (rows/native.py's `Native`),
/// which `row_kind` reads.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Declared {
    Transistors,
    Taps,
    Resistors,
    Capacitors,
    CapacitorUnits,
    Diodes,
    Instances,
}

/// The kind of a row of `declared` as the statements' checks read it
/// (`RowKind::named`): "transistors", "resistors", "capacitors" of a row of
/// a capacitor or of its units, "diodes", or "taps" of any other, a row of
/// taps or of cells (`row_kind`).
pub fn row_kind(declared: Declared) -> &'static str {
    match declared {
        Declared::Transistors => "transistors",
        Declared::Resistors => "resistors",
        Declared::Capacitors | Declared::CapacitorUnits => "capacitors",
        Declared::Diodes => "diodes",
        Declared::Taps | Declared::Instances => "taps",
    }
}

/// A row of transistors or taps, as `uncleared_rows` reads its
/// declaration: its name, and what its own nets are of (`Own`), a row of
/// transistors' devices or a row of taps' net.
#[derive(Clone, Debug)]
pub struct Cell<'a> {
    pub name: &'a str,
    pub own: Own<'a>,
}

/// A shape of the cell's, as the metal's checks read it: its layer,
/// rectangle and net, "" for none, whether it is a strip that G13's
/// relaxed rules drew (`Shape.relaxed_strip`), which no width sizes, and
/// whether its layer's name and its net's are valid Unicode text, as a
/// Rust str holds them (`layer_read`, `net_read`). Of a name that isn't,
/// the text here is "", and the checks read it as the Python compared it:
/// equal to no name that a check reads; and where the Python read it
/// further, a check refuses it (`Refusal::UnreadableLayer`,
/// `Refusal::UnreadableNet`).
#[derive(Clone, Copy, Debug)]
pub struct Metal<'a> {
    pub layer: &'a str,
    pub rect: Rect,
    pub net: &'a str,
    pub relaxed_strip: bool,
    pub layer_read: bool,
    pub net_read: bool,
}

/// How far apart two rectangles are, along x or along y, whichever is
/// more: negative if they overlap (`_apart`), exactly.
fn apart(r: &Rect, s: &Rect) -> i128 {
    let (r, s) = (wide(r), wide(s));
    (s[0] - r[2])
        .max(r[0] - s[2])
        .max(s[1] - r[3])
        .max(r[1] - s[3])
}

/// A rectangle's edges, x0, y0, x1, y1, in 128 bits.
fn wide(r: &Rect) -> [i128; 4] {
    [r.x0, r.y0, r.x1, r.y1].map(i128::from)
}

/// `(x0, y0)-(x1, y1)` in um (`_box`).
fn boxed(r: &Rect) -> String {
    format!("({}, {})-({}, {})", um(r.x0), um(r.y0), um(r.x1), um(r.y1))
}

/// The lesser and the greater of a rectangle's width and height, exactly.
fn sides(r: &Rect) -> (i128, i128) {
    let (width, height) = r.spans();
    (width.min(height), width.max(height))
}

/// How the Python read a statement's words: as an f-string formats it
/// (`format(statement, "")`), or by `str(statement)`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Asked {
    Formatted,
    Str,
}

/// A part of a problem's words: text, a statement's own words, by its
/// place, or the net of the metal's shape at this place, as the caller
/// holds them, so that a name that isn't valid Unicode is written as the
/// Python wrote it (`uncleared_rows`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Part {
    Text(String),
    Statement(usize),
    Net(usize),
}

/// How the shapes within `rows`, the extent of native rows `cells` (from the
/// top down), break `statements`: for each, the nets that aren't its rows' own
/// (`own_nets`) whose shapes on any of `layers` cross its span: in y its rows,
/// the bands of the first to the last (`bands`), and in x the extent of their
/// diffusion. A picture may draw metal of any layer over its rows, so `finish`
/// keeps the span clear of every conductor that cuts join ("li" on SKY130, and
/// the metals). The rows are found in `shapes`, the cell's own,
/// and the metal that crosses them in `metal`, if given: the blocks placed in
/// the cell too, whose diffusion isn't the rows'. If the bands aren't as many
/// as the rows, the rows can't be found, and that is the problem.
///
/// Of `shapes`, their layers and rectangles are read alone. A statement whose
/// rows can't be named is a problem as the statements' `cleared_rows` words it,
/// after the statement's own words. Each problem is its parts (`Part`).
/// `words(k, how)` asks statement `k`'s words where and as the Python read
/// them: where its rows can't be named, as the binding's f-string formatted
/// them (`Asked::Formatted`), and else before its span is read, by `str`, as
/// the Python's call of `_crossed` read them (`Asked::Str`). A crossing net
/// whose name isn't valid Unicode is written as the caller holds it, sorted
/// among the others by its code points, which `points(i)` gives of the metal's
/// shape `i`.
#[allow(clippy::too_many_arguments)]
pub fn uncleared_rows<E>(
    shapes: &[Shape<'_>],
    rows: &Rect,
    cells: &[Cell<'_>],
    statements: &[Cleared],
    devices: &[(String, Mosfet)],
    layers: &[&str],
    metal: &[Metal<'_>],
    points: &dyn Fn(usize) -> Result<Vec<u32>, E>,
    words: &mut dyn FnMut(usize, Asked) -> Result<(), E>,
) -> Result<Vec<Vec<Part>>, Refusal<E>> {
    if statements.is_empty() {
        return Ok(Vec::new());
    }
    let found = bands(shapes, rows);
    if found.len() != cells.len() {
        return Ok(vec![vec![Part::Text(format!(
            "the rows' diffusion and taps are in {} bands from y = {} to {} um, but {} rows \
             are placed, so the rows kept clear can't be found",
            found.len(),
            um(rows.y0),
            um(rows.y1),
            cells.len()
        ))]]);
    }
    let named: Vec<StatedRow> = (cells.iter())
        .map(|cell| StatedRow {
            name: cell.name.to_owned(),
            frame: String::new(),
            kind: match cell.own {
                Own::Taps(_) => RowKind::Taps,
                Own::Transistors(_) => RowKind::Transistors,
            },
        })
        .collect();
    let by_name: HashMap<&str, &Mosfet> = devices.iter().map(|(n, m)| (n.as_str(), m)).collect();
    let mut problems = Vec::new();
    for (k, statement) in statements.iter().enumerate() {
        let (first, last) = match statements::cleared_rows(statement, &named) {
            Err(NoRows) => return Err(Refusal::Index(NoRows::WORDS)),
            Ok(Err(why)) => {
                words(k, Asked::Formatted).map_err(Refusal::Raised)?;
                problems.push(vec![Part::Statement(k), Part::Text(format!(": {why}"))]);
                continue;
            }
            Ok(Ok(held)) => held,
        };
        let nets = own_nets_of(cells[first..=last].iter().map(|c| c.own.clone()), |name| {
            by_name.get(name).copied()
        });
        // The statement's words, which the Python's call of `_crossed`
        // read; then its rows' bands, from the top: the first's top to the
        // last's bottom.
        words(k, Asked::Str).map_err(Refusal::Raised)?;
        let band = Rect::checked(rows.x0, found[last].0, rows.x1, found[first].1)?;
        let diffusion = (shapes.iter())
            .filter(|s| s.layer == "diff" && inside(&s.rect, &band))
            .map(|s| s.rect);
        let Some(extent) = Rect::bounding(diffusion) else {
            problems.push(vec![
                Part::Statement(k),
                Part::Text(format!(
                    ": its rows, from y = {} to {} um, have no diffusion",
                    um(band.y0),
                    um(band.y1)
                )),
            ]);
            continue;
        };
        let span = Rect::checked(extent.x0, band.y0, extent.x1, band.y1)?;
        // By layer, the crossing nets, each once by its code points, as
        // Python's set held them and its `sorted` ordered them.
        let mut crossing: HashMap<&str, BTreeMap<Vec<u32>, Part>> = HashMap::new();
        for (i, s) in metal.iter().enumerate() {
            if !s.layer_read || !layers.contains(&s.layer) {
                continue;
            }
            if s.net_read && nets.contains(s.net) || !s.rect.overlaps(&span) {
                continue;
            }
            let (key, part) = if !s.net_read {
                (points(i).map_err(Refusal::Raised)?, Part::Net(i))
            } else {
                let net = if s.net.is_empty() { "no net" } else { s.net };
                (
                    net.chars().map(u32::from).collect(),
                    Part::Text(net.to_owned()),
                )
            };
            crossing
                .entry(s.layer)
                .or_default()
                .entry(key)
                .or_insert(part);
        }
        if crossing.is_empty() {
            continue;
        }
        let mut problem = vec![Part::Statement(k), Part::Text(": ".to_owned())];
        let listed = layers
            .iter()
            .filter_map(|layer| crossing.get(layer).map(|nets| (layer, nets)));
        for (n, (layer, nets)) in listed.enumerate() {
            let and = if n == 0 { "" } else { " and " };
            problem.push(Part::Text(format!("{and}{layer} of ")));
            for (m, net) in nets.values().enumerate() {
                if m > 0 {
                    problem.push(Part::Text(" and ".to_owned()));
                }
                problem.push(net.clone());
            }
        }
        problem.push(Part::Text(format!(
            " crosses its span, its rows' diffusion from x = {} to {} um and its rows from y = {} \
             to {} um, where only its own nets' metal may",
            um(span.x0),
            um(span.x1),
            um(span.y0),
            um(span.y1)
        )));
        problems.push(problem);
    }
    Ok(problems)
}

/// The metals of `tech`, its descriptor's, as `Tech.metals` holds them.
fn metals(tech: &Tech) -> &[String] {
    &tech.pdk().layout.metals
}

/// A rule's error, as Python's `Tech` raised it.
fn rules<E>(error: tech::Error) -> Refusal<E> {
    Refusal::Drawn(devices::Error::Tech(error))
}

/// The rectangles of `metal` on `layer` of `nets`' each, with their nets,
/// by layer and net (`by`), each net once, as Python's `in` reads a set.
fn of_nets<'a>(
    by: &HashMap<(&str, &str), Vec<Rect>>,
    layer: &str,
    nets: &'a [String],
) -> Vec<(Rect, &'a str)> {
    let mut seen: BTreeSet<&str> = BTreeSet::new();
    let mut found = Vec::new();
    for net in nets {
        if seen.insert(net)
            && let Some(rects) = by.get(&(layer, net.as_str()))
        {
            found.extend(rects.iter().map(|r| (*r, net.as_str())));
        }
    }
    found
}

/// How the cell's `shapes` break `statements`: on each metal from "m2" up,
/// every shape of a net of one set is at least `times` the layer's least
/// spacing (`least_spacing`) from every shape of a net of the other, edge to
/// edge, along x or along y, as the lowering's separation proof measures it, so
/// that what the proof keeps apart holds here. The rows' own metal is "m1" and
/// below, which the statement doesn't reach; a placed block's metal is the
/// cell's, by the nets that the cell names. A set without metal from "m2" up is
/// a problem too, and so are two sets with metal on no layer alike, as the
/// statement would keep nothing apart. Each layer's nearest pair is named, with
/// how many other pairs are too near there.
///
/// `words(k)` gives statement `k`'s words.
pub fn unspaced_nets<E>(
    tech: &Tech,
    shapes: &[Metal<'_>],
    statements: &[Spaced],
    words: &mut Words<'_, E>,
) -> Result<Vec<String>, Refusal<E>> {
    let upper: &[String] = metals(tech).get(1..).unwrap_or_default();
    let mut by: HashMap<(&str, &str), Vec<Rect>> = HashMap::new();
    for s in shapes {
        // A name that isn't valid Unicode, which Python's `==` and `in`
        // found equal to none of the statements' or the metals'.
        if !s.layer_read || !s.net_read {
            continue;
        }
        if upper.iter().any(|layer| layer == s.layer) {
            by.entry((s.layer, s.net)).or_default().push(s.rect);
        }
    }
    let mut problems = Vec::new();
    for (k, statement) in statements.iter().enumerate() {
        let sets = [&statement.a, &statement.b];
        let on: Vec<[Vec<(Rect, &str)>; 2]> = (upper.iter())
            .map(|layer| sets.map(|nets| of_nets(&by, layer, nets)))
            .collect();
        let bare: Vec<&Vec<String>> = (sets.iter().enumerate())
            .filter(|(side, _)| on.iter().all(|layer| layer[*side].is_empty()))
            .map(|(_, nets)| *nets)
            .collect();
        for nets in &bare {
            let said = words(k).map_err(Refusal::Raised)?;
            problems.push(format!(
                "{said}: {} {} no metal on {} to keep apart",
                nets.join(" and "),
                plural(nets.len(), "has", "have"),
                upper.join(", ")
            ));
        }
        if !bare.is_empty() {
            continue;
        }
        if !on
            .iter()
            .any(|layer| !layer[0].is_empty() && !layer[1].is_empty())
        {
            let held = [0, 1].map(|side| {
                let layers: Vec<&str> = (upper.iter().zip(&on))
                    .filter(|(_, sets)| !sets[side].is_empty())
                    .map(|(layer, _)| layer.as_str())
                    .collect();
                layers.join(", ")
            });
            let said = words(k).map_err(Refusal::Raised)?;
            problems.push(format!(
                "{said}: {} and {} have metal on no layer alike ({}, against {}), so it keeps \
                 nothing apart",
                statement.a.join(" and "),
                statement.b.join(" and "),
                held[0],
                held[1]
            ));
            continue;
        }
        for (layer, [first, second]) in upper.iter().zip(&on) {
            let least = statements::least_spacing(tech, layer, statement.times).map_err(rules)?;
            // The nearest pair, as Python's `min` of (gap, rects, nets)
            // chose it, and how many are too near.
            let firsts: Vec<Rect> = first.iter().map(|(r, _)| *r).collect();
            let seconds: Vec<Rect> = second.iter().map(|(r, _)| *r).collect();
            let mut nearest: Option<(i128, Rect, Rect, &str, &str)> = None;
            let mut count: usize = 0;
            for (i, j) in meeting(&firsts, &seconds, i128::from(least)) {
                let ((f, f_net), (s, s_net)) = (first[i], second[j]);
                let gap = apart(&f, &s);
                if gap >= i128::from(least) {
                    continue;
                }
                count += 1;
                let pair = (gap, f, s, f_net, s_net);
                if nearest.is_none_or(|n| pair < n) {
                    nearest = Some(pair);
                }
            }
            let Some((gap, f, s, f_net, s_net)) = nearest else {
                continue;
            };
            let more = count - 1;
            let said = words(k).map_err(Refusal::Raised)?;
            let mut problem = format!(
                "{said}: {f_net}'s {layer} at {} um and {s_net}'s at {} um are {} um apart, less \
                 than {} um, {} times {layer}'s least spacing",
                boxed(&f),
                boxed(&s),
                um_wide(gap),
                um(least),
                statement.times
            );
            if more > 0 {
                problem += &format!(
                    " ({more} more {} on {layer})",
                    plural(more, "pair", "pairs")
                );
            }
            problems.push(problem);
        }
    }
    Ok(problems)
}

/// The figures that `narrow_wires` reads of the rules, each read once
/// for a call, where the Python first read it, and kept.
struct Pads<'t> {
    tech: &'t Tech,
    lengths: HashMap<String, i128>,
    ends: HashMap<(String, String), i64>,
    reaches: HashMap<String, i128>,
}

impl<'t> Pads<'t> {
    fn new(tech: &'t Tech) -> Pads<'t> {
        Pads {
            tech,
            lengths: HashMap::new(),
            ends: HashMap::new(),
            reaches: HashMap::new(),
        }
    }

    /// The longest that a via's pads on `layer` are alone, either way,
    /// sized to the layer's least area: metal no longer than that is a
    /// pad, not a wire (`_pad_length`).
    fn length<E>(&mut self, layer: &str) -> Result<i128, Refusal<E>> {
        if let Some(found) = self.lengths.get(layer) {
            return Ok(*found);
        }
        let tech = self.tech;
        let mut longest = i128::from(tech.width(layer).map_err(rules)?);
        let metals = metals(tech);
        let k = (metals.iter().position(|m| m == layer))
            .ok_or_else(|| Refusal::Value("tuple.index(x): x not in tuple".to_owned()))?;
        for (low, high) in [
            (k as i128 - 1, k as i128),
            (k as i128, k as i128 + 1),
            (k as i128 - 1, k as i128 + 1),
        ] {
            if 0 <= low && high < metals.len() as i128 {
                let (low, high) = (&metals[low as usize], &metals[high as usize]);
                let pads = primitives::via(tech, low, high, 0, 0, "", &Stack::default())
                    .map_err(Refusal::Drawn)?;
                for pad in pads.iter().filter(|p| p.layer == layer) {
                    longest = longest.max(sides(&pad.rect).1);
                }
            }
        }
        self.lengths.insert(layer.to_owned(), longest);
        Ok(longest)
    }

    /// How far apart a cut of layer `cut` may be from another of an array
    /// of its group: `max(space_nm, array_space_nm)`.
    fn reach<E>(&mut self, cut: &str) -> Result<i128, Refusal<E>> {
        if let Some(found) = self.reaches.get(cut) {
            return Ok(*found);
        }
        let rule = self.tech.cut(cut).map_err(rules)?;
        let found = i128::from(rule.space_nm.max(rule.array_space_nm));
        self.reaches.insert(cut.to_owned(), found);
        Ok(found)
    }

    /// How far `layer` encloses a cut of `cut` at its ends, or about a
    /// matched device's first via, whichever is more.
    fn end<E>(&mut self, layer: &str, cut: &str) -> Result<i64, Refusal<E>> {
        let key = (layer.to_owned(), cut.to_owned());
        if let Some(found) = self.ends.get(&key) {
            return Ok(*found);
        }
        let ends = self.tech.enclosure(layer, cut).map_err(rules)?.ends;
        let found = ends.max(self.figure(layer, cut)?);
        self.ends.insert(key, found);
        Ok(found)
    }

    /// How far `layer` encloses `cut` around a matched device's first via,
    /// on the grid (`Tech.matched_enclosure`), or 0 where the PDK holds no
    /// matched device's cuts by figures, which Python's `TechError` said
    /// (`_figure`).
    fn figure<E>(&self, layer: &str, cut: &str) -> Result<i64, Refusal<E>> {
        let found =
            (self.tech.matched_enclosure(layer, cut)).and_then(|figure| self.tech.snap_up(figure));
        match found {
            Ok(figure) => Ok(figure),
            Err(tech::Error::Rules(_)) => Ok(0),
            Err(error) => Err(rules(error)),
        }
    }
}

/// Whether `rect`, on `layer`, is the pad of one array of cuts: no bigger
/// than one group of the cuts of `cuts` that it holds, each at most its
/// layer's spacing in an array from another of the group, with their
/// enclosure by `layer`, or than the pads that a via draws about them
/// (`_array_pad`). `meets` gives the places of `cuts` whose corners lie
/// within `rect`, among which are those that it holds.
fn array_pad<E>(
    pads: &mut Pads<'_>,
    layer: &str,
    rect: &Rect,
    cuts: &[Metal<'_>],
    meets: &[usize],
) -> Result<bool, Refusal<E>> {
    let held: Vec<&Metal<'_>> = (meets.iter())
        .map(|&i| &cuts[i])
        .filter(|c| rect.contains(&c.rect))
        .collect();
    if held.is_empty() {
        return Ok(false);
    }
    // The Python's groups, each cut in its turn joined with every group
    // that holds a cut within its reach: a group's members in the order
    // that the Python's list held them, and the groups in the order of
    // their last joining, as the Python appended each joined group.
    // Each cut's reach, read in their order as the Python's loop read it,
    // and the earlier cuts within it, of those whose boxes meet within the
    // widest.
    let mut reaches: Vec<i128> = Vec::with_capacity(held.len());
    for cut in &held {
        reaches.push(pads.reach(cut.layer)?);
    }
    let rects: Vec<Rect> = held.iter().map(|c| c.rect).collect();
    let widest = reaches.iter().copied().max().unwrap_or(0);
    let within = near(&rects, &rects, widest);
    let mut parent: Vec<usize> = (0..held.len()).collect();
    let mut next: Vec<Option<usize>> = vec![None; held.len()];
    let mut tail: Vec<usize> = (0..held.len()).collect();
    let mut stamp: Vec<usize> = (0..held.len()).collect();
    fn root(parent: &mut [usize], mut i: usize) -> usize {
        while parent[i] != i {
            parent[i] = parent[parent[i]];
            i = parent[i];
        }
        i
    }
    for (i, cut) in held.iter().enumerate() {
        let reach = reaches[i];
        let mut joined: Vec<usize> = (within[i].iter().copied())
            .filter(|&j| j < i && apart(&cut.rect, &held[j].rect) <= reach)
            .map(|j| root(&mut parent, j))
            .collect();
        joined.sort_unstable_by_key(|&g| stamp[g]);
        joined.dedup();
        // [cut, *(c for g in near for c in g)]: the cut, then each group's
        // members after the last's.
        let mut last = i;
        for &g in &joined {
            next[last] = Some(g);
            last = tail[g];
            parent[g] = i;
        }
        tail[i] = last;
        stamp[i] = i;
    }
    let mut groups: Vec<usize> = (0..held.len()).filter(|&i| parent[i] == i).collect();
    groups.sort_unstable_by_key(|&g| stamp[g]);
    // A matched device's first via's pads enclose its cuts by the PDK's
    // figure (`Tech.matched_enclosure`), and are pads too.
    let mut ends = 0;
    for (k, cut) in held.iter().enumerate() {
        let end = pads.end(layer, cut.layer)?;
        ends = if k == 0 { end } else { ends.max(end) };
    }
    for g in groups {
        let mut members: Vec<&Metal<'_>> = Vec::new();
        let mut at = Some(g);
        while let Some(i) = at {
            members.push(held[i]);
            at = next[i];
        }
        let bound = (Rect::bounding(members.iter().map(|c| c.rect)))
            .expect("a group holds a cut")
            .checked_grown(ends, ends)
            .ok_or(Refusal::Overflow)??;
        let mut whole = bound;
        // The pads on `layer` that a via draws about each cut layer's cuts
        // of the group, either way (`_least_pads`), by cut layer in the
        // order first held.
        let mut by: Vec<(&str, Vec<devices::Shape>)> = Vec::new();
        for cut in &members {
            let shape = devices::Shape::new(cut.layer, cut.rect, cut.net);
            match by.iter_mut().find(|(l, _)| *l == cut.layer) {
                Some((_, shapes)) => shapes.push(shape),
                None => by.push((cut.layer, vec![shape])),
            }
        }
        for (_, cuts) in &by {
            for horizontal in [true, false] {
                let pad = primitives::enclose(pads.tech, layer, cuts, Some(horizontal), true)
                    .map_err(Refusal::Drawn)?;
                whole = whole.union(&pad);
            }
        }
        if whole.contains(rect) {
            return Ok(true);
        }
    }
    Ok(false)
}

/// How the cell's `shapes` break `statements`: on each metal from "m2" up, or
/// each that a statement's `layers` names, each wire of a stated net is `nm`
/// wide or wider. A wire is a rectangle of the net's metal longer than a via's
/// pads on its layer are alone (`Pads::length`), unless metal of its net at
/// least `nm` wide covers it, as a wide track covers the pads of its contacts'
/// vias; a pad is none, a lone via's or an array's, no bigger than the cuts
/// that it holds and their enclosure, or than the pads that a via draws about
/// them at the layer's least width and area, as a stack's under a column on a
/// metal that `layers` leaves out, nor are the rows' own metal, "m1" and below,
/// nor the net's wires on metals that `layers` leaves out. A net without metal
/// from "m2" up is a problem too, as the statement would size nothing, and so
/// is one without metal on a layer that `layers` names, a wire or a via's pad,
/// which a lowering of the net there sizes (a pad as the array that the sized
/// wires meeting it hold), and one without a wire on any of them, whose pads no
/// sized wire meets, so that the statement sizes nothing of it: this checks the
/// whole cell, whichever lowerings drew it. Each layer's narrowest wire is
/// named, with how many others are narrow there.
///
/// `words(k)` gives statement `k`'s words, and `checked(k)` raises where
/// statement `k` fails its own check, which the Python's `sized_layers` read it
/// by, as the statements' typed record, as each statement's turn comes.
pub fn narrow_wires<E>(
    tech: &Tech,
    shapes: &[Metal<'_>],
    statements: &[Widened],
    checked: &mut dyn FnMut(usize) -> Result<(), E>,
    words: &mut Words<'_, E>,
) -> Result<Vec<String>, Refusal<E>> {
    // Each net's shapes, with their places, of the nets named as valid
    // Unicode: one that isn't the Python's `==` found equal to no stated
    // net's.
    let mut by_net: HashMap<&str, Vec<(usize, &Metal<'_>)>> = HashMap::new();
    for (i, s) in shapes.iter().enumerate() {
        if s.net_read {
            by_net.entry(s.net).or_default().push((i, s));
        }
    }
    let mut pads = Pads::new(tech);
    let mut problems = Vec::new();
    for (k, statement) in statements.iter().enumerate() {
        checked(k).map_err(Refusal::Raised)?;
        let upper = statements::sized_layers(tech, statement);
        // Each layer once, in its first place, as the Python's dict held
        // them.
        let mut layers: Vec<&str> = Vec::new();
        for layer in &upper {
            if !layers.contains(&layer.as_str()) {
                layers.push(layer);
            }
        }
        for net in &statement.nets {
            let of_net: &[(usize, &Metal<'_>)] =
                by_net.get(net.as_str()).map_or(&[], Vec::as_slice);
            let on: Vec<Vec<Rect>> = (layers.iter())
                .map(|layer| {
                    (of_net.iter())
                        .filter(|(_, s)| s.layer_read && s.layer == *layer && !s.relaxed_strip)
                        .map(|(_, s)| s.rect)
                        .collect()
                })
                .collect();
            // The net's cuts on each layer, which the Python found by asking
            // the rules whether each of the net's shapes' layers is a cut,
            // as its first layer's turn came, if it sizes any: a layer whose
            // name isn't valid Unicode its `Tech.is_cut` refused.
            let mut cuts: Vec<Vec<Metal<'_>>> = vec![Vec::new(); layers.len()];
            if !layers.is_empty()
                && let Some((i, _)) = of_net.iter().find(|(_, s)| !s.layer_read)
            {
                return Err(Refusal::UnreadableLayer(*i));
            }
            for (_, s) in of_net {
                if !tech.is_cut(s.layer) {
                    continue;
                }
                let joins = tech.connects(s.layer).map_err(rules)?;
                for (layer, held) in layers.iter().zip(cuts.iter_mut()) {
                    if joins.contains(layer) {
                        held.push(**s);
                    }
                }
            }
            // Of each layer, the net's cuts by their corners, which each
            // rectangle that reaches the pad check asks of alone, as it does
            // (commit a4469038c's re-checks).
            let corners: Vec<Corners> = (cuts.iter())
                .map(|held| Corners::new(&held.iter().map(|c| c.rect).collect::<Vec<_>>()))
                .collect();
            let place = |layer: &str| layers.iter().position(|l| *l == layer).unwrap_or(0);
            if on.iter().all(Vec::is_empty) {
                let said = words(k).map_err(Refusal::Raised)?;
                problems.push(format!(
                    "{said}: {net} has no metal on {} to size",
                    upper.join(", ")
                ));
                continue;
            }
            // A layer that it names, on which the net has no metal, neither
            // a wire nor a via's pad, which a lowering that draws the net
            // there would size.
            let bare: Vec<&str> = (statement.layers.iter())
                .map(String::as_str)
                .filter(|layer| on[place(layer)].is_empty())
                .collect();
            if !bare.is_empty() {
                let said = words(k).map_err(Refusal::Raised)?;
                problems.push(format!(
                    "{said}: {net} has no metal on {} to size",
                    bare.join(", ")
                ));
            }
            // Pads alone on the layers that it names, which no sized wire of
            // the net meets: the statement sizes nothing of the net.
            if !statement.layers.is_empty() {
                let mut wired = false;
                'layers: for layer in &statement.layers {
                    let at = place(layer);
                    for r in &on[at] {
                        let length = pads.length(layer)?;
                        if sides(r).1 <= length {
                            continue;
                        }
                        let meets = corners[at].within(r);
                        if !array_pad(&mut pads, layer, r, &cuts[at], &meets)? {
                            wired = true;
                            break 'layers;
                        }
                    }
                }
                if !wired {
                    let said = words(k).map_err(Refusal::Raised)?;
                    problems.push(format!(
                        "{said}: {net} has no wire on {} to size",
                        statement.layers.join(", ")
                    ));
                }
            }
            let nm = i128::from(statement.nm);
            for (at, layer) in layers.iter().enumerate() {
                let rects = &on[at];
                let wide: Vec<Rect> = rects.iter().filter(|r| sides(r).0 >= nm).copied().collect();
                let longest = pads.length(layer)?;
                // The rectangles that the check reads, narrower than `nm`
                // and longer than a pad, and of those the ones that the wide
                // don't cover, each swept against the wide alone, then the
                // cuts of those left, as the Python's conditions read them in
                // their order (commit a4469038c: a rail of overlapping wide
                // rectangles builds no pairs).
                let checked: Vec<usize> = (0..rects.len())
                    .filter(|&n| {
                        let (least, most) = sides(&rects[n]);
                        least < nm && most > longest
                    })
                    .collect();
                let queries: Vec<Rect> = checked.iter().map(|&n| rects[n]).collect();
                let left: Vec<usize> = (checked.iter().zip(near(&queries, &wide, 0)))
                    .filter(|(n, over)| {
                        let over = over.iter().map(|&i| Ok::<_, ()>(wide[i]));
                        !geometry::covered(&rects[**n], over).unwrap_or(false)
                    })
                    .map(|(n, _)| *n)
                    .collect();
                let mut narrow: Vec<Rect> = Vec::new();
                for n in left {
                    let meets = corners[at].within(&rects[n]);
                    if !array_pad(&mut pads, layer, &rects[n], &cuts[at], &meets)? {
                        narrow.push(rects[n]);
                    }
                }
                narrow.sort_by_key(|r| (sides(r).0, r.x0, r.y0));
                let Some(first) = narrow.first() else {
                    continue;
                };
                let more = narrow.len() - 1;
                let said = words(k).map_err(Refusal::Raised)?;
                let mut problem = format!(
                    "{said}: {net}'s {layer} at {} um is {} um wide, less than {} um",
                    boxed(first),
                    um_wide(sides(first).0),
                    um(statement.nm)
                );
                if more > 0 {
                    problem += &format!(
                        " ({more} more {} on {layer})",
                        plural(more, "wire", "wires")
                    );
                }
                problems.push(problem);
            }
        }
    }
    Ok(problems)
}

#[cfg(test)]
#[path = "stated_metal_tests.rs"]
mod tests;
