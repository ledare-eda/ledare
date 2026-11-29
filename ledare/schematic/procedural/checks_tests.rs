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
