// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

use super::*;
use crate::testing::{self, called, error, outcome, run};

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

#[test]
fn a_called_function_runs_once_the_top_level_has_off_it() {
    let script = "note(top_level())\ndef main():\n    note(top_level())\nnote(1)\n";
    assert_eq!(called(script, "main"), "True\n1\nFalse\n");
    // Without an entry, every word runs at the top level.
    assert_eq!(outcome("def f():\n    note(top_level())\nf()\n"), "True\n");
}

#[test]
fn a_called_functions_error_stands_at_its_place() {
    assert_eq!(
        called("def main():\n    fail(\"x\")\n", "main")
            .lines()
            .next(),
        Some("test.star:2:5: fail: x")
    );
}

#[test]
fn the_called_function_is_one_of_no_parameters_that_returns_none() {
    for (script, message) in [
        (
            "x = 1\n",
            "test.star: the script defines no `main`: its program is `def main():`, a function \
             of no parameters, which the host calls once the top level, which defines its \
             functions and values, has run",
        ),
        (
            "def main(a, b = 1):\n    pass\n",
            "test.star:1:5: `main` takes parameters, `main(a, b = 1)`: the host calls the \
             script's program with none, as `def main():`, and the script reads the variant's \
             parameters by `p()`",
        ),
        (
            "def main():\n    return [1]\n",
            "test.star: `main()` returns a list: the script's program returns None, as the host \
             reads what its words recorded, not what it returns",
        ),
    ] {
        let shown = called(script, "main");
        assert_eq!(shown.lines().next(), Some(message), "{script}");
    }
}

#[test]
fn the_called_function_is_the_modules_own_def_at_its_top_level() {
    // A value, a lambda, a function that another makes, a `def` within an
    // `if`, and a second binding of the name: each refused at the binding,
    // before the top level runs (nothing is noted).
    let refusal = "`main` is bound here otherwise than by the module's own `def main():` at its \
                   top level, as a lambda, a function that another makes or a second binding: \
                   the script's program is `def main():`, a function of no parameters, which \
                   the host calls";
    for (script, place) in [
        ("note(1)\nmain = 1\n", "2:1"),
        (
            "note(1)\ndef draw():\n    pass\nmain = lambda: draw()\n",
            "4:1",
        ),
        (
            "note(1)\ndef _make():\n    def main():\n        pass\n    return main\nmain = _make()\n",
            "6:1",
        ),
        ("if True:\n    def main():\n        pass\n", "2:9"),
        ("def main():\n    pass\nmain = None\n", "3:1"),
        ("def main():\n    pass\nfor main in []:\n    pass\n", "3:5"),
    ] {
        let shown = called(script, "main");
        assert_eq!(
            shown.lines().next(),
            Some(format!("test.star:{place}: {refusal}").as_str()),
            "{script}"
        );
    }
}

#[test]
fn the_called_function_may_be_read_as_a_value() {
    // A name that reads the program, at the top level and in a function,
    // binds nothing.
    assert_eq!(
        called(
            "def main():\n    note(1)\nSAME = main\ndef _f():\n    return main\nnote(SAME == _f())\n",
            "main"
        ),
        "True\n1\n"
    );
}

#[test]
fn the_called_function_may_be_private() {
    // As a subcell's function, `_cut`, which `Module::get` doesn't see.
    assert_eq!(
        called("def _cut():\n    note(top_level())\n", "_cut"),
        "False\n"
    );
}

#[test]
fn the_top_level_and_the_called_function_share_one_bound_of_steps() {
    let looping = "for k in range(40):\n    pass\n";
    let top = format!("{looping}def main():\n    pass\n");
    let program = format!(
        "def main():\n{}",
        looping
            .lines()
            .map(|l| format!("    {l}\n"))
            .collect::<String>()
    );
    let both = format!("{looping}{program}");
    let alone = |text: &str| testing::call(text, "main", MAX_STEPS).1;
    let (top_steps, program_steps) = (alone(&top), alone(&program));
    let bound = top_steps.max(program_steps) + 1;
    assert!(
        bound < top_steps + program_steps,
        "{top_steps} {program_steps}"
    );
    for text in [&top, &program] {
        assert_eq!(testing::call(text, "main", bound).0, "", "{text}");
    }
    assert_eq!(
        testing::call(&both, "main", bound).0,
        steps_error().render(testing::NAME, &both)
    );
}

#[test]
fn a_function_of_the_scripts_own_is_told_by_its_identity() {
    // `_own` and `taking` are defined by the top level, `two` too but
    // bound again; `inner` within `layout`, of the name of a top-level
    // function, `shadow`; `r` the guard of the word `mark`, which the top
    // level took; `mark` the word itself in the program, `len` Starlark's.
    let text = "\
def _own():
    pass

def taking(a, b = 1):
    pass

def two():
    pass

two = 2

def shadow():
    pass

r = mark

def layout():
    def shadow():
        pass

    what(_own)
    what(taking)
    what(shadow)
    what(r)
    what(mark)
    what(len)
    what(lambda: 1)
    what(\"_own\")
    what(two)
";
    assert_eq!(
        called(text, "layout"),
        "own _own at 4..8 of None
own taking at 26..32 of Some(\"a, b = 1\")
other shadow
word mark
word mark
word len
lambda
none
none
"
    );
}

#[test]
fn the_functions_that_the_top_level_defines_are_its_defs_that_bind_their_names_alone() {
    let script = Script::new(
        testing::NAME,
        "def a():\n    pass\n\ndef b(x):\n    pass\n\nb = 1\n\nif True:\n    def c():\n        pass\n"
            .to_string(),
        testing::parameters(),
    );
    let found: Vec<(String, Option<String>)> = defined(&script)
        .into_iter()
        .map(|d| (d.name, d.parameters))
        .collect();
    assert_eq!(found, [("a".to_string(), None)]);
}
