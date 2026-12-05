// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The pools of a module's capacitors and their top plates among shapes.

use buffa::MessageField;
use cell_rust_proto::ledare::Rect;
use circuit_rust_proto::ledare::{Device, Netlist, PdkCapacitor, module};
use pdk_rust_proto::ledare::CapacitorLayout;

use super::*;

/// A module of capacitors, each its name, its plates' nets, its width and
/// length and its multiplier, of the cell "mim".
fn module(capacitors: &[(&str, &str, &str, i64, i64, i32)]) -> Module {
    Module {
        name: "array".to_string(),
        body: Some(module::Body::Netlist(Box::new(Netlist {
            devices: capacitors
                .iter()
                .map(|&(name, a, b, width_nm, length_nm, multiplier)| Device {
                    name: name.to_string(),
                    kind: Some(device::Kind::PdkCapacitor(Box::new(PdkCapacitor {
                        a: a.to_string(),
                        b: b.to_string(),
                        cell: "mim".to_string(),
                        width_nm,
                        length_nm,
                        multiplier,
                        ..Default::default()
                    }))),
                    ..Default::default()
                })
                .collect(),
            ..Default::default()
        }))),
        ..Default::default()
    }
}

fn rules() -> LayoutRules {
    LayoutRules {
        capacitors: vec![CapacitorLayout {
            cell: "mim".to_string(),
            plate: "capm".to_string(),
            bottom: "met3".to_string(),
            ..Default::default()
        }],
        ..Default::default()
    }
}

fn shape(layer: &str, net: &str, (x0, y0, x1, y1): (i64, i64, i64, i64)) -> Shape {
    Shape {
        layer: layer.to_string(),
        net: net.to_string(),
        rect: MessageField::some(Rect {
            x0,
            y0,
            x1,
            y1,
            ..Default::default()
        }),
        ..Default::default()
    }
}

/// A unit at x of a plate `width` by `length` from `a` to `b`, on a bottom
/// plate of its own.
fn unit(x: i64, a: &str, b: &str, width: i64, length: i64) -> [Shape; 2] {
    [
        shape("capm", a, (x, 0, x + width, length)),
        shape("met3", b, (x - 100, -100, x + width + 100, length + 100)),
    ]
}

#[test]
fn capacitors_that_a_plate_cant_tell_apart_are_one_pool() {
    let module = module(&[
        ("C1", "top", "b", 5000, 5000, 2),
        ("C2", "top", "b", 5000, 5000, 1),
        // Another size, and back to back: each a pool of its own.
        ("C3", "top", "b", 5000, 8000, 1),
        ("C4", "b", "top", 5000, 5000, 1),
    ]);
    let rules = rules();
    let pools = Pools::of(&module, &rules);
    assert_eq!(pools.devices, [vec!["C1", "C2"], vec!["C3"], vec!["C4"]]);
    assert_eq!(pools.multiplier("C1"), 2);
    // A plate of each, C3's turned a quarter; and one of no pool's size.
    let shapes: Vec<Shape> = [
        unit(0, "top", "b", 5000, 5000),
        unit(10000, "top", "b", 5000, 5000),
        unit(20000, "top", "b", 8000, 5000),
        unit(40000, "b", "top", 5000, 5000),
        unit(50000, "top", "b", 6000, 6000),
    ]
    .into_iter()
    .flatten()
    .collect();
    let turned = BTreeSet::from([geometry::Rect::new(20000, 0, 28000, 5000)]);
    assert_eq!(pools.plates(&shapes, &turned), (vec![2, 1, 1], Vec::new()));
    // Not recorded as turned, C3's plate is 8 um across and 5 along, no
    // pool's.
    assert_eq!(
        pools.plates(&shapes, &BTreeSet::new()),
        (vec![2, 0, 1], Vec::new())
    );
}

#[test]
fn a_plate_is_read_in_its_capacitors_frame_by_its_turn() {
    // Two dummies on one net, 5 um by 8 um and 8 um by 5 um: two pools, as
    // the recognition tells them apart by their plates' sizes once it has
    // undone a plate's recorded turn.
    let module = module(&[
        ("CA", "d", "d", 5000, 8000, 1),
        ("CB", "d", "d", 8000, 5000, 1),
    ]);
    let rules = rules();
    let pools = Pools::of(&module, &rules);
    assert_eq!(pools.devices, [vec!["CA"], vec!["CB"]]);
    // Two upright plates 5 um across and 8 along: both CA's, none CB's.
    let shapes: Vec<Shape> = [
        unit(0, "d", "d", 5000, 8000),
        unit(10000, "d", "d", 5000, 8000),
    ]
    .into_iter()
    .flatten()
    .collect();
    assert_eq!(
        pools.plates(&shapes, &BTreeSet::new()),
        (vec![2, 0], Vec::new())
    );
    // The second turned a quarter: CB's, standing 5 um across and 8 along.
    let turned = BTreeSet::from([geometry::Rect::new(10000, 0, 15000, 8000)]);
    assert_eq!(pools.plates(&shapes, &turned), (vec![1, 1], Vec::new()));
}

#[test]
fn a_plate_counts_once_and_overlapping_plates_are_refused() {
    let module = module(&[("C1", "top", "b", 5000, 5000, 2)]);
    let rules = rules();
    let pools = Pools::of(&module, &rules);
    // A copy of one plate, its bottom plate's too, where the other stood:
    // one plate.
    let shapes: Vec<Shape> = [
        unit(0, "top", "b", 5000, 5000),
        unit(0, "top", "b", 5000, 5000),
    ]
    .into_iter()
    .flatten()
    .collect();
    assert_eq!(
        pools.plates(&shapes, &BTreeSet::new()),
        (vec![1], Vec::new())
    );
    // A plate moved 1 um onto the other: two shapes over one area, refused.
    let shapes: Vec<Shape> = [
        unit(0, "top", "b", 5000, 5000),
        unit(1000, "top", "b", 5000, 5000),
    ]
    .into_iter()
    .flatten()
    .collect();
    let (counted, problems) = pools.plates(&shapes, &BTreeSet::new());
    assert_eq!(counted, [2]);
    assert_eq!(
        problems,
        [
            "top plates on capm at (0, 0)-(5, 5) um and (1, 0)-(6, 5) um overlap: one plate, which \
          `finish` would count as two"
        ]
    );
}

#[test]
fn plates_that_touch_along_an_edge_are_one_plate_and_refused() {
    let module = module(&[("C1", "top", "b", 5000, 5000, 2)]);
    let rules = rules();
    let pools = Pools::of(&module, &rules);
    // Two 5 um squares edge to edge over one bottom plate, across x and
    // along y: one plate 10 um long, as a mask draws it, which the
    // recognition would read as two rectangles.
    for (second, words) in [
        ((5000, 0, 10000, 5000), "(5, 0)-(10, 5) um"),
        ((0, 5000, 5000, 10000), "(0, 5)-(5, 10) um"),
    ] {
        let shapes = vec![
            shape("capm", "top", (0, 0, 5000, 5000)),
            shape("capm", "top", second),
            shape("met3", "b", (-100, -100, 10100, 10100)),
        ];
        let (counted, problems) = pools.plates(&shapes, &BTreeSet::new());
        assert_eq!(counted, [2]);
        assert_eq!(
            problems,
            [format!(
                "top plates on capm at (0, 0)-(5, 5) um and {words} touch along an edge: one \
                 plate, which `finish` would count as two"
            )]
        );
    }
    // Meeting at a corner alone: two plates.
    let shapes = vec![
        shape("capm", "top", (0, 0, 5000, 5000)),
        shape("capm", "top", (5000, 5000, 10000, 10000)),
        shape("met3", "b", (-100, -100, 10100, 10100)),
    ];
    assert_eq!(
        pools.plates(&shapes, &BTreeSet::new()),
        (vec![2], Vec::new())
    );
}

#[test]
fn a_shape_that_joins_two_plates_on_their_layer_is_refused() {
    let module = module(&[("C1", "top", "b", 5000, 5000, 2)]);
    let rules = rules();
    let pools = Pools::of(&module, &rules);
    // Two 5 um plates 2.4 um apart, joined by a bridge on their layer and
    // net that matches no pool: one plate 12.4 um long over one bottom
    // plate, which the plates alone would count as two units.
    let shapes = vec![
        shape("capm", "top", (0, 0, 5000, 5000)),
        shape("capm", "top", (7400, 0, 12400, 5000)),
        shape("capm", "top", (5000, 0, 7400, 5000)),
        shape("met3", "b", (-100, -100, 12500, 5100)),
    ];
    let (counted, problems) = pools.plates(&shapes, &BTreeSet::new());
    assert_eq!(counted, [2]);
    assert_eq!(
        problems,
        [
            "top plate on capm at (0, 0)-(5, 5) um and a shape of no unit's on that layer at \
             (5, 0)-(7.4, 5) um touch along an edge: one plate of another size, which `finish` \
             would count as a unit",
            "top plate on capm at (7.4, 0)-(12.4, 5) um and a shape of no unit's on that layer \
             at (5, 0)-(7.4, 5) um touch along an edge: one plate of another size, which \
             `finish` would count as a unit"
        ]
    );
    // A shape of the layer that stands apart from every plate: none.
    let shapes = vec![
        shape("capm", "top", (0, 0, 5000, 5000)),
        shape("capm", "top", (7400, 0, 12400, 5000)),
        shape("capm", "top", (20000, 0, 21000, 1000)),
        shape("met3", "b", (-100, -100, 12500, 5100)),
    ];
    assert_eq!(
        pools.plates(&shapes, &BTreeSet::new()),
        (vec![2], Vec::new())
    );
}

#[test]
fn a_plate_is_taken_by_the_pair_of_layers_that_matches_a_pool() {
    // A PDK whose two capacitor layouts share the plate layer, over met2 and
    // over met3, the module's capacitor of the met3 one: a met2 route under
    // the plate matches no pool and takes nothing.
    let module = module(&[("C1", "top", "b", 5000, 5000, 1)]);
    let mut rules = rules();
    rules.capacitors.insert(
        0,
        CapacitorLayout {
            cell: "mim2".to_string(),
            plate: "capm".to_string(),
            bottom: "met2".to_string(),
            ..Default::default()
        },
    );
    let pools = Pools::of(&module, &rules);
    let mut shapes: Vec<Shape> = unit(0, "top", "b", 5000, 5000).into();
    shapes.push(shape("met2", "route", (1000, -200, 2000, 5200)));
    assert_eq!(
        pools.plates(&shapes, &BTreeSet::new()),
        (vec![1], Vec::new())
    );
    // Both pairs a pool's, its bottom plates of two nets: refused.
    let module = module_two();
    let pools = Pools::of(&module, &rules);
    let mut shapes: Vec<Shape> = unit(0, "top", "b", 5000, 5000).into();
    shapes.push(shape("met2", "b2", (-100, -100, 5100, 5100)));
    let (counted, problems) = pools.plates(&shapes, &BTreeSet::new());
    assert_eq!(counted.iter().sum::<i64>(), 1);
    assert_eq!(
        problems,
        [
            "top plate on capm at (0, 0)-(5, 5) um is a unit of C2 and of C1, over a bottom plate \
          of each pair of layers: one plate, which `finish` can't give one capacitor"
        ]
    );
}

/// A module of C1, of the cell "mim" from top to b, and C2, of the cell
/// "mim2" from top to b2, each 5 um square.
fn module_two() -> Module {
    let mut found = module(&[
        ("C1", "top", "b", 5000, 5000, 1),
        ("C2", "top", "b2", 5000, 5000, 1),
    ]);
    if let Some(module::Body::Netlist(netlist)) = &mut found.body
        && let Some(device::Kind::PdkCapacitor(c)) = &mut netlist.devices[1].kind
    {
        c.cell = "mim2".to_string();
    }
    found
}

#[test]
fn a_part_counts_its_units_of_a_capacitor_in_part_and_all_of_one_whole() {
    let part = Part {
        devices: vec!["C1".to_string(), "C2".to_string()],
        units: vec![part_rust_proto::ledare::stick::Units {
            device: "C1".to_string(),
            count: 3,
            ..Default::default()
        }],
        ..Default::default()
    };
    assert_eq!(counted(&part, "C1", 8), 3);
    assert_eq!(counted(&part, "C2", 4), 4);
    assert_eq!(counted(&part, "C3", 2), 0);
}
