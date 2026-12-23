// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The view's content filled from what a spec check reads: the bench and the
//! spec read and checked by the runner's loading (`spec_fixtures::load`)
//! against the block's circuit from its schematic, its built parameters and
//! requirements on the PDK and the types' descriptions; each test's
//! conditions resolved as the runner resolves them; and each expression that
//! the files fix evaluated as the runner evaluates it, in its scope.
//!
//! The block under test is the circuit from the block's schematic alone, as
//! `<block>_<pdk>_schematic_circuit` writes it, in place of what a check's
//! `dut` program writes, which after layout reads the layout's cell: its ports, children
//! and MOSFETs are what the checker and `schematic()` read of it. So the view
//! gives nothing that reads the layout (`layout().area`) or the gradients
//! that every spec assumes (`process()`), which only that program carries.

use std::collections::{BTreeMap, BTreeSet};

use buffa::MessageField;
use circuit_rust_proto::ledare::{Connection, Instance, Module, Netlist, Package, module};
use pdk_rust_proto::ledare::Pdk;
use quantity::evaluator::Value;
use schematic_geometry::scene_proto::Scene;
use spec_fixtures::conditions::{Condition, SupplyCap, resolve, supply_cap};
use spec_fixtures::load::{Block, Loaded, Text, loaded};
use spec_fixtures::scope::{Scope, evaluated, evaluated_list, number_of};
use spec_fixtures::{BlockUnderTest, compile};
use spec_format::model::{
    self as format, Axis, ConditionOverride, Expression, FixtureUse, Formula, argument, axis,
    element, expectation, formula, measure, source,
};
use spec_format::{
    CONDITION, FieldType, FileDescriptorSet, LAYOUT, MeasurementType, PARAMETERS, PROCESS,
    REQUIREMENTS, Values, canonical_expression, shown,
};

use crate::fixture_view;
use crate::proto;

/// What the view is made of: the files and what a check reads beside them.
pub struct Inputs<'a> {
    pub block: &'a str,
    pub pdk_name: &'a str,
    pub bench: Text<'a>,
    pub spec: Text<'a>,
    pub descriptors: FileDescriptorSet,
    pub parameters_type: &'a str,
    pub requirements_type: &'a str,
    pub types: Vec<MeasurementType>,
    /// The block's circuit from its schematic alone.
    pub circuit: Package,
    /// Its parameters and requirements on the PDK, binary messages of the
    /// block's types.
    pub parameters: Vec<u8>,
    pub requirements: Vec<u8>,
    pub pdk: Pdk,
    /// Each fixture's checked picture, by its name, as `bench_scenes`
    /// writes it.
    pub scenes: BTreeMap<String, Scene>,
    /// The spec checks whose results the view shows, before layout and
    /// after it, where it shows them.
    pub schematic: Option<crate::results::Check>,
    pub extracted: Option<crate::results::Check>,
    /// The probe group of the block's views, `<block's label>@<pdk>`, in
    /// which the fixtures' views tell and follow the page's selection.
    pub probe_group: &'a str,
    /// The block's own drawn scene, of a block of a `.schi` schematic, on
    /// which a line's detail shows a call's operating point.
    pub block_scene: Option<Scene>,
    /// The block's drawing and each distinct drawn module below it, of a
    /// block of a `.schi` schematic, which the page holds once and its
    /// fixtures' blocks under test and the block's view open
    /// (`schematic_view::hierarchy`).
    pub block_levels: Option<schematic_view::Hierarchy>,
    /// What the target's spec checks leave out (`unsimulated` in BUILD.bazel):
    /// `(kind, why)` pairs from `--unsimulated=<kind>|<why>`.
    pub unsimulated: Vec<(String, String)>,
    /// Keep every condition's curves, figures, operating points and per-member
    /// samples without applying `curves::BUDGET` (`--all-curves`).
    pub all_curves: bool,
    /// Keep saved simulator vectors alongside each call's type figure
    /// (`--saved-curves`); when false, calls with a non-panel-less figure omit
    /// their saved vectors and cost the budget only their figure, operating
    /// points, and omission record.
    pub saved_curves: bool,
}

/// The sentinel cell error meaning the report had no measurement at that
/// condition (not a simulator failure). Matches `js/context.mjs`'s `NONE` and
/// `results.rs::tightest_first`.
pub(crate) const NO_MEASUREMENT: &str = "no measurement at this condition";

/// The sentinel cell error meaning the condition was intentionally omitted
/// from the post-layout check by `after_layout(conditions = ...)` (not a
/// simulator failure or missing measurement). Matches `js/context.mjs`'s
/// `NOT_RUN_AFTER_LAYOUT` and `results.rs::tightest_first`.
pub(crate) const NOT_RUN_AFTER_LAYOUT: &str = "not run after layout";

/// Characters that break a line in `ledare/listing.bzl`'s `LINE_BREAKS`
/// (matching Python's `str.splitlines()`).
const LINE_BREAKS: [char; 10] = [
    '\n', '\x0b', '\x0c', '\r', '\x1c', '\x1d', '\x1e', '\u{0085}', '\u{2028}', '\u{2029}',
];

/// Parses one `--unsimulated=<kind>|<why>` flag value by splitting once on `'|'`.
pub fn parse_unsimulated(value: &str) -> Result<(String, String), String> {
    let Some((kind, why)) = value.split_once('|') else {
        return Err(format!(
            "--unsimulated={value} isn't --unsimulated=<kind>|<why>"
        ));
    };
    if kind.is_empty() || why.trim().is_empty() {
        return Err(format!(
            "--unsimulated={value} isn't --unsimulated=<kind>|<why>"
        ));
    }
    Ok((kind.to_string(), why.to_string()))
}

/// Validates `(kind, why)` pairs from `Inputs.unsimulated` and sorts them by kind.
fn validate_unsimulated(entries: Vec<(String, String)>) -> Result<Vec<proto::Reason>, Vec<String>> {
    let mut allowed: Vec<&str> = reading::words::UNSIMULATED
        .iter()
        .map(|(kind, _)| *kind)
        .collect();
    allowed.sort_unstable();
    let mut by_kind: BTreeMap<String, String> = BTreeMap::new();
    let mut errors = Vec::new();
    for (kind, why) in entries {
        if !reading::words::UNSIMULATED.iter().any(|(k, _)| *k == kind) {
            errors.push(format!(
                "unsimulated: {kind} is no simulation that a spec check leaves out; those are {}",
                allowed.join(", ")
            ));
            continue;
        }
        if by_kind.contains_key(&kind) {
            errors.push(format!("unsimulated: {kind} is listed more than once"));
            continue;
        }
        if why.trim().is_empty() {
            errors.push(format!("unsimulated: {kind} has a blank reason"));
            continue;
        }
        if why.contains(LINE_BREAKS) {
            errors.push(format!(
                "unsimulated: {kind} has a reason with a line break"
            ));
            continue;
        }
        by_kind.insert(kind, why);
    }
    if !errors.is_empty() {
        return Err(errors);
    }
    Ok(by_kind
        .into_iter()
        .map(|(name, why)| proto::Reason {
            name,
            why,
            ..Default::default()
        })
        .collect())
}

/// Whether `line` carries a real error (an ownership error, a test-level error
/// in `erred`, or an unmeasured cell, a condition's or of a line of groups a
/// group's, with an error other than `NO_MEASUREMENT` or
/// `NOT_RUN_AFTER_LAYOUT`), matching `js/model.mjs`'s `stageOf` error
/// precedence.
pub(crate) fn line_has_error(line: &proto::Line, erred: &[&proto::Problem]) -> bool {
    !line.unowned.is_empty()
        || !line.refused.is_empty()
        || !erred.is_empty()
        || crate::results::line_cells(line)
            .iter()
            .copied()
            .any(crate::results::cell_erred)
}

/// What a line of `test_name` says where `results`' check, before layout,
/// left its test out, as it needs the drawn layout
/// (`Results.left_to_layout`), its value and why, or None: "after layout"
/// where `view` holds a check after layout, which judges it; else "needs
/// layout", promising no check after layout, which a target that draws no
/// layout lacks, and of which a view before layout alone can't tell
/// (decisions/specs.md, "A spec check before layout reads none of the
/// block's layout, ..."). As `js/model.mjs`'s `leftToLayoutWords` says it.
pub(crate) fn left_to_layout(
    view: &proto::BenchView,
    results: &proto::Results,
    test_name: &str,
) -> Option<(&'static str, &'static str)> {
    let left = results
        .left_to_layout
        .iter()
        .any(|test| test == test_name || test.strip_prefix("test_") == Some(test_name));
    if !left {
        return None;
    }
    Some(if view.extracted.as_option().is_some() {
        (
            "after layout",
            "Left to the check after layout, as it needs the drawn layout",
        )
    } else {
        (
            "needs layout",
            "Needs the drawn layout, which a check before layout doesn't read",
        )
    })
}

/// Joins sentences without doubling trailing sentence-ending punctuation.
fn join_sentences(sentences: &[String]) -> String {
    let mut out = String::new();
    for sentence in sentences {
        if !out.is_empty() {
            if out.trim_end().ends_with(['.', '!', '?']) {
                out.push(' ');
            } else {
                out.push_str(". ");
            }
        }
        out.push_str(sentence);
    }
    out
}

/// Sentences describing `view.unsimulated` in `reading::words::describe_unsimulated`'s words.
pub(crate) fn unsimulated_sentences(view: &proto::BenchView) -> Vec<String> {
    let left_out: Vec<(String, String)> = view
        .unsimulated
        .iter()
        .filter(|r| {
            reading::words::UNSIMULATED
                .iter()
                .any(|(k, _)| *k == r.name)
        })
        .map(|r| (r.name.clone(), r.why.clone()))
        .collect();
    if left_out.is_empty() {
        return Vec::new();
    }
    reading::words::describe_unsimulated(&left_out).unwrap_or_default()
}

/// If `test_name` declares any measure whose population is listed in
/// `view.unsimulated`, returns the sentence(s) describing why it was left out.
pub(crate) fn test_unsimulated(view: &proto::BenchView, test_name: &str) -> Option<String> {
    if view.unsimulated.is_empty() {
        return None;
    }
    let test = view.tests.iter().find(|t| t.name == test_name)?;
    let mut matched: Vec<(String, String)> = Vec::new();
    for measure in &test.measures {
        if measure.population.is_empty() || matched.iter().any(|(k, _)| k == &measure.population) {
            continue;
        }
        if let Some(entry) = view
            .unsimulated
            .iter()
            .find(|r| r.name == measure.population)
            && reading::words::UNSIMULATED
                .iter()
                .any(|(k, _)| *k == entry.name)
        {
            matched.push((entry.name.clone(), entry.why.clone()));
        }
    }
    if matched.is_empty() {
        return None;
    }
    let sentences = reading::words::describe_unsimulated(&matched).ok()?;
    (!sentences.is_empty()).then(|| join_sentences(&sentences))
}

/// The net that `path`, a probe's, is on before layout, as the block's
/// own views name it, of the block's circuit `circuit`, where it names a device's terminal or an instance's
/// port inside the block under test, its first part, by the reading's
/// walk (ledare/sim/compile/reading.rs) of the block's circuit placed as
/// that part: a net of the block's own, by its instances and its name
/// joined by a dot, `XBUF.mid`, or a port's, `a`; empty of a net's path
/// and of one that the walk refuses, which the checker refuses.
pub(crate) fn reading_net(circuit: Option<&Package>, path: &str) -> String {
    let Ok((instances, circuit_references::Leaf::Connection(_))) =
        circuit_references::Reference::parse(path)
    else {
        return String::new();
    };
    let (Some(dut), Some(circuit)) = (instances.first(), circuit) else {
        return String::new();
    };
    let Some(top) = circuit
        .modules
        .iter()
        .find(|module| module.name == circuit.top)
    else {
        return String::new();
    };
    // The block placed as the path's first part, each of its ports on a
    // net of the port's name, of no ground, so that a net that the walk
    // carries up through a port is that port.
    let ports: Vec<String> = top.ports.iter().map(|port| port.name.clone()).collect();
    let mut placed = circuit.clone();
    placed.top = "__placed".to_string();
    placed.modules.push(Module {
        name: placed.top.clone(),
        body: Some(module::Body::Netlist(Box::new(Netlist {
            nets: ports.clone(),
            instances: vec![Instance {
                name: (*dut).to_string(),
                module: circuit.top.clone(),
                connections: ports
                    .iter()
                    .map(|port| Connection {
                        port: port.clone(),
                        net: port.clone(),
                        ..Default::default()
                    })
                    .collect(),
                ..Default::default()
            }],
            ..Default::default()
        }))),
        ..Default::default()
    });
    let Ok(reading) = sim_compile_reading::reading_with(&placed, |_| None, path, |_| Ok(None))
    else {
        return String::new();
    };
    match reading.terms.first().and_then(|term| term.node.as_ref()) {
        Some(node) => node
            .inside
            .iter()
            .skip(1)
            .map(String::as_str)
            .chain(std::iter::once(node.node.as_str()))
            .collect::<Vec<_>>()
            .join("."),
        None => String::new(),
    }
}

/// The view of `inputs`, or every reason that its files don't check.
///
/// # Safety
///
/// No file under the results' directories of `inputs`' pools may be
/// modified or truncated while this runs, as it reads plots through maps of
/// their files (`spec_runner::results`'s account).
pub unsafe fn view(inputs: Inputs) -> Result<proto::BenchView, Vec<String>> {
    let unsimulated = validate_unsimulated(inputs.unsimulated)?;
    let block = BlockUnderTest {
        pdk: MessageField::some(inputs.pdk.clone()),
        dut: MessageField::some(compile::Fixture {
            testbench: MessageField::some(inputs.circuit.clone()),
            ..Default::default()
        }),
        parameters: inputs.parameters,
        requirements: inputs.requirements,
        schematic: MessageField::some(inputs.circuit),
        ..Default::default()
    };
    let loaded = loaded(
        inputs.bench,
        inputs.spec,
        Block {
            block,
            descriptors: inputs.descriptors,
            parameters_type: inputs.parameters_type.to_string(),
            requirements_type: inputs.requirements_type.to_string(),
            types: inputs.types,
        },
    )?;
    let filler = Filler {
        loaded: &loaded,
        pdk: &inputs.pdk,
        probe_group: inputs.probe_group,
        block_title: inputs
            .block_levels
            .as_ref()
            .map(|levels| levels.root.title.as_str()),
        block_boxes: level_boxes(inputs.block_levels.as_ref()),
    };
    let mut view = filler.view(inputs.block, inputs.pdk_name, &inputs.scenes)?;
    view.probe_group = inputs.probe_group.to_string();
    view.unsimulated = unsimulated;
    if let Some(check) = &inputs.schematic {
        view.schematic = MessageField::some(filler.results(&view, check)?);
    }
    if let Some(check) = &inputs.extracted {
        view.extracted = MessageField::some(filler.results(&view, check)?);
    }
    // Each row's id, of a label that several rows of a test have
    // (`results::assign_rows`).
    let rows = crate::results::assign_rows(
        &view.tests,
        view.schematic.as_option_mut(),
        view.extracted.as_option_mut(),
    );
    crate::results::reader_rows(&mut view, &rows);
    // A line that one check holds nothing of, its limit the spec's, in the
    // unit of its line in the other check (`results::align_stated`).
    if let (Some(before), Some(after)) = (
        view.schematic.as_option_mut(),
        view.extracted.as_option_mut(),
    ) {
        crate::results::align_stated(&view.tests, before, after);
    }
    // Each check's curves, once both checks' lines are known, of which the
    // conditions that keep theirs past the budget are (`curves::calls`).
    let before: Vec<proto::Line> = view
        .schematic
        .as_option()
        .map(|r| r.lines.clone())
        .unwrap_or_default();
    let after: Vec<proto::Line> = view
        .extracted
        .as_option()
        .map(|r| r.lines.clone())
        .unwrap_or_default();
    // The DUT's element of each call's fixture, by its test and measure.
    let mut duts: BTreeMap<(String, String), String> = BTreeMap::new();
    for test in &view.tests {
        for measure in &test.measures {
            let fixture = view
                .measurements
                .iter()
                .find(|m| m.name == measure.instance)
                .and_then(|m| m.fixture.as_option());
            if let Some(found) =
                fixture.and_then(|f| view.fixtures.iter().find(|x| x.name == f.fixture))
            {
                duts.insert((test.name.clone(), measure.name.clone()), found.dut.clone());
            }
        }
    }
    let dut_of = |call: &crate::curves::Call| -> Option<String> {
        duts.get(&(call.test.clone(), call.measure.clone()))
            .cloned()
    };
    for (check, own, theirs) in [
        (&inputs.schematic, &before, &after),
        (&inputs.extracted, &after, &before),
    ] {
        let favoured = favoured_conditions(&view, own, theirs);
        let (calls, first) = if check.as_ref().and_then(|c| c.pool.as_ref()).is_some() {
            Some(crate::curves::calls(&view, own, theirs))
        } else {
            None
        }
        .unzip();
        let results = if std::ptr::eq(own, &before) {
            view.schematic.as_option_mut()
        } else {
            view.extracted.as_option_mut()
        };
        let Some(results) = results else {
            continue;
        };
        // The types' figures and favoured-condition per-member samples take
        // their share of the budget before operating points and curves.
        let figures = {
            let mut written = String::new();
            crate::figures::json(&results.figures, &[], &mut written);
            written.len()
        };
        let (all_ms_bytes, favoured_ms_bytes) = member_samples_bytes(results, &favoured);
        let mut other_bytes = figures;
        let mut already_budgeted = false;
        if let Some(pool) = check.as_ref().and_then(|c| c.pool.as_ref()) {
            let calls = calls.expect("calls computed when pool present");
            let first = first.expect("first computed when pool present");
            // The operating points take theirs, at most a quarter of what is
            // left, before the curves.
            let reserved = figures + favoured_ms_bytes;
            let op_budget = if inputs.all_curves {
                usize::MAX
            } else {
                crate::curves::BUDGET.saturating_sub(reserved) / 4
            };
            // SAFETY: this function's own contract, of the pool's results.
            let points = unsafe { crate::op::read(pool, &calls, &first, op_budget, &dut_of) };
            let op_bytes: usize = points.snapshots.iter().map(crate::op::size).sum();
            let omitted_curves: BTreeSet<(String, u32, String)> = if inputs.saved_curves {
                BTreeSet::new()
            } else {
                results
                    .figures
                    .iter()
                    .filter(|f| {
                        f.figure
                            .as_option()
                            .is_some_and(|fig| !fig.panels.is_empty())
                    })
                    .map(|f| (f.test.clone(), f.condition, f.measure.clone()))
                    .collect()
            };
            let curves_budget = if inputs.all_curves {
                usize::MAX
            } else {
                crate::curves::BUDGET
            };
            // SAFETY: this function's own contract, of the pool's results.
            let mut curves = unsafe {
                crate::curves::read_with_omitted(
                    pool,
                    &calls,
                    &first,
                    &omitted_curves,
                    reserved + op_bytes,
                    curves_budget,
                )
            };
            results.operating_points = MessageField::some(points);
            already_budgeted = curves.budgeted;
            // Past the threshold, keep only the favoured conditions' figures
            // (and any error-only figure entries so type errors stay visible),
            // recording every trimmed figure call in `curves.dropped` and
            // retaining its field places and axes so every condition's limit
            // can still be drawn on a matching fallback axis.
            if curves.budgeted {
                let mut kept_figures = Vec::new();
                let mut dropped: BTreeSet<(String, u32, String)> = curves
                    .dropped
                    .iter()
                    .map(|d| (d.test.clone(), d.condition, d.measure.clone()))
                    .collect();
                for f in results.figures.drain(..) {
                    if first.iter().any(|c| {
                        (&c.test, c.condition, &c.measure) == (&f.test, f.condition, &f.measure)
                    }) {
                        kept_figures.push(f);
                    } else if let Some(figure) = f.figure.as_option() {
                        dropped.insert((f.test.clone(), f.condition, f.measure.clone()));
                        let fields: Vec<proto::PlacedField> = figure
                            .fields
                            .iter()
                            .filter_map(|place| {
                                let panel = figure.panels.get(place.panel as usize)?;
                                let axis = match place.axis.as_known() {
                                    Some(crate::figures::Side::X) => panel.x.as_option(),
                                    Some(crate::figures::Side::Y) => panel.y.as_option(),
                                    _ => None,
                                }?;
                                Some(proto::PlacedField {
                                    field: place.field.clone(),
                                    panel: place.panel,
                                    axis: place.axis,
                                    on: MessageField::some(axis.clone()),
                                    ..Default::default()
                                })
                            })
                            .collect();
                        if !fields.is_empty() {
                            results.dropped_figure_places.push(proto::CallFigurePlaces {
                                test: f.test,
                                condition: f.condition,
                                measure: f.measure,
                                fields,
                                ..Default::default()
                            });
                        }
                    } else {
                        kept_figures.push(f);
                    }
                }
                results.figures = kept_figures;
                curves.dropped = dropped
                    .into_iter()
                    .map(|(test, condition, measure)| proto::DroppedCall {
                        test,
                        condition,
                        measure,
                        ..Default::default()
                    })
                    .collect();
            }
            other_bytes = figures + op_bytes + crate::curves::bytes(&curves);
            results.curves = MessageField::some(curves);
        }
        if all_ms_bytes > 0 && !inputs.all_curves {
            budget_member_samples(
                results,
                &favoured,
                other_bytes,
                already_budgeted,
                crate::curves::BUDGET,
            );
        }
    }
    // The block's own schematic, where a check kept operating points.
    let kept = [view.schematic.as_option(), view.extracted.as_option()]
        .into_iter()
        .flatten()
        .any(|r| {
            r.operating_points
                .as_option()
                .is_some_and(|p| !p.snapshots.is_empty())
        });
    if let (Some(scene), true) = (&inputs.block_scene, kept) {
        let level = inputs
            .block_levels
            .as_ref()
            .map(|levels| (levels.root.title.as_str(), filler.block_boxes.as_slice()));
        view.block_picture = fixture_view::block_view(scene, inputs.probe_group, level)
            .map_err(|why| vec![format!("the block's schematic: {why}")])?;
        view.block_parts = scene
            .parts
            .iter()
            .map(|part| proto::BlockPart {
                name: part.name.clone(),
                kind: part.kind.clone(),
                size: part.size_text.clone(),
                connections: part
                    .pins
                    .iter()
                    .map(|pin| proto::PortNet {
                        port: pin.name.clone(),
                        net: pin.net.clone(),
                        ..Default::default()
                    })
                    .collect(),
                ..Default::default()
            })
            .collect();
    }
    // The block's levels, held once, which its fixtures' blocks under test
    // and its view open.
    if let Some(levels) = &inputs.block_levels {
        view.block_levels = schematic_view::html::shared_levels(&levels.levels());
        let has_child_forms = [view.schematic.as_option(), view.extracted.as_option()]
            .into_iter()
            .flatten()
            .any(|r| !r.child_forms.is_empty());
        if has_child_forms {
            let mut mapped = Vec::new();
            for (idx, level) in std::iter::once(&levels.root)
                .chain(&levels.children)
                .enumerate()
            {
                let instances: Vec<proto::InstanceField> = level
                    .model
                    .parts
                    .iter()
                    .filter(|p| p.kind == "instance" && !p.child_field.is_empty())
                    .map(|p| proto::InstanceField {
                        instance: p.name.clone(),
                        field: p.child_field.clone(),
                        ..Default::default()
                    })
                    .collect();
                if !instances.is_empty() {
                    mapped.push(proto::LevelChildFields {
                        level: u32::try_from(idx).unwrap_or(u32::MAX),
                        instances,
                        ..Default::default()
                    });
                }
            }
            view.block_child_fields = mapped;
        }
    }
    Ok(view)
}

/// For each line in `own` (by `(test, label)`), the conditions that keep their
/// curves, figures and per-member samples past `curves::BUDGET`.
pub(crate) fn favoured_conditions(
    view: &proto::BenchView,
    own: &[proto::Line],
    theirs: &[proto::Line],
) -> BTreeMap<(String, String), BTreeSet<u32>> {
    let mut favoured = BTreeMap::new();
    for line in own {
        let Some(test) = view.tests.iter().find(|t| t.name == line.test) else {
            continue;
        };
        let conditions = test
            .conditions
            .as_option()
            .map(|c| c.conditions.as_slice())
            .unwrap_or_default();
        let other = theirs.iter().find(|l| crate::results::same_row(l, line));
        // Of a label that several rows have, their conditions together: a
        // row of groups keeps none of its own, and samples are a
        // condition's line's.
        favoured
            .entry((line.test.clone(), line.label.clone()))
            .or_insert_with(BTreeSet::new)
            .extend(crate::curves::kept_conditions(conditions, line, other));
    }
    favoured
}

/// Estimated page-JSON bytes of non-judged per-member samples in `results`:
/// `(all_conditions, favoured_conditions)`. Matches `results_html`'s packed
/// representation (`["c", value, count]` for constant runs, base64 float64
/// otherwise) and skips the judged member (carried in `Samples.values`).
pub(crate) fn member_samples_bytes(
    results: &proto::Results,
    favoured: &BTreeMap<(String, String), BTreeSet<u32>>,
) -> (usize, usize) {
    let judged_of = |s: &proto::Samples| -> Option<&str> {
        results
            .lines
            .iter()
            // A line of conditions', whose samples these are; a row of
            // groups, which a label may share, has none.
            .find(|l| l.test == s.test && l.label == s.label && l.groups.is_empty())
            .and_then(|l| l.cells.get(s.condition as usize))
            .and_then(|c| c.every_key.as_deref())
    };
    let mut all = 0usize;
    let mut kept = 0usize;
    for s in &results.samples {
        if s.members.is_empty() {
            continue;
        }
        let judged = judged_of(s);
        let bytes: usize = s
            .members
            .iter()
            .filter(|m| judged != Some(m.key.as_str()))
            .map(|m| {
                if !m.note.is_empty() {
                    m.key.len() + m.note.len() + 12
                } else if let Some(&first) = m.values.first()
                    && first.is_finite()
                    && m.values.iter().all(|v| v.to_bits() == first.to_bits())
                {
                    m.key.len() + 28
                } else {
                    m.key.len() + (m.values.len() * 8).div_ceil(3) * 4 + 14
                }
            })
            .sum();
        all += bytes;
        if favoured
            .get(&(s.test.clone(), s.label.clone()))
            .is_some_and(|set| set.contains(&s.condition))
        {
            kept += bytes;
        }
    }
    (all, kept)
}

/// Drops non-judged per-member samples on non-favoured conditions when the
/// check's figures, operating points, curves and member samples pass `budget`
/// (or curves already passed it), keeping the judged member's `Samples.values`
/// at every condition and marking dropped conditions `members_budgeted`.
pub(crate) fn budget_member_samples(
    results: &mut proto::Results,
    favoured: &BTreeMap<(String, String), BTreeSet<u32>>,
    other_bytes: usize,
    already_budgeted: bool,
    budget: usize,
) {
    let (all_ms, _) = member_samples_bytes(results, favoured);
    if all_ms == 0 || (!already_budgeted && other_bytes + all_ms <= budget) {
        return;
    }
    let judged_keys: BTreeMap<(String, String, u32), String> = results
        .lines
        .iter()
        .flat_map(|line| {
            line.cells.iter().filter_map(|cell| {
                cell.every_key.as_ref().map(|k| {
                    (
                        (line.test.clone(), line.label.clone(), cell.condition),
                        k.clone(),
                    )
                })
            })
        })
        .collect();
    for s in &mut results.samples {
        if s.members.is_empty() {
            continue;
        }
        let is_favoured = favoured
            .get(&(s.test.clone(), s.label.clone()))
            .is_some_and(|set| set.contains(&s.condition));
        if is_favoured {
            continue;
        }
        let judged = judged_keys
            .get(&(s.test.clone(), s.label.clone(), s.condition))
            .map(String::as_str);
        let had_others = s.members.iter().any(|m| judged != Some(m.key.as_str()));
        s.members.clear();
        if had_others {
            s.members_budgeted = true;
        }
    }
}

pub(crate) struct Filler<'a> {
    pub(crate) loaded: &'a Loaded,
    pub(crate) pdk: &'a Pdk,
    pub(crate) probe_group: &'a str,
    /// The block's title where the page holds its levels, which a
    /// fixture's block under test opens, and each level's view box, the
    /// block's first, whose tallest every view that shows them keeps.
    pub(crate) block_title: Option<&'a str>,
    pub(crate) block_boxes: Vec<[f64; 4]>,
}

/// Each level's view box of the block's levels, the block's first.
fn level_boxes(levels: Option<&schematic_view::Hierarchy>) -> Vec<[f64; 4]> {
    levels.map_or_else(Vec::new, |levels| {
        levels.levels().iter().map(|level| level.view_box).collect()
    })
}

/// Which file an expression is of, whose formulas it reads.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Of {
    Bench,
    Spec,
}

impl Filler<'_> {
    fn view(
        &self,
        block: &str,
        pdk_name: &str,
        scenes: &BTreeMap<String, Scene>,
    ) -> Result<proto::BenchView, Vec<String>> {
        let loaded = self.loaded;
        let one = |why: String| vec![why];
        let nominal = Condition::default();
        let nominal_supply = nominal.vdd(self.pdk).map_err(one)?;
        let cap = supply_cap(self.pdk).map_err(one)?;
        let mut tests = Vec::new();
        for test in &loaded.spec.tests {
            tests.push(self.test(test).map_err(one)?);
        }
        let mut measurements: Vec<proto::Measurement> = loaded
            .bench
            .measurements
            .iter()
            .map(|instance| self.measurement(instance, scenes, cap.as_ref()))
            .collect();
        for measurement in &mut measurements {
            measurement.readers = readers(&tests, &measurement.name);
        }
        let dc_states = loaded
            .spec
            .dc_states
            .iter()
            .map(|state| proto::Hook {
                name: state.name.clone(),
                doc: state.doc.clone(),
                fixture: MessageField::some(self.fixture_use(&state.fixture, Of::Spec)),
                typical: state.typical,
                steered: state
                    .steered
                    .as_option()
                    .map(|port| vec![port.name.clone()])
                    .unwrap_or_default(),
                ..Default::default()
            })
            .collect::<Vec<_>>();
        let activities = loaded
            .spec
            .activities
            .iter()
            .map(|activity| {
                let mut times = Vec::new();
                for (name, expression) in [
                    ("stop", activity.stop.as_option()),
                    ("step", activity.step.as_option()),
                    ("max_step", activity.max_step.as_option()),
                    ("period", activity.period.as_option()),
                ] {
                    if let Some(expression) = expression {
                        times.push(self.valued(name, expression, Of::Spec, &[]));
                    }
                }
                proto::Hook {
                    name: activity.name.clone(),
                    doc: activity.doc.clone(),
                    fixture: MessageField::some(self.fixture_use(&activity.fixture, Of::Spec)),
                    steered: activity.steered.iter().map(|p| p.name.clone()).collect(),
                    times,
                    ..Default::default()
                }
            })
            .collect::<Vec<_>>();
        let mut reasons = Vec::new();
        for (name, reason) in [
            ("no_dc_state", loaded.spec.no_dc_state.as_option()),
            ("no_activity", loaded.spec.no_activity.as_option()),
            ("no_steering", loaded.spec.no_steering.as_option()),
        ] {
            if let Some(reason) = reason.filter(|reason| !reason.why.is_empty()) {
                reasons.push(proto::Reason {
                    name: name.to_string(),
                    why: reason.why.clone(),
                    ..Default::default()
                });
            }
        }
        let mut fixtures = Vec::new();
        for fixture in &loaded.bench.fixtures {
            let mut filled = self.fixture(fixture, scenes.get(&fixture.name))?;
            filled.measurements = loaded
                .bench
                .measurements
                .iter()
                .filter(|instance| instance.fixture.fixture.name == fixture.name)
                .map(|instance| instance.name.clone())
                .collect();
            filled.hooks = dc_states
                .iter()
                .chain(&activities)
                .filter(|hook| {
                    hook.fixture
                        .as_option()
                        .is_some_and(|used| used.fixture == fixture.name)
                })
                .map(|hook| hook.name.clone())
                .collect();
            fixtures.push(filled);
        }
        Ok(proto::BenchView {
            block: block.to_string(),
            pdk: pdk_name.to_string(),
            bench_file: loaded.bench_file.clone(),
            spec_file: loaded.spec_file.clone(),
            tests,
            dc_states,
            activities,
            reasons,
            fixtures,
            measurements,
            nominal_supply: MessageField::some(figure(&Value::new(nominal_supply, "V"))),
            ..Default::default()
        })
    }

    fn formulas(&self, of: Of) -> &[Formula] {
        match of {
            Of::Bench => &self.loaded.bench.formulas,
            Of::Spec => &self.loaded.spec.formulas,
        }
    }

    pub(crate) fn file(&self, of: Of) -> &str {
        match of {
            Of::Bench => &self.loaded.bench_file,
            Of::Spec => &self.loaded.spec_file,
        }
    }

    fn test(&self, test: &format::Test) -> Result<proto::Test, String> {
        let loaded = self.loaded;
        let expanded =
            loaded
                .spec_formulas
                .expanded(&test.conditions, &test.added, &loaded.spec_file)?;
        let all = resolve(&expanded, self.pdk)?;
        let (conditions, resolved) = self.conditions(test, &all)?;
        let measures: Vec<proto::Measure> = test
            .measures
            .iter()
            .map(|found| {
                let (population, samples) = match &found.population {
                    Some(measure::Population::MonteCarlo(mc)) => ("monte_carlo", mc.samples),
                    Some(measure::Population::Gradients(_)) => ("gradients", 0),
                    None => ("", 0),
                };
                let read = format!("bench().{}", found.instance.name);
                let written = match population {
                    "monte_carlo" => {
                        format!("{} := monte_carlo({read}, samples = {samples})", found.name)
                    }
                    "gradients" => format!("{} := gradients({read})", found.name),
                    _ => format!("{} := {read}", found.name),
                };
                proto::Measure {
                    name: found.name.clone(),
                    instance: found.instance.name.clone(),
                    population: population.to_string(),
                    samples,
                    written,
                    ..Default::default()
                }
            })
            .collect();
        let measure_names: Vec<&str> = measures.iter().map(|m| m.name.as_str()).collect();
        let expectations = test
            .expectations
            .iter()
            .map(|found| self.expectation(found, &resolved, &measure_names, &test.derived))
            .collect();
        Ok(proto::Test {
            name: test.name.clone(),
            doc: test.doc.clone(),
            conditions: MessageField::some(conditions),
            measures,
            expectations,
            ..Default::default()
        })
    }

    /// `test`'s conditions as the page holds them: of `resolved`, the
    /// runner's, one of each identity (results.rs, `condition_identity`),
    /// each with its indices in the runner's order; and those of the
    /// runner's that they are, in their order.
    fn conditions(
        &self,
        test: &format::Test,
        resolved: &[Condition],
    ) -> Result<(proto::Conditions, Vec<Condition>), String> {
        let mut written = test
            .conditions
            .iter()
            .map(axis_text)
            .collect::<Vec<_>>()
            .join(" * ");
        for added in &test.added {
            let product = added
                .axes
                .iter()
                .map(axis_text)
                .collect::<Vec<_>>()
                .join(" * ");
            written = format!("{written} + {product}");
        }
        let mut conditions: Vec<proto::Condition> = Vec::new();
        // Of each, the runner's conditions that it is, each once.
        let mut members: Vec<Vec<&Condition>> = Vec::new();
        let mut distinct: Vec<Condition> = Vec::new();
        for (index, condition) in resolved.iter().enumerate() {
            let index = u32::try_from(index).unwrap_or(u32::MAX);
            let made = proto::Condition {
                corner: condition.corner.clone(),
                passive_corner: if condition.passive_corner
                    == spec_fixtures::conditions::TYPICAL_PASSIVE_CORNER
                {
                    String::new()
                } else {
                    condition.passive_corner.clone()
                },
                temperature_c: condition.temperature_c,
                supply_scale: condition.supply_scale,
                vdd: condition.vdd(self.pdk)?,
                swept: condition
                    .values
                    .iter()
                    .map(|(name, value, unit)| proto::Swept {
                        name: name.clone(),
                        value: MessageField::some(figure(&Value::new(*value, unit))),
                        ..Default::default()
                    })
                    .collect(),
                indices: vec![index],
                ..Default::default()
            };
            let identity = crate::results::condition_identity(&made);
            match conditions
                .iter()
                .position(|c| crate::results::condition_identity(c) == identity)
            {
                Some(at) => {
                    conditions[at].indices.push(index);
                    if !members[at].contains(&condition) {
                        members[at].push(condition);
                    }
                }
                None => {
                    conditions.push(made);
                    members.push(vec![condition]);
                }
            }
            if !distinct.contains(condition) {
                distinct.push(condition.clone());
            }
        }
        for (made, of) in conditions.iter_mut().zip(&members) {
            made.alike = alike(of);
        }
        Ok((
            proto::Conditions {
                written,
                summary: summary(&conditions),
                conditions,
                ..Default::default()
            },
            distinct,
        ))
    }

    fn expectation(
        &self,
        found: &format::Expectation,
        resolved: &[Condition],
        measures: &[&str],
        derived: &[format::Derived],
    ) -> proto::Expectation {
        let (kind, bounds): (&str, Vec<(&str, &Expression)>) = match &found.limit {
            Some(expectation::Limit::AtLeast(limit)) => ("at_least", vec![("limit", limit)]),
            Some(expectation::Limit::AtMost(limit)) => ("at_most", vec![("limit", limit)]),
            Some(expectation::Limit::Between(range)) => (
                "between",
                [
                    ("low", range.low.as_option()),
                    ("high", range.high.as_option()),
                ]
                .into_iter()
                .filter_map(|(role, bound)| bound.map(|bound| (role, bound)))
                .collect(),
            ),
            // Its band's tolerance by its keyword, "absolute", "relative"
            // or "factor".
            Some(expectation::Limit::Within(tolerance)) => (
                "within",
                tolerance
                    .target
                    .as_option()
                    .map(|target| ("target", target))
                    .into_iter()
                    .chain(spec_format::band(tolerance).map(|(band, by)| (band.keyword(), by)))
                    .collect(),
            ),
            Some(expectation::Limit::IsTrue(_)) => ("is_true", Vec::new()),
            None => ("", Vec::new()),
        };
        let inner = if found.entries.is_empty() {
            found.value.as_option().map(written).unwrap_or_default()
        } else {
            let entries: Vec<String> = found
                .entries
                .iter()
                .map(|entry| {
                    format!(
                        "{}: {}",
                        spec_format::quote(&entry.name),
                        entry.value.as_option().map(written).unwrap_or_default()
                    )
                })
                .collect();
            format!("{{{}}}", entries.join(", "))
        };
        // Of a reduction over the test's conditions, its `over` and `per`,
        // as the format writes them.
        let over = over_written(found.over.as_option(), found.per.as_option());
        let value = if found.each {
            format!("each({inner})")
        } else if found.every {
            format!("worst({inner})")
        } else if found.sum {
            format!("sum({inner})")
        } else if found.greatest {
            format!("greatest({inner}{over})")
        } else if found.least {
            format!("least({inner}{over})")
        } else if found.peak_to_peak {
            format!("peak_to_peak({inner}{over})")
        } else if found.greatest_to_least_ratio {
            format!("greatest_to_least_ratio({inner}{over})")
        } else {
            inner
        };
        let mut read_texts: Vec<&Expression> = found.value.as_option().into_iter().collect();
        read_texts.extend(found.entries.iter().filter_map(|e| e.value.as_option()));
        // The measures that `texts` read, through derived values too.
        let measures_of = |texts: &[&Expression]| -> BTreeSet<String> {
            paths_through_derived(texts, measures, derived)
                .iter()
                .filter_map(|path| path.first())
                .filter(|root| measures.contains(&root.as_str()))
                .cloned()
                .collect()
        };
        // A measure that its limit's bounds alone read, as a floor's of a
        // spread derived from it, is one that it reads too, each member's.
        let bound_texts: Vec<&Expression> = bounds.iter().map(|(_, bound)| *bound).collect();
        let bounds_read = measures_of(&bound_texts);
        let mut read = measures_of(&read_texts);
        let limit_only: Vec<String> = measures
            .iter()
            .filter(|name| bounds_read.contains(**name) && !read.contains(**name))
            .map(|name| (*name).to_string())
            .collect();
        read.extend(bounds_read.iter().cloned());
        let reads_layout = paths_through_derived(&read_texts, measures, derived)
            .iter()
            .any(|path| path.first().is_some_and(|root| root == LAYOUT));
        let derived_names: Vec<&str> = derived.iter().map(|d| d.name.as_str()).collect();
        let limits = bounds
            .into_iter()
            .map(|(role, bound)| {
                let text = if bound.each {
                    format!("each({})", written(bound))
                } else {
                    written(bound)
                };
                let evaluated = if bound.each {
                    proto::Evaluated {
                        value: Some(proto::evaluated::Value::Unavailable(
                            "each key's own, read across the measured collection".to_string(),
                        )),
                        ..Default::default()
                    }
                } else {
                    self.evaluated_with_derived(bound, Of::Spec, resolved, &[], &derived_names)
                };
                proto::Limit {
                    role: role.to_string(),
                    written: text,
                    evaluated: MessageField::some(evaluated),
                    ..Default::default()
                }
            })
            .collect();
        proto::Expectation {
            label: found.label.clone(),
            doc: found.doc.clone(),
            kind: kind.to_string(),
            value,
            limits,
            holds: found
                .holds
                .as_option()
                .map(|holds| holds.name.clone())
                .unwrap_or_default(),
            measures: measures
                .iter()
                .filter(|name| read.contains(**name))
                .map(|name| (*name).to_string())
                .collect(),
            reads_layout,
            limit_only,
            members: if found.each {
                found
                    .entries
                    .iter()
                    .map(|entry| {
                        let value = entry.value.as_option();
                        proto::EachMember {
                            key: entry.name.clone(),
                            // As the runner labels a key's measurement
                            // (`bounds::keyed_label`).
                            label: bounds::keyed_label(&found.label, &entry.name),
                            value: value.map(written).unwrap_or_default(),
                            measures: value
                                .map(|v| measures_of(&[v]))
                                .unwrap_or_default()
                                .union(&bounds_read)
                                .cloned()
                                .collect(),
                            ..Default::default()
                        }
                    })
                    .collect()
            } else {
                Vec::new()
            },
            ..Default::default()
        }
    }

    /// A name that an expression of the file `of` reads, `path`, whose
    /// formula's text is `formula` where it is one: its value at the nominal
    /// condition where it has one, whether it varies with the condition, and
    /// of a formula the names that it reads in turn; `within` the formulas
    /// that lead to it, of which none is read again below itself.
    fn name(
        &self,
        path: &[String],
        formula: Option<&str>,
        of: Of,
        local: &[String],
        derived: &[&str],
        within: &mut Vec<String>,
    ) -> proto::Name {
        let root = path.first().map(String::as_str).unwrap_or_default();
        let mut name = proto::Name {
            path: shown(path),
            formula: formula.unwrap_or_default().to_string(),
            ..Default::default()
        };
        let skipped = local.iter().any(|l| l == root)
            || derived.contains(&root)
            || root == LAYOUT
            || root == PROCESS
            || root == CONDITION
            || is_statistic(root);
        if !skipped {
            let name_reads = match formula {
                Some(_) => Reads::of_formula(root, self.formulas(of)),
                None => Reads::default(),
            };
            name.varies = name_reads.condition;
            if !name.varies
                && !name_reads.unavailable()
                && let Ok(value) = self.name_at(path, of, &Condition::default())
            {
                name.value = MessageField::some(figure(&value));
            }
        }
        if root == CONDITION {
            name.varies = true;
        }
        let read = self.formulas(of).iter().find(|f| f.name == root);
        if let (Some(_), Some(read)) = (formula, read)
            && !within.iter().any(|w| w == root)
        {
            within.push(root.to_string());
            for (inner, inner_formula) in
                direct_names(&formula_expressions(read), self.formulas(of))
            {
                name.names.push(self.name(
                    &inner,
                    inner_formula.as_deref(),
                    of,
                    local,
                    derived,
                    within,
                ));
            }
            within.pop();
        }
        name
    }

    /// What `expression`, of the file `of`, evaluates to at each of
    /// `conditions`, the nominal one where none is given, and the names that
    /// it reads; `local` names a fixture's own parameters, which each use of
    /// it gives.
    fn evaluated(
        &self,
        expression: &Expression,
        of: Of,
        conditions: &[Condition],
        local: &[String],
    ) -> proto::Evaluated {
        self.evaluated_with_derived(expression, of, conditions, local, &[])
    }

    fn evaluated_with_derived(
        &self,
        expression: &Expression,
        of: Of,
        conditions: &[Condition],
        local: &[String],
        derived: &[&str],
    ) -> proto::Evaluated {
        let reads = Reads::of(expression, self.formulas(of));
        let nominal = [Condition::default()];
        let conditions_given = conditions;
        let conditions = if conditions.is_empty() || !reads.condition {
            &nominal[..]
        } else {
            conditions
        };
        let names = reads
            .names
            .iter()
            .map(|(path, formula)| {
                self.name(
                    path,
                    formula.as_deref(),
                    of,
                    local,
                    derived,
                    &mut Vec::new(),
                )
            })
            .collect();
        let unavailable = if let Some(why) = reads.why_unavailable() {
            Some(why)
        } else if let Some(parameter) = local.iter().find(|l| reads.roots.contains(l.as_str())) {
            Some(format!("given by each use of the fixture, as {parameter}"))
        } else if let Some(name) = derived.iter().find(|d| reads.roots.contains(**d)) {
            Some(format!("derived by the test, as {name}"))
        } else if reads.condition && conditions_given.is_empty() {
            Some(match self.at(expression, of, &nominal[0]) {
                Ok(value) => format!(
                    "varies with the condition: {} at the nominal one",
                    figure(&value).text
                ),
                Err(_) => "varies with the condition".to_string(),
            })
        } else {
            None
        };
        let value = match unavailable {
            Some(why) => proto::evaluated::Value::Unavailable(why),
            None => {
                let mut values = Vec::new();
                let mut failed = None;
                for condition in conditions {
                    match self.at(expression, of, condition) {
                        Ok(value) => values.push(value),
                        Err(why) => {
                            failed = Some(why);
                            break;
                        }
                    }
                }
                match failed {
                    Some(why) => proto::evaluated::Value::Unavailable(why),
                    None => ranged(&values),
                }
            }
        };
        proto::Evaluated {
            value: Some(value),
            names,
            reads_condition: reads.condition,
            conditions: u32::try_from(conditions.len()).unwrap_or(u32::MAX),
            ..Default::default()
        }
    }

    fn scope_at<'s>(
        &'s self,
        of: Of,
        condition: &'s Condition,
        vdd: f64,
        values: &'s Values<'s>,
        local: &'s BTreeMap<String, Value>,
    ) -> Scope<'s> {
        Scope {
            messages: &self.loaded.messages,
            condition,
            vdd,
            local,
            formulas: values,
            block: match of {
                Of::Spec => Some(&self.loaded.block),
                Of::Bench => None,
            },
        }
    }

    fn at(&self, expression: &Expression, of: Of, condition: &Condition) -> Result<Value, String> {
        let vdd = condition.vdd(self.pdk)?;
        let formulas = match of {
            Of::Bench => &self.loaded.bench_formulas,
            Of::Spec => &self.loaded.spec_formulas,
        };
        let values = Values::new(formulas, self.file(of));
        let none = BTreeMap::new();
        let scope = self.scope_at(of, condition, vdd, &values, &none);
        evaluated(expression, &scope, self.file(of))
    }

    pub(crate) fn name_at(
        &self,
        path: &[String],
        of: Of,
        condition: &Condition,
    ) -> Result<Value, String> {
        let vdd = condition.vdd(self.pdk)?;
        let formulas = match of {
            Of::Bench => &self.loaded.bench_formulas,
            Of::Spec => &self.loaded.spec_formulas,
        };
        let values = Values::new(formulas, self.file(of));
        let none = BTreeMap::new();
        let scope = self.scope_at(of, condition, vdd, &values, &none);
        scope.value(path)
    }

    fn valued(
        &self,
        name: &str,
        expression: &Expression,
        of: Of,
        local: &[String],
    ) -> proto::Valued {
        proto::Valued {
            name: name.to_string(),
            written: written(expression),
            evaluated: MessageField::some(self.evaluated(expression, of, &[], local)),
            ..Default::default()
        }
    }

    /// The value of `name`, a repeated quantity or number parameter of
    /// `described`, where `expression` is a list of the block's read whole,
    /// `plates = r().plates`: every element's value, held as the planner
    /// holds them (`evaluated_list`), a number to its field (`number_of`),
    /// else why it has none, and each element a name that it reads by its
    /// own path, `r().plates[0]`; none where it is no such list, which
    /// `valued` shows as it is.
    fn whole_list(
        &self,
        name: &str,
        expression: &Expression,
        described: Option<&MeasurementType>,
    ) -> Option<proto::Valued> {
        let converted = spec_format::tree(expression, false).ok()?;
        let quantity::evaluator::Node::Name(path) = &converted.tree.node else {
            return None;
        };
        let [root, rest @ ..] = path.as_slice() else {
            return None;
        };
        if rest.is_empty() || (root != PARAMETERS && root != REQUIREMENTS) {
            return None;
        }
        // Every element's name, whatever it holds.
        let names = self
            .loaded
            .messages
            .list(root, rest)
            .ok()?
            .iter()
            .map(|element| {
                let element: Vec<String> = std::iter::once(root.clone())
                    .chain(element.iter().cloned())
                    .collect();
                self.name(&element, None, Of::Bench, &[], &[], &mut Vec::new())
            })
            .collect();
        let condition = Condition::default();
        let value = match condition.vdd(self.pdk).and_then(|vdd| {
            let values = Values::new(&self.loaded.bench_formulas, self.file(Of::Bench));
            let none = BTreeMap::new();
            let scope = self.scope_at(Of::Bench, &condition, vdd, &values, &none);
            // Each element held to the type's field, where it is a list of
            // numbers, as the planner binds it: an integer whole and in its
            // range, a float finite.
            let pool = &self.loaded.pool;
            let field = described
                .and_then(|t| pool.message_by_name(&t.parameters))
                .and_then(|parameters| parameters.field_by_name(name));
            let each = format!("each of {name}");
            evaluated_list(expression, &scope, self.file(Of::Bench), |value| {
                if let Some(field) = field {
                    let field_type = spec_format::field_type(pool, field);
                    if matches!(field_type, FieldType::RealList | FieldType::IntegerList(_)) {
                        number_of(field, &field_type, &value, &each)?;
                    }
                }
                Ok(value)
            })
        }) {
            Ok(found) => proto::evaluated::Value::Fixed(Box::new(proto::Figure {
                text: format!(
                    "[{}]",
                    found
                        .iter()
                        .map(|value| figure(value).text)
                        .collect::<Vec<_>>()
                        .join(", ")
                ),
                ..Default::default()
            })),
            Err(why) => proto::evaluated::Value::Unavailable(why),
        };
        Some(proto::Valued {
            name: name.to_string(),
            written: written(expression),
            evaluated: MessageField::some(proto::Evaluated {
                value: Some(value),
                names,
                ..Default::default()
            }),
            ..Default::default()
        })
    }

    /// `valued`, the value of a parameter of `described` given as
    /// `expressions`, one or a list's, held to the parameter's field where
    /// it is a number or a list of them, as the planner binds it
    /// (`number_of`): an integer whole and in its range, a float finite;
    /// each evaluated and bound in its order, up to the first that reads
    /// the condition, the first that the planner refuses, in either, makes
    /// it unavailable, with the planner's reason at its place.
    fn hold_numbers(
        &self,
        valued: &mut proto::Valued,
        described: Option<&MeasurementType>,
        expressions: &[&Expression],
    ) {
        let pool = &self.loaded.pool;
        let Some(field) = described
            .and_then(|t| pool.message_by_name(&t.parameters))
            .and_then(|parameters| parameters.field_by_name(&valued.name))
        else {
            return;
        };
        let field_type = spec_format::field_type(pool, field);
        let name = match field_type {
            FieldType::Real | FieldType::Integer(_) => valued.name.clone(),
            FieldType::RealList | FieldType::IntegerList(_) => format!("each of {}", valued.name),
            _ => return,
        };
        // Each element evaluated and bound before the next, the first that
        // either refuses refused, as the planner does; up to the first that
        // reads the condition, which the planner binds at each instance's
        // own, not the nominal one, and of which the view says that it
        // varies.
        let formulas = self.formulas(Of::Bench);
        let nominal = Condition::default();
        let file = self.file(Of::Bench);
        let fixed = expressions
            .iter()
            .take_while(|expression| !Reads::of(expression, formulas).condition);
        let refused = fixed.into_iter().find_map(|expression| {
            let value = match self.at(expression, Of::Bench, &nominal) {
                Ok(value) => value,
                Err(why) => return Some(why),
            };
            let why = number_of(field, &field_type, &value, &name).err()?;
            Some(match spec_format::At::of(&expression.place) {
                Some(at) => format!("{file}:{}:{}: {why}", at.line, at.column),
                None => format!("{file}: {why}"),
            })
        });
        if let Some(why) = refused
            && let Some(evaluated) = valued.evaluated.as_option_mut()
        {
            evaluated.value = Some(proto::evaluated::Value::Unavailable(why));
        }
    }

    fn fixture_use(&self, used: &FixtureUse, of: Of) -> proto::FixtureUse {
        let parameters: Vec<proto::Valued> = used
            .parameters
            .iter()
            .filter_map(|binding| {
                binding
                    .value
                    .as_option()
                    .map(|value| self.valued(&binding.name, value, of, &[]))
            })
            .collect();
        let name = &used.fixture.name;
        let written = if parameters.is_empty() {
            name.clone()
        } else {
            let given: Vec<String> = parameters
                .iter()
                .map(|p| format!("{} = {}", p.name, p.written))
                .collect();
            format!("testbench({name}, {})", given.join(", "))
        };
        proto::FixtureUse {
            fixture: name.clone(),
            parameters,
            written,
            ..Default::default()
        }
    }

    fn port_group_binding(
        &self,
        instance: &format::Instance,
        sf: &format::SourcesFor,
        scenes: &BTreeMap<String, Scene>,
    ) -> proto::PortGroupBinding {
        let fixture_name = &instance.fixture.fixture.name;
        let fixture = self
            .loaded
            .bench
            .fixtures
            .iter()
            .find(|f| &f.name == fixture_name);
        let dut_name = fixture
            .and_then(|f| {
                f.elements
                    .iter()
                    .find(|e| matches!(e.kind, Some(element::Kind::Dut(_))))
                    .map(|e| e.name.as_str())
            })
            .unwrap_or("DUT");
        let top_ports: Vec<&circuit_rust_proto::ledare::Port> = self
            .loaded
            .block
            .schematic
            .as_option()
            .and_then(|pkg| pkg.modules.iter().find(|m| m.name == pkg.top))
            .map(|m| m.ports.iter().collect())
            .unwrap_or_default();
        let group_ports: Vec<&str> = top_ports
            .iter()
            .filter(|p| p.group == sf.group.name)
            .map(|p| p.name.as_str())
            .collect();

        // Build `(part, connection) -> net` from the fixture's prebuilt scene when
        // available, falling back to resolving the fixture scene directly when
        // a caller omits scenes (e.g. unit tests).
        let fallback_scene = if scenes.contains_key(fixture_name) {
            None
        } else if let (Some(fixture), Some(pkg)) =
            (fixture, self.loaded.block.schematic.as_option())
        {
            spec_format::fixture_scene(fixture, &self.loaded.bench_file, pkg, None)
                .ok()
                .map(|resolved| resolved.scene)
        } else {
            None
        };
        let mut connection_nets: BTreeMap<(String, String), String> = BTreeMap::new();
        if let Some(scene) = scenes.get(fixture_name).or(fallback_scene.as_ref()) {
            for part in &scene.parts {
                for pin in &part.pins {
                    if !pin.net.is_empty() {
                        connection_nets
                            .insert((part.name.clone(), pin.name.clone()), pin.net.clone());
                    }
                }
            }
        }

        let terminal = sf.terminal.as_option().map_or("", |r| r.name.as_str());
        let members = group_ports
            .iter()
            .zip(&sf.sources)
            .map(|(&port, source)| {
                let net = connection_nets
                    .get(&(dut_name.to_owned(), port.to_owned()))
                    .or_else(|| connection_nets.get(&(source.name.clone(), terminal.to_owned())))
                    .cloned()
                    .unwrap_or_default();
                proto::PortGroupMember {
                    port: port.to_owned(),
                    dut_port: format!("{dut_name}.{port}"),
                    source: source.name.clone(),
                    source_terminal: format!("{}.{terminal}", source.name),
                    net,
                    error: String::new(),
                    ..Default::default()
                }
            })
            .collect();
        proto::PortGroupBinding {
            group: sf.group.name.clone(),
            terminal: terminal.to_owned(),
            members,
            ..Default::default()
        }
    }

    fn measurement(
        &self,
        instance: &format::Instance,
        scenes: &BTreeMap<String, Scene>,
        cap: Option<&SupplyCap>,
    ) -> proto::Measurement {
        let loaded = self.loaded;
        let type_name = &instance.r#type.name;
        let described = loaded.types.iter().find(|t| &t.name == type_name);
        let mut roles = Vec::new();
        let mut arguments = Vec::new();
        for given in &instance.arguments {
            let role = described.and_then(|t| t.roles.iter().find(|r| r.field == given.name));
            if let Some(role) = role {
                let binds = match spec_format::role(&role.reference).map(|r| r.binds) {
                    Some(spec_format::Binds::Net) => "net",
                    Some(spec_format::Binds::Element(_)) => "source",
                    Some(spec_format::Binds::Probe) => "probe",
                    Some(spec_format::Binds::Terminal) => "terminal",
                    None => "net",
                };
                let (names, port_group) = match &given.value {
                    Some(argument::Value::Reference(one)) => {
                        (vec![one.name.clone()], MessageField::none())
                    }
                    Some(argument::Value::References(many)) => (
                        many.names.iter().map(|n| n.name.clone()).collect(),
                        MessageField::none(),
                    ),
                    Some(argument::Value::SourcesFor(sf)) => (
                        sf.sources.iter().map(|n| n.name.clone()).collect(),
                        MessageField::some(self.port_group_binding(instance, sf, scenes)),
                    ),
                    _ => (Vec::new(), MessageField::none()),
                };
                // Of a probe that names a terminal or a port, the net that it
                // is on, by which the views light and read it.
                let on: Vec<String> = if binds == "probe" {
                    let circuit = self.loaded.block.schematic.as_option();
                    names
                        .iter()
                        .map(|name| reading_net(circuit, name))
                        .collect()
                } else {
                    Vec::new()
                };
                roles.push(proto::Role {
                    field: given.name.clone(),
                    binds: binds.to_string(),
                    on: if on.iter().any(|net| !net.is_empty()) {
                        on
                    } else {
                        Vec::new()
                    },
                    names,
                    port_group,
                    ..Default::default()
                });
                continue;
            }
            let valued = match &given.value {
                Some(argument::Value::Expression(expression)) => self
                    .whole_list(&given.name, expression, described)
                    .unwrap_or_else(|| {
                        let mut valued = self.valued(&given.name, expression, Of::Bench, &[]);
                        self.hold_numbers(&mut valued, described, &[expression]);
                        valued
                    }),
                Some(argument::Value::Expressions(list)) => {
                    let each: Vec<proto::Valued> = list
                        .values
                        .iter()
                        .map(|expression| self.valued(&given.name, expression, Of::Bench, &[]))
                        .collect();
                    let mut valued = list_valued(&given.name, &each);
                    let expressions: Vec<&Expression> = list.values.iter().collect();
                    self.hold_numbers(&mut valued, described, &expressions);
                    valued
                }
                Some(argument::Value::Reference(text)) => proto::Valued {
                    name: given.name.clone(),
                    written: spec_format::references::written(text),
                    ..Default::default()
                },
                Some(argument::Value::References(many)) => proto::Valued {
                    name: given.name.clone(),
                    written: format!(
                        "[{}]",
                        many.names
                            .iter()
                            .map(spec_format::references::written)
                            .collect::<Vec<_>>()
                            .join(", ")
                    ),
                    ..Default::default()
                },
                Some(argument::Value::Flag(flag)) => proto::Valued {
                    name: given.name.clone(),
                    written: if flag.value { "True" } else { "False" }.to_string(),
                    ..Default::default()
                },
                Some(argument::Value::SourcesFor(_)) | None => continue,
            };
            arguments.push(valued);
        }
        let (at, at_words, at_cap_note) = match instance.at.as_option() {
            Some(over) => (
                at_text(over),
                at_words(over, cap),
                at_cap_note(over, cap).unwrap_or_default(),
            ),
            None => (String::new(), String::new(), String::new()),
        };
        proto::Measurement {
            name: instance.name.clone(),
            r#type: type_name.clone(),
            doc: instance.doc.clone(),
            fixture: MessageField::some(self.fixture_use(&instance.fixture, Of::Bench)),
            roles,
            arguments,
            at,
            at_words,
            at_cap_note,
            ..Default::default()
        }
    }

    fn fixture(
        &self,
        fixture: &format::Fixture,
        scene: Option<&Scene>,
    ) -> Result<proto::Fixture, Vec<String>> {
        let local: Vec<String> = fixture.parameters.iter().map(|p| p.name.clone()).collect();
        let elements = fixture
            .elements
            .iter()
            .map(|found| {
                let mut values = Vec::new();
                let kind = match &found.kind {
                    Some(element::Kind::Dut(_)) => "dut",
                    Some(element::Kind::VoltageSource(src)) => {
                        values.extend(self.source_values(src, &local));
                        "vsource"
                    }
                    Some(element::Kind::CurrentSource(src)) => {
                        values.extend(self.source_values(src, &local));
                        "isource"
                    }
                    Some(element::Kind::Resistor(passive)) => {
                        values.extend(self.passive_value(passive, &local));
                        "resistor"
                    }
                    Some(element::Kind::Capacitor(passive)) => {
                        values.extend(self.passive_value(passive, &local));
                        "capacitor"
                    }
                    Some(element::Kind::Inductor(passive)) => {
                        values.extend(self.passive_value(passive, &local));
                        "inductor"
                    }
                    // Each of its values by its keyword, as the file writes
                    // them.
                    Some(element::Kind::Switch(switch)) => {
                        values.extend(spec_format::switch_values(switch).into_iter().filter_map(
                            |(value, written)| {
                                written.as_option().map(|written| {
                                    self.valued(value.keyword, written, Of::Bench, &local)
                                })
                            },
                        ));
                        "switch"
                    }
                    Some(element::Kind::Vcvs(controlled)) => {
                        values.extend(self.controlled_value(controlled, &local));
                        "vcvs"
                    }
                    Some(element::Kind::Vccs(controlled)) => {
                        values.extend(self.controlled_value(controlled, &local));
                        "vccs"
                    }
                    Some(element::Kind::Driver(driver)) => {
                        values.push(proto::Valued {
                            name: "gate".to_string(),
                            written: "dut()".to_string(),
                            ..Default::default()
                        });
                        for (keyword, named) in [("child", &driver.child), ("input", &driver.input)]
                        {
                            if let Some(named) = named.as_option() {
                                values.push(proto::Valued {
                                    name: keyword.to_string(),
                                    written: spec_format::references::written(named),
                                    ..Default::default()
                                });
                            }
                        }
                        "driver"
                    }
                    None => "",
                };
                // Its connections' nets, of its part of the fixture's scene.
                let connections = scene
                    .and_then(|scene| scene.parts.iter().find(|p| p.name == found.name))
                    .map(|part| {
                        part.pins
                            .iter()
                            .map(|pin| proto::PortNet {
                                port: pin.name.clone(),
                                net: pin.net.clone(),
                                ..Default::default()
                            })
                            .collect()
                    })
                    .unwrap_or_default();
                proto::Element {
                    name: found.name.clone(),
                    kind: kind.to_string(),
                    values,
                    doc: found.doc.clone(),
                    connections,
                    ..Default::default()
                }
            })
            .collect();
        let dut = fixture
            .elements
            .iter()
            .find(|e| matches!(e.kind, Some(element::Kind::Dut(_))))
            .map(|e| e.name.clone())
            .unwrap_or_default();
        let dut_nets = scene
            .map(|scene| fixture_view::dut_nets(scene, &dut))
            .unwrap_or_default();
        let picture = match scene {
            Some(scene) => fixture_view::view(
                scene,
                &fixture.name,
                &dut,
                &dut_nets,
                self.probe_group,
                self.block_title
                    .map(|title| (title, self.block_boxes.as_slice())),
            )
            .map_err(|why| {
                vec![format!(
                    "{}: the picture of {}: {why}",
                    self.loaded.bench_file, fixture.name
                )]
            })?,
            None => String::new(),
        };
        Ok(proto::Fixture {
            name: fixture.name.clone(),
            doc: fixture.doc.clone(),
            parameters: fixture
                .parameters
                .iter()
                .map(|p| proto::FixtureParameter {
                    name: p.name.clone(),
                    dimension: p.dimension.clone(),
                    ..Default::default()
                })
                .collect(),
            ground: fixture.ground.name.clone(),
            elements,
            picture,
            dut_nets,
            dut,
            ..Default::default()
        })
    }

    fn source_values(&self, src: &format::Source, local: &[String]) -> Vec<proto::Valued> {
        let mut values = Vec::new();
        if let Some(dc) = src.dc.as_option() {
            values.push(self.valued("dc", dc, Of::Bench, local));
        }
        if let Some(ac) = src.ac.as_option() {
            values.push(self.valued("ac", ac, Of::Bench, local));
        }
        if let Some(phase) = src.ac_phase.as_option() {
            values.push(self.valued("ac_phase", phase, Of::Bench, local));
        }
        match &src.transient {
            Some(source::Transient::Pulse(pulse)) => {
                let parts: Vec<String> = [
                    pulse.initial.as_option(),
                    pulse.pulsed.as_option(),
                    pulse.delay.as_option(),
                    pulse.rise.as_option(),
                    pulse.fall.as_option(),
                    pulse.width.as_option(),
                    pulse.period.as_option(),
                ]
                .into_iter()
                .zip([
                    "",
                    "",
                    "delay = ",
                    "rise = ",
                    "fall = ",
                    "width = ",
                    "period = ",
                ])
                .filter_map(|(expression, keyword)| {
                    expression.map(|expression| format!("{keyword}{}", written(expression)))
                })
                .collect();
                values.push(proto::Valued {
                    name: "transient".to_string(),
                    written: format!("pulse({})", parts.join(", ")),
                    ..Default::default()
                });
            }
            Some(source::Transient::PiecewiseLinear(waveform)) => {
                let points: Vec<String> = waveform
                    .points
                    .iter()
                    .map(|point| {
                        format!(
                            "({}, {})",
                            point.time.as_option().map(written).unwrap_or_default(),
                            point.value.as_option().map(written).unwrap_or_default()
                        )
                    })
                    .collect();
                values.push(proto::Valued {
                    name: "transient".to_string(),
                    written: format!("piecewise_linear([{}])", points.join(", ")),
                    ..Default::default()
                });
            }
            None => {}
        }
        values
    }

    fn passive_value(&self, passive: &format::Passive, local: &[String]) -> Vec<proto::Valued> {
        passive
            .value
            .as_option()
            .map(|value| self.valued("value", value, Of::Bench, local))
            .into_iter()
            .collect()
    }

    /// A controlled source's one value, its gain or its transconductance,
    /// as a passive's is named.
    fn controlled_value(
        &self,
        controlled: &format::Controlled,
        local: &[String],
    ) -> Vec<proto::Valued> {
        controlled
            .value
            .as_option()
            .map(|value| self.valued("value", value, Of::Bench, local))
            .into_iter()
            .collect()
    }
}

/// The names that an expression reads, through the formulas that it names:
/// whether any reads the condition, the roots that they read, and each name
/// that the expression itself reads, with its formula's text where it is one.
#[derive(Default)]
struct Reads {
    condition: bool,
    roots: BTreeSet<String>,
    names: Vec<(Vec<String>, Option<String>)>,
}

impl Reads {
    fn of(expression: &Expression, formulas: &[Formula]) -> Reads {
        let mut reads = Reads {
            names: direct_names(&[expression], formulas),
            ..Default::default()
        };
        let mut seen = BTreeSet::new();
        for (path, _) in reads.names.clone() {
            reads.visit(&path, formulas, &mut seen);
        }
        reads
    }

    fn of_formula(name: &str, formulas: &[Formula]) -> Reads {
        let mut reads = Reads::default();
        let mut seen = BTreeSet::new();
        reads.visit(&[name.to_string()], formulas, &mut seen);
        reads
    }

    fn visit(&mut self, path: &[String], formulas: &[Formula], seen: &mut BTreeSet<String>) {
        let Some(root) = path.first() else {
            return;
        };
        self.roots.insert(root.clone());
        if root == CONDITION {
            self.condition = true;
            return;
        }
        if path.len() != 1 && !(path.len() == 2 && spec_format::key_of(&path[1]).is_some()) {
            return;
        }
        let Some(formula) = formulas.iter().find(|f| &f.name == root) else {
            return;
        };
        if !seen.insert(root.clone()) {
            return;
        }
        for expression in formula_expressions(formula) {
            for (_, inner) in located_paths(expression) {
                self.visit(&inner, formulas, seen);
            }
        }
    }

    fn unavailable(&self) -> bool {
        self.why_unavailable().is_some()
    }

    fn why_unavailable(&self) -> Option<String> {
        if self.roots.contains(LAYOUT) {
            return Some("reads the layout, which this view doesn't draw".to_string());
        }
        if self.roots.contains(PROCESS) {
            return Some(
                "reads the gradients that every spec assumes, which only a check's block carries"
                    .to_string(),
            );
        }
        None
    }
}

/// The expressions of `formula`: its own, or a table's key and cases, or a
/// keyed formula's entries.
fn formula_expressions(formula: &Formula) -> Vec<&Expression> {
    match &formula.value {
        Some(formula::Value::Expression(expression)) => vec![expression],
        Some(formula::Value::Table(table)) => {
            let mut all: Vec<&Expression> = table.key.as_option().into_iter().collect();
            all.extend(table.cases.iter().filter_map(|c| c.value.as_option()));
            all
        }
        Some(formula::Value::Keyed(keyed)) => keyed
            .entries
            .iter()
            .filter_map(|e| e.value.as_option())
            .collect(),
        _ => Vec::new(),
    }
}

/// The names that `expressions` read themselves, each once, in the order of
/// the text, with its formula's text where it is one of `formulas`.
fn direct_names(
    expressions: &[&Expression],
    formulas: &[Formula],
) -> Vec<(Vec<String>, Option<String>)> {
    let mut names: Vec<(Vec<String>, Option<String>)> = Vec::new();
    for expression in expressions {
        let mut direct: Vec<(usize, Vec<String>)> = Vec::new();
        for (start, path) in located_paths(expression) {
            if !direct.iter().any(|(_, p)| p == &path) {
                direct.push((start, path));
            }
        }
        direct.sort_by_key(|(start, _)| *start);
        for (_, path) in direct {
            if names.iter().any(|(p, _)| p == &path) {
                continue;
            }
            let formula = formulas
                .iter()
                .find(|f| path.len() == 1 && f.name == path[0]);
            names.push((path, formula.map(formula_text)));
        }
    }
    names
}

/// Whether `root`, a name's first part, is a statistic's call, which the
/// tree names by its text.
fn is_statistic(root: &str) -> bool {
    root.contains('(') && !spec_format::WORDS.contains(&root)
}

/// The paths that `expression` reads, each with where it starts in the
/// text; none where it doesn't convert.
fn located_paths(expression: &Expression) -> Vec<(usize, Vec<String>)> {
    let Ok(converted) = spec_format::tree(expression, true) else {
        return Vec::new();
    };
    converted
        .names()
        .into_iter()
        .map(|(path, at)| (at.start as usize, path.to_vec()))
        .collect()
}

fn paths(expression: &Expression) -> Vec<Vec<String>> {
    located_paths(expression)
        .into_iter()
        .map(|(_, path)| path)
        .collect()
}

/// Every path read by `roots`, walking through `derived` values (transitively,
/// skipping names shadowed by `measures`, visiting each derived entry at most
/// once).
fn paths_through_derived(
    roots: &[&Expression],
    measures: &[&str],
    derived: &[format::Derived],
) -> Vec<Vec<String>> {
    let mut out = Vec::new();
    let mut stack: Vec<&Expression> = roots.iter().copied().rev().collect();
    let mut seen_derived: BTreeSet<usize> = BTreeSet::new();
    while let Some(expr) = stack.pop() {
        for path in paths(expr) {
            if let [root] = path.as_slice()
                && !measures.contains(&root.as_str())
                && let Some(idx) = derived.iter().position(|d| d.name == *root)
            {
                if seen_derived.insert(idx)
                    && let Some(derived_expr) = derived[idx].value.as_option()
                {
                    stack.push(derived_expr);
                }
                continue;
            }
            out.push(path);
        }
    }
    out
}

/// `expression` as the format prints it, or as its file writes it where it
/// doesn't print.
pub fn written(expression: &Expression) -> String {
    let printed = canonical_expression(expression);
    if printed.is_empty() {
        expression.text.clone()
    } else {
        printed
    }
}

/// A reduction over the test's conditions' keywords as the format writes
/// them, `, over = "temperature", per = ["corner", "supply"]`; nothing of a
/// reduction across a collection.
fn over_written(over: Option<&format::AxisNames>, per: Option<&format::AxisNames>) -> String {
    let names = |axes: &format::AxisNames| match axes.formula.as_option() {
        Some(formula) => formula.name.clone(),
        None => match axes.names.as_slice() {
            [one] => spec_format::quote(&one.name),
            several => format!(
                "[{}]",
                several
                    .iter()
                    .map(|name| spec_format::quote(&name.name))
                    .collect::<Vec<_>>()
                    .join(", ")
            ),
        },
    };
    let mut found = String::new();
    if let Some(over) = over {
        found.push_str(&format!(", over = {}", names(over)));
    }
    if let Some(per) = per {
        found.push_str(&format!(", per = {}", names(per)));
    }
    found
}

fn formula_text(formula: &Formula) -> String {
    match &formula.value {
        Some(formula::Value::Expression(expression)) => written(expression),
        Some(formula::Value::Conditions(_)) => "conditions".to_string(),
        Some(formula::Value::Table(table)) => {
            let cases: Vec<String> = table
                .cases
                .iter()
                .map(|case| {
                    format!(
                        "{}: {}",
                        number(case.key),
                        case.value.as_option().map(written).unwrap_or_default()
                    )
                })
                .collect();
            format!(
                "{{{}}}[{}]",
                cases.join(", "),
                table.key.as_option().map(written).unwrap_or_default()
            )
        }
        Some(formula::Value::Keyed(keyed)) => {
            let entries: Vec<String> = keyed
                .entries
                .iter()
                .map(|entry| {
                    format!(
                        "{}: {}",
                        spec_format::quote(&entry.name),
                        entry.value.as_option().map(written).unwrap_or_default()
                    )
                })
                .collect();
            format!("{{{}}}", entries.join(", "))
        }
        Some(formula::Value::Axes(axes)) => {
            let names: Vec<String> = axes
                .names
                .iter()
                .map(|name| spec_format::quote(&name.name))
                .collect();
            format!("[{}]", names.join(", "))
        }
        None => String::new(),
    }
}

fn list_valued(name: &str, each: &[proto::Valued]) -> proto::Valued {
    let written = format!(
        "[{}]",
        each.iter()
            .map(|v| v.written.clone())
            .collect::<Vec<_>>()
            .join(", ")
    );
    let texts: Vec<String> = each
        .iter()
        .map(
            |v| match v.evaluated.as_option().and_then(|e| e.value.as_ref()) {
                Some(proto::evaluated::Value::Fixed(fixed)) => fixed.text.clone(),
                _ => "?".to_string(),
            },
        )
        .collect();
    let all_fixed = texts.iter().all(|t| t != "?");
    let value = if all_fixed {
        proto::evaluated::Value::Fixed(Box::new(proto::Figure {
            text: format!("[{}]", texts.join(", ")),
            ..Default::default()
        }))
    } else {
        proto::evaluated::Value::Unavailable("varies with the condition".to_string())
    };
    let mut names: Vec<proto::Name> = Vec::new();
    for v in each {
        for name in v
            .evaluated
            .as_option()
            .map(|e| e.names.as_slice())
            .unwrap_or_default()
        {
            if !names.iter().any(|n| n.path == name.path) {
                names.push(name.clone());
            }
        }
    }
    proto::Valued {
        name: name.to_string(),
        written,
        evaluated: MessageField::some(proto::Evaluated {
            value: Some(value),
            names,
            ..Default::default()
        }),
        ..Default::default()
    }
}

/// The tests' measures that read the instance `name`, and the
/// expectations that read each.
fn readers(tests: &[proto::Test], name: &str) -> Vec<proto::Reader> {
    let mut found = Vec::new();
    for test in tests {
        for measure in test.measures.iter().filter(|m| m.instance == name) {
            found.push(proto::Reader {
                test: test.name.clone(),
                measure: measure.name.clone(),
                population: measure.population.clone(),
                expectations: test
                    .expectations
                    .iter()
                    .filter(|e| e.measures.contains(&measure.name))
                    .map(|e| e.label.clone())
                    .collect(),
                ..Default::default()
            });
        }
    }
    found
}

/// One figure where `values` agree, else their range: of values in
/// different units, as a `sweep(...)` axis's or a table's of one dimension
/// may be, each in the first's unit, where every one converts to it, finite,
/// else none, as no one figure is them. Nor is one figure values that agree
/// in different units, as 1 V and 1000 mV: the runner records each in its
/// own unit and refuses a limit recorded in two (ledare/spec/summaries.rs,
/// `unit_problems`; recording.rs of a range's or a tolerance's), so that a
/// reader that takes one figure for one limit at every condition
/// (results.rs, `stated_limit`) states none of them.
fn ranged(values: &[Value]) -> proto::evaluated::Value {
    let Some(first) = values.first() else {
        return proto::evaluated::Value::Unavailable("no condition".to_string());
    };
    let mut other_unit = None;
    let mut converted = Vec::with_capacity(values.len());
    for v in values {
        if v.unit == first.unit {
            converted.push(v.clone());
            continue;
        }
        other_unit.get_or_insert(v.unit.as_str());
        match quantity::convert(v.value, &v.unit, &first.unit) {
            Ok(value) if value.is_finite() && first.value.is_finite() => {
                converted.push(Value::new(value, &first.unit));
            }
            _ => {
                return proto::evaluated::Value::Unavailable(format!(
                    "varies with the condition, in {} and {}, of no one figure in either",
                    first.unit, v.unit
                ));
            }
        }
    }
    let values = converted.as_slice();
    if values.iter().all(|v| v == first) {
        return match other_unit {
            None => proto::evaluated::Value::Fixed(Box::new(figure(first))),
            Some(other) => proto::evaluated::Value::Unavailable(format!(
                "{} at every condition, but in {} and {} by condition, of no one unit",
                figure(first).text,
                first.unit,
                other
            )),
        };
    }
    let low = values
        .iter()
        .min_by(|a, b| a.value.total_cmp(&b.value))
        .unwrap_or(first);
    let high = values
        .iter()
        .max_by(|a, b| a.value.total_cmp(&b.value))
        .unwrap_or(first);
    proto::evaluated::Value::Range(Box::new(proto::Range {
        low: MessageField::some(figure(low)),
        high: MessageField::some(figure(high)),
        conditions: u32::try_from(values.len()).unwrap_or(u32::MAX),
        ..Default::default()
    }))
}

/// `value` as the view shows it, with the engineering prefix that a table
/// writes, to four significant digits.
pub fn figure(value: &Value) -> proto::Figure {
    proto::Figure {
        value: value.value,
        unit: value.unit.clone(),
        text: crate::display::engineering(value.value, &value.unit),
        ..Default::default()
    }
}

/// `value` to four significant digits, without trailing zeros, as the
/// page writes a figure (`display::significant`).
pub fn significant(value: f64) -> String {
    crate::display::significant(value)
}

/// A number as Python writes an integer or a short float.
fn number(value: f64) -> String {
    if value.fract() == 0.0 && value.abs() < 1e15 {
        format!("{value:.0}")
    } else {
        format!("{value}")
    }
}

/// An axis of conditions as the format writes it.
fn axis_text(found: &Axis) -> String {
    let names = |names: &[format::Reference]| {
        names
            .iter()
            .map(|n| spec_format::quote(&n.name))
            .collect::<Vec<_>>()
            .join(", ")
    };
    let numbers = |values: &[f64]| {
        values
            .iter()
            .map(|v| number(*v))
            .collect::<Vec<_>>()
            .join(", ")
    };
    match &found.kind {
        Some(axis::Kind::Corners(n)) => format!("corners({})", names(&n.names)),
        Some(axis::Kind::PassiveCorners(n)) => format!("passive_corners({})", names(&n.names)),
        Some(axis::Kind::Temperatures(t)) => format!("temperatures({})", numbers(&t.values)),
        Some(axis::Kind::Supplies(s)) => {
            let shown: Vec<String> = s.values.iter().map(|v| format!("{v:?}")).collect();
            format!("supplies({})", shown.join(", "))
        }
        Some(axis::Kind::Formula(name)) => name.name.clone(),
        Some(axis::Kind::Sweep(sweep)) => {
            let values: Vec<String> = sweep.values.iter().map(written).collect();
            format!(
                "sweep({}, {})",
                spec_format::quote(&sweep.name.name),
                values.join(", ")
            )
        }
        Some(axis::Kind::Points(points)) => {
            let rows: Vec<String> = points
                .rows
                .iter()
                .map(|row| {
                    let values: Vec<String> = row.values.iter().map(written).collect();
                    format!("[{}]", values.join(", "))
                })
                .collect();
            format!(
                "points({}, columns = [{}], rows = [{}])",
                spec_format::quote(&points.name.name),
                names(&points.columns),
                rows.join(", ")
            )
        }
        None => String::new(),
    }
}

/// Of `members`, distinct conditions that a report records alike, what
/// differs between them, each field that does with its values: "2
/// conditions of this test that the report records alike: supply scale
/// 0.56 and 0.5600000000000002"; empty of one.
fn alike(members: &[&Condition]) -> String {
    if members.len() < 2 {
        return String::new();
    }
    let listed = |values: Vec<String>| match values.as_slice() {
        [rest @ .., last] if !rest.is_empty() => format!("{} and {last}", rest.join(", ")),
        _ => values.join(""),
    };
    let mut fields: Vec<(String, Vec<String>)> = Vec::new();
    let mut add = |field: &str, value: String| match fields.iter_mut().find(|(f, _)| f == field) {
        Some((_, values)) => {
            if !values.contains(&value) {
                values.push(value);
            }
        }
        None => fields.push((field.to_string(), vec![value])),
    };
    for member in members {
        add("corner", member.corner.clone());
        add("passive corner", member.passive_corner.clone());
        add("temperature", format!("{} °C", member.temperature_c));
        add("supply scale", format!("{}", member.supply_scale));
        for (name, value, unit) in &member.values {
            add(name, format!("{value} {unit}"));
        }
    }
    let differing: Vec<String> = fields
        .into_iter()
        .filter(|(_, values)| values.len() > 1)
        .map(|(field, values)| format!("{field} {}", listed(values)))
        .collect();
    format!(
        "{} conditions of this test that the report records alike: {}",
        members.len(),
        differing.join("; ")
    )
}

/// An instance's own condition as the format writes it.
fn at_text(at: &ConditionOverride) -> String {
    let mut parts = Vec::new();
    if let Some(corner) = at.corner.as_option() {
        parts.push(format!("corner = {}", spec_format::quote(&corner.name)));
    }
    if let Some(temperature) = at.temperature {
        parts.push(format!("temperature = {}", number(temperature)));
    }
    if let Some(supply) = at.supply {
        parts.push(format!("supply = {supply:?}"));
    }
    format!("pvt({})", parts.join(", "))
}

/// A measurement's own condition in the reader's words, as a condition's
/// name is written: "tt, 27 °C, 1x supply", of what it fixes, with any
/// explicit supply above `cap` lowered to the cap.
pub fn at_words(at: &ConditionOverride, cap: Option<&SupplyCap>) -> String {
    let mut parts = Vec::new();
    if let Some(corner) = at.corner.as_option() {
        parts.push(corner.name.clone());
    }
    if let Some(temperature) = at.temperature {
        parts.push(crate::display::number(&format!(
            "{} °C",
            number(temperature)
        )));
    }
    if let Some(supply) = at.supply {
        // A lowered scale is the cap's ratio, written to significant digits.
        let applied = match cap.filter(|cap| cap.lowers(supply)) {
            Some(cap) => significant(cap.applied(supply)),
            None => number(supply),
        };
        parts.push(format!("{applied}x supply"));
    }
    parts.join(", ")
}

/// When `cap` lowers `at`'s explicit supply, a short note stating the
/// requested and applied supply ("supply capped from 1.2 to 1.083 of
/// nominal, 1.95 V").
pub fn at_cap_note(at: &ConditionOverride, cap: Option<&SupplyCap>) -> Option<String> {
    let supply = at.supply?;
    let cap = cap?;
    cap.lowers(supply).then(|| {
        format!(
            "supply capped from {} to {} of nominal, {} V",
            number(supply),
            significant(cap.scale()),
            significant(cap.highest),
        )
    })
}

/// A compact account of `conditions`: their count, and each field's values
/// as a product where they are one.
pub fn summary(conditions: &[proto::Condition]) -> String {
    if conditions.is_empty() {
        return String::new();
    }
    if conditions.len() == 1 {
        let only = &conditions[0];
        if only.corner == "tt"
            && only.passive_corner.is_empty()
            && only.temperature_c == 27.0
            && only.supply_scale == 1.0
            && only.swept.is_empty()
        {
            return "the nominal condition: tt, 27 °C, nominal supply".to_string();
        }
    }
    let mut axes: Vec<(String, Vec<String>)> = Vec::new();
    let mut add = |axis: &str, value: String| match axes.iter_mut().find(|(a, _)| a == axis) {
        Some((_, values)) => {
            if !values.contains(&value) {
                values.push(value);
            }
        }
        None => axes.push((axis.to_string(), vec![value])),
    };
    for condition in conditions {
        add("corners", condition.corner.clone());
        add(
            "passive corners",
            if condition.passive_corner.is_empty() {
                "tt".to_string()
            } else {
                condition.passive_corner.clone()
            },
        );
        add(
            "temperatures",
            format!("{} °C", number(condition.temperature_c)),
        );
        add(
            "supplies",
            format!("{}×", significant(condition.supply_scale)),
        );
        for swept in &condition.swept {
            add(
                &swept.name,
                swept
                    .value
                    .as_option()
                    .map(|v| v.text.clone())
                    .unwrap_or_default(),
            );
        }
    }
    let product: usize = axes.iter().map(|(_, values)| values.len()).product();
    let count = conditions.len();
    let noun = if count == 1 {
        "condition"
    } else {
        "conditions"
    };
    let shown: Vec<String> = axes
        .iter()
        .filter(|(axis, values)| {
            !(values.len() == 1
                && ((axis == "passive corners" && values[0] == "tt")
                    || (axis == "supplies" && values[0] == "1×")))
        })
        .map(|(axis, values)| match axis.as_str() {
            "temperatures" => values.join(", "),
            "supplies" => format!("supply {}", values.join(", ")),
            "corners" => values.join(", "),
            other => format!("{other} {}", values.join(", ")),
        })
        .collect();
    if product == count {
        format!("{count} {noun}: {}", shown.join(" × "))
    } else {
        format!("{count} {noun}, a sum of products: {}", shown.join("; "))
    }
}

#[cfg(test)]
#[path = "fill_tests.rs"]
mod tests;
