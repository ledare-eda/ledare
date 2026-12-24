// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Tests of what the facts say of a block's matched groups and port groups.

use crate::*;

#[test]
fn a_groups_facts_say_whether_it_asks_for_its_centroids_together() {
    use buffa::EnumValue;
    use circuit_rust_proto::ledare::{
        Intent, MatchGroup as Group, Module, Netlist, intent, match_group::Geometry, module,
    };
    let group = |members: [&str; 2], geometry: &[Geometry]| Intent {
        kind: Some(intent::Kind::Match(Box::new(Group {
            members: members.map(String::from).to_vec(),
            geometry: geometry.iter().map(|&g| EnumValue::from(g)).collect(),
            ..Default::default()
        }))),
        ..Default::default()
    };
    let package = circuit_rust_proto::ledare::Package {
        top: "top".to_string(),
        modules: vec![Module {
            name: "top".to_string(),
            body: Some(module::Body::Netlist(Box::new(Netlist {
                intents: vec![
                    group(["A", "B"], &[Geometry::COMMON_CENTROID]),
                    group(["C", "D"], &[Geometry::EQUAL_SECOND_MOMENTS]),
                    group(["E", "F"], &[Geometry::PROXIMITY]),
                ],
                ..Default::default()
            }))),
            ..Default::default()
        }],
        ..Default::default()
    };
    let facts = Facts::new(&package, &Default::default(), PdkLayers::default()).unwrap();
    let asks: Vec<(bool, bool)> = facts
        .groups
        .iter()
        .map(|g| (g.common_centroid, g.equal_second_moments))
        .collect();
    assert_eq!(asks, [(true, false), (false, true), (false, false)]);
}

#[test]
fn facts_expose_module_and_instance_port_groups_and_net_problem_hints() {
    use buffa::EnumValue;
    use circuit_rust_proto::ledare::{
        Connection, Instance, Module, Netlist, Package, Port, module, port,
    };
    use net_images_rust_proto::ledare::NetImages;

    let make_port = |name: &str, group: &str| Port {
        name: name.to_string(),
        direction: EnumValue::from(port::Direction::INPUT),
        role: EnumValue::from(port::Role::SIGNAL),
        group: group.to_string(),
        ..Default::default()
    };
    let child = Module {
        name: "child_arr".to_string(),
        kind: EnumValue::from(module::Kind::MANUFACTURABLE),
        ports: vec![
            make_port("top", ""),
            make_port("b0", "bottom_plates"),
            make_port("b1", "bottom_plates"),
            make_port("bd", "bottom_plates"),
        ],
        body: Some(module::Body::Netlist(Box::new(Netlist {
            nets: vec!["b0".into(), "b1".into(), "bd".into(), "top".into()],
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
        name: "parent_blk".to_string(),
        kind: EnumValue::from(module::Kind::MANUFACTURABLE),
        ports: vec![
            make_port("b0p", "positive"),
            make_port("b1p", "positive"),
            make_port("topp", "topp"),
        ],
        body: Some(module::Body::Netlist(Box::new(Netlist {
            nets: vec![
                "XN.bd".into(),
                "XP.bd".into(),
                "b0p".into(),
                "b1p".into(),
                "topp".into(),
            ],
            instances: vec![
                Instance {
                    name: "XP".into(),
                    module: "child_arr".into(),
                    connections: vec![
                        conn("top", "topp"),
                        conn("b0", "b0p"),
                        conn("b1", "b1p"),
                        conn("bd", "XP.bd"),
                    ],
                    ..Default::default()
                },
                Instance {
                    name: "XN".into(),
                    module: "child_arr".into(),
                    connections: vec![
                        conn("top", "topp"),
                        conn("b0", "b0p"),
                        conn("b1", "b1p"),
                        conn("bd", "XN.bd"),
                    ],
                    ..Default::default()
                },
            ],
            ..Default::default()
        }))),
        ..Default::default()
    };
    let pkg = Package {
        top: "parent_blk".into(),
        modules: vec![child, parent],
        ..Default::default()
    };
    let facts = Facts::new(&pkg, &NetImages::default(), PdkLayers::default()).expect("facts");

    // Own port groups derived by flat canonical indices.
    let pos = facts.port_group("positive").expect("positive group");
    assert_eq!(
        pos.iter().map(|p| p.name.as_str()).collect::<Vec<_>>(),
        ["b0p", "b1p"]
    );
    assert_eq!(
        facts.port_group("nope").unwrap_err().to_string(),
        "no port group 'nope' (available port groups: 'positive', 'topp')"
    );

    // Direct instance port groups share circuit::port_groups resolution (including open ports).
    let xp = facts
        .instance_port_group("XP", "bottom_plates")
        .expect("XP bottom_plates");
    let summary: Vec<(usize, &str, Option<&str>, &str)> = xp
        .iter()
        .map(|m| {
            (
                m.port_index,
                m.port.name.as_str(),
                m.net.as_deref(),
                m.pin.as_str(),
            )
        })
        .collect();
    assert_eq!(
        summary,
        [
            (1, "b0", Some("b0p"), "XP.b0"),
            (2, "b1", Some("b1p"), "XP.b1"),
            (3, "bd", None, "XP.bd"),
        ]
    );

    // Missing instance lists available instances in netlist order ('XP', 'XN'), matching circuit::port_groups.
    assert_eq!(
        facts
            .instance_port_group("XZ", "bottom_plates")
            .unwrap_err()
            .to_string(),
        "parent_blk has no instance 'XZ' (available instances: 'XP', 'XN')"
    );

    // Net lookup: real net wins over same-spelled group; missing net matching a group gets hint.
    assert_eq!(facts.net_problem("topp"), None);
    assert_eq!(
        facts.net_problem("positive").as_deref(),
        Some("parent_blk has no net 'positive' ('positive' is a port group, not a net)")
    );
    assert_eq!(
        facts.net_problem("bottom_plates").as_deref(),
        Some("parent_blk has no net 'bottom_plates'")
    );
}
