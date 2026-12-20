// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The electromigration test's verdict on its check's report, from the
//! report alone (report.py; proposals/done/layout_in_rust.md, step 16i): its
//! target's opt-out, through `pool_reading` (`judge`); the spec's steered
//! states, what kept the check from measuring, and current with no way out;
//! what the target takes of Ledare's estimates of the limits, a decline or
//! its own figure (`as_taken`); each wire or cut over its limit against what
//! the target lists (`known_problems`), named as an item there, "vdd: m3"
//! (`item`), of a target's entries read by net and layer (`wires_of`); the
//! wires of a child's cell that the child's own target lists, marked for a
//! reader (`mark_inner`); and the report for people (`summary`,
//! `describe`). A judge's crate (decisions/signoff.md, "No action's
//! program contains a test's judging code"), which the tests' program and
//! the sign-off table link; its binding went with report.py, which gave it
//! (16i-15j).
//!
//! The verdict marks the report here as the target sees it, as the Python
//! marked its message, so that a caller in Rust, the sign-off table's,
//! reads the report as marked; and it records each mark, in the Python's
//! order (`Event`). Every str that a caller gives is UTF-8, as
//! pool_reading.rs takes it.

use std::collections::{BTreeSet, HashMap, HashSet};

use electromigration_report_rust_proto::ledare::{
    ElectromigrationReport as Report, LayerCurrent, SteeredSplit, WireCurrent,
};
use list_rust_proto::ledare::CheckEntry;
use listing::{Dict, Taken};
use pool_reading::{
    CheckSection, Declared, OptOut, Section, decline_ratio_item, guideline_decline_snippet,
};
use python_format::{format_fixed, format_g, format_general, splitlines};

#[cfg(test)]
#[path = "electromigration_reading_tests.rs"]
mod tests;

/// The key that names the check in `known_violations` and `unchecked`.
pub const CHECK: &str = "electromigration";

/// What the check reads at the declared states and activities.
pub const READS: &str = "its wires' and cuts' currents";

/// The layers that are a device's nodes, not wires, as a cut on one names
/// it (tech.rs's `NODE_LAYERS`, which a test holds this to): copied, so
/// that the judge loads no crate of the layout's rules.
pub const NODE_LAYERS: [&str; 3] = ["diff", "tap", "poly"];

/// What Python's float division by zero raises, a ZeroDivisionError's
/// words.
pub const DIVISION_BY_ZERO: &str = "float division by zero";

/// Why the verdict stopped, after the marks before it, as the Python's
/// stopped: a float division by zero, which it raised.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Refusal {
    DivisionByZero,
}

/// A net's layer whose wires the block knows to fall short, an entry of
/// `known_violation` for the check (`Known`): the worst of its limit that
/// it accepts, and why.
#[derive(Clone, Debug, PartialEq)]
pub struct Known {
    pub at_most: f64,
    pub why: String,
}

/// A net and a layer.
pub type Wire = (String, String);

/// The target's entries for the check, by net and layer.
pub type Wires = [(Wire, Known)];

/// A target's entry, its name, why and pin.
pub type Entry = (String, String, Option<f64>);

/// What each child's own target lists, by the child's target, then the net
/// as the child names it and the layer.
pub type Children = [(String, Vec<(String, String)>)];

/// A wire held to a block's own figure, as the Python's `_hold` held a copy
/// of it: the wire that it copies, an index of the layer's `over`, or its
/// worst where None, its ratio, and its judged ratio where the wire has
/// judged figures.
#[derive(Clone, Debug, PartialEq)]
pub struct Held {
    pub source: Option<usize>,
    pub ratio: f64,
    pub judged_ratio: Option<f64>,
}

/// A mark of the verdict's on the report, in the order that the Python made
/// it, each of a layer by its net's index and its own.
#[derive(Clone, Debug, PartialEq)]
pub enum Event {
    /// `report.unchecked`, the opt-out's reason.
    Unchecked(String),
    /// A layer whose estimate the target declines: its `declined`, these
    /// words; its worst's and its wires' limits and ratios 0, the judged
    /// too where a wire has them, its worst made present; its `over`
    /// cleared.
    Declined {
        net: usize,
        layer: usize,
        words: String,
    },
    /// A layer held to the target's own figure: copies of `wires`, each
    /// held to `figure`; its worst held to it, by `worst`; its `over` the
    /// copies.
    Held {
        net: usize,
        layer: usize,
        figure: f64,
        wires: Vec<Held>,
        worst: Held,
    },
    /// A layer's worst's limit set to `figure`, after which its ratio's
    /// division by zero raised.
    Limited {
        net: usize,
        layer: usize,
        figure: f64,
    },
    /// A listed layer's `known` and `at_most`.
    Known {
        net: usize,
        layer: usize,
        why: String,
        at_most: f64,
    },
    /// A wire over its limit whose child's own target lists it: its `inner`,
    /// its `child`.
    Inner {
        net: usize,
        layer: usize,
        wire: usize,
    },
}

/// How `known_violations` names a net's layer, as a failure of the check
/// names it (`item`): "vdd: m3".
pub fn item(net: &str, layer: &str) -> String {
    signoff_checks::item_keys::format_net_layer(net, layer)
}

/// The figures that a wire's verdicts read, its value, its limit and its
/// ratio (`judged_of`): those that the check judged, where the report gives
/// them apart, else the wire's own.
pub fn judged_of(wire: &WireCurrent) -> (f64, f64, f64) {
    match wire.judged_value_ma {
        Some(value) => (
            value,
            wire.judged_limit_ma.unwrap_or_default(),
            wire.judged_ratio.unwrap_or_default(),
        ),
        None => (wire.value_ma, wire.limit_ma, wire.ratio),
    }
}

/// The estimates of `report` that give a whole column of limits above the
/// PDK's hottest (`columns`): those whose figure names no layer.
pub fn columns(report: &Report) -> BTreeSet<String> {
    report
        .estimated
        .iter()
        .filter(|found| !found.figure.contains(": "))
        .map(|found| found.estimate.clone())
        .collect()
}

/// What a layer whose estimate the target declines says of it, in the words
/// of how far to trust the estimate (`declined`): "The PDK package's rough
/// estimate declined, as its exceptions file lists: ...".
pub fn declined(firmness: &str, why: &str) -> String {
    format!(
        "{} declined, as its exceptions file lists: {why}",
        pool_reading::first_upper(pool_reading::estimate_firmness(firmness)),
    )
}

/// Whether `a` and `b` are close, as Python's `math.isclose(a, b,
/// rel_tol=1e-9)` says: equal, or apart by at most 1e-9 of either, and
/// neither infinite but where they are equal; a NaN close to nothing.
fn close(a: f64, b: f64) -> bool {
    if a == b {
        return true;
    }
    if a.is_infinite() || b.is_infinite() {
        return false;
    }
    let difference = (b - a).abs();
    difference <= (1e-9 * b).abs() || difference <= (1e-9 * a).abs()
}

/// The problem of a target that gives an estimate's own figure.
fn own_figure(name: &str, figure: f64, pdk: &str) -> String {
    format!(
        "the target gives {name}'s own figure, {}, on {pdk}: a block overrides an estimate with a \
         figure of its own, or takes it",
        format_g(figure)
    )
}

fn layer_mut(report: &mut Report, net: usize, layer: usize) -> &mut LayerCurrent {
    &mut report.nets[net].layers[layer]
}

/// `wire`'s limit and ratios 0, the judged too where it has them.
fn unlimited(wire: &mut WireCurrent) {
    wire.limit_ma = 0.0;
    wire.ratio = 0.0;
    if wire.judged_value_ma.is_some() {
        wire.judged_limit_ma = Some(0.0);
        wire.judged_ratio = Some(0.0);
    }
}

/// `wire` held to `figure` by `held`, as `_hold` holds it.
fn hold(wire: &mut WireCurrent, figure: f64, held: &Held) {
    wire.limit_ma = figure;
    wire.ratio = held.ratio;
    if let Some(judged) = held.judged_ratio {
        wire.judged_limit_ma = Some(figure);
        wire.judged_ratio = Some(judged);
    }
}

/// How `wire` is held to `figure`, from `source`; a division by zero where
/// `figure` is 0, as Python's float division raised it.
fn held(wire: &WireCurrent, source: Option<usize>, figure: f64) -> Result<Held, Refusal> {
    if figure == 0.0 {
        return Err(Refusal::DivisionByZero);
    }
    Ok(Held {
        source,
        ratio: wire.value_ma / figure,
        judged_ratio: wire.judged_value_ma.map(|value| value / figure),
    })
}

/// `report` as the target takes Ledare's estimates of the limits that held
/// its layers, `taken`, and what is wrong with what it takes (`as_taken`),
/// its marks in `events`: a declined layer unchecked, its limits none; one
/// whose estimate's figure the target gives its own figure for held to that
/// figure by its worst value; a decline or an override refused where the
/// check held nothing to the estimate, or where the target gives the
/// estimate's own figure. Stopped (`Refusal`) where a figure of 0 holds a
/// wire, after the marks before it.
pub fn as_taken(
    report: &mut Report,
    taken: &Taken,
    events: &mut Vec<Event>,
) -> Result<Vec<String>, Refusal> {
    // Each estimate's count of what it held, as Python's ints add up, and
    // its last firmness.
    let mut counts: Dict<i128> = Dict::new();
    let mut firmness: HashMap<String, String> = HashMap::new();
    for found in &report.estimated {
        *counts.entry(&found.estimate, || 0) += i128::from(found.held);
        firmness.insert(found.estimate.clone(), found.firmness.clone());
    }
    let mut held_by: Dict<bool> = Dict::new();
    for (name, count) in &counts.items {
        held_by.set(name, *count != 0);
    }
    let mut problems = listing::stale(taken, &held_by, CHECK, &report.pdk);
    if report.states.is_empty() && report.activities.is_empty() {
        return Ok(problems);
    }
    let whole = columns(report);
    let mut given: Vec<&str> = taken
        .figures
        .items
        .iter()
        .map(|(name, _)| name.as_str())
        .filter(|name| whole.contains(*name))
        .collect();
    given.sort_unstable();
    for name in given {
        let figure = taken.figures.get(name).and_then(|f| f.get(""));
        if let Some(&figure) = figure
            && close(figure, report.estimated_derating)
        {
            problems.push(own_figure(name, figure, &report.pdk));
        }
    }
    // Each layer by its place, read before its marks, as the Python's loop
    // reads each in turn.
    let places: Vec<(usize, usize)> = report
        .nets
        .iter()
        .enumerate()
        .flat_map(|(n, net)| (0..net.layers.len()).map(move |l| (n, l)))
        .collect();
    for (n, l) in places {
        let measured = &report.nets[n].layers[l];
        let name = measured.estimate.clone();
        if name.is_empty() || whole.contains(&name) {
            continue;
        }
        if let Some(why) = taken.declined.get(&name) {
            let words = declined(
                firmness
                    .get(&name)
                    .map_or("the PDK package's estimate", String::as_str),
                why,
            );
            events.push(Event::Declined {
                net: n,
                layer: l,
                words: words.clone(),
            });
            let measured = layer_mut(report, n, l);
            measured.declined = words;
            unlimited(measured.worst.get_or_insert_default());
            for wire in &mut measured.over {
                unlimited(wire);
            }
            measured.over.clear();
            continue;
        }
        let Some(&figure) = taken.figures.get(&name).and_then(|f| f.get("")) else {
            continue;
        };
        let worst = &*measured.worst;
        if close(figure, judged_of(worst).1) {
            problems.push(own_figure(&name, figure, &report.pdk));
        }
        let mut sources: Vec<Option<usize>> = measured
            .over
            .iter()
            .enumerate()
            .filter(|(_, wire)| judged_of(wire).0 > figure)
            .map(|(k, _)| Some(k))
            .collect();
        if sources.is_empty() && judged_of(worst).0 > figure {
            sources.push(None);
        }
        let mut wires = Vec::with_capacity(sources.len());
        for source in sources {
            let wire = source.map_or(worst, |k| &measured.over[k]);
            wires.push(held(wire, source, figure)?);
        }
        let Ok(worst_held) = held(worst, None, figure) else {
            // The worst's limit set before its ratio's division raised.
            layer_mut(report, n, l)
                .worst
                .get_or_insert_default()
                .limit_ma = figure;
            events.push(Event::Limited {
                net: n,
                layer: l,
                figure,
            });
            return Err(Refusal::DivisionByZero);
        };
        let measured = layer_mut(report, n, l);
        let copies: Vec<WireCurrent> = wires
            .iter()
            .map(|h| {
                let mut copy = match h.source {
                    Some(k) => measured.over[k].clone(),
                    None => (*measured.worst).clone(),
                };
                hold(&mut copy, figure, h);
                copy
            })
            .collect();
        hold(measured.worst.get_or_insert_default(), figure, &worst_held);
        measured.over = copies;
        events.push(Event::Held {
            net: n,
            layer: l,
            figure,
            wires,
            worst: worst_held,
        });
    }
    // Each once, in the order first found, as `dict.fromkeys` keeps them.
    let mut seen = HashSet::new();
    problems.retain(|problem| seen.insert(problem.clone()));
    Ok(problems)
}

/// One of the check's entries, its name, why and pin, by net and layer
/// (`wires_of`'s): the words of the ValueError of one that isn't a net and a
/// layer, `: ` between them, with a pin.
pub fn wire_of(listed: &str, why: &str, at_most: Option<f64>) -> Result<(Wire, Known), String> {
    let (Some((net, layer)), Some(at_most)) = (listed.rsplit_once(": "), at_most) else {
        return Err(format!(
            "{CHECK} lists {listed}, which isn't a net and a layer with the worst ratio to its \
             limit that it accepts"
        ));
    };
    Ok((
        (net.to_string(), layer.to_string()),
        Known {
            at_most,
            why: why.to_string(),
        },
    ))
}

/// The check's entries, `(name, why, at_most)`, by net and layer
/// (`wires_of`): the words of the ValueError of the first that isn't a net
/// and a layer with a pin (`wire_of`).
pub fn wires_of(entries: &[Entry]) -> Result<Vec<(Wire, Known)>, String> {
    let mut found: Vec<(Wire, Known)> = Vec::new();
    let mut at: HashMap<Wire, usize> = HashMap::new();
    for (listed, why, at_most) in entries {
        let (key, known) = wire_of(listed, why, *at_most)?;
        // A key set again keeps its place, as a dict's does.
        match at.get(&key) {
            Some(&k) => found[k].1 = known,
            None => {
                at.insert(key.clone(), found.len());
                found.push((key, known));
            }
        }
    }
    Ok(found)
}

/// Marks, for a reader, each wire over its limit in `report` whose child's
/// own target lists it, by the net as the child names it and the layer
/// (`mark_inner`): its `inner`, its child, the marks in `events`. It
/// excuses nothing of the parent's verdict.
pub fn mark_inner(report: &mut Report, children: &Children, events: &mut Vec<Event>) {
    type Listed<'c> = HashMap<&'c str, HashSet<(&'c str, &'c str)>>;
    let listed: Listed<'_> = children
        .iter()
        .map(|(target, wires)| {
            (
                target.as_str(),
                wires
                    .iter()
                    .map(|(net, layer)| (net.as_str(), layer.as_str()))
                    .collect(),
            )
        })
        .collect();
    for (n, net) in report.nets.iter_mut().enumerate() {
        for (l, measured) in net.layers.iter_mut().enumerate() {
            let layer = measured.layer.as_str();
            for (w, wire) in measured.over.iter_mut().enumerate() {
                let inner = listed
                    .get(wire.child.as_str())
                    .is_some_and(|wires| wires.contains(&(wire.instance_net.as_str(), layer)));
                if inner {
                    wire.inner = wire.child.clone();
                    events.push(Event::Inner {
                        net: n,
                        layer: l,
                        wire: w,
                    });
                }
            }
        }
    }
}

/// `known`'s entries in the order of their keys.
fn sorted(known: &Wires) -> Vec<&((String, String), Known)> {
    let mut items: Vec<&((String, String), Known)> = known.iter().collect();
    items.sort_by(|a, b| a.0.cmp(&b.0));
    items
}

/// What fails `report` by what `known` lists (`known_problems`): a wire
/// over its limit on a net and layer that it doesn't list, or more over it
/// than the entry accepts; and an entry of a net and layer that no longer
/// falls short, that the report doesn't have, or that no source limits. It
/// marks each listed layer with its entry, the marks in `events`.
pub fn known_problems(report: &mut Report, known: &Wires, events: &mut Vec<Event>) -> Vec<String> {
    known_problems_with_notes(
        report,
        known,
        &pool_reading::InheritanceNotes::default(),
        events,
    )
}

/// Like [`known_problems`], given `notes` from `pool_inheritance` so stale
/// listings of wholly-inherited layers name the child target(s) and
/// unlisted/beyond layers that worsened a child's baseline quote the child's
/// own figure.
pub fn known_problems_with_notes(
    report: &mut Report,
    known: &Wires,
    notes: &pool_reading::InheritanceNotes,
    events: &mut Vec<Event>,
) -> Vec<String> {
    known_problems_with_section(report, known, notes, events, &|_| Section::KnownViolations)
}

/// Like [`known_problems_with_notes`], naming each item's exceptions section
/// via `section` (`Section::listed` against the PDK's `CheckEntry`).
pub fn known_problems_with_section(
    report: &mut Report,
    known: &Wires,
    notes: &pool_reading::InheritanceNotes,
    events: &mut Vec<Event>,
    section: &CheckSection<'_>,
) -> Vec<String> {
    let mut problems = Vec::new();
    // The last net of each name, as a dict of them keeps it.
    let mut nets: HashMap<String, usize> = HashMap::new();
    for (n, net) in report.nets.iter().enumerate() {
        nets.insert(net.net.clone(), n);
    }
    for ((net, layer), entry) in sorted(known) {
        let listed = item(net, layer);
        let list_name = section(&listed).name();
        let Some(&n) = nets.get(net) else {
            problems.push(format!(
                "{list_name} lists {listed}, but {net} carries no current in {}'s wires",
                report.cell
            ));
            continue;
        };
        let Some(l) = report.nets[n].layers.iter().position(|m| m.layer == *layer) else {
            problems.push(format!(
                "{list_name} lists {listed}, but {net} has no current on {layer}"
            ));
            continue;
        };
        events.push(Event::Known {
            net: n,
            layer: l,
            why: entry.why.clone(),
            at_most: entry.at_most,
        });
        let measured = layer_mut(report, n, l);
        measured.known = entry.why.clone();
        measured.at_most = entry.at_most;
        let measured = &report.nets[n].layers[l];
        let (_, limit, ratio) = judged_of(&measured.worst);
        if !measured.declined.is_empty() {
            problems.push(format!(
                "{list_name} lists {listed}, but the target declines {}, which alone limits \
                 {layer}",
                measured.estimate
            ));
        } else if limit == 0.0 {
            problems.push(format!(
                "{list_name} lists {listed}, but no source limits {layer}"
            ));
        } else if measured.over.is_empty() {
            if let Some(children) = notes.inherited_items.get(&listed) {
                problems.push(format!(
                    "{list_name} lists {listed}, {}",
                    pool_reading::stale_inherited_clause(children)
                ));
            } else {
                problems.push(format!(
                    "{list_name} lists {listed}, whose worst wire is {} of its limit: remove \
                     it from the list",
                    format_general(ratio, 3)
                ));
            }
        } else if ratio > entry.at_most {
            let worse = notes
                .worse_than_child
                .get(&listed)
                .map(String::as_str)
                .unwrap_or_default();
            let (measured_ratio, accepted_ratio) =
                pool_reading::ratio_and_pin(ratio, entry.at_most, 3);
            problems.push(format!(
                "{listed} is {measured_ratio} of its limit, more than the {accepted_ratio} that {list_name} accepts: \
                 {}{worse}",
                describe(&measured.worst, &measured.layer)
            ));
        }
    }
    let listed: HashSet<(&str, &str)> = known
        .iter()
        .map(|((net, layer), _)| (net.as_str(), layer.as_str()))
        .collect();
    for net in &report.nets {
        for measured in &net.layers {
            if !measured.over.is_empty()
                && !listed.contains(&(net.net.as_str(), measured.layer.as_str()))
            {
                let key = item(&net.net, &measured.layer);
                let list_name = section(&key).name();
                let worse = notes
                    .worse_than_child
                    .get(&key)
                    .map(String::as_str)
                    .unwrap_or_default();
                problems.push(format!(
                    "{key} is over its limit, which {list_name} doesn't list on {}: {}{worse}",
                    report.pdk,
                    describe(&measured.worst, &measured.layer)
                ));
            }
        }
    }
    problems
}

/// Pasteable `guideline_decline` entry for every unlisted over-limit net and
/// layer of `report` that `entry` assigns a guideline basis.
pub fn guideline_decline_entry(
    report: &Report,
    known: &Wires,
    entry: &CheckEntry,
) -> Option<String> {
    if !report.error.is_empty() || !report.steering.is_empty() {
        return None;
    }
    let listed: HashSet<(&str, &str)> = known
        .iter()
        .map(|((net, layer), _)| (net.as_str(), layer.as_str()))
        .collect();
    let mut order: Vec<String> = Vec::new();
    let mut by_item: HashMap<String, f64> = HashMap::new();
    for net in &report.nets {
        for measured in &net.layers {
            if !measured.over.is_empty()
                && !listed.contains(&(net.net.as_str(), measured.layer.as_str()))
            {
                let key = item(&net.net, &measured.layer);
                if Section::listed(entry, &key) == Section::GuidelineDeclines {
                    let (_, _, ratio) = judged_of(&measured.worst);
                    if !by_item.contains_key(&key) {
                        order.push(key.clone());
                    }
                    by_item.insert(key, ratio);
                }
            }
        }
    }
    let items: Vec<String> = order
        .into_iter()
        .map(|key| decline_ratio_item(&key, entry.shortfall_uses_figure, by_item[&key]))
        .collect();
    guideline_decline_snippet(&entry.key, &report.pdk, &items)
}

/// A figure of a wire's current in words, after its value; none for the
/// average, a DC state's current (`_FIGURE_WORDS`).
fn figure_words(figure: &str) -> &'static str {
    match figure {
        "bidirectional" => " averaged over the direction with the higher peak",
        "each direction" => " averaged in one direction",
        "rms" => " RMS",
        _ => "",
    }
}

/// Where the check takes a block's currents, a DC state or an activity at a
/// condition (at.py's `At.describe`).
fn at(state: &str, condition: &str) -> String {
    if condition.is_empty() {
        state.to_string()
    } else {
        format!("{state} at {condition}")
    }
}

/// A wire's current, of `layer`, for people (`_describe`).
pub fn describe(wire: &WireCurrent, layer: &str) -> String {
    let (size, unit) = if wire.cuts != 0 {
        let on = if NODE_LAYERS.contains(&wire.below.as_str()) {
            format!(" on {}", wire.below)
        } else {
            String::new()
        };
        let plural = if wire.cuts > 1 { "s" } else { "" };
        (
            format!("{} cut{plural} of {layer}{on}", wire.cuts),
            "mA a cut",
        )
    } else {
        let shapes = &wire.shapes;
        let mut across = shapes[..shapes.len().min(2)].join(", ");
        if shapes.len() > 2 {
            across.push_str(&format!(" and {} more", shapes.len() - 2));
        }
        (
            format!(
                "{layer} {} um wide across {across}",
                format_general(wire.width_um, 3)
            ),
            "mA per um",
        )
    };
    // A NaN limit is true, as Python's truth of a float reads it.
    let limited = if wire.limit_ma != 0.0 {
        format!(
            ", {} of its limit, {}",
            format_fixed(wire.ratio, 2),
            format_g(wire.limit_ma)
        )
    } else {
        ", which no source limits".to_string()
    };
    format!(
        "{} {unit}{}, {size}, at ({}, {}) um{limited}; {}, {} resistances, {}",
        format_general(wire.value_ma, 3),
        figure_words(&wire.figure),
        format_fixed(wire.x_um, 2),
        format_fixed(wire.y_um, 2),
        at(&wire.state, &wire.condition),
        wire.resistances,
        wire.exit
    )
}

/// How a steered DC state's pair splits its current, for people (`_split`).
fn split(split: &SteeredSplit) -> String {
    format!(
        "{} holds {} above {}: the pair's drains split {} % ({}, on {}) to {} % ({}, on {}) at \
         its most even, {} mA in all, at {}",
        split.state,
        split.input,
        split.image,
        format_fixed(100.0 * split.input_share, 1),
        split.input_devices.join(", "),
        split.input,
        format_fixed(100.0 * (1.0 - split.input_share), 1),
        split.image_devices.join(", "),
        split.image,
        format_general(split.amperes * 1e3, 3),
        split.condition
    )
}

/// `n` of a word, `s` after it but of one.
fn counted(n: i128, word: &str) -> String {
    format!("{n} {word}{}", if n == 1 { "" } else { "s" })
}

/// What `report` says, for people (`summary`).
pub fn summary(report: &Report) -> String {
    let of = format!("Electromigration of {} on {}", report.cell, report.pdk);
    if !report.unchecked.is_empty() {
        return format!("{of}: unchecked: {}", report.unchecked);
    }
    if report.states.is_empty() && report.activities.is_empty() {
        return format!("{of}: not measured: {}", report.error);
    }
    let conditions = if report.conditions.is_empty() {
        String::new()
    } else {
        format!(" at {}", report.conditions)
    };
    let measured: Vec<String> = report
        .states
        .iter()
        .map(|state| format!("the DC state {state}"))
        .chain(
            report
                .activities
                .iter()
                .map(|name| format!("the activity {name}")),
        )
        .collect();
    let mut lines = vec![format!(
        "{of}, at a junction of {} °C, held to the limits of {} °C; {}{conditions}",
        format_g(report.temperature_c),
        format_g(report.limits_c),
        measured.join(", ")
    )];
    lines.extend(report.steered.iter().map(|s| format!("  {}", split(s))));
    for found in &report.estimated {
        let derating = if !found.figure.contains(": ") && report.estimated_derating != 0.0 {
            format!(
                ", at a derating of {} of the PDK's hottest",
                format_g(report.estimated_derating)
            )
        } else {
            String::new()
        };
        lines.push(format!(
            "  {}: {} of the {}, {} ({}: {}), as {}; it held {} of the nets' layers{derating}",
            found.figure,
            pool_reading::estimate_firmness(&found.firmness),
            found.phrase,
            found.estimate,
            found.basis,
            found.source,
            found.missing,
            found.held
        ));
    }
    let (mut wires, mut cuts): (i128, i128) = (0, 0);
    for net in &report.nets {
        lines.push(format!(
            "  {}: {} mA at most",
            net.net,
            format_general(net.amperes * 1e3, 3)
        ));
        for measured in &net.layers {
            let known = if measured.known.is_empty() {
                String::new()
            } else {
                format!(
                    "; known, at most {}: {}",
                    format_g(measured.at_most),
                    measured.known
                )
            };
            // A cut layer's entries are compact arrays or cuts alone.
            let mut many: i128 = measured.over.iter().map(|w| i128::from(w.cuts)).sum();
            let what = if many != 0 { "cut" } else { "wire" };
            if many == 0 {
                many = measured.over.len() as i128;
            }
            let childs: BTreeSet<&str> = measured
                .over
                .iter()
                .filter(|w| !w.inner.is_empty())
                .map(|w| w.inner.as_str())
                .collect();
            let count = if measured.over.is_empty() {
                String::new()
            } else {
                let some = if childs.is_empty() {
                    String::new()
                } else {
                    format!(
                        ", some in children's cells whose targets list them too: {}",
                        childs.into_iter().collect::<Vec<_>>().join(", ")
                    )
                };
                format!(
                    "; {many} {what}{} over the limit{some}",
                    if many > 1 { "s" } else { "" }
                )
            };
            let by = if !measured.declined.is_empty() {
                format!("; {}", measured.declined)
            } else if !measured.estimate.is_empty() {
                format!("; by {}", measured.estimate)
            } else {
                String::new()
            };
            lines.push(format!(
                "    {}: {}{count}{known}{by}",
                measured.layer,
                describe(&measured.worst, &measured.layer)
            ));
            if what == "cut" {
                cuts += many;
            } else {
                wires += many;
            }
        }
    }
    lines.push(format!(
        "  {} and {} over their limits",
        counted(wires, "wire"),
        counted(cuts, "cut")
    ));
    if !report.error.is_empty() {
        lines.push("  Current with no way out as drawn:".to_string());
        lines.extend(
            splitlines(&report.error)
                .iter()
                .map(|line| format!("    {line}")),
        );
    }
    lines.join("\n")
}

/// What `report` declares and refuses, as the opt-out's verdict reads it.
fn declared(report: &Report) -> Declared {
    Declared {
        cell: report.cell.clone(),
        declared: report.declared.clone(),
        no_operating_point: report.no_operating_point.clone(),
        no_activity: report.no_activity.clone(),
        pdk: report.pdk.clone(),
        unchecked: report.unchecked.clone(),
    }
}

/// Opt-out, steering, and empty-measurement preflight for [`judge`]: returns
/// `Some(verdict)` when the opt-out, steered-state failure, or absence of any
/// measured state/activity decides the check without judging individual layers.
pub fn preflight(
    report: &mut Report,
    target: &str,
    no_check: &str,
    known: &Wires,
    events: &mut Vec<Event>,
) -> Option<Vec<String>> {
    preflight_with_section(report, target, no_check, known, events, &|_| {
        Section::KnownViolations
    })
}

/// Like [`preflight`], naming each listed item's exceptions section via
/// `section`.
pub fn preflight_with_section(
    report: &mut Report,
    target: &str,
    no_check: &str,
    known: &Wires,
    events: &mut Vec<Event>,
    section: &CheckSection<'_>,
) -> Option<Vec<String>> {
    let listed: Vec<String> = sorted(known)
        .iter()
        .map(|((net, layer), _)| item(net, layer))
        .collect();
    let listed: Vec<&str> = listed.iter().map(String::as_str).collect();
    let given = OptOut {
        target,
        no_check,
        absent: "",
        unanswered: false,
    };
    let (verdict, unchecked) = pool_reading::opt_out_verdict_with_section(
        &declared(report),
        CHECK,
        READS,
        given,
        &listed,
        section,
    );
    if let Some(why) = unchecked {
        events.push(Event::Unchecked(why.clone()));
        report.unchecked = why;
    }
    if let Some(verdict) = verdict {
        return Some(verdict);
    }
    if !report.steering.is_empty() {
        return Some(vec![report.steering.clone()]);
    }
    if report.states.is_empty() && report.activities.is_empty() {
        let said = if report.error.is_empty() {
            format!("the check measured nothing of {}", report.cell)
        } else {
            report.error.clone()
        };
        return Some(vec![said]);
    }
    None
}

/// What fails `report`, which `target`'s check action wrote, from the
/// report alone (`judge`), each problem's words, its marks in `events`: its
/// target's opt-out, `no_check`, which must say what the spec declares, a
/// listed layer stale where the check measures nothing
/// (`pool_reading::opt_out_verdict`); unless the target opts out, the
/// spec's steered states (`steering`); what kept the check from measuring;
/// and current with no way out (`error`), then each shortfall against what
/// `known` lists, a child's cell's marked where the child's own target
/// lists it (`children`, `mark_inner`).
pub fn judge(
    report: &mut Report,
    target: &str,
    no_check: &str,
    known: &Wires,
    children: &Children,
    events: &mut Vec<Event>,
) -> Vec<String> {
    if let Some(verdict) = preflight(report, target, no_check, known, events) {
        return verdict;
    }
    mark_inner(report, children, events);
    let mut problems: Vec<String> = splitlines(&report.error)
        .iter()
        .map(|line| (*line).to_string())
        .collect();
    problems.extend(known_problems(report, known, events));
    problems
}
