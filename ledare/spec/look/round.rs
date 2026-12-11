// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! What a pool's first planning round shows of a look's test's queries
//! (proposals/looks.md, step 4; "The target"): each call's simulations of
//! the first stage, by its id, of the schematic's spec pool, with their
//! analyses and their probes, which the look's check holds each query's
//! columns and window to, and which `<name>_plan` lists.
//!
//! A call that the round doesn't plan, of a test that the check before
//! layout leaves to the check after it, is held when the tables are
//! written, and so is what a search plans after its first stage.

use std::collections::{BTreeMap, BTreeSet};

use quantity_rust_proto::ledare::Quantity;
use simulations_rust_proto::ledare::sim::{StageSimulation, StageSimulations};
use spec_fixtures::conditions::Condition;
use spec_format::At;
use spec_format::model::Query;
use spec_runner::compile::analysis::Kind;
use spec_runner::compile::{Analysis, Simulation};
use spec_runner::stages::role;

use crate::Fault;
use crate::calls::{Chosen, shown};
use crate::terms::{Window, terms};

/// A first round's simulations, by the call that planned them, each with
/// its place among its call's.
pub struct Round<'r> {
    by_call: BTreeMap<&'r str, Vec<&'r Simulation>>,
}

impl<'r> Round<'r> {
    /// The round of `simulations`, its stage's file.
    pub fn of(simulations: &'r StageSimulations) -> Round<'r> {
        let mut by_call: BTreeMap<&str, Vec<&Simulation>> = BTreeMap::new();
        for planned in &simulations.simulations {
            let StageSimulation {
                invocation,
                simulation,
                ..
            } = planned;
            if let Some(simulation) = simulation.as_option() {
                by_call
                    .entry(invocation.as_str())
                    .or_default()
                    .push(simulation);
            }
        }
        Round { by_call }
    }

    /// The simulations that the call `id` planned, in their order; none of
    /// a call that the round doesn't plan.
    pub fn of_call(&self, id: &str) -> Option<&[&'r Simulation]> {
        self.by_call.get(id).map(Vec::as_slice)
    }
}

/// Each fault of `chosen`'s queries that `round`, the schematic's spec
/// pool's first planning round, shows: a term inside the block that a
/// call's simulation doesn't save, columns of calls that run noise alone,
/// and a window of another axis than a call's analysis's, each at its
/// query; a query's window at a call's condition as `window` gives it.
/// Of a query of the bias point, none, as it reads no analysis's plot.
pub fn held(
    chosen: &[Chosen],
    round: &Round,
    window: impl Fn(&Query, &Condition) -> Result<Option<Window>, String>,
) -> Vec<Fault> {
    let mut faults = Vec::new();
    for asked in chosen {
        let query = asked.query;
        // A query of the bias point reads the operating point that every
        // simulation keeps, which holds more nets than an analysis's plot,
        // by a rule of its own, found by the stage's index's bindings,
        // which the tables hold when they are written (proposals/looks.md,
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
        let columns = terms(query);
        for call in &asked.calls {
            let Some(simulations) = round.of_call(&call.id) else {
                continue;
            };
            let roles: Vec<&str> = simulations
                .iter()
                .flat_map(|simulation| simulation.analyses.iter())
                .filter_map(|analysis| role(analysis).ok())
                .collect();
            if !columns.is_empty() && roles.iter().all(|found| *found == "noise") {
                fault(
                    "noise".to_string(),
                    format!(
                        "it states columns, and call {} runs noise alone, whose spectra and totals hold no vector that a term names: state no columns, which gives its calls and figures",
                        call.id
                    ),
                );
                continue;
            }
            for (position, simulation) in simulations.iter().enumerate() {
                let reads = simulation
                    .analyses
                    .iter()
                    .any(|analysis| role(analysis).is_ok_and(|found| found != "noise"));
                if !reads {
                    continue;
                }
                for term in columns.iter().filter(|term| term.inside()) {
                    if !simulation.probes.contains(&term.name) {
                        let probes = if simulation.probes.is_empty() {
                            "none".to_string()
                        } else {
                            simulation.probes.join(", ")
                        };
                        fault(
                            term.column(),
                            format!(
                                "call {}'s simulation {position} of stage 0 saves no {}: its type probes {probes}; a query that simulates can save it (proposals/looks.md, step 9)",
                                call.id,
                                term.column()
                            ),
                        );
                    }
                }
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

/// An analysis as `<name>_plan` lists it.
fn analysis(found: &Analysis) -> String {
    match &found.kind {
        Some(Kind::Op(_)) => "op".to_string(),
        Some(Kind::Dc(dc)) => format!(
            "dc of {} from {} to {} in steps of {}",
            dc.source,
            quantity(dc.start.as_option()),
            quantity(dc.stop.as_option()),
            quantity(dc.step.as_option())
        ),
        Some(Kind::Ac(ac)) => format!(
            "ac from {} to {}, {} points a decade",
            quantity(ac.start.as_option()),
            quantity(ac.stop.as_option()),
            ac.points_per_decade
        ),
        Some(Kind::Tran(tran)) => format!(
            "tran to {} in steps of {}",
            quantity(tran.stop.as_option()),
            quantity(tran.step.as_option())
        ),
        Some(Kind::Noise(noise)) => format!(
            "noise of {} from {}, {} to {}",
            noise.output,
            noise.source,
            quantity(noise.start.as_option()),
            quantity(noise.stop.as_option())
        ),
        None => "an analysis of no kind".to_string(),
    }
}

/// `<name>_plan`'s listing of `chosen`'s queries of `round`, a pool's first
/// planning round of `netlist`'s, `schematic` or `extracted`: each call
/// with its id and its condition as written and as simulated, and its
/// simulations of the first stage, their analyses and probes. A search's
/// later stages are known only once it runs.
pub fn listing(chosen: &[Chosen], round: &Round, netlist: &str) -> String {
    let mut out = String::new();
    for asked in chosen {
        out.push_str(&format!(
            "query {}: test {}, the spec's pool of the {netlist} netlist, {} call{}\n",
            asked.query.name,
            asked.test.name,
            asked.calls.len(),
            if asked.calls.len() == 1 { "" } else { "s" }
        ));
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
            out.push_str(&format!(
                "    stage 0: {} simulation{}; a search's later stages are planned as it runs\n",
                simulations.len(),
                if simulations.len() == 1 { "" } else { "s" }
            ));
            for (place, simulation) in simulations.iter().enumerate() {
                let analyses: Vec<String> = simulation.analyses.iter().map(analysis).collect();
                let probes = if simulation.probes.is_empty() {
                    "none".to_string()
                } else {
                    simulation.probes.join(", ")
                };
                out.push_str(&format!(
                    "      simulation {place}: {}; probes {probes}\n",
                    analyses.join(", then ")
                ));
            }
        }
    }
    out
}
