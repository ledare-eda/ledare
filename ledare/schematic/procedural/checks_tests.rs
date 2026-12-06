// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

use crate::testing::outcome;

#[test]
fn a_pin_left_open_is_no_nearest_net() {
    let script = "ports([inp(\"a\"), out(\"b\")])\n\
                  resistor(\"R1\", \"poly_high\", a = \"a\", b = \"b\", body = no_connect(\"spore\"), l = 1)\n\
                  resistor(\"R2\", \"poly_high\", a = \"a\", b = \"b\", body = \"spare\", l = 1)\n";
    assert!(
        outcome(script).contains("on two pins at least. A pin left open"),
        "{}",
        outcome(script)
    );
}

#[test]
fn a_port_and_a_pin_left_open_on_its_own_net_pass() {
    let script = "ports([inp(\"a\"), out(\"b\"), ground(\"vss\", no_connect = True)])\n\
                  resistor(\"R1\", \"poly_high\", a = \"a\", b = \"b\", body = no_connect(), l = 1)\n";
    assert!(
        outcome(script).contains("part R1 resistor poly_high a=a b=b body=R1.body (open)"),
        "{}",
        outcome(script)
    );
}

#[test]
fn names_that_differ_only_in_case_fail_at_the_later_spelling() {
    let script = "ports([inp(\"en\"), inp(\"a\"), supply(\"vdd\"), ground(\"vss\")])\n\
                  pmos(\"M1\", \"core\", d = \"eN\", g = \"en\", s = \"vdd\", b = \"vdd\", w = 1000, l = 280)\n\
                  nmos(\"m1\", \"core\", d = \"eN\", g = \"a\", s = \"vss\", b = \"vss\", w = 1000, l = 280)\n";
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
        "    resistor(\"R1\", \"poly_high\", a = \"en\", b = \"a\", body = \"b\", l = 1)\n",
        "resistor(\"r1\", \"poly_high\", a = \"eN\", b = \"a\", body = \"b\", l = 1)\n",
        "resistor(\"R2\", \"poly_high\", a = \"en\", b = \"eN\", body = \"b\", l = 1)\n",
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
fn two_failures_at_one_place_keep_the_pins_order() {
    let script = "ports([inp(\"a\")])\n\
                  resistor(\"R1\", \"poly_high\", a = \"a\", b = \"zz\", body = \"yy\", l = 1)\n\
                  resistor(\"R2\", \"poly_high\", a = \"a\", b = \"xx\", body = \"xx\", l = 1)\n";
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
                  nmos(\"MN1\", \"core\", d = \"y\", g = \"a\", s = \"x2\", b = \"vss\", w = 1000, l = 280)\n\
                  nmos(\"MN2\", \"core\", d = \"x2\", g = \"X1\", s = \"mx\", b = \"vss\", w = 1000, l = 280)\n\
                  nmos(\"MN3\", \"core\", d = \"mx\", g = \"xx1\", s = \"vss\", b = \"vss\", w = 1000, l = 280)\n";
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
