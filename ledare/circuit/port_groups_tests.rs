// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

use super::*;

fn port(name: &str, group: &str) -> Port {
    Port {
        name: name.to_string(),
        group: group.to_string(),
        ..Default::default()
    }
}

#[test]
fn groups_follow_flat_declaration_order() {
    let ports = vec![
        port("top", ""),
        port("b0", "bottom_plates"),
        port("b1", "bottom_plates"),
        port("bd", "bottom_plates"),
        port("out0", "outputs"),
        port("vss", ""),
    ];
    let found = of_ports(&ports);
    assert_eq!(found.len(), 2);
    assert_eq!(found[0].name, "bottom_plates");
    assert_eq!(
        found[0]
            .ports
            .iter()
            .map(|p| p.name.as_str())
            .collect::<Vec<_>>(),
        ["b0", "b1", "bd"]
    );
    assert_eq!(found[1].name, "outputs");
    assert_eq!(
        found[1]
            .ports
            .iter()
            .map(|p| p.name.as_str())
            .collect::<Vec<_>>(),
        ["out0"]
    );
    assert_eq!(names(&ports), ["bottom_plates", "outputs"]);
    assert_eq!(
        lookup(&ports, "bottom_plates")
            .unwrap()
            .iter()
            .map(|p| p.name.as_str())
            .collect::<Vec<_>>(),
        ["b0", "b1", "bd"]
    );
    assert_eq!(find(&ports, ""), None);
}

#[test]
fn lookup_error_lists_available_groups() {
    let ports = vec![
        port("b0", "bottom_plates"),
        port("o0", "outputs"),
        port("vss", ""),
    ];
    let err = lookup(&ports, "missing").unwrap_err();
    assert_eq!(err.name, "missing");
    assert_eq!(err.available, ["bottom_plates", "outputs"]);
    assert_eq!(
        err.to_string(),
        "no port group 'missing' (available port groups: 'bottom_plates', 'outputs')"
    );

    let ungrouped = vec![port("a", ""), port("vss", "")];
    let err = lookup(&ungrouped, "missing").unwrap_err();
    assert!(err.available.is_empty());
    assert_eq!(
        err.to_string(),
        "no port group 'missing' (no port groups are declared)"
    );
}

#[test]
fn instance_port_group_resolves_xp_xn_open_pins_and_ties() {
    use buffa::EnumValue;
    use circuit_rust_proto::ledare::{Connection, Device, Mosfet, device, port};

    let mut b0 = port("b0", "bottom_plates");
    b0.edge = EnumValue::from(port::Edge::LEFT);
    let mut b1 = port("b1", "bottom_plates");
    b1.edge = EnumValue::from(port::Edge::LEFT);
    let mut bd = port("bd", "bottom_plates");
    bd.edge = EnumValue::from(port::Edge::LEFT);
    let child = Module {
        name: "array".to_string(),
        kind: EnumValue::from(module::Kind::MANUFACTURABLE),
        ports: vec![port("top", ""), b0, b1, bd, port("vss", "")],
        body: Some(module::Body::Netlist(Box::new(Netlist {
            nets: vec![
                "b0".into(),
                "b1".into(),
                "bd".into(),
                "top".into(),
                "vss".into(),
            ],
            ..Default::default()
        }))),
        ..Default::default()
    };

    let conn = |p: &str, n: &str| Connection {
        port: p.to_string(),
        net: n.to_string(),
        ..Default::default()
    };
    let parent = Module {
        name: "top_mod".to_string(),
        kind: EnumValue::from(module::Kind::MANUFACTURABLE),
        ports: vec![
            port("topp", ""),
            port("topn", ""),
            port("b0p", ""),
            port("b1p", ""),
            port("tied", ""),
            port("vss", ""),
        ],
        body: Some(module::Body::Netlist(Box::new(Netlist {
            nets: vec![
                "XN.bd".into(),
                "b0p".into(),
                "b1p".into(),
                "mid".into(),
                "spare".into(),
                "tied".into(),
                "topn".into(),
                "topp".into(),
                "vss".into(),
            ],
            devices: vec![Device {
                name: "M1".into(),
                kind: Some(device::Kind::Mosfet(Box::new(Mosfet {
                    cell: "nmos".into(),
                    d: "mid".into(),
                    g: "mid".into(),
                    s: "vss".into(),
                    b: "vss".into(),
                    ..Default::default()
                }))),
                ..Default::default()
            }],
            instances: vec![
                // XP: b0 -> parent port b0p, b1 -> multi-pin internal net mid, bd -> named no_connect("spare").
                Instance {
                    name: "XP".into(),
                    module: "array".into(),
                    connections: vec![
                        conn("top", "topp"),
                        conn("b0", "b0p"),
                        conn("b1", "mid"),
                        conn("bd", "spare"),
                        conn("vss", "vss"),
                    ],
                    ..Default::default()
                },
                // XN: b0 and b1 tied to the same parent net "tied", bd left open with no_connect().
                Instance {
                    name: "XN".into(),
                    module: "array".into(),
                    connections: vec![
                        conn("top", "topn"),
                        conn("b0", "tied"),
                        conn("b1", "tied"),
                        conn("bd", "XN.bd"),
                        conn("vss", "vss"),
                    ],
                    ..Default::default()
                },
            ],
            ..Default::default()
        }))),
        ..Default::default()
    };
    let package = Package {
        top: "top_mod".into(),
        modules: vec![child, parent],
        ..Default::default()
    };
    let parent_ref = &package.modules[1];

    // XP: distinct nets including parent port, internal multi-pin net, and open pin -> None.
    let xp = instance_port_group(&package, parent_ref, "XP", "bottom_plates").unwrap();
    let xp_summary: Vec<(&str, Option<&str>, &str, &str)> = xp
        .iter()
        .map(|m| {
            (
                m.port.name.as_str(),
                m.net,
                m.pin.as_str(),
                m.port.group.as_str(),
            )
        })
        .collect();
    assert_eq!(
        xp_summary,
        [
            ("b0", Some("b0p"), "XP.b0", "bottom_plates"),
            ("b1", Some("mid"), "XP.b1", "bottom_plates"),
            ("bd", None, "XP.bd", "bottom_plates"),
        ]
    );

    // XN: tied b0/b1 remain two distinct records; unnamed no_connect() "XN.bd" -> None.
    let xn = instance_port_group(&package, parent_ref, "XN", "bottom_plates").unwrap();
    let xn_summary: Vec<(&str, Option<&str>, &str)> = xn
        .iter()
        .map(|m| (m.port.name.as_str(), m.net, m.pin.as_str()))
        .collect();
    assert_eq!(
        xn_summary,
        [
            ("b0", Some("tied"), "XN.b0"),
            ("b1", Some("tied"), "XN.b1"),
            ("bd", None, "XN.bd"),
        ]
    );

    // Missing instance and missing group errors list available names.
    let missing_inst =
        instance_port_group(&package, parent_ref, "XZ", "bottom_plates").unwrap_err();
    assert_eq!(
        missing_inst.to_string(),
        "top_mod has no instance 'XZ' (available instances: 'XP', 'XN')"
    );
    let missing_group = instance_port_group(&package, parent_ref, "XP", "nope").unwrap_err();
    assert_eq!(
        missing_group.to_string(),
        "instance 'XP' (array) has no port group 'nope' (available port groups: 'bottom_plates')"
    );

    // In a TESTBENCH parent, named one-pin nets are legal and are preserved as `Some(net)`.
    let mut tb_pkg = package.clone();
    tb_pkg.modules[1].kind = EnumValue::from(module::Kind::TESTBENCH);
    let tb_xp = instance_port_group(&tb_pkg, &tb_pkg.modules[1], "XP", "bottom_plates").unwrap();
    assert_eq!(tb_xp[2].net, Some("spare"));
}
