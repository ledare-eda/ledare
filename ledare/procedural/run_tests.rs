use super::*;
use crate::testing::{self, error, outcome, run};

#[test]
fn the_hosts_words_record_into_its_state() {
    assert_eq!(outcome("note(1)\nnote(\"a\")\n"), "1\n\"a\"\n");
}

#[test]
fn a_script_has_statements_at_the_top_level_and_no_load_types_or_f_strings() {
    assert_eq!(
        outcome("for k in range(2):\n    if k:\n        note(k)\n"),
        "1\n"
    );
    for script in [
        "load(\"x.star\", \"y\")\n",
        "def f(x: int):\n    pass\n",
        "x = f\"{1}\"\n",
    ] {
        assert!(
            error(script).starts_with("test.star:1:"),
            "{script}: {}",
            outcome(script)
        );
    }
}

#[test]
fn the_globals_are_the_standards_without_the_crates_extensions() {
    assert_eq!(outcome("note(len([1, 2]))\n"), "2\n");
    for name in ["print", "struct", "json"] {
        let script = format!("{name}\n");
        assert!(
            error(&script).starts_with("test.star:1:1:"),
            "{name}: {}",
            outcome(&script)
        );
    }
}

/// A script whose calls nest `depth` deep: a function that calls itself.
fn nested(depth: usize) -> String {
    format!(
        "def chain(k):\n    if k == 1:\n        return p()\n    return chain(k - 1)\n\
         chain({depth})\n"
    )
}

#[test]
fn calls_nest_49_deep_at_most() {
    // `p` is the deepest call, 49 deep with the 48 of `chain`.
    assert_eq!(outcome(&nested(48)), "");
    assert!(
        error(&nested(49)).ends_with("the script's calls nest deeper than 49, the host's bound"),
        "{}",
        error(&nested(49))
    );
}

#[test]
fn a_script_takes_its_steps_up_to_the_bound() {
    let (shown, steps) = run(
        "for k in range(10):\n    pass\n",
        testing::parameters(),
        MAX_STEPS,
    );
    assert_eq!(shown, "");
    assert!(steps < 20, "{steps}");
    // A bound that the loop passes stops it, at no place.
    let (shown, steps) = run(
        "for k in range(5000):\n    pass\n",
        testing::parameters(),
        2000,
    );
    assert_eq!(shown, steps_error().render(testing::NAME, ""));
    // The check every 1,000 steps finds 3,000 the first count past 2,000.
    assert_eq!(steps, 3000);
}

#[test]
fn the_step_bound_replaces_an_error_after_it() {
    // The loop passes the bound by fewer than 1,000 steps, which the check
    // every 1,000 ticks doesn't reach: its run reaches its `fail`, whose
    // error the check at the run's end replaces.
    let script = "for k in range(2500):\n    pass\nfail(\"the end\")\n";
    let (shown, _) = run(script, testing::parameters(), 2000);
    assert_eq!(shown, steps_error().render(testing::NAME, script));
}

#[test]
fn a_words_refusal_stands_at_its_call_and_its_callers() {
    assert_eq!(
        outcome("def f():\n    p(x = 1)\nf()\n"),
        "test.star:2:5: `p` takes no `x`: it takes no keywords\n    p(x = 1)\n    ^^^^^^^^\n\
         test.star:3:1: called here\nf()\n^^^\n"
    );
}

#[test]
fn an_error_of_starlarks_stands_at_its_place_and_its_callers() {
    assert_eq!(
        outcome("def f():\n    fail(\"stopped\")\nf()\n"),
        "test.star:2:5: fail: stopped\n    fail(\"stopped\")\n    ^^^^^^^^^^^^^^^\n\
         test.star:3:1: called here\nf()\n^^^\n"
    );
}

#[test]
fn parameters_that_dont_read_fail_ps_call() {
    let (shown, _) = run(
        "x = 1\np()\n",
        testing::parameters_of("UNREADABLE"),
        MAX_STEPS,
    );
    assert_eq!(
        shown.lines().next(),
        Some("test.star:2:1: `p().width` is 0.0005 µm, which is no whole number of nm")
    );
}
