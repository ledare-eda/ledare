// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The look's program's crate, `spec_look` (proposals/looks.md, step 3; "How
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
//!   look's tables, which read that netlist (proposals/looks.md, step 4), and
//!   the check says so; an activity's, whose circuit is never extracted, is
//!   refused.
//!
//! What needs a pool's planning round, a type's probes and the kinds of
//! analysis that a query's calls run, the steps that plan one check.

use std::collections::HashMap;

use circuit_rust_proto::ledare::{Module, Package, module};
use pdk_rust_proto::ledare::Pdk;
use spec_fixtures::conditions::{Condition, resolve};
use spec_fixtures::load::{Block, Text, loaded};
use spec_format::axes::TestAxes;
use spec_format::model::Axis;
use spec_format::model::{Look, Spec, measure, query};
use spec_format::{
    At, Diagnostic, Expanded, Factor, File, Formulas, Inside, Sources, VOLTAGE, check_look,
    read_look,
};
use spec_runner::plan::{checked, effective_test};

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

/// Checks `look`, a look's text, against `bench` and `spec`, its block's,
/// and `block`, what the block's spec check reads of it before its
/// children's forms are spliced into it, where `spliced` says that its pool
/// splices them, its target stating `sources`, and its queries of tests
/// reading `pool`: each path that the check leaves to the look's tables, as
/// a reader sees it in the look's text; or every diagnostic, each as a
/// reader sees it in its file.
pub fn check(
    look: Text,
    bench: Text,
    spec: Text,
    block: Block,
    sources: Sources,
    spliced: bool,
    pool: &Pool,
) -> Result<Vec<String>, Vec<String>> {
    let loaded = loaded(bench, spec, block)?;
    let render = |diagnostics: &[Diagnostic]| -> Vec<String> {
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
    };
    let read = read_look(look.text).map_err(|errors| render(&errors))?;
    let found = check_look(&read, &loaded.bench, &loaded.spec, &loaded.schema, sources);
    if !found.diagnostics.is_empty() {
        return Err(render(&found.diagnostics));
    }
    let pdk = loaded
        .block
        .pdk
        .as_option()
        .ok_or_else(|| vec!["the block under test names no PDK".to_string()])?;
    let mut faults = chosen(
        &read,
        &loaded.spec,
        &loaded.spec_formulas,
        &loaded.spec_file,
        pdk,
        sources.postlayout,
        pool,
    );
    let schematic = loaded
        .block
        .schematic
        .as_option()
        .or_else(|| {
            loaded
                .block
                .dut
                .as_option()
                .and_then(|dut| dut.testbench.as_option())
        })
        .ok_or_else(|| vec!["the block under test has no schematic".to_string()])?;
    // A query whose pool reads another netlist than the schematic, of a
    // test or one that simulates, after layout or of a block whose
    // children's forms its pool splices in; never an activity's.
    let elsewhere = |found: &Inside| {
        (sources.postlayout || spliced)
            && read.queries.iter().any(|asked| {
                asked.name == found.query
                    && !matches!(asked.source, Some(query::Source::Activity(_)))
            })
    };
    let walk = walked(&found.inside, schematic, &elsewhere);
    faults.extend(walk.faults);
    let placed = |faults: Vec<Fault>| -> Vec<Diagnostic> {
        faults
            .into_iter()
            .map(|(at, message)| Diagnostic {
                file: File::Look,
                at,
                message,
            })
            .collect()
    };
    if faults.is_empty() {
        return Ok(render(&placed(walk.left)));
    }
    Err(render(&placed(faults)))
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
    let (own, _) = Formulas::new(&look.formulas);
    let mut faults = Vec::new();
    let asks_tests = look
        .queries
        .iter()
        .any(|asked| matches!(asked.source, Some(query::Source::Test(_))));
    // What the pool leaves out, of a look that reads a test alone, as the
    // runner refuses a selection that it can't run whatever its looks.
    let left = if asks_tests {
        match left_out(spec, pool) {
            Ok(left) => left,
            Err(why) => return vec![(None, why)],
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
        let Some(written) = asked.r#where.as_option() else {
            continue;
        };
        let place = written.axes.first().and_then(|axis| At::of(&axis.place));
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
                "they state none, and it has one call, at the nominal condition".to_string()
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
        let run: Vec<&Condition> = effective
            .run_indices
            .iter()
            .map(|&index| &effective.full_conditions[index])
            .collect();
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
                if run.iter().any(|call| agrees(call, choice, &named)) {
                    continue;
                }
                let before = effective
                    .full_conditions
                    .iter()
                    .any(|call| agrees(call, choice, &named));
                let message = if before {
                    let mut ran: Vec<String> = Vec::new();
                    for call in &run {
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
        faults.extend(messages.into_iter().map(|message| (place, message)));
    }
    faults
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
/// inside the block, which the walk of a probe's path finds, and a device's
/// terminal's current, of a device by its path and a terminal of it. A
/// net's path that the schematic lacks, of a query whose pool reads another
/// netlist, which `elsewhere` says, is left to the look's tables, which read
/// that netlist; any other that it lacks is refused.
pub fn walked(
    inside: &[Inside],
    schematic: &Package,
    elsewhere: &dyn Fn(&Inside) -> bool,
) -> Walked {
    let mut found_walked = Walked::default();
    for found in inside {
        let walk = if found.word == VOLTAGE {
            let placed = placed(schematic, &found.element);
            sim_names::probed(&placed, &format!("{}/{}", found.element, found.path)).map(|_| ())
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
            found_walked.faults.push((
                found.at,
                format!(
                    "{} names nothing of the block's schematic: {why}",
                    found.term
                ),
            ));
        }
    }
    found_walked
}

/// `schematic`, a block's, placed as `element` in a testbench of it alone,
/// so that a path inside it walks as a probe's does inside a fixture's block
/// under test.
fn placed(schematic: &Package, element: &str) -> Package {
    let mut placed = schematic.clone();
    let mut name = "look".to_string();
    while placed.modules.iter().any(|found| found.name == name) {
        name.push('_');
    }
    placed.modules.push(Module {
        name: name.clone(),
        body: Some(module::Body::Netlist(Box::new(
            circuit_rust_proto::ledare::Netlist {
                instances: vec![circuit_rust_proto::ledare::Instance {
                    name: element.to_string(),
                    module: schematic.top.clone(),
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
