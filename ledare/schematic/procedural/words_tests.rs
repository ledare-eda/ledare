//! Each refusal of a word's argument that no fixture shows, and what the
//! words record of their keywords; the fixtures hold one of each check of
//! "The checks and their errors".

use declarations_rust_proto::ledare::procedural::part;
use schematic_words::{DEVICE_WORDS, GROUP_WORDS, INTENT_WORDS, PORT_WORDS, word_of};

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
fn lists_read_as_a_reader_reads_them() {
    assert_eq!(listed::<&str>(&[]), "");
    assert_eq!(listed(&["a"]), "`a`");
    assert_eq!(listed(&["a", "b"]), "`a` and `b`");
    assert_eq!(listed(&["a", "b", "c"]), "`a`, `b` and `c`");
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
            "inp(\"a\", complement = \"b\")",
            "`inp` takes no `complement`: its keywords are `edge` and `no_connect`",
        ),
        (
            "clock(\"a\", edg = \"top\")",
            "`clock` takes no `edg`: its keywords are `edge`, `complement` and `no_connect`",
        ),
        (
            "inp(\"a\", edge = \"middle\")",
            "`edge` is \"middle\": an edge is None, \"top\", \"bottom\", \"left\" or \"right\"",
        ),
        (
            "inp(\"a\", edge = 1)",
            "`edge` is an int: an edge is None, \"top\", \"bottom\", \"left\" or \"right\"",
        ),
        (
            "clock(\"a\", complement = 1)",
            "`complement` is an int: None or a port's name",
        ),
        (
            "clock(\"a\", complement = \"a b\")",
            "`a b` is no port's name: a letter or `_`, then letters, digits and `_`",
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
            "`ports` is a tuple: a list of ports, as `inp(\"a\")` gives one",
        ),
        (
            "ports([inp(\"a\"), \"b\"])",
            "`ports` holds a str: a list of ports, as `inp(\"a\")` gives one",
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
    let mos = "d = \"b\", g = \"a\", s = \"vss\", b = \"vss\"";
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
            "`nmos` takes no `x`: its pins are `d`, `g`, `s` and `b`, and its size `w`, `l`, \
             `fingers` and `multiplier`, or `size`",
        ),
        (
            "resistor(\"R1\", \"poly_high\", a = \"a\", b = \"b\", body = \"vss\", c = 1)"
                .to_string(),
            "`resistor` takes no `c`: its pins are `a`, `b` and `body`, and its size `l`, `w` \
             and `multiplier`",
        ),
        (
            "diode(\"D1\", \"ndiode\", a = \"a\", c = \"b\", w = 1, l = 1, multiplier = 2)"
                .to_string(),
            "`diode` takes no `multiplier`: its pins are `a` and `c`, and its size `w` and `l`",
        ),
        (
            format!("nmos(\"M1\", \"core\", {mos}, l = 1)"),
            "`nmos` takes `w = `, which is left out",
        ),
        (
            "resistor(\"R1\", \"poly_high\", a = \"a\", b = \"b\", body = \"vss\")".to_string(),
            "`resistor` takes `l = `, which is left out",
        ),
        (
            "capacitor(\"C1\", \"mim\", a = \"a\", b = \"b\", w = None, l = 1)".to_string(),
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
            "`size` is an int: a `ledare.MosfetSize` of `p()`",
        ),
        (
            format!("nmos(\"M1\", \"core\", {mos}, size = p().inner)"),
            "`size` is a `ledare.procedural_test.Inner`: a `ledare.MosfetSize` of `p()`",
        ),
        (
            format!("nmos(\"M1\", \"core\", {mos}, size = p().header, multiplier = 2)"),
            "`size` is in place of `w`, `l`, `fingers` and `multiplier`, and the call gives \
             `multiplier` too",
        ),
        (
            "capacitor(\"C1\", \"mim\", a = 1, b = \"b\", w = 1, l = 1)".to_string(),
            "`a` is an int: a pin is a net's name, or `no_connect()` for one left open",
        ),
    ] {
        assert_eq!(refusal(&call), message, "{call}");
    }
}

#[test]
fn a_resistor_takes_its_width_or_none() {
    let script = after_ports(
        "resistor(\"R1\", \"poly_high\", a = \"a\", b = \"b\", body = \"vss\", l = 2000, \
         w = None, multiplier = 2)\n\
         resistor(\"R2\", \"poly_high\", a = \"a\", b = \"b\", body = \"vss\", l = 2000)",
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
            "instance(\"XL\", child(\"left\"), a = \"a\", b = None, vss = \"vss\")",
            "`b` is None: a pin is a net's name, or `no_connect()` for one left open",
        ),
        (
            "instance(\"XL\", child(\"left\"), a = \"a\", b = no_connect(3), vss = \"vss\")",
            "`name` is an int: a net's name, a str",
        ),
        (
            "instance(\"XL\", child(\"left\"), a = \"a\", b = no_connect(\"1x\"), vss = \"vss\")",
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
                  instance(\"XL\", child(\"left\"), a = \"a\", b = \"b\", vss = no_connect(None))\n";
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
            "precise_match([\"R1\", 2])",
            "`members` holds an int: a list of parts' names",
        ),
        (
            "moderate_match([\"R1\"], electrical = \"wiring_drop_match\")",
            "`electrical` is a str: None, for the preset's own, or a list of electrical \
             intents' names",
        ),
        (
            "minimal_match([\"R1\"], without = [1])",
            "`without` holds an int: a list of geometric intents' names",
        ),
        (
            "precise_match([\"R1\"], electric = [])",
            "`precise_match` takes no `electric`: its keywords are `electrical` and \
             `without`",
        ),
        (
            "symmetric(\"R1\", 2)",
            "`b` is an int: a part's name, a str",
        ),
        (
            "parasitic_symmetry(net = [\"a\"])",
            "`parasitic_symmetry` takes no `net`: its keywords are `nets`, \
             `capacitance`, `resistance` and `exclude_capacitances`",
        ),
        (
            "parasitic_symmetry(nets = \"a\")",
            "`nets` is a str: a list of nets",
        ),
        (
            "parasitic_symmetry(capacitance = None)",
            "`capacitance` is None: True or False",
        ),
        (
            "parasitic_symmetry(exclude_capacitances = (\"a\", \"b\"))",
            "`exclude_capacitances` is a tuple: a list of pairs of nets, each a tuple or a \
             list of two",
        ),
        (
            "parasitic_symmetry(exclude_capacitances = [(\"a\", \"b\", \"vss\")])",
            "`exclude_capacitances` holds (\"a\", \"b\", \"vss\"): a list of pairs of nets, \
             each a tuple or a list of two",
        ),
        (
            "parasitic_symmetry(exclude_capacitances = [\"ab\"])",
            "`exclude_capacitances` holds a str: a list of pairs of nets, each a tuple or a \
             list of two",
        ),
        (
            "aging_critical(None)",
            "`device` is None: a MOSFET's name, a str",
        ),
    ] {
        assert_eq!(refusal(call), message, "{call}");
    }
}

#[test]
fn the_new_intents_refuse_their_arguments_in_their_words() {
    for (call, message) in [
        ("sensitive(1)", "`net` is an int: a net's name, a str"),
        (
            "aggressor(\"a\", swing = 1)",
            "`aggressor` takes no `swing`: it takes no keywords",
        ),
        ("speed_critical(None)", "`net` is None: a net's name, a str"),
        (
            "resistance_critical([\"a\"])",
            "`net` is a list: a net's name, a str",
        ),
        ("mirrored(\"R1\", 2)", "`b` is an int: a part's name, a str"),
        (
            "mirrored(\"R1\", \"R2\", axis = 1)",
            "`mirrored` takes no `axis`: it takes no keywords",
        ),
        (
            "forward_biased(\"M1\", \"d\")",
            "`forward_biased` takes `why = `, which is left out",
        ),
        (
            "forward_biased(\"M1\", \"d\", why = \"x\", because = \"y\")",
            "`forward_biased` takes no `because`: its keyword is `why`",
        ),
        (
            "forward_biased(\"M1\", 1, why = \"x\")",
            "`terminal` is an int: a terminal, \"d\" or \"s\", a str",
        ),
        (
            "forward_biased(\"M1\", \"d\", why = None)",
            "`why` is None: a reason, a str",
        ),
        (
            "dummy_switch(\"MD\", node = \"a\", ratio = 1)",
            "`dummy_switch` takes `switch = `, which is left out",
        ),
        (
            "dummy_switch(\"MD\", switch = \"MS\", ratio = 1)",
            "`dummy_switch` takes `node = `, which is left out",
        ),
        (
            "dummy_switch(\"MD\", switch = \"MS\", node = \"a\")",
            "`dummy_switch` takes `ratio = `, which is left out",
        ),
        (
            "dummy_switch(\"MD\", switch = \"MS\", node = \"a\", ratio = 1, width = 2)",
            "`dummy_switch` takes no `width`: its keywords are `switch`, `node` and `ratio`",
        ),
        (
            "dummy_switch(\"MD\", switch = \"MS\", node = \"a\", ratio = 0.5)",
            "`ratio` is a float: a ratio is an int, or a pair of ints, its numerator and its \
             denominator, as `(1, 2)`",
        ),
        (
            "dummy_switch(\"MD\", switch = \"MS\", node = \"a\", ratio = True)",
            "`ratio` is a bool: a ratio is an int, or a pair of ints, its numerator and its \
             denominator, as `(1, 2)`",
        ),
        (
            "dummy_switch(\"MD\", switch = \"MS\", node = \"a\", ratio = (1, 2, 3))",
            "`ratio` is (1, 2, 3): a ratio is an int, or a pair of ints, its numerator and its \
             denominator, as `(1, 2)`",
        ),
        (
            "dummy_switch(\"MD\", switch = \"MS\", node = \"a\", ratio = (1, 2.0))",
            "`ratio` holds a float: a ratio is an int, or a pair of ints, its numerator and its \
             denominator, as `(1, 2)`",
        ),
        (
            "dummy_switch(\"MD\", switch = \"MS\", node = \"a\", ratio = (1, 0))",
            "`ratio` is (1, 0), whose denominator is 0",
        ),
        (
            "dummy_switch(\"MD\", switch = \"MS\", node = \"a\", ratio = 1 << 64)",
            "`ratio` is 18446744073709551616, beyond the 64 bits that a circuit holds",
        ),
        (
            "common_centroid(\"R1\")",
            "`members` is a str: a list of parts' names",
        ),
        (
            "wiring_drop_match([\"R1\"], members = [])",
            "`wiring_drop_match` takes no `members`: it takes no keywords",
        ),
    ] {
        assert_eq!(refusal(call), message, "{call}");
    }
}

#[test]
fn a_ratio_is_an_int_or_a_pair_as_given() {
    let script = after_ports(
        "nmos(\"MS\", \"core\", d = \"a\", g = \"b\", s = \"vss\", b = \"vss\", w = 1, l = 1)\n\
         nmos(\"MD\", \"core\", d = \"a\", g = \"b\", s = \"a\", b = \"vss\", w = 1, l = 1)\n\
         intents([\n\
         dummy_switch(\"MD\", switch = \"MS\", node = \"a\", ratio = 2),\n\
         dummy_switch(\"MD\", switch = \"MS\", node = \"a\", ratio = [2, 4]),\n\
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
        "resistor(\"R1\", \"poly_high\", a = \"a\", b = \"b\", body = \"vss\", l = 2000)\n\
         resistor(\"R2\", \"poly_high\", a = \"a\", b = \"b\", body = \"vss\", l = 2000)\n\
         members = [\"R1\", \"R2\"]\n\
         matched = precise_match(members)\n\
         members.append(\"R3\")\n\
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
            "intents((symmetric(\"a\", \"b\"),))",
            "`intents` is a tuple: a list of intents, as `symmetric(\"a\", \"b\")` gives one",
        ),
        (
            "intents([\"a\"])",
            "`intents` holds a str at index 0: a list of intents, as `symmetric(\"a\", \"b\")` \
             gives one",
        ),
        (
            "intents([symmetric(\"a\", \"b\"), inp(\"c\")])",
            "`intents` holds a port at index 1: a list of intents, as `symmetric(\"a\", \"b\")` \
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
        error("ports([symmetric(\"a\", \"b\")])")
            .ends_with("`ports` holds an intent: a list of ports, as `inp(\"a\")` gives one"),
        "{}",
        error("ports([symmetric(\"a\", \"b\")])")
    );
}

#[test]
fn intents_states_its_list_in_its_order_and_none_without_it() {
    let script = after_ports(
        "resistor(\"R1\", \"poly_high\", a = \"a\", b = \"b\", body = \"vss\", l = 2000)\n\
         resistor(\"R2\", \"poly_high\", a = \"a\", b = \"b\", body = \"vss\", l = 2000)\n\
         later = symmetric(\"R1\", \"R2\")\n\
         intents([minimal_match([\"R1\", \"R2\"]), later])",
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
        "resistor(\"R1\", \"poly_high\", a = \"a\", b = \"b\", body = \"vss\", l = 2000)",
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
        "test.star:1:1: fail: struct(name=\"clk\", direction=\"input\", role=\"clock\", \
         edge=None, complement=\"clkb\") [\"ports\"]"
    );
}

/// The host's own words, which no table of the vocabulary holds: `p`,
/// `child` and `instance`, which a drawn schematic's front end takes by the
/// same names but which take no table; and `value_in`, `ports`, `intents`
/// and `no_connect`, a script's alone (proposals/schematic_format.md,
/// "Words, keywords and names").
const OWN: [&str; 7] = [
    "p",
    "value_in",
    "child",
    "ports",
    "intents",
    "instance",
    "no_connect",
];

#[test]
fn the_hosts_words_are_the_vocabularys_and_its_own() {
    let globals = GlobalsBuilder::new().with(host_words).build();
    let mut read: Vec<String> = globals
        .names()
        .map(|name| name.as_str().to_string())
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
fn each_device_word_declares_its_tables_kind_and_pins() {
    for word in &DEVICE_WORDS {
        let pins: String = word
            .pins
            .iter()
            .map(|pin| format!(", {pin} = \"a\""))
            .collect();
        let script = format!(
            "ports([inp(\"a\")])\n{}(\"X\", \"class\"{pins}, w = 1, l = 1)\n",
            word.word
        );
        let declarations = declare(&inputs(&script)).expect("the declarations");
        let Some(part::Part::Device(device)) = &declarations.parts[0].part else {
            panic!("no device: {declarations:?}");
        };
        assert_eq!(device.kind.as_known(), Some(word.kind), "{}", word.word);
        let stated: Vec<&str> = device.pins.iter().map(|pin| pin.pin.as_str()).collect();
        assert_eq!(stated, word.pins, "{}", word.word);
    }
}

#[test]
fn each_intent_word_declares_the_intent_of_its_word() {
    // A call of each intent's word, in its table's order.
    let calls = [
        ("precise_match", "precise_match([\"R1\", \"R2\"])"),
        ("moderate_match", "moderate_match([\"R1\", \"R2\"])"),
        ("minimal_match", "minimal_match([\"R1\", \"R2\"])"),
        ("symmetric", "symmetric(\"R1\", \"R2\")"),
        ("parasitic_symmetry", "parasitic_symmetry()"),
        ("aging_critical", "aging_critical(\"R1\")"),
        ("sensitive", "sensitive(\"a\")"),
        ("aggressor", "aggressor(\"a\")"),
        ("speed_critical", "speed_critical(\"a\")"),
        ("resistance_critical", "resistance_critical(\"a\")"),
        (
            "forward_biased",
            "forward_biased(\"R1\", \"d\", why = \"x\")",
        ),
        ("mirrored", "mirrored(\"R1\", \"R2\")"),
        (
            "dummy_switch",
            "dummy_switch(\"R1\", switch = \"R2\", node = \"a\", ratio = 1)",
        ),
    ];
    let words: Vec<&str> = calls.iter().map(|(word, _)| *word).collect();
    assert_eq!(words, INTENT_WORDS.map(|word| word.word));
    let groups: Vec<(&str, String)> = GROUP_WORDS
        .iter()
        .map(|group| (group.word, format!("{}([\"R1\", \"R2\"])", group.word)))
        .collect();
    let every: Vec<(&str, String)> = calls
        .iter()
        .map(|(word, call)| (*word, call.to_string()))
        .chain(groups)
        .collect();
    let stated: Vec<String> = every.iter().map(|(_, call)| format!("{call},\n")).collect();
    let script = after_ports(&format!(
        "resistor(\"R1\", \"poly_high\", a = \"a\", b = \"b\", body = \"vss\", l = 2000)\n\
         resistor(\"R2\", \"poly_high\", a = \"a\", b = \"b\", body = \"vss\", l = 2000)\n\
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
    assert_eq!(declared.len(), 33);
}
