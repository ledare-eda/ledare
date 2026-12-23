// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! What a pool's first planning round shows of a look's queries
//! (proposals/done/looks.md, steps 4, 8 and 9; "The target"): each call's
//! simulations of the first stage, by its id, of the schematic's spec pool
//! of a test's query, or of the look's own pool of a query that simulates,
//! with their analyses, their probes, their readings and a look's saves and
//! meters beside them, which
//! the look's check holds each query's columns and window to, and which
//! `<name>_plan` lists; and of the look's own pool, each session of the
//! first stage, by its request's digest, and whether the block's spec pool
//! of the same netlist plans it too, which `<name>_plan` lists. A column is
//! typed again of each kind of analysis that a call runs, of complex vectors
//! where it runs an AC analysis (step 13).
//!
//! Of a query's `named` (proposals/done/looks.md, step 10), the round holds the
//! names against its calls' simulations of the first stage, each by the
//! name that its type gave it, and the terms, the kinds and the window
//! against those that the names keep: a name that none has is refused where
//! each call is planned in the round and of a type that doesn't search, as
//! then the first stage is every stage.
//!
//! A call that the round doesn't plan, of a test that the check before
//! layout leaves to the check after it, is held when the tables are
//! written, and so is what a search plans after its first stage, a name
//! that only a later stage has among it.

use std::collections::{BTreeMap, BTreeSet};

use index_rust_proto::ledare::sim::Compiled;
use python_format::format_general;
use quantity_rust_proto::ledare::Quantity;
use simulations_rust_proto::ledare::sim::{StageSimulation, StageSimulations};
use spec_fixtures::conditions::Condition;
use spec_format::At;
use spec_format::model::{Look, Query};
use spec_runner::compile::analysis as analysis_of;
use spec_runner::compile::{self, Analysis, Simulation};
use spec_runner::stages::role;
use spec_wiring_cases::{Case, Measured};

use crate::Fault;
use crate::calls::{Call, Chosen, shown};
use crate::columns::Columns;
use crate::terms::{Window, unmetered, unsaved};

/// A first round's simulations, by the call that planned them, each with
/// its place among its call's and the name that its type gave it, none
/// where it gave none.
pub struct Round<'r> {
    by_call: BTreeMap<&'r str, Vec<(&'r Simulation, Option<&'r str>)>>,
    /// The condition of each of its simulations.
    conditions: BTreeMap<&'r str, Vec<&'r compile::Condition>>,
}

impl<'r> Round<'r> {
    /// The round of `simulations`, its stage's file.
    pub fn of(simulations: &'r StageSimulations) -> Round<'r> {
        let mut by_call: BTreeMap<&str, Vec<(&Simulation, Option<&str>)>> = BTreeMap::new();
        let mut conditions: BTreeMap<&str, Vec<&compile::Condition>> = BTreeMap::new();
        for planned in &simulations.simulations {
            (conditions.entry(planned.invocation.as_str()))
                .or_default()
                .push(&planned.condition);
            let StageSimulation {
                invocation,
                simulation,
                name,
                ..
            } = planned;
            if let Some(simulation) = simulation.as_option() {
                let name = Some(name.as_str()).filter(|name| !name.is_empty());
                by_call
                    .entry(invocation.as_str())
                    .or_default()
                    .push((simulation, name));
            }
        }
        Round {
            by_call,
            conditions,
        }
    }

    /// Why a simulation that the round plans of `call` is of another case than
    /// it (`Call::another_case`); none where each is of the same.
    fn another_case(&self, call: &Call) -> Option<String> {
        let planned = self.conditions.get(call.id.as_str())?;
        planned
            .iter()
            .find_map(|planned| call.another_case(planned))
    }

    /// The simulations that the call `id` planned, in their order, each
    /// with its name; none of a call that the round doesn't plan.
    pub fn of_call(&self, id: &str) -> Option<&[(&'r Simulation, Option<&'r str>)]> {
        self.by_call.get(id).map(Vec::as_slice)
    }
}

/// `names` as a message lists them, each quoted, or `none`.
fn quoted<'n>(names: impl IntoIterator<Item = &'n str>) -> String {
    let quoted: Vec<String> = names
        .into_iter()
        .map(|name| format!("\"{name}\""))
        .collect();
    if quoted.is_empty() {
        "none".to_string()
    } else {
        quoted.join(", ")
    }
}

/// Whether `named`, a query's names, keeps a simulation of the name `name`:
/// every one where it names none.
pub fn kept(named: &[String], name: Option<&str>) -> bool {
    named.is_empty() || name.is_some_and(|name| named.iter().any(|found| found == name))
}

/// Each fault of `chosen`'s queries, of `look`, that `round`, the first
/// planning round of the pool that they read on the schematic, the spec's
/// or the look's own, shows: a name of `named` that no simulation of its
/// calls has, where each is planned in the round and none of a type that
/// `searches`; and of the simulations that `named` keeps, a term inside the
/// block that a call's simulation doesn't save, columns of calls that run
/// noise alone, a window of another axis than a call's analysis's, and a
/// column that doesn't check of the vectors of an analysis that a call
/// runs, complex of an AC analysis, each at its query; a query's window at a
/// call's condition as `window` gives it, and its columns, typed alone of
/// complex vectors or of real ones at a call's condition as simulated, as
/// `typed` types them. Of a query of the bias point, none of an analysis's
/// rules, as it reads no analysis's plot. A pin's voltage is a
/// reading of the simulation's alone, and a net's a probe's or a save's
/// (proposals/done/names_and_terminals.md, "In a look").
pub fn held<'c, 'l: 'c>(
    look: &Look,
    chosen: impl IntoIterator<Item = &'c Chosen<'l>>,
    round: &Round,
    window: impl Fn(&Query, &Condition) -> Result<Option<Window>, String>,
    searches: impl Fn(&Chosen, &Call) -> bool,
    typed: impl Fn(&Columns, &Condition, bool) -> Result<(), String>,
) -> Vec<Fault> {
    let mut faults = Vec::new();
    for asked in chosen {
        let query = asked.query;
        let named: Vec<String> = query.named.iter().map(|found| found.name.clone()).collect();
        if let Some(missing) = unnamed(asked, round, &named, &searches) {
            faults.push((At::of(&query.place), missing));
        }
        // A query of the bias point reads the operating point that every
        // simulation keeps, which holds more nets than an analysis's plot,
        // by a rule of its own, found by the stage's index's bindings,
        // which the tables hold when they are written (proposals/done/looks.md,
        // step 6): the round's analyses don't hold it.
        if query.keep_bias_point {
            continue;
        }
        let place = At::of(&query.place);
        let mut said = BTreeSet::new();
        let mut fault = |key: String, why: String| {
            if said.insert(key) {
                faults.push((place, format!("query {}: {why}", query.name)));
            }
        };
        let columns = Columns::of(look, query);
        for call in &asked.calls {
            let Some(simulations) = round.of_call(&call.id) else {
                continue;
            };
            // Of the simulations that the names keep, each by its place
            // among the call's.
            let simulations: Vec<(usize, &Simulation)> = simulations
                .iter()
                .enumerate()
                .filter(|(_, (_, name))| kept(&named, *name))
                .map(|(position, (simulation, _))| (position, *simulation))
                .collect();
            let roles: Vec<&str> = simulations
                .iter()
                .flat_map(|(_, simulation)| simulation.analyses.iter())
                .filter_map(|analysis| role(analysis).ok())
                .collect();
            if !query.columns.is_empty()
                && !roles.is_empty()
                && roles.iter().all(|found| *found == "noise")
            {
                fault(
                    "noise".to_string(),
                    format!(
                        "it states columns, and call {} runs noise alone, whose spectra and totals hold no vector that a term names: state no columns, which gives its calls and figures",
                        call.id
                    ),
                );
                continue;
            }
            for (position, simulation) in &simulations {
                let reads = simulation
                    .analyses
                    .iter()
                    .any(|analysis| role(analysis).is_ok_and(|found| found != "noise"));
                if !reads {
                    continue;
                }
                for term in columns.terms.iter().filter(|term| term.inside()) {
                    // A device's terminal, of a look's meter of it
                    // (proposals/done/looks.md, step 15).
                    if term.word == spec_format::CURRENT {
                        if !simulation.meters.contains(&term.name) {
                            let meters = if simulation.meters.is_empty() {
                                "none".to_string()
                            } else {
                                simulation.meters.join(", ")
                            };
                            fault(
                                term.column(),
                                format!(
                                    "call {}'s simulation {position} of stage 0 meters no {}: it meters {meters}; {}",
                                    call.id,
                                    term.column(),
                                    unmetered(asked.own)
                                ),
                            );
                        }
                        continue;
                    }
                    // A probe of its type's, a look's save beside them, or
                    // a reading of a device's terminal or an instance's port,
                    // its type's or a look's
                    // (proposals/done/names_and_terminals.md, "In a look").
                    let read = if term.kind.is_connection() {
                        simulation.readings.contains(&term.name)
                    } else {
                        simulation.probes.contains(&term.name)
                            || simulation.saves.contains(&term.name)
                    };
                    if !read {
                        let read: Vec<&str> = simulation
                            .probes
                            .iter()
                            .chain(&simulation.readings)
                            .map(String::as_str)
                            .collect();
                        let probes = if read.is_empty() {
                            "none".to_string()
                        } else {
                            read.join(", ")
                        };
                        // A test's query reads only what its type saves.
                        let save = unsaved(asked.own);
                        let what = if term.kind.is_connection() {
                            ", the voltage at a device's terminal or an instance's port, which its simulation doesn't read, and which no probe or save of a net of that name is"
                        } else {
                            ""
                        };
                        fault(
                            term.column(),
                            format!(
                                "call {}'s simulation {position} of stage 0 saves no {}{what}: its type probes {probes}; {save}",
                                call.id,
                                term.column()
                            ),
                        );
                    }
                }
            }
            // Each column of each kind of plot that the call's analyses
            // write that a column reads: complex of an AC analysis, real of
            // a transient, a DC sweep or an operating point.
            if !query.columns.is_empty() {
                for complex in [false, true] {
                    let runs = roles.iter().any(|found| {
                        if complex {
                            *found == "ac"
                        } else {
                            matches!(*found, "tran" | "dc" | "op")
                        }
                    });
                    if !runs {
                        continue;
                    }
                    if let Err(why) = typed(&columns, &call.simulated, complex) {
                        let why = if complex && typed(&columns, &call.simulated, false).is_ok() {
                            format!(
                                "call {} runs an AC analysis, whose vectors are complex, and a column refuses a complex value: {why}; narrow the query to the measures of one kind of analysis, usually with measure",
                                call.id
                            )
                        } else {
                            format!("at call {}, {why}", call.id)
                        };
                        fault(format!("columns {complex}"), why);
                    }
                }
            }
            // The window, evaluated where a simulation that `named` keeps
            // runs a transient or an AC analysis, whose axis it is of, and
            // not at a call that `named` keeps none of, whose condition it
            // may not be of.
            if !roles.iter().any(|found| matches!(*found, "tran" | "ac")) {
                continue;
            }
            match window(query, &call.written) {
                Ok(Some(found)) => {
                    let other = if found.axis.role() == "tran" {
                        "ac"
                    } else {
                        "tran"
                    };
                    if roles.contains(&other) {
                        fault(
                            "window".to_string(),
                            format!(
                                "its window is in {}, and call {} runs a{} {other} analysis, whose axis isn't: narrow the query to the measures of one kind of analysis, usually with measure",
                                found.axis.unit(),
                                call.id,
                                if other == "ac" { "n" } else { "" }
                            ),
                        );
                    }
                }
                Ok(None) => {}
                Err(why) => fault("window".to_string(), format!("at call {}, {why}", call.id)),
            }
        }
    }
    faults
}

/// Why `asked`'s names, `named`, aren't each a name of a simulation of its
/// calls that `round` plans; none where each is, and where a call isn't
/// planned in the round or `searches`, whose later stages may have it,
/// which the tables hold.
fn unnamed(
    asked: &Chosen,
    round: &Round,
    named: &[String],
    searches: &impl Fn(&Chosen, &Call) -> bool,
) -> Option<String> {
    if named.is_empty() || asked.calls.is_empty() {
        return None;
    }
    let mut names: Vec<&str> = Vec::new();
    for call in &asked.calls {
        let simulations = round.of_call(&call.id)?;
        if searches(asked, call) {
            return None;
        }
        for name in simulations.iter().filter_map(|(_, name)| *name) {
            if !names.contains(&name) {
                names.push(name);
            }
        }
    }
    let missing: Vec<&str> = named
        .iter()
        .map(String::as_str)
        .filter(|name| !names.contains(name))
        .collect();
    (!missing.is_empty()).then(|| refused_names(&asked.query.name, &missing, &names))
}

/// The refusal of query `query`'s names `missing`, which no simulation of
/// its calls has, of which its calls' types named `names`.
pub fn refused_names(query: &str, missing: &[&str], names: &[&str]) -> String {
    let (simulation, missing) = match missing {
        [one] => ("no simulation of its calls is named", format!("\"{one}\"")),
        _ => (
            "no simulation of its calls is named any of",
            quoted(missing.iter().copied()),
        ),
    };
    let named = if names.is_empty() {
        "their types name none of their simulations, which are known by their place alone"
            .to_string()
    } else {
        format!("their types name {}", quoted(names.iter().copied()))
    };
    format!("query {query}: {simulation} {missing}: {named}")
}

/// A quantity as a line writes it.
fn quantity(found: Option<&Quantity>) -> String {
    match found {
        Some(Quantity {
            value: Some(value),
            unit: Some(unit),
            ..
        }) => format!("{} {unit}", ledare_literals::float(*value)),
        _ => "unset".to_string(),
    }
}

/// An analysis as `<name>_plan` lists it: of a transient read from a later
/// time, an activity's, that time too, two of whose greatest steps before
/// it ngspice stores from (ledare/toolbox/ngspice/compile/stored.rs).
pub(crate) fn analysis(found: &Analysis) -> String {
    match &found.kind {
        Some(analysis_of::Kind::Op(_)) => "op".to_string(),
        Some(analysis_of::Kind::Dc(dc)) => format!(
            "dc of {} from {} to {} in steps of {}",
            dc.source,
            quantity(dc.start.as_option()),
            quantity(dc.stop.as_option()),
            quantity(dc.step.as_option())
        ),
        Some(analysis_of::Kind::Ac(ac)) => format!(
            "ac from {} to {}, {} points a decade",
            quantity(ac.start.as_option()),
            quantity(ac.stop.as_option()),
            ac.points_per_decade
        ),
        Some(analysis_of::Kind::Tran(tran)) => {
            let read = match tran.read_from.as_option() {
                Some(from) => format!(", read from {}", quantity(Some(from))),
                None => String::new(),
            };
            format!(
                "tran to {} in steps of {}{read}",
                quantity(tran.stop.as_option()),
                quantity(tran.step.as_option())
            )
        }
        Some(analysis_of::Kind::Noise(noise)) => format!(
            "noise of {} from {}, {} to {}",
            noise.output,
            noise.source,
            quantity(noise.start.as_option()),
            quantity(noise.stop.as_option())
        ),
        None => "an analysis of no kind".to_string(),
    }
}

/// The cases of `measure`, a wiring ablation, `found`, each by its place, as its
/// calls' ids end in it, with the capacitance that it leaves out; after what
/// they can't show of the wiring.
fn cases(measure: &str, found: &Measured) -> String {
    let mut out = format!(
        "  the wiring of {measure} in {} cases, each by its place at the end of its call's id, with the capacitance that it leaves out\n",
        found.cases.len()
    );
    for note in notes(found) {
        out.push_str(&format!("    {note}\n"));
    }
    for (place, case) in found.cases.iter().enumerate() {
        let size = capacitance(case).map_or_else(String::new, |size| format!(", {size}"));
        out.push_str(&format!("    {place} {}{size}\n", case.name()));
    }
    out
}

/// What the cases of a wiring ablation, `found`, can't show of the wiring, a
/// line each: why no net has its mirror image with it, and which nets keep
/// their resistance.
pub(crate) fn notes(found: &Measured) -> Vec<String> {
    let mut notes = Vec::new();
    if let Some(why) = &found.one_sided {
        notes.push(format!(
            "each net is taken alone, without its mirror image, as the schematic's pairs contradict each other: {why}"
        ));
    }
    for side in &found.kept {
        notes.push(format!(
            "every case keeps the resistance of {side}, as a loop break cuts it"
        ));
    }
    notes
}

/// The capacitance that `case` leaves out, as a line writes it: `2.51 fF`.
pub(crate) fn capacitance(case: &Case) -> Option<String> {
    let (value, unit) = quantity::with_prefix(case.farads?, "F");
    Some(format!("{} {unit}", format_general(value, 3)))
}

/// `<name>_plan`'s listing of `chosen`'s queries of `round`, the first
/// planning round of the pool that they read, the spec's or the look's own,
/// of `netlist`'s, `schematic` or `extracted`: each call with its id and its
/// condition as written and as simulated, and its simulations of the first
/// stage, their analyses, probes and a look's saves and meters; and the cases of
/// each wiring ablation before its query's calls. A search's later stages are
/// known only once it runs. Or why a call's case isn't the one that its pool
/// planned (`Call::another_case`).
pub fn listing<'c, 'l: 'c>(
    chosen: impl IntoIterator<Item = &'c Chosen<'l>>,
    round: &Round,
    netlist: &str,
) -> Result<String, String> {
    let mut out = String::new();
    for asked in chosen {
        let pool = if asked.own {
            "simulates in the look's own pool".to_string()
        } else {
            format!("test {}, the spec's pool", asked.test.name)
        };
        out.push_str(&format!(
            "query {}: {pool} of the {netlist} netlist, {} call{}\n",
            asked.query.name,
            asked.calls.len(),
            if asked.calls.len() == 1 { "" } else { "s" }
        ));
        for (measure, found) in &asked.ablated {
            out.push_str(&cases(measure, found));
        }
        for call in &asked.calls {
            out.push_str(&format!("  call {}\n", call.id));
            out.push_str(&format!("    as written: {}\n", shown(&call.written)));
            out.push_str(&format!("    as simulated: {}\n", shown(&call.simulated)));
            match call.seed {
                Some(seed) => out.push_str(&format!("    seed: {seed}\n")),
                None => out.push_str("    seed: none\n"),
            }
            let Some(simulations) = round.of_call(&call.id) else {
                out.push_str("    not planned in this round\n");
                continue;
            };
            if let Some(why) = round.another_case(call) {
                return Err(format!("query {}: {why}", asked.query.name));
            }
            out.push_str(&format!(
                "    stage 0: {} simulation{}; a search's later stages are planned as it runs\n",
                simulations.len(),
                if simulations.len() == 1 { "" } else { "s" }
            ));
            for (place, (simulation, name)) in simulations.iter().enumerate() {
                let analyses: Vec<String> = simulation.analyses.iter().map(analysis).collect();
                let probes = if simulation.probes.is_empty() {
                    "none".to_string()
                } else {
                    simulation.probes.join(", ")
                };
                let named = name.map_or_else(String::new, |name| format!(" named \"{name}\""));
                // A look's saves beside its type's probes, which put its
                // session apart from the check's.
                let saves = if simulation.saves.is_empty() {
                    String::new()
                } else {
                    format!("; the look saves {}", simulation.saves.join(", "))
                };
                // A look's meters, which put its session apart from the
                // check's too, and its transients on SPARSE.
                let meters = if simulation.meters.is_empty() {
                    String::new()
                } else {
                    format!("; the look meters {}", simulation.meters.join(", "))
                };
                // The voltages at devices' terminals and instances' ports that
                // it reads, its type's and a look's.
                let readings = if simulation.readings.is_empty() {
                    String::new()
                } else {
                    format!("; reads {}", simulation.readings.join(", "))
                };
                out.push_str(&format!(
                    "      simulation {place}{named}: {}; probes {probes}{readings}{saves}{meters}\n",
                    analyses.join(", then ")
                ));
            }
        }
    }
    Ok(out)
}

/// `<name>_plan`'s listing of the sessions of the look's own pool's first
/// planning round of `netlist`'s, `schematic` or `extracted`: of its stage's
/// simulations, `simulations`, and its index, `own`, which its compile
/// action wrote, each session once, in the order of its first simulation,
/// by its request's digest, which names it, with its set of models and the
/// calls whose simulations it holds, and whether `checked`, the index of
/// the block's spec pool's first round of the same netlist, holds a session
/// of the same digest and set of models: what the listing knows, and no
/// more. Whether a build solves a session is a cache's to say, which any
/// build's session of the same request can answer where the build maps
/// paths, the check's or an earlier look's (proposals/done/looks.md, "What a look
/// simulates"). A search's later stages aren't planned yet.
pub fn sessions(
    simulations: &StageSimulations,
    own: &Compiled,
    checked: &Compiled,
    netlist: &str,
) -> Result<String, String> {
    let planned: BTreeSet<(&str, &str)> = checked
        .members
        .iter()
        .map(|member| (member.set.as_str(), member.session.as_str()))
        .collect();
    if own.simulations.len() != simulations.simulations.len() {
        return Err(format!(
            "the look's own pool's first round has {} simulations, of which its index locates {}",
            simulations.simulations.len(),
            own.simulations.len()
        ));
    }
    // Each session, by its set and its digest, with its calls, in order.
    let mut found: Vec<((&str, &str), Vec<&str>)> = Vec::new();
    for (located, planned_one) in own.simulations.iter().zip(&simulations.simulations) {
        let member = own.members.get(located.member as usize).ok_or_else(|| {
            format!(
                "the look's own pool's index has no member {}",
                located.member
            )
        })?;
        let key = (member.set.as_str(), member.session.as_str());
        let call = planned_one.invocation.as_str();
        match found.iter_mut().find(|(session, _)| *session == key) {
            Some((_, calls)) => {
                if !calls.contains(&call) {
                    calls.push(call);
                }
            }
            None => found.push((key, vec![call])),
        }
    }
    let shared = found
        .iter()
        .filter(|(key, _)| planned.contains(key))
        .count();
    let mut out = format!(
        "the look's own pool of the {netlist} netlist, stage 0: {} session{}, {shared} of them in the block's check's first round too, by its digest and set of models; a search's later stages are not yet planned\n",
        found.len(),
        if found.len() == 1 { "" } else { "s" }
    );
    for ((set, session), calls) in &found {
        let checked = if planned.contains(&(*set, *session)) {
            "in the block's check's first round too"
        } else {
            "not in the block's check's first round"
        };
        out.push_str(&format!(
            "  session {session} ({set}), of call{} {}: {checked}\n",
            if calls.len() == 1 { "" } else { "s" },
            calls.join(", ")
        ));
    }
    Ok(out)
}
