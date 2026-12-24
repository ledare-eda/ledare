// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Each refusal of a word's argument that no fixture shows, and what the
//! words record of their keywords; the fixtures hold one of each check of
//! "The checks and their errors".

use declarations_rust_proto::ledare::procedural::part;
use schematic_words::{DEVICE_WORDS, GROUP_WORDS, INTENT_WORDS, PORT_WORDS, SIZE_WORDS, word_of};

use super::*;
use crate::declare;
use crate::testing::{error, inputs, outcome};

/// A script of one call, `call`, after ports that hold its nets.
fn after_ports(call: &str) -> String {
    format!("ports([inp(\"a\"), out(\"b\"), ground(\"vss\")])\n{call}\n")
}

/// The error of `call` after the ports, without its place.
fn refusal(call: &str) -> String {
    let line = error(&after_ports(call));
    line.split_once(": ")
        .map_or(line.clone(), |(_, message)| message.to_string())
}

#[test]
fn a_port_word_refuses_its_arguments_in_its_words() {
    for (call, message) in [
        ("inp(3)", "`name` is an int: a port's name, a str"),
        (
            "inp(\"3a\")",
            "`3a` is no port's name: a letter or `_`, then letters, digits and `_`",
        ),
        (
            "inp(\"a\", complement = port(\"b\"))",
            "`inp` takes no `complement`: its keyword is `no_connect`",
        ),
        (
            "inp(\"a\", edge = \"top\")",
            "`inp` takes no `edge`: its keyword is `no_connect`",
        ),
        (
            "clock(\"a\", edge = \"top\")",
            "`clock` takes no `edge`: its keywords are `complement` and `no_connect`",
        ),
        (
            "clock(\"a\", complement = 1)",
            "`complement` takes a port of the block, not an int: write `port(\"inp\")`",
        ),
        (
            "clock(\"a\", complement = port(\"a b\"))",
            "`port(\"a b\")` names no port of the block: a name is a letter or `_`, then letters, digits and \
             `_`",
        ),
        (
            "inp(\"a\", no_connect = 1)",
            "`no_connect` is an int: True or False",
        ),
    ] {
        assert_eq!(refusal(call), message, "{call}");
    }
}

#[test]
fn ports_refuses_what_is_no_list_of_ports() {
    for (script, message) in [
        (
            "ports((inp(\"a\"),))",
            "`ports` is a tuple: a list of ports or port groups, as `inp(\"a\")` or \
             `port_group(\"g\", [...])` gives one",
        ),
        (
            "ports([inp(\"a\"), \"b\"])",
            "`ports` holds a str: a list of ports or port groups, as `inp(\"a\")` or \
             `port_group(\"g\", [...])` gives one",
        ),
    ] {
        assert!(
            error(script).ends_with(message),
            "{script}: {}",
            error(script)
        );
    }
}

#[test]
fn a_device_word_refuses_its_arguments_in_its_words() {
    let mos = "d = net(\"b\"), g = net(\"a\"), s = net(\"vss\"), b = net(\"vss\")";
    for (call, message) in [
        (
            format!("nmos(3, \"core\", {mos}, w = 1, l = 1)"),
            "`name` is an int: a part's name, a str",
        ),
        (
            format!("nmos(\"M1\", 3, {mos}, w = 1, l = 1)"),
            "`class` is an int: a device's class, a str, by the name that the PDK's \
             descriptor gives it",
        ),
        (
            format!("nmos(\"M1\", \"core\", {mos}, w = 1, l = 1, x = 2)"),
            "`nmos` takes no `x`: its terminals are `d`, `g`, `s` and `b`, and its size `w`, `l`, \
             `fingers` and `multiplier`, or `size` and `copies`",
        ),
        (
            "resistor(\"R1\", \"poly_high\", a = net(\"a\"), b = net(\"b\"), body = net(\"vss\"), c = 1)"
                .to_string(),
            "`resistor` takes no `c`: its terminals are `a`, `b` and `body`, and its size `l`, `w` \
             and `multiplier`",
        ),
        (
            "diode(\"D1\", \"ndiode\", a = net(\"a\"), c = net(\"b\"), w = 1, l = 1, multiplier = 2)"
                .to_string(),
            "`diode` takes no `multiplier`: its terminals are `a` and `c`, and its size `w` and `l`",
        ),
        (
            format!("nmos(\"M1\", \"core\", {mos}, l = 1)"),
            "`nmos` takes `w = `, which is left out",
        ),
        (
            "resistor(\"R1\", \"poly_high\", a = net(\"a\"), b = net(\"b\"), body = net(\"vss\"))".to_string(),
            "`resistor` takes `l = `, which is left out",
        ),
        (
            "capacitor(\"C1\", \"mim\", a = net(\"a\"), b = net(\"b\"), w = None, l = 1)".to_string(),
            "`w` is None: a size is an int of nm, as `p()` reads a length",
        ),
        (
            format!("nmos(\"M1\", \"core\", {mos}, w = 1, l = 1, fingers = 2.0)"),
            "`fingers` is a float: a count is an int",
        ),
        (
            format!("nmos(\"M1\", \"core\", {mos}, w = 1, l = 1, fingers = 2147483647 + 1)"),
            "`fingers` is 2147483648, beyond the 32 bits that a circuit holds",
        ),
        (
            format!("nmos(\"M1\", \"core\", {mos}, w = 1 << 63, l = 1)"),
            "`w` is 9223372036854775808, beyond the 64 bits that a circuit holds",
        ),
        (
            format!("nmos(\"M1\", \"core\", {mos}, size = 3)"),
            "`size` is an int: a `ledare.MosfetSize` of `p()`, or what `dummy_switch_size` \
             gives",
        ),
        (
            format!("nmos(\"M1\", \"core\", {mos}, size = p().inner)"),
            "`size` is a `ledare.procedural_test.Inner`: a `ledare.MosfetSize` of `p()`, or \
             what `dummy_switch_size` gives",
        ),
        (
            format!("nmos(\"M1\", \"core\", {mos}, size = p().header, multiplier = 2)"),
            "`size` is in place of `w`, `l`, `fingers` and `multiplier`, and the call gives \
             `multiplier` too",
        ),
        (
            "capacitor(\"C1\", \"mim\", a = 1, b = net(\"b\"), w = 1, l = 1)".to_string(),
            "`a` is an int: a connection is on a net, `net(\"...\")`, or `no_connect()` where it is \
             left open",
        ),
    ] {
        assert_eq!(refusal(&call), message, "{call}");
    }
}

#[test]
fn copies_scale_a_sizes_multiplier() {
    let mos = "d = net(\"b\"), g = net(\"a\"), s = net(\"vss\"), b = net(\"vss\")";
    let script = after_ports(&format!(
        "nmos(\"M1\", \"core\", {mos}, size = p().header, copies = 3)\n\
         nmos(\"M2\", \"core\", {mos}, size = p().header, copies = 1)\n\
         nmos(\"M3\", \"core\", {mos}, size = p().header)"
    ));
    let described = outcome(&script);
    for (part, multiplier, line) in [("M1", 3, 2), ("M2", 1, 3), ("M3", 1, 4)] {
        let stated = format!(
            "part {part} nmos core d=b g=a s=vss b=vss width_nm=2000 length_nm=500 fingers=2 \
             multiplier={multiplier} at {line}:1"
        );
        assert!(described.contains(&stated), "{described}");
    }
}

#[test]
fn copies_are_refused_in_the_hosts_words() {
    let mos = "d = net(\"b\"), g = net(\"a\"), s = net(\"vss\"), b = net(\"vss\")";
    for (call, message) in [
        (
            format!("nmos(\"M1\", \"core\", {mos}, w = 1, l = 1, copies = 2)"),
            "`copies` stands beside `size` alone: where a part takes its sizes by keyword, \
             `multiplier` says it",
        ),
        (
            format!("nmos(\"M1\", \"core\", {mos}, size = p().header, copies = 0)"),
            "`copies` is 0: a count of copies is positive",
        ),
        (
            format!("nmos(\"M1\", \"core\", {mos}, size = p().header, copies = -1)"),
            "`copies` is -1: a count of copies is positive",
        ),
        (
            format!("nmos(\"M1\", \"core\", {mos}, size = p().header, copies = 2.0)"),
            "`copies` is a float: a count is an int",
        ),
        (
            format!("nmos(\"M1\", \"core\", {mos}, size = p().header, copies = 2147483647 + 1)"),
            "`copies` is 2147483648, beyond the 32 bits that a circuit holds",
        ),
        (
            format!(
                "nmos(\"M1\", \"core\", {mos}, \
                 size = dummy_switch_size(p().header, 2), copies = 2)"
            ),
            "`dummy_switch_size` takes no `copies` beside it: its ratio says how wide the \
             dummy is, and its multiplier is its switch's",
        ),
        (
            "resistor(\"R1\", \"poly_high\", a = net(\"a\"), b = net(\"b\"), body = net(\"vss\"), l = 1, \
             copies = 2)"
                .to_string(),
            "`resistor` takes no `copies`: its terminals are `a`, `b` and `body`, and its size `l`, \
             `w` and `multiplier`",
        ),
    ] {
        assert_eq!(refusal(&call), message, "{call}");
    }
}

#[test]
fn a_dummy_switch_size_is_its_switchs_at_its_ratio() {
    let mos = "d = net(\"b\"), g = net(\"a\"), s = net(\"b\"), b = net(\"vss\")";
    // p().header is 2000 nm in two fingers, 500 nm long.
    let script = after_ports(&format!(
        "nmos(\"MD1\", \"core\", {mos}, size = dummy_switch_size(p().header, (1, 2)))\n\
         nmos(\"MD2\", \"core\", {mos}, size = dummy_switch_size(p().header, [3, 4]))\n\
         nmos(\"MD3\", \"core\", {mos}, size = dummy_switch_size(p().header, 2))"
    ));
    let described = outcome(&script);
    for (part, width, fingers, line) in [
        // Fewer fingers of the switch's width.
        ("MD1", 1000, 1, 2),
        // As many fingers, each narrower.
        ("MD2", 1500, 2, 3),
        ("MD3", 4000, 4, 4),
    ] {
        let stated = format!(
            "part {part} nmos core d=b g=a s=b b=vss width_nm={width} length_nm=500 \
             fingers={fingers} multiplier=1 at {line}:1"
        );
        assert!(described.contains(&stated), "{described}");
    }
}

#[test]
fn a_dummy_switch_size_is_refused_in_the_vocabularys_words() {
    for (call, message) in [
        (
            "dummy_switch_size(p().header, (0, 1))",
            "a dummy switch's ratio is positive, not 0",
        ),
        (
            "dummy_switch_size(p().header, (1, -2))",
            "a dummy switch's ratio is positive, not -1/2",
        ),
        (
            "dummy_switch_size(p().header, (1, 3))",
            "a dummy switch 1/3 as wide as 2 fingers 2000 nm wide in all would have fingers \
             333.333 nm wide, no whole number of nanometres",
        ),
        (
            "dummy_switch_size(p().header, (1, 0))",
            "`ratio` is (1, 0), whose denominator is 0",
        ),
        (
            "dummy_switch_size(p().header, 0.5)",
            "`ratio` is a float: a ratio is an int, or a pair of ints, its numerator and its \
             denominator, as `(1, 2)`",
        ),
        (
            "dummy_switch_size(p().inner, 1)",
            "`size` is a `ledare.procedural_test.Inner`: a switch's, a `ledare.MosfetSize` of \
             `p()`",
        ),
        (
            "dummy_switch_size(dummy_switch_size(p().header, 1), 1)",
            "`size` is a dummy_switch_size: a switch's, a `ledare.MosfetSize` of `p()`",
        ),
        (
            "dummy_switch_size(p().header, 1, copies = 2)",
            "`dummy_switch_size` takes no `copies`: it takes no keywords",
        ),
    ] {
        assert_eq!(refusal(call), message, "{call}");
    }
}

#[test]
fn a_resistor_takes_its_width_or_none() {
    let script = after_ports(
        "resistor(\"R1\", \"poly_high\", a = net(\"a\"), b = net(\"b\"), body = net(\"vss\"), l = 2000, \
         w = None, multiplier = 2)\n\
         resistor(\"R2\", \"poly_high\", a = net(\"a\"), b = net(\"b\"), body = net(\"vss\"), l = 2000)",
    );
    let described = outcome(&script);
    assert!(
        described.contains(
            "part R1 resistor poly_high a=a b=b body=vss length_nm=2000 multiplier=2 at 2:1"
        ),
        "{described}"
    );
}

#[test]
fn an_instance_and_no_connect_refuse_their_arguments_in_their_words() {
    for (call, message) in [
        (
            "instance(\"XL\", child(\"left\"), a = net(\"a\"), b = None, vss = net(\"vss\"))",
            "`b` is None: a connection is on a net, `net(\"...\")`, or `no_connect()` where it is left open",
        ),
        (
            "instance(\"XL\", child(\"left\"), a = net(\"a\"), b = no_connect(3), vss = net(\"vss\"))",
            "`name` is an int: a net's name, a str",
        ),
        (
            "instance(\"XL\", child(\"left\"), a = net(\"a\"), b = no_connect(\"1x\"), vss = net(\"vss\"))",
            "`1x` is no net's name: a letter or `_`, then letters, digits, `_`, `.`, `[` and `]`",
        ),
        ("child(3)", "`field` is an int: a field's name, a str"),
        (
            "value_in(p().reference_current, 1)",
            "`unit` is an int: a unit, a str",
        ),
    ] {
        assert_eq!(refusal(call), message, "{call}");
    }
}

#[test]
fn no_connect_with_none_names_no_net() {
    let script = "ports([inp(\"a\"), out(\"b\")])\n\
                  instance(\"XL\", child(\"left\"), a = net(\"a\"), b = net(\"b\"), vss = no_connect(None))\n";
    assert!(
        outcome(script).contains("vss=XL.vss (open)"),
        "{}",
        outcome(script)
    );
}

#[test]
fn an_intent_refuses_its_arguments_in_its_words() {
    for (call, message) in [
        (
            "precise_match([part(\"R1\"), 2])",
            "`members` takes a part, not an int: write `part(\"M1\")`",
        ),
        (
            "moderate_match([part(\"R1\")], electrical = \"wiring_drop_match\")",
            "`electrical` is a str: None, for the preset's own, or a list of electrical \
             intents' names",
        ),
        (
            "minimal_match([part(\"R1\")], without = [1])",
            "`without` holds an int: a list of geometric intents' names",
        ),
        (
            "precise_match([part(\"R1\")], electric = [])",
            "`precise_match` takes no `electric`: its keywords are `electrical` and \
             `without`",
        ),
        (
            "symmetric(part(\"R1\"), 2)",
            "`b` takes a part, not an int: write `part(\"M1\")`",
        ),
        (
            "parasitic_symmetry(net = [\"a\"])",
            "`parasitic_symmetry` takes no `net`: its keywords are `nets`, \
             `capacitance`, `resistance` and `exclude_capacitances`",
        ),
        (
            "parasitic_symmetry(nets = net(\"a\"))",
            "`nets` takes a list of nets, not a net",
        ),
        (
            "parasitic_symmetry(capacitance = None)",
            "`capacitance` is None: True or False",
        ),
        (
            "parasitic_symmetry(exclude_capacitances = (net(\"a\"), net(\"b\")))",
            "`exclude_capacitances` is a tuple: a list of pairs of nets, each a tuple or a \
             list of two",
        ),
        (
            "parasitic_symmetry(exclude_capacitances = [(net(\"a\"), net(\"b\"), net(\"vss\"))])",
            "`exclude_capacitances` holds (net(\"a\"), net(\"b\"), net(\"vss\")): a list of pairs \
             of nets, each a tuple or a list of two",
        ),
        (
            "parasitic_symmetry(exclude_capacitances = [net(\"ab\")])",
            "`exclude_capacitances` holds a net: a list of pairs of nets, each a tuple or a \
             list of two",
        ),
        (
            "parasitic_symmetry(exclude_capacitances = [(net(\"a\"), \"b\")])",
            "a pair of `exclude_capacitances` takes a net, not a string: write `net(\"b\")`",
        ),
        (
            "aging_critical(None)",
            "`device` takes a part, not None: write `part(\"M1\")`",
        ),
        (
            "aging_critical(\"R1\")",
            "`device` takes a part, not a string: write `part(\"R1\")`",
        ),
        (
            "aging_critical(net(\"a\"))",
            "`device` takes a part, and `net(\"a\")` is a net",
        ),
    ] {
        assert_eq!(refusal(call), message, "{call}");
    }
}

#[test]
fn the_new_intents_refuse_their_arguments_in_their_words() {
    for (call, message) in [
        (
            "sensitive(1)",
            "`net` takes a net, not an int: write `net(\"tail\")`",
        ),
        (
            "aggressor(net(\"a\"), swing = 1)",
            "`aggressor` takes no `swing`: it takes no keywords",
        ),
        (
            "speed_critical(None)",
            "`net` takes a net, not None: write `net(\"tail\")`",
        ),
        (
            "resistance_critical([net(\"a\")])",
            "`net` takes a net, not a list: write `net(\"tail\")`",
        ),
        (
            "mirrored(part(\"R1\"), 2)",
            "`b` takes a part, not an int: write `part(\"M1\")`",
        ),
        (
            "mirrored(part(\"R1\"), part(\"R2\"), axis = 1)",
            "`mirrored` takes no `axis`: it takes no keywords",
        ),
        (
            "forward_biased(term(\"M1.d\"))",
            "`forward_biased` takes `why = `, which is left out",
        ),
        (
            "forward_biased(term(\"M1.d\"), why = \"x\", because = \"y\")",
            "`forward_biased` takes no `because`: its keyword is `why`",
        ),
        (
            "forward_biased(part(\"M1\"), why = \"x\")",
            "`junction` takes a terminal, and `part(\"M1\")` is a part",
        ),
        (
            "forward_biased(term(\"M1.d\"), why = None)",
            "`why` is None: a reason, a str",
        ),
        (
            "dummy_switch(part(\"MD\"), node = net(\"a\"), ratio = 1)",
            "`dummy_switch` takes `switch = `, which is left out",
        ),
        (
            "dummy_switch(part(\"MD\"), switch = part(\"MS\"), ratio = 1)",
            "`dummy_switch` takes `node = `, which is left out",
        ),
        (
            "dummy_switch(part(\"MD\"), switch = part(\"MS\"), node = net(\"a\"))",
            "`dummy_switch` takes `ratio = `, which is left out",
        ),
        (
            "dummy_switch(part(\"MD\"), switch = part(\"MS\"), node = net(\"a\"), ratio = 1, width = 2)",
            "`dummy_switch` takes no `width`: its keywords are `switch`, `node` and `ratio`",
        ),
        (
            "dummy_switch(part(\"MD\"), switch = part(\"MS\"), node = net(\"a\"), ratio = 0.5)",
            "`ratio` is a float: a ratio is an int, or a pair of ints, its numerator and its \
             denominator, as `(1, 2)`",
        ),
        (
            "dummy_switch(part(\"MD\"), switch = part(\"MS\"), node = net(\"a\"), ratio = True)",
            "`ratio` is a bool: a ratio is an int, or a pair of ints, its numerator and its \
             denominator, as `(1, 2)`",
        ),
        (
            "dummy_switch(part(\"MD\"), switch = part(\"MS\"), node = net(\"a\"), ratio = (1, 2, 3))",
            "`ratio` is (1, 2, 3): a ratio is an int, or a pair of ints, its numerator and its \
             denominator, as `(1, 2)`",
        ),
        (
            "dummy_switch(part(\"MD\"), switch = part(\"MS\"), node = net(\"a\"), ratio = (1, 2.0))",
            "`ratio` holds a float: a ratio is an int, or a pair of ints, its numerator and its \
             denominator, as `(1, 2)`",
        ),
        (
            "dummy_switch(part(\"MD\"), switch = part(\"MS\"), node = net(\"a\"), ratio = (1, 0))",
            "`ratio` is (1, 0), whose denominator is 0",
        ),
        (
            "dummy_switch(part(\"MD\"), switch = part(\"MS\"), node = net(\"a\"), ratio = 1 << 64)",
            "`ratio` is 18446744073709551616, beyond the 64 bits that a circuit holds",
        ),
        (
            "common_centroid(part(\"R1\"))",
            "`members` takes a list of parts, not a part",
        ),
        (
            "wiring_drop_match([part(\"R1\")], members = [])",
            "`wiring_drop_match` takes no `members`: it takes no keywords",
        ),
    ] {
        assert_eq!(refusal(call), message, "{call}");
    }
}

#[test]
fn a_ratio_is_an_int_or_a_pair_as_given() {
    let script = after_ports(
        "nmos(\"MS\", \"core\", d = net(\"a\"), g = net(\"b\"), s = net(\"vss\"), b = net(\"vss\"), w = 1, l = 1)\n\
         nmos(\"MD\", \"core\", d = net(\"a\"), g = net(\"b\"), s = net(\"a\"), b = net(\"vss\"), w = 1, l = 1)\n\
         intents([\n\
         dummy_switch(part(\"MD\"), switch = part(\"MS\"), node = net(\"a\"), ratio = 2),\n\
         dummy_switch(part(\"MD\"), switch = part(\"MS\"), node = net(\"a\"), ratio = [2, 4]),\n\
         ])",
    );
    let described = outcome(&script);
    assert!(
        described.contains("intent dummy_switch dummy=MD switch=MS node=a ratio=2/1 at 5:1"),
        "{described}"
    );
    // Unreduced: the finish's Fraction reduces it.
    assert!(
        described.contains("intent dummy_switch dummy=MD switch=MS node=a ratio=2/4 at 6:1"),
        "{described}"
    );
}

#[test]
fn a_word_copies_what_it_records_at_its_call() {
    // A list that the script changes after it gave it to a word changes no
    // declaration, though `intents` takes the word's value after.
    let script = after_ports(
        "resistor(\"R1\", \"poly_high\", a = net(\"a\"), b = net(\"b\"), body = net(\"vss\"), l = 2000)\n\
         resistor(\"R2\", \"poly_high\", a = net(\"a\"), b = net(\"b\"), body = net(\"vss\"), l = 2000)\n\
         members = [part(\"R1\"), part(\"R2\")]\n\
         matched = precise_match(members)\n\
         members.append(part(\"R3\"))\n\
         intents([matched])",
    );
    assert!(
        outcome(&script).contains("intent precise_match members=[R1, R2] at 5:11"),
        "{}",
        outcome(&script)
    );
}

#[test]
fn intents_refuses_what_is_no_list_of_intents() {
    for (call, message) in [
        (
            "intents((symmetric(part(\"a\"), part(\"b\")),))",
            "`intents` is a tuple: a list of intents, as `symmetric(part(\"M1\"), part(\"M2\"))` gives one",
        ),
        (
            "intents([\"a\"])",
            "`intents` holds a str at index 0: a list of intents, as `symmetric(part(\"M1\"), part(\"M2\"))` \
             gives one",
        ),
        (
            "intents([symmetric(part(\"a\"), part(\"b\")), inp(\"c\")])",
            "`intents` holds a port at index 1: a list of intents, as `symmetric(part(\"M1\"), part(\"M2\"))` \
             gives one",
        ),
        (
            "intents([], order = 1)",
            "`intents` takes no `order`: it takes no keywords",
        ),
    ] {
        assert_eq!(refusal(call), message, "{call}");
    }
    assert!(
        error("ports([symmetric(part(\"a\"), part(\"b\"))])").ends_with(
            "`ports` holds an intent: a list of ports or port groups, as `inp(\"a\")` or \
             `port_group(\"g\", [...])` gives one"
        ),
        "{}",
        error("ports([symmetric(part(\"a\"), part(\"b\"))])")
    );
}

#[test]
fn intents_states_its_list_in_its_order_and_none_without_it() {
    let script = after_ports(
        "resistor(\"R1\", \"poly_high\", a = net(\"a\"), b = net(\"b\"), body = net(\"vss\"), l = 2000)\n\
         resistor(\"R2\", \"poly_high\", a = net(\"a\"), b = net(\"b\"), body = net(\"vss\"), l = 2000)\n\
         later = symmetric(part(\"R1\"), part(\"R2\"))\n\
         intents([minimal_match([part(\"R1\"), part(\"R2\")]), later])",
    );
    let described = outcome(&script);
    let intents: Vec<&str> = described
        .lines()
        .filter(|line| line.starts_with("intent "))
        .collect();
    assert_eq!(
        intents,
        [
            "intent minimal_match members=[R1, R2] at 5:10",
            "intent symmetric a=R1 b=R2 at 4:9",
        ],
        "{described}"
    );
    // An empty list states none, as no call does.
    let none = after_ports(
        "resistor(\"R1\", \"poly_high\", a = net(\"a\"), b = net(\"b\"), body = net(\"vss\"), l = 2000)",
    );
    assert!(!outcome(&none).contains("intent "), "{}", outcome(&none));
    let empty = format!("{none}intents([])\n");
    assert_eq!(outcome(&empty), outcome(&none));
}

#[test]
fn the_intents_namespace_is_gone() {
    assert!(
        error("intent.symmetric(\"a\", \"b\")").contains("Variable `intent` not found"),
        "{}",
        error("intent.symmetric(\"a\", \"b\")")
    );
}

#[test]
fn a_child_reads_its_ports() {
    let script = "fail(repr(child(\"right\").ports[2]) + \" \" + repr(dir(child(\"left\"))))\n";
    assert_eq!(
        error(script),
        "test.schi.star:1:1: fail: struct(name=\"clk\", direction=\"input\", role=\"clock\", \
         complement=\"clkb\", group=None) [\"port_group\", \"ports\"]"
    );
}

#[test]
fn a_child_reads_its_port_groups() {
    use buffa::EnumValue;
    use circuit_rust_proto::ledare::{Module, Package, Port, module, port};

    let make_port = |name: &str, dir: port::Direction, role: port::Role, group: &str| Port {
        name: name.to_string(),
        direction: EnumValue::from(dir),
        role: EnumValue::from(role),
        group: group.to_string(),
        ..Default::default()
    };
    let b0 = make_port(
        "b0",
        port::Direction::INPUT,
        port::Role::SIGNAL,
        "bottom_plates",
    );
    let mut child_pkg = Package {
        top: "array".to_string(),
        modules: vec![Module {
            name: "array".to_string(),
            kind: EnumValue::from(module::Kind::MANUFACTURABLE),
            ports: vec![
                make_port("top", port::Direction::OUTPUT, port::Role::SIGNAL, ""),
                b0,
                make_port(
                    "b1",
                    port::Direction::INPUT,
                    port::Role::SIGNAL,
                    "bottom_plates",
                ),
                make_port(
                    "bd",
                    port::Direction::INPUT,
                    port::Role::SIGNAL,
                    "bottom_plates",
                ),
                // An unrelated input port outside `bottom_plates` does not appear in the group.
                make_port("en", port::Direction::INPUT, port::Role::SIGNAL, ""),
                make_port("vss", port::Direction::INOUT, port::Role::GROUND, ""),
            ],
            body: Some(module::Body::Netlist(Box::default())),
            ..Default::default()
        }],
        ..Default::default()
    };
    let mut kids = crate::testing::children();
    kids.insert("dac".to_string(), child_pkg.clone());

    let run = |script: &str, children: &std::collections::BTreeMap<String, Package>| -> String {
        let inputs = crate::Inputs::new(
            crate::testing::NAME,
            script.to_string(),
            crate::testing::parameters(),
            children,
        )
        .expect("inputs");
        match declare(&inputs) {
            Ok(d) => crate::describe(&d),
            Err(diags) => diags
                .iter()
                .map(|d| d.render(crate::testing::NAME, script))
                .collect::<String>()
                .lines()
                .next()
                .unwrap_or_default()
                .to_string(),
        }
    };

    // Ordered group members carry local metadata and their group name; `.ports` remains flat.
    let inspect = concat!(
        "c = child(\"dac\")\n",
        "g = c.port_group(\"bottom_plates\")\n",
        "fail(repr([(p.name, p.direction, p.role, p.group) for p in g]) + \" | \" + \
         repr([(p.name, p.group) for p in c.ports]))\n",
    );
    assert_eq!(
        run(inspect, &kids),
        "test.schi.star:3:1: fail: \
         [(\"b0\", \"input\", \"signal\", \"bottom_plates\"), \
          (\"b1\", \"input\", \"signal\", \"bottom_plates\"), \
          (\"bd\", \"input\", \"signal\", \"bottom_plates\")] | \
         [(\"top\", None), (\"b0\", \"bottom_plates\"), (\"b1\", \"bottom_plates\"), \
          (\"bd\", \"bottom_plates\"), (\"en\", None), (\"vss\", None)]"
    );

    // Missing group lists available groups.
    assert_eq!(
        run("child(\"dac\").port_group(\"nope\")\n", &kids),
        "test.schi.star:1:1: child `dac` has no port group 'nope' (available port groups: \
         'bottom_plates')"
    );
    // Child with no groups says none are declared.
    assert_eq!(
        run("child(\"left\").port_group(\"nope\")\n", &kids),
        "test.schi.star:1:1: child `left` has no port group 'nope' (no port groups are declared)"
    );
    // Argument and keyword checks.
    assert_eq!(
        run("child(\"dac\").port_group(1)\n", &kids),
        "test.schi.star:1:1: `name` is an int: a port group's name, a str"
    );
    assert_eq!(
        run(
            "child(\"dac\").port_group(\"bottom_plates\", extra = 1)\n",
            &kids
        ),
        "test.schi.star:1:1: `port_group` takes no `extra`: it takes no keywords"
    );
    // Reversing group members in the child changes returned order.
    child_pkg.modules[0].ports.swap(1, 2);
    kids.insert("dac".to_string(), child_pkg);
    assert_eq!(
        run(
            "fail(repr([p.name for p in child(\"dac\").port_group(\"bottom_plates\")]))\n",
            &kids
        ),
        "test.schi.star:1:1: fail: [\"b1\", \"b0\", \"bd\"]"
    );
}

/// The host's own words, which no table of the vocabulary holds: `p`,
/// `child`, `port_group`, `instance`, `box`, `triangle`, `trapezoid`, `drawn`,
/// `symbol_pin` and the kinds of reference, which a drawn schematic's front end takes by the same names but
/// which take no table; and `value_in`, `ports`, `intents`, `symbol` and
/// `no_connect`, a script's alone (proposals/done/schematic_format.md, "Words,
/// keywords and names"; proposals/done/schematic_geometry.md, Step 5A).
const OWN: [&str; 19] = [
    "p",
    "value_in",
    "child",
    "port_group",
    "ports",
    "intents",
    "symbol",
    "box",
    "triangle",
    "trapezoid",
    "drawn",
    "symbol_pin",
    "net",
    "pin",
    "term",
    "part",
    "port",
    "instance",
    "no_connect",
];

#[test]
fn the_hosts_words_are_the_vocabularys_and_its_own() {
    // The globals of a run, every host's words among them, but Starlark's.
    let standard = GlobalsBuilder::standard().build();
    let standard: Vec<&str> = standard.names().map(|name| name.as_str()).collect();
    let mut read: Vec<String> = procedural_host::globals(host_words)
        .names()
        .map(|name| name.as_str().to_string())
        .filter(|name| !standard.contains(&name.as_str()))
        .collect();
    read.sort();
    let mut expected: Vec<String> = schematic_words::words()
        .chain(OWN)
        .map(str::to_string)
        .collect();
    expected.sort();
    assert_eq!(read, expected);
}

#[test]
fn each_port_word_declares_its_tables_port() {
    for word in &PORT_WORDS {
        let script = format!("ports([{}(\"a\", no_connect = True)])\n", word.word);
        let declarations = declare(&inputs(&script)).expect("the declarations");
        let port = &declarations.ports[0].port;
        assert_eq!(
            port.direction.as_known(),
            Some(word.direction),
            "{}",
            word.word
        );
        assert_eq!(port.role.as_known(), Some(word.role), "{}", word.word);
    }
}

#[test]
fn each_device_word_declares_its_tables_kind_and_terminals() {
    for word in &DEVICE_WORDS {
        let connections: String = word
            .terminals
            .iter()
            .map(|connection| format!(", {connection} = net(\"a\")"))
            .collect();
        let script = format!(
            "ports([inp(\"a\")])\n{}(\"X\", \"class\"{connections}, w = 1, l = 1)\n",
            word.word
        );
        let declarations = declare(&inputs(&script)).expect("the declarations");
        let Some(part::Part::Device(device)) = &declarations.parts[0].part else {
            panic!("no device: {declarations:?}");
        };
        assert_eq!(device.kind.as_known(), Some(word.kind), "{}", word.word);
        let stated: Vec<&str> = device
            .connections
            .iter()
            .map(|connection| connection.name.as_str())
            .collect();
        assert_eq!(stated, word.terminals, "{}", word.word);
    }
}

#[test]
fn each_mosfet_word_takes_its_tables_sizes_as_one() {
    // `size` and `copies`, in the table's order, and the words that give a
    // size at `size`, each with what it takes by position.
    let mut mosfets = 0;
    for word in DEVICE_WORDS.iter().filter(|word| !word.by_size.is_empty()) {
        assert_eq!(names(word.by_size), ["size", "copies"], "{}", word.word);
        let connections: String = word
            .terminals
            .iter()
            .map(|connection| format!(", {connection} = net(\"a\")"))
            .collect();
        let mut calls = vec![format!(
            "{}(\"X0\", \"core\"{connections}, size = p().header, copies = 2)",
            word.word
        )];
        for (index, size) in SIZE_WORDS.iter().enumerate() {
            assert_eq!(size.positional, ["size", "ratio"], "{}", size.word);
            calls.push(format!(
                "{}(\"X{}\", \"core\"{connections}, size = {}(p().header, 1))",
                word.word,
                index + 1,
                size.word
            ));
        }
        let script = format!("ports([inp(\"a\")])\n{}\n", calls.join("\n"));
        let declarations = declare(&inputs(&script)).expect("the declarations");
        assert_eq!(declarations.parts.len(), calls.len(), "{}", word.word);
        mosfets += 1;
    }
    assert_eq!(mosfets, 2);
}

#[test]
fn each_intent_word_declares_the_intent_of_its_word() {
    // A call of each intent's word, in its table's order.
    let calls = [
        (
            "precise_match",
            "precise_match([part(\"R1\"), part(\"R2\")])",
        ),
        (
            "moderate_match",
            "moderate_match([part(\"R1\"), part(\"R2\")])",
        ),
        (
            "minimal_match",
            "minimal_match([part(\"R1\"), part(\"R2\")])",
        ),
        ("symmetric", "symmetric(part(\"R1\"), part(\"R2\"))"),
        ("parasitic_symmetry", "parasitic_symmetry()"),
        ("aging_critical", "aging_critical(part(\"R1\"))"),
        ("sensitive", "sensitive(net(\"a\"))"),
        ("aggressor", "aggressor(net(\"a\"))"),
        ("speed_critical", "speed_critical(net(\"a\"))"),
        ("resistance_critical", "resistance_critical(net(\"a\"))"),
        (
            "forward_biased",
            "forward_biased(term(\"R1.d\"), why = \"x\")",
        ),
        ("mirrored", "mirrored(part(\"R1\"), part(\"R2\"))"),
        (
            "dummy_switch",
            "dummy_switch(part(\"R1\"), switch = part(\"R2\"), node = net(\"a\"), ratio = 1)",
        ),
        (
            "differential_pair",
            "differential_pair(part(\"R1\"), part(\"R2\"))",
        ),
    ];
    let words: Vec<&str> = calls.iter().map(|(word, _)| *word).collect();
    assert_eq!(words, INTENT_WORDS.map(|word| word.word));
    let groups: Vec<(&str, String)> = GROUP_WORDS
        .iter()
        .map(|group| {
            (
                group.word,
                format!("{}([part(\"R1\"), part(\"R2\")])", group.word),
            )
        })
        .collect();
    let every: Vec<(&str, String)> = calls
        .iter()
        .map(|(word, call)| (*word, call.to_string()))
        .chain(groups)
        .collect();
    let stated: Vec<String> = every.iter().map(|(_, call)| format!("{call},\n")).collect();
    let script = after_ports(&format!(
        "resistor(\"R1\", \"poly_high\", a = net(\"a\"), b = net(\"b\"), body = net(\"vss\"), l = 2000)\n\
         resistor(\"R2\", \"poly_high\", a = net(\"a\"), b = net(\"b\"), body = net(\"vss\"), l = 2000)\n\
         intents([\n{}])",
        stated.concat()
    ));
    let declarations = declare(&inputs(&script)).expect("the declarations");
    let declared: Vec<&str> = declarations
        .intents
        .iter()
        .map(|declared| word_of(declared.intent.as_ref().expect("an intent")))
        .collect();
    let expected: Vec<&str> = every.iter().map(|(word, _)| *word).collect();
    assert_eq!(declared, expected);
    assert_eq!(declared.len(), 34);
}

#[test]
fn port_group_expands_in_place_and_preserves_member_and_group_places() {
    let script = concat!(
        "ports([\n",
        "    out(\"top\"),\n",
        "    port_group(\"bottom_plates\", [\n",
        "        inp(\"b0\"),\n",
        "        inp(\"b1\"),\n",
        "    ]),\n",
        "    port_group(\"solo\", [clock(\"clk\", complement = port(\"clkb\"))]),\n",
        "    clock(\"clkb\", complement = port(\"clk\")),\n",
        "    ground(\"vss\", no_connect = True),\n",
        "])\n",
        "resistor(\"R0\", \"poly_high\", a = net(\"b0\"), b = net(\"top\"), body = net(\"clk\"), l = 2000)\n",
        "resistor(\"R1\", \"poly_high\", a = net(\"b1\"), b = net(\"top\"), body = net(\"clkb\"), l = 2000)\n",
    );
    let declarations = declare(&inputs(script)).expect("grouped script declares");
    let names: Vec<(&str, &str)> = declarations
        .ports
        .iter()
        .map(|p| (p.port.name.as_str(), p.port.group.as_str()))
        .collect();
    assert_eq!(
        names,
        [
            ("top", ""),
            ("b0", "bottom_plates"),
            ("b1", "bottom_plates"),
            ("clk", "solo"),
            ("clkb", ""),
            ("vss", ""),
        ]
    );
    // Member places point to each member call, and port_groups record each port_group call.
    assert_eq!(declarations.ports[1].place.call.line, 4);
    assert_eq!(declarations.ports[2].place.call.line, 5);
    assert_eq!(declarations.ports[3].place.call.line, 7);
    assert_eq!(declarations.port_groups.len(), 2);
    assert_eq!(declarations.port_groups[0].name, "bottom_plates");
    assert_eq!(declarations.port_groups[0].place.call.line, 3);
    assert_eq!(declarations.port_groups[1].name, "solo");
    assert_eq!(declarations.port_groups[1].place.call.line, 7);
}

#[test]
fn port_group_refuses_invalid_shapes_duplicates_reuses_and_unused_groups() {
    // Empty group, nested group, invalid name, non-list, non-port, unknown keyword.
    for (script, expected) in [
        (
            "ports([port_group(\"empty\", [])])\n",
            "port group `empty` has no ports: a port group must contain at least one port",
        ),
        (
            "ports([port_group(\"outer\", [port_group(\"inner\", [inp(\"a\")])])])\n",
            "`port_group` can't contain another `port_group`",
        ),
        (
            "ports([port_group(\"1bad\", [inp(\"a\")])])\n",
            "`1bad` is no port group's name: a letter or `_`, then letters, digits and `_`",
        ),
        (
            "ports([port_group(\"g\", (inp(\"a\"),))])\n",
            "`port_group`'s `ports` is a tuple: a list of ports, as `inp(\"a\")` gives one",
        ),
        (
            "ports([port_group(\"g\", [\"a\"])])\n",
            "`port_group` holds a str: a list of ports, as `inp(\"a\")` gives one",
        ),
        (
            "ports([port_group(\"g\", [inp(\"a\")], edge = \"top\")])\n",
            "`port_group` takes no `edge`: it takes no keywords",
        ),
    ] {
        assert!(
            error(script).ends_with(expected),
            "{script}: {}",
            error(script)
        );
    }

    // Adjacent and non-adjacent duplicate group names report both locations.
    let adjacent = concat!(
        "ports([\n",
        "    port_group(\"g\", [inp(\"a\")]),\n",
        "    port_group(\"g\", [inp(\"b\")]),\n",
        "])\n",
    );
    assert_eq!(
        error(adjacent),
        "test.schi.star:3:5: the port group `g` is stated twice, first at line 2"
    );
    let separated = concat!(
        "ports([\n",
        "    port_group(\"g\", [inp(\"a\")]),\n",
        "    ground(\"vss\"),\n",
        "    port_group(\"g\", [inp(\"b\")]),\n",
        "])\n",
    );
    assert_eq!(
        error(separated),
        "test.schi.star:4:5: the port group `g` is stated twice, first at line 2"
    );

    // Duplicate port names across groups and ungrouped ports report both locations.
    let dup_port_across = concat!(
        "ports([\n",
        "    inp(\"a\"),\n",
        "    port_group(\"g\", [inp(\"a\")]),\n",
        "])\n",
    );
    assert_eq!(
        error(dup_port_across),
        "test.schi.star:3:22: the port `a` is stated twice, first at line 2"
    );
    let dup_port_in_group = concat!(
        "ports([\n",
        "    port_group(\"g\", [\n",
        "        inp(\"a\"),\n",
        "        inp(\"a\"),\n",
        "    ]),\n",
        "])\n",
    );
    assert_eq!(
        error(dup_port_in_group),
        "test.schi.star:4:9: the port `a` is stated twice, first at line 3"
    );

    // Reusing the exact same PortValue twice is caught in every position,
    // including plain `ports([p, p])`.
    let reuse_plain = "p0 = inp(\"a\")\nports([p0, p0])\n";
    assert_eq!(
        error(reuse_plain),
        "test.schi.star:2:1: the port `a` of line 1 is used more than once: each port \
         declaration is used once"
    );
    let reuse_in_group = "p0 = inp(\"a\")\nports([port_group(\"g\", [p0, p0])])\n";
    assert_eq!(
        error(reuse_in_group),
        "test.schi.star:2:8: the port `a` of line 1 is used more than once: each port \
         declaration is used once"
    );
    let reuse_across_groups = concat!(
        "p0 = inp(\"a\")\n",
        "g1 = port_group(\"g1\", [p0])\n",
        "g2 = port_group(\"g2\", [p0])\n",
        "ports([g1, g2])\n",
    );
    assert_eq!(
        error(reuse_across_groups),
        "test.schi.star:3:6: the port `a` of line 1 is used more than once: each port \
         declaration is used once"
    );
    let reuse_group_and_ports = concat!(
        "p0 = inp(\"a\")\n",
        "g = port_group(\"g\", [p0])\n",
        "ports([g, p0])\n",
    );
    assert_eq!(
        error(reuse_group_and_ports),
        "test.schi.star:3:1: the port `a` of line 1 is used more than once: each port \
         declaration is used once"
    );
    let reuse_same_group_twice =
        concat!("g = port_group(\"g\", [inp(\"a\")])\n", "ports([g, g])\n",);
    assert_eq!(
        error(reuse_same_group_twice),
        "test.schi.star:2:1: `ports` holds the port group `g` of line 1 more than once: each \
         port group is stated once"
    );

    // Unused port group is reported, including when a later group with the same name IS used.
    let discarded_same_name = concat!(
        "port_group(\"outputs\", [inp(\"unused\", no_connect = True)])\n",
        "ports([port_group(\"outputs\", [inp(\"used\", no_connect = True)])])\n",
    );
    assert_eq!(
        error(discarded_same_name),
        "test.schi.star:1:1: the port group `outputs` is in no `ports([...])`: `port_group` \
         states nothing until `ports` takes its value"
    );
}
