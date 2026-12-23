// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Unit tests for `symbol(...)`, `box`, `triangle`, `trapezoid`, `drawn`,
//! `pin`, `default_box` fallback, unused value tracking, and `Declarations`
//! byte-invariance (proposals/done/schematic_geometry.md, Step 5A).

use buffa::Message;
use schematic_geometry::symbol_proto::{Direction, shape};

use crate::testing::{error, inputs, outcome};
use crate::{declare, declare_with_symbol};

/// A valid minimal script body after `ports(...)`, so tests focus on `symbol`.
fn base_circuit(extra: &str) -> String {
    format!(
        "ports([inp(\"a\"), out(\"y\"), supply(\"vdd\"), ground(\"vss\")])\n\
         nmos(\"MN\", \"core\", d = net(\"y\"), g = net(\"a\"), s = net(\"vss\"), b = net(\"vss\"), w = 1000, l = 180)\n\
         pmos(\"MP\", \"core\", d = net(\"y\"), g = net(\"a\"), s = net(\"vdd\"), b = net(\"vdd\"), w = 2000, l = 180)\n\
         {extra}\n"
    )
}

/// The error message of `extra` appended to `base_circuit`, without its place.
fn refusal(extra: &str) -> String {
    let line = error(&base_circuit(extra));
    line.split_once(": ")
        .map_or(line.clone(), |(_, message)| message.to_string())
}

#[test]
fn omitted_symbol_falls_back_to_default_box() {
    let script = "\
ports([
    inp(\"a\"),
    clock(\"clk\"),
    bias(\"ibias\"),
    out(\"y\"),
    inout(\"io\"),
    supply(\"vdd\"),
    ground(\"vss\", no_connect = True),
])
nmos(\"M1\", \"core\", d = net(\"y\"), g = net(\"a\"), s = net(\"io\"), b = net(\"io\"), w = 1000, l = 180)
nmos(\"M2\", \"core\", d = net(\"io\"), g = net(\"clk\"), s = net(\"ibias\"), b = net(\"vdd\"), w = 1000, l = 180)
";
    let (_, sym) = declare_with_symbol(&inputs(script)).expect("default_box builds");
    let bx = sym.r#box.as_option().expect("symbol box");
    // 3 left (a, clk, ibias) -> min_h = 8; 1 top (vdd), 1 bottom (vss) -> min_w = 4.
    assert_eq!((bx.min_x, bx.min_y, bx.max_x, bx.max_y), (-2, -4, 2, 4));
    let pin_dir = |name: &str| {
        sym.pins
            .iter()
            .find(|p| p.name == name)
            .unwrap_or_else(|| panic!("missing connection {name}"))
            .direction
            .as_known()
    };
    assert_eq!(pin_dir("a"), Some(Direction::LEFT));
    assert_eq!(pin_dir("clk"), Some(Direction::LEFT));
    assert_eq!(pin_dir("ibias"), Some(Direction::LEFT));
    assert_eq!(pin_dir("y"), Some(Direction::RIGHT));
    assert_eq!(pin_dir("io"), Some(Direction::RIGHT));
    assert_eq!(pin_dir("vdd"), Some(Direction::UP));
    assert_eq!(pin_dir("vss"), Some(Direction::DOWN));
}

#[test]
fn outline_symbols_build_and_do_not_alter_declarations_bytes() {
    let without = base_circuit("");
    let (decl_without, _) = declare_with_symbol(&inputs(&without)).expect("without symbol");

    for (extra, expected_shape, expected_box, expected_label) in [
        (
            "symbol(box(\n\
             left = [port(\"a\")],\n\
             right = [port(\"y\")],\n\
             top = [port(\"vdd\")],\n\
             bottom = [port(\"vss\")],\n\
             size = (6, 4),\n\
             names = {port(\"a\"): \"in\", port(\"y\"): \"\"},\n\
             label = \"INV\",\n\
             art = '<circle cx=\"1\" cy=\"0\" r=\"0.2\" class=\"mark\"/>',\n\
             ))",
            "rect",
            (-3, -2, 3, 2),
            Some("INV"),
        ),
        (
            "symbol(triangle(\n\
             left = [port(\"a\"), None],\n\
             right = [port(\"y\")],\n\
             top = [port(\"vdd\")],\n\
             bottom = [port(\"vss\")],\n\
             size = (8, 6),\n\
             names = None,\n\
             label = None,\n\
             art = None,\n\
             ))",
            "polygon",
            (-4, -3, 4, 3),
            None,
        ),
        (
            "symbol(trapezoid(\n\
             left = [port(\"a\")],\n\
             right = [port(\"y\")],\n\
             top = [port(\"vdd\")],\n\
             bottom = [port(\"vss\")],\n\
             label = \"MUX\",\n\
             ))",
            "polygon",
            (-2, -2, 2, 2),
            Some("MUX"),
        ),
    ] {
        let with = base_circuit(extra);
        let (decl_with, sym) = declare_with_symbol(&inputs(&with)).expect(extra);
        // Appending `symbol(...)` leaves Declarations byte-identical because
        // Declarations carries no symbol payload (prepending shifts `place`
        // spans and is checked end-to-end through `script_circuit` in
        // `script_circuit_test.rs`).
        assert_eq!(
            decl_with.encode_to_vec(),
            decl_without.encode_to_vec(),
            "symbol changed Declarations bytes for: {extra}"
        );
        let bx = sym.r#box.as_option().expect("box");
        assert_eq!(
            (bx.min_x, bx.min_y, bx.max_x, bx.max_y),
            expected_box,
            "{extra}"
        );
        match (expected_shape, &sym.shapes[0].kind) {
            ("rect", Some(shape::Kind::Rect(_))) => {}
            ("polygon", Some(shape::Kind::Polygon(_))) => {}
            other => panic!("unexpected outline shape {other:?} for {extra}"),
        }
        let found_label = sym.texts.first().map(|t| t.text.as_str());
        assert_eq!(found_label, expected_label, "{extra}");
    }
}

#[test]
fn outline_pin_lists_can_be_computed_dynamically_from_parameters_and_children() {
    let script = "\
array = child(\"left\")
bits = [\"b%d\" % k for k in range(p().count)]
ports([out(\"top\")] + [inp(b) for b in bits] + [ground(\"vss\", no_connect = True)])
for b in bits:
    capacitor(\"C_\" + b, \"mim\", a = net(\"top\"), b = net(b), w = 5000, l = 5000)
symbol(trapezoid(
    left = [port(b) for b in bits] + ([None] if len(array.ports) > 0 else []),
    right = [port(\"top\")],
    bottom = [port(\"vss\")],
    size = (8, 2 * (len(bits) + 1) + 2),
    label = \"ARR\",
))
";
    let (_, sym) = declare_with_symbol(&inputs(script)).expect("dynamic outline builds");
    // p().count is 4, plus 1 None slot = 5 left slots -> height 12.
    let bx = sym.r#box.as_option().expect("box");
    assert_eq!((bx.min_x, bx.min_y, bx.max_x, bx.max_y), (-4, -6, 4, 6));
    assert_eq!(sym.pins.len(), 6);
    assert_eq!(sym.texts[0].text, "ARR");
}

#[test]
fn drawn_symbol_builds_and_preserves_declarations_bytes() {
    let without = base_circuit("");
    let (decl_without, _) = declare_with_symbol(&inputs(&without)).expect("without symbol");
    let with = base_circuit(
        "symbol(drawn(\n\
             box = ((-3, -2), (3, 2)),\n\
             pins = {\n\
                 port(\"a\"): symbol_pin((-3, 0), \"left\"),\n\
                 port(\"y\"): symbol_pin((3, 0), \"right\"),\n\
                 port(\"vdd\"): symbol_pin((0, -2), \"up\"),\n\
                 port(\"vss\"): symbol_pin((0, 2), \"down\"),\n\
             },\n\
             art = r\"\"\"\n\
                 <polygon points=\"-2,-2 -2,2 2,0\" class=\"outline\"/>\n\
                 <circle cx=\"2.32\" cy=\"0\" r=\"0.32\" class=\"mark\"/>\n\
                 <line x1=\"-3\" y1=\"0\" x2=\"-2\" y2=\"0\" class=\"pin\"/>\n\
                 <line x1=\"2.64\" y1=\"0\" x2=\"3\" y2=\"0\" class=\"pin\"/>\n\
                 <line x1=\"0\" y1=\"-2\" x2=\"0\" y2=\"-1\" class=\"pin\"/>\n\
                 <line x1=\"0\" y1=\"1\" x2=\"0\" y2=\"2\" class=\"pin\"/>\n\
             \"\"\",\n\
         ))",
    );
    let (decl_with, sym) = declare_with_symbol(&inputs(&with)).expect("drawn symbol builds");
    assert_eq!(decl_with.encode_to_vec(), decl_without.encode_to_vec());
    let bx = sym.r#box.as_option().expect("box");
    assert_eq!((bx.min_x, bx.min_y, bx.max_x, bx.max_y), (-3, -2, 3, 2));
    assert_eq!(sym.pins.len(), 4);
    assert_eq!(sym.shapes.len(), 6);
}

#[test]
fn symbol_before_ports_succeeds() {
    let script = "\
symbol(box(left = [port(\"a\")], right = [port(\"y\")], bottom = [port(\"vss\")], label = \"R\"))
ports([inp(\"a\"), out(\"y\"), ground(\"vss\")])
resistor(\"R1\", \"poly_high\", a = net(\"a\"), b = net(\"y\"), body = net(\"vss\"), l = 2000)
";
    let (_, sym) = declare_with_symbol(&inputs(script)).expect("symbol before ports builds");
    assert_eq!(sym.pins.len(), 3);
    assert_eq!(sym.texts[0].text, "R");
}

#[test]
fn symbol_words_refuse_invalid_arguments_in_host_words() {
    for (call, message) in [
        (
            "symbol(123)",
            "`symbol` is an int: a symbol, as `box(...)`, `triangle(...)`, `trapezoid(...)` or \
             `drawn(...)` gives one",
        ),
        (
            "symbol(box(), extra = 1)",
            "`symbol` takes no `extra`: it takes no keywords",
        ),
        (
            "symbol(box(left = [port(\"a\")], right = [port(\"y\")], top = [port(\"vdd\")], bottom = [port(\"vss\")]))\n\
             symbol(box(left = [port(\"a\")], right = [port(\"y\")], top = [port(\"vdd\")], bottom = [port(\"vss\")]))",
            "`symbol` is called once at most, and was at line 4",
        ),
        (
            "box(side = [\"a\"])",
            "`box` takes no `side`: its keywords are `left`, `right`, `top`, `bottom`, `size`, \
             `names`, `label` and `art`",
        ),
        (
            "triangle(left = (port(\"a\"),))",
            "`left` is a tuple: a list of ports or None",
        ),
        (
            "trapezoid(right = [1])",
            "`right` takes a port of the block, not an int: write `port(\"inp\")`",
        ),
        (
            "box(size = 4)",
            "`size` is an int: an integer pair `(w, h)`",
        ),
        (
            "box(size = [8, 6])",
            "`size` is a list: an integer pair `(w, h)`",
        ),
        (
            "box(size = (4, 6, 8))",
            "`size` is (4, 6, 8): an integer pair `(w, h)`",
        ),
        (
            "box(size = (True, 4))",
            "`size` holds a bool: an integer pair `(w, h)`",
        ),
        (
            "box(size = (1 << 32, 4))",
            "`size` is 4294967296, beyond the 32 bits that a circuit holds",
        ),
        (
            "box(names = [\"a\"])",
            "`names` is a list: a dict from port to display text",
        ),
        (
            "box(names = {1: \"x\"})",
            "a key of `names` takes a port of the block, not an int: write `port(\"inp\")`",
        ),
        (
            "box(names = {port(\"a\"): 1})",
            "`names` maps `a` to an int: a dict from port to display text",
        ),
        (
            "box(label = 1)",
            "`label` is an int: an interior label, a str",
        ),
        ("box(art = 1)", "`art` is an int: SVG artwork, a str"),
        (
            "symbol_pin((0, 0), \"left\", extra = 1)",
            "`symbol_pin` takes no `extra`: it takes no keywords",
        ),
        (
            "symbol_pin(0, \"left\")",
            "`at` is an int: an integer pair `(x, y)`",
        ),
        (
            "symbol_pin([0, 0], \"left\")",
            "`at` is a list: an integer pair `(x, y)`",
        ),
        (
            "symbol_pin((0, 1.5), \"left\")",
            "`at` holds a float: an integer pair `(x, y)`",
        ),
        (
            "symbol_pin((0, 0), \"sideways\")",
            "`direction` is \"sideways\": a direction is \"left\", \"right\", \"up\" or \"down\"",
        ),
        (
            "symbol_pin((0, 0), 1)",
            "`direction` is an int: a direction is \"left\", \"right\", \"up\" or \"down\"",
        ),
        (
            "pin((0, 0), \"left\")",
            "a drawn symbol's pin is \
             `symbol_pin((x, y), \"left\")`",
        ),
        (
            "drawn(extra = 1)",
            "`drawn` takes no `extra`: its keywords are `box`, `pins` and `art`",
        ),
        (
            "drawn(pins = {}, art = \"\")",
            "`drawn` takes `box = `, which is left out",
        ),
        (
            "drawn(box = ((-2, -2), (2, 2)), art = \"\")",
            "`drawn` takes `pins = `, which is left out",
        ),
        (
            "drawn(box = ((-2, -2), (2, 2)), pins = {})",
            "`drawn` takes `art = `, which is left out",
        ),
        (
            "drawn(box = (-2, -2, 2, 2), pins = {}, art = \"\")",
            "`box` is (-2, -2, 2, 2): a pair of integer corners, `((x1, y1), (x2, y2))`",
        ),
        (
            "drawn(box = [(-2, -2), (2, 2)], pins = {}, art = \"\")",
            "`box` is a list: a pair of integer corners, `((x1, y1), (x2, y2))`",
        ),
        (
            "drawn(box = ([-2, -2], (2, 2)), pins = {}, art = \"\")",
            "`box` holds a list: a pair of integer corners, `((x1, y1), (x2, y2))`",
        ),
        (
            "drawn(box = ((-2, -2), [2, 2]), pins = {}, art = \"\")",
            "`box` holds a list: a pair of integer corners, `((x1, y1), (x2, y2))`",
        ),
        (
            "drawn(box = ((-2, -2), (2, 2)), pins = [], art = \"\")",
            "`pins` is a list: a dict from port to `symbol_pin((x, y), direction)`",
        ),
        (
            "drawn(box = ((-2, -2), (2, 2)), pins = {1: symbol_pin((-2, 0), \"left\")}, art = \"\")",
            "a key of `pins` takes a port of the block, not an int: write `port(\"inp\")`",
        ),
        (
            "drawn(box = ((-2, -2), (2, 2)), pins = {port(\"a\"): (-2, 0)}, art = \"\")",
            "`pins` maps `a` to a tuple: a dict from port to `symbol_pin((x, y), direction)`",
        ),
        (
            "drawn(box = ((-2, -2), (2, 2)), pins = {}, art = None)",
            "`art` is None: SVG artwork, a str",
        ),
    ] {
        assert_eq!(refusal(call), message, "{call}");
    }
}

#[test]
fn unused_symbol_and_pin_values_are_reported_at_their_call_places() {
    let script = base_circuit(
        "s1 = box(left = [port(\"a\")], right = [port(\"y\")], top = [port(\"vdd\")], bottom = [port(\"vss\")])\n\
         p1 = symbol_pin((-2, 0), \"left\")\n\
         s2 = triangle()\n\
         s3 = trapezoid()\n\
         s4 = drawn(box = ((-2, -2), (2, 2)), pins = {port(\"a\"): symbol_pin((-2, 0), \"left\")}, art = \"\")",
    );
    let rendered = outcome(&script);
    assert!(
        rendered.contains(
            "test.schi.star:4:6: the `box` symbol is in no `symbol(...)`: a symbol's word states \
             nothing until `symbol` takes its value"
        ),
        "{rendered}"
    );
    assert!(
        rendered.contains(
            "test.schi.star:5:6: this `symbol_pin` is in no `drawn(pins = ...)`: `symbol_pin` states \
             nothing until `drawn` takes its value"
        ),
        "{rendered}"
    );
    assert!(
        rendered.contains("test.schi.star:6:6: the `triangle` symbol is in no `symbol(...)`"),
        "{rendered}"
    );
    assert!(
        rendered.contains("test.schi.star:7:6: the `trapezoid` symbol is in no `symbol(...)`"),
        "{rendered}"
    );
    assert!(
        rendered.contains("test.schi.star:8:6: the `drawn` symbol is in no `symbol(...)`"),
        "{rendered}"
    );
    // The pin consumed by `s4 = drawn(...)` must not produce a second unused-pin error.
    assert_eq!(
        rendered
            .matches("this `symbol_pin` is in no `drawn(pins = ...)`")
            .count(),
        1,
        "{rendered}"
    );
}

#[test]
fn schematic_geometry_errors_point_to_symbol_call_place() {
    for (call, fragment) in [
        (
            "symbol(box(left = [port(\"a\")], right = [port(\"y\")], top = [port(\"vdd\")]))",
            "outline is missing port `vss`",
        ),
        (
            "symbol(box(left = [port(\"a\"), port(\"bogus\")], right = [port(\"y\")], top = [port(\"vdd\")], bottom = [port(\"vss\")]))",
            "outline names `bogus`, which is not a port of the block",
        ),
        (
            "symbol(box(left = [port(\"a\"), port(\"a\")], right = [port(\"y\")], top = [port(\"vdd\")], bottom = [port(\"vss\")]))",
            "outline names port `a` more than once",
        ),
        (
            "symbol(box(left = [port(\"a\")], right = [port(\"y\")], top = [port(\"vdd\")], bottom = [port(\"vss\")], size = (5, 4)))",
            "outline size (5, 4) must be positive and even both ways",
        ),
        (
            "symbol(box(left = [port(\"a\")], right = [port(\"y\")], top = [port(\"vdd\")], bottom = [port(\"vss\")], size = (-4, 4)))",
            "outline size (-4, 4) must be positive and even both ways",
        ),
        (
            "symbol(box(left = [port(\"a\")], right = [port(\"y\")], top = [port(\"vdd\")], bottom = [port(\"vss\")], names = {port(\"nope\"): \"+\"}))",
            "outline `names` entry `nope` is not a port of the block",
        ),
        (
            "symbol(box(left = [port(\"a\")], right = [port(\"y\")], top = [port(\"vdd\")], bottom = [port(\"vss\")], label = \"   \"))",
            "outline `label` must not be empty or blank",
        ),
        (
            "symbol(box(left = [port(\"a\")], right = [port(\"y\")], top = [port(\"vdd\")], bottom = [port(\"vss\")], art = '<rect x=\"0\" y=\"0\" width=\"1\" height=\"1\" fill=\"red\"/>'))",
            "attribute `fill`",
        ),
        (
            "symbol(drawn(box = ((2, 2), (-2, -2)), pins = {port(\"a\"): symbol_pin((-2, 0), \"left\"), port(\"y\"): symbol_pin((2, 0), \"right\"), port(\"vdd\"): symbol_pin((0, -2), \"up\"), port(\"vss\"): symbol_pin((0, 2), \"down\")}, art = \"\"))",
            "symbol box",
        ),
        (
            "symbol(drawn(box = ((-2, -2), (2, 2)), pins = {port(\"a\"): symbol_pin((-2, 0), \"right\"), port(\"y\"): symbol_pin((2, 0), \"right\"), port(\"vdd\"): symbol_pin((0, -2), \"up\"), port(\"vss\"): symbol_pin((0, 2), \"down\")}, art = \"\"))",
            "does not point out of the box",
        ),
        (
            "symbol(drawn(box = ((-2, -2), (2, 2)), pins = {port(\"a\"): symbol_pin((-2, 0), \"left\"), port(\"y\"): symbol_pin((2, 0), \"right\"), port(\"vdd\"): symbol_pin((0, -2), \"up\")}, art = \"\"))",
            "symbol is missing port `vss`",
        ),
    ] {
        let rendered = outcome(&base_circuit(call));
        assert!(
            rendered.starts_with("test.schi.star:4:1: "),
            "{call}:\n{rendered}"
        );
        assert!(rendered.contains(fragment), "{call}:\n{rendered}");
        // `declare` must also reject invalid symbols.
        assert!(declare(&inputs(&base_circuit(call))).is_err(), "{call}");
    }
}

#[test]
fn symbol_errors_and_other_check_errors_sort_in_text_order() {
    let script = "\
symbol(box(left = [port(\"a\")], right = [port(\"y\")]))
ports([inp(\"a\"), out(\"y\"), ground(\"vss\")])
resistor(\"R1\", \"poly_high\", a = net(\"a\"), b = net(\"yy\"), body = net(\"vss\"), l = 2000)
";
    let lines: Vec<String> = outcome(script)
        .lines()
        .filter(|line| line.starts_with("test.schi.star:"))
        .map(String::from)
        .collect();
    assert_eq!(lines.len(), 3, "{lines:?}");
    assert!(
        lines[0].starts_with("test.schi.star:1:1: outline is missing port `vss`"),
        "{lines:?}"
    );
    assert!(
        lines[1].starts_with("test.schi.star:2:18: the port `y` joins no connection"),
        "{lines:?}"
    );
    assert!(
        lines[2].starts_with("test.schi.star:3:1: the net `yy` joins one connection"),
        "{lines:?}"
    );
}
