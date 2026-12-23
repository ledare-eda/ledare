// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! A look's queries that simulate, lowered to tests with no expectations.

use spec_format::model::{Bench, argument, axis, formula, measure, monte_carlo};
use spec_format::{Owned, read_bench, read_look};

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
    let found = lowered(&look, &Bench::default()).expect("lowered");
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
        "own": query(simulate = [bench().levels], columns = [v(net("out"))]),
    },
)
"#,
    );
    let spec = lowered(&look, &Bench::default()).expect("lowered").spec;
    assert!(spec.tests[0].conditions.is_empty());
    assert!(spec.tests[0].added.is_empty());
}

/// A population's mask as a test reads it: its keyword and its paths.
type Masked<'s> = (&'s str, Vec<&'s str>);

#[test]
fn a_populations_mask_is_its_lowered_measures() {
    // Each query's population, as `only`, `only = []` and `without` say
    // which devices draw, and one that says nothing, lowered to its test's
    // measure, whose population the planner deals the samples of.
    let look = read(
        r#"
look(
    queries = {
        "full": query(simulate = [offsets := monte_carlo(bench().offset, samples = 8)]),
        "pair": query(
            simulate = [
                offsets := monte_carlo(bench().offset, samples = 8, only = [part("DUT/M2"), part("DUT/M1")]),
            ],
        ),
        "matched": query(
            simulate = [offsets := monte_carlo(bench().offset, samples = 8, only = [])],
            seeds = [1],
        ),
        "rest": query(
            simulate = [offsets := monte_carlo(bench().offset, samples = 8, without = [part("DUT/X1")])],
        ),
    },
)
"#,
    );
    let spec = lowered(&look, &Bench::default()).expect("lowered").spec;
    let masks: Vec<(&str, Option<Masked>)> = spec
        .tests
        .iter()
        .map(|test| {
            let Some(measure::Population::MonteCarlo(population)) = &test.measures[0].population
            else {
                panic!("{} lowers a population", test.name);
            };
            let mask = match &population.mask {
                Some(monte_carlo::Mask::Only(found)) => Some((
                    "only",
                    found.names.iter().map(|n| n.name.as_str()).collect(),
                )),
                Some(monte_carlo::Mask::Without(found)) => Some((
                    "without",
                    found.names.iter().map(|n| n.name.as_str()).collect(),
                )),
                None => None,
            };
            (test.name.as_str(), mask)
        })
        .collect();
    assert_eq!(
        masks,
        [
            ("full", None),
            ("pair", Some(("only", vec!["DUT/M1", "DUT/M2"]))),
            ("matched", Some(("only", vec![]))),
            ("rest", Some(("without", vec!["DUT/X1"]))),
        ]
    );
}

#[test]
fn a_wiring_ablation_is_a_measure_of_no_population_beside_its_test() {
    let bench = read_bench(
        r#"follower = fixture(ground = net("vss"), elements = {"DUT": dut(at = (0, 0))})

bench(measurements = {"offset": reading(follower)})
"#,
    )
    .expect("the bench reads");
    let found = lowered(
        &read(
            r#"
tail = v(net("DUT/tail"))

look(
    queries = {
        "slow": query(
            simulate = [
                wiring_ablation(bench().offset),
                hot := wiring_ablation(altered(bench().offset, at = pvt(temperature = 125)), largest = 40),
                whole := bench().offset,
            ],
            columns = [twice := 2 * tail, v(net("out")), v(term("DUT/M1.d"))],
            keep_bias_point = True,
        ),
    },
)
"#,
        ),
        &bench,
    )
    .expect("lowered");
    let measures: Vec<(&str, bool)> = (found.spec.tests[0].measures.iter())
        .map(|measure| (measure.name.as_str(), measure.population.is_none()))
        .collect();
    assert_eq!(measures, [("offset", true), ("hot", true), ("whole", true)]);
    let ablated: Vec<(&str, &str, &str, Option<usize>)> = (found.ablated.iter())
        .map(|found| {
            let (measure, instance) = (found.measure.as_str(), found.instance.as_str());
            (found.test.as_str(), measure, instance, found.largest)
        })
        .collect();
    assert_eq!(
        ablated,
        [
            ("slow", "offset", "offset", None),
            ("slow", "hot", "slow.hot", Some(40)),
        ]
    );
    // The net inside that a column reads, through a formula, of the bias
    // point too, which saves none.
    assert!(found.ablated.iter().all(|found| found.nets == ["DUT/tail"]));
    assert!(found.saves.is_empty());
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
    let found = lowered(&look, &Bench::default()).expect("lowered");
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
    let refused = lowered(&look, &Bench::default()).expect_err("refused");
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

/// A bench of one instance, `levels`, of its type `transfer`, on its
/// fixture `buffer`, which a look alters.
fn bench() -> Bench {
    read_bench(
        r#"
buffer = fixture(
    ground = net("vss"),
    parameters = [swing := parameter("V")],
    elements = {"DUT": dut(at = (16, 10))},
    labels = [label(net("vss"), at = port("DUT.vss"))],
)

bench(
    measurements = {
        "levels": transfer(
            testbench(buffer, swing = q("1 V")),
            output = net("out"),
            span = q("0.5 V"),
            at = pvt(corner = "tt"),
        ),
    },
)
"#,
    )
    .unwrap_or_else(|errors| panic!("{errors:?}"))
}

/// An argument's or a binding's expression's text, by its name.
fn text_of(arguments: &[(String, String)], name: &str) -> String {
    arguments
        .iter()
        .find(|(found, _)| found == name)
        .map(|(_, text)| text.clone())
        .unwrap_or_else(|| panic!("no {name} among {arguments:?}"))
}

#[test]
fn altered_and_written_instances_are_held_beside_the_benchs_own() {
    let look = read(
        r#"
look(
    queries = {
        "own": query(
            simulate = [
                top := altered(
                    bench().levels,
                    testbench(swing = q("2 V")),
                    span = q("0.2 V"),
                    at = pvt(corner = "ss"),
                ),
                spread := monte_carlo(altered(bench().levels, span = q("0.3 V")), samples = 4),
                inputs := operating_point(bench().buffer, voltages = [net("out")]),
                bench().levels,
            ],
        ),
    },
)
"#,
    );
    let bench = bench();
    let found = lowered(&look, &bench).expect("lowered");
    // Each measure reads its instance by its name: the bench's, or one held
    // in memory, `<query>.<label>`, which no bench instance's name, an
    // identifier, can be.
    let measures: Vec<(&str, &str, bool)> = found.spec.tests[0]
        .measures
        .iter()
        .map(|measure| {
            (
                measure.name.as_str(),
                measure.instance.name.as_str(),
                measure.population.is_some(),
            )
        })
        .collect();
    assert_eq!(
        measures,
        [
            ("top", "own.top", false),
            ("spread", "own.spread", true),
            ("inputs", "own.inputs", false),
            ("levels", "levels", false),
        ]
    );
    let held: Vec<&str> = found.instances.iter().map(|i| i.name.as_str()).collect();
    assert_eq!(held, ["own.top", "own.spread", "own.inputs"]);
    // What altered replaces is the look's, in its place, and what it keeps
    // the bench's.
    let top = &found.instances[0];
    let arguments: Vec<(String, String)> = top
        .arguments
        .iter()
        .map(|argument| {
            let text = match &argument.value {
                Some(argument::Value::Expression(expression)) => expression.text.clone(),
                Some(argument::Value::Reference(reference)) => reference.name.clone(),
                _ => String::new(),
            };
            (argument.name.clone(), text)
        })
        .collect();
    assert_eq!(text_of(&arguments, "span"), "q(\"0.2 V\")");
    assert_eq!(text_of(&arguments, "output"), "out");
    let bindings: Vec<(String, String)> = top
        .fixture
        .parameters
        .iter()
        .map(|binding| (binding.name.clone(), binding.value.text.clone()))
        .collect();
    assert_eq!(text_of(&bindings, "swing"), "q(\"2 V\")");
    assert_eq!(top.at.corner.name, "ss");
    assert_eq!(top.fixture.fixture.name, "buffer");
    assert_eq!(
        found.owned["own.top"],
        Owned {
            arguments: ["span".to_string()].into_iter().collect(),
            parameters: ["swing".to_string()].into_iter().collect(),
            at: true,
            ..Owned::default()
        }
    );
    assert_eq!(
        found.owned["own.spread"].arguments,
        ["span".to_string()].into_iter().collect()
    );
    // An instance written whole is the look's, every part of it, on the
    // bench's fixture.
    let inputs = &found.instances[2];
    assert_eq!(inputs.r#type.name, "operating_point");
    assert_eq!(inputs.fixture.fixture.name, "buffer");
    assert_eq!(found.owned["own.inputs"], Owned::whole());
    assert!(!found.owned.contains_key("levels"));
    // The bench as the pool reads it: its own and then those held.
    let read: Vec<String> = found
        .bench(&bench)
        .measurements
        .iter()
        .map(|instance| instance.name.clone())
        .collect();
    assert_eq!(read, ["levels", "own.top", "own.spread", "own.inputs"]);
}

#[test]
fn an_altered_instance_that_the_bench_lacks_is_refused() {
    let look = read(
        r#"
look(queries = {"own": query(simulate = [top := altered(bench().missing, span = q("1 V"))])})
"#,
    );
    let refused = lowered(&look, &bench()).expect_err("refused");
    let messages: Vec<&str> = refused.iter().map(|(_, why)| why.as_str()).collect();
    assert_eq!(
        messages,
        ["query own: top alters bench().missing, which the bench lacks"]
    );
}

#[test]
fn a_querys_columns_save_the_nets_inside_the_block_that_its_plots_hold() {
    let look = read(
        r#"
look(
    queries = {
        "tail": query(
            simulate = [bench().decisions],
            columns = [v(net("clk")), v(net("DUT/tail")), i(source("VDD")), v(net("DUT/X1/mid"))],
        ),
        "reversed": query(
            simulate = [bench().decisions],
            columns = [v(net("DUT/X1/mid")), i(source("VDD")), v(net("DUT/tail")), v(net("clk"))],
        ),
        "fixture": query(simulate = [bench().decisions], columns = [v(net("outp"))]),
        "sits": query(
            simulate = [bench().decisions],
            columns = [v(net("DUT/tail"))],
            keep_bias_point = True,
        ),
        "read": query(test = "decisions", columns = [v(net("DUT/tail"))]),
    },
)
"#,
    );
    let found = lowered(&look, &Bench::default()).expect("lowered");
    // Each net inside the block, sorted, whatever the columns' order; none
    // of the fixture's, none of the bias point's, whose
    // capture holds the block's nets, and none of a test's query, which
    // plans nothing.
    let saved = vec!["DUT/X1/mid".to_string(), "DUT/tail".to_string()];
    assert_eq!(
        found.saves,
        [
            ("reversed".to_string(), saved.clone()),
            ("tail".to_string(), saved)
        ]
        .into_iter()
        .collect()
    );
}

#[test]
fn a_computed_column_saves_the_nets_that_it_reads_through_formulas_too() {
    let look = read(
        r#"
inner = v(net("DUT/X1/mid")) - v(net("outp"))
unread = v(net("DUT/other"))
gain = 2

look(
    queries = {
        "computed": query(
            simulate = [bench().decisions],
            columns = [drop := v(net("outp")) - v(net("DUT/tail")), doubled := gain * inner],
        ),
        "sits": query(
            simulate = [bench().decisions],
            columns = [drop := v(net("outp")) - v(net("DUT/tail"))],
            keep_bias_point = True,
        ),
    },
)
"#,
    );
    let found = lowered(&look, &Bench::default()).expect("lowered");
    // The nets of each column and of each column formula that a column
    // reads, sorted; none of a formula that no column reads, and none of
    // the bias point's, whose capture holds them.
    assert_eq!(
        found.saves,
        [(
            "computed".to_string(),
            vec!["DUT/X1/mid".to_string(), "DUT/tail".to_string()]
        )]
        .into_iter()
        .collect()
    );
}

/// A query that simulates meters each device's terminal whose current a
/// column reads, itself or through a column formula (proposals/done/looks.md,
/// step 15): sorted, each once, whatever the columns' order, beside the
/// voltages that it reads, of which the terminal's, `v(term("DUT/M1.d"))`, is
/// one; none of the bias point's, which the look's check refuses, and none
/// of a test's query, which plans nothing.
#[test]
fn a_column_meters_the_terminals_whose_currents_it_reads() {
    let look = read(
        r#"
drain = i(term("DUT/M1.d"))

look(
    queries = {
        "metered": query(
            simulate = [bench().decisions],
            columns = [i(term("DUT/X1/M3.g")), power := v(net("outp")) * drain, v(term("DUT/M1.d")), i(source("VDD"))],
        ),
        "sits": query(
            simulate = [bench().decisions],
            columns = [i(term("DUT/M1.d"))],
            keep_bias_point = True,
        ),
        "read": query(test = "decisions", columns = [i(term("DUT/M1.d"))]),
    },
)
"#,
    );
    let found = lowered(&look, &Bench::default()).expect("lowered");
    assert_eq!(
        found.meters,
        [(
            "metered".to_string(),
            vec!["DUT/M1.d".to_string(), "DUT/X1/M3.g".to_string()]
        )]
        .into_iter()
        .collect()
    );
    assert_eq!(
        found.readings,
        [("metered".to_string(), vec!["DUT/M1.d".to_string()])]
            .into_iter()
            .collect()
    );
    assert!(found.saves.is_empty(), "{:?}", found.saves);
}

/// A query that simulates reads the voltage at each connection whose voltage a
/// column reads, itself or through a column formula, a device's
/// terminal, `v(term("DUT/M1.g"))`, or an instance's port, `v(port("DUT/X1.out"))`
/// (proposals/done/names_and_terminals.md, "In a look"): sorted, each once,
/// whatever the columns' order, apart from the nets that it saves, the
/// schematic's and an extracted circuit's, `v(extracted_net("DUT/XX1.mid"))`,
/// though that has a connection's form; none of the bias point's, which the look's
/// check refuses, and none of a test's query, which plans nothing.
#[test]
fn a_column_reads_the_voltages_at_the_connections_that_it_names() {
    let look = read(
        r#"
gate = v(term("DUT/M1.g"))

look(
    queries = {
        "read": query(
            simulate = [bench().decisions],
            columns = [v(port("DUT/X1.out")), drop := v(net("DUT/tail")) - gate, v(extracted_net("DUT/XX1.mid"))],
        ),
        "sits": query(
            simulate = [bench().decisions],
            columns = [v(term("DUT/M1.g"))],
            keep_bias_point = True,
        ),
        "tested": query(test = "decisions", columns = [v(term("DUT/M1.g"))]),
    },
)
"#,
    );
    let found = lowered(&look, &Bench::default()).expect("lowered");
    assert_eq!(
        found.readings,
        [(
            "read".to_string(),
            ["DUT/M1.g", "DUT/X1.out"].map(String::from).to_vec()
        )]
        .into_iter()
        .collect()
    );
    assert_eq!(
        found.saves,
        [(
            "read".to_string(),
            ["DUT/XX1.mid", "DUT/tail"].map(String::from).to_vec()
        )]
        .into_iter()
        .collect()
    );
}
