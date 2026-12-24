// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

use crate::testing::outcome;

#[test]
fn a_connection_left_open_is_no_nearest_net() {
    let script = "ports([inp(\"a\"), out(\"b\")])\n\
                  resistor(\"R1\", \"poly_high\", a = net(\"a\"), b = net(\"b\"), body = no_connect(\"spore\"), l = 1)\n\
                  resistor(\"R2\", \"poly_high\", a = net(\"a\"), b = net(\"b\"), body = net(\"spare\"), l = 1)\n";
    assert!(
        outcome(script).contains("joins two connections at least. A connection left open"),
        "{}",
        outcome(script)
    );
}

#[test]
fn a_port_and_a_connection_left_open_on_its_own_net_pass() {
    let script = "ports([inp(\"a\"), out(\"b\"), ground(\"vss\", no_connect = True)])\n\
                  resistor(\"R1\", \"poly_high\", a = net(\"a\"), b = net(\"b\"), body = no_connect(), l = 1)\n";
    assert!(
        outcome(script).contains("part R1 resistor poly_high a=a b=b body=R1.body (open)"),
        "{}",
        outcome(script)
    );
}

#[test]
fn names_that_differ_only_in_case_fail_at_the_later_spelling() {
    let script = "ports([inp(\"en\"), inp(\"a\"), supply(\"vdd\"), ground(\"vss\")])\n\
                  pmos(\"M1\", \"core\", d = net(\"eN\"), g = net(\"en\"), s = net(\"vdd\"), b = net(\"vdd\"), w = 1000, l = 280)\n\
                  nmos(\"m1\", \"core\", d = net(\"eN\"), g = net(\"a\"), s = net(\"vss\"), b = net(\"vss\"), w = 1000, l = 280)\n";
    let lines: Vec<String> = outcome(script)
        .lines()
        .filter(|line| line.starts_with("test.schi.star"))
        .map(String::from)
        .collect();
    assert_eq!(
        lines,
        [
            "test.schi.star:2:1: the net `eN`, on `d` of `M1`, differs from the port `en` only \
             in case, which SPICE does not distinguish: name them apart",
            "test.schi.star:3:1: the part `m1` differs from the part `M1` only in case, which \
             SPICE does not distinguish: name them apart",
        ],
        "{}",
        outcome(script)
    );
}

#[test]
fn a_clash_is_at_the_later_spelling_in_the_text_however_late_a_function_runs() {
    // R1 runs last, from line 6, but stands at line 3, before r1 and R2.
    let script = concat!(
        "ports([inp(\"a\"), out(\"b\")])\n",
        "def helper():\n",
        "    resistor(\"R1\", \"poly_high\", a = net(\"en\"), b = net(\"a\"), body = net(\"b\"), l = 1)\n",
        "resistor(\"r1\", \"poly_high\", a = net(\"eN\"), b = net(\"a\"), body = net(\"b\"), l = 1)\n",
        "resistor(\"R2\", \"poly_high\", a = net(\"en\"), b = net(\"eN\"), body = net(\"b\"), l = 1)\n",
        "helper()\n",
    );
    let lines: Vec<String> = outcome(script)
        .lines()
        .filter(|line| line.contains("only in case"))
        .map(String::from)
        .collect();
    assert_eq!(
        lines,
        [
            "test.schi.star:4:1: the net `eN`, on `a` of `r1`, differs from the net `en`, on `a` \
             of `R1`, only in case, which SPICE does not distinguish: name them apart",
            "test.schi.star:4:1: the part `r1` differs from the part `R1` only in case, which \
             SPICE does not distinguish: name them apart",
        ],
        "{}",
        outcome(script)
    );
}

#[test]
fn two_failures_at_one_place_keep_the_connections_order() {
    let script = "ports([inp(\"a\")])\n\
                  resistor(\"R1\", \"poly_high\", a = net(\"a\"), b = net(\"zz\"), body = net(\"yy\"), l = 1)\n\
                  resistor(\"R2\", \"poly_high\", a = net(\"a\"), b = net(\"xx\"), body = net(\"xx\"), l = 1)\n";
    let lines: Vec<String> = outcome(script)
        .lines()
        .filter(|line| line.starts_with("test.schi.star"))
        .map(String::from)
        .collect();
    assert_eq!(lines.len(), 2, "{lines:?}");
    assert!(lines[0].contains("the net `zz`"), "{lines:?}");
    assert!(lines[1].contains("the net `yy`"), "{lines:?}");
}

#[test]
fn a_net_that_begins_with_an_extracted_devices_name_fails_where_it_is_first_stated() {
    // A NAND's series node `x2`, and a port `X1`; `mx` and `xx1` pass.
    let script = "ports([inp(\"a\"), inp(\"X1\"), inp(\"xx1\"), out(\"y\"), ground(\"vss\")])\n\
                  nmos(\"MN1\", \"core\", d = net(\"y\"), g = net(\"a\"), s = net(\"x2\"), b = net(\"vss\"), w = 1000, l = 280)\n\
                  nmos(\"MN2\", \"core\", d = net(\"x2\"), g = net(\"X1\"), s = net(\"mx\"), b = net(\"vss\"), w = 1000, l = 280)\n\
                  nmos(\"MN3\", \"core\", d = net(\"mx\"), g = net(\"xx1\"), s = net(\"vss\"), b = net(\"vss\"), w = 1000, l = 280)\n";
    let lines: Vec<String> = outcome(script)
        .lines()
        .filter(|line| line.starts_with("test.schi.star"))
        .map(String::from)
        .collect();
    assert_eq!(
        lines,
        [
            "test.schi.star:1:18: the port `X1` begins with `X1`, a name that the extraction \
             gives a device (X0, X1, ...): ngspice would read the net's extracted nodes \
             (`X1.t0`, ...) as nodes inside that device; rename it",
            "test.schi.star:2:1: the net `x2`, on `s` of `MN1`, begins with `x2`, a name that \
             the extraction gives a device (X0, X1, ...): ngspice would read the net's \
             extracted nodes (`x2.t0`, ...) as nodes inside that device; rename it",
        ],
        "{}",
        outcome(script)
    );
}

/// An inverter driving a third device's gate, its output on the net `net`,
/// and `intents`, for the rule of a net's one name.
fn inverter_on(net: &str, intents: &str) -> String {
    format!(
        "ports([inp(\"a\"), out(\"y\"), supply(\"vdd\"), ground(\"vss\")])\n\
         pmos(\"M1\", \"core\", d = net(\"{net}\"), g = net(\"a\"), s = net(\"vdd\"), b = net(\"vdd\"), w = 1000, l = 280)\n\
         nmos(\"M2\", \"core\", d = net(\"{net}\"), g = net(\"a\"), s = net(\"vss\"), b = net(\"vss\"), w = 1000, l = 280)\n\
         nmos(\"M3\", \"core\", d = net(\"y\"), g = net(\"{net}\"), s = net(\"vss\"), b = net(\"vss\"), w = 1000, l = 280)\n\
         intents([{intents}])\n"
    )
}

fn failures(script: &str) -> Vec<String> {
    outcome(script)
        .lines()
        .filter(|line| line.starts_with("test.schi.star"))
        .map(String::from)
        .collect()
}

#[test]
fn a_net_named_by_its_first_connection_passes() {
    let script = inverter_on("M1.d", "sensitive(net(\"M1.d\"))");
    assert_eq!(
        failures(&script),
        Vec::<String>::new(),
        "{}",
        outcome(&script)
    );
}

#[test]
fn a_dotted_net_is_held_to_its_first_connection_where_the_text_first_states_it() {
    assert_eq!(
        failures(&inverter_on("M2.d", "")),
        [
            "test.schi.star:2:1: net `M2.d` has a connection's name, but its alphabetically first connection \
          is `M1.d`"
        ]
    );
    assert_eq!(
        failures(&inverter_on("a.b", "")),
        [
            "test.schi.star:2:1: net `a.b` has a connection's name, but that connection is not on the net (its \
          alphabetically first connection is `M1.d`)"
        ]
    );
    assert_eq!(
        failures(&inverter_on("a.b.c", "")),
        [
            "test.schi.star:2:24: `net(\"a.b.c\")` names no net: it has a dot only where a terminal or a port \
             names it, `M1.d`"
        ]
    );
}

#[test]
fn an_intent_that_names_a_net_by_another_connection_is_told_the_name_to_write() {
    assert_eq!(
        failures(&inverter_on(
            "M1.d",
            "sensitive(net(\"M3.g\")), sensitive(net(\"M3.s\"))"
        )),
        [
            "test.schi.star:5:10: `sensitive` names `M3.g`, which is on the net `M1.d`; write \
             `M1.d`",
            "test.schi.star:5:34: `sensitive` names `M3.s`, which is on the net `vss`; write \
             `vss`",
        ]
    );
    assert_eq!(
        failures(&inverter_on(
            "out",
            "sensitive(net(\"M1.d\")), sensitive(net(\"zz\"))"
        )),
        [
            "test.schi.star:5:10: `sensitive` names `M1.d`, which is on the net `out`; write \
             `out`",
            "test.schi.star:5:34: `sensitive` names `zz`, which is no net of the module",
        ]
    );
}
