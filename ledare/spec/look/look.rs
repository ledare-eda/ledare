// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The look's program's crate, `spec_look` (proposals/done/looks.md, step 3; "How
//! the code is laid out"): a look checked against its block, apart from the
//! runner, `spec_runner`, which every spec pool's planning runs, so that an
//! edit of it runs no pool again.
//!
//! It loads the files once, through the format's crate and the runner's
//! loading and conditions modules (`spec_fixtures`): the bench and the spec,
//! checked against the block under test as a check reads them
//! (`load::loaded`); the look, read and checked against them, the schema
//! that they were checked against and the sources that its target states
//! (`spec_format::check_look`); then what the format's crate can't check of
//! it, which reads the block under test:
//!
//! - each query of a test, against the tests that the pool that it reads
//!   runs, as its target gives the runner them: those that its `tests`
//!   name, but those that its block's `unsimulated` leaves out and, of a
//!   pool before layout of a block with a layout, those that need the drawn
//!   layout, which its check after layout runs (`Pool`, `left_out`);
//! - each query of a test's `where`, matched against the test's conditions
//!   as the runner resolves them, from the spec and the PDK's conditions, its
//!   sign-off voltage limits among them, whose cap on a supply can drop
//!   conditions or merge them, and of a look after layout as its check after
//!   layout runs them, a subset where its `after_layout` narrows them
//!   (`spec_runner::plan::effective_test`): where names no axis that the
//!   test's conditions don't state, and each condition of each of its
//!   branches, the products that its sum adds, agrees with a call of the
//!   test's that the pool runs on each axis that the branch names
//!   (`chosen`, `branches`);
//! - each path inside the block that a column reads, walked on the block's
//!   source schematic: a net's by the walk that a probe's path takes
//!   (`sim_names::probed`), and a device's terminal by its instances, its
//!   device and the terminal's name (`walked`). Of a query of a test or one
//!   that simulates, whose pool reads a netlist that the schematic isn't, an
//!   extracted one after layout or the block's with its children's forms
//!   spliced into it, a net's path that the schematic lacks is left to the
//!   look's tables, which read that netlist (proposals/done/looks.md, step 4), and
//!   the check says so; an activity's, whose circuit is never extracted, is
//!   refused.
//!
//! Where the target gives it the schematic's spec pool's first planning
//! round, the check holds each test's query's terms and window to the
//! simulations that the round plans of its calls (round.rs), and gives
//! `<name>_plan` its listing of them; and the tables of a look's test's
//! queries are written of the spec's pool (tables.rs), each query's calls
//! chosen alike (calls.rs) (proposals/done/looks.md, step 4), of a query of the
//! bias point each simulation's capture and its listing's devices (bias.rs,
//! step 6).
//!
//! A query that simulates is planned in a pool of the look's own
//! (proposals/done/looks.md, steps 8 and 9), as `spec_lowered` lowers it to a
//! test with no expectations, which `spec_runner plan --look` plans, its
//! measures of the bench with the instances that it alters or writes whole
//! held beside the bench's own, and its calls saving the nets inside the
//! block that its columns read; the check, the plan's listing and the
//! tables lower it alike (`Lowered`), and choose its calls as the pool's
//! planner names them, a net that it saves read by its own binding. Where the target gives it the look's own pool's first
//! planning round on the schematic, the check holds each such query's terms
//! and window to it as a test's query's to the spec pool's, and
//! `<name>_plan` lists its calls and its sessions, each with whether it is
//! in the block's check's first round; the tables read the look's own pool.
//!
//! An activity's query reads the block's electromigration pool
//! (proposals/done/looks.md, step 7; activities.rs): its calls are the
//! activity's conditions of the block's use, as the pool's first round
//! publishes them with the stored entry that simulates each, chosen by its
//! `where`, which the check can't prove, as they are the pool's own
//! outputs: `<name>_plan`, given the pool's first round, and the tables
//! hold it. Its paths inside the block the check walks on the schematic,
//! strictly, as the pool simulates the schematic-level circuit.

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use circuit_references::{PinForm, Reference};
use circuit_rust_proto::ledare::{Module, Package, module};
use entries_rust_proto::ledare::ElectromigrationEntries;
use index_rust_proto::ledare::sim::Compiled;
use pdk_rust_proto::ledare::Pdk;
use simulations_rust_proto::ledare::sim::StageSimulations;
use spec_fixtures::conditions::{Condition, resolve};
use spec_fixtures::load::{Block, Loaded, Text, loaded};
use spec_format::axes::TestAxes;
use spec_format::columns::value_formulas;
use spec_format::model::Axis;
use spec_format::model::{Bench, Look, Spec, measure, query};
use spec_format::{
    At, Diagnostic, Expanded, Factor, File, Formulas, Inside, MeasurementType, Sources, VOLTAGE,
    check_look_with, read_look,
};
use spec_runner::plan::{checked, effective_test};

pub mod activities;
pub mod calls;
pub mod columns;
pub mod pool;
pub mod round;
pub mod tables;
pub mod terms;

#[cfg(test)]
mod activities_tests;
#[cfg(test)]
mod calls_tests;
#[cfg(test)]
mod tests;

/// A place in a look and what fails there, which a reader renders in the
/// look's text.
pub type Fault = (Option<At>, String);

/// What the pool that a look's queries of tests read, the block's spec
/// pool before layout or, of a look after layout, its pool after layout,
/// runs of its spec's tests, as its target gives the runner them
/// (ledare/spec/simulation.bzl): those that its `tests` name, each as a
/// report names it, `test_<name>`, or every one where it names none (the
/// runner's `--test`); but those that measure a simulation that the
/// block's `unsimulated` leaves out (`--unsimulated`), and, where it
/// `defers_layout`, a pool before layout, those that need the drawn
/// layout (`--defer-layout`), which the block's check after layout runs
/// where it has a `layout`, and none where it has none.
#[derive(Clone, Debug, Default)]
pub struct Pool {
    pub tests: Vec<String>,
    pub unsimulated: Vec<String>,
    pub defers_layout: bool,
    pub layout: bool,
}

/// Every diagnostic of `diagnostics`, each as a reader sees it in its file,
/// the look's, the bench's or the spec's.
fn rendered(diagnostics: &[Diagnostic], look: Text, bench: Text, spec: Text) -> Vec<String> {
    diagnostics
        .iter()
        .map(|diagnostic| {
            let text = match diagnostic.file {
                File::Bench => bench,
                File::Spec => spec,
                File::Look => look,
            };
            diagnostic.render(text.path, text.text)
        })
        .collect()
}

/// `faults`, each of the look's, as a reader sees it in the look's file.
fn rendered_faults(faults: Vec<Fault>, look: Text, bench: Text, spec: Text) -> Vec<String> {
    let diagnostics: Vec<Diagnostic> = faults
        .into_iter()
        .map(|(at, message)| Diagnostic {
            file: File::Look,
            at,
            message,
        })
        .collect();
    rendered(&diagnostics, look, bench, spec)
}

/// The look of the text `look`, read and checked by the format's check
/// against `loaded`, its target stating `sources`; or every diagnostic.
fn read_checked(
    look: Text,
    bench: Text,
    spec: Text,
    loaded: &Loaded,
    sources: Sources,
) -> Result<(Look, spec_format::LookChecked), Vec<String>> {
    let render = |diagnostics: &[Diagnostic]| rendered(diagnostics, look, bench, spec);
    let read = read_look(look.text).map_err(|errors| render(&errors))?;
    let pins = pins_of(schematic_of(loaded));
    let found = check_look_with(
        &read,
        &loaded.bench,
        &loaded.spec,
        &loaded.schema,
        sources,
        &pins,
    );
    if !found.diagnostics.is_empty() {
        return Err(render(&found.diagnostics));
    }
    Ok((read, found))
}

/// A look's queries that simulate, as `spec_lowered` lowers them to a test
/// each, which a pool of the look's own plans, with the look's formulas
/// that the tests' conditions read, the bench that their measures read, the
/// block's with the instances that the look alters or writes whole beside
/// its own, and the look's file.
pub struct Lowered {
    pub spec: Spec,
    pub formulas: Formulas,
    pub bench: Bench,
    pub file: String,
}

impl Lowered {
    /// `look`'s queries that simulate, of its file `file`, lowered, their
    /// measures of `bench`, the block's; and each fault of the lowering, of
    /// which no query's test is lowered.
    pub fn of(look: &Look, bench: &Bench, file: &str) -> (Lowered, Vec<Fault>) {
        let (spec, bench, faults) = match spec_lowered::lowered(look, bench) {
            Ok(found) => (found.spec.clone(), found.bench(bench), Vec::new()),
            Err(refused) => (Spec::default(), bench.clone(), refused),
        };
        let (formulas, _) = Formulas::new(&spec.formulas);
        let lowered = Lowered {
            spec,
            formulas,
            bench,
            file: file.to_string(),
        };
        (lowered, faults)
    }

    /// What `calls::Read` reads of it.
    pub fn own(&self) -> calls::Own<'_> {
        calls::Own {
            spec: &self.spec,
            formulas: &self.formulas,
            bench: &self.bench,
            file: &self.file,
        }
    }
}

/// The schematic of `loaded`'s block under test, on which a look's paths
/// inside it are walked and classified, or of none its fixture's testbench.
pub(crate) fn schematic_of(loaded: &Loaded) -> Option<&Package> {
    loaded.block.schematic.as_option().or_else(|| {
        loaded
            .block
            .dut
            .as_option()
            .and_then(|dut| dut.testbench.as_option())
    })
}

/// Whether a path inside the block under test, `DUT/M1.d`, names a device's
/// terminal or an instance's pin of `schematic`, the block's
/// (`sim_compile_reading::PinsInside`), where a pin's form that it names
/// nothing by is an extracted block's node, a net's; by the path's syntax
/// alone where the block has no schematic.
pub(crate) fn pins_of(schematic: Option<&Package>) -> impl Fn(&str) -> bool + use<> {
    let inside = schematic.map(sim_compile_reading::PinsInside::new);
    move |path: &str| match &inside {
        Some(inside) => inside.names(path),
        None => spec_format::pin_form(path),
    }
}

/// The faults of the walk of the paths of `inside` that `look`'s activities'
/// queries read, strictly, on `schematic`, as the check walks them
/// (`walked`): an activity's pool simulates the schematic-level circuit, so
/// that its tables refuse a body, a diode's other side and a path of the
/// block's own port as its check does, of what the stored entry publishes.
pub fn activities_walked(
    look: &Look,
    inside: &[Inside],
    schematic: &Package,
    pdk: &Pdk,
) -> Vec<Fault> {
    let activities: Vec<Inside> = (inside.iter())
        .filter(|found| {
            look.queries.iter().any(|asked| {
                asked.name == found.query
                    && matches!(asked.source, Some(query::Source::Activity(_)))
            })
        })
        .cloned()
        .collect();
    let captured = |found: &Inside| {
        (look.queries.iter()).any(|asked| asked.name == found.query && asked.keep_bias_point)
    };
    walked(&activities, schematic, pdk, &|_| false, &captured).faults
}

/// The PDK of `loaded`'s block under test.
fn pdk_of(loaded: &Loaded) -> Result<&Pdk, Vec<String>> {
    loaded
        .block
        .pdk
        .as_option()
        .ok_or_else(|| vec!["the block under test names no PDK".to_string()])
}

/// Checks `look`, a look's text, against `bench` and `spec`, its block's,
/// and `block`, what the block's spec check reads of it before its
/// children's forms are spliced into it, where `spliced` says that its pool
/// splices them, its target stating `sources`, its queries of tests reading
/// `pool`, and where it is given each, `round`, the schematic's spec pool's
/// first planning round, of which it holds each test's query's terms and
/// window to the simulations that it plans of its calls, and `own_round`,
/// the look's own pool's on the schematic, of which it holds each query's
/// that simulates alike: each path that the check leaves to the look's
/// tables, as a reader sees it in the look's text; or every diagnostic,
/// each as a reader sees it in its file.
#[allow(clippy::too_many_arguments)]
pub fn check(
    look: Text,
    bench: Text,
    spec: Text,
    block: Block,
    sources: Sources,
    spliced: bool,
    pool: &Pool,
    round: Option<&StageSimulations>,
    own_round: Option<&StageSimulations>,
) -> Result<Vec<String>, Vec<String>> {
    let loaded = loaded(bench, spec, block)?;
    let (read, found) = read_checked(look, bench, spec, &loaded, sources)?;
    let pdk = pdk_of(&loaded)?;
    // Its queries that simulate as its own pool plans them, and what the
    // pool doesn't plan yet.
    let (lowered, mut faults) = Lowered::of(&read, &loaded.bench, look.path);
    // The queries' faults and calls, as the plan's listing and the tables
    // choose them.
    let (selected, chosen_faults) = calls::chosen_calls(
        &read,
        calls::Read::of(&loaded, lowered.own()),
        pdk,
        sources.postlayout,
        pool,
    );
    faults.extend(chosen_faults);
    let schematic = schematic_of(&loaded)
        .ok_or_else(|| vec!["the block under test has no schematic".to_string()])?;
    let pins = pins_of(Some(schematic));
    // A query whose pool reads another netlist than the schematic, of a
    // test or one that simulates, after layout or of a block whose
    // children's forms its pool splices in; never an activity's, nor a
    // query of the bias point, whose capture holds the block's nets by their
    // paths in its schematic alone (`captured`).
    let captured = |found: &Inside| {
        (read.queries.iter()).any(|asked| asked.name == found.query && asked.keep_bias_point)
    };
    let elsewhere = |found: &Inside| {
        (sources.postlayout || spliced)
            && !captured(found)
            && read.queries.iter().any(|asked| {
                asked.name == found.query
                    && !matches!(asked.source, Some(query::Source::Activity(_)))
            })
    };
    let walk = walked(&found.inside, schematic, pdk, &elsewhere, &captured);
    faults.extend(walk.faults);
    // Each query's to the first round of the pool that it reads. The
    // formulas of values, which a window and a column read.
    let formulas =
        Formulas::of(&value_formulas(&read.formulas), look.path).map_err(|why| vec![why])?;
    let window = |query: &_, condition: &_| {
        terms::window(query, condition, &loaded, &formulas, look.path, pdk)
    };
    let context = columns::Context {
        loaded: &loaded,
        formulas: &formulas,
        look_file: look.path,
        pdk,
    };
    let typed = |found: &columns::Columns, condition: &_, complex| {
        let alone = columns::typed_alone(&found.terms, complex);
        columns::Evaluate::evaluate(&context, found, &alone, 0, condition).map(|_| ())
    };
    let rounds = (round.map(round::Round::of), own_round.map(round::Round::of));
    for (given, own) in [(&rounds.0, false), (&rounds.1, true)] {
        if let Some(given) = given {
            faults.extend(round::held(
                &read,
                selected.iter().filter(|asked| asked.own == own),
                given,
                window,
                |asked, call| searches(&loaded.bench, &lowered.bench, &loaded.types, asked, call),
                typed,
                &pins,
            ));
        }
    }
    faults.extend(read_at_each_call(
        &read,
        &selected,
        &context,
        (rounds.0.as_ref(), rounds.1.as_ref()),
    ));
    if faults.is_empty() {
        return Ok(rendered_faults(walk.left, look, bench, spec));
    }
    Err(rendered_faults(faults, look, bench, spec))
}

/// Whether `call` of `asked` is of a type of `types` that searches, whose
/// later stages its first round doesn't show, by its measure's instance: of
/// a test's query, of `bench`, the block's; of a query that simulates, of
/// `own`, the bench as its queries are lowered, with the instances that the
/// look alters or writes whole beside the bench's own. So too where its type
/// isn't found, which the planner refuses.
fn searches(
    bench: &Bench,
    own: &Bench,
    types: &[MeasurementType],
    asked: &calls::Chosen,
    call: &calls::Call,
) -> bool {
    let bench = if asked.own { own } else { bench };
    asked
        .test
        .measures
        .iter()
        .find(|found| found.name == call.measure)
        .and_then(|found| found.instance.as_option())
        .and_then(|instance| {
            bench
                .measurements
                .iter()
                .find(|found| found.name == instance.name)
        })
        .and_then(|instance| {
            types
                .iter()
                .find(|found| found.name == instance.r#type.name)
        })
        .is_none_or(|found| found.search)
}

/// Each fault of `chosen`'s queries, of `look`, whose columns read what a
/// call's condition has no value of, at the condition that it simulated at,
/// as `context` reads it: an axis of the block's own that the test of a
/// test's query, or the conditions of a query that simulates, don't sweep
/// at that call, or a case of a table that it lacks, read itself or through
/// a formula (proposals/done/looks.md, step 13). The format's check types a
/// column of the axes that the test or the query sweeps, and this holds
/// each call that a query exports a plot of to them, once a query, at its
/// first such call. Of a query's `named`, that is a call whose first
/// planning round, of `rounds`, the spec pool's and the look's own, shows a
/// simulation that the names keep: a call that the round doesn't plan, or
/// that it shows none of the names of, which a search's later stage may
/// have, is left to the tables, which read what the names kept (step 10).
pub(crate) fn read_at_each_call(
    look: &Look,
    chosen: &[calls::Chosen],
    context: &dyn columns::Evaluate,
    rounds: (Option<&round::Round>, Option<&round::Round>),
) -> Vec<Fault> {
    let mut faults = Vec::new();
    for asked in chosen {
        if asked.query.columns.is_empty() {
            continue;
        }
        let named: Vec<String> = asked
            .query
            .named
            .iter()
            .map(|found| found.name.clone())
            .collect();
        let round = if asked.own { rounds.1 } else { rounds.0 };
        let found = columns::Columns::of(look, asked.query);
        for call in &asked.calls {
            if !named.is_empty() {
                let keeps =
                    round
                        .and_then(|round| round.of_call(&call.id))
                        .is_some_and(|simulations| {
                            simulations
                                .iter()
                                .any(|(_, name)| round::kept(&named, *name))
                        });
                if !keeps {
                    continue;
                }
            }
            if let Err(why) = context.scalars(&found, &call.simulated) {
                faults.push((
                    At::of(&asked.query.place),
                    format!(
                        "query {}: at call {}, its columns read what has no value at its condition: {why}",
                        asked.query.name, call.id
                    ),
                ));
                break;
            }
        }
    }
    faults
}

/// `bench`, `spec` and `block` loaded and `look` read and checked by the
/// format's check, its target stating `sources`, and its queries that
/// simulate lowered; or every diagnostic of them. A path inside the block
/// isn't walked on the schematic: what reads a pool finds it by the pool's
/// bindings.
fn loaded_look(
    look: Text,
    bench: Text,
    spec: Text,
    block: Block,
    sources: Sources,
) -> Result<(Loaded, Look, Lowered, Vec<Inside>), Vec<String>> {
    let loaded = loaded(bench, spec, block)?;
    let (read, found) = read_checked(look, bench, spec, &loaded, sources)?;
    let (lowered, faults) = Lowered::of(&read, &loaded.bench, look.path);
    if !faults.is_empty() {
        return Err(rendered_faults(faults, look, bench, spec));
    }
    Ok((loaded, read, lowered, found.inside))
}

/// The first planning round of a look's own pool, as `<name>_plan` lists
/// it: its stage's simulations and its index, and the index of the block's
/// spec pool's first round of the same netlist, whose sessions the look's
/// may be.
pub struct OwnRound<'r> {
    pub simulations: &'r StageSimulations,
    pub compiled: &'r Compiled,
    pub checked: &'r Compiled,
}

/// The electromigration pool's first planning round, as `<name>_plan`
/// lists a look's activities' queries of it: what it published of its
/// entries and its stage's simulations.
pub struct ActivityRound<'r> {
    pub entries: &'r ElectromigrationEntries,
    pub simulations: &'r StageSimulations,
}

/// `<name>_plan`'s listing of `look`'s queries, `block` the block under
/// test of the pool that they read: of its test's queries, of `round`, the
/// first planning round of the spec's pool that they read, `pool`, and of
/// its queries that simulate, of `own`, its own pool's, each before layout
/// or after it where `sources.postlayout`, each call with its id and its
/// condition as written and as simulated, and its simulations of the first
/// stage; of its own pool, each session of its first round, by its
/// request's digest, and whether it is in the block's check's first round,
/// by its digest and set of models; and of its activities' queries, of
/// `activities`, the electromigration pool's first round, each call with
/// its id, its condition as written and as simulated and its stored entry,
/// and the entry's simulations; or every diagnostic of the look, as its
/// check gives them of a test that the pool doesn't run, and as the tables
/// give them of an activity's `where`.
#[allow(clippy::too_many_arguments)]
pub fn plan(
    look: Text,
    bench: Text,
    spec: Text,
    block: Block,
    sources: Sources,
    pool: &Pool,
    round: Option<&StageSimulations>,
    own: Option<OwnRound>,
    activities: Option<ActivityRound>,
) -> Result<String, Vec<String>> {
    let (loaded, read, lowered, _) = loaded_look(look, bench, spec, block, sources)?;
    let pdk = pdk_of(&loaded)?;
    let (selected, mut faults) = calls::chosen_calls(
        &read,
        calls::Read::of(&loaded, lowered.own()),
        pdk,
        sources.postlayout,
        pool,
    );
    let chosen_activities = match &activities {
        Some(given) => {
            let (chosen, refused) = activities::chosen_activities(&read, given.entries, pdk);
            faults.extend(refused);
            chosen
        }
        None => Vec::new(),
    };
    if !faults.is_empty() {
        return Err(rendered_faults(faults, look, bench, spec));
    }
    let netlist = if sources.postlayout {
        "extracted"
    } else {
        "schematic"
    };
    let mut listed = String::new();
    if let Some(simulations) = round {
        listed.push_str(&round::listing(
            selected.iter().filter(|asked| !asked.own),
            &round::Round::of(simulations),
            netlist,
        ));
    }
    if let Some(own) = own {
        listed.push_str(&round::listing(
            selected.iter().filter(|asked| asked.own),
            &round::Round::of(own.simulations),
            netlist,
        ));
        listed.push_str(
            &round::sessions(own.simulations, own.compiled, own.checked, netlist)
                .map_err(|why| vec![why])?,
        );
    }
    if let Some(given) = activities {
        listed.push_str(&activities::listing(
            &chosen_activities,
            &round::Round::of(given.simulations),
        ));
    }
    Ok(listed)
}

/// Where a look's tables read a pool, the spec's, the look's own or the
/// electromigration pool: its last plan, each stage's index and
/// simulations, its results' directories by set, and its extractions, none
/// of the electromigration pool's, whose activities no type extracts.
pub struct PoolFiles {
    pub manifest: PathBuf,
    pub compiled: Vec<PathBuf>,
    pub simulations: Vec<PathBuf>,
    pub results: Vec<(String, PathBuf)>,
    pub extracted: Option<PathBuf>,
}

/// Where a look's tables read the electromigration pool: its files, and
/// what its first round published of its entries.
pub struct ElectromigrationFiles {
    pub pool: PoolFiles,
    pub entries: PathBuf,
}

/// Writes the tables of `look`'s queries into `out`: of its test's queries,
/// of the spec's pool at `files`, none of a look that reads no test, of its
/// queries that simulate, of its own pool at `own_files`, none of a look
/// that plans none, each before layout or after it where
/// `sources.postlayout`, and of its activities' queries, of the
/// electromigration pool at `electromigration`, of the schematic-level
/// circuit whatever `sources.postlayout`, none of a look that reads no
/// activity; `block` the block under test of a pool that it reads, which
/// `given` states the label, the PDK and the tests of; or every diagnostic
/// of the look, as its check gives them, and each refusal of a query by its
/// name, an activity's `where` among them.
///
/// # Safety
///
/// No file under the pool's results' directories may be modified or
/// truncated while this runs, as it reads plots through maps of their files
/// (`spec_runner::stages`).
#[allow(clippy::too_many_arguments)]
pub unsafe fn write_tables(
    look: Text,
    bench: Text,
    spec: Text,
    block: Block,
    sources: Sources,
    files: Option<PoolFiles>,
    own_files: Option<PoolFiles>,
    electromigration: Option<ElectromigrationFiles>,
    given: &tables::Given,
    out: &Path,
) -> Result<(), Vec<String>> {
    let (loaded, read, lowered, inside) = loaded_look(look, bench, spec, block, sources)?;
    let pdk = pdk_of(&loaded)?;
    let (selected, mut faults) = calls::chosen_calls(
        &read,
        calls::Read::of(&loaded, lowered.own()),
        pdk,
        sources.postlayout,
        given.pool,
    );
    // Its activities' paths, refused as the check refuses them, whatever the
    // stored entry publishes of them.
    if let Some(schematic) = schematic_of(&loaded) {
        faults.extend(activities_walked(&read, &inside, schematic, pdk));
    }
    // What the electromigration pool published of its entries, which an
    // activity's query's calls are chosen of.
    let entries: Option<ElectromigrationEntries> = match &electromigration {
        Some(found) => Some(decoded(&found.entries).map_err(|why| vec![why])?),
        None => None,
    };
    let chosen_activities = match &entries {
        Some(entries) => {
            let (chosen, refused) = activities::chosen_activities(&read, entries, pdk);
            faults.extend(refused);
            chosen
        }
        None => Vec::new(),
    };
    if !faults.is_empty() {
        return Err(rendered_faults(faults, look, bench, spec));
    }
    let stored = |files: Option<PoolFiles>| -> Result<Option<pool::Stored>, Vec<String>> {
        let Some(files) = files else {
            return Ok(None);
        };
        // SAFETY: this function's own contract, of the pools' results.
        let read = unsafe {
            pool::Stored::read(
                &files.manifest,
                &files.compiled,
                &files.simulations,
                files.results,
                files.extracted.as_deref(),
            )
        };
        read.map(Some).map_err(|why| vec![why])
    };
    let electromigration_stored = match electromigration {
        Some(found) => stored(Some(found.pool))?,
        None => None,
    };
    let pools = tables::Pools {
        spec: stored(files)?,
        own: stored(own_files)?,
        electromigration: electromigration_stored.zip(entries.as_ref()),
        lowered: &lowered.spec,
        own_bench: &lowered.bench,
    };
    tables::tables(
        &read,
        &loaded,
        &selected,
        &chosen_activities,
        &pools,
        given,
        out,
    )
    .map_err(|faults| rendered_faults(faults, look, bench, spec))
}

/// The message of the file `path`, decoded.
fn decoded<M: buffa::Message>(path: &Path) -> Result<M, String> {
    let bytes = std::fs::read(path).map_err(|error| format!("{}: {error}", path.display()))?;
    build_decode::decode(&bytes).map_err(|error| format!("{}: {error}", path.display()))
}

/// Each fault of `look`'s queries of a test: a test that `pool`, which they
/// read, doesn't run (`left_out`), whatever their `where`; and of a
/// `where`, against `spec`'s tests' conditions as the runner resolves them
/// on `pdk`, each test's expanded through the spec's formulas, `formulas`,
/// of `spec_file`, and of those the ones that its pool runs, after layout
/// where `extracted`, a subset where the test's `after_layout` narrows them
/// (`effective_test`, whose indices into the full list a call's id keeps):
/// an axis that where names and the test's conditions don't state, or a
/// condition of a branch of where's, a product that its sum adds
/// (`branches`), that agrees with no call that the pool runs on the axes
/// that the branch names, as each branch chooses by its own axes alone:
/// `corners("ss") + temperatures(125)` chooses each call at ss and each at
/// 125 degC. A where is matched against the test's own conditions, as the
/// spec writes them, and not against what a call simulated at, which an
/// instance's `at` changes.
pub fn chosen(
    look: &Look,
    spec: &Spec,
    formulas: &Formulas,
    spec_file: &str,
    pdk: &Pdk,
    extracted: bool,
    pool: &Pool,
) -> Vec<Fault> {
    selected(look, spec, formulas, spec_file, pdk, extracted, pool).faults
}

/// What `look`'s queries of tests choose: every fault that `chosen` gives,
/// and of each query of a test that has none, the conditions of the calls
/// that it exports, so that what refuses a `where` and what chooses by it
/// are one (calls.rs builds each call of them).
#[derive(Clone, Debug, Default)]
pub struct Selected {
    pub faults: Vec<Fault>,
    /// Of each query of a test that has no fault, by its name, each
    /// condition of its test that the pool runs and that its `where`
    /// chooses, every one without a `where`: its place in the test's full
    /// list, which a call's id counts, and the condition as the spec writes
    /// it, in the order that the pool runs them.
    pub conditions: HashMap<String, Vec<(usize, Condition)>>,
}

/// What `look`'s queries of tests choose (`Selected`), as `chosen` holds
/// them, of `spec`'s tests, through its `formulas` of `spec_file`, on
/// `pdk`, after layout where `extracted`, of the tests that `pool` runs: a
/// call of a query of a `where` is chosen where its condition agrees with a
/// condition of a branch of the where on the axes that the branch names.
pub fn selected(
    look: &Look,
    spec: &Spec,
    formulas: &Formulas,
    spec_file: &str,
    pdk: &Pdk,
    extracted: bool,
    pool: &Pool,
) -> Selected {
    let (own, _) = Formulas::new(&look.formulas);
    let mut faults = Vec::new();
    let mut conditions = HashMap::new();
    let asks_tests = look
        .queries
        .iter()
        .any(|asked| matches!(asked.source, Some(query::Source::Test(_))));
    // What the pool leaves out, of a look that reads a test alone, as the
    // runner refuses a selection that it can't run whatever its looks.
    let left = if asks_tests {
        match left_out(spec, pool) {
            Ok(left) => left,
            Err(why) => {
                return Selected {
                    faults: vec![(None, why)],
                    conditions,
                };
            }
        }
    } else {
        HashMap::new()
    };
    for asked in &look.queries {
        let Some(query::Source::Test(named)) = &asked.source else {
            continue;
        };
        // A test that the spec lacks the format's check refuses.
        let Some(test) = spec.tests.iter().find(|found| found.name == named.name) else {
            continue;
        };
        if let Some(why) = left.get(&test.name) {
            faults.push((
                At::of(&named.place),
                format!("query {} reads test {}, {why}", asked.name, test.name),
            ));
            continue;
        }
        let calls = formulas
            .expanded(&test.conditions, &test.added, spec_file)
            .and_then(|expanded| {
                let effective = effective_test(test, formulas, spec_file, pdk, extracted)?;
                Ok((TestAxes::of(&expanded), effective))
            });
        let (stated, effective) = match calls {
            Ok(found) => found,
            Err(why) => {
                faults.push((None, why));
                continue;
            }
        };
        let run: Vec<(usize, &Condition)> = effective
            .run_indices
            .iter()
            .map(|&index| (index, &effective.full_conditions[index]))
            .collect();
        let Some(written) = asked.r#where.as_option() else {
            conditions.insert(
                asked.name.clone(),
                run.iter()
                    .map(|(index, condition)| (*index, (*condition).clone()))
                    .collect(),
            );
            continue;
        };
        let place = written.axes.first().and_then(|axis| At::of(&axis.place));
        // A where that doesn't expand the format's check refuses.
        let Ok(expanded) = own.conditions(&written.axes, &written.added) else {
            continue;
        };
        let named_axes = TestAxes::of(&expanded);
        let stated_axes: Vec<&String> = stated.axes.iter().chain(&stated.partial).collect();
        let missing: Vec<&String> = named_axes
            .axes
            .iter()
            .chain(&named_axes.partial)
            .filter(|axis| !stated_axes.contains(axis))
            .collect();
        if !missing.is_empty() {
            let states = if stated_axes.is_empty() {
                "they state none, and it runs at one condition, the nominal one, which no where matches".to_string()
            } else {
                format!("they state {}", listed(&stated_axes))
            };
            faults.push((
                place,
                format!(
                    "query {}'s where chooses by {}, which test {}'s conditions don't state, as where is matched against them: {states}",
                    asked.name,
                    listed(&missing),
                    test.name
                ),
            ));
            continue;
        }
        // Whether each condition that the pool runs is chosen, by a branch.
        let mut chosen_run = vec![false; run.len()];
        let mut messages: Vec<String> = Vec::new();
        for branch in branches(&expanded) {
            // Each branch resolved alone, as the runner resolves it, and
            // matched on the axes that it names alone.
            let branch = Expanded::product(&branch);
            let named = TestAxes::of(&branch);
            let choices = match resolve(&branch, pdk) {
                Ok(choices) => choices,
                Err(why) => {
                    messages.push(why);
                    break;
                }
            };
            for choice in &choices {
                let mut matched = false;
                for (at, (_, call)) in run.iter().enumerate() {
                    if agrees(call, choice, &named) {
                        chosen_run[at] = true;
                        matched = true;
                    }
                }
                if matched {
                    continue;
                }
                let before = effective
                    .full_conditions
                    .iter()
                    .any(|call| agrees(call, choice, &named));
                let message = if before {
                    let mut ran: Vec<String> = Vec::new();
                    for (_, call) in &run {
                        let call = shown(call, &named);
                        if !ran.contains(&call) {
                            ran.push(call);
                        }
                    }
                    format!(
                        "query {}'s where chooses {}, at which test {} runs no call after layout: its after_layout narrows its conditions there, to {}",
                        asked.name,
                        shown(choice, &named),
                        test.name,
                        listed(&ran)
                    )
                } else {
                    format!(
                        "query {}'s where chooses {}, at which test {} has no call: a condition of where's that matches no call is refused, so that a look can't come back empty by a misspelling",
                        asked.name,
                        shown(choice, &named),
                        test.name
                    )
                };
                if !messages.contains(&message) {
                    messages.push(message);
                }
            }
        }
        if messages.is_empty() {
            conditions.insert(
                asked.name.clone(),
                run.iter()
                    .zip(&chosen_run)
                    .filter(|(_, chosen)| **chosen)
                    .map(|((index, condition), _)| (*index, (*condition).clone()))
                    .collect(),
            );
        }
        faults.extend(messages.into_iter().map(|message| (place, message)));
    }
    Selected { faults, conditions }
}

/// The branches of `expanded`, a where's conditions: each product of the
/// sum that it is, in their order, a factor that is a sum of its own, a
/// formula that adds products, distributed over the product's other
/// factors, so that each branch is a product of axes alone, which name the
/// axes that it chooses by. `temperatures(-40) * either`, where `either =
/// corners("ss") + corners("tt")`, is two branches, `temperatures(-40) *
/// corners("ss")` and `temperatures(-40) * corners("tt")`, whose conditions
/// are where's, each branch's in the order that the runner resolves them.
fn branches(expanded: &Expanded) -> Vec<Vec<Axis>> {
    let mut found = Vec::new();
    for product in &expanded.products {
        let mut partial: Vec<Vec<Axis>> = vec![Vec::new()];
        for factor in product {
            let options = match factor {
                Factor::Axis(axis) => vec![vec![axis.clone()]],
                Factor::Sum(sum) => branches(sum),
            };
            partial = partial
                .iter()
                .flat_map(|before| {
                    options.iter().map(move |option| {
                        let mut after = before.clone();
                        after.extend(option.iter().cloned());
                        after
                    })
                })
                .collect();
        }
        found.extend(partial);
    }
    found
}

/// Of `spec`'s tests, by name, why `pool` runs none of each that it leaves
/// out, as a fault of a query of it ends: one that its tests don't name;
/// one that measures a simulation that its unsimulated leaves out; one that
/// needs the drawn layout, which a pool before layout leaves to the block's
/// check after layout, of a block with a layout (`spec_runner::plan::checked`,
/// on the tests that the pool's tests name, as the runner selects them); or
/// why the runner refuses the pool's selection.
fn left_out(spec: &Spec, pool: &Pool) -> Result<HashMap<String, String>, String> {
    let known: Vec<String> = spec
        .tests
        .iter()
        .map(|test| format!("test_{}", test.name))
        .collect();
    let unknown: Vec<&str> = pool
        .tests
        .iter()
        .filter(|name| !known.contains(name))
        .map(String::as_str)
        .collect();
    if !unknown.is_empty() {
        return Err(format!(
            "the block's pool names tests that its spec lacks, {}: its tests are {}",
            unknown.join(", "),
            known.join(", ")
        ));
    }
    let named = |name: &str| pool.tests.is_empty() || pool.tests.contains(&format!("test_{name}"));
    let mut selected = spec.clone();
    selected.tests.retain(|test| named(&test.name));
    let tests = checked(&selected, &pool.unsimulated, pool.defers_layout)?;
    let planned: Vec<&str> = selected
        .tests
        .iter()
        .map(|test| test.name.as_str())
        .collect();
    let mut left = HashMap::new();
    for test in &spec.tests {
        let name = test.name.as_str();
        let why = if !named(name) {
            format!(
                "which the block's pool doesn't plan: its target's tests name {} alone",
                listed(&planned)
            )
        } else if let Some((_, why)) = tests
            .left_to_layout
            .iter()
            .find(|(found, _)| found.name == name)
        {
            if pool.layout {
                format!(
                    "which the block's pool before layout leaves to its check after layout, as {why}: read it after layout, with postlayout = True"
                )
            } else {
                format!("which no check of the block runs, as {why}, and it has no layout to draw")
            }
        } else if !tests.run.iter().any(|found| found.name == name) {
            let mut kinds: Vec<&str> = test
                .measures
                .iter()
                .filter_map(|found| match found.population {
                    Some(measure::Population::MonteCarlo(_)) => Some("monte_carlo"),
                    Some(measure::Population::Gradients(_)) => Some("gradients"),
                    None => None,
                })
                .filter(|kind| pool.unsimulated.iter().any(|left| left == kind))
                .collect();
            kinds.sort_unstable();
            kinds.dedup();
            format!(
                "which the block's checks don't run, as it measures {}, which the block's unsimulated leaves out",
                listed(&kinds)
            )
        } else {
            continue;
        };
        left.insert(test.name.clone(), why);
    }
    Ok(left)
}

/// Whether `call`, a test's condition, agrees with `choice`, a condition of
/// a `where`'s, on every axis that the where names, `named`: the
/// condition's own, and each name that an axis of the block's own assigns,
/// a value of one dimension in either's unit.
fn agrees(call: &Condition, choice: &Condition, named: &TestAxes) -> bool {
    let own = named.axes.iter().all(|axis| match axis.as_str() {
        "corner" => call.corner == choice.corner,
        "passive_corner" => call.passive_corner == choice.passive_corner,
        "temperature" => call.temperature_c == choice.temperature_c,
        "supply" => call.supply_scale == choice.supply_scale,
        _ => true,
    });
    own && named.assigned.keys().all(|name| {
        let value = |condition: &Condition| {
            condition
                .values
                .iter()
                .find(|(found, _, _)| found == name)
                .map(|(_, value, unit)| (*value, unit.clone()))
        };
        match (value(call), value(choice)) {
            (Some((a, a_unit)), Some((b, b_unit))) => same(a, &a_unit, b, &b_unit),
            _ => false,
        }
    })
}

/// Whether `a` in `a_unit` and `b` in `b_unit` are one value: of one unit,
/// equal, else equal as `b` converts to `a`'s unit, to a double's rounding.
fn same(a: f64, a_unit: &str, b: f64, b_unit: &str) -> bool {
    if a_unit == b_unit {
        return a == b;
    }
    quantity::convert(b, b_unit, a_unit)
        .is_ok_and(|converted| (converted - a).abs() <= 1e-12 * a.abs().max(converted.abs()))
}

/// `choice` on the axes that `named` names, as a message says it.
fn shown(choice: &Condition, named: &TestAxes) -> String {
    let mut parts = Vec::new();
    for axis in &named.axes {
        match axis.as_str() {
            "corner" => parts.push(format!("corner {}", choice.corner)),
            "passive_corner" => parts.push(format!("passive corner {}", choice.passive_corner)),
            "temperature" => parts.push(format!("{} degC", choice.temperature_c)),
            "supply" => parts.push(format!("supply {} of the nominal", choice.supply_scale)),
            _ => {}
        }
    }
    for name in named.assigned.keys() {
        if let Some((_, value, unit)) = choice.values.iter().find(|(found, _, _)| found == name) {
            parts.push(format!("{name} {value} {unit}"));
        }
    }
    parts.join(", ")
}

/// `items` joined for a message: "a", "a and b", "a, b and c".
fn listed<S: AsRef<str>>(items: &[S]) -> String {
    match items {
        [] => "none".to_string(),
        [one] => one.as_ref().to_string(),
        [rest @ .., last] => format!(
            "{} and {}",
            rest.iter()
                .map(AsRef::as_ref)
                .collect::<Vec<_>>()
                .join(", "),
            last.as_ref()
        ),
    }
}

/// The paths inside the block that a look's columns read, walked: those
/// that the schematic refuses, and those that it lacks and the check leaves
/// to the look's tables.
#[derive(Debug, Default)]
pub struct Walked {
    pub faults: Vec<Fault>,
    pub left: Vec<Fault>,
}

/// `inside`, the paths inside the block that a look's columns read, walked
/// on `schematic`, the block's source schematic: a net's voltage, of a net
/// inside the block, which the walk of a probe's path finds; the voltage at
/// a device's terminal or an instance's pin that the schematic names, of a
/// pin's form, which the reading's walk reads, of `pdk`'s diodes' sides, and
/// refuses of a body or a diode's other side (proposals/names_and_terminals.md,
/// "In a look"); and a device's terminal's current, of a device by its path
/// and a terminal of it. A net's path that the schematic lacks, or a pin's
/// form that it names no terminal or pin by, an extracted block's node of
/// that name, of a query whose pool reads another netlist, which `elsewhere`
/// says, is left to the look's tables, which read that netlist; any other
/// that it lacks is refused, and of a query of the bias point, which
/// `captured` says, whose capture holds the block's nets by their paths in
/// the schematic, an extracted block's flat node is refused naming its
/// nested path where the schematic names one (`nested_spellings`).
pub fn walked(
    inside: &[Inside],
    schematic: &Package,
    pdk: &Pdk,
    elsewhere: &dyn Fn(&Inside) -> bool,
    captured: &dyn Fn(&Inside) -> bool,
) -> Walked {
    let mut found_walked = Walked::default();
    for found in inside {
        // The reading's refusal of a pin's form, which a voltage's that the
        // schematic lacks is told in where none is left to the tables.
        let mut unread = None;
        let walk = if found.word == VOLTAGE {
            let placed = placed(schematic, &found.element);
            let path = format!("{}/{}", found.element, found.path);
            let reading = sim_compile_reading::reading_with(
                &placed,
                |_| None,
                &path,
                |cell| sim_compile_reading::diode_side(pdk, cell),
            );
            if sim_compile_reading::names_pin(&placed, |_| None, &path) {
                if let Err(why) = reading {
                    found_walked
                        .faults
                        .push((found.at, format!("{} is refused: {why}", found.term)));
                }
                continue;
            }
            if PinForm::split(Reference::split(&path).leaf).is_some() {
                unread = reading.err();
            }
            sim_names::probed(&placed, &path).map(|_| ())
        } else {
            terminal(schematic, &found.path)
        };
        let Err(why) = walk else {
            continue;
        };
        if found.word == VOLTAGE && elsewhere(found) {
            found_walked.left.push((
                found.at,
                format!(
                    "{} of query {} isn't of the block's schematic, and is left to the look's tables, which read the netlist that its pool simulates: {why}",
                    found.term, found.query
                ),
            ));
        } else {
            // Of a query of the bias point, an extracted block's flat node
            // whose nested path the schematic names, which its capture holds
            // by that path.
            let nested = (found.word == VOLTAGE && captured(found))
                .then(|| {
                    let placed = placed(schematic, &found.element);
                    nested_spellings(&format!("{}/{}", found.element, found.path))
                        .into_iter()
                        .find(|nested| sim_names::probed(&placed, &nested.join("/")).is_ok())
                })
                .flatten();
            found_walked.faults.push((
                found.at,
                format!(
                    "{} names nothing of the block's schematic: {}{}",
                    found.term,
                    unread.unwrap_or(why),
                    nested.map_or(String::new(), |nested| format!(
                        "; {}",
                        capture_hint(&nested)
                    ))
                ),
            ));
        }
    }
    found_walked
}

/// The nested spellings of `path`, a path inside the block whose leaf is an
/// extracted block's flat node, `DUT/XX1.mid`: its leaf read as instances'
/// cards, each `X` and an instance's name, then a net, joined by the deck's
/// hierarchy, as an extracted netlist names a node of a net inside a placed
/// block, `["DUT", "X1", "mid"]`, the path by which the compile program binds
/// a captured net (bindings.rs, `part_nets`). Each split of the cards from the
/// net, as a net's name may hold a dot, the most instances first; none of a
/// leaf of no instance's card.
pub(crate) fn nested_spellings(path: &str) -> Vec<Vec<String>> {
    let Some((instances, leaf)) = path.rsplit_once('/') else {
        return Vec::new();
    };
    let pieces: Vec<&str> = leaf.split(sim_vectors::HIERARCHY).collect();
    let mut found = Vec::new();
    for cards in (1..pieces.len()).rev() {
        let names: Option<Vec<&str>> = (pieces[..cards].iter())
            .map(|card| {
                card.strip_prefix(sim_vectors::INSTANCE_CARD)
                    .filter(|name| !name.is_empty())
            })
            .collect();
        let Some(names) = names else {
            continue;
        };
        let mut nested: Vec<String> = instances.split('/').map(str::to_string).collect();
        nested.extend(names.into_iter().map(str::to_string));
        nested.push(pieces[cards..].join(&sim_vectors::HIERARCHY.to_string()));
        found.push(nested);
    }
    found
}

/// Why a query of the bias point reads a net by `nested`, its path in the
/// block's schematic, and not by an extracted block's flat node: the words
/// that the look's check and its tables both give.
pub(crate) fn capture_hint(nested: &[String]) -> String {
    let path = nested.join("/");
    format!(
        "a query of the bias point reads its capture, which holds the block's nets by their paths in its schematic, after layout too, and this one as {path}: write v(\"{path}\")"
    )
}

/// `schematic`, a block's, placed as `element` in a testbench of it alone,
/// so that a path inside it walks as a probe's does inside a fixture's block
/// under test: each of its ports on a net of the testbench of the port's
/// name, and its ground's ports the testbench's ground, so that the
/// reading's walk carries a terminal on a port's net up to the testbench.
fn placed(schematic: &Package, element: &str) -> Package {
    let mut placed = schematic.clone();
    let mut name = "look".to_string();
    while placed.modules.iter().any(|found| found.name == name) {
        name.push('_');
    }
    let ports: &[circuit_rust_proto::ledare::Port] = schematic
        .modules
        .iter()
        .find(|found| found.name == schematic.top)
        .map_or(&[], |top| &top.ports);
    placed.modules.push(Module {
        name: name.clone(),
        ports: ports
            .iter()
            .filter(|found| {
                found.role.as_known() == Some(circuit_rust_proto::ledare::port::Role::GROUND)
            })
            .cloned()
            .collect(),
        body: Some(module::Body::Netlist(Box::new(
            circuit_rust_proto::ledare::Netlist {
                nets: ports.iter().map(|found| found.name.clone()).collect(),
                instances: vec![circuit_rust_proto::ledare::Instance {
                    name: element.to_string(),
                    module: schematic.top.clone(),
                    connections: ports
                        .iter()
                        .map(|found| circuit_rust_proto::ledare::Connection {
                            port: found.name.clone(),
                            net: found.name.clone(),
                            ..Default::default()
                        })
                        .collect(),
                    ..Default::default()
                }],
                ..Default::default()
            },
        ))),
        ..Default::default()
    });
    placed.top = name;
    placed
}

/// That `path`, of a device's terminal inside `schematic`'s top module,
/// `X1/M1.d`, names one: each instance before its last part, its last a
/// device of the module that they reach and, after the last dot, a terminal
/// of it, as a pin is written.
fn terminal(schematic: &Package, path: &str) -> Result<(), String> {
    let modules: HashMap<&str, &Module> = schematic
        .modules
        .iter()
        .map(|found| (found.name.as_str(), found))
        .collect();
    let mut module = *modules
        .get(schematic.top.as_str())
        .ok_or_else(|| format!("the schematic has no top module {}", schematic.top))?;
    let parts: Vec<&str> = path.split('/').collect();
    let (last, instances) = parts.split_last().ok_or("the path is empty")?;
    let netlist = |module: &Module| match &module.body {
        Some(module::Body::Netlist(netlist)) => Ok((**netlist).clone()),
        _ => Err(format!("{} has no netlist to walk", module.name)),
    };
    for part in instances {
        let found = netlist(module)?;
        let instance = found
            .instances
            .iter()
            .find(|instance| instance.name == *part)
            .ok_or_else(|| format!("{} has no instance {part}", module.name))?;
        module = *modules
            .get(instance.module.as_str())
            .ok_or_else(|| format!("the schematic has no module {}", instance.module))?;
    }
    let (device, pin) = last
        .rsplit_once('.')
        .ok_or_else(|| format!("{last} names no terminal, as M1.d"))?;
    let found = netlist(module)?;
    let Some(placed) = found.devices.iter().find(|found| found.name == device) else {
        let devices: Vec<&str> = found.devices.iter().map(|d| d.name.as_str()).collect();
        return Err(format!(
            "{} has no device {device}: its devices are {}",
            module.name,
            listed(&devices)
        ));
    };
    let terminals = circuit::devices::terminals(placed).map_err(|error| error.0)?;
    if !terminals.iter().any(|(name, _)| *name == pin) {
        let names: Vec<&str> = terminals.iter().map(|(name, _)| *name).collect();
        return Err(format!(
            "{device} has no terminal {pin}: its terminals are {}",
            listed(&names)
        ));
    }
    Ok(())
}
