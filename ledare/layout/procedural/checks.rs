//! The checks after the run, on what a run that completes recorded
//! (proposals/done/procedural_layouts.md, "The rows are placed once", "The
//! host", "Statements"): the rows placed, and each row's and gap's value
//! that a word gave taken by `place_rows`; every terminal met by something
//! of the graph, a segment's end, an access, a via that stands at it or an
//! export, as the lowering refuses one that nothing meets, but at no place
//! of the script's; the blocks whose groups the statements stated before
//! the rows name by their members' paths, placed by the rows of cells; and
//! the statements' checks against all of them, of the images of a net's
//! single cuts and relaxations under the schematic's symmetry, which a
//! script may state after the net. Each failure is reported at the place of
//! what fails, in the order of the text.

use std::collections::BTreeSet;

use graph_rust_proto::ledare::routing::node;
use procedural_host::{Diagnostic, Place};

use crate::host::{Inputs, images_problem};
use crate::recorder::Recorder;
use crate::stating::unplaced;
use crate::things::Kind;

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
            if let Some(words) = unplaced(stated.word, &stated.blocks, recorder) {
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
