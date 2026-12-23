// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Printing a look's model as its canonical text (proposals/done/looks.md, step
//! 3), with the layout of a bench's and a spec's (print.rs), of which this
//! module is a child: its formulas first, one to a line, then `look(...)`,
//! always broken, its queries a dict, always broken, and each query a call,
//! always broken as a spec's test is, its keywords in their signature's
//! order (look_read.rs) and its doc last. What says nothing is left out: a
//! query's `columns = []`, `keep_bias_point = False`, and a measure's or a
//! column's label where it has none.

use reference_kinds::Kind;

use super::{
    Keywords, P, Part, arguments, broken, call, dict, expression, faults, formula_parts,
    instance_in, laid, list, pvt, quote, string, sum,
};
use crate::diagnostic::File;
use crate::model::{
    Altered, Conditions, Look, NetGroup, Place, Query, References, Simulated, monte_carlo, query,
    simulated,
};
use crate::references::written;
use crate::walk;

/// The canonical text of `look`: its file comment, its formulas, one to a
/// line, then its one `look(...)`.
pub fn print_look(look: &Look) -> String {
    laid(&look.file_comment, &look_parts(look))
}

/// As `faults_bench` (print.rs), of a look.
pub(crate) fn faults_look(look: &Look) -> Vec<(Place, String)> {
    faults(&look.file_comment, &look_parts(look))
}

fn look_parts(look: &Look) -> Vec<Part> {
    let queries = look
        .queries
        .iter()
        .map(|asked| (quote(&asked.name), query(asked)))
        .collect();
    let mut parts = formula_parts(&look.formulas);
    parts.push(Part {
        prefix: String::new(),
        value: broken(
            "look",
            Vec::new(),
            Keywords::new().add("queries", dict(queries, true)).done(),
        ),
        charged: 0,
        close: false,
    });
    parts
}

/// A sum of products of conditions, `where`'s or `conditions`', as a test's
/// conditions print; none where it has none.
fn conditions(found: Option<&Conditions>) -> Option<P> {
    let found = found?;
    let place = found
        .axes
        .first()
        .map(|axis| (*axis.place).clone())
        .unwrap_or_default();
    sum(&found.axes, &found.added).map(|x| P::Expression(x, place))
}

fn query(asked: &Query) -> P {
    let (test, activity, simulate) = match &asked.source {
        Some(query::Source::Test(test)) => (Some(string(&test.name)), None, None),
        Some(query::Source::Activity(activity)) => (None, Some(string(&activity.name)), None),
        Some(query::Source::Simulate(planned)) => (
            None,
            None,
            Some(list(
                planned.measures.iter().map(simulated).collect(),
                false,
            )),
        ),
        None => (None, None, None),
    };
    let columns = (!asked.columns.is_empty()).then(|| {
        list(
            asked
                .columns
                .iter()
                .map(|column| {
                    let value = expression(&column.value);
                    if column.name.is_empty() {
                        value
                    } else {
                        P::Label(column.name.clone(), Box::new(value))
                    }
                })
                .collect(),
            false,
        )
    });
    let window = asked
        .window
        .as_option()
        .map(|window| P::Tuple(vec![expression(&window.start), expression(&window.stop)]));
    let seeds = asked.seeds.as_option().map(|seeds| {
        list(
            seeds
                .values
                .iter()
                .map(|seed| P::Text(seed.to_string()))
                .collect(),
            false,
        )
    });
    let named = (!asked.named.is_empty()).then(|| {
        list(
            asked.named.iter().map(|name| string(&name.name)).collect(),
            false,
        )
    });
    broken(
        "query",
        Vec::new(),
        Keywords::new()
            .some("test", test)
            .some("activity", activity)
            .some("simulate", simulate)
            .some("where", conditions(asked.r#where.as_option()))
            .some("conditions", conditions(asked.conditions.as_option()))
            .some(
                "measure",
                asked.measure.as_option().map(|found| string(&found.name)),
            )
            .some("columns", columns)
            .some("window", window)
            .some(
                "keep_bias_point",
                asked.keep_bias_point.then(|| P::Text("True".to_string())),
            )
            .some("seeds", seeds)
            .some("named", named)
            .doc(&asked.doc),
    )
}

/// A measure of a query that simulates: its instance, `bench().decisions`,
/// `altered(...)` or an instance written whole, alone or as a population,
/// labelled where it has a label.
fn simulated(planned: &Simulated) -> P {
    let inner = match &planned.measure {
        Some(simulated::Measure::Instance(found)) => P::Text(format!("bench().{}", found.name)),
        Some(simulated::Measure::Altered(found)) => altered(found),
        Some(simulated::Measure::Written(found)) => instance_in(found, File::Look),
        None => P::Text("None".to_string()),
    };
    let value = match planned.monte_carlo.as_option() {
        Some(samples) => {
            // Its mask after `samples`, its paths sorted, as the reader
            // sorts them.
            let paths = |found: &References| {
                let mut names: Vec<&str> = found.names.iter().map(|n| n.name.as_str()).collect();
                names.sort_unstable();
                list(
                    (names.into_iter())
                        .map(|name| P::Text(Kind::Part.written(name)))
                        .collect(),
                    false,
                )
            };
            let (only, without) = match &samples.mask {
                Some(monte_carlo::Mask::Only(found)) => (Some(paths(found)), None),
                Some(monte_carlo::Mask::Without(found)) => (None, Some(paths(found))),
                None => (None, None),
            };
            call(
                "monte_carlo",
                vec![inner],
                Keywords::new()
                    .add("samples", P::Text(samples.samples.to_string()))
                    .some("only", only)
                    .some("without", without)
                    .done(),
            )
        }
        None => match planned.wiring_ablation.as_option() {
            Some(ablation) => call(
                "wiring_ablation",
                vec![inner],
                Keywords::new()
                    .some("together", together(&ablation.together))
                    .some(
                        "largest",
                        (ablation.largest > 0).then(|| P::Text(ablation.largest.to_string())),
                    )
                    .done(),
            ),
            None => inner,
        },
    };
    if planned.name.is_empty() {
        value
    } else {
        P::Label(planned.name.clone(), Box::new(value))
    }
}

/// A wiring ablation's `groups`, `{"slices": [net("DUT/mid0"), ...]}`; none of
/// none.
fn together(groups: &[NetGroup]) -> Option<P> {
    let entries = (groups.iter())
        .map(|group| {
            let nets = group.nets.iter().map(|net| P::Text(written(net)));
            (quote(&group.name), list(nets.collect(), false))
        })
        .collect();
    (!groups.is_empty()).then(|| dict(entries, false))
}

/// `altered(bench().<name>, testbench(...), keyword = ..., at = pvt(...))`:
/// the instance, the parameters of its fixture that it replaces where it
/// replaces any, then those of its type, in the model's order, and `at`.
fn altered(found: &Altered) -> P {
    let mut args = vec![P::Text(format!("bench().{}", found.instance.name))];
    if !found.fixture.is_empty() {
        args.push(call(
            "testbench",
            Vec::new(),
            found
                .fixture
                .iter()
                .map(|binding| (binding.name.clone(), expression(&binding.value)))
                .collect(),
        ));
    }
    call(
        "altered",
        args,
        arguments(&found.arguments)
            .some(crate::names::AT, found.at.as_option().map(pvt))
            .done(),
    )
}

/// `model` with its places unset and each expression's text its canonical
/// text, which is its tree's (`normal_bench`, print.rs).
fn normal_look(model: &Look) -> Look {
    let mut model = model.clone();
    walk::look(&mut model, &mut |e| {
        e.text = super::flat_x(&super::canonical(e));
    });
    model
}

/// Whether two looks are one but for their places and their expressions'
/// texts, of one tree each.
pub(crate) fn same_look(a: &Look, b: &Look) -> bool {
    normal_look(a) == normal_look(b)
}
