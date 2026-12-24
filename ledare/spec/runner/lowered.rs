// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! A look's queries that simulate, lowered to a spec's tests with no
//! expectations, which the planner's code plans in a pool of the look's own
//! (proposals/done/looks.md, step 8; "How the code is laid out"): the crate
//! `spec_lowered`, which `spec_runner plan` given a look and the look's
//! program both read, so that the calls that the pool plans and those that
//! the look's check, its plan's listing and its tables choose are one.
//!
//! Each query that states `simulate` is a test named as the query, at its
//! `conditions`, as a test's conditions are written, and of its measures,
//! each named by its label, or by its instance's name where it has none:
//! `bench().decisions` a measure of the instance, and `monte_carlo(...,
//! samples = 30)` a population of it, with the devices that it says draw
//! mismatch, `only` or `without`, which the planner gives each sample's
//! condition (proposals/done/mismatch_budget.md, "The look's part"). So a
//! call of a query of the look's own is `<query>/<index>/<measure>/<sample>`,
//! as a test's is `<test>/<index>/<measure>/<sample>`, its index its
//! condition's place in the query's conditions as the runner resolves them,
//! and the look's tables key it by the query and that id.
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
//! of a column's, which reads a plot's vector, a complex value's word or
//! another column's formula (`spec_format::columns`; proposals/done/looks.md,
//! step 13). The lowered tests are never read
//! or checked as a spec's, whose reader and structure refuse a test with no
//! expectations: the look's check holds the look before it is lowered.
//!
//! `altered(...)` and an instance written whole are each an instance of a
//! bench held in memory, beside the bench's own (`Lowered::instances`,
//! `Lowered::bench`), which a measure of the lowered test reads by its name,
//! `<query>.<label>` (step 9): the bench's instance as `spec_format::altered`
//! alters it, as the look's check types it, or the instance as the look
//! writes it. A bench's instance is named by an identifier, which holds no
//! dot, and a label is one too, so no name of one collides with the bench's
//! or with another's. Of each, the parts that are the look's
//! (`spec_format::Owned`, `Lowered::owned`) read the look's formulas, which
//! the lowered spec holds, and the rest the bench's, as the planner
//! evaluates them (`spec_runner::plan::plan_kept`).
//!
//! A query's column that reads a net inside the block under test of its
//! analyses' plots, `v(net("DUT/tail"))` or `v(extracted_net("DUT/tail.t1"))`,
//! a bare term or within an expression, itself or through a column formula,
//! saves it (`Lowered::saves`, step 9):
//! each of its calls' simulations, of every stage, saves it beside its
//! type's probes where its type doesn't probe it (`spec_runner::rounds::
//! gathered`). A query of the bias point, `keep_bias_point = True`, reads
//! the operating point that every simulation keeps, which holds the block's
//! nets, and saves none.
//!
//! A query's column that reads the current into a device's terminal inside
//! the block, `i(term("DUT/M1.d"))`, meters it (`Lowered::meters`, step 15): each
//! of its calls' simulations, of every stage, meters it with 0 V sources
//! that the deck compiler adds (`spec_runner::rounds::metering`). The
//! look's check refuses it of a query of the bias point, whose capture the
//! meters don't reach.
//!
//! A query's column that reads the voltage at a connection inside the block, a
//! device's terminal, `v(term("DUT/M1.g"))`, or an instance's port,
//! `v(port("DUT/X1.out"))`, reads it (`Lowered::readings`;
//! proposals/done/names_and_terminals.md, "In a look"): each of its calls'
//! simulations, of every stage, reads it where it is named
//! (`spec_runner::rounds::reading`). The look's check refuses it of a query of
//! the bias point, whose capture holds the block's nets alone.
//!
//! A measure that a look writes `wiring_ablation(...)` is lowered to one of no
//! population, and comes beside the tests (`Lowered::ablated`), as its cases
//! are the extraction's, which the look doesn't have: `spec_wiring_cases` makes
//! them of the block under test.

use std::collections::{BTreeMap, BTreeSet};

use spec_format::columns::{computed, value_formulas, vectors};
use spec_format::model::{
    Bench, Instance, Look, Measure, NetGroup, Query, Reference, Seeds, Spec, Test, measure, query,
    simulated,
};
use spec_format::{At, CURRENT, Owned, VOLTAGE, Vector, altered, look_tree};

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
    /// Of each test whose query's columns read a net inside the block under
    /// test of its analyses' plots, its schematic's or an extracted circuit's,
    /// by its name, those nets' paths, each once, sorted, `DUT/tail`: what each of its calls' simulations saves
    /// where its type doesn't probe it. Sorted, so that the order of the
    /// columns changes no simulation.
    pub saves: BTreeMap<String, Vec<String>>,
    /// Of each test whose query's columns read the current into a device's
    /// terminal inside the block under test of its analyses' plots, by its
    /// name, those terminals' paths, each once, sorted, `DUT/M1.d`: what
    /// each of its calls' simulations meters. Sorted, so that the order of
    /// the columns changes no simulation.
    pub meters: BTreeMap<String, Vec<String>>,
    /// Of each test whose query's columns read the voltage at a connection inside
    /// the block under test of its analyses' plots, by its name, those connections'
    /// paths, each once, sorted, `DUT/M1.g`, `DUT/X1.out`: what each of its
    /// calls' simulations reads where it is named. Sorted, so that the order
    /// of the columns changes no simulation.
    pub readings: BTreeMap<String, Vec<String>>,
    /// The instances of a bench held in memory that the tests' measures
    /// read beside the bench's own, each `altered(...)` or written whole, in
    /// the look's order, each named `<query>.<label>`.
    pub instances: Vec<Instance>,
    /// Of each of `instances`, by its name, the parts that are the look's,
    /// which read the look's formulas.
    pub owned: BTreeMap<String, Owned>,
    /// The measures that are wiring ablations, in the look's order.
    pub ablated: Vec<Ablated>,
}

/// A measure of a lowered test that is a wiring ablation.
#[derive(Clone, Debug, PartialEq)]
pub struct Ablated {
    pub test: String,
    pub measure: String,
    /// Its instance, by its name in `Lowered::bench`.
    pub instance: String,
    /// The classes of most capacitance that are a case each; none where every
    /// class is.
    pub largest: Option<usize>,
    /// Its groups of nets that count as one.
    pub together: Vec<NetGroup>,
    /// The nets inside the block under test that its query's columns read, of
    /// its analyses' plots or of its bias point, each path once, sorted.
    pub nets: Vec<String>,
    /// The devices' terminals and the blocks' ports there whose voltages they
    /// read, as `nets`.
    pub connections: Vec<String>,
    /// Where the look writes it.
    pub at: Option<At>,
}

impl Lowered {
    /// `bench` with the instances that the lowered tests read beside its
    /// own, after them.
    pub fn bench(&self, bench: &Bench) -> Bench {
        let mut found = bench.clone();
        found.measurements.extend(self.instances.iter().cloned());
        found
    }
}

/// The name of the instance held in memory of `label`, a measure of the
/// query named `query` that alters an instance or writes one whole: neither
/// a bench's instance's name nor a label holds a dot, so it is no bench
/// instance's name and no other measure's.
pub fn held_name(query: &str, label: &str) -> String {
    format!("{query}.{label}")
}

/// The paths inside the block under test that `asked`, a query of `look`,
/// reads of its analyses' plots, each once, sorted, so that the columns'
/// order changes no simulation: each net's voltage, `v(net("DUT/tail"))` or
/// `v(extracted_net("DUT/tail.t1"))`, that a column reads, itself or through
/// the column formulas that it reads (`spec_format::columns::computed`), a
/// bare term or within an expression; none of a query of the bias point,
/// which reads the operating point that every simulation keeps, which holds
/// them.
pub fn saved(look: &Look, asked: &Query) -> Vec<String> {
    vectors_of(look, asked, is_net)
}

/// Whether `found` is a net's voltage.
fn is_net(found: &Vector) -> bool {
    found.word == VOLTAGE && !found.kind.is_connection()
}

/// The connections inside the block under test whose voltages `asked`, a query of
/// `look`, reads of its analyses' plots, each once, sorted, so that the
/// columns' order changes no simulation: each voltage at a device's terminal,
/// `v(term("DUT/M1.g"))`, or an instance's port, `v(port("DUT/X1.out"))`, that a
/// column reads, itself or
/// through the column formulas that it reads, a bare term or within an
/// expression; none of a query of the bias point, whose capture holds the
/// block's nets alone, and which the look's check refuses.
pub fn read(look: &Look, asked: &Query) -> Vec<String> {
    vectors_of(look, asked, |found| {
        found.word == VOLTAGE && found.kind.is_connection()
    })
}

/// The paths inside the block under test of the vectors that `asked`, a query
/// of `look`, reads of its analyses' plots and that `read` takes, each once,
/// sorted; none of a query of the bias point.
fn vectors_of(look: &Look, asked: &Query, read: impl Fn(&Vector) -> bool) -> Vec<String> {
    if asked.keep_bias_point {
        return Vec::new();
    }
    inside(look, asked, read)
}

/// As [`vectors_of`], of a query of the bias point too.
fn inside(look: &Look, asked: &Query, read: impl Fn(&Vector) -> bool) -> Vec<String> {
    let mut found: BTreeSet<String> = BTreeSet::new();
    for step in computed(look, asked) {
        let Ok(converted) = look_tree(step.value) else {
            continue;
        };
        for vector in vectors(&converted.tree) {
            if vector.inside() && read(&vector) {
                found.insert(vector.name);
            }
        }
    }
    found.into_iter().collect()
}

/// The terminals of devices inside the block under test whose currents
/// `asked`, a query of `look`, reads of its analyses' plots, each once,
/// sorted, so that the columns' order changes no simulation: each current
/// of a connection's, `i(term("DUT/M1.d"))`, that a column reads, itself or through the
/// column formulas that it reads, a bare term or within an expression; none
/// of a query of the bias point, which plans no meter, as one can carry an
/// internal node of the block, the one that its connection was on, up to the
/// testbench, out of the block's nets by which the capture's terms are bound;
/// the look's check refuses it.
pub fn metered(look: &Look, asked: &Query) -> Vec<String> {
    vectors_of(look, asked, |found| found.word == CURRENT)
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
/// of conditions, the seeds that each keeps, the nets that each saves, the
/// terminals that each meters, the connections whose voltages each reads,
/// and the instances held in memory that their measures read, of `bench`, the
/// block's; or each measure of an instance that the bench lacks, which the
/// look's check refuses first, and each seed that no population of a
/// query's has (`refused_seeds`), at its place.
pub fn lowered(look: &Look, bench: &Bench) -> Result<Lowered, Vec<Refusal>> {
    let mut refusals = Vec::new();
    let mut tests = Vec::new();
    let mut seeds = BTreeMap::new();
    let mut saves = BTreeMap::new();
    let mut meters = BTreeMap::new();
    let mut readings = BTreeMap::new();
    let mut instances = Vec::new();
    let mut owned = BTreeMap::new();
    let mut ablated = Vec::new();
    let of_bench = |name: &str| bench.measurements.iter().find(|found| found.name == name);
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
        let saved = saved(look, asked);
        if !saved.is_empty() {
            saves.insert(asked.name.clone(), saved);
        }
        let terminals = metered(look, asked);
        if !terminals.is_empty() {
            meters.insert(asked.name.clone(), terminals);
        }
        let connections = read(look, asked);
        if !connections.is_empty() {
            readings.insert(asked.name.clone(), connections);
        }
        let mut measures = Vec::new();
        for found in &planned.measures {
            // The instance that the measure reads: the bench's, by its name,
            // or one held in memory, by its own.
            let instance = match &found.measure {
                Some(simulated::Measure::Instance(instance)) => Reference {
                    name: instance.name.clone(),
                    place: instance.place.clone(),
                    ..Default::default()
                },
                Some(simulated::Measure::Altered(changed)) => {
                    let label = measure_name(found, &changed.instance.name);
                    let Some(kept) = of_bench(&changed.instance.name) else {
                        refusals.push((
                            At::of(&changed.instance.place),
                            format!(
                                "query {}: {label} alters bench().{}, which the bench lacks",
                                asked.name, changed.instance.name
                            ),
                        ));
                        continue;
                    };
                    let name = held_name(&asked.name, label);
                    let (instance, parts) = altered(kept, changed, &name);
                    instances.push(instance);
                    owned.insert(name.clone(), parts);
                    Reference {
                        name,
                        place: found.place.clone(),
                        ..Default::default()
                    }
                }
                Some(simulated::Measure::Written(written)) => {
                    let name = held_name(&asked.name, measure_name(found, ""));
                    instances.push(Instance {
                        name: name.clone(),
                        ..(**written).clone()
                    });
                    owned.insert(name.clone(), Owned::whole());
                    Reference {
                        name,
                        place: found.place.clone(),
                        ..Default::default()
                    }
                }
                // A measure of no instance the look's structure refuses.
                None => continue,
            };
            let name = match &found.measure {
                Some(simulated::Measure::Instance(_)) => measure_name(found, &instance.name),
                _ => measure_name(found, ""),
            };
            if let Some(ablation) = found.wiring_ablation.as_option() {
                ablated.push(Ablated {
                    test: asked.name.clone(),
                    measure: name.to_string(),
                    instance: instance.name.clone(),
                    largest: (ablation.largest > 0).then_some(ablation.largest as usize),
                    together: ablation.together.clone(),
                    nets: inside(look, asked, is_net),
                    connections: read(look, asked),
                    at: At::of(&ablation.place),
                });
            }
            measures.push(Measure {
                name: name.to_string(),
                place: found.place.clone(),
                instance: instance.into(),
                // Its mask with it, which a spec's population, read as a
                // spec, never carries.
                population: found.monte_carlo.as_option().map(|population| {
                    measure::Population::MonteCarlo(Box::new(population.clone()))
                }),
                ..Default::default()
            });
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
        formulas: value_formulas(&look.formulas),
        tests,
        ..Default::default()
    };
    Ok(Lowered {
        spec,
        seeds,
        saves,
        meters,
        readings,
        instances,
        owned,
        ablated,
    })
}

#[cfg(test)]
#[path = "lowered_tests.rs"]
mod tests;
