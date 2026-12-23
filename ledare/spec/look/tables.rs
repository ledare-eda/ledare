// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! A look's tables of its test's queries (proposals/done/looks.md, step 4; "The
//! tables"), of its queries that simulate, of its own pool (step 8), and of
//! its activities' queries, of the block's electromigration pool (step 7,
//! activity_rows.rs): a directory of Arrow IPC files, the metadata of each,
//! `calls.arrow`, `figures.arrow`, `plots.arrow` and each plot's table,
//! `plots/<n>.arrow`, stating the block and the PDK, a plot's table through
//! the keys that `waveforms_write` adds to a plot's schema (step 12), with
//! the mark of a plot that is cut short, as its stored plot's
//! (`waveforms_write::FAILED_KEY`).
//!
//! - `calls.arrow`, a row for each call that a query exports, keyed by the
//!   query and the call's id, `<test>/<index>/<measure>/<sample>`, or of a
//!   query that simulates `<query>/<index>/<measure>/<sample>`, as its pool
//!   plans it (`spec_lowered`), or of an activity's `<activity>/<index>`:
//!   its pool, `spec`, the look's own, `look`, or `electromigration`, and
//!   its netlist, its test, none but of a test's query, its measure, none of
//!   an activity's, its activity, none but of an activity's, its condition
//!   as the spec, the query or the use writes it and as its pool simulated
//!   it, its seed, and its status, `measured`, `refused`, or, where its
//!   session records an analysis of a simulation of it as failed, `aborted`
//!   or `failed after` (proposals/done/looks.md, step 11), with the error's
//!   words, of a failure the log's tail, and of `failed after` the plot of
//!   the abort that it followed;
//! - `figures.arrow`, a row for each field of each measured call's result,
//!   as `spec_fields` walks it: its path as a spec writes it, its
//!   kind, its value, a quantity's number and unit, a number, a boolean as
//!   0 or 1, or a string's text, none where its type left it unset;
//! - `plots.arrow`, a row for each plot of each call, keyed by the call, its
//!   stage, its simulation's place among the call's simulations of that
//!   stage, its analysis's place among the simulation's and its role, as a
//!   noise analysis writes two plots, its spectrum, `noise`, and its totals,
//!   `noise_totals`, and a simulation that breaks a loop two of its AC
//!   analysis, its series run's, `ac`, and its shunt run's, `shunt`, each
//!   with what became of it (step 11): the name that its simulation's type
//!   gave it, none where it gave none (proposals/done/looks.md, step 10), its
//!   seed, its session's digest, its rows, what became of its analysis,
//!   `completed`, `aborted` or `failed after` (step 11), and its file,
//!   which a noise analysis's plots and the plots of a query without
//!   columns don't have; and of a capture, whether its operating point was
//!   found, `solved`, 1 or 0, none of an analysis's plot;
//! - `plots/<n>.arrow`, a query's columns of one stored plot within its
//!   window, in the format of a simulated plot (`waveforms_write`): the
//!   plot's axis, of a transient, an AC analysis and a DC sweep, then each
//!   column, as float64 in its unit, a bare term's its vector as the plot
//!   stores it, of its kind, and a computed one's its rows as the
//!   evaluator's row walk gives them, of kind `computed` (columns.rs;
//!   proposals/done/looks.md, step 13); of an AC plot, which is complex, each
//!   column as its two parts, a real one's imaginary part 0, as the
//!   frequency's is; calls of one query that read one stored plot in one
//!   range of rows name one file;
//! - `devices.arrow`, a row for each quantity of each device that each
//!   capture of a query of the bias point lists (bias.rs), none of a look
//!   without one (proposals/done/looks.md, step 6).
//!
//! A query's `wiring_ablation(...)` adds two columns to `calls.arrow`, its
//! case and the capacitance that the case takes out, and a text of each of its
//! figures, for a reader (ablation_tables.rs).
//!
//! A query of the bias point, `keep_bias_point = True`, reads the operating
//! point that each of its calls' simulations keeps, its capture, in place of
//! their analyses' plots: a plot of one row with no axis, of role `capture`
//! (bias.rs).
//!
//! A query's `named` keeps the plots, or the captures, of the simulations
//! that their types named so, of every stage, and chooses nothing else: a
//! call keeps its row of `calls.arrow` and its figures whatever it keeps of
//! its plots. A name that no simulation of the query's calls has, in any
//! stage, is refused by the query's name, as the look's check can't refuse
//! one that only a search's later stage might have.
//!
//! No row is thinned. A window keeps the solver's rows from the last at or
//! before its start to the first at or after its stop, of a transient's
//! time or an AC analysis's frequency; a plot of neither is exported whole.
//! Of a plot that is cut short, of an analysis that failed, a table holds
//! the rows that were stored within the window, none where the abort came
//! before its start, and none where ngspice wrote none (a walk of the
//! simulation's analyses, `stages::walk`, which goes on past each).
//! What the look's check can't prove it holds here, each by the query's
//! name: a term that a call's simulation doesn't save, a window of another
//! axis than a call's plot's or outside what the plot stored, columns of
//! calls that run noise alone, and a call that the pool didn't plan. A
//! query of a test that the pool doesn't run the look's check refuses
//! before (`crate::chosen`), given the same selection of the spec's tests.

use std::collections::{BTreeMap, HashMap};
use std::fs::File;
use std::path::{Path, PathBuf};

use entries_rust_proto::ledare::ElectromigrationEntries;
use entries_rust_proto::ledare::electromigration_entries::Stored as Entry;
use pdk_rust_proto::ledare::Pdk;
use preparation_rust_proto::ledare::spec::Simulated as History;
use spec_fields::leaves;
use spec_fixtures::conditions::Condition;
use spec_fixtures::load::Loaded;
use spec_format::columns::value_formulas;
use spec_format::model::{Bench, Look, Spec};
use spec_format::{At, Formulas};
use spec_runner::figures::{ExpectedResults, decode_result};
use spec_runner::results::{Failed, Fate, Opened};
use spec_runner::stages::{self, Labels, Outcome, Session, Simulated, role};
use spec_wiring_cases::Case;
use waveforms_read::{Series, Values as Vectors, Waveforms};
use waveforms_table::{Column, Table, Values, write_table};
use waveforms_write::{FAILED_KEY, Plot, Vector, write_columns_with};

use crate::Fault;
use crate::activities::{ActivityCall, ChosenActivity, Published, published, unpublished};
use crate::calls::{Call, Chosen, gradient};
use crate::columns::{COMPUTED_KIND, Columns, Context, Evaluate, given, typed_alone};
use crate::pool::Stored;
use crate::round::{kept, refused_names};
use crate::terms::{Labelled, Term, Window, labels_of, unmetered, unsaved, window};
use bias::DeviceRow;
use quantity::evaluator::rows::{Given as Read, Series as Evaluated};

/// A field's metadata key of its unit, as a plot's.
const UNIT: &str = "ledare.waveforms.unit";

/// What the tables say of their pool beside what it holds.
pub struct Given<'a> {
    /// The block's label and the PDK, which the metadata of `calls.arrow`,
    /// `figures.arrow` and `plots.arrow` states.
    pub block: &'a str,
    pub pdk: &'a str,
    /// Whether the pool is of the extracted netlist.
    pub extracted: bool,
    /// The tests that the pool runs, as its target gives the runner them,
    /// which the look's check holds its queries of tests to.
    pub pool: &'a crate::Pool,
    /// The look's file, as an error names it.
    pub look_file: &'a str,
}

/// A row of `calls.arrow`: a test's call, of the spec's pool, a call of a
/// query that simulates, of the look's own, or an activity's, of the
/// electromigration pool.
struct CallRow<'c> {
    query: String,
    id: &'c str,
    /// Its pool: `spec`, `look` or `electromigration`.
    pool: &'static str,
    /// Its netlist: `schematic` or `extracted`; an activity's the one that the
    /// electromigration pool simulates, of a block with a layout the extraction.
    netlist: &'static str,
    /// Its test, of a test's query alone.
    test: Option<&'c str>,
    /// Its measure, by its label; none of an activity's.
    measure: Option<&'c str>,
    /// Its activity, of an activity's query alone.
    activity: Option<&'c str>,
    /// Its condition's place: in the test's full list, among the query's
    /// conditions, or among the activity's in the pool.
    index: usize,
    /// Its place in its measure's population; none of an activity's.
    sample: Option<usize>,
    written: &'c Condition,
    simulated: &'c Condition,
    seed: Option<u32>,
    /// Its case, of a wiring ablation's alone.
    case: Option<&'c Case>,
    error: Option<String>,
    /// Where its session records an analysis of one of its simulations as
    /// failed, what failed, which its status is.
    failed: Option<CallFailure>,
}

/// What failed of a call: whether an analysis of its simulations aborted,
/// or its analyses only followed an abort in the same reading of the
/// circuit; ngspice's words of the abort, the tail of the log, and of one
/// that followed, the abort's plot, `<session>/<file>`, which may be
/// another call's or another test's (proposals/done/looks.md, "The tables").
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct CallFailure {
    pub aborted: bool,
    pub words: String,
    pub log: String,
    pub abort: Option<String>,
}

impl CallFailure {
    /// Of `failed`, an analysis of a simulation of the call in the session
    /// `session`.
    fn of(failed: &Failed, session: &str) -> CallFailure {
        let (aborted, abort) = match &failed.fate {
            Fate::Aborted => (true, None),
            Fate::After { abort } => (false, abort.first().map(|file| format!("{session}/{file}"))),
        };
        CallFailure {
            aborted,
            words: failed.words.clone(),
            log: failed.log.clone(),
            abort,
        }
    }

    /// Its status in `calls.arrow`.
    fn status(&self) -> &'static str {
        if self.aborted { ABORTED } else { FAILED_AFTER }
    }
}

/// What became of an analysis, as `plots.arrow` and `calls.arrow` say it.
const COMPLETED: &str = "completed";
const ABORTED: &str = "aborted";
const FAILED_AFTER: &str = "failed after";

/// What became of an analysis of `outcome`, as `plots.arrow` says it.
fn outcome_of(outcome: Outcome) -> &'static str {
    match outcome {
        Outcome::Completed => COMPLETED,
        Outcome::Failed(Failed {
            fate: Fate::Aborted,
            ..
        }) => ABORTED,
        Outcome::Failed(_) => FAILED_AFTER,
    }
}

/// What failed of a call whose simulations are those of each stage of
/// `history`, in `stored`'s stages: of the first analysis that a session
/// records as failed (`stages::failure`), an abort before an analysis that
/// followed one (`stages::worse`), as a call of several simulations is
/// aborted where any of them is; none where each completed. Of the data or
/// the machine, why its stages or sessions can't be read.
pub(crate) fn call_failure(
    stored: &Stored,
    history: &[History],
) -> Result<Option<CallFailure>, String> {
    let mut failed: Option<Failed> = None;
    let mut found = None;
    for entry in history {
        for simulated in stored
            .stages
            .each(entry.stage, &entry.simulations)
            .map_err(|why| why.to_string())?
        {
            let session = stored
                .stages
                .session(simulated.member, false)
                .map_err(|why| why.to_string())?;
            if let Some(failure) = stages::failure(&simulated, &session) {
                let chosen = stages::worse(failed.clone(), failure);
                if chosen != failed {
                    found = Some(CallFailure::of(failure, session.name()));
                    failed = chosen;
                }
            }
        }
    }
    Ok(found)
}

impl<'c> CallRow<'c> {
    /// The row of `call`, of `query`, of the look's own pool where `own`,
    /// else of the spec's, of the extracted netlist where `extracted`;
    /// `refused` with `error`'s words where it has one.
    fn of_call(
        query: &str,
        call: &'c Call,
        own: bool,
        extracted: bool,
        error: Option<String>,
    ) -> CallRow<'c> {
        CallRow {
            query: query.to_string(),
            id: &call.id,
            pool: if own { "look" } else { "spec" },
            netlist: if extracted { "extracted" } else { "schematic" },
            // A query that simulates reads no test of the spec's.
            test: (!own).then_some(call.test.as_str()),
            measure: Some(&call.measure),
            activity: None,
            index: call.index,
            sample: Some(call.sample),
            written: &call.written,
            simulated: &call.simulated,
            seed: call.seed,
            case: None,
            error,
            failed: None,
        }
    }

    /// The row of `call`, an activity's, of `query`, of the extracted netlist
    /// where `extracted`.
    fn of_activity(query: &str, call: &'c ActivityCall, extracted: bool) -> CallRow<'c> {
        CallRow {
            query: query.to_string(),
            id: &call.id,
            pool: "electromigration",
            netlist: if extracted { "extracted" } else { "schematic" },
            test: None,
            measure: None,
            activity: Some(&call.activity),
            index: call.index,
            sample: None,
            written: &call.written,
            simulated: &call.simulated,
            seed: None,
            case: None,
            error: None,
            failed: None,
        }
    }

    /// Its status: of what failed of it, `aborted` or `failed after`; else
    /// `refused` where its extraction was, and `measured`.
    fn status(&self) -> &'static str {
        match (&self.failed, &self.error) {
            (Some(failed), _) => failed.status(),
            (None, Some(_)) => "refused",
            (None, None) => "measured",
        }
    }

    /// Its error's words: of what failed of it, ngspice's; else its
    /// extraction's refusal.
    fn error(&self) -> Option<String> {
        match &self.failed {
            Some(failed) => Some(failed.words.clone()),
            None => self.error.clone(),
        }
    }
}

/// What the pools that a look's queries read stored: the spec's, of its
/// test's queries, none of a look that reads no test, the look's own, of
/// its queries that simulate, none of a look that plans none, and the
/// electromigration pool, of its activities' queries, with what its first
/// round published of its entries, none of a look that reads no activity;
/// and what its queries that simulate are lowered to (`spec_lowered`),
/// whose measures declare the results that its own pool's calls extract,
/// of the instances of `own_bench`, the block's bench with those that the
/// look alters or writes whole beside its own, on `own_wiring`, the extracted
/// wiring of the look's own pool's block (`Lowered::wiring`), which the spec's
/// pool's may not have.
pub struct Pools<'p> {
    pub spec: Option<Stored>,
    pub own: Option<Stored>,
    pub electromigration: Option<(Stored, &'p ElectromigrationEntries)>,
    pub lowered: &'p Spec,
    pub own_bench: &'p Bench,
    pub own_wiring: Option<&'p str>,
}

/// A row of `figures.arrow`.
struct FigureRow {
    query: String,
    call: String,
    field: String,
    kind: &'static str,
    value: Option<f64>,
    unit: Option<String>,
    text: Option<String>,
}

/// A row of `plots.arrow`.
#[derive(Debug)]
struct PlotRow {
    query: String,
    call: String,
    stage: u32,
    simulation: usize,
    /// The name that its simulation's type gave it; none where it gave
    /// none.
    name: Option<String>,
    /// Its analysis's place among the simulation's; none of a capture.
    analysis: Option<usize>,
    role: &'static str,
    seed: Option<u32>,
    session: String,
    rows: usize,
    /// What became of its analysis, or of a capture, of the reading that
    /// it keeps (`outcome_of`).
    outcome: &'static str,
    file: Option<String>,
    /// Of a capture, whether its operating point was found, as its listing
    /// says; none of an analysis's plot.
    solved: Option<bool>,
}

/// A query's rows of `calls.arrow`, `figures.arrow`, `plots.arrow` and
/// `devices.arrow`.
type Rows<'c> = (
    Vec<CallRow<'c>>,
    Vec<FigureRow>,
    Vec<PlotRow>,
    Vec<DeviceRow>,
);

/// Where the plots' tables are written: their directory, `plots`, the next
/// file's number, from 0, across the look's queries, and the keys of each
/// one's schema's metadata, the block's and the PDK's.
struct Files<'o> {
    directory: &'o Path,
    next: usize,
    keys: Vec<(String, String)>,
}

impl Files<'_> {
    /// Writes `plot` of `columns`, its next file, with its keys and, of a
    /// plot that is cut short, `mark`, its stored plot's; and gives its
    /// path within the tables, `plots/<n>.arrow`.
    fn write(
        &mut self,
        plot: &Plot,
        mark: Option<&str>,
        columns: &[&[f64]],
    ) -> Result<String, String> {
        let name = format!("plots/{}.arrow", self.next);
        let path = self.directory.join(format!("{}.arrow", self.next));
        self.next += 1;
        let mut keys: Vec<(&str, &str)> = self
            .keys
            .iter()
            .map(|(key, value)| (key.as_str(), value.as_str()))
            .collect();
        keys.extend(mark.map(|mark| (FAILED_KEY, mark)));
        let output = File::create(&path).map_err(|error| format!("{}: {error}", path.display()))?;
        write_columns_with(plot, &keys, columns, output)
            .map_err(|error| format!("{}: {error}", path.display()))?;
        Ok(name)
    }
}

/// The keys of the metadata of each of a look's tables: its block's label,
/// its PDK and, where a netlist that they read has extracted wiring by a `pex`
/// or a `pex_overrides`, how much: the spec's pool's (`crate::wiring`), or the
/// electromigration pool's (`crate::activities_wiring`), which are of one
/// block after layout.
fn keys(given: &Given, loaded: &Loaded, pools: &Pools) -> Vec<(String, String)> {
    let mut keys = vec![
        ("ledare.look.block".to_string(), given.block.to_string()),
        ("ledare.look.pdk".to_string(), given.pdk.to_string()),
    ];
    let activities = pools.electromigration.as_ref();
    if let Some(wiring) = crate::wiring(&loaded.block)
        .or_else(|| activities.and_then(|(_, entries)| crate::activities_wiring(entries)))
    {
        keys.push(("ledare.look.wiring".to_string(), wiring));
    }
    keys
}

/// The tables of `look`'s queries, `chosen` with their calls
/// (`calls::chosen_calls`) and `activities` with theirs
/// (`activities::chosen_activities`): of `loaded`'s spec's tests, of what
/// the spec's pool stored, of its queries that simulate, of what the look's
/// own stored, and of its activities' queries, of what the electromigration
/// pool stored, each of `pools`, written into `out`; or every fault, each
/// at its query.
pub fn tables(
    look: &Look,
    loaded: &Loaded,
    chosen: &[Chosen],
    activities: &[ChosenActivity],
    pools: &Pools,
    given: &Given,
    out: &Path,
) -> Result<(), Vec<Fault>> {
    let pdk = loaded
        .block
        .pdk
        .as_option()
        .ok_or_else(|| vec![(None, "the block under test names no PDK".to_string())])?;
    let mut faults = Vec::new();
    // The formulas of values, which a window and a column read; a column
    // formula is a column's (spec_format::columns).
    let formulas = Formulas::of(&value_formulas(&look.formulas), given.look_file)
        .map_err(|why| vec![(None, why)])?;
    // The results that each pool's calls declare: the spec's tests', and
    // the look's own pool's, of what its queries that simulate lower to.
    let expected = ExpectedResults::from_loaded(loaded);
    let own_expected = ExpectedResults::new(pools.lowered, pools.own_bench, &loaded.types);
    let plots = out.join("plots");
    std::fs::create_dir_all(&plots)
        .map_err(|error| vec![(None, format!("{}: {error}", plots.display()))])?;
    let mut files = Files {
        directory: &plots,
        next: 0,
        keys: keys(given, loaded, pools),
    };
    let mut calls = Vec::new();
    let mut figures = Vec::new();
    let mut plotted = Vec::new();
    let mut devices = Vec::new();
    for asked in chosen {
        let (stored, expected, bench) = if asked.own {
            (pools.own.as_ref(), &own_expected, pools.own_bench)
        } else {
            (pools.spec.as_ref(), &expected, &loaded.bench)
        };
        let Some(stored) = stored else {
            let missing = if asked.own {
                "its target plans no pool of its own: set plans = True"
            } else {
                "its target reads no spec pool: add \"spec\" to reads"
            };
            faults.push((
                At::of(&asked.query.place),
                format!("query {}: {missing}", asked.query.name),
            ));
            continue;
        };
        let found = query_rows(
            look, asked, loaded, bench, stored, given, pdk, &formulas, expected, &mut files,
        );
        match found {
            Ok((call_rows, figure_rows, plot_rows, device_rows)) => {
                let query = asked.query;
                ablation_tables::write(out, pools.own_wiring, asked, &call_rows, &figure_rows)
                    .map_err(|why| {
                        let why = format!("query {}: {why}", query.name);
                        vec![(At::of(&query.place), why)]
                    })?;
                calls.extend(call_rows);
                figures.extend(figure_rows);
                plotted.extend(plot_rows);
                devices.extend(device_rows);
            }
            Err(why) => faults.extend(why),
        }
    }
    for asked in activities {
        let Some((stored, entries)) = &pools.electromigration else {
            faults.push((
                At::of(&asked.query.place),
                format!(
                    "query {}: its target reads no electromigration pool: add \"electromigration\" to reads",
                    asked.query.name
                ),
            ));
            continue;
        };
        let found = activity_rows::rows(
            look, asked, loaded, stored, entries, given, pdk, &formulas, &mut files,
        );
        match found {
            Ok((call_rows, plot_rows, device_rows)) => {
                calls.extend(call_rows);
                plotted.extend(plot_rows);
                devices.extend(device_rows);
            }
            Err(why) => faults.extend(why),
        }
    }
    if !faults.is_empty() {
        return Err(faults);
    }
    let metadata = keys(given, loaded, pools);
    let written = [
        (
            "calls.arrow",
            calls_table(&calls).map_err(|why| vec![(None, why)])?,
        ),
        ("figures.arrow", figures_table(&figures)),
        ("plots.arrow", plots_table(&plotted)),
        ("devices.arrow", devices_table(&devices)),
    ];
    for (name, mut table) in written {
        table.metadata = metadata.clone();
        let path = out.join(name);
        let file = File::create(&path)
            .map_err(|error| vec![(None, format!("{}: {error}", path.display()))])?;
        write_table(&table, file)
            .map_err(|error| vec![(None, format!("{}: {error}", path.display()))])?;
    }
    Ok(())
}

/// The rows of a query, `asked`, of `look`, of a test's or one that
/// simulates, of what its pool stored, `stored`, the spec's or the look's
/// own, whose calls' results `expected` declares, its measures of `bench`'s
/// instances, the block's, or as a query that simulates lowers it, its
/// plots' files written into `files`; or its first fault, by its name.
#[allow(clippy::too_many_arguments)]
fn query_rows<'c>(
    look: &Look,
    asked: &'c Chosen,
    loaded: &Loaded,
    bench: &Bench,
    stored: &Stored,
    given: &Given,
    pdk: &Pdk,
    formulas: &Formulas,
    expected: &ExpectedResults,
    files: &mut Files,
) -> Result<Rows<'c>, Vec<Fault>> {
    let query = asked.query;
    let name = &query.name;
    let place = At::of(&query.place);
    let fault = |why: String| (place, format!("query {name}: {why}"));
    if asked.calls.is_empty() {
        // A where that matches no call the look's check refuses.
        return if query.r#where.as_option().is_some() {
            Ok((Vec::new(), Vec::new(), Vec::new(), Vec::new()))
        } else if asked.own {
            Err(vec![fault(
                "its pool plans no call that it exports".to_string(),
            )])
        } else {
            Err(vec![fault(format!(
                "test {}'s pool runs no call that it exports",
                asked.test.name
            ))])
        };
    }
    let columns = Columns::of(look, query);
    let context = Context {
        loaded,
        formulas,
        look_file: given.look_file,
        pdk,
    };
    let classified = crate::pins_of(crate::schematic_of(&loaded.block));
    let pins: &dyn Fn(&str) -> bool = &classified;
    let mut calls = Vec::new();
    let mut figures = Vec::new();
    let mut plots = Vec::new();
    let mut devices = Vec::new();
    // Each stored plot's file, by its path, its rows and what its columns
    // read alike at every row.
    let mut named: Shared = HashMap::new();
    // The names that a query keeps, and those that its calls' types gave
    // their simulations, of every stage.
    let keeps: Vec<String> = query.named.iter().map(|found| found.name.clone()).collect();
    let mut names: Vec<String> = Vec::new();
    for call in &asked.calls {
        let Some(invocation) = stored.invocations.get(&call.id) else {
            return Err(vec![fault(format!("its pool planned no call {}", call.id))]);
        };
        let outcome = stored.extracted.get(&call.id).and_then(Option::as_ref);
        let error = match decode_result(&loaded.pool, expected, &call.id, outcome) {
            Ok(message) => {
                for leaf in leaves(&message, "") {
                    let (value, unit, text) = match &leaf.value {
                        Some(spec_fields::Value::Quantity(value, unit)) => {
                            (Some(*value), Some(unit.clone()), None)
                        }
                        Some(spec_fields::Value::Text(text)) => (None, None, Some(text.clone())),
                        Some(other) => (other.number(), None, None),
                        None => (None, None, None),
                    };
                    figures.push(FigureRow {
                        query: name.clone(),
                        call: call.id.clone(),
                        field: leaf.path,
                        kind: leaf.kind.as_str(),
                        value,
                        unit,
                        text,
                    });
                }
                None
            }
            Err(why) => Some(why),
        };
        let mut row = CallRow::of_call(name, call, asked.own, given.extracted, error);
        row.case = (asked.ablated.iter())
            .find(|(measure, _)| *measure == call.measure)
            .and_then(|(_, found)| found.cases.get(call.sample));
        row.failed = call_failure(stored, &invocation.history)
            .map_err(|why| vec![fault(format!("call {}: {why}", call.id))])?;
        calls.push(row);
        let mut every =
            simulated_of(stored, call, &invocation.history).map_err(|why| vec![fault(why)])?;
        for (_, _, simulated) in &every {
            if let Some(name) = simulated.name
                && !names.iter().any(|found| found == name)
            {
                names.push(name.to_string());
            }
        }
        every.retain(|(_, _, simulated)| kept(&keeps, simulated.name));
        // The window, of a transient's time or an AC analysis's frequency,
        // evaluated at the call's condition where a plot that `named` keeps
        // is of one, and not of a call that `named` keeps none of, whose
        // condition it may not be of (proposals/done/looks.md, steps 10 and 13).
        let windowed = !query.keep_bias_point
            && every.iter().any(|(_, _, simulated)| {
                simulated
                    .simulation
                    .analyses
                    .iter()
                    .any(|analysis| matches!(role(analysis), Ok("tran" | "ac")))
            });
        let window = if windowed {
            match window(query, &call.written, loaded, formulas, given.look_file, pdk) {
                Ok(window) => window,
                Err(why) => return Err(vec![fault(format!("at call {}, {why}", call.id))]),
            }
        } else {
            None
        };
        if query.keep_bias_point {
            // The capture of each simulation, in place of its analyses'
            // plots, which has no axis, so that the window keeps it whole.
            let dut = dut_of(bench, asked, &call.measure);
            for (stage, place, simulated) in &every {
                let read = Reading {
                    call: &call.id,
                    condition: &call.simulated,
                    own: asked.own,
                    entry: None,
                    stage: *stage,
                    place: *place,
                    simulated,
                    columns: &columns,
                    context: &context,
                    window,
                    pins,
                };
                let (row, listed) = read
                    .capture(stored, files, &mut named, name, &dut)
                    .map_err(|why| vec![fault(why)])?;
                plots.push(row);
                devices.extend(listed);
            }
            continue;
        }
        // Columns of calls that run noise alone have no plot to be read of,
        // of the simulations that the names keep, where they keep any.
        let noise_alone = !every.is_empty()
            && every.iter().all(|(_, _, simulated)| {
                simulated
                    .simulation
                    .analyses
                    .iter()
                    .all(|analysis| role(analysis) == Ok("noise"))
            });
        if !columns.is_empty() && noise_alone {
            return Err(vec![fault(format!(
                "it states columns, and call {} runs noise alone, whose spectra and totals hold no vector that a term names: state no columns, which gives its calls and figures",
                call.id
            ))]);
        }
        for (stage, place, simulated) in &every {
            let read = Reading {
                call: &call.id,
                condition: &call.simulated,
                own: asked.own,
                entry: None,
                stage: *stage,
                place: *place,
                simulated,
                columns: &columns,
                context: &context,
                window,
                pins,
            };
            plots.extend(
                read.plots(stored, files, &mut named, name)
                    .map_err(|why| vec![fault(why)])?,
            );
        }
    }
    let missing: Vec<&str> = keeps
        .iter()
        .map(String::as_str)
        .filter(|keep| !names.iter().any(|found| found == keep))
        .collect();
    if !missing.is_empty() {
        let names: Vec<&str> = names.iter().map(String::as_str).collect();
        return Err(vec![(place, refused_names(name, &missing, &names))]);
    }
    Ok((calls, figures, plots, devices))
}

/// Each simulation of `call` that `stored`'s pool planned by its `history`, of
/// every stage, with its stage and its place among the call's of it; or why
/// there is none, or one is of another case than the call
/// (`Call::another_case`), whose figures the call's rows would give.
fn simulated_of<'s>(
    stored: &'s Stored,
    call: &Call,
    history: &[History],
) -> Result<Vec<(u32, usize, Simulated<'s>)>, String> {
    let mut found = Vec::new();
    for entry in history {
        for (place, &position) in entry.simulations.iter().enumerate() {
            let simulated = (stored.stages.simulated(entry.stage, position))
                .map_err(|why| format!("call {}: {why}", call.id))?;
            if let Some(why) = call.another_case(&simulated.planned.condition) {
                return Err(why);
            }
            found.push((entry.stage, place, simulated));
        }
    }
    Ok(found)
}

/// The fixture's element of the block under test of `asked`'s test's
/// measure `measure`, through its instance in `bench`: the first of a
/// fixture of several, `DUT` where the bench gives none, as the
/// verification view takes it.
fn dut_of(bench: &Bench, asked: &Chosen, measure: &str) -> String {
    use spec_format::model::element;
    let fixture = asked
        .test
        .measures
        .iter()
        .find(|found| found.name == measure)
        .and_then(|found| found.instance.as_option())
        .and_then(|instance| {
            bench
                .measurements
                .iter()
                .find(|found| found.name == instance.name)
        })
        .and_then(|instance| instance.fixture.as_option())
        .and_then(|used| used.fixture.as_option())
        .and_then(|fixture| {
            bench
                .fixtures
                .iter()
                .find(|found| found.name == fixture.name)
        });
    fixture
        .and_then(|fixture| {
            fixture
                .elements
                .iter()
                .find(|element| matches!(element.kind, Some(element::Kind::Dut(_))))
        })
        .map_or_else(|| "DUT".to_string(), |element| element.name.clone())
}

/// What a query reads of one simulation of a call.
struct Reading<'r> {
    /// The call's id.
    call: &'r str,
    /// The condition that the call simulated at, which its columns read
    /// (columns.rs).
    condition: &'r Condition,
    /// Whether the call is of the look's own pool, of a query that
    /// simulates.
    own: bool,
    /// Of an activity's call, what the electromigration pool published of
    /// its stored entry, by which its terms inside the block are found
    /// (`activities::published`); none of any other call's, whose terms are
    /// found by the term alone (`labels_of`).
    entry: Option<&'r Entry>,
    stage: u32,
    /// The simulation's place among the call's simulations of its stage.
    place: usize,
    simulated: &'r Simulated<'r>,
    columns: &'r Columns,
    /// What the columns read beside the plot's vectors.
    context: &'r dyn Evaluate,
    window: Option<Window>,
    /// Whether a path inside the block names a device's terminal or an
    /// instance's port of the block's schematic (`crate::pins_of`), which no
    /// refusal offers as a net.
    pins: &'r dyn Fn(&str) -> bool,
}

impl Reading<'_> {
    /// How an error names the simulation.
    fn named(&self) -> String {
        format!(
            "call {}'s simulation {} of stage {}",
            self.call, self.place, self.stage
        )
    }

    /// The rows of the simulation's plots, each of its query, `query`, its
    /// files written into `files`, each stored plot's in a range of rows
    /// once of what its columns read alike at every row, by `named`, each
    /// analysis's as a walk of them reaches it (`stages::walk`), with what
    /// became of it: of one that failed, the rows that were stored, none
    /// where ngspice wrote none; or why it can't be read.
    fn plots(
        &self,
        stored: &Stored,
        files: &mut Files,
        named: &mut Shared,
        query: &str,
    ) -> Result<Vec<PlotRow>, String> {
        let simulated = self.simulated;
        let session = stored
            .stages
            .session(simulated.member, false)
            .map_err(|why| format!("{}: {why}", self.named()))?;
        let labels = Labels::of(simulated).map_err(|why| format!("{}: {why}", self.named()))?;
        let outputs = simulated.located.outputs.as_option();
        let totals: &[String] = outputs.map_or(&[], |found| found.noise_totals.as_slice());
        let walked =
            stages::walk(simulated, &session).map_err(|why| format!("{}: {why}", self.named()))?;
        let seed = (simulated.located.seed > 0).then_some(simulated.located.seed);
        let mut rows = Vec::new();
        for found in walked {
            let (index, role, file) = (found.index, found.role, found.file.as_str());
            // A break's second run's plot is an AC analysis's, read and
            // windowed as one, under a role of its own.
            let kind = if role == stages::SHUNT { "ac" } else { role };
            let outcome = outcome_of(found.outcome);
            let cut = found.outcome != Outcome::Completed;
            let row = |role: &'static str, rows_of: usize, file: Option<String>| PlotRow {
                query: query.to_string(),
                call: self.call.to_string(),
                stage: self.stage,
                simulation: self.place,
                name: simulated.name.map(str::to_string),
                analysis: Some(index),
                role,
                seed,
                session: session.name().to_string(),
                rows: rows_of,
                outcome,
                file,
                solved: None,
            };
            if role == "noise" {
                // Its spectrum's and its totals' plots, listed with no file,
                // as they hold no vector that a term names.
                let total = totals
                    .get(index)
                    .map(String::as_str)
                    .filter(|total| !total.is_empty());
                let spectrum = self.stored(found.plot, &session, file, "noise", cut)?;
                rows.push(row("noise", spectrum.map_or(0, |plot| plot.points()), None));
                if let Some(total) = total {
                    let opened = session.plot_as_stored(total).map_err(|why| why.to_string());
                    let totals = self.stored(opened?, &session, total, "noise_totals", cut)?;
                    rows.push(row(
                        "noise_totals",
                        totals.map_or(0, |plot| plot.points()),
                        None,
                    ));
                }
                continue;
            }
            let Some(plot) = self.stored(found.plot, &session, file, role, cut)? else {
                // A failed analysis's plot that ngspice never wrote.
                rows.push(row(role, 0, None));
                continue;
            };
            // The window is held to the plot whether the query reads it or
            // not, so that a query without columns refuses what one with
            // them does; of a plot cut short, it keeps what was stored
            // within it.
            let (first, end) = if cut {
                self.cut_rows(&plot, kind)?
            } else {
                self.rows(&plot, kind)?
            };
            if self.columns.is_empty() || first == end {
                rows.push(row(role, end - first, None));
                continue;
            }
            let key = (
                session.directory().join(file),
                first,
                end,
                self.scalar_key()?,
            );
            let written = match named.get(&key) {
                Some(found) => found.clone(),
                None => {
                    let found = self.write(&plot, kind, &labels, (first, end), files)?;
                    named.insert(key, found.clone());
                    found
                }
            };
            rows.push(row(role, end - first, Some(written)));
        }
        Ok(rows)
    }

    /// The plot of `role` in `session`'s file `file`, `opened` as stored
    /// (`Session::plot_as_stored`): of an analysis that completed, its plot,
    /// or why there is none; of one that failed, where `cut`, its plot cut
    /// short, or none where ngspice wrote none.
    fn stored(
        &self,
        opened: Option<Opened>,
        session: &Session,
        file: &str,
        role: &str,
        cut: bool,
    ) -> Result<Option<Waveforms>, String> {
        match (opened, cut) {
            (Some(Opened::Plot(plot)), _) => Ok(Some(plot)),
            (Some(Opened::Empty) | None, true) => Ok(None),
            (Some(Opened::Empty), false) => Err(format!(
                "{}: its {role} plot {file} is of no bytes",
                self.named()
            )),
            (None, false) => Err(format!(
                "{}: {} has no plot {file}",
                self.named(),
                session.name()
            )),
        }
    }

    /// The rows of `plot`, cut short, of `role`, that the window keeps: of
    /// a transient's or an AC analysis's, those stored within it, from the
    /// last at or before its start, none where the abort came before its
    /// start; of a plot of no such axis, or without a window, every row
    /// that was stored. A window of another axis than the plot's is refused,
    /// as of a plot that completed (`rows`), and none outside what was
    /// stored.
    fn cut_rows(&self, plot: &Waveforms, role: &str) -> Result<(usize, usize), String> {
        let points = plot.points();
        let Some(window) = self.window else {
            return Ok((0, points));
        };
        if role != "tran" && role != "ac" {
            return Ok((0, points));
        }
        if let Some(why) = self.other_axis(&window, role) {
            return Err(why);
        }
        let axis = real(plot, 0).map_err(|why| format!("{}: {why}", self.named()))?;
        match (axis.first(), axis.last()) {
            (Some(&low), Some(&high)) if high >= window.start && low <= window.stop => {}
            _ => return Ok((0, 0)),
        }
        let first = axis
            .partition_point(|x| *x <= window.start)
            .saturating_sub(1);
        let last = axis.partition_point(|x| *x < window.stop).min(points - 1);
        Ok((first, last + 1))
    }

    /// The refusal of `window`, of another axis than the plot of `role`'s,
    /// a transient's or an AC analysis's; none of one of its axis.
    fn other_axis(&self, window: &Window, role: &str) -> Option<String> {
        if window.axis.role() == role {
            return None;
        }
        let unit = window.axis.unit();
        let (axis, of) = if role == "tran" {
            ("s", "a transient's time")
        } else {
            ("Hz", "an AC analysis's frequency")
        };
        Some(format!(
            "its window is in {unit}, and {} has a {role} plot, whose axis is {of}, in {axis}: narrow the query to the measures of one kind of analysis, usually with measure",
            self.named()
        ))
    }

    /// The rows of `plot`, of `role`, that the window keeps, from the first
    /// to before the end: of a transient's or an AC analysis's, from the
    /// last at or before its start to the first at or after its stop; of a
    /// plot of no such axis, or without a window, every row. Refused: a
    /// window of another axis than the plot's, and one outside what it
    /// stored.
    fn rows(&self, plot: &Waveforms, role: &str) -> Result<(usize, usize), String> {
        let points = plot.points();
        let Some(window) = self.window else {
            return Ok((0, points));
        };
        if role != "tran" && role != "ac" {
            return Ok((0, points));
        }
        let unit = window.axis.unit();
        if let Some(why) = self.other_axis(&window, role) {
            return Err(why);
        }
        let axis = real(plot, 0).map_err(|why| format!("{}: {why}", self.named()))?;
        let (Some(&low), Some(&high)) = (axis.first(), axis.last()) else {
            return Err(format!("{}: its {role} plot stored no rows", self.named()));
        };
        if window.start < low || window.stop > high {
            let float = ledare_literals::float;
            return Err(format!(
                "its window, {} {unit} to {} {unit}, lies outside what {}'s {role} plot stored, {} {unit} to {} {unit}",
                float(window.start),
                float(window.stop),
                self.named(),
                float(low),
                float(high)
            ));
        }
        let first = axis
            .partition_point(|x| *x <= window.start)
            .saturating_sub(1);
        let last = axis.partition_point(|x| *x < window.stop).min(points - 1);
        Ok((first, last + 1))
    }

    /// Writes the query's columns of `plot`, of `role`, its rows `range`,
    /// into a new file of `files`, its axis first where it has one: the
    /// file's path within the tables; or why a column's term isn't in it,
    /// or a column doesn't check of its rows. A term on the testbench's
    /// ground, of an activity's call, is 0 V at each row.
    fn write(
        &self,
        plot: &Waveforms,
        role: &str,
        labels: &Labels,
        range: (usize, usize),
        files: &mut Files,
    ) -> Result<String, String> {
        let stored = plot.vectors();
        let mut vectors = Vec::new();
        let mut columns: Vec<Vec<f64>> = Vec::new();
        if matches!(role, "tran" | "ac" | "dc") {
            let axis = stored
                .first()
                .ok_or_else(|| format!("{}: its {role} plot has no vectors", self.named()))?;
            vectors.push(axis.clone());
            match self.rows_of(plot, 0, range)? {
                Evaluated::Real(values) => columns.push(values),
                Evaluated::Complex { real, imaginary } => {
                    columns.push(real);
                    columns.push(imaginary);
                }
            }
        }
        // Each term's rows within the range, by its column's name.
        let mut read: BTreeMap<String, Read> = BTreeMap::new();
        let mut kinds: BTreeMap<String, String> = BTreeMap::new();
        for term in &self.columns.terms {
            let Some(label) = self.label(term, labels)? else {
                // The testbench's ground, 0 V at each row, of each part of
                // a complex plot.
                kinds.insert(term.column(), "voltage".to_string());
                read.insert(
                    term.column(),
                    given(zeros(range.1 - range.0, plot.complex()), "V"),
                );
                continue;
            };
            let found: Vec<&str> = match &label {
                Labelled::One(one) => vec![*one],
                Labelled::Sum(each) => each.iter().map(String::as_str).collect(),
                Labelled::Weighted(terms) => {
                    let (rows, kind) = self.weighted(plot, role, range, term, terms)?;
                    kinds.insert(term.column(), kind);
                    read.insert(term.column(), given(rows, "V"));
                    continue;
                }
            };
            // Each vector that the term reads, and of a device's terminal
            // that a look meters, the sum of its pins' meters' currents, in
            // their order, complex of an AC plot (proposals/done/looks.md, step
            // 15). One that the plot lacks fails the tables' build, as a
            // meter of the deck is saved by every analysis that it runs.
            let mut summed: Option<(Evaluated, usize)> = None;
            for label in found {
                let index = plot.last(label).ok_or_else(|| {
                    format!(
                        "{}'s {role} plot has no vector {label}, which {} reads",
                        self.named(),
                        term.column()
                    )
                })?;
                let rows = self.rows_of(plot, index, range)?;
                summed = Some(match summed {
                    None => (rows, index),
                    Some((sum, first)) => {
                        if stored[index].unit != stored[first].unit {
                            return Err(format!(
                                "{}'s {role} plot holds {} of {} in {} and {}, which a sum doesn't add",
                                self.named(),
                                term.column(),
                                label,
                                stored[first].unit,
                                stored[index].unit
                            ));
                        }
                        (added(sum, rows), first)
                    }
                });
            }
            let Some((rows, index)) = summed else {
                return Err(format!(
                    "{}: {} reads no vector",
                    self.named(),
                    term.column()
                ));
            };
            kinds.insert(term.column(), stored[index].kind.clone());
            read.insert(term.column(), given(rows, &stored[index].unit));
        }
        let computed = self.computed(&read, range.1 - range.0, role, plot.complex())?;
        // A column's name repeats no field of the table, its axis's, which
        // the format's check refuses of a label of the axes' names.
        let axis = vectors.first().map(|axis| axis.name.clone());
        for column in &computed {
            if axis.as_deref() == Some(column.name.as_str()) {
                return Err(format!(
                    "{}'s {role} plot's axis is named {}, as is a column of it: label it otherwise",
                    self.named(),
                    column.name
                ));
            }
        }
        for column in computed {
            let kind = column
                .term
                .as_ref()
                .and_then(|term| kinds.get(&term.column()))
                .cloned()
                .unwrap_or_else(|| COMPUTED_KIND.to_string());
            vectors.push(Vector {
                name: column.name,
                kind,
                unit: column.unit,
            });
            if plot.complex() {
                let (real, imaginary) = column.series.parts();
                columns.push(real);
                columns.push(imaginary);
            } else {
                match column.series {
                    Evaluated::Real(values) => columns.push(values),
                    Evaluated::Complex { .. } => {
                        return Err(format!(
                            "{}'s {role} plot is real, and a column of it complex",
                            self.named()
                        ));
                    }
                }
            }
        }
        let table = Plot {
            name: role.to_string(),
            complex: plot.complex(),
            vectors,
        };
        let slices: Vec<&[f64]> = columns.iter().map(Vec::as_slice).collect();
        files.write(&table, plot.failed(), &slices)
    }
}

/// Each plot's table that a query's calls wrote, by its stored plot's path,
/// its first row and its end, and what its columns read alike at every row,
/// a key of their values (`scalar_key`): calls that read one stored plot in
/// one range of rows name one file where their columns read the same
/// values, as a computed column of a call's condition, `v(net("a")) /
/// condition().vdd`, has other rows at another supply of one session.
pub(crate) type Shared = HashMap<(PathBuf, usize, usize, String), String>;

impl Reading<'_> {
    /// A key of what the query's columns read alike at every row of the
    /// call's plots, each name with its value's bits and its unit; or why
    /// one has no value at the condition that the call simulated at.
    fn scalar_key(&self) -> Result<String, String> {
        let read = self
            .context
            .scalars(self.columns, self.condition)
            .map_err(|why| format!("call {}: {why}", self.call))?;
        Ok(read
            .iter()
            .map(|(path, value)| {
                format!(
                    "{}={:016x} {}",
                    path.join("."),
                    value.value.to_bits(),
                    value.unit
                )
            })
            .collect::<Vec<_>>()
            .join("; "))
    }

    /// The rows `range` of `plot`'s vector at `index`: real, or of a
    /// complex plot its two parts.
    /// The rows `range` of `term`, the voltage at a device's terminal or
    /// an instance's port, of `plot`, of role `role`, whose nodes' vectors
    /// and weights are `terms`, and their kind: each node's rows times its
    /// weight, summed from the first that has a vector, each part of a
    /// complex plot apart, as the framework's `Result.v` reads it, so that
    /// a reading of one node of weight 1 is that node's rows bit for bit; a
    /// node of the testbench's ground, of no vector, is 0 V, which keeps its
    /// weight and adds nothing, and a reading of the ground alone is zeros
    /// (proposals/done/names_and_terminals.md, step 5). A node that the plot
    /// lacks fails the tables' build, as the deck saves each.
    fn weighted(
        &self,
        plot: &Waveforms,
        role: &str,
        range: (usize, usize),
        term: &Term,
        terms: &[(Option<String>, f64)],
    ) -> Result<(Evaluated, String), String> {
        let stored = plot.vectors();
        let mut summed: Option<Evaluated> = None;
        let mut kind = "voltage".to_string();
        for (node, weight) in terms {
            let Some(node) = node else {
                continue;
            };
            let index = plot.last(node).ok_or_else(|| {
                format!(
                    "{}'s {role} plot has no vector {node}, which {} reads",
                    self.named(),
                    term.column()
                )
            })?;
            let rows = scaled(self.rows_of(plot, index, range)?, *weight);
            summed = Some(match summed {
                None => {
                    kind.clone_from(&stored[index].kind);
                    rows
                }
                Some(sum) => added(sum, rows),
            });
        }
        let rows = summed.unwrap_or_else(|| zeros(range.1 - range.0, plot.complex()));
        Ok((rows, kind))
    }

    fn rows_of(
        &self,
        plot: &Waveforms,
        index: usize,
        range: (usize, usize),
    ) -> Result<Evaluated, String> {
        Ok(
            match plot
                .vector(index)
                .map_err(|why| format!("{}: {}", self.named(), why.0))?
            {
                Vectors::Real(series) => Evaluated::Real(sliced(&series, range)),
                Vectors::Complex { real, imaginary } => Evaluated::Complex {
                    real: sliced(&real, range),
                    imaginary: sliced(&imaginary, range),
                },
            },
        )
    }

    /// The query's columns of a plot of `role`, of `rows` rows, `read` its
    /// terms' rows, at the condition that the call simulated at; or why one
    /// doesn't check: of a complex plot, where it checks of real vectors,
    /// that it refuses a complex value, with the fix of narrowing the query
    /// (proposals/done/looks.md, "Columns").
    fn computed(
        &self,
        read: &BTreeMap<String, Read>,
        rows: usize,
        role: &str,
        complex: bool,
    ) -> Result<Vec<crate::columns::Computed>, String> {
        let condition = self.condition;
        self.context
            .evaluate(self.columns, read, rows, condition)
            .map_err(|why| {
                let real = typed_alone(&self.columns.terms, false);
                if complex
                    && self
                        .context
                        .evaluate(self.columns, &real, 0, condition)
                        .is_ok()
                {
                    format!(
                        "{}'s {role} plot is complex, as an AC analysis's is, and a column refuses a complex value: {why}; narrow the query to the measures of one kind of analysis, usually with measure",
                        self.named()
                    )
                } else {
                    format!("{}'s {role} plot: {why}", self.named())
                }
            })
    }
}

impl<'r> Reading<'r> {
    /// The labels of `term`'s vectors in the simulation's plots, of its
    /// bindings, `labels`: of a term inside the block of an activity's call,
    /// that of what its stored entry publishes of its path, a net of its
    /// metered testbench or a terminal's meter, none of a net on the
    /// testbench's ground, which no vector holds and which is 0 V; of any
    /// other term, its own (`labels_of`), of a terminal that a look
    /// meters each of its meters', whose sum it is; or why the simulation
    /// saves none.
    fn label<'l>(&self, term: &Term, labels: &'l Labels) -> Result<Option<Labelled<'l>>, String> {
        let Some(entry) = self.entry else {
            return labels_of(term, labels).map(Some).map_err(|why| {
                // Of a net inside the block, or a device's terminal, what
                // the look can do of it, in any stage, as the check says it
                // of the first.
                let save = match (term.inside(), term.word == spec_format::CURRENT) {
                    (true, true) => format!("; {}", unmetered(self.own)),
                    (true, false) => format!("; {}", unsaved(self.own)),
                    (false, _) => String::new(),
                };
                format!(
                    "{} saves no {}: {why}; its type probes {}{save}",
                    self.named(),
                    term.column(),
                    probes(self.simulated)
                )
            });
        };
        let refused = |why: String| format!("{} saves no {}: {why}", self.named(), term.column());
        let found = if term.inside() {
            match published(entry, term) {
                Some(Published::Net(net)) if grounded(self.simulated, net) => return Ok(None),
                Some(Published::Net(net)) => labels.net(net),
                Some(Published::Source(source)) => labels.source(source),
                Some(Published::Sources(sources)) => {
                    let each = sources.iter().map(|source| labels.source(source));
                    return each
                        .map(|label| label.map(str::to_string))
                        .collect::<Result<Vec<_>, _>>()
                        .map(|labels| Some(Labelled::Sum(labels.into())))
                        .map_err(refused);
                }
                Some(Published::Mean(terms)) => {
                    let each = terms.iter().map(|read| {
                        if grounded(self.simulated, &read.net) {
                            return Ok((None, read.weight));
                        }
                        let label = labels.net(&read.net)?;
                        Ok((Some(label.to_string()), read.weight))
                    });
                    return each
                        .collect::<Result<Vec<_>, _>>()
                        .map(|terms| Some(Labelled::Weighted(terms.into())))
                        .map_err(refused);
                }
                None => Err(unpublished(entry, term)),
            }
        } else if term.word == spec_format::VOLTAGE {
            labels.net(&term.name)
        } else {
            labels.source(&term.name)
        };
        found
            .map(|label| Some(Labelled::One(label)))
            .map_err(refused)
    }
}

/// `sum` and `rows` added row by row, of two real series or two complex
/// ones, whose parts add apart.
fn added(sum: Evaluated, rows: Evaluated) -> Evaluated {
    match (sum, rows) {
        (Evaluated::Real(mut sum), Evaluated::Real(rows)) => {
            for (to, from) in sum.iter_mut().zip(rows) {
                *to += from;
            }
            Evaluated::Real(sum)
        }
        (sum, rows) => {
            let (mut real, mut imaginary) = sum.parts();
            let (more_real, more_imaginary) = rows.parts();
            for (to, from) in real.iter_mut().zip(more_real) {
                *to += from;
            }
            for (to, from) in imaginary.iter_mut().zip(more_imaginary) {
                *to += from;
            }
            Evaluated::Complex { real, imaginary }
        }
    }
}

/// `count` rows of 0, of each part of a complex plot where `complex`.
fn zeros(count: usize, complex: bool) -> Evaluated {
    let zeros = vec![0.0; count];
    if complex {
        Evaluated::Complex {
            real: zeros.clone(),
            imaginary: zeros,
        }
    } else {
        Evaluated::Real(zeros)
    }
}

/// `rows`, each part of each row times `weight`.
fn scaled(rows: Evaluated, weight: f64) -> Evaluated {
    match rows {
        Evaluated::Real(mut values) => {
            for value in &mut values {
                *value *= weight;
            }
            Evaluated::Real(values)
        }
        Evaluated::Complex {
            mut real,
            mut imaginary,
        } => {
            for value in real.iter_mut().chain(imaginary.iter_mut()) {
                *value *= weight;
            }
            Evaluated::Complex { real, imaginary }
        }
    }
}

/// Whether `net` is a ground of `simulated`'s testbench, a port of its top
/// module's of the ground's role, which no simulation's vector holds, as the
/// compile program binds none (ledare/toolbox/ngspice/compile/bindings.rs).
fn grounded(simulated: &Simulated, net: &str) -> bool {
    use circuit_rust_proto::ledare::port::Role;
    let Some(bench) = simulated.fixture.testbench.as_option() else {
        return false;
    };
    bench
        .modules
        .iter()
        .find(|module| module.name == bench.top)
        .is_some_and(|top| {
            top.ports
                .iter()
                .any(|port| port.name == net && port.role.as_known() == Some(Role::GROUND))
        })
}

/// The probes of `simulated`, as a message lists them, with the voltages
/// at devices' terminals and instances' ports that it reads.
fn probes(simulated: &Simulated) -> String {
    let simulation = &simulated.simulation;
    let read: Vec<&str> = simulation
        .probes
        .iter()
        .chain(&simulation.readings)
        .map(String::as_str)
        .collect();
    if read.is_empty() {
        "none".to_string()
    } else {
        read.join(", ")
    }
}

/// The real values of `plot`'s vector at `index`: of a complex plot, its
/// real parts, which a frequency's are.
fn real(plot: &Waveforms, index: usize) -> Result<Vec<f64>, String> {
    match plot.vector(index).map_err(|why| why.0)? {
        Vectors::Real(series) | Vectors::Complex { real: series, .. } => Ok(series.to_vec()),
    }
}

/// `series`' values of the rows `range`, from its first to before its end.
fn sliced(series: &Series, range: (usize, usize)) -> Vec<f64> {
    rows_of(series.slices(), range)
}

/// The values of the rows `range` of a series of `slices`, each a record
/// batch's, in order.
fn rows_of<'s>(slices: impl Iterator<Item = &'s [f64]>, range: (usize, usize)) -> Vec<f64> {
    let (first, end) = range;
    let mut values = Vec::with_capacity(end.saturating_sub(first));
    let mut at = 0;
    for slice in slices {
        let (from, to) = (at, at + slice.len());
        if to > first && from < end {
            values.extend_from_slice(&slice[first.max(from) - from..end.min(to) - from]);
        }
        at = to;
    }
    values
}

/// The condition columns of `calls.arrow`, of each call's condition that
/// `of` gives, each prefixed with `prefix`: its corner, its passive corner,
/// its temperature in degC, its supply as a fraction of the nominal, each
/// axis of the block's own of `axes`, in the unit that each names, and its
/// gradient.
fn condition_columns<'c>(
    rows: &[CallRow<'c>],
    of: impl Fn(&CallRow<'c>) -> &'c Condition,
    prefix: &str,
    axes: &BTreeMap<String, String>,
) -> Result<Vec<Column>, String> {
    let named = |name: &str| format!("{prefix}{name}");
    let mut columns = vec![
        Column::new(
            &named("corner"),
            Values::Strings(
                rows.iter()
                    .map(|row| Some(of(row).corner.clone()))
                    .collect(),
            ),
        ),
        Column::new(
            &named("passive_corner"),
            Values::Strings(
                rows.iter()
                    .map(|row| Some(of(row).passive_corner.clone()))
                    .collect(),
            ),
        ),
        Column::new(
            &named("temperature"),
            Values::Numbers(rows.iter().map(|row| Some(of(row).temperature_c)).collect()),
        )
        .with(UNIT, "degC"),
        Column::new(
            &named("supply"),
            Values::Numbers(rows.iter().map(|row| Some(of(row).supply_scale)).collect()),
        )
        .with(UNIT, "1"),
    ];
    for (axis, unit) in axes {
        let mut values = Vec::with_capacity(rows.len());
        for row in rows {
            let value = match of(row).values.iter().find(|(found, _, _)| found == axis) {
                Some((_, value, from)) => Some(
                    quantity::convert(*value, from, unit)
                        .map_err(|error| format!("axis {axis}: {error}"))?,
                ),
                None => None,
            };
            values.push(value);
        }
        columns.push(Column::new(&named(axis), Values::Numbers(values)).with(UNIT, unit));
    }
    columns.push(Column::new(
        &named("gradient"),
        Values::Strings(rows.iter().map(|row| gradient(of(row))).collect()),
    ));
    Ok(columns)
}

/// `calls.arrow` of `rows`, each of a pool on `netlist`, the spec's or the
/// look's own.
fn calls_table(rows: &[CallRow]) -> Result<Table, String> {
    // Each axis of the block's own that a call's condition names, in the
    // unit that it first names it in.
    let mut axes: BTreeMap<String, String> = BTreeMap::new();
    for row in rows {
        for condition in [row.written, row.simulated] {
            for (name, _, unit) in &condition.values {
                axes.entry(name.clone()).or_insert_with(|| unit.clone());
            }
        }
    }
    let strings =
        |of: &dyn Fn(&CallRow) -> Option<String>| Values::Strings(rows.iter().map(of).collect());
    let mut columns = vec![
        Column::new("query", strings(&|row| Some(row.query.clone()))),
        Column::new("call", strings(&|row| Some(row.id.to_string()))),
        Column::new("pool", strings(&|row| Some(row.pool.to_string()))),
        Column::new("netlist", strings(&|row| Some(row.netlist.to_string()))),
        Column::new("test", strings(&|row| row.test.map(str::to_string))),
        Column::new("measure", strings(&|row| row.measure.map(str::to_string))),
        Column::new("activity", strings(&|row| row.activity.map(str::to_string))),
        Column::new(
            "index",
            Values::Integers(rows.iter().map(|row| Some(row.index as i64)).collect()),
        ),
        Column::new(
            "sample",
            Values::Integers(
                rows.iter()
                    .map(|row| row.sample.map(|sample| sample as i64))
                    .collect(),
            ),
        ),
    ];
    columns.extend(condition_columns(rows, |row| row.written, "", &axes)?);
    columns.extend(condition_columns(
        rows,
        |row| row.simulated,
        "simulated_",
        &axes,
    )?);
    columns.push(Column::new(
        "seed",
        Values::Integers(rows.iter().map(|row| row.seed.map(i64::from)).collect()),
    ));
    // Only of a look with a wiring ablation, as an axis of the block's own is a
    // column only where a call's condition names it.
    if rows.iter().any(|row| row.case.is_some()) {
        columns.push(Column::new(
            "wiring_ablation",
            strings(&|row| row.case.map(|case| case.name().to_string())),
        ));
        let farads = rows.iter().map(|row| row.case?.farads).collect();
        columns.push(
            Column::new("wiring_ablation_capacitance", Values::Numbers(farads)).with(UNIT, "F"),
        );
    }
    columns.push(Column::new(
        "status",
        strings(&|row| Some(row.status().to_string())),
    ));
    columns.push(Column::new("error", strings(&|row| row.error())));
    columns.push(Column::new(
        "log",
        strings(&|row| row.failed.as_ref().map(|failed| failed.log.clone())),
    ));
    columns.push(Column::new(
        "abort",
        strings(&|row| row.failed.as_ref().and_then(|failed| failed.abort.clone())),
    ));
    Ok(Table {
        metadata: Vec::new(),
        columns,
    })
}

/// `figures.arrow` of `rows`.
fn figures_table(rows: &[FigureRow]) -> Table {
    Table {
        metadata: Vec::new(),
        columns: vec![
            Column::new(
                "query",
                Values::Strings(rows.iter().map(|row| Some(row.query.clone())).collect()),
            ),
            Column::new(
                "call",
                Values::Strings(rows.iter().map(|row| Some(row.call.clone())).collect()),
            ),
            Column::new(
                "field",
                Values::Strings(rows.iter().map(|row| Some(row.field.clone())).collect()),
            ),
            Column::new(
                "kind",
                Values::Strings(rows.iter().map(|row| Some(row.kind.to_string())).collect()),
            ),
            Column::new(
                "value",
                Values::Numbers(rows.iter().map(|row| row.value).collect()),
            ),
            Column::new(
                "unit",
                Values::Strings(rows.iter().map(|row| row.unit.clone()).collect()),
            ),
            Column::new(
                "text",
                Values::Strings(rows.iter().map(|row| row.text.clone()).collect()),
            ),
        ],
    }
}

/// `plots.arrow` of `rows`.
fn plots_table(rows: &[PlotRow]) -> Table {
    let integers =
        |of: &dyn Fn(&PlotRow) -> Option<i64>| Values::Integers(rows.iter().map(of).collect());
    Table {
        metadata: Vec::new(),
        columns: vec![
            Column::new(
                "query",
                Values::Strings(rows.iter().map(|row| Some(row.query.clone())).collect()),
            ),
            Column::new(
                "call",
                Values::Strings(rows.iter().map(|row| Some(row.call.clone())).collect()),
            ),
            Column::new("stage", integers(&|row| Some(i64::from(row.stage)))),
            Column::new("simulation", integers(&|row| Some(row.simulation as i64))),
            Column::new(
                "name",
                Values::Strings(rows.iter().map(|row| row.name.clone()).collect()),
            ),
            Column::new(
                "analysis",
                integers(&|row| row.analysis.map(|analysis| analysis as i64)),
            ),
            Column::new(
                "role",
                Values::Strings(rows.iter().map(|row| Some(row.role.to_string())).collect()),
            ),
            Column::new("seed", integers(&|row| row.seed.map(i64::from))),
            Column::new(
                "session",
                Values::Strings(rows.iter().map(|row| Some(row.session.clone())).collect()),
            ),
            Column::new("rows", integers(&|row| Some(row.rows as i64))),
            Column::new(
                "outcome",
                Values::Strings(
                    rows.iter()
                        .map(|row| Some(row.outcome.to_string()))
                        .collect(),
                ),
            ),
            Column::new(
                "file",
                Values::Strings(rows.iter().map(|row| row.file.clone()).collect()),
            ),
            Column::new("solved", integers(&|row| row.solved.map(i64::from))),
        ],
    }
}

/// `devices.arrow` of `rows`, a quantity's value in the unit of its column
/// `unit`, which `sim_capture::LISTED` states.
fn devices_table(rows: &[DeviceRow]) -> Table {
    let strings =
        |of: &dyn Fn(&DeviceRow) -> Option<String>| Values::Strings(rows.iter().map(of).collect());
    Table {
        metadata: Vec::new(),
        columns: vec![
            Column::new("query", strings(&|row| Some(row.query.clone()))),
            Column::new("call", strings(&|row| Some(row.call.clone()))),
            Column::new(
                "stage",
                Values::Integers(rows.iter().map(|row| Some(i64::from(row.stage))).collect()),
            ),
            Column::new(
                "simulation",
                Values::Integers(rows.iter().map(|row| Some(row.simulation as i64)).collect()),
            ),
            Column::new(
                "seed",
                Values::Integers(rows.iter().map(|row| row.seed.map(i64::from)).collect()),
            ),
            Column::new("device", strings(&|row| Some(row.device.clone()))),
            Column::new("card", strings(&|row| Some(row.card.clone()))),
            Column::new("piece", strings(&|row| row.piece.clone())),
            Column::new("class", strings(&|row| Some(row.class.clone()))),
            Column::new("quantity", strings(&|row| Some(row.quantity.clone()))),
            Column::new(
                "value",
                Values::Numbers(rows.iter().map(|row| row.value).collect()),
            ),
            Column::new("unit", strings(&|row| row.unit.map(str::to_string))),
        ],
    }
}

#[path = "ablation_tables.rs"]
mod ablation_tables;
#[path = "activity_rows.rs"]
mod activity_rows;
#[path = "bias.rs"]
mod bias;

#[cfg(test)]
#[path = "tables_tests.rs"]
mod tests;
