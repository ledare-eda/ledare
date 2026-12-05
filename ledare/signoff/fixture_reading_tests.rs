// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The fixtures' reading, of a drawn fixture of the electromigration
//! check's, gf180mcuD's capacitor's plates.

use std::collections::HashMap;

use cell_rust_proto::ledare::cell;

use super::*;

const ELECTROMIGRATION: &str = "ledare/toolbox/signoff/electromigration";

/// A drawn fixture is its cells as a tree, the top that its circuit names,
/// every shape of its top cell as its file holds it, its circuit, and its
/// descriptor, each as its own file holds it.
#[test]
fn a_drawn_fixture_is_its_files() {
    let found = drawn(ELECTROMIGRATION, "plates_gf180mcuD");
    assert_eq!(found.tree.name(0), found.package.top);
    assert_eq!(found.package, circuit(ELECTROMIGRATION, "plates_gf180mcuD"));
    assert_eq!(found.pdk, descriptor(ELECTROMIGRATION, "plates_gf180mcuD"));
    assert_eq!(found.pdk.name, "gf180mcuD");
    let library = library(ELECTROMIGRATION, "plates_gf180mcuD");
    assert_eq!(library.top, found.package.top);
    let top = (library.cells.iter())
        .find(|c| c.name == library.top)
        .expect("the top cell");
    let Some(cell::Body::Geometry(geometry)) = &top.body else {
        panic!("the top cell isn't drawn");
    };
    let drawn = &found.tree.geometry(0).shapes;
    assert_eq!(drawn, &geometry.shapes);
    // The capacitor's two top plates and its bottom plate among them.
    let mut by: HashMap<(&str, &str), usize> = HashMap::new();
    for shape in drawn {
        *by.entry((shape.layer.as_str(), shape.net.as_str()))
            .or_default() += 1;
    }
    assert_eq!(by.get(&("capm", "a")), Some(&2), "{by:?}");
    assert_eq!(by.get(&("m4", "b")), Some(&1), "{by:?}");
}
