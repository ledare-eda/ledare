// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The checks after the run, on what a run that completes recorded
//! (proposals/done/procedural_layouts.md, "The rows are placed once", "The
//! host", "Statements"): the rows placed, and each row's and gap's value
//! that a word gave taken by `place_rows`; every terminal met by something
//! of the graph, a segment's end, an access, a via that stands at it or an
//! export, as the lowering refuses one that nothing meets, but at no place
//! of the script's; the blocks whose groups the statements stated before
//! the rows name by their members' paths, placed by the rows of cells; no
//! order, distance or statement of a choice of a terminal at a cell's pin
//! that the graph doesn't hold, which no node is; and the statements' checks against
//! all of them, of the images of a net's single cuts and relaxations under
//! the schematic's symmetry, which a script may state after the net. Each
//! failure is reported at the place of what fails, in the order of the
//! text.

use std::collections::BTreeSet;

use graph_rust_proto::ledare::routing::node;
use procedural_host::{Diagnostic, Place};

use statements::Stated;

use crate::host::{Inputs, images_problem};
use crate::recorder::Recorder;
use crate::stating::unplaced;
use crate::things::Kind;

/// The cell's pin of `item`, where it is a terminal at a cell's pin that
/// the graph doesn't hold: no node of the graph, as the graph holds a cell's
/// pin with the first thing that meets it, so that the lowering would find
/// nothing of that name.
fn unheld<'r>(recorder: &'r Recorder, item: &str) -> Option<&'r str> {
    let thing = recorder.routing.thing(item)?;
    let Kind::Terminal(terminal) = &thing.kind else {
        return None;
    };
    (terminal.cell && !recorder.routing.holds(thing)).then_some(terminal.source.as_str())
}

/// Why `of`, an order or a statement of a choice, can't name `item`, a
/// terminal at a cell's pin that the graph doesn't hold ([`unheld`]): its
/// support stands for it (`support`), as Stick's expansion orders a column
/// against a cell's pin.
fn unheld_ordered(recorder: &Recorder, item: &str, of: &str) -> Option<String> {
    unheld(recorder, item).map(|source| {
        format!(
            "{of} names the terminal `{item}`, at the cell's pin `{source}`, which nothing of \
             the graph meets, so that it is no node of the graph: name the pin's support, \
             `support({source:?})`, which stands for its terminal as the rows place it"
        )
    })
}

/// Why the distance `of` can't hold `item`, a terminal at a cell's pin that
/// the graph doesn't hold ([`unheld`]): a distance holds a pin by the point
/// where the graph's segments meet it, and a support is a rows' object, no
/// point, so the pin is routed to, as Stick's expansion bounds a column
/// that stands on a cell's pin by the pin's node that the column's join
/// makes.
fn unheld_distance(recorder: &Recorder, item: &str, of: &str) -> Option<String> {
    unheld(recorder, item).map(|source| {
        format!(
            "the distance `{of}` holds the terminal `{item}`, at the cell's pin `{source}`, \
             which nothing of the graph meets, so that it is no node of the graph, and has no \
             point that a distance holds: route to the pin, a segment that ends at it or a via \
             that stands at it, and bound that or the pin"
        )
    })
}

/// Of a subcell's run, whose path is `path`, each export of a terminal at a
/// head of its placed rows that the parameters' single cuts name by its path
/// (`at`, `<path>/<pin>`), refused at the export: the subcell's pin is then
/// the head, which a correspondence of the layout that places it may pair
/// with another subcell's pin, whose head nothing holds alike, as each
/// subcell's drawing states its own entries alone and the drawing step
/// compares the heads of its own rows. A head that the subcell doesn't
/// export is no pin of its, which no correspondence of the layout that
/// places it pairs.
pub(crate) fn exported_heads(recorder: &Recorder, path: &str) -> Vec<Diagnostic> {
    let Some(placed) = &recorder.placed else {
        return Vec::new();
    };
    let heads = placed.heads();
    let named: BTreeSet<&str> = (recorder.statements.iter())
        .filter_map(|statement| match statement {
            Stated::SingleCuts(cuts) => Some(cuts.at.iter().map(String::as_str)),
            _ => None,
        })
        .flatten()
        .filter(|entry| heads.contains_key(entry))
        .collect();
    if named.is_empty() {
        return Vec::new();
    }
    // The places of the exports that the graph holds, in their order: every
    // export but those that pass a cell's pin through, which the graph
    // doesn't hold.
    let passed: BTreeSet<usize> = recorder.passed_at.values().map(|p| p.call.start).collect();
    let places: Vec<&Place> = (recorder.exports.iter())
        .map(|(_, place)| place)
        .filter(|place| !passed.contains(&place.call.start))
        .collect();
    let graph = &recorder.routing.graph;
    let mut found = Vec::new();
    for (k, export) in graph.exports.iter().enumerate() {
        for name in std::iter::once(&export.segment).chain(&export.parts) {
            let Some(thing) = recorder.routing.thing(name) else {
                continue;
            };
            let Kind::Terminal(terminal) = &thing.kind else {
                continue;
            };
            if !named.contains(terminal.source.as_str()) {
                continue;
            }
            let words = format!(
                "`export` makes the head `{head}` the subcell's pin of `{net}`, and the \
                 parameters' `single_cuts` name the head by its path, `{path}/{head}`: a \
                 correspondence of the layout that places the subcell may pair that pin with \
                 another subcell's, whose head nothing holds alike, so a head that a subcell \
                 exports isn't named by its path; state its net whole, which every drawing holds \
                 alike, or name the head in no entry",
                head = terminal.source,
                net = export.net,
            );
            found.push(match places.get(k) {
                Some(place) => Diagnostic::at(place, words),
                None => Diagnostic::nowhere(words),
            });
        }
    }
    found
}

/// Every failure of the checks after a run of the script of `inputs` that
/// recorded `recorder`, in the order of the text; one at no place after
/// them.
pub(crate) fn check(inputs: &Inputs, recorder: &Recorder) -> Vec<Diagnostic> {
    let text = inputs.text();
    let mut failures: Vec<(usize, Diagnostic)> = Vec::new();
    let mut fail = |place: &Place, message: String| {
        failures.push((place.call.start, Diagnostic::at(place, message)));
    };
    if recorder.placed.is_none() {
        fail(
            &Place::end(text),
            "the script places no rows: `place_rows([...])` is called once".to_string(),
        );
    }
    for row in recorder.rows.iter().filter(|row| !row.taken) {
        fail(
            &row.place,
            format!(
                "the row `{}` is in no `place_rows([...])`: a row's word states nothing until \
                 `place_rows` takes it",
                row.name
            ),
        );
    }
    for gap in recorder.gaps.iter().filter(|gap| !gap.taken) {
        fail(
            &gap.place,
            format!(
                "the gap between `{}` and `{}` is in no `place_rows(..., gaps = [...])`: a gap's \
                 word states nothing until `place_rows` takes it",
                gap.a, gap.b
            ),
        );
    }
    // Each statement by paths stated before the rows were placed, of blocks
    // that the rows of cells place, once `place_rows` has placed them.
    if recorder.placed.is_some() {
        for stated in &recorder.paths {
            if let Some(words) = unplaced(stated.word, &stated.blocks, recorder, inputs) {
                fail(&stated.place, words);
            }
        }
    }
    // Every terminal of the graph met by something of it.
    let graph = &recorder.routing.graph;
    let mut met: BTreeSet<&str> = BTreeSet::new();
    for segment in &graph.segments {
        met.insert(&segment.start);
        met.insert(&segment.end);
    }
    for access in &graph.accesses {
        met.insert(&access.pin);
    }
    for n in &graph.nodes {
        if let Some(node::Kind::Via(via)) = &n.kind
            && let Some(at) = &via.at
        {
            met.insert(at);
        }
    }
    for export in &graph.exports {
        met.insert(&export.segment);
        met.extend(export.parts.iter().map(String::as_str));
    }
    // A terminal at a cell's pin, which the graph holds once something of
    // it meets the terminal, is met where it holds it, or where `export`
    // passed it through.
    for thing in &recorder.routing.things {
        let Kind::Terminal(terminal) = &thing.kind else {
            continue;
        };
        let held = recorder.routing.holds(thing);
        let unmet = if terminal.cell && !held {
            !recorder.exported.contains(&thing.index)
        } else {
            held && !met.contains(thing.name.as_str())
        };
        if unmet {
            fail(
                &thing.place,
                format!(
                    "the terminal `{}` meets nothing of the graph: no segment ends at it, no \
                     access leaves it, no via stands at it and no export names it, which the \
                     lowering refuses",
                    thing.name
                ),
            );
        }
    }
    // Each order, each distance and each statement of a choice that names
    // a terminal at a cell's pin that the graph doesn't hold, which no node
    // is.
    for order in &graph.orders {
        for item in &order.items {
            if let (Some(words), Some(place)) = (
                unheld_ordered(recorder, item, &format!("the order `{}`", order.name)),
                recorder.routing.named(&order.name),
            ) {
                fail(place, words);
            }
        }
    }
    for distance in &graph.distances {
        for item in [&distance.first, &distance.second] {
            if let (Some(words), Some(place)) = (
                unheld_distance(recorder, item, &distance.name),
                recorder.routing.named(&distance.name),
            ) {
                fail(place, words);
            }
        }
    }
    for (statement, stating) in recorder.statements.iter().zip(&recorder.origins) {
        let items = match statement {
            Stated::Ordered(o) => vec![&o.first, &o.second],
            Stated::Sided(s) => vec![&s.other],
            _ => continue,
        };
        for item in items {
            let of = format!("the statement {statement}");
            if let (Some(words), Some(place)) =
                (unheld_ordered(recorder, item, &of), &stating.place)
            {
                fail(place, words);
            }
        }
    }
    // Every via named as a head of the placed rows, by its gate terminal's
    // pin, which the parameters' `single_cuts` name the head by in `at`,
    // whatever its `cuts` and wherever the script made it, before the rows
    // or as an image's copy: refused where it was made, so that a name in
    // `at` is a head's or a via's alone.
    if let Some(placed) = &recorder.placed {
        let heads = placed.heads();
        for thing in &recorder.routing.things {
            if matches!(thing.kind, Kind::Via(_))
                && let Some(net) = heads.get(thing.name.as_str())
            {
                fail(
                    &thing.place,
                    format!(
                        "the via's name `{}` is the pin of a head of the placed rows, on `{net}`, \
                         which the parameters' `single_cuts` name the head by in `at`: name the \
                         via otherwise",
                        thing.name
                    ),
                );
            }
        }
    }
    // The statements' images, once every statement is stated.
    let mut nowhere = Vec::new();
    let rows = recorder.placed.as_ref().map(|p| p.checked.as_slice());
    if let Some((k, words)) = images_problem(inputs, rows, &recorder.statements) {
        let stating = recorder.origins.get(k);
        match stating.map(|s| (&s.place, &s.field)) {
            Some((Some(place), _)) => fail(place, words),
            Some((None, Some(field))) => nowhere.push(Diagnostic::nowhere(format!(
                "the parameters' `{field}`: {words}"
            ))),
            _ => nowhere.push(Diagnostic::nowhere(words)),
        }
    }
    failures.sort_by_key(|(start, _)| *start);
    failures
        .into_iter()
        .map(|(_, failure)| failure)
        .chain(nowhere)
        .collect()
}
