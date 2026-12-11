// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! A look's queries that simulate, lowered to a spec's tests with no
//! expectations, which the planner's code plans in a pool of the look's own
//! (proposals/looks.md, step 8; "How the code is laid out"): the crate
//! `spec_lowered`, which `spec_runner plan` given a look and the look's
//! program both read, so that the calls that the pool plans and those that
//! the look's check, its plan's listing and its tables choose are one.
//!
//! Each query that states `simulate` is a test named as the query, at its
//! `conditions`, as a test's conditions are written, and of its measures,
//! each named by its label, or by its instance's name where it has none:
//! `bench().decisions` a measure of the instance, and `monte_carlo(...,
//! samples = 30)` a population of it. So a call of a query of the look's
//! own is `<query>/<index>/<measure>/<sample>`, as a test's is
//! `<test>/<index>/<measure>/<sample>`, its index its condition's place in
//! the query's conditions as the runner resolves them, and the look's
//! tables key it by the query and that id.
//!
//! A query's `seeds` choose the samples of each Monte Carlo population that
//! the pool plans, each planned whole, every stage of its search, and each
//! by its place in the whole population, which its id keeps: seed 17 is
//! sample 16 of `monte_carlo(..., samples = 30)`, whose session is the PDK's
//! chunk of seeds that holds it, as the check's is; a call of no population
//! is planned whatever its seeds. A query without `seeds` plans every
//! sample. So the lowered tests come with the seeds that each keeps
//! (`Lowered::seeds`), which the planner is given beside them
//! (`spec_runner::plan::plan_kept`). A seed that no population of the
//! query's has is refused, before anything plans, in the words of the
//! look's check of a test's query's (`refused_seeds`).
//!
//! The lowered spec's formulas are the look's of values and of conditions,
//! which its tests' conditions and the planner's expressions read, and none
//! that reads a plot's vector, a column's. The lowered tests are never read
//! or checked as a spec's, whose reader and structure refuse a test with no
//! expectations: the look's check holds the look before it is lowered.
//!
//! `altered(...)` and an instance written whole are refused, as a pool of
//! the look's own plans them from step 9 of the proposal on.

use std::collections::BTreeMap;

use spec_format::model::{
    Formula, Look, Measure, Reference, Seeds, Spec, Test, formula, measure, query, simulated,
};
use spec_format::{At, tree};

/// A place in a look and what is refused there.
pub type Refusal = (Option<At>, String);

/// A look's queries that simulate, lowered.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Lowered {
    /// A test of each, in their order, beside the look's formulas of values
    /// and of conditions.
    pub spec: Spec,
    /// Of each test whose query states `seeds`, by its name, the seeds that
    /// it keeps, in its order: the samples of each Monte Carlo population
    /// that the pool plans, which a query without them plans each of.
    pub seeds: BTreeMap<String, Vec<u32>>,
}

/// Whether `bound`, a look's formula, is one that a spec's formulas hold:
/// of conditions, or of a value that no plot's vector reads.
fn of_a_spec(bound: &Formula) -> bool {
    match &bound.value {
        Some(formula::Value::Expression(expression)) => tree(expression, false).is_ok(),
        _ => true,
    }
}

/// Each refusal of `seeds`, those of the query named `query`, of the Monte
/// Carlo populations of the measures that its calls are of, each its count
/// of samples, `samples`, the measures as `measures` names them for a
/// message: of no population, that they measure none; else each seed that
/// no population has, sample *k* seed *k*, so that a look can't come back
/// empty by a misspelling. The look's check holds a test's query's seeds by
/// it, and `lowered` a query's that simulates, which `spec_runner plan
/// --look` refuses so before it plans.
pub fn refused_seeds(query: &str, seeds: &Seeds, samples: &[u32], measures: &str) -> Vec<Refusal> {
    let at = At::of(&seeds.place);
    let Some(&most) = samples.iter().max() else {
        return vec![(
            at,
            format!(
                "query {query}'s seeds keep samples of a Monte Carlo population, and {measures} measure none"
            ),
        )];
    };
    seeds
        .values
        .iter()
        .filter(|&&seed| seed == 0 || seed > most)
        .map(|seed| {
            (
                at,
                format!(
                    "query {query}'s seeds keep sample {seed}, which no population of its calls has: a seed that matches no call is refused, so that a look can't come back empty by a misspelling"
                ),
            )
        })
        .collect()
}

/// The name that a call's id gives `planned`, a measure of a query that
/// simulates: its label, or its instance's name where it has none.
fn measure_name<'m>(planned: &'m spec_format::model::Simulated, instance: &'m str) -> &'m str {
    if planned.name.is_empty() {
        instance
    } else {
        &planned.name
    }
}

/// `look`'s queries that state `simulate`, each a test of the spec that
/// this returns, in their order, beside the look's formulas of values and
/// of conditions, and the seeds that each keeps; or each measure that a
/// pool of the look's own doesn't plan yet, and each seed that no
/// population of a query's has (`refused_seeds`), at its place.
pub fn lowered(look: &Look) -> Result<Lowered, Vec<Refusal>> {
    let mut refusals = Vec::new();
    let mut tests = Vec::new();
    let mut seeds = BTreeMap::new();
    for asked in &look.queries {
        let Some(query::Source::Simulate(planned)) = &asked.source else {
            continue;
        };
        if let Some(kept) = asked.seeds.as_option() {
            let samples: Vec<u32> = planned
                .measures
                .iter()
                .filter_map(|found| found.monte_carlo.as_option())
                .map(|population| population.samples)
                .collect();
            refusals.extend(refused_seeds(&asked.name, kept, &samples, "its measures"));
            seeds.insert(asked.name.clone(), kept.values.clone());
        }
        let mut measures = Vec::new();
        for found in &planned.measures {
            let at = At::of(&found.place);
            match &found.measure {
                Some(simulated::Measure::Instance(instance)) => measures.push(Measure {
                    name: measure_name(found, &instance.name).to_string(),
                    place: found.place.clone(),
                    instance: Reference {
                        name: instance.name.clone(),
                        place: instance.place.clone(),
                        ..Default::default()
                    }
                    .into(),
                    population: found
                        .monte_carlo
                        .as_option()
                        .map(|population| measure::Population::MonteCarlo(Box::new(population.clone()))),
                    ..Default::default()
                }),
                Some(simulated::Measure::Altered(altered)) => refusals.push((
                    at,
                    format!(
                        "query {}: {} alters bench().{}, which a pool of the look's own plans from step 9 of proposals/looks.md on: measure bench().{} as the bench writes it",
                        asked.name,
                        measure_name(found, &altered.instance.name),
                        altered.instance.name,
                        altered.instance.name
                    ),
                )),
                Some(simulated::Measure::Written(_)) => refusals.push((
                    at,
                    format!(
                        "query {}: {} is an instance written whole, which a pool of the look's own plans from step 9 of proposals/looks.md on: measure an instance of the bench, as bench().<name>",
                        asked.name,
                        measure_name(found, "")
                    ),
                )),
                // A measure of no instance the look's structure refuses.
                None => {}
            }
        }
        let conditions = asked.conditions.as_option();
        tests.push(Test {
            name: asked.name.clone(),
            place: asked.place.clone(),
            conditions: conditions
                .map(|found| found.axes.clone())
                .unwrap_or_default(),
            added: conditions
                .map(|found| found.added.clone())
                .unwrap_or_default(),
            measures,
            doc: asked.doc.clone(),
            ..Default::default()
        });
    }
    if !refusals.is_empty() {
        return Err(refusals);
    }
    let spec = Spec {
        formulas: look
            .formulas
            .iter()
            .filter(|bound| of_a_spec(bound))
            .cloned()
            .collect(),
        tests,
        ..Default::default()
    };
    Ok(Lowered { spec, seeds })
}

#[cfg(test)]
#[path = "lowered_tests.rs"]
mod tests;
