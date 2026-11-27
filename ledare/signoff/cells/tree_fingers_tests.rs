//! The fingers of a tree of a cell made up for them: each finger's
//! diffusions by their places among the cell's every shape flat, shapes of
//! other layers among them; and fingers that aren't the circuit's, in
//! fingers.py's FingerError's words.

use buffa::{Message, MessageField};
use cell_rust_proto::ledare::{
    Cell as CellMessage, Geometry, Library, Rect as RectMessage, Shape as ShapeMessage, cell,
};
use circuit_rust_proto::ledare::{Device, Module, Netlist};

use super::*;

fn shape(layer: &str, r: Rect, net: &str) -> ShapeMessage {
    ShapeMessage {
        layer: layer.to_string(),
        net: net.to_string(),
        rect: MessageField::some(RectMessage {
            x0: r.x0,
            y0: r.y0,
            x1: r.x1,
            y1: r.y1,
            ..Default::default()
        }),
        ..Default::default()
    }
}

fn rect(x0: i64, y0: i64, x1: i64, y1: i64) -> Rect {
    Rect { x0, y0, x1, y1 }
}

/// The tree of a top cell of `shapes` alone.
fn tree_of(shapes: Vec<ShapeMessage>) -> Tree {
    let library = Library {
        top: "top".to_string(),
        cells: vec![CellMessage {
            name: "top".to_string(),
            body: Some(cell::Body::Geometry(Box::new(Geometry {
                shapes,
                ..Default::default()
            }))),
            ..Default::default()
        }],
        ..Default::default()
    };
    Tree::read(library.encode_to_vec()).expect("the tree reads")
}

/// A circuit of module `module`, of one NMOS M1, one finger, s, g and d.
fn package(module: &str) -> Package {
    let mosfet = Mosfet {
        d: "d".to_string(),
        g: "g".to_string(),
        s: "s".to_string(),
        b: "s".to_string(),
        device_class: "core".to_string(),
        finger_width_nm: 1000,
        length_nm: 200,
        fingers: 1,
        multiplier: 1,
        ..Default::default()
    };
    Package {
        top: module.to_string(),
        modules: vec![Module {
            name: module.to_string(),
            body: Some(module::Body::Netlist(Box::new(Netlist {
                devices: vec![Device {
                    name: "M1".to_string(),
                    kind: Some(device::Kind::Mosfet(Box::new(mosfet))),
                    ..Default::default()
                }],
                ..Default::default()
            }))),
            ..Default::default()
        }],
        ..Default::default()
    }
}

/// An NMOS finger of gate g between its source s and drain d, after two
/// shapes of m1, which the recognition doesn't read.
fn shapes() -> Vec<ShapeMessage> {
    vec![
        shape("m1", rect(0, 5000, 500, 5500), "w"),
        shape("m1", rect(1000, 5000, 1500, 5500), "w"),
        shape("diff", rect(0, 0, 500, 1000), "s"),
        shape("diff", rect(500, 0, 700, 1000), ""),
        shape("diff", rect(700, 0, 1200, 1000), "d"),
        shape("poly", rect(500, -300, 700, 1300), "g"),
        shape("nplus", rect(-100, -100, 1300, 1100), ""),
    ]
}

/// The finger's source and drain diffusions are named by their places among
/// every shape of the cell flat, the two of m1 before them counted, as
/// fingers.py's `Cell.flat` counts them.
#[test]
fn a_finger_s_diffusions_by_their_places_among_every_shape() {
    let found = of_tree(&tree_of(shapes()), &package("top")).expect("the circuit's fingers");
    let fingers: Vec<(&str, usize, usize)> = (found.iter())
        .map(|f| (f.device.as_str(), f.source_diffusion, f.drain_diffusion))
        .collect();
    assert_eq!(fingers, [("M1", 2, 4)]);
}

/// Of a circuit without the cell's module, the fingers aren't the
/// circuit's, in fingers.py's FingerError's words.
#[test]
fn fingers_that_aren_t_the_circuit_s() {
    let Err(Refused::Fingers(error)) = of_tree(&tree_of(shapes()), &package("other")) else {
        panic!("the fingers aren't the circuit's");
    };
    assert_eq!(
        error.to_string(),
        "top: its fingers aren't the schematic's MOSFETs':\n  top: the circuit has no module top"
    );
}
