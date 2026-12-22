// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

use procedural_host::{MAX_STEPS, steps_error};

use super::*;
use crate::testing::{self, inputs, outcome};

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
        "blocks/cdac/cdac.py: a script's name ends in `.schi.star`"
    );
    assert_eq!(
        refused("blocks/x/_cdac.schi.star"),
        "blocks/x/_cdac.schi.star: `_cdac` is no module's name: a letter, then letters, digits and `_`"
    );
    assert_eq!(refused("blocks/cdac/cdac.schi.star"), "");
}

#[test]
fn inputs_refuse_a_child_without_its_top_module() {
    let mut children = testing::children();
    children.get_mut("left").unwrap().top = "elsewhere".to_string();
    let refused = Inputs::new(
        "x.schi.star",
        String::new(),
        testing::parameters(),
        &children,
    )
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
        "blocks/cdac/cdac.schi.star",
        "ports([])\n".to_string(),
        testing::parameters(),
        &testing::children(),
    )
    .unwrap();
    let declarations = declare(&inputs).unwrap();
    assert_eq!(declarations.module, "cdac");
    assert_eq!(declarations.script, "blocks/cdac/cdac.schi.star");
}

#[test]
fn a_run_that_fails_reports_no_value_that_nothing_took() {
    // The values that no `ports` or `intents` took are checked after a run
    // that completes, as the module's other checks are.
    let script = "symmetric(part(\"a\"), part(\"b\"))\nfail(\"stopped\")\n";
    assert_eq!(
        outcome(script)
            .lines()
            .filter(|line| line.starts_with("test.schi.star"))
            .collect::<Vec<_>>(),
        ["test.schi.star:2:1: fail: stopped"]
    );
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
    // steps_at_end.schi.star passes the bound by fewer than 1,000 steps, which the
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
    // steps_in_loop.schi.star is stopped in its loop.
    let (outcome, steps) = evaluate(&inputs(&fixture("STEPS_IN_LOOP")), MAX_STEPS);
    assert_eq!(outcome.err(), Some(steps_error()));
    assert_eq!(steps, MAX_STEPS + 1000);
}
