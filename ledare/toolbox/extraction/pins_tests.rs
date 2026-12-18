// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! What pins.rs reads of Magic's `.res.points` file and how it carries a
//! point's weights to the netlist's final names.

use circuit_rust_proto::ledare::{Connection, Instance, Module, Netlist, Package, Port};

use super::*;

fn spice(text: &str) -> Spice {
    magic_netlist::parse(
        "top",
        text,
        &magic_netlist::vocabulary(None).expect("a vocabulary"),
        false,
    )
    .expect("a netlist")
}

/// A netlist of `vdd`'s network of three nodes, `XX1.m` and `vss` of one
/// node each and `out` of two.
fn netlist() -> Spice {
    spice(
        ".subckt top vdd out\n\
         R0 vdd vdd.n0 1.5\n\
         R1 vdd.n0 vdd.t1 2.5\n\
         R2 out out.n3 3\n\
         C0 XX1.m vss 1f\n\
         .ends\n",
    )
}

fn shape(path: &[&str], pin: &str, shape: u32) -> PlacedPin {
    PlacedPin {
        path: path.iter().map(|s| (*s).to_string()).collect(),
        pin: pin.to_string(),
        shape,
        layer: (69, 16),
        rect: (100, 200, 300, 400),
    }
}

#[test]
fn magic_s_records_are_read_and_others_refused_by_their_line() {
    let read = records(
        "triangles 2\n\
         point \"0\" 10 20 nodes 2 \"vdd\" 0.25 \"vdd.n0\" 0.75\n\
         point \"1\" -5 7 net \"a_n1_2#\"\n\
         point \"1\" -5 9 unbound unreached\n\
         missing \"2\"\n\
         end 3 3\n",
        "top.res.points",
        3,
    )
    .expect("the records");
    assert_eq!(
        read.points,
        vec![
            Point {
                shape: 0,
                x: 10,
                y: 20,
                read: Read::Nodes(vec![("vdd".into(), 0.25), ("vdd.n0".into(), 0.75)]),
            },
            Point {
                shape: 1,
                x: -5,
                y: 7,
                read: Read::Net("a_n1_2#".into()),
            },
            Point {
                shape: 1,
                x: -5,
                y: 9,
                read: Read::Unbound("unreached".into()),
            },
        ]
    );
    assert_eq!(read.missing, vec![2]);
    for (text, why) in [
        (
            "point \"3\" 1 2 nodes 1 \"a\" 1\n",
            "whose words aren't Magic's",
        ),
        (
            "point \"0\" 1 2 nodes 2 \"a\" 1\n",
            "nodes that aren't Magic's",
        ),
        (
            "point \"0\" 1 2 nodes 1 \"a\" -0.5\n",
            "isn't a number at least 0",
        ),
        ("resist \"a\" \"b\" 1\n", "doesn't read"),
        ("end 3 0\nmissing \"0\"\n", "a record after the last"),
    ] {
        let refused = records(text, "top.res.points", 3).expect_err(text);
        assert!(refused.starts_with("top.res.points:"), "{refused}");
        assert!(refused.contains(why), "{refused}");
    }
}

#[test]
fn a_points_file_that_magic_didn_t_write_whole_or_of_other_shapes_is_refused() {
    let whole = "point \"0\" 1 2 nodes 1 \"a\" 1\n\
                 point \"1\" 1 2 nodes 1 \"a\" 1\n\
                 missing \"2\"\n";
    for (text, why) in [
        // Cut off after a whole record, as a short write leaves it.
        (whole.to_string(), "doesn't end in its last record"),
        // Cut off before the last record's newline.
        (format!("{whole}end 3 2"), "with its newline"),
        (
            "point \"0\" 1 2 nodes 1 \"a\" 1\nmissing \"2\"\nend 3 1\n".to_string(),
            "shape 1 neither of a point nor missing",
        ),
        (
            format!("{whole}end 4 2\n"),
            "ends in a record of 4 shapes and 2 points",
        ),
        (
            format!("{whole}end 3 3\n"),
            "ends in a record of 3 shapes and 3 points",
        ),
        (
            format!("{whole}missing \"1\"\nend 3 2\n"),
            "shape 1 both of points and missing",
        ),
    ] {
        let refused = records(&text, "top.res.points", 3).expect_err(&text);
        assert!(refused.starts_with("top.res.points"), "{refused}");
        assert!(refused.contains(why), "{refused}");
    }
    assert!(records(&format!("{whole}end 3 2\n"), "top.res.points", 3).is_ok());
}

#[test]
fn magic_s_names_are_the_netlist_s_with_or_without_the_hash_of_generated_ones() {
    let netlist = spice(".subckt top a\nR0 a a_n1_2.n0 1\nR1 a_n1_2.n0 a_n1_2 2\n.ends\n");
    let read = Records {
        points: vec![
            Point {
                shape: 0,
                x: 0,
                y: 0,
                read: Read::Nodes(vec![("a_n1_2.n0".into(), 1.0)]),
            },
            Point {
                shape: 0,
                x: 0,
                y: 1,
                read: Read::Net("a_n1_2#".into()),
            },
        ],
        missing: Vec::new(),
    };
    let found = in_netlist(read, &netlist).expect("found");
    assert_eq!(found.points[1].read, Read::Net("a_n1_2".into()));
    let lost = Records {
        points: vec![Point {
            shape: 0,
            x: 0,
            y: 0,
            read: Read::Nodes(vec![("b.n0".into(), 1.0)]),
        }],
        missing: Vec::new(),
    };
    let refused = in_netlist(lost, &netlist).expect_err("a node of no card");
    assert!(
        refused.contains("b.n0") && refused.contains("which its netlist hasn't"),
        "{refused}"
    );
}

#[test]
fn a_node_joined_into_another_passes_its_weight_to_it() {
    let read = Records {
        points: vec![Point {
            shape: 0,
            x: 0,
            y: 0,
            read: Read::Nodes(vec![
                ("a.n1".into(), 0.25),
                ("a.n2".into(), 0.5),
                ("a.t0".into(), 0.25),
            ]),
        }],
        missing: Vec::new(),
    };
    let joined = HashMap::from([
        ("a.n1".to_string(), "a.t0".to_string()),
        ("a.n2".to_string(), "A".to_string()),
    ]);
    let found = renamed(read, &joined);
    assert_eq!(
        found.points[0].read,
        Read::Nodes(vec![("A".into(), 0.5), ("a.t0".into(), 0.5)])
    );
}

/// A top module of the port `vdd` that places `X1` of `mid`, which places
/// `X3` of `inner`, whose pin `p` is on `mid`'s port `q`, on the top's
/// `vdd`, and whose pin `r` is on `mid`'s own net `m`.
fn package() -> Package {
    let instance = |name: &str, module: &str, connections: &[(&str, &str)]| Instance {
        name: name.to_string(),
        module: module.to_string(),
        connections: (connections.iter())
            .map(|(port, net)| Connection {
                port: (*port).to_string(),
                net: (*net).to_string(),
                ..Default::default()
            })
            .collect(),
        ..Default::default()
    };
    let module = |name: &str, ports: &[&str], instances: Vec<Instance>| Module {
        name: name.to_string(),
        ports: (ports.iter())
            .map(|port| Port {
                name: (*port).to_string(),
                ..Default::default()
            })
            .collect(),
        body: Some(Body::Netlist(Box::new(Netlist {
            instances,
            ..Default::default()
        }))),
        ..Default::default()
    };
    Package {
        top: "top".to_string(),
        modules: vec![
            module(
                "top",
                &["vdd"],
                vec![instance("X1", "mid", &[("q", "vdd")])],
            ),
            module(
                "mid",
                &["q"],
                vec![instance("X3", "inner", &[("p", "q"), ("r", "m")])],
            ),
            module("inner", &["p", "r"], Vec::new()),
        ],
        ..Default::default()
    }
}

#[test]
fn a_pin_s_net_is_the_outermost_module_s_that_has_it() {
    let package = package();
    let path = |names: &[&str]| -> Vec<String> { names.iter().map(|s| (*s).to_string()).collect() };
    assert_eq!(
        pin_net(&package, &path(&["X1"]), "q").as_deref(),
        Some("vdd")
    );
    assert_eq!(
        pin_net(&package, &path(&["X1", "X3"]), "p").as_deref(),
        Some("vdd")
    );
    assert_eq!(
        pin_net(&package, &path(&["X1", "X3"]), "r").as_deref(),
        Some("XX1.m")
    );
    assert_eq!(pin_net(&package, &path(&["X1", "X3"]), "s"), None);
    assert_eq!(pin_net(&package, &path(&["X2"]), "q"), None);
}

/// A recorded point: its pin's instance and name, its shape, its place in
/// nm, its nodes with their weights and why it is unbound.
type Recorded = (String, String, u32, i64, i64, Vec<(String, f64)>, String);

#[test]
fn each_pin_is_recorded_by_its_path_and_name_with_its_points_held() {
    let shapes = [
        shape(&["X1"], "q", 0),
        shape(&["X1"], "q", 1),
        shape(&["X1", "X3"], "r", 0),
    ];
    let read = Records {
        points: vec![
            Point {
                shape: 1,
                x: 4,
                y: 6,
                read: Read::Nodes(vec![("vdd".into(), 0.5), ("vdd.t1".into(), 0.5)]),
            },
            Point {
                shape: 0,
                x: 2,
                y: 2,
                read: Read::Nodes(vec![("vdd.n0".into(), 1.0)]),
            },
        ],
        missing: vec![2],
    };
    let package = package();
    let pins = recorded(&shapes, &read, &netlist(), Some(&package), true, 0.005).expect("recorded");
    let flat: Vec<Recorded> = (pins.iter())
        .flat_map(|pin| {
            pin.points.iter().map(move |point| {
                (
                    pin.instance.clone(),
                    pin.pin.clone(),
                    point.shape,
                    point.x_nm,
                    point.y_nm,
                    (point.nodes.iter())
                        .map(|n| (n.node.clone(), n.weight))
                        .collect(),
                    point.unbound.clone(),
                )
            })
        })
        .collect();
    assert_eq!(
        flat,
        vec![
            (
                "X1".into(),
                "q".into(),
                0,
                10,
                10,
                vec![("vdd.n0".into(), 1.0)],
                String::new()
            ),
            (
                "X1".into(),
                "q".into(),
                1,
                20,
                30,
                vec![("vdd".into(), 0.5), ("vdd.t1".into(), 0.5)],
                String::new()
            ),
            // A shape that no network held, on a net of one node.
            (
                "X1/X3".into(),
                "r".into(),
                0,
                100,
                200,
                vec![("XX1.m".into(), 1.0)],
                String::new()
            ),
        ]
    );
}

#[test]
fn a_shape_that_no_network_holds_is_its_net_s_where_the_net_is_one_node_else_unbound() {
    let package = package();
    let shapes = [shape(&["X1"], "q", 0)];
    let missing = Records {
        points: Vec::new(),
        missing: vec![0],
    };
    // vdd is split: no tile of its network was under the shape.
    let pins =
        recorded(&shapes, &missing, &netlist(), Some(&package), true, 0.005).expect("recorded");
    assert!(pins[0].points[0].nodes.is_empty());
    assert!(
        pins[0].points[0]
            .unbound
            .contains("on its net vdd's network"),
        "{:?}",
        pins[0]
    );
    let one = spice(".subckt top vdd\nC0 vdd vss 1f\n.ends\n");
    let pins = recorded(&shapes, &missing, &one, Some(&package), true, 0.005).expect("recorded");
    assert_eq!(pins[0].points[0].nodes[0].node, "vdd");
    let pins = recorded(&shapes, &missing, &one, None, true, 0.005).expect("recorded");
    assert!(
        pins[0].points[0]
            .unbound
            .contains("isn't given the schematic")
    );
}

#[test]
fn a_point_of_weights_that_aren_t_held_is_refused() {
    let package = package();
    let shapes = [shape(&["X1"], "q", 0)];
    for (nodes, why) in [
        (vec![("vdd".to_string(), 0.5)], "sum to 0.5"),
        (
            vec![("vdd.n9".to_string(), 1.0)],
            "which the netlist hasn't",
        ),
        (vec![("out".to_string(), 1.0)], "isn't of the pin's net vdd"),
    ] {
        let read = Records {
            points: vec![Point {
                shape: 0,
                x: 0,
                y: 0,
                read: Read::Nodes(nodes),
            }],
            missing: Vec::new(),
        };
        let refused =
            recorded(&shapes, &read, &netlist(), Some(&package), true, 0.005).expect_err(why);
        assert!(refused.contains(why), "{refused}");
    }
    // Where the nets aren't named as the schematic's, no net is held.
    let read = Records {
        points: vec![Point {
            shape: 0,
            x: 0,
            y: 0,
            read: Read::Nodes(vec![("out".to_string(), 1.0)]),
        }],
        missing: Vec::new(),
    };
    assert!(recorded(&shapes, &read, &netlist(), Some(&package), false, 0.005).is_ok());
    let unbound = Records {
        points: vec![Point {
            shape: 0,
            x: 0,
            y: 0,
            read: Read::Unbound("lost".to_string()),
        }],
        missing: Vec::new(),
    };
    assert!(
        recorded(&shapes, &unbound, &netlist(), Some(&package), true, 0.005)
            .expect_err("unbound")
            .contains("unbound: lost")
    );
}

#[test]
fn a_child_net_named_like_a_network_suffix_is_held_and_not_taken_as_split() {
    use circuit_rust_proto::ledare::{Device, PdkResistor, device::Kind};

    // Parent has unsplit net `XXCTL` (on `XCTL.q`), and child `XCTL` has
    // internal nets `a0` (`XXCTL.a0`, on both a device and `XCTL/XPX.a`),
    // `b0` (`XXCTL.b0`, only on a schematic device with no pin shape), and
    // `c0` (`XXCTL.c0`, only on `XCTL/XPX.c` with no schematic device,
    // exercising the `pin_nets` union independently of `flat_nets`). All three
    // child nets match `\.[a-z][0-9]+$`.
    let instance = |name: &str, module: &str, connections: &[(&str, &str)]| Instance {
        name: name.to_string(),
        module: module.to_string(),
        connections: (connections.iter())
            .map(|(port, net)| Connection {
                port: (*port).to_string(),
                net: (*net).to_string(),
                ..Default::default()
            })
            .collect(),
        ..Default::default()
    };
    let resistor = |name: &str, a: &str, b: &str| Device {
        name: name.to_string(),
        kind: Some(Kind::PdkResistor(Box::new(PdkResistor {
            a: a.into(),
            b: b.into(),
            body: "vss".into(),
            cell: "res".into(),
            ..Default::default()
        }))),
        ..Default::default()
    };
    let module =
        |name: &str, ports: &[&str], devices: Vec<Device>, instances: Vec<Instance>| Module {
            name: name.to_string(),
            ports: (ports.iter())
                .map(|port| Port {
                    name: (*port).to_string(),
                    ..Default::default()
                })
                .collect(),
            body: Some(Body::Netlist(Box::new(Netlist {
                devices,
                instances,
                ..Default::default()
            }))),
            ..Default::default()
        };
    let pkg = Package {
        top: "top".to_string(),
        modules: vec![
            module(
                "top",
                &["XXCTL", "vss"],
                Vec::new(),
                vec![instance(
                    "XCTL",
                    "control",
                    &[("q", "XXCTL"), ("vss", "vss")],
                )],
            ),
            module(
                "control",
                &["q", "vss"],
                vec![resistor("R1", "a0", "b0")],
                vec![instance("XPX", "leaf", &[("a", "a0"), ("c", "c0")])],
            ),
            module("leaf", &["a", "c"], Vec::new(), Vec::new()),
        ],
        ..Default::default()
    };

    // `XXCTL.a0` is split into `XXCTL.a0` (its probed node) and `XXCTL.a0.t1`;
    // `XXCTL`, `XXCTL.b0`, and device-less `XXCTL.c0` are unsplit single nodes.
    let netlist = spice(
        ".subckt top XXCTL vss\n\
         R0 XXCTL.a0 XXCTL.a0.t1 2\n\
         C0 XXCTL vss 1f\n\
         C1 XXCTL.b0 vss 1f\n\
         C2 XXCTL.c0 vss 1f\n\
         .ends\n",
    );
    let shapes = [
        shape(&["XCTL", "XPX"], "a", 0),
        shape(&["XCTL"], "q", 0),
        shape(&["XCTL", "XPX"], "a", 1),
        shape(&["XCTL", "XPX"], "c", 0),
    ];
    let read = Records {
        points: vec![
            Point {
                shape: 0,
                x: 2,
                y: 4,
                read: Read::Nodes(vec![
                    ("XXCTL.a0".into(), 0.25),
                    ("XXCTL.a0.t1".into(), 0.75),
                ]),
            },
            Point {
                shape: 3,
                x: 6,
                y: 8,
                read: Read::Nodes(vec![("XXCTL.c0".into(), 1.0)]),
            },
        ],
        // Shape 1 is on unsplit `XXCTL` (must bind despite `XXCTL.a0`,
        // `XXCTL.b0`, and `XXCTL.c0` being in the netlist); shape 2 is on
        // split `XXCTL.a0` (must stay unbound).
        missing: vec![1, 2],
    };
    let pins = recorded(&shapes, &read, &netlist, Some(&pkg), true, 0.005).expect("recorded");
    assert_eq!(pins[0].instance, "XCTL/XPX");
    assert_eq!(pins[0].points.len(), 2);
    assert_eq!(pins[0].points[0].unbound, "");
    assert_eq!(pins[0].points[0].nodes[0].node, "XXCTL.a0");
    assert_eq!(pins[0].points[0].nodes[1].node, "XXCTL.a0.t1");
    assert!(
        pins[0].points[1]
            .unbound
            .contains("on its net XXCTL.a0's network"),
        "{:?}",
        pins[0].points[1]
    );
    assert_eq!(pins[1].instance, "XCTL");
    assert_eq!(pins[1].points[0].unbound, "");
    assert_eq!(pins[1].points[0].nodes.len(), 1);
    assert_eq!(pins[1].points[0].nodes[0].node, "XXCTL");
    assert_eq!(pins[2].instance, "XCTL/XPX");
    assert_eq!(pins[2].pin, "c");
    assert_eq!(pins[2].points[0].unbound, "");
    assert_eq!(pins[2].points[0].nodes[0].node, "XXCTL.c0");

    // When `named` is false (e.g. renaming failed and `spice` holds Magic's
    // raw names), a schematic child net must not suppress split detection:
    // `XXCTL.n0` (or here `XXCTL.a0`) still marks `XXCTL` as split, leaving a
    // missing shape on `XXCTL` conservatively unbound.
    let unnamed = recorded(&shapes, &read, &netlist, Some(&pkg), false, 0.005).expect("unnamed");
    assert!(unnamed[1].points[0].nodes.is_empty());
    assert!(
        unnamed[1].points[0]
            .unbound
            .contains("on its net XXCTL's network"),
        "{:?}",
        unnamed[1].points[0]
    );

    // Conversely, a point on `XCTL.q` (net `XXCTL`) that reads `XXCTL.a0` or
    // `XXCTL.b0` must be refused, not stripped to `XXCTL`.
    for wrong in ["XXCTL.a0", "XXCTL.b0"] {
        let bad = Records {
            points: vec![Point {
                shape: 0,
                x: 0,
                y: 0,
                read: Read::Nodes(vec![(wrong.into(), 1.0)]),
            }],
            missing: Vec::new(),
        };
        let refused = recorded(
            &[shape(&["XCTL"], "q", 0)],
            &bad,
            &netlist,
            Some(&pkg),
            true,
            0.005,
        )
        .expect_err(wrong);
        assert!(
            refused.contains(&format!(
                "reads the node {wrong}, which isn't of the pin's net XXCTL"
            )),
            "{refused}"
        );
    }

    // Without `XXCTL.a0.t1`, `XXCTL.a0` is unsplit and a missing shape on it
    // binds directly to `XXCTL.a0`.
    let unsplit = spice(".subckt top XXCTL vss\nC0 XXCTL.a0 vss 1f\nC1 XXCTL vss 1f\n.ends\n");
    let missing_only = Records {
        points: Vec::new(),
        missing: vec![0, 1],
    };
    let pins = recorded(
        &shapes[..2],
        &missing_only,
        &unsplit,
        Some(&pkg),
        true,
        0.005,
    )
    .expect("unsplit recorded");
    assert_eq!(pins[0].points[0].unbound, "");
    assert_eq!(pins[0].points[0].nodes[0].node, "XXCTL.a0");
    assert_eq!(pins[1].points[0].unbound, "");
    assert_eq!(pins[1].points[0].nodes[0].node, "XXCTL");
}

#[test]
fn the_script_gives_magic_each_shape_by_its_index() {
    let lines =
        String::from_utf8(script(&[shape(&["X1"], "q", 0), shape(&["X2"], "q", 0)])).expect("text");
    assert_eq!(
        lines,
        "extresist point 0 69 16 100nm 200nm 300nm 400nm\n\
         extresist point 1 69 16 100nm 200nm 300nm 400nm\n"
    );
    assert!(script(&[]).is_empty());
}
