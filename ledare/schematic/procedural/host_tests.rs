use super::*;
use crate::testing::{self, error, inputs, outcome};

#[test]
fn inputs_refuse_a_name_that_names_no_module() {
    let refused = |name: &str| {
        Inputs::new(
            name,
            String::new(),
            testing::parameters(),
            &testing::children(),
        )
        .err()
        .unwrap_or_default()
    };
    assert_eq!(
        refused("blocks/cdac/cdac.py"),
        "blocks/cdac/cdac.py: a script's name ends in `.star`"
    );
    assert_eq!(
        refused("blocks/x/_cdac.star"),
        "blocks/x/_cdac.star: `_cdac` is no module's name: a letter, then letters, digits and `_`"
    );
    assert_eq!(refused("blocks/cdac/cdac.star"), "");
}

#[test]
fn inputs_refuse_a_child_without_its_top_module() {
    let mut children = testing::children();
    children.get_mut("left").unwrap().top = "elsewhere".to_string();
    let refused = Inputs::new("x.star", String::new(), testing::parameters(), &children)
        .err()
        .unwrap_or_default();
    assert_eq!(
        refused,
        "the child `left`'s package has no module \"elsewhere\", its top"
    );
}

#[test]
fn the_declarations_name_the_module_and_the_script() {
    let inputs = Inputs::new(
        "blocks/cdac/cdac.star",
        "ports([])\n".to_string(),
        testing::parameters(),
        &testing::children(),
    )
    .unwrap();
    let declarations = declare(&inputs).unwrap();
    assert_eq!(declarations.module, "cdac");
    assert_eq!(declarations.script, "blocks/cdac/cdac.star");
}

#[test]
fn a_run_that_fails_reports_no_value_that_nothing_took() {
    // The values that no `ports` or `intents` took are checked after a run
    // that completes, as the module's other checks are.
    let script = "symmetric(\"a\", \"b\")\nfail(\"stopped\")\n";
    assert_eq!(
        outcome(script)
            .lines()
            .filter(|line| line.starts_with("test.star"))
            .collect::<Vec<_>>(),
        ["test.star:2:1: fail: stopped"]
    );
}

/// A script whose calls nest `depth` deep: a function that calls itself.
fn nested(depth: usize) -> String {
    format!(
        "def chain(k):\n    if k == 1:\n        return ports([])\n    return chain(k - 1)\n\
         chain({depth})\n"
    )
}

#[test]
fn calls_nest_49_deep_at_most() {
    // `ports` is the deepest call, 49 deep with the 48 of `chain`.
    assert!(
        outcome(&nested(48)).starts_with("module test"),
        "{}",
        outcome(&nested(48))
    );
    assert!(
        error(&nested(49)).ends_with("the script's calls nest deeper than 49, the host's bound"),
        "{}",
        error(&nested(49))
    );
}

#[test]
fn a_script_takes_its_steps_up_to_the_bound() {
    let (outcome, steps) = evaluate(&inputs("for k in range(10):\n    pass\n"), MAX_STEPS);
    assert!(outcome.is_ok());
    assert!(steps < 20, "{steps}");
    // A bound that the loop passes stops it.
    let (outcome, steps) = evaluate(&inputs("for k in range(5000):\n    pass\n"), 2000);
    assert_eq!(outcome.err(), Some(steps_error()));
    // The check every 1,000 steps finds 3,000 the first count past 2,000.
    assert_eq!(steps, 3000);
}

/// The fixture that the environment variable `variable` names in the
/// runfiles.
fn fixture(variable: &str) -> String {
    let runfiles = runfiles::Runfiles::create().expect("the test's runfiles");
    let path = std::env::var(variable).unwrap_or_else(|_| panic!("{variable} is set"));
    let file = runfiles
        .rlocation(&path)
        .unwrap_or_else(|| panic!("{path} is in the runfiles"));
    std::fs::read_to_string(file).expect("the fixture")
}

#[test]
fn the_step_fixtures_pass_the_bound_where_they_say() {
    // steps_at_end.star passes the bound by fewer than 1,000 steps, which the
    // check every 1,000 ticks doesn't reach: its run reaches its `fail`,
    // whose error the check at the run's end replaces.
    let (outcome, steps) = evaluate(&inputs(&fixture("STEPS_AT_END")), MAX_STEPS);
    assert_eq!(outcome.err(), Some(steps_error()));
    assert!(steps > MAX_STEPS && steps < MAX_STEPS + 1000, "{steps}");
    let (failed, _) = evaluate(&inputs(&fixture("STEPS_AT_END")), 2 * MAX_STEPS);
    assert!(
        failed
            .err()
            .is_some_and(|error| error.message == "fail: the run reached its end"),
        "the fixture's run doesn't reach its end"
    );
    // steps_in_loop.star is stopped in its loop.
    let (outcome, steps) = evaluate(&inputs(&fixture("STEPS_IN_LOOP")), MAX_STEPS);
    assert_eq!(outcome.err(), Some(steps_error()));
    assert_eq!(steps, MAX_STEPS + 1000);
}
