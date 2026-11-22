use super::*;
use crate::testing::{ROWS, error, outcome, program};

/// The error of `statements`, after the rows that every test places,
/// without its place.
fn refusal(statements: &str) -> String {
    let shown = error(&program(&format!(
        "rows = place_rows({ROWS})\n{statements}\n"
    )));
    shown
        .split_once(": ")
        .map_or(shown.clone(), |(_, message)| message.to_string())
}

#[test]
fn a_statement_of_the_rows_figures_is_one_that_the_rows_draw_by() {
    let least = |layers: &[&str]| {
        Stated::Relaxation(statements::Relaxation {
            kind: Relaxed::LeastSpaces,
            nets: Vec::new(),
            layers: layers.iter().map(|l| l.to_string()).collect(),
            why: "why".to_string(),
            at: Vec::new(),
        })
    };
    assert!(draws_rows(&least(&["poly"])));
    assert!(draws_rows(&least(&["m2", "diff"])));
    assert!(!draws_rows(&least(&["m2"])));
    let other = Stated::CutChoices(statements::CutChoices {
        mode: statements::Mode::Heuristic,
    });
    assert!(!draws_rows(&other));
}

#[test]
fn the_two_cuts_go_one_statement_of_each_axis_at_its_vias_in_their_order() {
    let cuts = |via: &str, along| Stating {
        place: None,
        field: None,
        goes: Goes::Cuts {
            via: via.to_string(),
            along,
        },
    };
    let layout = Stating {
        place: None,
        field: None,
        goes: Goes::Layout,
    };
    let origins = [
        cuts("b", Axis::Y),
        layout,
        cuts("a", Axis::X),
        cuts("c", Axis::Y),
    ];
    assert_eq!(
        two_cuts(&origins),
        [
            (Axis::Y, vec!["b".to_string(), "c".to_string()]),
            (Axis::X, vec!["a".to_string()]),
        ]
    );
}

#[test]
fn the_statements_words_refuse_their_arguments_in_their_words() {
    for (statements, message) in [
        (
            "spacing(\"outp\", [\"outn\"], times = 2)",
            "`a` is a str: a list of nets, each a str",
        ),
        (
            "spacing([\"outp\"], [\"outn\"])",
            "`spacing` takes `times = `, which is left out",
        ),
        (
            "width([\"outp\"], 300, layers = [])",
            "`layers` names no metal: name a metal, or metals, from m2 up, or leave it out for \
             every one",
        ),
        (
            "least_spaces(layers = [\"m2\"])",
            "`least_spaces` takes `why = `, which is left out",
        ),
        (
            "abut()",
            "`abut` names an edge or more, \"top\", \"bottom\", \"left\" or \"right\"",
        ),
        (
            "abut(\"up\")",
            "`edge 1` is \"up\": \"top\", \"bottom\", \"left\" or \"right\", an edge of the cell",
        ),
        (
            "cut_choices(\"auto\")",
            "`mode` is \"auto\", the lowering's default, which a script states by stating none: \
             `cut_choices` takes \"heuristic\", as a stick diagram's does",
        ),
        (
            "pins_at([1])",
            "`pins` holds an int: a list of the parameters' pins, as `p()` reads a repeated \
             `ledare.EdgePin` field",
        ),
        (
            "order(\"a\", \"b\", \"left of\")",
            "`first` is a str: a node, a segment or a row's bound, of the routing",
        ),
        (
            "j = junction(\"j\", layer = \"m1\")\nside(j, j, \"left of\", layer = \"m1\")",
            "`via` is the junction `j`: a via, whose pads stand on a side",
        ),
        (
            "clear(\"pairs\")",
            "`first` is \"pairs\", which is no row of `place_rows`' list: the nearest is `pair`",
        ),
    ] {
        assert_eq!(refusal(statements), message, "{statements}");
    }
}

#[test]
fn width_of_no_value_states_nothing() {
    let shown = outcome(&program(&format!(
        "place_rows({ROWS})\nwidth([\"outp\"], None)\n"
    )));
    assert!(!shown.contains("widened"), "{shown}");
    assert!(!shown.contains("widths:"), "{shown}");
}
