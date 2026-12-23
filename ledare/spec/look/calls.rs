// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! A test's query's calls (proposals/done/looks.md, step 4; "A query of what the
//! block simulates"): the calls of the spec's pool that it exports, so that
//! the check, the plan's listing and the tables choose alike, each through
//! [`chosen_calls`], which refuses what the look's check refuses of its
//! queries of tests and chooses by what it holds them to (`crate::selected`).
//! And a query's calls that simulates, of the look's own pool (step 8): its
//! test as `spec_lowered` lowers it, each condition of its conditions as the
//! runner resolves them, each by its place among them, and each measure and
//! sample of it as of a test's, `<query>/<index>/<measure>/<sample>`, which
//! is the id that the pool's planner gives it; its `seeds` keep the samples
//! that the pool plans (`spec_runner::plan::plan_kept`), as they keep those
//! of a test's query that it exports.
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
//! which differ where its instance states `at = pvt(...)`, and of a
//! population that says which devices draw mismatch (`only`, `without`),
//! each sample's mask, as the planner gives it (`Mask::of`). A wiring
//! ablation's population is its cases, as the planner has them
//! (`spec_wiring_cases`).

use pdk_rust_proto::ledare::Pdk;
use spec_fixtures::conditions::{
    Condition, Mask, ablated, ablation_words, gradients, monte_carlo, overridden, supply_cap,
};
use spec_fixtures::load::Loaded;
use spec_format::model::{Bench, Look, Query, Spec, Test, measure, query};
use spec_format::{At, Formulas};
use spec_lowered::refused_seeds;
use spec_runner::compile;
use spec_runner::plan::{effective_samples, effective_test};
use spec_wiring_cases::{Cases, Measured, case_name};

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
    /// gradient's case's or a wiring ablation's; 0 of no population.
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

impl Call {
    /// Why `planned`, the condition of a simulation that its pool planned of it,
    /// is of another case of its wiring ablation, naming both; none where it is
    /// of the same. It is asked wherever the case stands beside what was
    /// simulated, as nothing else would show a figure under another's name.
    pub fn another_case(&self, planned: &compile::Condition) -> Option<String> {
        let (own, planned) = (
            self.simulated.ablation.as_ref(),
            planned.wiring_ablation.as_option(),
        );
        if own == planned {
            return None;
        }
        let (own, planned) = (case_name(own), case_name(planned));
        let nets = if own == planned { " of other nets" } else { "" };
        Some(format!(
            "call {} is of the case {own}, and its pool planned it as {planned}{nets}, whose figures it would show",
            self.id
        ))
    }
}

/// A query and the calls that it exports: a test's query, of the spec's
/// pool, or a query that simulates, of the look's own.
#[derive(Clone, Debug)]
pub struct Chosen<'l> {
    pub query: &'l Query,
    /// The test whose calls it exports: of a test's query the spec's, and
    /// of a query that simulates the test that it is lowered to
    /// (`spec_lowered`), which is named as the query.
    pub test: &'l Test,
    /// Whether its calls are of the look's own pool, of a query that
    /// simulates.
    pub own: bool,
    /// Each of its measures that is a wiring ablation, by its label, with its
    /// cases, each by its place, which its calls have (`Call::sample`).
    pub ablated: Vec<(&'l str, &'l Measured)>,
    pub calls: Vec<Call>,
}

/// What a look's queries that simulate are lowered to (`spec_lowered`): a
/// test of each, of the look's formulas, the bench that their measures
/// read, the block's with the instances that the look alters or writes
/// whole held beside its own, and the look's file, as an error names it.
#[derive(Clone, Copy)]
pub struct Own<'l> {
    pub spec: &'l Spec,
    pub formulas: &'l Formulas,
    pub bench: &'l Bench,
    pub file: &'l str,
    pub cases: &'l Cases,
}

/// The spec and the bench that a look's test's queries read, and its
/// queries that simulate as they are lowered.
#[derive(Clone, Copy)]
pub struct Read<'l> {
    pub spec: &'l Spec,
    pub bench: &'l Bench,
    /// The spec's formulas, and its file as an error names it.
    pub formulas: &'l Formulas,
    pub spec_file: &'l str,
    pub own: Own<'l>,
}

impl<'l> Read<'l> {
    /// What `loaded` reads, and `own`, the look's queries that simulate.
    pub fn of(loaded: &'l Loaded, own: Own<'l>) -> Read<'l> {
        Read {
            spec: &loaded.spec,
            bench: &loaded.bench,
            formulas: &loaded.spec_formulas,
            spec_file: &loaded.spec_file,
            own,
        }
    }
}

/// The calls that each of `look`'s queries of a test exports, of the spec's
/// pool that it reads, of `read`, on `pdk`, after layout where `extracted`,
/// which runs what `pool` says of the spec's tests; the calls of each of its
/// queries that simulates, of the look's own pool, every condition of its
/// test as `read.own` lowers it; and every fault of its queries of tests
/// that the look's check gives (`crate::chosen`), of a query's conditions
/// that don't resolve, and of a query's `seeds`, a sample that no
/// population of its calls has. A query that faults is given no calls.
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
    let mut faults = found.faults;
    let mut asked_calls = Vec::new();
    for asked in &look.queries {
        match &asked.source {
            Some(query::Source::Test(named)) => {
                let test = read
                    .spec
                    .tests
                    .iter()
                    .find(|found| found.name == named.name);
                if let (Some(test), Some(conditions)) = (test, found.conditions.get(&asked.name)) {
                    asked_calls.push((asked, test, false, conditions.clone()));
                }
            }
            Some(query::Source::Simulate(_)) => {
                // A query that `spec_lowered` refuses has no test.
                let Some(test) = read
                    .own
                    .spec
                    .tests
                    .iter()
                    .find(|found| found.name == asked.name)
                else {
                    continue;
                };
                // Every condition of its conditions, as its pool runs them,
                // which no `after_layout` narrows.
                match effective_test(test, read.own.formulas, read.own.file, pdk, extracted) {
                    Ok(effective) => {
                        let conditions = effective
                            .run_indices
                            .iter()
                            .map(|&index| (index, effective.full_conditions[index].clone()))
                            .collect();
                        asked_calls.push((asked, test, true, conditions));
                    }
                    Err(why) => {
                        faults.push((At::of(&asked.place), format!("query {}: {why}", asked.name)))
                    }
                }
            }
            _ => {}
        }
    }
    let (chosen, seeds) = calls_of(read, pdk, extracted, asked_calls);
    faults.extend(seeds);
    (chosen, faults)
}

/// The calls of each query of `asked`, its test, whether it is of the
/// look's own pool, and each of its test's conditions that it exports, by
/// its index in the test's full list and the condition as the test writes
/// it (`crate::selected`, or every one of a query that simulates): each
/// measure's, `measure` keeping one, and each of its population's, `seeds`
/// keeping those samples of a Monte Carlo population; and every fault of a
/// query's `seeds`.
#[allow(clippy::type_complexity)]
fn calls_of<'l>(
    read: Read<'l>,
    pdk: &Pdk,
    extracted: bool,
    asked: Vec<(&'l Query, &'l Test, bool, Vec<(usize, Condition)>)>,
) -> (Vec<Chosen<'l>>, Vec<Fault>) {
    let mut chosen = Vec::new();
    let mut faults = Vec::new();
    let cap = match supply_cap(pdk) {
        Ok(cap) => cap,
        Err(why) => {
            faults.push((None, why));
            return (chosen, faults);
        }
    };
    for (asked, test, own, chosen_conditions) in asked {
        let seeds: Option<&[u32]> = asked.seeds.as_option().map(|seeds| seeds.values.as_slice());
        let mut calls = Vec::new();
        let cases: Vec<(&str, &Measured)> = (test.measures.iter())
            .filter(|_| own)
            .filter_map(|found| {
                let cases = (read.own.cases).get(&(test.name.clone(), found.name.clone()))?;
                Some((found.name.as_str(), cases))
            })
            .collect();
        for (index, written) in &chosen_conditions {
            let index = *index;
            for found in &test.measures {
                if asked
                    .measure
                    .as_option()
                    .is_some_and(|kept| kept.name != found.name)
                {
                    continue;
                }
                // A query that simulates reads the bench as it is lowered,
                // with the instances that it alters or writes whole.
                let bench = if own { read.own.bench } else { read.bench };
                let instance = bench
                    .measurements
                    .iter()
                    .find(|instance| instance.name == found.instance.name);
                let population = match &found.population {
                    Some(measure::Population::MonteCarlo(population)) => {
                        let samples = effective_samples(test, found, extracted, &pdk.name)
                            .unwrap_or(population.samples);
                        monte_carlo(written, samples, Mask::of(population).as_ref())
                    }
                    Some(measure::Population::Gradients(_)) => gradients(written),
                    None => match cases.iter().find(|(measure, _)| *measure == found.name) {
                        Some((_, found)) => ablated(written, &found.ablations()),
                        None => vec![written.clone()],
                    },
                };
                for (sample, at) in population.iter().enumerate() {
                    let seed = (at.sample > 0).then_some(at.sample);
                    if let (Some(seeds), Some(seed)) = (seeds, seed)
                        && !seeds.contains(&seed)
                    {
                        continue;
                    }
                    let simulated = match instance.and_then(|instance| instance.at.as_option()) {
                        Some(over) => overridden(at, over, cap.as_ref()),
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
        // A test's query's seeds, held to the populations of the measures
        // that it exports, as the pool runs them, by the check that
        // `spec_lowered` holds a query's that simulates to before anything
        // plans, so that a query of the look's own reaches here only where
        // its seeds hold.
        if let Some(seeds) = asked.seeds.as_option()
            && !own
        {
            let samples: Vec<u32> = test
                .measures
                .iter()
                .filter(|found| {
                    asked
                        .measure
                        .as_option()
                        .is_none_or(|kept| kept.name == found.name)
                })
                .filter_map(|found| match &found.population {
                    Some(measure::Population::MonteCarlo(population)) => Some(
                        effective_samples(test, found, extracted, &pdk.name)
                            .unwrap_or(population.samples),
                    ),
                    _ => None,
                })
                .collect();
            faults.extend(refused_seeds(
                &asked.name,
                seeds,
                &samples,
                &format!("test {}'s measures that it exports", test.name),
            ));
        }
        chosen.push(Chosen {
            query: asked,
            test,
            own,
            ablated: cases,
            calls,
        });
    }
    (chosen, faults)
}

/// `condition` as a line says it: its corner, its passive corner, its
/// temperature, its supply, each axis of the block's own, its gradient, its
/// sample and which devices it draws mismatch on, where its mask says, and
/// what a wiring ablation leaves out.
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
    match &condition.mask {
        Some(Mask::Only(paths)) => parts.push(format!("mismatch of {} alone", paths.join(" "))),
        Some(Mask::Without(paths)) => {
            parts.push(format!("mismatch of every device but {}", paths.join(" ")))
        }
        Some(Mask::None) => parts.push("mismatch of no device".to_string()),
        None => {}
    }
    if let Some(ablation) = &condition.ablation {
        parts.push(ablation_words(ablation));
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
