// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! What a placed row records: a row of cells' pins as its contacts, its
//! bound by layer, its cells' shapes on the routing's metals as objects and
//! its placements, none of its cells' shapes among the rows' (`instance_row`);
//! and the rows' own nets as a caller that holds no declarations reads them
//! (`own_nets_of`).

use pdk_rust_proto::ledare::Pdk;

use super::*;
use crate::declarations::Taps;
use crate::native::fixtures::{cells_row, given_varied, placed, tech};
use crate::native::place;
use crate::text::Value;

#[test]
fn a_row_of_cells_alone_names_its_pins_and_draws_nothing_of_the_rows() {
    for pdk in ["gf180mcuD", "sky130A"] {
        let found = placed(pdk, &[cells_row(&["X1", "X2"])]).expect("placed");
        assert!(found.shapes.is_empty(), "{pdk}");
        assert!(found.owners.entries.is_empty(), "{pdk}");
        let [row] = found.rows.as_slice() else {
            panic!("one row");
        };
        assert_eq!(
            (row.rail.is_none(), row.clearance, row.offset),
            (true, 0, 0)
        );
        assert_eq!(
            row.nets,
            ["in", "mid", "out", "vdd", "vss"].map(String::from).into()
        );
        let mut contacts: Vec<(&str, &str, &str)> = row
            .contacts
            .iter()
            .map(|c| (c.name.as_str(), c.kind, c.shape.net.as_str()))
            .collect();
        contacts.sort();
        assert_eq!(
            contacts,
            [
                ("stages.X1.a", "terminal", "in"),
                ("stages.X1.vdd", "rail", "vdd"),
                ("stages.X1.vss", "rail", "vss"),
                ("stages.X1.y", "terminal", "mid"),
                ("stages.X2.a", "terminal", "mid"),
                ("stages.X2.vdd", "rail", "vdd"),
                ("stages.X2.vss", "rail", "vss"),
                ("stages.X2.y", "terminal", "out"),
            ]
        );
        // Left to right, each with its pin, its window its metal.
        let middles: Vec<i64> = row.contacts.iter().map(|c| c.shape.rect.cx()).collect();
        assert!(middles.is_sorted(), "{pdk}");
        for c in &row.contacts {
            assert_eq!(found.pins.get(&c.name), Some(&c.shape));
            assert_eq!(found.objects.get(&c.obstacle()), Some(&c.region));
            assert_eq!(c.region, c.shape.rect);
            assert_eq!(
                found.anchors.get(&c.name).map(String::as_str),
                Some("stages")
            );
        }
        // Its bound is its cells' box, standing for none of the
        // routing's metals.
        assert_eq!(found.objects.get("row.stages"), Some(&row.envelope));
        assert_eq!(row.active, row.envelope);
        let layers = found.object_layers.get("row.stages").expect("its layers");
        assert!(
            !layers.iter().any(|l| l.starts_with('m') && l.len() == 2),
            "{pdk}: {layers:?}"
        );
        // Its cells' shapes on the routing's metals are objects of the layout's nets, or of a cell's
        // own net's path, each of its cell, its m3's as before.
        let on_m3: Vec<(&str, &str)> = row
            .metal
            .iter()
            .filter(|(o, _)| found.object_layers.get(o) == Some(&vec!["m3".to_string()]))
            .map(|(o, n)| (o.split('.').nth(2).expect("its cell"), n.as_str()))
            .collect();
        assert_eq!(
            on_m3,
            [("X1", "X1/n"), ("X1", "mid"), ("X2", "X2/n"), ("X2", "out")]
        );
        for (object, _) in &row.metal {
            let on = found.object_layers.get(object).expect("its layers");
            assert!(
                ["m1", "m2", "m3"].contains(&on[0].as_str()),
                "{pdk}: {object} {on:?}"
            );
            assert!(
                row.envelope
                    .contains(found.objects.get(object).expect("a rect"))
            );
        }
        // Its placements, left to right, the cells' boxes centred on the
        // axis.
        let placements: Vec<(&str, &str)> = row
            .placements
            .iter()
            .map(|p| (p.name.as_str(), p.cell.as_str()))
            .collect();
        assert_eq!(placements, [("X1", "unit"), ("X2", "unit")]);
        assert!(row.placements[0].transform.x < row.placements[1].transform.x);
        assert!(
            (row.envelope.x0 + row.envelope.x1).abs() < 2 * tech(pdk).grid(),
            "{pdk}"
        );
        assert!(
            found
                .description
                .contains("instances('X1 X2', name='stages'): active y = 0 to 2.4 um"),
            "{}",
            found.description
        );
    }
}

#[test]
fn several_pins_of_a_port_are_each_a_contact_of_its_own() {
    // wide's two pins of a, on m2 and on m3 at one place, are two
    // contacts, in its cell's order, each with its pin and its support,
    // on the layout's net; its one pin of y keeps its port's name.
    let found = placed("sky130A", &[cells_row(&["X4"])]).expect("placed");
    let contacts: Vec<(&str, &str, &str)> = found.rows[0]
        .contacts
        .iter()
        .map(|c| {
            (
                c.name.as_str(),
                c.shape.layer.as_str(),
                c.shape.net.as_str(),
            )
        })
        .collect();
    assert_eq!(
        contacts,
        [
            ("stages.X4.a.0", "m2", "in"),
            ("stages.X4.a.1", "m3", "in"),
            ("stages.X4.y", "m4", "out"),
        ]
    );
    let device_terminals: Vec<(&str, &str)> = found.rows[0]
        .contacts
        .iter()
        .map(|c| (c.device.as_str(), c.terminal.as_str()))
        .collect();
    assert_eq!(device_terminals, [("X4", "a"), ("X4", "a"), ("X4", "y")]);
    let (a0, a1) = (&found.rows[0].contacts[0], &found.rows[0].contacts[1]);
    assert_eq!(a0.shape.rect, a1.shape.rect);
    for c in [a0, a1] {
        assert_eq!(found.pins.get(&c.name), Some(&c.shape));
        assert_eq!(found.objects.get(&c.obstacle()), Some(&c.region));
    }
    assert_eq!(found.pins.entries.len(), 3);
}

#[test]
fn a_cell_s_open_shapes_are_objects_of_their_layer_and_their_own_space() {
    let sky = tech("sky130A");
    let found = placed("sky130A", &[cells_row(&["X4"])]).expect("placed");
    let row = &found.rows[0];
    // An object's name, net, layers and spaces of its own.
    type Seen<'a> = (&'a str, &'a str, Vec<String>, Option<Vec<(String, i64)>>);
    let objects: Vec<Seen<'_>> = row
        .metal
        .iter()
        .map(|(name, net)| {
            (
                name.as_str(),
                net.as_str(),
                found.object_layers.get(name).cloned().unwrap_or_default(),
                found.object_spaces.get(name).cloned(),
            )
        })
        .collect();
    let m3 = sky.layer("m3").expect("m3");
    let m4 = sky.layer("m4").expect("m4");
    let on = |layer: &str| vec![layer.to_string()];
    let space = |layer: &str, nm: i64| Some(vec![(layer.to_string(), nm)]);
    assert_eq!(
        objects,
        [
            (
                "metal.stages.X4.0",
                "out",
                on("m3"),
                space("m3", m3.wide_space_nm)
            ),
            ("metal.stages.X4.1", "out", on("via3"), None),
            (
                "metal.stages.X4.2",
                "out",
                on("m4"),
                space("m4", m4.min_space_nm)
            ),
            (
                "metal.stages.X4.3",
                "in",
                on("m2"),
                space("m2", sky.layer("m2").expect("m2").min_space_nm)
            ),
            (
                "metal.stages.X4.4",
                "in",
                on("m3"),
                space("m3", m3.min_space_nm)
            ),
        ]
    );
    let bound = found
        .object_layers
        .get("row.stages")
        .expect("the bound's layers");
    assert!(!bound.iter().any(|l| l == "via3" || l == "m3"), "{bound:?}");
    assert!(found.no_layers.is_empty());
}

#[test]
fn a_bound_stands_for_no_layer_on_a_descriptor_of_the_routing_s_layers_alone() {
    // sky130A's descriptor with no cut but via1 to via4, so that the
    // layers that its cuts join, and its conductors (`Tech::conductors`),
    // are m1 to m5 alone, m1 as a metal that via1 joins from below; and
    // with no electromigration limits, which name the cuts it lost: a
    // legal descriptor with nothing below the routing's metals, where a row
    // of cells' bound stands for no layer (`no_layers`), as an empty
    // `layers` would stand for every layer and keep the routing off the
    // whole row. Its cells' shapes on the routing's metals are still
    // objects of their layers.
    let routing = ["via1", "via2", "via3", "via4"];
    let metal_only = |pdk: &mut Pdk| {
        pdk.layout
            .get_or_insert_default()
            .cuts
            .retain(|c| routing.contains(&c.name.as_str()));
        pdk.signoff.get_or_insert_default().electromigration = Default::default();
    };
    let found = given_varied(
        "sky130A",
        metal_only,
        "top",
        |_| {},
        |given| place(given, &[cells_row(&["X4"])], &[], None, &[], &[], &[], &[]),
    )
    .expect("placed");
    assert_eq!(found.no_layers, BTreeSet::from(["row.stages".to_string()]));
    assert_eq!(found.object_layers.get("row.stages"), Some(&Vec::new()));
    assert!(
        found.rows[0]
            .metal
            .iter()
            .all(|(name, _)| found.object_layers.get(name).is_some_and(|l| !l.is_empty())),
        "{:?}",
        found.rows[0].metal
    );
    // On sky130A as it is, the bound stands for the layers below.
    let sky = placed("sky130A", &[cells_row(&["X4"])]).expect("placed");
    assert!(sky.no_layers.is_empty());
}

#[test]
fn a_rows_own_nets_are_its_taps_and_its_devices_terminals_sorted() {
    // Of the rows as `own_nets` reads its declarations, and as the
    // techniques' checks give them: a row of taps' net, each of a row's
    // devices' terminals and bulk, sorted and each once, and nothing of a
    // device that the schematic doesn't hold.
    let mosfet = |d: &str, g: &str, s: &str, b: &str| Mosfet {
        d: d.to_string(),
        g: g.to_string(),
        s: s.to_string(),
        b: b.to_string(),
        ..Default::default()
    };
    let devices: Devices = [
        ("M1".to_string(), mosfet("o", "i", "t", "vss")),
        ("M2".to_string(), mosfet("t", "b", "vss", "vss")),
    ]
    .into();
    let rows = [
        Own::Taps("vdd"),
        Own::Transistors(vec!["M2", "MX", "M1"]),
        Own::Taps("vdd"),
    ];
    let found = own_nets_of(rows.clone(), |name| devices.get(name));
    let expected: Vec<&str> = vec!["b", "i", "o", "t", "vdd", "vss"];
    assert_eq!(
        found.iter().map(String::as_str).collect::<Vec<_>>(),
        expected
    );
    // And `own_nets` of the declarations reads them so.
    let taps = CellRow::Taps(Taps::on("vdd"));
    let transistors = CellRow::Transistors(crate::declarations::Transistors {
        name: String::new(),
        left: vec!["M2".to_string(), "MX".to_string()],
        right: Some(vec!["M1".to_string()]),
        marks: Vec::new(),
        sd: Value::None,
        dummies: Value::None,
        butted: Value::None,
        source: None,
    });
    assert_eq!(own_nets(&[&taps, &transistors], &devices), found);
    assert!(own_nets_of([], |name| devices.get(name)).is_empty());
}
