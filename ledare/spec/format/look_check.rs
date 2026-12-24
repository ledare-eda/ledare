// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! A look's checker (proposals/done/looks.md, step 3): a look checked against the
//! bench and the spec of the block that it reads, the schemas that they are
//! checked against, and the sources that its target states, before anything
//! is planned. A child of the checker's module, so that it types as the
//! checker types a bench and a spec. It checks:
//!
//! - the look's structure (look_structure.rs), its formulas, typed as a
//!   spec's are, each read somewhere, and each query's `where` or
//!   `conditions`, each axis of the condition's own of a value that it has,
//!   expanded through the look's formulas of conditions;
//! - the target's stated sources, both ways: a query of a test reads the
//!   spec's pool, of an activity the electromigration pool, and one that
//!   simulates a pool of the look's own, each of which the target states,
//!   and the target states none that no query reads; and one that ablates
//!   its wiring reads the extracted circuit;
//! - the names that each query reads: a test or an activity of the spec, a
//!   test's measure by its label, and of a query that simulates, the
//!   bench's instances;
//! - each vector that a column reads, itself or through the column formulas
//!   that it reads (columns.rs), on each fixture whose plots the query
//!   reads: a net's voltage, a voltage source's current, and of a path
//!   inside the block under test, its first part the fixture's element of
//!   the block, which is walked on the block's schematic (`Inside`), a net's
//!   or an extracted net's voltage or that at a connection, which no query of a
//!   bias point but an activity's reads; a terminal's current of an
//!   activity's query, whose testbench meters each terminal on laid-out
//!   blocks (and PDK resistors alone on layout-less targets), and of a query
//!   that simulates but not of its bias point, as its pool meters what its analyses' columns read
//!   (proposals/done/looks.md, step 15), and of no test's query, as no test's
//!   pool meters one;
//! - each column and column formula typed, as a formula is
//!   (look_columns.rs; proposals/done/looks.md, step 13);
//! - a window's bounds, of a plot's axis's unit, s or Hz, both of one;
//! - of each query that simulates, the bench as far as its measures reach
//!   it: their instances, the bench's or written in the look, those that
//!   `altered(...)` keeps and what it replaces of them, their fixtures and
//!   the bench's formulas that what is the bench's of them reads, typed at
//!   the axes of the block's own that the spec and the query's conditions
//!   sweep, and each axis that a measure reads held to the query's
//!   conditions, which sweep it where they read it. What the look writes of
//!   them reads the look's formulas, and what the bench's keeps the bench's.
//!   No other expression of the bench is typed, as a query's conditions
//!   needn't sweep what its measures don't read.
//!
//! What needs the block's schematic or the PDK's conditions, a path inside
//! the block and a test's query's `where`, the look's program checks
//! (ledare/spec/look), and what needs a pool's planning round, a type's
//! probes and the kinds of analysis that a query's calls run, the steps
//! that plan one.

use std::collections::{BTreeMap, BTreeSet};

use buffa::MessageField;
use circuit_references::INSIDE;
use reference_kinds::Kind;

use super::{Checker, FixtureFacts, Owned, Scope, at, converts};
use crate::axes::TestAxes;
use crate::columns::{self, value_formulas};
use crate::diagnostic::{At, Diagnostic, File, listed};
use crate::expression::{self, CURRENT, VOLTAGE, Vector, vector_of};
use crate::formulas::{Expanded, Formulas, read_in_bench, read_in_look};
use crate::model::{
    Altered, Bench, Conditions, Formula, Instance, Look, Query, Reference, Simulate, Spec, Test,
    formula, query, simulated,
};
use crate::names::OWN_AXES;
use crate::read::simulated_name;
use crate::roles::ElementKind;
use crate::schema::Schema;
use crate::structure;

/// What a look's target states of its sources (proposals/done/looks.md, "The
/// target"): of `reads`, the spec's pool, `"spec"`, and the
/// electromigration pool, `"electromigration"`; `plans`, a pool of the
/// look's own; `postlayout`, the extracted netlist's; and `spliced`, that
/// the block's pools splice its children's forms into its netlist, some of
/// which may be extracted, which the block says and no target does.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Sources {
    pub spec: bool,
    pub electromigration: bool,
    pub plans: bool,
    pub postlayout: bool,
    pub spliced: bool,
}

impl Sources {
    /// Whether what the look's queries of tests and that simulate read may
    /// hold a net that only an extracted circuit names.
    pub fn extracted(self) -> bool {
        self.postlayout || self.spliced
    }
}

/// A path inside the block under test that a query's column reads, which is
/// walked on the block's schematic (ledare/spec/runner/look_paths.rs): the
/// query, and the vector as its column writes it, `v(net("DUT/X1/mid"))`, whose
/// path starts at the block under test's element.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Inside {
    pub query: String,
    /// Whether the query reads an activity, whose circuit is never extracted.
    pub activity: bool,
    pub vector: Vector,
    pub at: Option<At>,
}

/// A look checked: every diagnostic, in the order of its file, the bench's
/// and the look's, and the paths inside the block that its columns read,
/// which the look's program walks.
#[derive(Clone, Debug, Default)]
pub struct LookChecked {
    pub diagnostics: Vec<Diagnostic>,
    pub inside: Vec<Inside>,
}

/// What a query reads, by its source.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Source {
    Test,
    Activity,
    Simulate,
}

/// Checks `look` against `bench` and `spec`, the block's, which `schema`
/// checks, and against `sources`, its target's.
pub fn check_look(
    look: &Look,
    bench: &Bench,
    spec: &Spec,
    schema: &Schema,
    sources: Sources,
) -> LookChecked {
    let mut checker = Checker {
        diagnostics: structure::look(look),
        spec_file: File::Look,
        ..Checker::new(schema)
    };
    // The axes of the block's own that the tests of its queries of tests
    // sweep, which their columns read, and that the look's conditions
    // assign, each checked once where it is written, as a spec's are.
    checker.sweeps(&lowered(look, spec));
    // The formulas of values, of the spec's language; the column formulas,
    // which read a plot's vectors, are typed as columns are.
    checker.formulas(File::Look, &value_formulas(&look.formulas));
    let column_formulas = checker.column_formulas(look);
    let fixtures = fixtures(bench, schema);
    checker.sources(look, sources);
    let mut inside = Vec::new();
    for asked in &look.queries {
        checker.query(look, asked, bench, spec, &fixtures, &mut inside);
        checker.query_columns(look, asked, &column_formulas);
    }
    checker.unused(File::Look, &look.formulas, &read_in_look(look));
    let mut diagnostics = checker.sorted();
    for asked in &look.queries {
        if let Some(query::Source::Simulate(planned)) = &asked.source {
            diagnostics.extend(reached(look, asked, planned, bench, spec, schema));
        }
    }
    // A fault that two typings meet is said once.
    diagnostics.sort_by(|a, b| {
        (a.file, a.at.map(|at| (at.start, at.end)), &a.message).cmp(&(
            b.file,
            b.at.map(|at| (at.start, at.end)),
            &b.message,
        ))
    });
    diagnostics.dedup_by(|later, earlier| later.at.is_some() && later == earlier);
    LookChecked {
        diagnostics,
        inside,
    }
}

/// The look's conditions as a spec's tests' and formulas', of which the
/// checker takes the axes that they assign (`Checker::sweeps`): first the
/// conditions of the tests of `spec` that its queries of tests read, and
/// the spec's formulas of conditions, whose axes a test's query's columns
/// read at its calls (proposals/done/looks.md, step 13), then its formulas of
/// conditions and each query's `where` or `conditions` as a test's, so that
/// a fault of a unit that both sweep stands at the look's. Whether a call
/// that a query exports has a value of an axis that its columns read the
/// look's program holds (ledare/spec/look).
fn lowered(look: &Look, spec: &Spec) -> Spec {
    let read: BTreeSet<&str> = look
        .queries
        .iter()
        .filter_map(|asked| match &asked.source {
            Some(query::Source::Test(test)) => Some(test.name.as_str()),
            _ => None,
        })
        .collect();
    let mut tests: Vec<Test> = spec
        .tests
        .iter()
        .filter(|test| read.contains(test.name.as_str()))
        .map(|test| Test {
            name: test.name.clone(),
            conditions: test.conditions.clone(),
            added: test.added.clone(),
            after_layout: test.after_layout.clone(),
            ..Default::default()
        })
        .collect();
    tests.extend(look.queries.iter().filter_map(|asked| {
        let written = asked.r#where.as_option().or(asked.conditions.as_option())?;
        Some(Test {
            name: asked.name.clone(),
            conditions: written.axes.clone(),
            added: written.added.clone(),
            ..Default::default()
        })
    }));
    let mut formulas = if read.is_empty() {
        Vec::new()
    } else {
        conditions_of(&spec.formulas)
    };
    formulas.extend(conditions_of(&look.formulas));
    Spec {
        formulas,
        tests,
        ..Default::default()
    }
}

/// `formulas`' formulas of conditions.
fn conditions_of(formulas: &[Formula]) -> Vec<Formula> {
    formulas
        .iter()
        .filter(|bound| matches!(bound.value, Some(formula::Value::Conditions(_))))
        .cloned()
        .collect()
}

/// What the checker knows of each of `bench`'s fixtures, its nets and its
/// elements, by its name, the first of a name: as a check of the bench
/// knows them, whose diagnostics are its own.
fn fixtures(bench: &Bench, schema: &Schema) -> BTreeMap<String, FixtureFacts> {
    let mut scratch = Checker::new(schema);
    let mut found = BTreeMap::new();
    for fixture in &bench.fixtures {
        let facts = scratch.fixture(fixture);
        found.entry(fixture.name.clone()).or_insert(facts);
    }
    found
}

impl Checker<'_> {
    /// That the target states each source that a query reads, and none
    /// that none reads, which would build a pool for nothing.
    fn sources(&mut self, look: &Look, sources: Sources) {
        let file = File::Look;
        let reads = |source: Source| {
            look.queries
                .iter()
                .any(|asked| source_of(asked) == Some(source))
        };
        for asked in &look.queries {
            let (stated, missing) = match &asked.source {
                Some(query::Source::Test(test)) => (
                    sources.spec,
                    format!(
                        "query {} reads test {}, whose calls the spec's pool holds, which the target doesn't read: add \"spec\" to its reads",
                        asked.name, test.name
                    ),
                ),
                Some(query::Source::Activity(activity)) => (
                    sources.electromigration,
                    format!(
                        "query {} reads activity {}, which the electromigration pool simulates, which the target doesn't read: add \"electromigration\" to its reads",
                        asked.name, activity.name
                    ),
                ),
                Some(query::Source::Simulate(_)) => (
                    sources.plans,
                    format!(
                        "query {} simulates in a pool of the look's own, which the target doesn't plan: set plans = True",
                        asked.name
                    ),
                ),
                None => continue,
            };
            if !stated {
                self.error(file, at(&asked.place), missing);
            }
            if structure::ablates(asked) && !sources.postlayout {
                self.error(
                    file,
                    at(&asked.place),
                    format!(
                        "query {} takes out parts of the extracted circuit's wiring, which the target doesn't read: set postlayout = True",
                        asked.name
                    ),
                );
            }
        }
        for (stated, source, message) in [
            (
                sources.spec,
                Source::Test,
                "the target reads \"spec\", the spec's pool, and no query reads a test: remove it from reads, as it would build a pool for nothing",
            ),
            (
                sources.electromigration,
                Source::Activity,
                "the target reads \"electromigration\", the electromigration pool, and no query reads an activity: remove it from reads, as it would build a pool for nothing",
            ),
            (
                sources.plans,
                Source::Simulate,
                "the target plans a pool of the look's own, and no query simulates: unset plans, as it would build a pool for nothing",
            ),
        ] {
            if stated && !reads(source) {
                self.error(file, None, message);
            }
        }
        if sources.postlayout && !reads(Source::Test) && !reads(Source::Simulate) {
            self.error(
                file,
                None,
                "postlayout reads a test's calls of the spec's pool after layout and gives a pool of the look's own the extracted netlist, and no query reads a test or simulates: unset postlayout, which an activity's query doesn't read",
            );
        }
    }

    /// `asked`'s names, conditions, columns and window, of `look`, against
    /// `bench`, `spec` and `fixtures`, the bench's fixtures' facts; each path
    /// inside the block that a column reads added to `inside`.
    fn query(
        &mut self,
        look: &Look,
        asked: &Query,
        bench: &Bench,
        spec: &Spec,
        fixtures: &BTreeMap<String, FixtureFacts>,
        inside: &mut Vec<Inside>,
    ) {
        let file = File::Look;
        let name = &asked.name;
        let fixture_of = |instance: &str| {
            bench
                .measurements
                .iter()
                .find(|found| found.name == instance)
                .map(|found| found.fixture.fixture.name.clone())
        };
        // The fixtures whose plots the query reads, by their names, each
        // once, in the order that its measures read them.
        let mut read: Vec<String> = Vec::new();
        let source = match &asked.source {
            Some(query::Source::Test(test)) => {
                match spec.tests.iter().find(|found| found.name == test.name) {
                    None => {
                        let tests: Vec<&str> = spec.tests.iter().map(|t| t.name.as_str()).collect();
                        self.error(
                            file,
                            at(&test.place),
                            format!(
                                "the spec has no test {}: its tests are {}",
                                test.name,
                                listed(&tests)
                            ),
                        );
                    }
                    Some(found) => {
                        let measure = asked.measure.as_option();
                        if let Some(measure) = measure
                            && !found.measures.iter().any(|m| m.name == measure.name)
                        {
                            let measures: Vec<&str> =
                                found.measures.iter().map(|m| m.name.as_str()).collect();
                            self.error(
                                file,
                                at(&measure.place),
                                format!(
                                    "test {} has no measure {}: its measures are {}",
                                    found.name,
                                    measure.name,
                                    listed(&measures)
                                ),
                            );
                        }
                        if found.measures.is_empty() {
                            self.error(
                                file,
                                at(&test.place),
                                format!(
                                    "test {} measures nothing, so it has no call that a query reads",
                                    found.name
                                ),
                            );
                        }
                        for measured in &found.measures {
                            if measure.is_some_and(|kept| kept.name != measured.name) {
                                continue;
                            }
                            read.extend(fixture_of(&measured.instance.name));
                        }
                    }
                }
                Source::Test
            }
            Some(query::Source::Activity(activity)) => {
                match spec
                    .activities
                    .iter()
                    .find(|found| found.name == activity.name)
                {
                    None => {
                        let activities: Vec<&str> =
                            spec.activities.iter().map(|a| a.name.as_str()).collect();
                        self.error(
                            file,
                            at(&activity.place),
                            format!(
                                "the spec has no activity {}: its activities are {}",
                                activity.name,
                                listed(&activities)
                            ),
                        );
                    }
                    Some(found) => read.push(found.fixture.fixture.name.clone()),
                }
                Source::Activity
            }
            Some(query::Source::Simulate(planned)) => {
                for measure in &planned.measures {
                    let fixture = match &measure.measure {
                        Some(simulated::Measure::Instance(found)) => fixture_of(&found.name),
                        Some(simulated::Measure::Altered(found)) => {
                            fixture_of(&found.instance.name)
                        }
                        Some(simulated::Measure::Written(found)) => {
                            Some(found.fixture.fixture.name.clone())
                        }
                        None => None,
                    };
                    read.extend(fixture);
                }
                Source::Simulate
            }
            None => return,
        };
        let mut seen = BTreeSet::new();
        read.retain(|fixture| seen.insert(fixture.clone()));
        // Its `where` or its `conditions`, each axis of the condition's own
        // of a value that it has, expanded through the look's formulas.
        for written in [asked.r#where.as_option(), asked.conditions.as_option()]
            .into_iter()
            .flatten()
        {
            for axis in written
                .axes
                .iter()
                .chain(written.added.iter().flat_map(|added| &added.axes))
            {
                self.axis(file, axis);
            }
            let expanded = self
                .formulas
                .get(&file)
                .map(|facts| facts.formulas.conditions(&written.axes, &written.added));
            match expanded {
                Some(Err(Some((place, why)))) => self.error(file, place, why),
                Some(Ok(expanded)) => {
                    self.swept_once(name, &expanded);
                    if source == Source::Activity {
                        self.use_axes(name, &expanded, written);
                    }
                }
                _ => {}
            }
        }
        // Each vector that its columns read, themselves or through the
        // column formulas that they read, a term of each fixture that it
        // reads, at its place.
        let mut read_vectors: Vec<(Vector, Option<At>)> = Vec::new();
        for step in columns::computed(look, asked) {
            let Ok(converted) = expression::look_tree(step.value) else {
                continue;
            };
            for (path, location) in expression::names(&converted.tree) {
                if let Some(vector) = vector_of(path) {
                    read_vectors.push((vector, expression::at(step.value, location)));
                }
            }
        }
        let mut walked: BTreeSet<Vector> = BTreeSet::new();
        for (vector, place) in read_vectors {
            let written = vector.written();
            let Some((element, _)) = vector.name.split_once(INSIDE) else {
                // A net or a source of the fixture's: a connection of an element's
                // is on a net of it, which its nets' names read.
                if vector.kind.is_connection() {
                    self.error(
                        file,
                        place,
                        format!(
                            "{written} names a connection of the fixture's own, and `{}` reads one inside the block under test, by its path, as {}: {}",
                            vector.word,
                            Vector {
                                name: format!("DUT/{}", vector.kind.example()),
                                ..vector.clone()
                            }
                            .written(),
                            if vector.word == CURRENT {
                                "read the current of a voltage source of the fixture's, as i(source(\"VDD\"))"
                            } else {
                                "read the net that it is on, as v(net(\"out\"))"
                            }
                        ),
                    );
                    continue;
                }
                for fixture in &read {
                    self.term(&vector, place, fixture, fixtures);
                }
                continue;
            };
            if vector.kind == Kind::Source {
                self.error(
                    file,
                    place,
                    format!(
                        "{written} names a source inside the block under test, and `i` reads a voltage source of the fixture's, as i(source(\"VDD\")), or the current into a device's terminal inside the block, as i(term(\"DUT/M1.d\"))"
                    ),
                );
                continue;
            }
            for fixture in &read {
                let Some(facts) = fixtures.get(fixture) else {
                    continue;
                };
                let duts: Vec<&String> = facts
                    .elements
                    .iter()
                    .filter(|(_, kind)| **kind == ElementKind::Dut)
                    .map(|(found, _)| found)
                    .collect();
                if !duts.iter().any(|found| found.as_str() == element) {
                    self.error(
                        file,
                        place,
                        format!(
                            "{written} reads inside {element}, which isn't fixture {fixture}'s block under test: its block under test is {}",
                            listed(&duts)
                        ),
                    );
                }
            }
            let refusal = match (vector.word, source) {
                // An activity's pool publishes the paths of the schematic,
                // whatever it simulates and the target reads.
                (_, Source::Activity) if vector.kind == Kind::ExtractedNet => Some(
                    "names a net of an extracted circuit, and an activity's query names what it reads as the schematic does: read a net of the schematic, as v(net(\"DUT/tail\")), or a terminal, as v(term(\"DUT/M1.d\"))",
                ),
                // Which nodes are left a case of the ablation says.
                (_, Source::Simulate)
                    if vector.kind == Kind::ExtractedNet && structure::ablates(asked) =>
                {
                    Some(
                        "names a node of the wiring, which some cases of wiring_ablation(...) don't have: read a net of the schematic, as v(net(\"DUT/tail\")), or a terminal, as v(term(\"DUT/M1.d\"))",
                    )
                }
                // The voltage at a connection, which the capture of a test's bias
                // point or the look's own doesn't hold; an activity's capture
                // holds the net that it is on, as its stored entry publishes
                // it (proposals/done/names_and_terminals.md, "In a look").
                (VOLTAGE, Source::Test | Source::Simulate)
                    if vector.kind.is_connection() && asked.keep_bias_point =>
                {
                    Some(
                        "reads the voltage at a device's terminal or an instance's port, which a query of the bias point doesn't hold: its capture holds the block's nets, each at its named node, and no unit's or port's; read the net that it is on by its name, or read it of the query's analyses, without keep_bias_point",
                    )
                }
                (CURRENT, Source::Test) => Some(
                    "reads the current into a device's terminal, which no test's pool meters: query the test's measure with simulate, whose pool meters it, or read it of an activity's query on a laid-out block, whose testbench meters each terminal",
                ),
                // A pool of the look's own meters it in its analyses; a query
                // of the bias point plans no meter, as one can carry an
                // internal node of the block, the one that its connection was on, up
                // to the testbench, out of the block's nets by which the
                // capture's terms are bound (proposals/done/looks.md, step 15).
                (CURRENT, Source::Simulate) if asked.keep_bias_point => Some(
                    "reads the current into a device's terminal, which a query of the bias point plans no meter for: a meter can carry an internal node of the block up to the testbench, out of the block's nets by which the bias point's terms are found; read it of the query's analyses, without keep_bias_point",
                ),
                _ => None,
            };
            if let Some(why) = refusal {
                self.error(file, place, format!("{written} {why}"));
                continue;
            }
            if walked.insert(vector.clone()) {
                inside.push(Inside {
                    query: name.clone(),
                    activity: source == Source::Activity,
                    vector,
                    at: place,
                });
            }
        }
        // Its window, of a plot's axis: s of a transient's time or Hz of an
        // AC analysis's frequency, its two bounds of one.
        if let Some(window) = asked.window.as_option() {
            let scope = Scope::Formula(look.formulas.len());
            let mut units = Vec::new();
            for bound in [&window.start, &window.stop] {
                let Some(bound) = bound.as_option() else {
                    continue;
                };
                // An activity's bound that reads an axis of the block's own
                // itself is refused as such, whatever sweeps it.
                if source == Source::Activity
                    && let Ok(converted) = expression::tree(bound, false)
                {
                    let axes: BTreeSet<String> = expression::names(&converted.tree)
                        .into_iter()
                        .filter_map(|(path, _)| expression::axis_of(path).map(str::to_string))
                        .collect();
                    if !axes.is_empty() {
                        self.error(
                            file,
                            at(&bound.place),
                            super::look_columns::use_axes_refusal(name, "window", &axes),
                        );
                        continue;
                    }
                }
                let read_before = self.reads.len();
                let unit = self.expression(file, bound, &scope);
                // An activity's calls are at its block's use's conditions,
                // which state no axis of the block's own: a bound reads
                // none, itself or through a formula (proposals/done/looks.md,
                // steps 7 and 13).
                if source == Source::Activity {
                    let axes: BTreeSet<String> = self.reads[read_before..]
                        .iter()
                        .map(|read| read.axis.clone())
                        .collect();
                    if !axes.is_empty() {
                        self.error(
                            file,
                            at(&bound.place),
                            super::look_columns::use_axes_refusal(name, "window", &axes),
                        );
                        continue;
                    }
                }
                let Some(unit) = unit else {
                    continue;
                };
                if !converts(&unit, "s") && !converts(&unit, "Hz") {
                    self.error(
                        file,
                        at(&bound.place),
                        format!(
                            "a window is of a plot's axis, in s of a transient's time or in Hz of an AC analysis's frequency, and this is in {unit}"
                        ),
                    );
                    continue;
                }
                // An activity's one plot is its transient's.
                if source == Source::Activity && !converts(&unit, "s") {
                    self.error(
                        file,
                        at(&bound.place),
                        format!(
                            "query {name} reads an activity, whose plot is its transient's, and a window of a transient is of its time, in s, where this is in {unit}"
                        ),
                    );
                    continue;
                }
                units.push(unit);
            }
            if let [start, stop] = units.as_slice()
                && quantity::same_dimension(start, stop) != Ok(true)
            {
                self.error(
                    file,
                    at(&window.place),
                    format!(
                        "a window's start and stop are of one axis, and this is from {start} to {stop}"
                    ),
                );
            }
            // A window reads no axis of the block's own that a check holds.
            self.reads.clear();
        }
    }

    /// That `expanded`, the `where` of an activity's query `name`, as
    /// `written`, names no axis of the block's own: an activity's calls are
    /// at its block's use's conditions, which state the condition's own axes
    /// alone, so a `where` that names another matches none of them.
    fn use_axes(&mut self, name: &str, expanded: &Expanded, written: &Conditions) {
        let axes = TestAxes::of(expanded);
        let own: BTreeSet<&String> = axes
            .assigned
            .values()
            .chain(
                axes.axes
                    .iter()
                    .filter(|axis| !OWN_AXES.contains(&axis.as_str())),
            )
            .chain(&axes.partial)
            .collect();
        if own.is_empty() {
            return;
        }
        let place = written.axes.first().and_then(|axis| at(&axis.place));
        self.error(
            File::Look,
            place,
            format!(
                "query {name}'s where chooses by {}, which an activity's conditions don't state: they are its block's use's, of {}",
                listed(&own.into_iter().collect::<Vec<_>>()),
                listed(OWN_AXES)
            ),
        );
    }

    /// That `vector`, a net or a source of the fixture's that a column reads
    /// at `place`, is of `fixture`, whose plots a query reads: a net of it but
    /// its ground, which is 0 V by definition and which no simulation binds,
    /// or a voltage source of it.
    fn term(
        &mut self,
        vector: &Vector,
        place: Option<At>,
        fixture: &str,
        fixtures: &BTreeMap<String, FixtureFacts>,
    ) {
        let written = vector.written();
        let term = vector.name.as_str();
        let Some(facts) = fixtures.get(fixture) else {
            return;
        };
        let file = File::Look;
        if vector.word == VOLTAGE {
            // Of a fixture whose geometry didn't resolve, the bench's check
            // says why.
            if term == facts.ground {
                self.error(
                    file,
                    place,
                    format!(
                        "{written} reads fixture {fixture}'s ground, which is 0 V by definition, and which no simulation saves: read another net"
                    ),
                );
                return;
            }
            let Some(nets) = &facts.nets else {
                return;
            };
            if nets.contains(term) {
                return;
            }
            let is = match facts.elements.get(term) {
                Some(kind) => format!("{term} is {} of fixture {fixture}", kind.what()),
                None => format!("fixture {fixture} has no net {term}"),
            };
            self.error(
                file,
                place,
                format!(
                    "{is}, where {written} reads a net's voltage: its nets are {}",
                    listed(&nets.iter().collect::<Vec<_>>())
                ),
            );
            return;
        }
        let found = facts.elements.get(term);
        if found == Some(&ElementKind::VoltageSource) {
            return;
        }
        let sources: Vec<&String> = facts
            .elements
            .iter()
            .filter(|(_, kind)| **kind == ElementKind::VoltageSource)
            .map(|(found, _)| found)
            .collect();
        let is = match found {
            Some(kind) => format!("{term} is {} of fixture {fixture}", kind.what()),
            None if facts.nets.as_ref().is_some_and(|nets| nets.contains(term)) => {
                format!("{term} is a net of fixture {fixture}")
            }
            None => format!("fixture {fixture} has no element {term}"),
        };
        self.error(
            file,
            place,
            format!(
                "{is}, where {written} reads a voltage source's current: its voltage sources are {}",
                listed(&sources)
            ),
        );
    }
}

/// What a query reads, by its source.
fn source_of(asked: &Query) -> Option<Source> {
    match &asked.source {
        Some(query::Source::Test(_)) => Some(Source::Test),
        Some(query::Source::Activity(_)) => Some(Source::Activity),
        Some(query::Source::Simulate(_)) => Some(Source::Simulate),
        None => None,
    }
}

/// An instance that a query's measure reaches: the instance as typed, its
/// parts that are the look's, how a diagnostic names it and where.
struct Reached {
    instance: Instance,
    owned: Option<Owned>,
    shown: String,
    at: Option<At>,
}

/// The diagnostics of `asked`, a query of `look` that simulates `planned`,
/// typed by what its measures reach of `bench`: their instances, the
/// bench's, altered or written whole, and those instances' fixtures, and the
/// bench's formulas that what is the bench's of them reads, at the axes of
/// the block's own that the spec and the query sweep, what the look writes
/// of them reading the look's formulas; and each axis that a measure reads
/// held to the query's conditions, which sweep it where they read it
/// (proposals/done/looks.md, "How the code is laid out").
fn reached(
    look: &Look,
    asked: &Query,
    planned: &Simulate,
    bench: &Bench,
    spec: &Spec,
    schema: &Schema,
) -> Vec<Diagnostic> {
    let mut checker = Checker {
        spec_file: File::Look,
        ..Checker::new(schema)
    };
    // The axes of the block's own that the spec's tests and the query sweep,
    // so that what the bench reads types as the spec's check typed it, and a
    // read that the query doesn't sweep is refused at its measure.
    checker.sweeps(&swept(spec, look, asked));
    let names: Vec<&str> = bench.measurements.iter().map(|m| m.name.as_str()).collect();
    let mut instances: Vec<Reached> = Vec::new();
    for measure in &planned.measures {
        let label = simulated_name(measure).to_string();
        let of_bench = |name: &str| bench.measurements.iter().find(|found| found.name == name);
        match &measure.measure {
            Some(simulated::Measure::Instance(found)) => match of_bench(&found.name) {
                Some(instance) => instances.push(Reached {
                    instance: Instance {
                        name: label,
                        ..instance.clone()
                    },
                    owned: None,
                    shown: format!("bench().{}", found.name),
                    at: at(&found.place),
                }),
                None => checker.error(
                    File::Look,
                    at(&found.place),
                    format!(
                        "the bench has no measurement {}: its measurements are {}",
                        found.name,
                        listed(&names)
                    ),
                ),
            },
            Some(simulated::Measure::Altered(found)) => match of_bench(&found.instance.name) {
                Some(instance) => {
                    let (instance, owned) = altered(instance, found, &label);
                    instances.push(Reached {
                        instance,
                        owned: Some(owned),
                        shown: label,
                        at: at(&measure.place),
                    });
                }
                None => checker.error(
                    File::Look,
                    at(&found.instance.place),
                    format!(
                        "the bench has no measurement {}: its measurements are {}",
                        found.instance.name,
                        listed(&names)
                    ),
                ),
            },
            Some(simulated::Measure::Written(found)) => instances.push(Reached {
                instance: Instance {
                    name: label.clone(),
                    ..(**found).clone()
                },
                owned: Some(Owned::whole()),
                shown: label,
                at: at(&measure.place),
            }),
            None => {}
        }
    }
    // The bench as far as the measures reach it: their instances' fixtures,
    // and the formulas that what is the bench's of them reads.
    let fixtures: BTreeSet<&str> = instances
        .iter()
        .map(|found| found.instance.fixture.fixture.name.as_str())
        .collect();
    let mut kept = Bench {
        fixtures: bench
            .fixtures
            .iter()
            .filter(|fixture| fixtures.contains(fixture.name.as_str()))
            .cloned()
            .collect(),
        measurements: instances
            .iter()
            .map(|found| of_the_bench(&found.instance, found.owned.as_ref()))
            .collect(),
        ..Default::default()
    };
    kept.formulas = read_formulas(bench, &kept);
    checker.formulas(File::Bench, &kept.formulas);
    // What the look writes reads the look's formulas of values, by the file
    // that its diagnostics stand in (`Owned`), which the look's own typing
    // types too.
    checker.formulas(File::Look, &value_formulas(&look.formulas));
    let mut facts: BTreeMap<String, FixtureFacts> = BTreeMap::new();
    for fixture in &kept.fixtures {
        let found = checker.fixture(fixture);
        facts.entry(fixture.name.clone()).or_insert(found);
    }
    let (formulas, _) = Formulas::new(&look.formulas);
    let conditions = match asked.conditions.as_option() {
        Some(written) => formulas.conditions(&written.axes, &written.added).ok(),
        None => Some(Expanded::product(&[])),
    };
    for found in &instances {
        checker.owned = found.owned.clone();
        let typed = checker.instance(&found.instance, &facts);
        checker.owned = None;
        let Some(conditions) = &conditions else {
            continue;
        };
        checker.unswept_measure(&asked.name, &found.shown, found.at, &typed, conditions);
        let measured = Reference {
            name: found.shown.clone(),
            place: found.at.map(At::place).into(),
            ..Default::default()
        };
        for read in &typed.axes {
            checker.table_keys(&asked.name, read, conditions, Some(&measured));
        }
    }
    checker.sorted()
}

/// The conditions whose axes a query's typing reads (`Checker::sweeps`):
/// the spec's tests' and formulas' of conditions, at which the bench was
/// checked, and then the look's formulas' and `asked`'s, so that a fault
/// of a unit that both sweep stands at the look's.
fn swept(spec: &Spec, look: &Look, asked: &Query) -> Spec {
    let mut tests: Vec<Test> = spec
        .tests
        .iter()
        .map(|test| Test {
            name: test.name.clone(),
            conditions: test.conditions.clone(),
            added: test.added.clone(),
            after_layout: test.after_layout.clone(),
            ..Default::default()
        })
        .collect();
    if let Some(written) = asked.conditions.as_option() {
        tests.push(Test {
            name: asked.name.clone(),
            conditions: written.axes.clone(),
            added: written.added.clone(),
            ..Default::default()
        });
    }
    let mut formulas = conditions_of(&spec.formulas);
    formulas.extend(conditions_of(&look.formulas));
    Spec {
        formulas,
        tests,
        ..Default::default()
    }
}

/// `instance`, the bench's, as `found` alters it, named `label`, and the
/// parts of it that are the look's: each argument of its type, each
/// parameter of its fixture and its condition of its own that `found`
/// replaces, each in its place, or after the others where the bench's
/// instance gives none of its name. The look's check types it so, and a
/// pool of the look's own plans it so (`spec_lowered`).
pub fn altered(instance: &Instance, found: &Altered, label: &str) -> (Instance, Owned) {
    let mut merged = Instance {
        name: label.to_string(),
        ..instance.clone()
    };
    let mut owned = Owned::default();
    for argument in &found.arguments {
        owned.arguments.insert(argument.name.clone());
        match merged
            .arguments
            .iter_mut()
            .find(|kept| kept.name == argument.name)
        {
            Some(kept) => *kept = argument.clone(),
            None => merged.arguments.push(argument.clone()),
        }
    }
    if !found.fixture.is_empty() {
        let used = merged.fixture.get_or_insert_default();
        for binding in &found.fixture {
            owned.parameters.insert(binding.name.clone());
            match used
                .parameters
                .iter_mut()
                .find(|kept| kept.name == binding.name)
            {
                Some(kept) => *kept = binding.clone(),
                None => used.parameters.push(binding.clone()),
            }
        }
    }
    if let Some(over) = found.at.as_option() {
        owned.at = true;
        merged.at = MessageField::some(over.clone());
    }
    (merged, owned)
}

/// What is the bench's of `instance`, whose parts `owned` are the look's:
/// none of its arguments and its fixture's parameters where the look writes
/// it whole, else those that the look doesn't replace.
fn of_the_bench(instance: &Instance, owned: Option<&Owned>) -> Instance {
    let Some(owned) = owned else {
        return instance.clone();
    };
    let mut kept = instance.clone();
    kept.arguments
        .retain(|argument| !owned.whole && !owned.arguments.contains(&argument.name));
    if let Some(used) = kept.fixture.as_option_mut() {
        used.parameters
            .retain(|binding| !owned.whole && !owned.parameters.contains(&binding.name));
    }
    if owned.whole || owned.at {
        kept.at = MessageField::none();
    }
    kept
}

/// The formulas of `bench` that `kept`'s fixtures and instances read, and
/// those that they read, each reading those above it, in the bench's order.
fn read_formulas(bench: &Bench, kept: &Bench) -> Vec<Formula> {
    let mut found: BTreeSet<String> = BTreeSet::new();
    let mut stack: Vec<String> = read_in_bench(kept).into_iter().collect();
    while let Some(name) = stack.pop() {
        let Some(bound) = bench.formulas.iter().find(|bound| bound.name == name) else {
            continue;
        };
        if !found.insert(name) {
            continue;
        }
        let one = Bench {
            formulas: vec![bound.clone()],
            ..Default::default()
        };
        stack.extend(read_in_bench(&one));
    }
    bench
        .formulas
        .iter()
        .filter(|bound| found.contains(&bound.name))
        .cloned()
        .collect()
}
