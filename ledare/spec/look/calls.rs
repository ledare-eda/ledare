// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! A test's query's calls (proposals/looks.md, step 4; "A query of what the
//! block simulates"): the calls of the spec's pool that it exports, so that
//! the check, the plan's listing and the tables choose alike, each through
//! [`chosen_calls`], which refuses what the look's check refuses of its
//! queries of tests and chooses by what it holds them to (`crate::selected`).
//!
//! A test's calls are the conditions that `crate::selected` chooses: of
//! those that the pool runs, on its netlist and its PDK
//! (`plan::effective_test`'s run indices, which a subset after layout
//! narrows), each that agrees with a condition of a branch of `where` on the
//! axes that the branch names, every one without a `where`, each by its
//! place in the test's full list, as the call's id counts it. Of each, each
//! of the test's measures, `measure` keeping one, and each sample or case
//! of a measure's population, the planner's own (`effective_samples`,
//! `conditions::monte_carlo`, `gradients`), `seeds` keeping those samples
//! of a Monte Carlo population, a call of no population and a gradient's
//! case kept. Each call has its condition as written and as simulated,
//! which differ where its instance states `at = pvt(...)`.

use std::collections::HashMap;

use pdk_rust_proto::ledare::Pdk;
use spec_fixtures::conditions::{Condition, gradients, monte_carlo, overridden};
use spec_fixtures::load::Loaded;
use spec_format::model::{Bench, Look, Query, Spec, Test, measure, query};
use spec_format::{At, Formulas};
use spec_runner::plan::effective_samples;

use crate::{Fault, Pool, selected};

/// A call of a test's that a query exports.
#[derive(Clone, Debug, PartialEq)]
pub struct Call {
    /// The runner's id of it, `<test>/<index>/<measure>/<sample>`.
    pub id: String,
    pub test: String,
    /// Its condition's place in the test's full list of conditions.
    pub index: usize,
    /// Its measure, by its label.
    pub measure: String,
    /// Its place in its measure's population: a sample's, from 0, or a
    /// gradient's case's; 0 of no population.
    pub sample: usize,
    /// Its condition as the spec writes it.
    pub written: Condition,
    /// Its condition as its pool simulated it: the population's member, at
    /// its instance's own condition where it states one.
    pub simulated: Condition,
    /// Its Monte Carlo sample, from 1; none of a call of no population and
    /// of a gradient's case.
    pub seed: Option<u32>,
}

/// A test's query and the calls that it exports.
#[derive(Clone, Debug)]
pub struct Chosen<'l> {
    pub query: &'l Query,
    pub test: &'l Test,
    pub calls: Vec<Call>,
}

/// The spec and the bench that a look's test's queries read.
#[derive(Clone, Copy)]
pub struct Read<'l> {
    pub spec: &'l Spec,
    pub bench: &'l Bench,
    /// The spec's formulas, and its file as an error names it.
    pub formulas: &'l Formulas,
    pub spec_file: &'l str,
}

impl<'l> Read<'l> {
    /// What `loaded` reads.
    pub fn of(loaded: &'l Loaded) -> Read<'l> {
        Read {
            spec: &loaded.spec,
            bench: &loaded.bench,
            formulas: &loaded.spec_formulas,
            spec_file: &loaded.spec_file,
        }
    }
}

/// The calls that each of `look`'s queries of a test exports, of the spec's
/// pool that it reads, of `read`, on `pdk`, after layout where `extracted`,
/// which runs what `pool` says of the spec's tests; and every fault of its
/// queries of tests that the look's check gives (`crate::chosen`), and of a
/// query's `seeds`, a sample that no population of its calls has. A query
/// that faults is given no calls.
pub fn chosen_calls<'l>(
    look: &'l Look,
    read: Read<'l>,
    pdk: &Pdk,
    extracted: bool,
    pool: &Pool,
) -> (Vec<Chosen<'l>>, Vec<Fault>) {
    let found = selected(
        look,
        read.spec,
        read.formulas,
        read.spec_file,
        pdk,
        extracted,
        pool,
    );
    let (chosen, seeds) = calls_of(look, read, pdk, extracted, &found.conditions);
    let mut faults = found.faults;
    faults.extend(seeds);
    (chosen, faults)
}

/// The calls of each of `look`'s queries of a test at each of its
/// conditions in `conditions`, by the query's name, its index in the test's
/// full list and the condition as the spec writes it (`crate::selected`):
/// each measure's, `measure` keeping one, and each of its population's,
/// `seeds` keeping those samples of a Monte Carlo population; and every
/// fault of a query's `seeds`. A query that has none in `conditions` is
/// skipped.
fn calls_of<'l>(
    look: &'l Look,
    read: Read<'l>,
    pdk: &Pdk,
    extracted: bool,
    conditions: &HashMap<String, Vec<(usize, Condition)>>,
) -> (Vec<Chosen<'l>>, Vec<Fault>) {
    let mut chosen = Vec::new();
    let mut faults = Vec::new();
    for asked in &look.queries {
        let Some(query::Source::Test(named)) = &asked.source else {
            continue;
        };
        let Some(test) = read
            .spec
            .tests
            .iter()
            .find(|found| found.name == named.name)
        else {
            continue;
        };
        let Some(chosen_conditions) = conditions.get(&asked.name) else {
            continue;
        };
        let seeds: Option<&[u32]> = asked.seeds.as_option().map(|seeds| seeds.values.as_slice());
        let mut calls = Vec::new();
        let mut populated = false;
        for (index, written) in chosen_conditions {
            let index = *index;
            for found in &test.measures {
                if asked
                    .measure
                    .as_option()
                    .is_some_and(|kept| kept.name != found.name)
                {
                    continue;
                }
                let instance = read
                    .bench
                    .measurements
                    .iter()
                    .find(|instance| instance.name == found.instance.name);
                let population = match &found.population {
                    Some(measure::Population::MonteCarlo(population)) => {
                        populated = true;
                        let samples = effective_samples(test, found, extracted, &pdk.name)
                            .unwrap_or(population.samples);
                        monte_carlo(written, samples)
                    }
                    Some(measure::Population::Gradients(_)) => gradients(written),
                    None => vec![written.clone()],
                };
                for (sample, at) in population.iter().enumerate() {
                    let seed = (at.sample > 0).then_some(at.sample);
                    if let (Some(seeds), Some(seed)) = (seeds, seed)
                        && !seeds.contains(&seed)
                    {
                        continue;
                    }
                    let simulated = match instance.and_then(|instance| instance.at.as_option()) {
                        Some(over) => overridden(at, over),
                        None => at.clone(),
                    };
                    calls.push(Call {
                        id: format!("{}/{index}/{}/{sample}", test.name, found.name),
                        test: test.name.clone(),
                        index,
                        measure: found.name.clone(),
                        sample,
                        written: written.clone(),
                        simulated,
                        seed,
                    });
                }
            }
        }
        if let Some(seeds) = asked.seeds.as_option() {
            let place = At::of(&seeds.place);
            if !populated {
                faults.push((
                    place,
                    format!(
                        "query {}'s seeds keep samples of a Monte Carlo population, and test {}'s measures that it exports measure none",
                        asked.name, test.name
                    ),
                ));
            } else {
                for seed in &seeds.values {
                    if !calls.iter().any(|call| call.seed == Some(*seed)) {
                        faults.push((
                            place,
                            format!(
                                "query {}'s seeds keep sample {seed}, which no population of its calls has: a seed that matches no call is refused, so that a look can't come back empty by a misspelling",
                                asked.name
                            ),
                        ));
                    }
                }
            }
        }
        chosen.push(Chosen {
            query: asked,
            test,
            calls,
        });
    }
    (chosen, faults)
}

/// `condition` as a line says it: its corner, its passive corner, its
/// temperature, its supply, each axis of the block's own, its gradient and
/// its sample.
pub fn shown(condition: &Condition) -> String {
    let mut parts = vec![
        format!("corner {}", condition.corner),
        format!("passive corner {}", condition.passive_corner),
        format!("{} degC", condition.temperature_c),
        format!("supply {} of the nominal", condition.supply_scale),
    ];
    for (name, value, unit) in &condition.values {
        parts.push(format!("{name} {value} {unit}"));
    }
    if let Some(gradient) = gradient(condition) {
        parts.push(format!("gradient {gradient}"));
    }
    if condition.sample > 0 {
        parts.push(format!("sample {}", condition.sample));
    }
    parts.join(", ")
}

/// A condition's gradient as a table and a line write it, `threshold of
/// nmos along (1, 0), 0.001 V/m`; none where it has none.
pub fn gradient(condition: &Condition) -> Option<String> {
    let found = condition.gradient.as_ref()?;
    let unit = if found.parameter == "threshold" {
        "V/m"
    } else {
        "1/m"
    };
    Some(format!(
        "{} of {} along ({}, {}), {} {unit}",
        found.parameter,
        found.polarity,
        found.dx,
        found.dy,
        ledare_literals::float(found.size)
    ))
}
