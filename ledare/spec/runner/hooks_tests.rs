// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! hooks.rs's tests, on the tests' own block and type (tests.rs): a spec's
//! DC states' and activities' testbenches, each its fixture's at the
//! condition, used with its own parameters' values; an activity's times, its
//! most step too;
//! and a condition crossed back as protocol.py's `condition_proto` crosses
//! it.

use buffa::MessageField;
use buffa_descriptor::reflect::{DynamicMessage, Value as Field};
use spec_format::read_bench;

use crate::compile;
use crate::conditions::{Condition, gradients, monte_carlo};
use crate::hooks::{Hooks, Period, condition_of};
use crate::load::{Block, Loaded, Text, loaded};
use crate::scope::Scope;
use crate::testbench::built;
use crate::tests::{
    BENCH, PARAMETERS, REQUIREMENTS, block, condition, descriptors, dut, message, pdk, pool, probe,
    quantity,
};

const SPEC: &str = r#"
spec(
    dc_states = {
        "follower": dc_state(bench().follower, typical = True),
        "opened": dc_state(testbench(bench().open, level = condition().vdd / 4), steered = "inp"),
    },
    activities = {
        "run": activity(
            testbench(bench().open, level = condition().vdd),
            stop = q("2 us"),
            step = q("1 ns"),
            period = q("1 us"),
        ),
        "bounded": activity(
            bench().follower,
            stop = q("2 us"),
            step = q("1 ns"),
            max_step = q("500 ps"),
            period = q("1 us"),
        ),
    },
    tests = {
        "response": test(
            measures = [gain := bench().gain],
            expect = [at_least(gain.gain, q("1 V/V"), label = "gain")],
        ),
    },
)
"#;

/// The tests' bench and the spec `SPEC`, loaded with the tests' block,
/// whose parameters and requirements are tests.rs's `messages`.
fn hooked() -> Loaded {
    hooked_with(BENCH, SPEC)
}

/// `bench` and `spec`, loaded as `hooked` loads the tests' own.
fn hooked_with(bench: &str, spec: &str) -> Loaded {
    loading(bench, spec).expect("the bench and the spec check")
}

/// `bench` and `spec`, loaded as `hooked` loads the tests' own; or every
/// reason that they don't read or check.
pub(crate) fn loading(bench: &str, spec: &str) -> Result<Loaded, Vec<String>> {
    let pool = pool();
    let requirements = message(
        &pool,
        REQUIREMENTS,
        vec![("load", quantity(&pool, 1e-12, "F"))],
    );
    loading_of(bench, spec, &requirements)
}

/// `bench` and `spec`, loaded as `loading` loads them, of the block's
/// `requirements`.
pub(crate) fn loading_of(
    bench: &str,
    spec: &str,
    requirements: &DynamicMessage,
) -> Result<Loaded, Vec<String>> {
    let pool = pool();
    let parameters = message(
        &pool,
        PARAMETERS,
        vec![
            ("bias_current", quantity(&pool, 20.0, "uA")),
            ("fraction", Field::F64(0.25)),
        ],
    );
    loaded(
        Text {
            path: "test.bench",
            text: bench,
        },
        Text {
            path: "test.spec",
            text: spec,
        },
        Block {
            block: crate::BlockUnderTest {
                parameters: parameters.encode_to_vec(),
                requirements: requirements.encode_to_vec(),
                ..block()
            },
            descriptors: descriptors(),
            parameters_type: PARAMETERS.to_string(),
            requirements_type: REQUIREMENTS.to_string(),
            types: vec![probe(false)],
        },
    )
}

/// The testbench of the bench's fixture `index` at `at`, its own
/// parameter `level`, where it has one, at `level`.
fn fixture(index: usize, at: &Condition, level: Option<f64>) -> compile::Fixture {
    let pool = pool();
    let messages = crate::tests::messages(&pool);
    let bench = read_bench(BENCH).expect("the bench reads");
    let local = level
        .map(|level| {
            (
                "level".to_string(),
                quantity::evaluator::Value::new(level, "V"),
            )
        })
        .into_iter()
        .collect();
    let formulas = crate::tests::no_formulas();
    let values = spec_format::Values::new(&formulas, "test.bench");
    let scope = Scope {
        messages: &messages,
        condition: at,
        vdd: at.vdd(&pdk()).expect("a supply"),
        local: &local,
        formulas: &values,
        block: None,
    };
    built(&bench.fixtures[index], &scope, &dut(), "test.bench").expect("a testbench")
}

#[test]
fn a_state_is_its_fixture_s_testbench_at_the_condition() {
    let loaded = hooked();
    let hooks = Hooks { loaded: &loaded };
    for at in [condition("tt", 1.0), condition("ss", 1.95 / 1.8)] {
        let crossed = at.proto(&[]);
        assert_eq!(
            hooks.dc_state("follower", &crossed).expect("a testbench"),
            fixture(0, &at, None)
        );
        let vdd = at.vdd(&pdk()).expect("a supply");
        assert_eq!(
            hooks.dc_state("opened", &crossed).expect("a testbench"),
            fixture(1, &at, Some(vdd / 4.0))
        );
    }
    let nominal = Condition::default().proto(&[]);
    assert_eq!(
        hooks.dc_state("none", &nominal),
        Err("the spec declares no DC state none".to_string())
    );
}

#[test]
fn a_fixture_s_parameter_named_doc_is_given_through_testbench() {
    // `doc` is an entry's keyword, and testbench(...) is no entry: the open
    // fixture's level renamed `doc` builds the same testbenches.
    let bench = BENCH
        .replace("level := parameter(\"V\")", "doc := parameter(\"V\")")
        .replace("isource(level /", "isource(doc /")
        .replace("level = ", "doc = ");
    let spec = SPEC.replace("level = ", "doc = ");
    assert!(!bench.contains("level") && !spec.contains("level"));
    let (renamed, loaded) = (hooked_with(&bench, &spec), hooked());
    let (renamed, hooks) = (Hooks { loaded: &renamed }, Hooks { loaded: &loaded });
    let at = condition("ss", 1.1).proto(&[]);
    assert_eq!(
        renamed.dc_state("opened", &at),
        hooks.dc_state("opened", &at)
    );
    assert_eq!(renamed.activity("run", &at), hooks.activity("run", &at));
}

#[test]
fn an_activity_is_its_fixture_s_testbench_and_its_times_in_seconds() {
    let loaded = hooked();
    let hooks = Hooks { loaded: &loaded };
    let at = Condition::default();
    let seconds = |value: f64, unit: &str| quantity::convert(value, unit, "s").expect("seconds");
    assert_eq!(
        hooks.activity("run", &at.proto(&[])),
        Ok(Period {
            testbench: fixture(1, &at, Some(at.vdd(&pdk()).expect("a supply"))),
            stop_s: seconds(2.0, "us"),
            step_s: seconds(1.0, "ns"),
            max_step_s: None,
            period_s: seconds(1.0, "us"),
        })
    );
    // Its most step where it states one, in seconds too.
    let bounded = hooks.activity("bounded", &at.proto(&[])).expect("a period");
    assert_eq!(bounded.max_step_s, Some(seconds(500.0, "ps")));
    assert_eq!(bounded.step_s, seconds(1.0, "ns"));
    assert_eq!(
        hooks.activity("follower", &at.proto(&[])),
        Err("the spec declares no activity follower".to_string())
    );
}

#[test]
fn a_condition_crosses_back_as_it_crossed() {
    let pdk = pdk();
    let mut crossed: Vec<Condition> = gradients(&condition("fs", 0.9));
    crossed.extend(monte_carlo(&condition("ss", 1.0), 2));
    // With axes of the block's own, each in its own unit.
    crossed.push(Condition {
        values: vec![
            ("iin".to_string(), 5e-6, "A".to_string()),
            ("level".to_string(), 900.0, "mV".to_string()),
        ],
        ..condition("tt", 1.0)
    });
    for at in crossed {
        let vdd = at.vdd(&pdk).expect("a supply");
        assert_eq!(condition_of(&at.proto(&[]), &pdk), Ok((at, vdd)));
    }
    let mut wrong = condition("tt", 1.0).proto(&[]);
    wrong.supply_class = "io".to_string();
    assert!(
        condition_of(&wrong, &pdk)
            .expect_err("no class")
            .starts_with("test has no device class \"io\"")
    );
    let mut unplaced = gradients(&Condition::default())[0].proto(&[]);
    if let Some(gradient) = unplaced.gradient.as_option_mut() {
        gradient.polarity = "both".to_string();
    }
    assert_eq!(
        condition_of(&unplaced, &pdk),
        Err("the condition's gradient is of \"both\" fingers, neither nmos nor pmos".to_string())
    );
    let untempered = compile::Condition {
        temperature: MessageField::none(),
        ..Condition::default().proto(&[])
    };
    assert_eq!(
        condition_of(&untempered, &pdk),
        Err("the condition states no temperature".to_string())
    );
}
