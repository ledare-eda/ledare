// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! A look's queries that simulate, lowered to tests with no expectations.

use spec_format::model::{axis, formula, measure};
use spec_format::read_look;

use crate::lowered;

fn read(text: &str) -> spec_format::model::Look {
    read_look(text).unwrap_or_else(|errors| panic!("{errors:?}"))
}

#[test]
fn a_query_that_simulates_is_a_test_named_as_it_of_its_measures() {
    let look = read(
        r#"
slow = corners("ss") * temperatures(125)
period = r().clock_period

look(
    queries = {
        "tail": query(
            simulate = [bench().decisions, spread := monte_carlo(bench().offset, samples = 30)],
            conditions = slow * sweep("common_mode", q("0.8 1")),
            window = (period, 2 * period),
            doc = "Of the look's own.",
        ),
        "read": query(test = "decisions", doc = "Of the check's."),
    },
)
"#,
    );
    let found = lowered(&look).expect("lowered");
    assert!(found.seeds.is_empty(), "no query keeps seeds");
    let spec = found.spec;
    assert_eq!(spec.tests.len(), 1, "the query of a test isn't lowered");
    let test = &spec.tests[0];
    assert_eq!(test.name, "tail");
    assert!(test.expectations.is_empty());
    let measures: Vec<(&str, &str, Option<u32>)> = test
        .measures
        .iter()
        .map(|found| {
            let samples = match &found.population {
                Some(measure::Population::MonteCarlo(population)) => Some(population.samples),
                _ => None,
            };
            (found.name.as_str(), found.instance.name.as_str(), samples)
        })
        .collect();
    assert_eq!(
        measures,
        [
            ("decisions", "decisions", None),
            ("spread", "offset", Some(30))
        ]
    );
    // Its conditions as written, which read the look's formula of conditions.
    let kinds: Vec<&str> = test
        .conditions
        .iter()
        .map(|found| match &found.kind {
            Some(axis::Kind::Formula(_)) => "formula",
            Some(_) => "axis",
            None => "none",
        })
        .collect();
    assert_eq!(kinds, ["formula", "axis"]);
    // The look's formulas, of conditions and of a value, are the spec's.
    let formulas: Vec<(&str, bool)> = spec
        .formulas
        .iter()
        .map(|found| {
            (
                found.name.as_str(),
                matches!(found.value, Some(formula::Value::Conditions(_))),
            )
        })
        .collect();
    assert_eq!(formulas, [("slow", true), ("period", false)]);
}

#[test]
fn a_query_without_conditions_is_a_test_of_none() {
    let look = read(
        r#"
look(
    queries = {
        "own": query(simulate = [bench().levels], columns = [v("out")]),
    },
)
"#,
    );
    let spec = lowered(&look).expect("lowered").spec;
    assert!(spec.tests[0].conditions.is_empty());
    assert!(spec.tests[0].added.is_empty());
}

#[test]
fn a_querys_seeds_are_the_samples_that_its_test_plans() {
    let look = read(
        r#"
look(
    queries = {
        "one": query(
            simulate = [offsets := monte_carlo(bench().offset, samples = 30)],
            seeds = [17, 3],
        ),
        "every": query(simulate = [monte_carlo(bench().offset, samples = 30)]),
    },
)
"#,
    );
    let found = lowered(&look).expect("lowered");
    assert_eq!(
        found.seeds,
        [("one".to_string(), vec![17, 3])].into_iter().collect()
    );
    let names: Vec<&str> = found
        .spec
        .tests
        .iter()
        .map(|test| test.name.as_str())
        .collect();
    assert_eq!(names, ["one", "every"]);
}

#[test]
fn a_seed_that_no_population_has_is_refused_before_anything_plans() {
    // Of populations of 12 and 30, seed 31 is neither's.
    let look = read(
        r#"
look(
    queries = {
        "one": query(
            simulate = [
                thresholds := monte_carlo(bench().threshold, samples = 12),
                offsets := monte_carlo(bench().offset, samples = 30),
            ],
            seeds = [17, 31],
        ),
        "none": query(simulate = [bench().decisions], seeds = [1]),
    },
)
"#,
    );
    let refused = lowered(&look).expect_err("refused");
    let messages: Vec<&str> = refused.iter().map(|(_, why)| why.as_str()).collect();
    assert_eq!(
        messages,
        [
            "query one's seeds keep sample 31, which no population of its calls has: a seed that matches no call is refused, so that a look can't come back empty by a misspelling",
            "query none's seeds keep samples of a Monte Carlo population, and its measures measure none",
        ]
    );
    assert!(refused.iter().all(|(at, _)| at.is_some()), "{refused:?}");
}

#[test]
fn an_altered_instance_and_one_written_whole_are_step_9s() {
    let look = read(
        r#"
look(
    queries = {
        "own": query(
            simulate = [
                top := altered(bench().levels, span = q("0.2 V")),
                inputs := operating_point(bench().buffer, voltages = ["inp"]),
            ],
        ),
    },
)
"#,
    );
    let refused = lowered(&look).expect_err("refused");
    let messages: Vec<&str> = refused.iter().map(|(_, why)| why.as_str()).collect();
    assert_eq!(
        messages,
        [
            "query own: top alters bench().levels, which a pool of the look's own plans from step 9 of proposals/looks.md on: measure bench().levels as the bench writes it",
            "query own: inputs is an instance written whole, which a pool of the look's own plans from step 9 of proposals/looks.md on: measure an instance of the bench, as bench().<name>",
        ]
    );
    assert!(refused.iter().all(|(at, _)| at.is_some()), "{refused:?}");
}
