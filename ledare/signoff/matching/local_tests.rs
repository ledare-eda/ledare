// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! A cell's devices read by themselves, placed where a parent places the
//! cell and given the parent's n-wells, are the parent's reading's.

use buffa::Message;
use cell_rust_proto::ledare::{
    Cell, Geometry, Library, Placement, Rect as CellRect, Shape as CellShape, cell,
};
use circuit_rust_proto::ledare::{
    Device, Instance, Mosfet, Netlist, Package, Polarity, device, module,
};
use geometry::{Rect, Transform};

use super::*;
use crate::frame::{self, Frame};
use crate::{local, read_with_modules};

fn shape(layer: &str, net: &str, x0: i64, y0: i64, x1: i64, y1: i64) -> CellShape {
    CellShape {
        layer: layer.to_string(),
        net: net.to_string(),
        rect: buffa::MessageField::some(CellRect {
            x0,
            y0,
            x1,
            y1,
            ..Default::default()
        }),
        ..Default::default()
    }
}

fn cell_of(name: &str, shapes: Vec<CellShape>, placements: Vec<Placement>) -> Cell {
    Cell {
        name: name.to_string(),
        body: Some(cell::Body::Geometry(Box::new(Geometry {
            shapes,
            placements,
            ..Default::default()
        }))),
        ..Default::default()
    }
}

fn tree_of(cells: Vec<Cell>) -> Tree {
    let top = cells.last().expect("a top").name.clone();
    let library = Library {
        cells,
        top,
        pdk: "gf180mcuD".to_string(),
        ..Default::default()
    };
    Tree::read(library.encode_to_vec()).expect("a tree")
}

fn mosfet(name: &str, g: &str, s: &str, d: &str) -> Device {
    Device {
        name: name.to_string(),
        kind: Some(device::Kind::Mosfet(Box::new(Mosfet {
            d: d.to_string(),
            g: g.to_string(),
            s: s.to_string(),
            b: "b".to_string(),
            device_class: "core".to_string(),
            polarity: Polarity::PMOS.into(),
            finger_width_nm: 1000,
            length_nm: 280,
            fingers: 1,
            multiplier: 1,
            ..Default::default()
        }))),
        ..Default::default()
    }
}

fn module_of(name: &str, devices: Vec<Device>, instances: Vec<Instance>) -> Module {
    Module {
        name: name.to_string(),
        body: Some(module::Body::Netlist(Box::new(Netlist {
            devices,
            instances,
            ..Default::default()
        }))),
        ..Default::default()
    }
}

/// `pair`, two PMOS fingers 3 um apart, M0 in an n-well of its own and M1
/// beside its edge; and a dummy, MD, its source and drain one net.
fn pair() -> Cell {
    let mut shapes = vec![shape("nwell", "", -2_000, -2_000, 2_000, 3_000)];
    for (k, x) in [(0, 0), (1, 3_000), (2, 6_000)] {
        let (g, d) = if k == 2 {
            ("b".to_string(), "dum".to_string())
        } else {
            (format!("g{k}"), format!("d{k}"))
        };
        let s = if k == 2 { "dum" } else { "s" };
        shapes.extend([
            shape("diff", s, x, 0, x + 500, 1000),
            shape("diff", "", x + 500, 0, x + 780, 1000),
            shape("diff", &d, x + 780, 0, x + 1280, 1000),
            shape("poly", &g, x + 500, -300, x + 780, 1300),
        ]);
    }
    shapes.push(shape("pplus", "", -100, -100, 7_380, 1100));
    cell_of("pair", shapes, Vec::new())
}

/// Read by itself, placed by each turn and mirror, and given the parent's
/// n-wells, one of which the parent draws over M1 and one of which joins
/// the pair's own, the pair's devices are those that the parent's reading
/// of the whole tree finds at X1, to the field: each finger's channel,
/// direction, source's side, run of diffusion, n-well and its connected
/// part, edges nearest first, and whether it is a dummy.
#[test]
fn a_cell_read_by_itself_and_placed_is_the_parent_s_reading_of_it() {
    let modules_owned = [
        module_of(
            "pair",
            vec![
                mosfet("M0", "g0", "s", "d0"),
                mosfet("M1", "g1", "s", "d1"),
                mosfet("MD", "b", "dum", "dum"),
            ],
            Vec::new(),
        ),
        module_of(
            "top",
            Vec::new(),
            vec![Instance {
                name: "X1".to_string(),
                module: "pair".to_string(),
                ..Default::default()
            }],
        ),
    ];
    let modules: HashMap<&str, &Module> = (modules_owned.iter())
        .map(|m| (m.name.as_str(), m))
        .collect();
    let package = Package {
        modules: modules_owned.to_vec(),
        top: "top".to_string(),
        ..Default::default()
    };
    let alone = tree_of(vec![pair()]);
    let own = local::devices(&alone, &modules, &LayoutRules::default(), false)
        .expect("the pair's devices");
    assert_eq!(own.fingers.len(), 3);
    assert!(own.fingers.iter().any(|f| f.device == "MD" && f.dummy));
    for rotation in [0, 90, 180, 270] {
        for mirror in [false, true] {
            let transform = Transform {
                x: 41_000,
                y: -7_000,
                rotation,
                mirror,
            };
            let placement = Placement {
                name: "X1".to_string(),
                cell: "pair".to_string(),
                x: transform.x,
                y: transform.y,
                rotation,
                mirror,
                ..Default::default()
            };
            // The parent's wells, where it places M1 and the pair's own
            // well's edge.
            let at = |x: i64, y: i64| transform.point(x, y);
            let (ax, ay) = at(3_400, 200);
            let (bx, by) = at(3_900, 700);
            let (cx, cy) = at(1_500, -2_000);
            let (dx, dy) = at(2_500, 3_000);
            let wells = vec![
                shape("nwell", "", ax.min(bx), ay.min(by), ax.max(bx), ay.max(by)),
                shape("nwell", "", cx.min(dx), cy.min(dy), cx.max(dx), cy.max(dy)),
            ];
            let tree = tree_of(vec![pair(), cell_of("top", wells, vec![placement])]);
            let read = read_with_modules(
                &tree,
                &package,
                &modules,
                &LayoutRules::default(),
                false,
                None,
                &[],
                None,
            )
            .expect("the parent read whole");
            let whole: Vec<Finger> = (read.measured.expect("measured").fingers.into_iter())
                .filter(|f| f.path == "X1")
                .collect();
            let mut placed = frame::placed(&Frame::of(transform), &own, "X1").expect("placed");
            let parents: Vec<Rect> = (tree.flat(0))
                .map(|s| s.expect("in 64 bits"))
                .filter(|s| s.message(&tree).layer == "nwell")
                .map(|s| s.rect)
                .collect();
            local::rewell(&mut placed, &local::Wells::new(parents));
            placed
                .fingers
                .sort_by_key(|f| (f.path.clone(), f.channel.y0, f.channel.x0));
            let case = format!("rotation={rotation} mirror={mirror}");
            assert_eq!(placed.fingers, whole, "{case}");
            assert!(
                whole.iter().any(|f| f.region.is_some()) && whole.iter().any(|f| f.wells.len() > 1),
                "{case}: the wells matter"
            );
        }
    }
}
