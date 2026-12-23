// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

use std::collections::BTreeSet;

use super::*;
use crate::testing::{BOUND, ROWS, error, program, top_level};

/// The words of a host's own, beside every host's (`p`, `value_in`) and
/// Starlark's: these, the rows' (rows.rs, frames.rs), the rows of cells'
/// (cells.rs), the routing's (routing.rs, images.rs, correspondences.rs),
/// the holds' (holds.rs) and the statements' (stating.rs), every one that a
/// script is given.
const WORDS: [&str; 78] = [
    "pdk",
    "rules",
    "matched_nets",
    "port_group",
    "net",
    "pin",
    "term",
    "part",
    "port",
    "row",
    "rail",
    "resistors",
    "capacitors",
    "capacitor_units",
    "diodes",
    "least_gap",
    "exact_gap",
    "place_rows",
    "frame",
    "cell",
    "cells",
    "subcell",
    "left",
    "right",
    "contact_set",
    "meet",
    "line_up",
    "exclude_fill",
    "route_point",
    "contacts",
    "gate",
    "bound",
    "junction",
    "boundary",
    "via",
    "land",
    "segment",
    "access",
    "reach",
    "collect",
    "image",
    "correspondence",
    "left_to_right",
    "top_to_bottom",
    "max_centre_distance",
    "within",
    "rail_bound",
    "support",
    "mirrored_fill",
    "alike",
    "spacing",
    "min_width",
    "same_metal",
    "allow_min_space",
    "no_widening",
    "no_end_pads",
    "keep_clear",
    "shield",
    "allow_unrelated_conductors",
    "abut",
    "order",
    "side",
    "pin",
    "run",
    "union",
    "expose",
    "forward",
    "forward_group",
    "connect",
    "continuable",
    "reaches",
    "axis",
    "midline",
    "landmark",
    "landmark_of",
    "line_at",
    "statement",
    "interface",
];

#[test]
fn a_script_is_given_every_hosts_words_and_the_layouts_alone() {
    let names = |words: fn(&mut GlobalsBuilder)| -> BTreeSet<String> {
        procedural_host::globals(words)
            .names()
            .map(|name| name.as_str().to_string())
            .collect()
    };
    let given = names(host_words);
    let shared = names(|_| {});
    let own: BTreeSet<String> = given.difference(&shared).cloned().collect();
    let expected: BTreeSet<String> = WORDS.iter().map(|w| w.to_string()).collect();
    assert_eq!(own, expected);
    assert!(shared.contains("p") && shared.contains("value_in"));
}

#[test]
fn the_reading_words_refuse_their_arguments_in_their_words() {
    for (script, message) in [
        (
            "rules(grid = 5)",
            "`rules` takes no `grid`: it takes no keywords",
        ),
        (
            "matched_nets(net(1))",
            "`net` takes a name, a str, and is given an int",
        ),
        (
            "matched_nets(net(\"outp\"), why = 1)",
            "`matched_nets` takes no `why`: it takes no keywords",
        ),
        (
            "rules().width(1)",
            "`layer` is an int: a layer's name, a str",
        ),
        (
            "rules().space(\"m1\", other = 2)",
            "`other` is an int: a layer's name, a str, or None for the layer's own",
        ),
        (
            "rules().enclosure(\"m1\", None)",
            "`other` is None: a layer's name, a str",
        ),
        (
            "port_group(1)",
            "`port_group` takes a name, a str, and is given an int",
        ),
        (
            "port_group(\"g\", why = 1)",
            "`port_group` takes no `why`: it takes no keywords",
        ),
        ("part(1)", "`part` takes a name, a str, and is given an int"),
        (
            "part(\"XP\", why = 1)",
            "`part` takes no `why`: it takes no keywords",
        ),
    ] {
        let shown = error(&top_level(script));
        let message_of = shown
            .split_once(": ")
            .map_or(shown.as_str(), |(_, message)| message);
        assert_eq!(message_of, message, "{script}");
    }
}

#[test]
fn an_int_is_one_within_64_bits() {
    assert_eq!(
        error(&top_level("rules().snap_up(\"7\")")),
        "test.stk.star:1:1: `nm` is a str: a length, an int of nm"
    );
    assert_eq!(
        error(&top_level("rules().snap_up(1180591620717411303424)")),
        "test.stk.star:1:1: `nm` is 1180591620717411303424, beyond the 64 bits that the host holds"
    );
}

#[test]
fn port_group_and_instance_port_group_read_declared_groups_without_placement() {
    use buffa::EnumValue;
    use circuit_rust_proto::ledare::{
        Connection, Device, Instance, Module, Mosfet, Netlist, Package, Polarity, Port, device,
        module, port,
    };

    let make_port = |name: &str, dir: port::Direction, role: port::Role, group: &str| Port {
        name: name.to_string(),
        direction: EnumValue::from(dir),
        role: EnumValue::from(role),
        group: group.to_string(),
        ..Default::default()
    };

    // Child module with 11+ ordered bottom plates (b10 after b9) plus a clock pair.
    let mut child_ports = vec![make_port(
        "top",
        port::Direction::OUTPUT,
        port::Role::SIGNAL,
        "",
    )];
    for k in 0..11 {
        child_ports.push(make_port(
            &format!("b{k}"),
            port::Direction::INPUT,
            port::Role::SIGNAL,
            "bottom_plates",
        ));
    }
    child_ports.push(make_port(
        "bd",
        port::Direction::INPUT,
        port::Role::SIGNAL,
        "bottom_plates",
    ));
    let mut clk = make_port("clk", port::Direction::INPUT, port::Role::CLOCK, "clocks");
    clk.complement = "clkb".to_string();
    let mut clkb = make_port("clkb", port::Direction::INPUT, port::Role::CLOCK, "clocks");
    clkb.complement = "clk".to_string();
    child_ports.push(clk);
    child_ports.push(clkb);
    child_ports.push(make_port(
        "vss",
        port::Direction::INOUT,
        port::Role::GROUND,
        "",
    ));

    let child_nets: Vec<String> = child_ports.iter().map(|p| p.name.clone()).collect();
    let child = Module {
        name: "array".to_string(),
        kind: EnumValue::from(module::Kind::MANUFACTURABLE),
        ports: child_ports,
        body: Some(module::Body::Netlist(Box::new(Netlist {
            nets: child_nets,
            ..Default::default()
        }))),
        ..Default::default()
    };

    // Parent module places XP (distinct nets + open bd) and XN (tied b0/b1 + open bd),
    // exposes its own "positive" group AND a group named "topp" that shares its spelling
    // with real net "topp".
    let conn = |p: &str, n: &str| Connection {
        port: p.to_string(),
        net: n.to_string(),
        ..Default::default()
    };
    let mut xp_conns = vec![
        conn("top", "topp"),
        conn("clk", "clk"),
        conn("clkb", "clkb"),
        conn("vss", "vss"),
    ];
    let mut xn_conns = vec![
        conn("top", "topn"),
        conn("clk", "clk"),
        conn("clkb", "clkb"),
        conn("vss", "vss"),
    ];
    let mut parent_ports = vec![
        make_port("topp", port::Direction::INPUT, port::Role::SIGNAL, ""),
        make_port("topn", port::Direction::INPUT, port::Role::SIGNAL, ""),
    ];
    let mut parent_nets = vec![
        "XN.bd".to_string(),
        "clk".to_string(),
        "clkb".to_string(),
        "spare".to_string(),
        "tied".to_string(),
        "topn".to_string(),
        "topp".to_string(),
        "vss".to_string(),
    ];
    for k in 0..11 {
        let pnet = format!("b{k}p");
        parent_ports.push(make_port(
            &pnet,
            port::Direction::INPUT,
            port::Role::SIGNAL,
            "positive",
        ));
        parent_nets.push(pnet.clone());
        xp_conns.push(conn(&format!("b{k}"), &pnet));
    }
    for k in 0..11 {
        let nnet = if k <= 1 {
            "tied".to_string()
        } else {
            let n = format!("b{k}n");
            parent_nets.push(n.clone());
            parent_ports.push(make_port(
                &n,
                port::Direction::INPUT,
                port::Role::SIGNAL,
                "negative",
            ));
            n
        };
        xn_conns.push(conn(&format!("b{k}"), &nnet));
    }
    xp_conns.push(conn("bd", "spare"));
    xn_conns.push(conn("bd", "XN.bd"));
    parent_ports.push(make_port(
        "tied",
        port::Direction::INPUT,
        port::Role::SIGNAL,
        "topp",
    ));
    parent_ports.push(make_port(
        "clk",
        port::Direction::INPUT,
        port::Role::CLOCK,
        "",
    ));
    parent_ports.push(make_port(
        "clkb",
        port::Direction::INPUT,
        port::Role::CLOCK,
        "",
    ));
    parent_ports.push(make_port(
        "vss",
        port::Direction::INOUT,
        port::Role::GROUND,
        "",
    ));
    parent_nets.sort();
    parent_nets.dedup();

    let parent = Module {
        name: "top_dac".to_string(),
        kind: EnumValue::from(module::Kind::MANUFACTURABLE),
        ports: parent_ports,
        body: Some(module::Body::Netlist(Box::new(Netlist {
            nets: parent_nets,
            devices: vec![Device {
                name: "M1".to_string(),
                kind: Some(device::Kind::Mosfet(Box::new(Mosfet {
                    cell: "nfet_03v3".to_string(),
                    device_class: "core".to_string(),
                    polarity: EnumValue::from(Polarity::NMOS),
                    finger_width_nm: 1000,
                    length_nm: 500,
                    fingers: 2,
                    multiplier: 1,
                    d: "topp".to_string(),
                    g: "clk".to_string(),
                    s: "vss".to_string(),
                    b: "vss".to_string(),
                    ..Default::default()
                }))),
                ..Default::default()
            }],
            instances: vec![
                Instance {
                    name: "XP".to_string(),
                    module: "array".to_string(),
                    connections: xp_conns,
                    ..Default::default()
                },
                Instance {
                    name: "XN".to_string(),
                    module: "array".to_string(),
                    connections: xn_conns,
                    ..Default::default()
                },
            ],
            ..Default::default()
        }))),
        ..Default::default()
    };

    let pkg = Package {
        top: "top_dac".to_string(),
        modules: vec![child, parent],
        ..Default::default()
    };

    let run_script = |script: &str| -> String {
        let inputs = crate::Inputs::new(
            crate::testing::NAME,
            script.to_string(),
            crate::testing::cells_parameters(),
            pkg.clone(),
            crate::testing::pdk(),
        )
        .expect("inputs")
        .without_port_pin_check();
        match crate::run(&inputs) {
            Ok(out) => crate::describe(&out, crate::testing::NAME, script),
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

    let run_top = |body: &str| -> String { run_script(&crate::testing::top_level(body)) };

    // Own port_group preserves b10 after b9 and exposes local metadata at top level (no rows placed).
    let own = concat!(
        "pos = port_group(\"positive\")\n",
        "fail(repr([p.name for p in pos]) + \" | \" + repr((pos[0].direction, pos[0].role, pos[0].complement, pos[0].group)))\n",
    );
    assert_eq!(
        run_top(own),
        "test.stk.star:2:1: fail: [\"b0p\", \"b1p\", \"b2p\", \"b3p\", \"b4p\", \"b5p\", \
         \"b6p\", \"b7p\", \"b8p\", \"b9p\", \"b10p\"] | (\"input\", \"signal\", \
         None, \"positive\")"
    );

    // Direct schematic instance handle works before place_rows, keeps local .name/.complement,
    // exposes selector-ready .port, resolves .net == None for open ports, and keeps tied pins as two records.
    let inst = concat!(
        "xp = part(\"XP\")\n",
        "xn = part(\"XN\")\n",
        "xp_bp = xp.port_group(\"bottom_plates\")\n",
        "xn_bp = xn.port_group(\"bottom_plates\")\n",
        "xp_clk = xp.port_group(\"clocks\")\n",
        "fail(repr((xp.name, xp_bp[0].name, xp_bp[0].net, xp_bp[0].port, xp_bp[0].group, xp_bp[-1].name, xp_bp[-1].net, xp_bp[-1].port)) + \" | \" + ",
        "repr([(p.name, p.net, p.port) for p in xn_bp[:2]]) + \" | \" + ",
        "repr((xn_bp[-1].name, xn_bp[-1].net, xp_clk[0].complement)) + \" | \" + ",
        "repr(dir(xp)))\n",
    );
    assert_eq!(
        run_top(inst),
        "test.stk.star:6:1: fail: (\"XP\", \"b0\", net(\"b0p\"), \
         port(\"XP.b0\"), \"bottom_plates\", \"bd\", None, port(\"XP.bd\")) | \
         [(\"b0\", net(\"tied\"), port(\"XN.b0\")), (\"b1\", net(\"tied\"), port(\"XN.b1\"))] | \
         (\"bd\", None, \"clkb\") | [\"name\", \"port_group\"]"
    );

    // Missing group and missing instance errors list available names.
    assert_eq!(
        run_top("port_group(\"missing\")\n"),
        "test.stk.star:1:1: top_dac has no port group 'missing' (available port groups: \
         'positive', 'negative', 'topp')"
    );
    assert_eq!(
        run_top("part(\"XZ\")\n"),
        "test.stk.star:1:1: `part(\"XZ\")`: top_dac has no part \"XZ\": the nearest is `XN`"
    );
    assert_eq!(
        run_top("part(\"XP\").port_group(\"missing\")\n"),
        "test.stk.star:1:1: instance 'XP' (array) has no port group 'missing' (available port \
         groups: 'bottom_plates', 'clocks')"
    );
    assert_eq!(
        run_top("part(\"XP\").port_group(1)\n"),
        "test.stk.star:1:1: `name` is an int: a port group's name, a str"
    );
    assert_eq!(
        run_top("part(\"XP\").port_group(\"clocks\", extra = 1)\n"),
        "test.stk.star:1:1: `port_group` takes no `extra`: it takes no keywords"
    );

    // A port group where a net is expected is refused by its kind.
    let group_as_net = concat!(
        "def layout():\n",
        "    r = row(\"r\", \"M1\", sd = \"up\")\n",
        "    place_rows([r, rail(\"gnd\", net(\"vss\"))])\n",
        "    contacts(r, port_group(\"positive\"))\n",
    );
    assert!(
        run_script(group_as_net).contains(
            "`contacts`'s `net` takes a net, and `port_group(\"positive\")` is a port group"
        ),
        "{}",
        run_script(group_as_net)
    );
    let group_as_contact_set = concat!(
        "def layout():\n",
        "    contact_set(cell(\"r\", part(\"XN\")), port_group(\"positive\"))\n",
    );
    assert!(
        run_script(group_as_contact_set).contains(
            "`contact_set`'s `net` takes a net, and `port_group(\"positive\")` is a port group"
        ),
        "{}",
        run_script(group_as_contact_set)
    );

    // `net` of a group's name says that it is a group's, but where a net has
    // the name too, `topp`, it is the net.
    let group_name_as_net = concat!(
        "def layout():\n",
        "    r = row(\"r\", \"M1\", sd = \"up\")\n",
        "    place_rows([r, rail(\"gnd\", net(\"vss\"))])\n",
        "    contacts(r, net(\"positive\"))\n",
    );
    assert!(
        run_script(group_name_as_net)
            .contains("top_dac has no net 'positive' ('positive' is a port group, not a net)"),
        "{}",
        run_script(group_name_as_net)
    );
    let same_spelled_real_net = concat!(
        "def layout():\n",
        "    r = row(\"r\", \"M1\", sd = \"up\")\n",
        "    place_rows([r, rail(\"gnd\", net(\"vss\"))])\n",
        "    c = contacts(r, net(\"topp\"))\n",
        "    fail(repr(len(c)))\n",
    );
    assert!(
        run_script(same_spelled_real_net).contains("fail: "),
        "{}",
        run_script(same_spelled_real_net)
    );
}

#[test]
fn instance_port_group_order_is_invariant_under_mirrored_cell_placement() {
    let mut pkg = crate::testing::dac();
    // Add an ordered port group to the DAC's `half` child module (placed as XP and mirrored XN).
    let half = pkg
        .modules
        .iter_mut()
        .find(|m| m.name == "half")
        .expect("half module");
    for port in &mut half.ports {
        if port.name != "vss" {
            port.group = "pins".to_string();
        }
    }
    let expected_names: Vec<String> = half
        .ports
        .iter()
        .filter(|p| p.group == "pins")
        .map(|p| p.name.clone())
        .collect();
    assert!(!expected_names.is_empty());

    let script = concat!(
        "def layout():\n",
        "    before_p = [(p.name, p.net, p.port) for p in part(\"XP\").port_group(\"pins\")]\n",
        "    before_n = [(p.name, p.net, p.port) for p in part(\"XN\").port_group(\"pins\")]\n",
        "    place_rows([cells(\"arrays\", \"XP | XN\", mirrored = [part(\"XP\")])])\n",
        "    after_p = [(p.name, p.net, p.port) for p in part(\"XP\").port_group(\"pins\")]\n",
        "    after_n = [(p.name, p.net, p.port) for p in part(\"XN\").port_group(\"pins\")]\n",
        "    if before_p != after_p or before_n != after_n:\n",
        "        fail(\"order changed under placement\")\n",
        "    if [p[0] for p in after_p] != [p[0] for p in after_n]:\n",
        "        fail(\"mirrored instance changed child port order\")\n",
        "    fail(\"ok:\" + \",\".join([p[0] for p in after_n]))\n",
    );
    let inputs = crate::testing::dac_inputs_of(script, pkg);
    let Err(diags) = crate::run(&inputs) else {
        panic!("expected fail marker");
    };
    let rendered = diags[0].render(crate::testing::NAME, script);
    let expected = format!("fail: ok:{}", expected_names.join(","));
    assert!(rendered.contains(&expected), "{rendered}");
}

/// The nets that a script reads of what is placed, by whichever way, and the
/// ones that it names are one value, and a comparison of one with a string is
/// refused, so that a choice by a net's name can't be missed.
#[test]
fn a_placed_net_is_the_net_that_the_script_names_and_no_string() {
    let shown = |body: &str| {
        error(&program(&format!(
            "{BOUND}; rows = place_rows({ROWS})\n\
             pin_net = rows.contacts[\"ground.rail\"].net\n\
             [source] = [c for c in contacts(tail, net(\"vss\"))][:1]\n\
             SUPPLIES = [net(\"vdd\"), net(\"vss\")]\n{body}\n"
        )))
    };
    let widths = shown(
        "fail([1000 if n in SUPPLIES else 380 for n in (pin_net, source.net, net(\"bias\"))], \
         {source.net: 1}[pin_net], matched_nets(net(\"outp\")).b == net(\"outn\"))",
    );
    assert!(
        widths.ends_with("fail: [1000, 1000, 380] 1 True"),
        "{widths}"
    );
    for compared in [
        "source.net in [\"vdd\", \"vss\"]",
        "pin_net == \"vss\"",
        "\"vss\" != source.net",
        "\"vss\" not in SUPPLIES",
        "pin_net in {\"vss\": 1}",
    ] {
        let refused = shown(compared);
        assert!(
            refused.contains("is a net, which no str equals: compare it with a reference"),
            "{compared}: {refused}"
        );
    }
}

/// A part that isn't the kind of part that a word reads is refused by what
/// it is.
#[test]
fn a_device_is_no_block_to_look_into() {
    for (statement, message) in [
        (
            "part(\"M1/M2\")",
            "`part(\"M1/M2\")`: M1 is a device of fixture, and a path goes through blocks alone",
        ),
        (
            "part(\"M1\").port_group(\"bits\")",
            "`part(\"M1\")` is a device, and port groups belong to blocks",
        ),
        (
            "rows.cell(part(\"M1\"))",
            "`placed.cell(part(\"M1\"))`: \"M1\" is a device, and a row of cells places instances \
             of blocks",
        ),
        (
            "spacing((net(\"outp\"),), [net(\"outn\")], times = 2)",
            "`spacing`'s `a` takes a list of nets, not a tuple",
        ),
    ] {
        let shown = error(&program(&format!(
            "{BOUND}; rows = place_rows({ROWS})\n{statement}\n"
        )));
        assert!(shown.ends_with(message), "{statement}: {shown}");
    }
    let nested =
        crate::testing::matched_dac_outcome(&top_level("part(\"XC/M1\").port_group(\"bits\")"));
    assert!(
        nested.contains(
            "`part(\"XC/M1\")` is inside another block, which alone names its connections"
        ),
        "{nested}"
    );
}
