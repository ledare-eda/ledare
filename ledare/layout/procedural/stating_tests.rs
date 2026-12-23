// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

use super::*;
use crate::testing::{BOUND, ROWS, error, outcome, program};

/// The error of `statements`, after the rows that every test places,
/// without its place.
fn refusal(statements: &str) -> String {
    let shown = error(&program(&format!(
        "{BOUND}; rows = place_rows({ROWS})\n{statements}\n"
    )));
    shown
        .split_once(": ")
        .map_or(shown.clone(), |(_, message)| message.to_string())
}

#[test]
fn a_statement_of_the_rows_figures_is_one_that_the_rows_draw_by() {
    let least = |layers: &[&str]| {
        Stated::Relaxation(statements::Relaxation {
            kind: Relaxed::AllowMinSpace,
            nets: Vec::new(),
            layers: layers.iter().map(|l| l.to_string()).collect(),
            why: "why".to_string(),
            at: Vec::new(),
        })
    };
    assert!(draws_rows(&least(&["poly"])));
    assert!(draws_rows(&least(&["m2", "diff"])));
    assert!(!draws_rows(&least(&["m2"])));
    let other = Stated::TwoCuts(statements::TwoCuts {
        at: vec!["v".to_string()],
        along: statements::Axis::X,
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
            "spacing(net(\"outp\"), [net(\"outn\")], times = 2)",
            "`spacing`'s `a` takes a list of nets, not a net",
        ),
        (
            "spacing([net(\"outp\")], [net(\"outn\")])",
            "`spacing` takes `times = `, which is left out",
        ),
        (
            "min_width([net(\"outp\")], 300, layers = [])",
            "`layers` names no metal: name a metal, or metals, from m2 up, or leave it out for \
             every one",
        ),
        (
            "min_width([net(\"outp\")], 2400, layers = [\"m3\", \"\"])",
            "min_width(\"outp\", 2400, layers=(\"m3\", \"\")): layers=(\"m3\", \"\"): name a metal, \
             or metals, from m2 up",
        ),
        (
            "min_width([net(\"outp\")], 600, layers = [\"\"])",
            "min_width(\"outp\", 600, layers=\"\"): layers=\"\": name a metal, or metals, from m2 up",
        ),
        (
            "allow_min_space(layers = [\"m2\"])",
            "`allow_min_space` takes `why = `, which is left out",
        ),
        (
            "no_widening(layers = [\"m2\"])",
            "`no_widening` takes `why = `, which is left out",
        ),
        (
            "no_widening(layers = [\"poly\"], why = \"a reason\")",
            "fixture: no_widening(layers=\"poly\", why='a reason'): unknown layers poly",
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
            "order(\"a\", \"b\", \"left of\")",
            "`first` is a str: a node, a segment or a rows' object, a row's bound, a tap row's \
             rail or a pin's support, of the routing",
        ),
        (
            "j = junction(\"j\", layer = \"m1\")\nside(j, j, \"left of\", layer = \"m1\")",
            "`via` is the junction `j`: a via, whose pads stand on a side",
        ),
        (
            "keep_clear(pair, last = tail)",
            "`keep_clear` takes no `last`: its keyword is `through`",
        ),
        (
            "keep_clear(\"pairs\")",
            "`first` is the str \"pairs\": a row, as its word gave it; the rows that the script \
             declares are `top`, `loads`, `pair`, `tail` and `ground`",
        ),
    ] {
        assert_eq!(refusal(statements), message, "{statements}");
    }
}

#[test]
fn min_width_of_no_value_states_nothing() {
    let shown = outcome(&program(&format!(
        "{BOUND}; place_rows({ROWS})\nmin_width([net(\"outp\")], None)\n"
    )));
    assert!(!shown.contains("widened"), "{shown}");
    assert!(!shown.contains("widths:"), "{shown}");
}

#[test]
fn no_widening_records_and_checks_mirror_images() {
    let shown = outcome(&program(&format!(
        "{BOUND}; place_rows({ROWS})\n\
         no_widening(nets = [net(\"outp\"), net(\"outn\")], layers = [\"m2\"], why = \"capacitance\")\n"
    )));
    assert!(
        shown.contains("no_widening of [outp, outn] on [m2]: capacitance"),
        "{shown}"
    );
    let err = error(&program(&format!(
        "{BOUND}; place_rows({ROWS})\n\
         no_widening(nets = [net(\"outp\")], layers = [\"m2\"], why = \"capacitance\")\n"
    )));
    assert!(
        err.contains("outp's mirror image outn needs the same opt-out on the same layers"),
        "{err}"
    );
}

/// The DAC's arrays, XP and XN, placed as a mirrored row of cells: not XC,
/// whose latch's group a statement names by its members' paths.
const ARRAYS: &str = "place_rows([cells(\"arrays\", \"XP | XN\", mirrored = [part(\"XP\")])])";

/// XC's whole group by its members' paths, as a statement names it.
const XC_GROUP: &str = "[\"XC/M1\", \"XC/M2\", \"XC/R1\"]";

/// What `body`, the program of a script on the DAC whose latch has a
/// matched group (`testing::matched_dac_inputs`), gives.
fn on_matched_dac(body: &str) -> String {
    crate::testing::matched_dac_outcome(&program(body))
}

#[test]
fn a_statement_names_a_placed_blocks_group_by_its_members_paths_by_the_shared_check() {
    // Each refused at its call, in the words of the check that `Layout.state`
    // and the lowering make (`statements::matched_statement_problem`), which
    // reads the schematic's groups, before the check that the rows of cells
    // place its block.
    for (statement, message) in [
        (
            "same_metal([part(\"XP\"), part(\"XC/M1\")], coverage = \"none\")".to_string(),
            "names XP by their names and XC/M1 by their paths, where a matched group is one \
             block's, the layout's own devices by their names or one placed block's by their \
             paths",
        ),
        (
            "same_metal([part(\"XC/M1\"), part(\"XC/M2\")], coverage = \"equal\")".to_string(),
            "XC/M1 and XC/M2 aren't a matched group of a block that the rows of cells place, \
             whose intent it serves (those that ask for the same metal: XC/M1+M2+R1, \
             XC/M4+M5)",
        ),
        (
            format!("same_metal([part(x) for x in {XC_GROUP}], coverage = \"none\")"),
            "XC/R1 is not a MOSFET of a block that the rows of cells place",
        ),
        (
            "allow_unrelated_conductors([part(\"XC/M1\"), part(\"XC/M2\")], why = \"w\")"
                .to_string(),
            "its devices aren't all the members of one matched group of a block that the rows \
             of cells place that asks for no unrelated conductors (those that do: XC/M1+M2+R1)",
        ),
    ] {
        let shown = on_matched_dac(&format!("{ARRAYS}\n{statement}\n"));
        let first = shown.lines().next().unwrap_or_default();
        assert!(
            first.starts_with("test.stk.star:3:5: ") && first.ends_with(message),
            "{statement}:\n{shown}"
        );
    }
}

#[test]
fn a_statement_by_paths_names_a_group_of_a_block_that_the_rows_of_cells_place() {
    let unplaced = "names a group of \"XC\", which the script's rows of cells don't place: a \
                    statement covers its own drawing, and names a group of a block that its rows \
                    of cells place";
    // After the rows, refused at its call.
    let after = on_matched_dac(&format!(
        "{ARRAYS}\nallow_unrelated_conductors([part(x) for x in {XC_GROUP}], why = \"w\")\n"
    ));
    assert!(
        after.starts_with(&format!(
            "test.stk.star:3:5: `allow_unrelated_conductors` {unplaced}\n"
        )),
        "{after}"
    );
    // Before them, refused at its call once the script has run, as the rows'
    // instances are known only once `place_rows` takes them.
    let before = on_matched_dac(&format!(
        "allow_unrelated_conductors([part(x) for x in {XC_GROUP}], why = \"w\")\n{ARRAYS}\n"
    ));
    assert!(
        before.starts_with(&format!(
            "test.stk.star:2:5: `allow_unrelated_conductors` {unplaced}\n"
        )),
        "{before}"
    );
    // A same metal, stated after the rows as a technique is, at its call.
    let same = on_matched_dac(&format!(
        "{ARRAYS}\nsame_metal([part(\"XC/M4\"), part(\"XC/M5\")], coverage = \"equal\")\n"
    ));
    assert!(
        same.starts_with(&format!("test.stk.star:3:5: `same_metal` {unplaced}\n")),
        "{same}"
    );
    // A statement of the block's own devices, by their names, names no
    // placed block; one by paths names the block of each path's first
    // instance, at any depth.
    assert_eq!(
        path_blocks(&["M1".into(), "M2".into()]),
        Vec::<String>::new()
    );
    assert_eq!(
        path_blocks(&["XC/X3/M1".into(), "XC/X3/M2".into(), "XB/M1".into()]),
        ["XB", "XC"]
    );
}

#[test]
fn the_checks_after_the_run_give_their_failures_in_the_order_of_the_text() {
    // A waiver on line 2 that names a block that the rows don't place, and
    // a `no_end_pads` on line 5 whose via is joined to no route point: each
    // refused once the script has run, by two checks, in the text's order.
    let shown = on_matched_dac(&format!(
        "allow_unrelated_conductors([part(x) for x in {XC_GROUP}], why = \"w\")\n{ARRAYS}\n\
         alone = via(\"alone\", bottom = \"m1\", top = \"m2\")\n\
         no_end_pads(at = [alone], why = \"the via stands alone\")\n"
    ));
    let places: Vec<&str> = shown
        .lines()
        .filter(|line| line.starts_with("test.stk.star:"))
        .map(|line| line.split(": ").next().unwrap_or_default())
        .collect();
    assert_eq!(
        places,
        ["test.stk.star:2:5", "test.stk.star:5:5"],
        "{shown}"
    );
}

#[test]
fn what_the_statements_check_raises_is_said_at_its_call_as_python_names_it() {
    // The fixtures' circuit of M1 alone, which mirrors as a whole, and its
    // mirror of M1 with M9, a part that it lacks: the statements for which
    // the check reads the circuit's symmetry, the parameters' single cuts
    // the first, refused where they are stated in the class and words of
    // the KeyError that `Layout.state` raised (`Raising::python`; Sol's
    // Commit 72677a735, where the host said its Debug form).
    use circuit_rust_proto::ledare::{Intent, MirroredPair, intent, module};
    let mut package = crate::testing::package();
    let top = package.top.clone();
    let block = (package.modules.iter_mut())
        .find(|m| m.name == top)
        .expect("the block's module");
    let Some(module::Body::Netlist(netlist)) = &mut block.body else {
        panic!("the block's netlist");
    };
    netlist.devices.retain(|d| d.name == "M1");
    netlist.intents.clear();
    netlist.intents.push(Intent {
        kind: Some(intent::Kind::Mirrored(Box::new(MirroredPair {
            a: "M1".into(),
            b: "M9".into(),
            ..Default::default()
        }))),
        ..Default::default()
    });
    let text = program(
        "rows = place_rows([rail(\"ground\", net(\"vss\")), row(\"pair\", \"M1\", sd = \"up\")])\n\
         no_end_pads(nets = [net(\"outn\")], why = \"w\")\n",
    );
    let inputs = crate::Inputs::new(
        crate::testing::NAME,
        text.clone(),
        crate::testing::parameters(),
        package,
        crate::testing::pdk(),
    )
    .expect("the inputs");
    let shown = crate::testing::rendered(&text, &inputs);
    assert_eq!(
        shown.lines().next(),
        Some("test.stk.star: the parameters' `single_cuts`: KeyError: 'part \\'M9\\''"),
        "{shown}"
    );
}
