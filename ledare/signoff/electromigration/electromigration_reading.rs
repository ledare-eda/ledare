//! The electromigration test's verdict on its check's report, from the
//! report alone (report.py; proposals/layout_in_rust.md, step 16i): its
//! target's opt-out, through `pool_reading` (`judge`); the spec's steered
//! states, what kept the check from measuring, and current with no way out;
//! what the target takes of Ledare's estimates of the limits, a decline or
//! its own figure (`as_taken`); each wire or cut over its limit against what
//! the target lists (`known_problems`), named as an item there, "vdd: m3"
//! (`item`), of a target's entries read by net and layer (`wires_of`); the
//! wires of a child's cell that the child's own target lists, marked for a
//! reader (`mark_inner`); and the report for people (`summary`,
//! `describe`). A judge's crate (decisions/verification.md, "No action's
//! program contains a test's judging code"), whose binding,
//! `ledare.signoff.electromigration._electromigration_reading`, report.py
//! gives until the tests' program is Rust (16i-15).
//!
//! The verdict marks the report here as the target sees it, as the Python
//! marked its message, so that a caller in Rust, the sign-off table's,
//! reads the report as marked; and it records each mark, in the Python's
//! order (`Event`), which the binding gives back for the Python to make on
//! its own message, so that a str that the message refuses, a lone
//! surrogate, leaves it as the Python's did. Every str that the Python
//! gives is its code points, as pool_reading.rs takes it; a mark of one
//! that isn't a str, a lone surrogate's, stops the verdict before it
//! changes the report here, as the Python's message refused it before it
//! changed anything (`Refusal::Unencodable`).

use std::collections::{BTreeSet, HashMap, HashSet};

use electromigration_report_rust_proto::ledare::{
    ElectromigrationReport as Report, LayerCurrent, SteeredSplit, WireCurrent,
};
use listing::{Bytes, Dict, Taken};
use pool_reading::{Declared, OptOut};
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
/// stopped: a float division by zero, which it raised; or a mark of a str
/// of a lone surrogate's code points, which its message refused before
/// the mark changed anything, and which the report here refuses alike,
/// its event the last, which the Python's replay refuses.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Refusal {
    DivisionByZero,
    Unencodable,
}

/// `bytes` as the str that a mark sets, or `Unencodable` where they are a
/// lone surrogate's code points, after `event`, which the Python's replay
/// refuses, is recorded.
fn encodable(bytes: &[u8], event: Event, events: &mut Vec<Event>) -> Result<String, Refusal> {
    match std::str::from_utf8(bytes) {
        Ok(text) => {
            events.push(event);
            Ok(text.to_string())
        }
        Err(_) => {
            events.push(event);
            Err(Refusal::Unencodable)
        }
    }
}

/// A net's layer whose wires the block knows to fall short, an entry of
/// `known_violation` for the check (`Known`): the worst of its limit that
/// it accepts, and why, the code points of a str.
#[derive(Clone, Debug, PartialEq)]
pub struct Known {
    pub at_most: f64,
    pub why: Bytes,
}

/// A net and a layer, each the code points of a str.
pub type Wire = (Bytes, Bytes);

/// The target's entries for the check, by net and layer.
pub type Wires = [(Wire, Known)];

/// A target's entry, its name, why and pin, each str the code points of
/// one.
pub type Entry = (Bytes, Bytes, Option<f64>);

/// What each child's own target lists, by the child's target, then the net
/// as the child names it and the layer.
pub type Children = [(Bytes, Vec<(Bytes, Bytes)>)];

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
    Unchecked(Bytes),
    /// A layer whose estimate the target declines: its `declined`, these
    /// words; its worst's and its wires' limits and ratios 0, the judged
    /// too where a wire has them, its worst made present; its `over`
    /// cleared.
    Declined {
        net: usize,
        layer: usize,
        words: Bytes,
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
        why: Bytes,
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

fn cat(parts: &[&[u8]]) -> Bytes {
    parts.concat()
}

/// How `known_violations` names a net's layer, as a failure of the check
/// names it (`item`): "vdd: m3".
pub fn item(net: &[u8], layer: &[u8]) -> Bytes {
    cat(&[net, b": ", layer])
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
/// of how far to trust the estimate (`declined`): "Ledare's rough estimate
/// declined, as its BUILD.bazel lists: ...".
pub fn declined(firmness: &str, why: &[u8]) -> Bytes {
    cat(&[
        pool_reading::first_upper(firmness).as_bytes(),
        b" declined, as its BUILD.bazel lists: ",
        why,
    ])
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
fn own_figure(name: &[u8], figure: f64, pdk: &str) -> Bytes {
    cat(&[
        b"the target gives ",
        name,
        b"'s own figure, ",
        format_g(figure).as_bytes(),
        b", on ",
        pdk.as_bytes(),
        b": a block overrides an estimate with a figure of its own, or takes it",
    ])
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
/// wire, or a decline's why isn't a str,
/// after the marks before it.
pub fn as_taken(
    report: &mut Report,
    taken: &Taken,
    events: &mut Vec<Event>,
) -> Result<Vec<Bytes>, Refusal> {
    // Each estimate's count of what it held, as Python's ints add up, and
    // its last firmness.
    let mut counts: Dict<i128> = Dict::new();
    let mut firmness: HashMap<String, String> = HashMap::new();
    for found in &report.estimated {
        *counts.entry(found.estimate.as_bytes(), || 0) += i128::from(found.held);
        firmness.insert(found.estimate.clone(), found.firmness.clone());
    }
    let mut held_by: Dict<bool> = Dict::new();
    for (name, count) in &counts.items {
        held_by.set(name, *count != 0);
    }
    let mut problems = listing::stale(taken, &held_by, CHECK.as_bytes(), report.pdk.as_bytes());
    if report.states.is_empty() && report.activities.is_empty() {
        return Ok(problems);
    }
    let whole = columns(report);
    let mut given: Vec<&Bytes> = taken
        .figures
        .items
        .iter()
        .map(|(name, _)| name)
        .filter(|name| std::str::from_utf8(name).is_ok_and(|name| whole.contains(name)))
        .collect();
    given.sort_by_key(|name| listing::code_points(name));
    for name in given {
        let figure = taken.figures.get(name).and_then(|f| f.get(b""));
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
        if let Some(why) = taken.declined.get(name.as_bytes()) {
            let words = declined(
                firmness
                    .get(&name)
                    .map_or("Ledare's estimate", String::as_str),
                why,
            );
            let event = Event::Declined {
                net: n,
                layer: l,
                words: words.clone(),
            };
            let words = encodable(&words, event, events)?;
            let measured = layer_mut(report, n, l);
            measured.declined = words;
            unlimited(measured.worst.get_or_insert_default());
            for wire in &mut measured.over {
                unlimited(wire);
            }
            measured.over.clear();
            continue;
        }
        let Some(&figure) = taken.figures.get(name.as_bytes()).and_then(|f| f.get(b"")) else {
            continue;
        };
        let worst = &*measured.worst;
        if close(figure, judged_of(worst).1) {
            problems.push(own_figure(name.as_bytes(), figure, &report.pdk));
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
pub fn wire_of(listed: &[u8], why: &[u8], at_most: Option<f64>) -> Result<(Wire, Known), Bytes> {
    let split = listed
        .windows(2)
        .rposition(|pair| pair == b": ")
        .map(|at| (&listed[..at], &listed[at + 2..]));
    let (Some((net, layer)), Some(at_most)) = (split, at_most) else {
        return Err(cat(&[
            CHECK.as_bytes(),
            b" lists ",
            listed,
            b", which isn't a net and a layer with the worst ratio to its limit that it \
              accepts",
        ]));
    };
    Ok((
        (net.to_vec(), layer.to_vec()),
        Known {
            at_most,
            why: why.to_vec(),
        },
    ))
}

/// The check's entries, `(name, why, at_most)`, by net and layer
/// (`wires_of`): the words of the ValueError of the first that isn't a net
/// and a layer with a pin (`wire_of`).
pub fn wires_of(entries: &[Entry]) -> Result<Vec<(Wire, Known)>, Bytes> {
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
    type Listed<'c> = HashMap<&'c [u8], HashSet<(&'c [u8], &'c [u8])>>;
    let listed: Listed<'_> = children
        .iter()
        .map(|(target, wires)| {
            (
                target.as_slice(),
                wires
                    .iter()
                    .map(|(net, layer)| (net.as_slice(), layer.as_slice()))
                    .collect(),
            )
        })
        .collect();
    for (n, net) in report.nets.iter_mut().enumerate() {
        for (l, measured) in net.layers.iter_mut().enumerate() {
            let layer = measured.layer.as_bytes();
            for (w, wire) in measured.over.iter_mut().enumerate() {
                let inner = listed
                    .get(wire.child.as_bytes())
                    .is_some_and(|wires| wires.contains(&(wire.instance_net.as_bytes(), layer)));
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

/// `known`'s entries in the order of their keys, as `sorted` orders tuples
/// of strs, by their code points.
fn sorted(known: &Wires) -> Vec<&((Bytes, Bytes), Known)> {
    let mut items: Vec<&((Bytes, Bytes), Known)> = known.iter().collect();
    items.sort_by_cached_key(|((net, layer), _)| {
        (listing::code_points(net), listing::code_points(layer))
    });
    items
}

/// What fails `report` by what `known` lists (`known_problems`): a wire
/// over its limit on a net and layer that it doesn't list, or more over it
/// than the entry accepts; and an entry of a net and layer that no longer
/// falls short, that the report doesn't have, or that no source limits. It
/// marks each listed layer with its entry, the marks in `events`.
pub fn known_problems(
    report: &mut Report,
    known: &Wires,
    events: &mut Vec<Event>,
) -> Result<Vec<Bytes>, Refusal> {
    let mut problems = Vec::new();
    // The last net of each name, as a dict of them keeps it.
    let mut nets: HashMap<&[u8], usize> = HashMap::new();
    for (n, net) in report.nets.iter().enumerate() {
        nets.insert(net.net.as_bytes(), n);
    }
    let nets: HashMap<Bytes, usize> = nets.into_iter().map(|(k, v)| (k.to_vec(), v)).collect();
    for ((net, layer), entry) in sorted(known) {
        let listed = item(net, layer);
        let Some(&n) = nets.get(net) else {
            problems.push(cat(&[
                b"known_violations lists ",
                &listed,
                b", but ",
                net,
                b" carries no current in ",
                report.cell.as_bytes(),
                b"'s wires",
            ]));
            continue;
        };
        let Some(l) = report.nets[n]
            .layers
            .iter()
            .position(|m| m.layer.as_bytes() == layer.as_slice())
        else {
            problems.push(cat(&[
                b"known_violations lists ",
                &listed,
                b", but ",
                net,
                b" has no current on ",
                layer,
            ]));
            continue;
        };
        let event = Event::Known {
            net: n,
            layer: l,
            why: entry.why.clone(),
            at_most: entry.at_most,
        };
        let why = encodable(&entry.why, event, events)?;
        let measured = layer_mut(report, n, l);
        measured.known = why;
        measured.at_most = entry.at_most;
        let measured = &report.nets[n].layers[l];
        let (_, limit, ratio) = judged_of(&measured.worst);
        if !measured.declined.is_empty() {
            problems.push(cat(&[
                b"known_violations lists ",
                &listed,
                b", but the target declines ",
                measured.estimate.as_bytes(),
                b", which alone limits ",
                layer,
            ]));
        } else if limit == 0.0 {
            problems.push(cat(&[
                b"known_violations lists ",
                &listed,
                b", but no source limits ",
                layer,
            ]));
        } else if measured.over.is_empty() {
            problems.push(cat(&[
                b"known_violations lists ",
                &listed,
                b", whose worst wire is ",
                format_general(ratio, 3).as_bytes(),
                b" of its limit: remove it from the list",
            ]));
        } else if ratio > entry.at_most {
            problems.push(cat(&[
                &listed,
                b" is ",
                format_general(ratio, 3).as_bytes(),
                b" of its limit, more than the ",
                format_g(entry.at_most).as_bytes(),
                b" that known_violations accepts: ",
                describe(&measured.worst, &measured.layer).as_bytes(),
            ]));
        }
    }
    let listed: HashSet<(&[u8], &[u8])> = known
        .iter()
        .map(|((net, layer), _)| (net.as_slice(), layer.as_slice()))
        .collect();
    for net in &report.nets {
        for measured in &net.layers {
            if !measured.over.is_empty()
                && !listed.contains(&(net.net.as_bytes(), measured.layer.as_bytes()))
            {
                problems.push(cat(&[
                    &item(net.net.as_bytes(), measured.layer.as_bytes()),
                    b" is over its limit, which known_violations doesn't list on ",
                    report.pdk.as_bytes(),
                    b": ",
                    describe(&measured.worst, &measured.layer).as_bytes(),
                ]));
            }
        }
    }
    Ok(problems)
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
    String::from_utf8(describe_code_points(wire, layer.as_bytes()))
        .expect("the words of a str are a str")
}

/// `describe` of a layer's code points, which may hold a lone surrogate, as
/// a Python caller gives it.
pub fn describe_code_points(wire: &WireCurrent, layer: &[u8]) -> Bytes {
    let (size, unit): (Bytes, &str) = if wire.cuts != 0 {
        let on = if NODE_LAYERS.contains(&wire.below.as_str()) {
            format!(" on {}", wire.below)
        } else {
            String::new()
        };
        let plural = if wire.cuts > 1 { "s" } else { "" };
        (
            cat(&[
                format!("{} cut{plural} of ", wire.cuts).as_bytes(),
                layer,
                on.as_bytes(),
            ]),
            "mA a cut",
        )
    } else {
        let shapes = &wire.shapes;
        let mut across = shapes[..shapes.len().min(2)].join(", ");
        if shapes.len() > 2 {
            across.push_str(&format!(" and {} more", shapes.len() - 2));
        }
        (
            cat(&[
                layer,
                format!(
                    " {} um wide across {across}",
                    format_general(wire.width_um, 3)
                )
                .as_bytes(),
            ]),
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
    cat(&[
        format!(
            "{} {unit}{}, ",
            format_general(wire.value_ma, 3),
            figure_words(&wire.figure)
        )
        .as_bytes(),
        &size,
        format!(
            ", at ({}, {}) um{limited}; {}, {} resistances, {}",
            format_fixed(wire.x_um, 2),
            format_fixed(wire.y_um, 2),
            at(&wire.state, &wire.condition),
            wire.resistances,
            wire.exit
        )
        .as_bytes(),
    ])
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
            found.firmness,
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
    target: &[u8],
    no_check: &[u8],
    known: &Wires,
    children: &Children,
    events: &mut Vec<Event>,
) -> Result<Vec<Bytes>, Refusal> {
    let listed: Vec<Bytes> = sorted(known)
        .iter()
        .map(|((net, layer), _)| item(net, layer))
        .collect();
    let listed: Vec<&[u8]> = listed.iter().map(Vec::as_slice).collect();
    let given = OptOut {
        target,
        no_check,
        absent: "",
        unanswered: false,
    };
    let (verdict, unchecked) = pool_reading::opt_out_verdict(
        &declared(report),
        CHECK.as_bytes(),
        READS.as_bytes(),
        given,
        &listed,
    );
    if let Some(why) = unchecked {
        report.unchecked = encodable(&why, Event::Unchecked(why.clone()), events)?;
    }
    if let Some(verdict) = verdict {
        return Ok(verdict);
    }
    if !report.steering.is_empty() {
        return Ok(vec![report.steering.clone().into_bytes()]);
    }
    if report.states.is_empty() && report.activities.is_empty() {
        let said = if report.error.is_empty() {
            format!("the check measured nothing of {}", report.cell)
        } else {
            report.error.clone()
        };
        return Ok(vec![said.into_bytes()]);
    }
    mark_inner(report, children, events);
    let mut problems: Vec<Bytes> = splitlines(&report.error)
        .iter()
        .map(|line| line.as_bytes().to_vec())
        .collect();
    problems.extend(known_problems(report, known, events)?);
    Ok(problems)
}
