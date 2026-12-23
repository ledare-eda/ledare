// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! A row of cells in its own coordinates, of testdata's cells
//! (cells.txtpb, latch.txtpb, half.txtpb) and testdata/cells_circuit.txtpb's
//! modules: each of the eight ways that a cell stands, its pins and its
//! rails where its placement puts them, the cells side by side as near as
//! the rules between their shapes allow, their bottoms level and the row
//! centred on the axis, a lone cell with an axis of its own on it, a
//! mirrored row's halves mirror images about it, its shapes' nets read
//! through the modules at every depth, the layers that its bound stands
//! for, the meets and line-ups that move rows across, and what it
//! refuses.

use pdk_rust_proto::ledare::Cut;

use super::*;
use crate::declarations::{Half, Pins};
use crate::fixtures::{PDKS, cell_modules, libraries, tech, unit};
use crate::stacking::joins_into_an_array;

/// The instances of testdata/cells_circuit.txtpb's `module`, by name.
fn instances_of(modules: &BTreeMap<String, Module>, module: &str) -> BTreeMap<String, Instance> {
    match &modules[module].body {
        Some(module::Body::Netlist(netlist)) => netlist
            .instances
            .iter()
            .map(|i| (i.name.clone(), i.clone()))
            .collect(),
        _ => panic!("{module} has a netlist"),
    }
}

/// A row of cells named `name` of `names`, `right` its right half where it
/// has an axis, mirrored and turned as given.
fn named(
    name: &str,
    names: &[&str],
    right: Option<&[&str]>,
    mirrored: &[&str],
    turned: &[(&str, i64)],
) -> Instances {
    let strings = |names: &[&str]| names.iter().map(|n| n.to_string()).collect();
    Instances {
        left: strings(names),
        right: right.map(strings),
        name: name.into(),
        mirrored: strings(mirrored),
        turned: turned.iter().map(|(n, d)| (n.to_string(), *d)).collect(),
        source: Some("cells.stk:3".into()),
    }
}

/// A row of cells of `names`, mirrored and turned as given.
fn row(names: &[&str], mirrored: &[&str], turned: &[(&str, i64)]) -> Instances {
    named("cells", names, None, mirrored, turned)
}

/// `row` placed on `pdk` of the fixtures' cells and modules, its
/// instances `module`'s.
fn placed_in(pdk: &str, module: &str, row: &Instances) -> Result<Drawn> {
    let modules = cell_modules();
    let instances = instances_of(&modules, module);
    let cells = libraries(pdk);
    let children = Children {
        instances: &instances,
        cells: &cells,
        differing: &BTreeSet::new(),
        modules: &modules,
        subcells: &BTreeMap::new(),
        child_interfaces: None,
    };
    drawn(&tech(pdk), LeastRows::default(), &children, row)
}

/// `row` placed on `pdk` of the fixtures' cells and modules, its
/// instances top's.
fn placed(pdk: &str, row: &Instances) -> Result<Drawn> {
    placed_in(pdk, "top", row)
}

fn r(x0: i64, y0: i64, x1: i64, y1: i64) -> Rect {
    Rect::new(x0, y0, x1, y1)
}

#[test]
fn a_cell_stands_in_each_of_eight_ways_mirrored_left_to_right_then_turned() {
    let cell = r(0, 0, 10, 20);
    // Unmirrored, a cell turns about its origin; mirrored left to right,
    // its x is negated first, which cell.proto writes as a mirror about x
    // and a further half turn.
    for (mirrored, turn, rotation, mirror, expected) in [
        (false, 0, 0, false, r(0, 0, 10, 20)),
        (false, 90, 90, false, r(-20, 0, 0, 10)),
        (false, 180, 180, false, r(-10, -20, 0, 0)),
        (false, 270, 270, false, r(0, -10, 20, 0)),
        (true, 0, 180, true, r(-10, 0, 0, 20)),
        (true, 90, 270, true, r(-20, -10, 0, 0)),
        (true, 180, 0, true, r(0, -20, 10, 0)),
        (true, 270, 90, true, r(0, 0, 20, 10)),
    ] {
        let found = oriented(mirrored, turn);
        assert_eq!(
            (found.rotation, found.mirror),
            (rotation, mirror),
            "{mirrored} {turn}"
        );
        assert_eq!(found.rect(&cell), expected, "{mirrored} {turn}");
    }
}

#[test]
fn cells_stand_side_by_side_as_near_as_the_rules_allow_and_centred() {
    for pdk in PDKS {
        let tech = tech(pdk);
        let found = placed(pdk, &row(&["X1", "X2", "X3"], &[], &[])).expect("placed");
        let names: Vec<&str> = found.cells.iter().map(|c| c.instance.as_str()).collect();
        assert_eq!(names, ["X1", "X2", "X3"], "{pdk}");
        // Their bottoms level, at the row's own y = 0, and each right of
        // the one before it.
        for pair in found.cells.windows(2) {
            assert_eq!(pair[0].bbox.y0, 0, "{pdk}");
            assert_eq!(pair[1].bbox.y0, 0, "{pdk}");
            assert!(pair[0].bbox.x1 <= pair[1].bbox.x0, "{pdk}");
        }
        // As near as the rules allow: the shapes keep the rules' space and
        // the seam's spaces between their layers (`seams`), and a grid step
        // nearer they wouldn't. Each cell's shapes are within its box, and
        // the row's are theirs, in order.
        let shares: Vec<&[Shape]> = found.cells.iter().map(|c| c.shapes.as_slice()).collect();
        for cell in &found.cells {
            assert!(cell.shapes.iter().all(|s| cell.bbox.contains(&s.rect)));
        }
        assert_eq!(found.shapes(), shares.concat(), "{pdk}");
        for k in 1..shares.len() {
            let before: Vec<Shape> = shares[..k].concat();
            let after = shares[k];
            let need = |after: &[Shape]| {
                let least = LeastRows::default();
                let rules = spacing::clearance(
                    &tech,
                    &spacing_shapes(&before),
                    &spacing_shapes(after),
                    least,
                )
                .expect("a clearance");
                rules.max(seams::clearance(&tech, least, &before, after).expect("a clearance"))
            };
            assert_eq!(need(after), 0, "{pdk} {k}");
            let nearer: Vec<Shape> = after.iter().map(|s| moved(s, -tech.grid(), 0)).collect();
            assert!(need(&nearer) > 0, "{pdk} {k}");
        }
        // The row's middle on the axis, on the grid.
        let bbox = found.bbox().expect("a box");
        assert!((bbox.x0 + bbox.x1).abs() < 2 * tech.grid(), "{pdk} {bbox}");
        assert_eq!(bbox.x0.rem_euclid(tech.grid()), 0, "{pdk}");
    }
}

#[test]
fn a_cell_s_pins_stand_on_the_layout_s_nets_its_rails_from_edge_to_edge() {
    let found = placed("sky130A", &row(&["X1"], &[], &[])).expect("placed");
    let [cell] = found.cells.as_slice() else {
        panic!("one cell");
    };
    assert_eq!((cell.instance.as_str(), cell.cell.as_str()), ("X1", "unit"));
    assert_eq!(cell.bbox, r(-1000, 0, 1000, 2400));
    assert_eq!(
        cell.transform,
        Transform {
            x: -1000,
            y: 0,
            rotation: 0,
            mirror: false
        }
    );
    let pins: Vec<(&str, &str, &str, Rect, bool)> = cell
        .pins
        .iter()
        .map(|p| {
            (
                p.port.as_str(),
                p.shape.layer.as_str(),
                p.shape.net.as_str(),
                p.shape.rect,
                p.rail,
            )
        })
        .collect();
    assert_eq!(
        pins,
        [
            ("vss", "m1", "vss", r(-1000, 0, 1000, 300), true),
            ("vdd", "m1", "vdd", r(-1000, 2100, 1000, 2400), true),
            ("a", "m2", "in", r(-1000, 900, -700, 1100), false),
            ("y", "m3", "mid", r(500, 1800, 800, 2100), false),
        ]
    );
    // The row reads its cells' own shapes on the routing's metals and the
    // cuts that join only those.
    assert_eq!(
        object_layers(&tech("sky130A")),
        ["m1", "m2", "m3", "m4", "m5", "via1", "via2", "via3", "via4"]
            .map(String::from)
            .into()
    );
}

#[test]
fn a_cell_turned_a_quarter_has_its_rails_from_bottom_to_top() {
    for (mirrored, turn) in [(false, 90), (true, 90), (false, 270), (true, 270)] {
        let mirror: &[&str] = if mirrored { &["X1"] } else { &[] };
        let found = placed("sky130A", &row(&["X1"], mirror, &[("X1", turn)])).expect("placed");
        let cell = &found.cells[0];
        assert_eq!(cell.transform.rotation, oriented(mirrored, turn).rotation);
        assert_eq!(cell.transform.mirror, mirrored);
        // 2400 nm wide and 2000 tall, standing at y = 0.
        assert_eq!(
            (cell.bbox.width(), cell.bbox.height(), cell.bbox.y0),
            (2400, 2000, 0)
        );
        let library = unit("sky130A");
        let Some(cell::Body::Geometry(geometry)) = &library.cells[0].body else {
            panic!("unit's geometry");
        };
        for pin in &cell.pins {
            let own = geometry
                .pins
                .iter()
                .find(|p| p.net == pin.port)
                .expect("the cell's pin");
            let rect = own.rect.as_option().expect("a rect");
            let expected = cell
                .transform
                .rect(&Rect::new(rect.x0, rect.y0, rect.x1, rect.y1));
            assert_eq!(pin.shape.rect, expected, "{mirrored} {turn} {}", pin.port);
            if pin.rail {
                assert_eq!(
                    (pin.shape.rect.y0, pin.shape.rect.y1),
                    (cell.bbox.y0, cell.bbox.y1)
                );
            }
        }
        let rails: Vec<&str> = cell
            .pins
            .iter()
            .filter(|p| p.rail)
            .map(|p| p.port.as_str())
            .collect();
        assert_eq!(rails, ["vss", "vdd"]);
    }
}

#[test]
fn a_cell_s_shapes_on_the_routing_s_metals_are_of_the_layout_s_nets_at_every_depth() {
    let found = placed("gf180mcuD", &row(&["X1", "X3"], &[], &[])).expect("placed");
    let open = |k: usize| -> Vec<(String, String)> {
        found.cells[k]
            .open
            .iter()
            .map(|o| (o.shape.layer.clone(), o.shape.net.clone()))
            .collect()
    };
    let pairs = |items: &[(&str, &str)]| -> Vec<(String, String)> {
        items
            .iter()
            .map(|(a, b)| (a.to_string(), b.to_string()))
            .collect()
    };
    // X1's own net n is its path; its y is the layout's mid. Its rails on
    // m1 and its m2 are among them, as are every cell's shapes on the
    // routing's metals.
    assert_eq!(
        open(0),
        pairs(&[
            ("m1", "vss"),
            ("m1", "vdd"),
            ("m2", "in"),
            ("m2", "X1/n"),
            ("m3", "X1/n"),
            ("m3", "mid")
        ])
    );
    // X3's own m4 is its y, the layout's out; U1's y is X3's own m, and
    // U2's the layout's out; each unit's own n is its path through X3; its
    // units' rails and pins on m1 and m2 too.
    assert_eq!(
        open(1),
        pairs(&[
            ("m4", "out"),
            ("m1", "vss"),
            ("m1", "vdd"),
            ("m2", "in"),
            ("m2", "X3/U1/n"),
            ("m3", "X3/U1/n"),
            ("m3", "X3/m"),
            ("m1", "vss"),
            ("m1", "vdd"),
            ("m2", "X3/m"),
            ("m2", "X3/U2/n"),
            ("m3", "X3/U2/n"),
            ("m3", "out"),
        ])
    );
    // Its shapes of every depth, the n-wells with no net among them.
    let wells = found
        .shapes()
        .iter()
        .filter(|s| s.layer == "nwell" && s.net.is_empty())
        .count();
    assert_eq!(wells, 3);
    // X3's box is its own and its units', 4500 by 2800 nm.
    assert_eq!(
        (found.cells[1].bbox.width(), found.cells[1].bbox.height()),
        (4500, 2800)
    );
}

#[test]
fn the_bound_stands_for_every_layer_but_the_routing_s_metals_and_their_cuts() {
    let tech = tech("sky130A");
    let layers = bound_layers(&tech);
    for layer in ["li", "mcon", "poly", "diff"] {
        assert!(layers.iter().any(|l| l == layer), "{layer}: {layers:?}");
    }
    // The routing's metals and the cuts between them, where the cells'
    // own shapes are objects of their own.
    for layer in ["m1", "m2", "m3", "m4", "m5", "via1", "via2", "via3", "via4"] {
        assert!(!layers.iter().any(|l| l == layer), "{layer}: {layers:?}");
    }
}

#[test]
fn a_row_moves_whole() {
    let found = placed("sky130A", &row(&["X1", "X2"], &["X2"], &[])).expect("placed");
    let moved = found.moved(7, -5);
    for (a, b) in found.cells.iter().zip(&moved.cells) {
        assert_eq!(b.bbox, a.bbox.moved(7, -5));
        assert_eq!(b.transform, a.transform.moved(7, -5));
        assert_eq!(b.pins[0].shape.rect, a.pins[0].shape.rect.moved(7, -5));
        assert_eq!(b.open[0].shape.rect, a.open[0].shape.rect.moved(7, -5));
        assert_eq!(b.open[0].space, a.open[0].space);
    }
    assert_eq!(moved.shapes()[0].rect, found.shapes()[0].rect.moved(7, -5));
    // As the stacking reads it where no meet joins it: its shapes, its box,
    // and nothing joined.
    let stacked = found.stacked(&tech("sky130A"), &[]).expect("a box");
    assert_eq!(
        (&stacked.shapes, stacked.bbox, stacked.joins.is_empty()),
        (&found.shapes(), found.bbox().expect("a box"), true)
    );
}

#[test]
fn what_it_can_t_place_is_refused_after_its_source_and_its_code() {
    let opening = "cells.stk:3: instances('X1 X9', name='cells'): ";
    assert_eq!(
        placed("sky130A", &row(&["X1", "X9"], &[], &[])),
        Err(Error::Rows(format!(
            "{opening}X9 is no instance of the schematic"
        )))
    );
    // No cells of a module, cells of another PDK, cells drawn elsewhere and
    // a cell that places cells of a module that the request doesn't give.
    let modules = cell_modules();
    let instances = instances_of(&modules, "top");
    let refusal = |cells: BTreeMap<String, Library>, modules: &BTreeMap<String, Module>| {
        let children = Children {
            instances: &instances,
            cells: &cells,
            differing: &BTreeSet::new(),
            modules,
            subcells: &BTreeMap::new(),
            child_interfaces: None,
        };
        match drawn(
            &tech("sky130A"),
            LeastRows::default(),
            &children,
            &row(&["X3"], &[], &[]),
        ) {
            Err(Error::Rows(words)) => words,
            found => panic!("{found:?}"),
        }
    };
    let words = refusal(BTreeMap::new(), &modules);
    assert!(
        words.contains("no cells are given of X3's module, double"),
        "{words}"
    );
    let words = refusal(libraries("gf180mcuD"), &modules);
    assert!(
        words.contains("are drawn on 'gf180mcuD', not on sky130A"),
        "{words}"
    );
    let words = refusal(libraries("sky130A"), &BTreeMap::new());
    assert!(
        words.contains("its cell double places cells, but the request gives no module double"),
        "{words}"
    );
    let mut elsewhere = libraries("sky130A");
    let double = elsewhere.get_mut("double").expect("double's cells");
    double.cells[1].body = Some(cell::Body::from(
        cell_rust_proto::ledare::ExternalGds::default(),
    ));
    let words = refusal(elsewhere, &modules);
    assert!(
        words.contains("its cell unit is drawn elsewhere"),
        "{words}"
    );
}

/// A Library of one cell, `name`, drawing `shapes`, each a layer and its
/// rectangle, of net n, on `pdk`.
fn drawing(pdk: &str, name: &str, shapes: &[(&str, Rect)]) -> Library {
    use cell_rust_proto::ledare::{Cell, Geometry, Rect as RectMessage, Shape as ShapeMessage};
    let shapes = shapes
        .iter()
        .map(|(layer, rect)| ShapeMessage {
            layer: layer.to_string(),
            net: "n".to_string(),
            rect: buffa::MessageField::some(RectMessage {
                x0: rect.x0,
                y0: rect.y0,
                x1: rect.x1,
                y1: rect.y1,
                ..Default::default()
            }),
            ..Default::default()
        })
        .collect();
    Library {
        cells: vec![Cell {
            name: name.to_string(),
            body: Some(cell::Body::from(Geometry {
                shapes,
                ..Default::default()
            })),
            ..Default::default()
        }],
        top: name.to_string(),
        pdk: pdk.to_string(),
        ..Default::default()
    }
}

/// A Library of one cell, `arrayed`: m2 and m3 plates of net n, joined by
/// `columns` by `rows` via2 cuts, each `size` nm at a pitch of `size` and
/// `space`, 10 nm in from the plates' edges, on `pdk`.
fn arrayed(pdk: &str, columns: i64, rows: i64, size: i64, space: i64) -> Library {
    let across = |count: i64| 20 + count * size + (count - 1) * space;
    let (wide, tall) = (across(columns), across(rows));
    let mut shapes = vec![("m2", r(0, 0, wide, tall)), ("m3", r(0, 0, wide, tall))];
    for i in 0..columns {
        for j in 0..rows {
            let (x, y) = (10 + i * (size + space), 10 + j * (size + space));
            shapes.push(("via2", r(x, y, x + size, y + size)));
        }
    }
    drawing(pdk, "arrayed", &shapes)
}

/// Two cells, `left`'s top and then `right`'s, as instances A1 and A2 of
/// their tops, each joining its port n to the net n, placed side by side
/// on `tech`'s rules.
fn beside(tech: &Tech, left: Library, right: Library) -> Drawn {
    let instance = |name: &str, module: &str| Instance {
        name: name.to_string(),
        module: module.to_string(),
        connections: vec![circuit_rust_proto::ledare::Connection {
            port: "n".to_string(),
            net: "n".to_string(),
            ..Default::default()
        }],
        ..Default::default()
    };
    let instances: BTreeMap<String, Instance> =
        [instance("A1", &left.top), instance("A2", &right.top)]
            .into_iter()
            .map(|i| (i.name.clone(), i))
            .collect();
    let cells: BTreeMap<String, Library> = [left, right]
        .into_iter()
        .map(|l| (l.top.clone(), l))
        .collect();
    let children = Children {
        instances: &instances,
        cells: &cells,
        differing: &BTreeSet::new(),
        modules: &BTreeMap::new(),
        subcells: &BTreeMap::new(),
        child_interfaces: None,
    };
    drawn(
        tech,
        LeastRows::default(),
        &children,
        &row(&["A1", "A2"], &[], &[]),
    )
    .expect("placed")
}

/// The gap between the boxes of two cells of `columns` by `rows` via2
/// cuts each ([`arrayed`]), at gf180mcuD's arrays' space, placed side by
/// side on gf180mcuD.
fn arrayed_gap(columns: i64, rows: i64) -> i64 {
    let pdk = "gf180mcuD";
    let tech = tech(pdk);
    let via2 = via2(&tech);
    let cell = || arrayed(pdk, columns, rows, via2.size_nm, via2.array_space_nm);
    let found = beside(&tech, cell(), cell());
    found.cells[1].bbox.x0 - found.cells[0].bbox.x1
}

fn via2(tech: &Tech) -> Cut {
    tech.pdk()
        .layout
        .cuts
        .iter()
        .find(|c| c.name == "via2")
        .expect("via2")
        .clone()
}

#[test]
fn cells_keep_their_cuts_beyond_an_array_s_reach_where_an_array_can_form() {
    // Two cells of via2 cuts at gf180mcuD's arrays' space, 10 nm of metal
    // outside the cuts on the facing edges. As near as the seam lets them
    // stand, the metal the larger of its drawn and its wide space apart,
    // their cuts the arrays' space, whatever the cuts (`seams`), the decks
    // join the cuts that stand at most the arrays' reach apart into one
    // cluster, which is an array where it holds 4 by 4 cuts and spans
    // 1.82 um both ways (V2.2b): there the second cell's cuts stand past the
    // reach of the first's, by a grid step; where the cluster is too small,
    // at the ordinary space. Each expected gap is the descriptor's figures',
    // not the placement's helpers'.
    let tech = tech("gf180mcuD");
    let via2 = via2(&tech);
    assert!(via2.array_space_nm > via2.space_nm && via2.array_reach_nm > 0);
    let least = LeastRows::default();
    let metal = |layer: &str| {
        let wide = tech.layer(layer).expect("a metal").wide_space_nm;
        tech.drawn_space(layer, None, least)
            .expect("a space")
            .max(wide)
    };
    let ordinary = metal("m2").max(metal("m3")).max(via2.array_space_nm - 20);
    let held = via2.array_reach_nm + tech.grid() - 20;
    // The cuts at the ordinary gap join across the seam.
    assert!(ordinary + 20 <= via2.array_reach_nm && held > ordinary);
    for (columns, rows, expected, why) in [
        // 4 by 4 a side: an array each.
        (4, 4, held, "two arrays"),
        // 2 by 4 a side: 16 cuts, 4 by 4, across the seam.
        (2, 4, held, "an array across the seam"),
        // 2 by 3 a side: 12 cuts, 3 rows.
        (2, 3, ordinary, "12 cuts"),
        // 1 by 2 a side: 4 cuts.
        (1, 2, ordinary, "4 cuts"),
    ] {
        assert_eq!(arrayed_gap(columns, rows), expected, "{why}");
    }
    // Held, the cuts stand past the reach, and so at least the arrays'
    // space apart.
    assert!(held + 20 > via2.array_reach_nm && held + 20 >= via2.array_space_nm);
}

#[test]
fn an_array_across_the_seam_is_kept_its_reach_corner_to_corner_too() {
    let tech = tech("gf180mcuD");
    let via2 = via2(&tech);
    let pitch = via2.size_nm + via2.array_space_nm;
    let cut = |x0: i64, y0: i64| Shape::new("via2", r(x0, y0, x0 + 260, y0 + 260), "n");
    // A 4 by 4 array whose last column ends at x = 3 * pitch + 260, and its
    // top row at y = 3 * pitch + 260.
    let array: Vec<Shape> = (0..4)
        .flat_map(|i| (0..4).map(move |j| (i, j)))
        .map(|(i, j)| cut(i * pitch, j * pitch))
        .collect();
    let (right, top) = (3 * pitch + 260, 3 * pitch + 260);
    let keep = via2.array_reach_nm + tech.grid();
    // A cut facing its last column, 300 nm from it: joined, so held the
    // reach and a grid step, 105 nm further.
    assert_eq!(
        array_clearance(&tech, &array, &[cut(right + 300, 0)]),
        Ok(keep - 300)
    );
    // Corner to corner past its top right, at most the reach apart each way:
    // joined too.
    let reach = via2.array_reach_nm;
    assert_eq!(
        array_clearance(&tech, &array, &[cut(right + 300, top + reach)]),
        Ok(keep - 300)
    );
    // Past the reach: apart already.
    assert_eq!(
        array_clearance(&tech, &array, &[cut(right + 300, top + reach + 5)]),
        Ok(0)
    );
    // Two cuts a side, facing: no array, so nothing further.
    assert_eq!(
        array_clearance(
            &tech,
            &[cut(0, 0), cut(0, pitch)],
            &[cut(560, 0), cut(560, pitch)]
        ),
        Ok(0)
    );
    // Another cut layer's, and sky130A's, whose via2 has no array rule.
    let other: Vec<Shape> = array
        .iter()
        .map(|s| Shape::new("via1", s.rect, "n"))
        .collect();
    assert_eq!(array_clearance(&tech, &array, &other), Ok(0));
    let sky = crate::fixtures::tech("sky130A");
    assert_eq!(array_clearance(&sky, &array, &[cut(right + 300, 0)]), Ok(0));
}

#[test]
fn a_cell_moved_clear_of_one_layer_s_array_is_checked_again_on_every_layer() {
    // gf180mcuD's via1, via2 and via3: cuts 260 nm across and 260 apart, an
    // array's 360 apart, two joined into one cluster at most 400 nm apart,
    // an array of 16 cuts or more 1.82 um across both ways (V*.2b).
    let tech = tech("gf180mcuD");
    for name in ["via1", "via2", "via3"] {
        let cut = tech
            .pdk()
            .layout
            .cuts
            .iter()
            .find(|c| c.name == name)
            .expect("a cut");
        let figures = (
            cut.size_nm,
            cut.space_nm,
            cut.array_space_nm,
            cut.array_reach_nm,
        );
        assert_eq!(figures, (260, 260, 360, 400), "{name}");
        assert_eq!((cut.array_cuts, cut.array_extent_nm), (4, 1820), "{name}");
    }
    assert_eq!(tech.grid(), 5);
    let keep = 400 + 5;
    let at = |x0: i64, y0: i64| r(x0, y0, x0 + 260, y0 + 260);
    // The first cell, from x 0 to 2120: a 4 by 4 via3 array at the arrays'
    // pitch, its last column ending at 2120, and two columns of 4 via2 cuts
    // at the least pitch, the second ending at 2060.
    let mut first = Vec::new();
    for i in 0..4 {
        for j in 0..4 {
            first.push(("via3", at(620 * i, 620 * j)));
        }
    }
    for x0 in [1280, 1800] {
        for j in 0..4 {
            first.push(("via2", at(x0, 520 * j)));
        }
    }
    // The second, from its x 0: a column of 4 via2 cuts at its left edge,
    // which the seam holds the arrays' space, 360 nm, from the first's
    // (`seams`), the most that any two shapes ask at the ordinary place,
    // 300 nm right of the first cell's box; a via3 cut 90 nm in, there
    // 390 nm from the first's array; and above the column four end cuts
    // staggered 410 nm apart, the last ending 670 nm in, so that the via2
    // cluster of the first's two columns, this one and the end cuts spans
    // 1.81 um, too little for an array.
    let mut second = vec![("via3", at(90, 0))];
    for j in 0..4 {
        second.push(("via2", at(0, 520 * j)));
    }
    for (k, x0) in [0, 410, 0, 410].into_iter().enumerate() {
        let k = i64::try_from(k).expect("a few");
        second.push(("via2", at(x0, 2080 + 520 * k)));
    }
    let shapes = |of: &[(&str, Rect)], dx: i64| -> Vec<Shape> {
        of.iter()
            .map(|(layer, rect)| Shape::new(layer, rect.moved(dx, 0), "n"))
            .collect()
    };
    let (before, ordinary) = (shapes(&first, 0), 2120 + 300);
    let via2 = via2(&tech);
    let rects = |of: &[Shape], layer: &str| -> Vec<Rect> {
        of.iter()
            .filter(|s| s.layer == layer)
            .map(|s| s.rect)
            .collect()
    };
    // At the ordinary place, the via3 cluster across the seam is an array,
    // which asks the reach and a grid step, 15 nm more; the via2 one isn't.
    let there = shapes(&second, ordinary);
    assert!(!joins_into_an_array(
        &via2,
        &rects(&before, "via2"),
        &rects(&there, "via2")
    ));
    assert_eq!(array_clearance(&tech, &before, &there), Ok(keep - 390));
    // Moved so, the via2 cluster, joined still, spans 1.825 um, an array
    // whose cuts face 375 nm apart, within the reach: it asks 30 nm more,
    // which a single check at the ordinary place never asked.
    let there = shapes(&second, ordinary + keep - 390);
    assert!(joins_into_an_array(
        &via2,
        &rects(&before, "via2"),
        &rects(&there, "via2")
    ));
    assert_eq!(array_clearance(&tech, &before, &there), Ok(keep - 375));
    // So the placement checks every layer again where it moves the cell,
    // until none asks for more: the second cell's via2 column stands the
    // reach and a grid step from the first's, at 2060 + 405, at its left
    // edge, its box 345 nm from the first's, its via3 cut past the reach
    // too.
    assert_eq!(
        clear_of_arrays(&tech, &before, &shapes(&second, 2120), 300, false, true),
        Ok(300 + (keep - 390) + (keep - 375))
    );
    let found = beside(
        &tech,
        drawing("gf180mcuD", "first", &first),
        drawing("gf180mcuD", "second", &second),
    );
    // The row stands centred on its axis: the first cell from `ox`.
    let (left, right) = (found.cells[0].bbox, found.cells[1].bbox);
    let ox = left.x0;
    assert_eq!(left.x1 - ox, 2120);
    assert_eq!(right.x0 - left.x1, 2060 + keep - 2120);
    let placed = |layer: &str| -> Vec<Rect> {
        found
            .shapes()
            .iter()
            .filter(|s| s.layer == layer)
            .map(|s| s.rect)
            .collect()
    };
    let facing = |layer: &str, edge: i64| -> i64 {
        placed(layer)
            .iter()
            .filter(|c| c.x0 > left.x1)
            .map(|c| c.x0 - edge)
            .min()
            .expect("a cut of the second cell")
    };
    assert_eq!(facing("via2", ox + 2060), keep);
    assert_eq!(facing("via3", ox + 2120), keep + keep - 375);
    assert_eq!(
        array_clearance(&tech, &before, &shapes(&second, right.x0 - ox)),
        Ok(0)
    );
}

/// Of two cells placed side by side ([`beside`]), the gap on `layer`
/// between the first's shapes and the second's that face them: the least
/// from a shape of the second, right of the first's box, to the first's
/// right edge on the layer.
fn facing_gap(found: &Drawn, layer: &str) -> i64 {
    let edge = found.cells[0].bbox.x1;
    let on = |at: &dyn Fn(&Rect) -> bool| -> Vec<Rect> {
        found
            .shapes()
            .iter()
            .filter(|s| s.layer == layer && at(&s.rect))
            .map(|s| s.rect)
            .collect()
    };
    let first = on(&|r| r.x1 <= edge);
    let second = on(&|r| r.x0 > edge);
    let right = first
        .iter()
        .map(|r| r.x1)
        .max()
        .expect("a shape of the first");
    second
        .iter()
        .map(|r| r.x0 - right)
        .min()
        .expect("a shape of the second")
}

#[test]
fn a_cell_keeps_wide_metal_s_space_from_the_other_s_on_its_layer_at_the_seam() {
    // sky130A: a plate of m3 exactly 3 um square, which the sign-off deck
    // holds wide (m3.3d: 0.400 um from other metal3, magic_metal.drc), as
    // the descriptor does, beside a narrow pad of the other cell, on either
    // side: 0.400 um across the seam. The plate's object keeps 0.400 um as
    // its own too.
    let sky = tech("sky130A");
    let plate = |side: i64| drawing("sky130A", "plate", &[("m3", r(0, 0, side, 3000))]);
    let pad = || drawing("sky130A", "pad", &[("m3", r(0, 1350, 300, 1650))]);
    let found = beside(&sky, plate(3000), pad());
    assert_eq!(facing_gap(&found, "m3"), 400);
    assert_eq!(found.cells[0].open[0].space, 400);
    assert!(found.cells[1].open[0].space < 400);
    let found = beside(&sky, pad(), plate(3000));
    assert_eq!(facing_gap(&found, "m3"), 400);
    assert_eq!(found.cells[1].open[0].space, 400);
    // Two grid steps narrower, its object keeps the ordinary space, but
    // across a seam m3 keeps the wide space whatever its width.
    let found = beside(&sky, plate(2990), pad());
    let ordinary = sky
        .drawn_space("m3", None, LeastRows::default())
        .expect("m3's space");
    assert!(ordinary < 400);
    assert_eq!(found.cells[0].open[0].space, ordinary);
    assert_eq!(facing_gap(&found, "m3"), 400);
    // gf180mcuD: a 12 um MetalTop plate with a 1 um stub facing the other
    // cell's narrow pad, on either side. MT.2b holds the plate wide at its
    // stub (0.600 um, third_party/drc/gf180mcuD/sections/metal.drc), which `spacing`
    // sizes as narrow metal of its own width; so does the plate's own
    // object, of the stub's too.
    let gf = tech("gf180mcuD");
    let stubbed =
        |stub: Rect, plate: Rect| drawing("gf180mcuD", "stubbed", &[("m5", plate), ("m5", stub)]);
    // The pad's cell's box starts at y = 0 by a dot of m1, which no shape
    // of the other faces, so that the pad faces the stub.
    let pad = || {
        drawing(
            "gf180mcuD",
            "pad",
            &[("m1", r(0, 0, 230, 230)), ("m5", r(0, 5750, 500, 6250))],
        )
    };
    let right = stubbed(r(12000, 5500, 13000, 6500), r(0, 0, 12000, 12000));
    let found = beside(&gf, right, pad());
    assert_eq!(facing_gap(&found, "m5"), 600);
    let spaces: Vec<i64> = found.cells[0].open.iter().map(|o| o.space).collect();
    assert_eq!(spaces, [600, 600]);
    let left = stubbed(r(0, 5500, 1000, 6500), r(1000, 0, 13000, 12000));
    let found = beside(&gf, pad(), left);
    assert_eq!(facing_gap(&found, "m5"), 600);
}

#[test]
fn a_mim_capacitor_s_bottom_plate_keeps_its_space_from_a_strip_beside_it() {
    // A MIM capacitor's bottom plate metal split at the top plate's facing
    // edge: a strip touching it beyond the plate supplies the enclosure.
    // The decks measure the plate merged, strip and all, 1.2 um from other
    // metal of its layer (sky130A's capm.2b_a, sky130A_mr.drc; gf180mcuD's
    // MIMTM.1, mim_b.rb), where `spacing` held the capacitor's space only
    // from the shape that overlaps the top plate, 1.06 um and 0.6 um from
    // the strip. The strip's object keeps 1.2 um too.
    for (pdk, metal, top, enclosure, pad) in [
        ("sky130A", "m3", 2000, 140, 300),
        ("gf180mcuD", "m4", 5000, 600, 300),
    ] {
        let tech = tech(pdk);
        let e = enclosure;
        let capacitor = drawing(
            pdk,
            "capacitor",
            &[
                ("capm", r(0, 0, top, top)),
                (metal, r(-e, -e, top, top + e)),
                (metal, r(top, -e, top + e, top + e)),
            ],
        );
        let other = drawing(pdk, "pad", &[(metal, r(0, 0, pad, pad))]);
        let found = beside(&tech, capacitor, other);
        assert_eq!(facing_gap(&found, metal), 1200, "{pdk}");
        let strip: Vec<i64> = found.cells[0]
            .open
            .iter()
            .filter(|o| o.shape.layer == metal)
            .map(|o| o.space)
            .collect();
        assert_eq!(strip, [1200, 1200], "{pdk}");
    }
}

#[test]
fn a_poly_contact_keeps_its_space_from_the_other_cell_s_p_implant() {
    // sky130A: a contact on poly 100 nm inside its cell's NPC edge, the
    // other cell's p+ implant reaching the seam and its tap set back
    // 400 nm, past poly.6's reach: the contact to tap rule holds, and
    // licon.9 asks 110 nm from the poly contact to the implant itself
    // (third_party/drc/sky130A/sections/contacts.drc), which `spacing` doesn't hold.
    let sky = tech("sky130A");
    let contact = drawing(
        "sky130A",
        "contact",
        &[
            ("poly", r(0, 0, 950, 1000)),
            ("contact", r(700, 415, 870, 585)),
            ("npc", r(0, 0, 970, 1000)),
        ],
    );
    let implant = drawing(
        "sky130A",
        "implant",
        &[
            ("pplus", r(0, 0, 800, 1000)),
            ("tap", r(400, 300, 800, 700)),
        ],
    );
    let found = beside(&sky, contact, implant);
    let at = |layer: &str, cell: usize| -> Rect {
        let bbox = found.cells[cell].bbox;
        found
            .shapes()
            .iter()
            .find(|s| s.layer == layer && bbox.contains(&s.rect))
            .expect("a shape")
            .rect
    };
    assert_eq!(at("pplus", 1).x0 - at("contact", 0).x1, 110);
    assert!(at("tap", 1).x0 - at("poly", 0).x1 >= 300);
}

/// Of two cells placed side by side ([`beside`]), the gap from the first's
/// shapes on `layer` to the second's on `other`: the least from a shape of
/// the second, from the first's box's edge on, to the right edge of the
/// first's, 0 where they touch.
fn gap_between(found: &Drawn, layer: &str, other: &str) -> i64 {
    let edge = found.cells[0].bbox.x1;
    let right = found
        .shapes()
        .iter()
        .filter(|s| s.layer == layer && s.rect.x1 <= edge)
        .map(|s| s.rect.x1)
        .max()
        .expect("a shape of the first");
    found
        .shapes()
        .iter()
        .filter(|s| s.layer == other && s.rect.x0 >= edge)
        .map(|s| s.rect.x0 - right)
        .min()
        .expect("a shape of the second")
}

#[test]
fn resistor_markers_stand_20_um_apart_on_gf180mcu() {
    // PRES.9b, LRES.9b and HRES.12b ask 20 um from a large RES_MK to any
    // other (pres.rb, lres.rb, hres.rb), which the pinned deck reads by
    // area and edge length alone: across a seam every RES_MK keeps it,
    // a small one too.
    let gf = tech("gf180mcuD");
    let marker = |name: &str| drawing("gf180mcuD", name, &[("res_mk", r(0, 0, 1000, 1000))]);
    let found = beside(&gf, marker("a"), marker("b"));
    assert_eq!(gap_between(&found, "res_mk", "res_mk"), 20000);
}

#[test]
fn a_p_implant_keeps_0_43_um_from_the_other_cell_s_n_well() {
    // gf180mcuD's PP.5d II: a P+ implant within 0.43 um of an n-well must
    // extend 0.16 um past its COMP (third_party/drc/gf180mcuD/sections/implants.drc).
    // A P+ tap whose implant extends 155 nm past it passes alone; beside
    // another cell's n-well 0.43 um from the tap, as DF.16 asks, its edge
    // would stand 275 nm from the well, and need 0.16 um. The implant keeps
    // 0.43 um from the well across the seam.
    let gf = tech("gf180mcuD");
    let tap = drawing(
        "gf180mcuD",
        "tap",
        &[
            ("tap", r(0, 0, 1000, 1000)),
            ("pplus", r(-155, -155, 1155, 1155)),
        ],
    );
    let well = drawing("gf180mcuD", "well", &[("nwell", r(0, 0, 2000, 2000))]);
    let found = beside(&gf, tap, well);
    assert_eq!(gap_between(&found, "pplus", "nwell"), 430);
    assert_eq!(gap_between(&found, "tap", "nwell"), 430 + 155);
}

#[test]
fn a_marker_keeps_the_other_cell_s_shapes_unmarked() {
    // sky130A's poly.res makes resistor poly of all the poly that it
    // touches (resistors.drc), held 0.48 um from other poly (poly.9): a
    // cell's poly.res reaching past its own poly to its box's edge would
    // touch the next cell's poly there, which then were resistor poly
    // 0.48 um too near the first's. The marker keeps 0.48 um from the next
    // cell's poly; so does gf180mcuD's RES_MK, 0.6 um (PRES.4, LRES.4),
    // and its SAB.
    let sky = tech("sky130A");
    let resistor = drawing(
        "sky130A",
        "resistor",
        &[
            ("poly", r(0, 0, 350, 2000)),
            ("polyres", r(0, 500, 1000, 1500)),
        ],
    );
    let poly = drawing("sky130A", "poly", &[("poly", r(0, 0, 350, 1000))]);
    let found = beside(&sky, resistor, poly);
    assert_eq!(gap_between(&found, "polyres", "poly"), 480);
    let gf = tech("gf180mcuD");
    let marker = drawing("gf180mcuD", "marker", &[("res_mk", r(0, 0, 1000, 1000))]);
    let poly = drawing("gf180mcuD", "poly", &[("poly", r(0, 0, 500, 500))]);
    let found = beside(&gf, marker, poly);
    assert_eq!(gap_between(&found, "res_mk", "poly"), 600);
    // And SAB, which makes resistor poly of the implanted poly that it
    // touches (pres.rb, lres.rb): 0.6 um from the next cell's poly.
    let block = drawing("gf180mcuD", "block", &[("sab", r(0, 0, 1000, 1000))]);
    let poly = drawing("gf180mcuD", "poly", &[("poly", r(0, 0, 500, 500))]);
    let found = beside(&gf, block, poly);
    assert_eq!(gap_between(&found, "sab", "poly"), 600);
}

#[test]
fn a_cell_s_shapes_on_the_routing_s_metals_keep_their_own_space() {
    // wide's m3 plate is 4 um wide, which sky130A's wide-metal rule holds
    // 400 nm from other m3, where its narrow m3 keeps 300; its via3, between
    // m3 and m4, is an object too, and so not among the layers that the
    // row's bound stands for.
    let sky = tech("sky130A");
    let found = placed("sky130A", &row(&["X4"], &[], &[])).expect("placed");
    let cell = &found.cells[0];
    let open: Vec<(&str, &str, i64)> = cell
        .open
        .iter()
        .map(|o| (o.shape.layer.as_str(), o.shape.net.as_str(), o.space))
        .collect();
    let m3 = sky.layer("m3").expect("m3");
    let m4 = sky.layer("m4").expect("m4");
    let via3 = sky
        .pdk()
        .layout
        .cuts
        .iter()
        .find(|c| c.name == "via3")
        .expect("via3");
    assert!(4000 >= m3.wide_width_nm && m3.wide_space_nm > m3.min_space_nm);
    assert_eq!(
        open,
        [
            ("m3", "out", m3.wide_space_nm),
            ("via3", "out", via3.space_nm),
            ("m4", "out", m4.min_space_nm),
            ("m2", "in", sky.layer("m2").expect("m2").min_space_nm),
            ("m3", "in", m3.min_space_nm),
        ]
    );
    let layers = bound_layers(&sky);
    assert!(!layers.iter().any(|l| l == "via3"), "{layers:?}");
    // Not mcon, which joins li to m1.
    let objects = object_layers(&sky);
    assert!(objects.contains("via3") && !objects.contains("mcon"));
}

#[test]
fn a_cells_metal_keeps_its_own_space_as_an_object() {
    // wide's cell on sky130A: its bound keeps no space on the routing's
    // metals, and each of its shapes there is an object with the space that it asks of other metal
    // of its layer by its piece (`stacking::own_spaces`): its m2 pad of
    // `a`, 600 by 200 nm, narrow, m2's drawn space, 140 nm; its m3 plate, 4
    // um wide, m3's wide metal's 400 nm; turned a half, the same.
    let sky = tech("sky130A");
    let m2 = sky.layer("m2").expect("m2");
    let m3 = sky.layer("m3").expect("m3");
    let modules = cell_modules();
    let instances = instances_of(&modules, "top");
    let cells = libraries("sky130A");
    let place = |cells: &BTreeMap<String, Library>, turned: &[(&str, i64)]| {
        let children = Children {
            instances: &instances,
            cells,
            differing: &BTreeSet::new(),
            modules: &modules,
            subcells: &BTreeMap::new(),
            child_interfaces: None,
        };
        drawn(
            &sky,
            LeastRows::default(),
            &children,
            &row(&["X4"], &[], turned),
        )
        .expect("placed")
    };
    let spaces = |found: &Drawn| -> Vec<(String, i64)> {
        found.cells[0]
            .open
            .iter()
            .filter(|o| o.shape.layer == "m2" || o.shape.layer == "m3")
            .map(|o| (o.shape.layer.clone(), o.space))
            .collect()
    };
    let expected: Vec<(String, i64)> = vec![
        ("m3".into(), m3.wide_space_nm),
        ("m2".into(), m2.min_space_nm),
        ("m3".into(), m3.min_space_nm),
    ];
    for turned in [&[][..], &[("X4", 180)][..]] {
        let found = place(&cells, turned);
        assert!(found.bound_spaces.is_empty(), "{:?}", found.bound_spaces);
        assert_eq!(spaces(&found), expected, "{turned:?}");
    }
}

#[test]
fn a_stub_of_a_wide_plate_keeps_the_plates_space_as_an_object() {
    // On gf180mcuD, wide's cell drawn again, filling every layer: an m5
    // plate 12 um square, inset 1 um from the cell's edges, which two m1
    // strips along its bottom and top set, and a 1 um stub of the plate
    // reaching its left edge. The bound keeps no space on a metal, as the
    // row reads every cell's own shapes on the routing's metals, each an
    // object of its own: the stub, 1 um wide, of the plate's piece of
    // metal, which is wide, asks MT.2b's space for wide metal, 600 nm
    // (`stacking::own_spaces`), as the decks hold the stub of a wide plate
    // wide, of every net, its own too (`stacking::own_net_spaces`); the m1
    // strips, 100 nm wide, ask m1's drawn space, 255 nm, of other nets, and
    // its least space, 230, of their own, as the decks check two shapes of
    // one net at the least (M1.2a) and Ledare's relaxed space is two nets'.
    use cell_rust_proto::ledare::{Rect as Box_, Shape as Drawn_};
    let gf = tech("gf180mcuD");
    let m1 = gf.layer("m1").expect("m1");
    let m5 = gf.layer("m5").expect("m5");
    let modules = cell_modules();
    let instances = instances_of(&modules, "top");
    let shape = |layer: &str, r: (i64, i64, i64, i64)| Drawn_ {
        layer: layer.into(),
        net: "y".into(),
        rect: buffa::MessageField::some(Box_ {
            x0: r.0,
            y0: r.1,
            x1: r.2,
            y1: r.3,
            ..Default::default()
        }),
        ..Default::default()
    };
    let drawn_with = |plate: (i64, i64, i64, i64), stub: bool| {
        let mut cells = libraries("gf180mcuD");
        let wide = cells.get_mut("wide").expect("wide");
        let Some(cell::Body::Geometry(geometry)) = &mut wide.cells[0].body else {
            panic!("wide's geometry");
        };
        geometry.shapes = vec![
            shape("m1", (0, 0, 14000, 100)),
            shape("m1", (0, 13900, 14000, 14000)),
            shape("m5", plate),
        ];
        if stub {
            geometry.shapes.push(shape("m5", (0, 6000, 1000, 7000)));
        }
        let children = Children {
            instances: &instances,
            cells: &cells,
            differing: &BTreeSet::new(),
            modules: &modules,
            subcells: &BTreeMap::new(),
            child_interfaces: None,
        };
        drawn(
            &gf,
            LeastRows::default(),
            &children,
            &row(&["X4"], &[], &[]),
        )
        .expect("placed")
    };
    let least = LeastRows::default();
    assert_eq!((m1.wide_space_nm, m1.min_space_nm), (300, 230));
    let m1_drawn = gf
        .drawn_space("m1", None, LeastRows::default())
        .expect("m1's");
    assert_eq!(m1_drawn, 255);
    assert_eq!(
        (
            m5.wide_space_nm,
            m5.min_space_nm,
            gf.drawn_space("m5", None, least).expect("m5's")
        ),
        (600, 460, 510)
    );
    let plate = (1000, 1000, 13000, 13000);
    let found = drawn_with(plate, true);
    assert!(found.bound_spaces.is_empty(), "{:?}", found.bound_spaces);
    let open: Vec<(&str, i64, i64)> = found.cells[0]
        .open
        .iter()
        .map(|o| (o.shape.layer.as_str(), o.space, o.net_space))
        .collect();
    assert_eq!(
        open,
        [
            ("m1", m1_drawn, m1.min_space_nm),
            ("m1", m1_drawn, m1.min_space_nm),
            ("m5", m5.wide_space_nm, m5.wide_space_nm),
            ("m5", m5.wide_space_nm, m5.wide_space_nm),
        ]
    );
}

/// The mirror image of `rect` about x = 0.
fn reflected(rect: &Rect) -> Rect {
    r(-rect.x1, rect.y0, -rect.x0, rect.y1)
}

/// The DAC's arrays, "XP | XN", mirrored and turned as given.
fn arrays(mirrored: &[&str], turned: &[(&str, i64)]) -> Instances {
    named("arrays", &["XP"], Some(&["XN"]), mirrored, turned)
}

/// The DAC's comparator, "XC", alone.
fn comparator() -> Instances {
    named("comparator", &["XC"], None, &[], &[])
}

#[test]
fn a_mirrored_row_s_halves_are_mirror_images_as_near_the_axis_as_the_rules_allow() {
    for pdk in PDKS {
        let tech = tech(pdk);
        for (mirrored, turned) in [
            (vec!["XP"], vec![]),
            (vec!["XN"], vec![]),
            (vec!["XP"], vec![("XP", 270), ("XN", 90)]),
            (vec!["XN"], vec![("XP", 180), ("XN", 180)]),
        ] {
            let what = format!("{pdk} {mirrored:?} {turned:?}");
            let found = placed_in(pdk, "dac", &arrays(&mirrored, &turned)).expect("placed");
            let [xp, xn] = found.cells.as_slice() else {
                panic!("two cells");
            };
            assert_eq!((xp.instance.as_str(), xn.instance.as_str()), ("XP", "XN"));
            // Each the other's mirror image: its box, its shapes and its
            // pins, in its cell's order.
            assert_eq!(xp.bbox, reflected(&xn.bbox), "{what}");
            let image = |shapes: &[Shape]| -> Vec<(String, Rect)> {
                shapes
                    .iter()
                    .map(|s| (s.layer.clone(), reflected(&s.rect)))
                    .collect()
            };
            let own = |shapes: &[Shape]| -> Vec<(String, Rect)> {
                shapes.iter().map(|s| (s.layer.clone(), s.rect)).collect()
            };
            assert_eq!(own(&xp.shapes), image(&xn.shapes), "{what}");
            let pins = |cell: &Placed| -> Vec<Shape> {
                cell.pins.iter().map(|p| p.shape.clone()).collect()
            };
            assert_eq!(own(&pins(xp)), image(&pins(xn)), "{what}");
            // The right half at or right of the axis, on the grid, as near
            // it as the rules between a cell and its image allow, the seam's
            // spaces among them (`seams`).
            assert!(xn.bbox.x0 >= 0, "{what}");
            assert_eq!(xn.transform.x.rem_euclid(tech.grid()), 0, "{what}");
            let need = |left: &[Shape], right: &[Shape]| {
                let least = LeastRows::default();
                spacing::clearance(&tech, &spacing_shapes(left), &spacing_shapes(right), least)
                    .expect("a clearance")
                    .max(seams::clearance(&tech, least, left, right).expect("a clearance"))
            };
            assert_eq!(need(&xp.shapes, &xn.shapes), 0, "{what}");
            let nearer = |cell: &Placed, dx: i64| -> Vec<Shape> {
                cell.shapes.iter().map(|s| moved(s, dx, 0)).collect()
            };
            assert!(
                need(&nearer(xp, tech.grid()), &nearer(xn, -tech.grid())) > 0,
                "{what}"
            );
        }
    }
}

#[test]
fn halves_that_can_t_be_mirror_images_are_refused_after_the_row_s_code() {
    for (mirrored, turned, words) in [
        (
            vec![],
            vec![],
            "XP and XN stand at mirrored places, but neither is mirrored: one of the two is \
             (mirrored), so that each is the other's mirror image",
        ),
        (vec!["XP", "XN"], vec![], "but both are mirrored"),
        (
            vec!["XP"],
            vec![("XP", 90), ("XN", 90)],
            "but XP is turned by 90 degrees and XN by 90: a mirror image turns the other way, \
             so XP turns by 270",
        ),
    ] {
        let Err(Error::Rows(found)) = placed_in("sky130A", "dac", &arrays(&mirrored, &turned))
        else {
            panic!("{mirrored:?} {turned:?} is refused");
        };
        assert!(
            found.starts_with("cells.stk:3: instances('XP | XN', name='arrays'"),
            "{found}"
        );
        assert!(found.contains(words), "{found}");
    }
    let Err(Error::Rows(found)) = placed(
        "sky130A",
        &named("cells", &["X1"], Some(&["X3"]), &["X1"], &[]),
    ) else {
        panic!("two cells of different blocks at mirrored places are refused");
    };
    assert!(
        found.contains(
            "X1 and X3 stand at mirrored places, but their cells differ, unit and double"
        ),
        "{found}"
    );
}

#[test]
fn a_lone_cell_with_an_axis_of_its_own_stands_on_it_unless_turned_a_quarter() {
    for pdk in PDKS {
        for (mirrored, turn) in [(false, 0), (true, 0), (false, 180), (true, 180)] {
            let mirror: &[&str] = if mirrored { &["XC"] } else { &[] };
            let turned: Vec<(&str, i64)> = if turn == 0 {
                vec![]
            } else {
                vec![("XC", turn)]
            };
            let found = placed_in(pdk, "dac", &row(&["XC"], mirror, &turned)).expect("placed");
            let cell = &found.cells[0];
            // Its x = 0, its axis, on the row's, and not its box's middle:
            // the box from -1500 to 2000, or its mirror image.
            assert_eq!(cell.transform.x, 0, "{pdk} {mirrored} {turn}");
            let across = if mirrored != (turn == 180) {
                (-2000, 1500)
            } else {
                (-1500, 2000)
            };
            assert_eq!(
                (cell.bbox.x0, cell.bbox.x1),
                across,
                "{pdk} {mirrored} {turn}"
            );
            assert_eq!(cell.bbox.y0, 0, "{pdk} {mirrored} {turn}");
        }
        // Turned a quarter, its axis lies across: it is centred, as a cell
        // of no pairs is (unit, a_cell_s_pins_stand_on_the_layout_s_nets...).
        for turn in [90, 270] {
            let found = placed_in(pdk, "dac", &row(&["XC"], &[], &[("XC", turn)])).expect("placed");
            let bbox = found.bbox().expect("a box");
            assert!(
                (bbox.x0 + bbox.x1).abs() < 2 * tech(pdk).grid(),
                "{pdk} {turn} {bbox}"
            );
        }
    }
    // Where the request gives no module of it, its pairs can't be read.
    let mut modules = cell_modules();
    let instances = instances_of(&modules, "dac");
    modules.remove("latch");
    let cells = libraries("sky130A");
    let children = Children {
        differing: &BTreeSet::new(),
        instances: &instances,
        cells: &cells,
        modules: &modules,
        subcells: &BTreeMap::new(),
        child_interfaces: None,
    };
    assert_eq!(
        drawn(
            &tech("sky130A"),
            LeastRows::default(),
            &children,
            &row(&["XC"], &[], &[])
        ),
        Err(Error::Rows(
            "cells.stk:3: instances('XC', name='cells'): the request gives no module latch, \
             whose pairs say whether XC's cell has an axis of its own"
                .to_string()
        ))
    );
}

/// A set of a meet's pins.
fn pins(row: &str, half: Half, net: &str) -> Pins {
    Pins {
        row: row.to_string(),
        half,
        net: net.to_string(),
        filter: None,
    }
}

/// A meet written at the diagram's line 9.
fn meet(a: Pins, b: Pins) -> Meet {
    Meet {
        a,
        b,
        source: Some("cells.stk:9".to_string()),
    }
}

/// The DAC's meets: each array's top under the comparator's input of its
/// net.
fn dac_meets() -> Vec<Meet> {
    vec![
        meet(
            pins("comparator", Half::Whole, "topp"),
            pins("arrays", Half::Left, "topp"),
        ),
        meet(
            pins("comparator", Half::Whole, "topn"),
            pins("arrays", Half::Right, "topn"),
        ),
    ]
}

/// The rows of `declared` placed on `pdk` of `cells`, each as `drawn`
/// places it, and then by `meets`.
fn met_rows(
    pdk: &str,
    cells: &BTreeMap<String, Library>,
    declared: &[Instances],
    meets: &[Meet],
) -> Result<(Vec<Drawn>, Vec<Pairs>)> {
    across_rows(pdk, cells, declared, meets, &[])
}

/// The rows of `declared` placed on `pdk` of `cells`, each as `drawn`
/// places it, and then by `meets` and `line_ups`.
fn across_rows(
    pdk: &str,
    cells: &BTreeMap<String, Library>,
    declared: &[Instances],
    meets: &[Meet],
    line_ups: &[LineUp],
) -> Result<(Vec<Drawn>, Vec<Pairs>)> {
    let modules = cell_modules();
    let instances = instances_of(&modules, "dac");
    let children = Children {
        differing: &BTreeSet::new(),
        instances: &instances,
        cells,
        modules: &modules,
        subcells: &BTreeMap::new(),
        child_interfaces: None,
    };
    placed_across(pdk, &children, declared, meets, line_ups)
}

/// The rows of `declared` placed on `pdk` of `children`, each as `drawn`
/// places it, and then by `meets` and `line_ups`.
fn placed_across(
    pdk: &str,
    children: &Children<'_>,
    declared: &[Instances],
    meets: &[Meet],
    line_ups: &[LineUp],
) -> Result<(Vec<Drawn>, Vec<Pairs>)> {
    let tech = tech(pdk);
    let mut rows = Vec::new();
    for row in declared {
        rows.push(Named {
            name: row.name.str().expect("a name").to_string(),
            declared: row,
            drawn: drawn(&tech, LeastRows::default(), children, row)?,
        });
    }
    let pairs = met(&tech, LeastRows::default(), &mut rows, meets, line_ups)?;
    Ok((rows.into_iter().map(|r| r.drawn).collect(), pairs))
}

/// The pin of `port` of `cell`.
fn pin_of<'a>(cell: &'a Placed, port: &str) -> &'a Pin {
    cell.pins.iter().find(|p| p.port == port).expect("a pin")
}

#[test]
fn a_meet_moves_its_row_s_half_and_its_image_so_that_its_pins_stand_at_the_others() {
    for pdk in PDKS {
        let declared = [comparator(), arrays(&["XP"], &[])];
        let all = dac_meets();
        for meets in [&all[..], &all[..1], &all[1..]] {
            let what = format!("{pdk} {} meets", meets.len());
            let (alone, _) = met_rows(pdk, &libraries(pdk), &declared, &[]).expect("placed");
            let (rows, pairs) = met_rows(pdk, &libraries(pdk), &declared, meets).expect("met");
            // The comparator stands where it stood, on its axis.
            assert_eq!(rows[0], alone[0], "{what}");
            assert_eq!(rows[0].cells[0].transform.x, 0, "{what}");
            // The arrays mirror images still, each's top's middle under the
            // comparator's input of its net.
            let [xp, xn] = rows[1].cells.as_slice() else {
                panic!("two cells");
            };
            assert_eq!(xp.bbox, reflected(&xn.bbox), "{what}");
            let middle = |r: Rect| r.x0 + r.x1;
            let latch = &rows[0].cells[0];
            assert_eq!(
                middle(pin_of(xp, "top").shape.rect),
                middle(pin_of(latch, "inp").shape.rect),
                "{what}"
            );
            assert_eq!(
                middle(pin_of(xn, "top").shape.rect),
                middle(pin_of(latch, "inn").shape.rect),
                "{what}"
            );
            // Each meet's pair, the comparator's pin and the array's.
            for (meet, found) in meets.iter().zip(&pairs) {
                let [(a, b)] = found.as_slice() else {
                    panic!("a pair of pins");
                };
                assert_eq!(rows[0].pin(*a).shape.net, meet.a.net, "{what}");
                assert_eq!(rows[1].pin(*b).shape.net, meet.b.net, "{what}");
            }
        }
        // The metal of the pins that a meet joins, each pin's conductor on
        // its layer: the comparator's inp column, which its pin's window
        // holds at its foot, and XP's top column, whole; as the stacking
        // reads the rows, those shapes joined, every other shape whole and
        // not.
        let (rows, pairs) = met_rows(pdk, &libraries(pdk), &declared, &all).expect("met");
        let tech = tech(pdk);
        let least = LeastRows::default();
        let (a, b) = pairs[0][0];
        let ours = rows[0].parts(&tech, least, &[(0, vec![a])]).expect("parts");
        let theirs = rows[1].parts(&tech, least, &[(0, vec![b])]).expect("parts");
        let rects = |parts: &[Part]| parts.iter().map(|p| p.shape.rect).collect::<Vec<_>>();
        let column = |row: &Drawn, at: PinAt| {
            let pin = &row.pin(at).shape;
            row.cells[at.cell]
                .shapes
                .iter()
                .filter(|s| s.layer == pin.layer && s.net == pin.net && s.rect.overlaps(&pin.rect))
                .map(|s| s.rect)
                .collect::<Vec<_>>()
        };
        assert_eq!(rects(&ours), column(&rows[0], a), "{pdk}");
        assert_eq!(rects(&theirs), column(&rows[1], b), "{pdk}");
        assert!(
            rects(&theirs)[0].height() > rows[1].pin(b).shape.rect.height(),
            "{pdk}"
        );
        let stacked = rows[1].stacked(&tech, &[(0, vec![b])]).expect("stacked");
        let joined: Vec<Rect> = stacked
            .joins
            .keys()
            .map(|&k| stacked.shapes[k].rect)
            .collect();
        assert_eq!(joined, column(&rows[1], b), "{pdk}");
        assert_eq!(stacked.shapes, rows[1].shapes(), "{pdk}");
    }
}

/// A Library of `cells` with the shape and the pin of `net` of its cell
/// `name` on `layer` and from `x0` to `x1`, each where given.
fn redrawn(
    cells: &mut BTreeMap<String, Library>,
    name: &str,
    net: &str,
    layer: Option<&str>,
    across: Option<(i64, i64)>,
) {
    let library = cells.get_mut(name).expect("its Library");
    let Some(cell::Body::Geometry(geometry)) = &mut library.cells[0].body else {
        panic!("its geometry");
    };
    for s in geometry.shapes.iter_mut().filter(|s| s.net == net) {
        if let Some(layer) = layer {
            s.layer = layer.to_string();
        }
        if let Some((x0, x1)) = across {
            let rect = s.rect.get_or_insert_default();
            (rect.x0, rect.x1) = (x0, x1);
        }
    }
    for p in geometry.pins.iter_mut().filter(|p| p.net == net) {
        if let Some(layer) = layer {
            p.layer = layer.to_string();
        }
        if let Some((x0, x1)) = across {
            let rect = p.rect.get_or_insert_default();
            (rect.x0, rect.x1) = (x0, x1);
        }
    }
}

#[test]
fn a_meet_that_can_t_be_met_is_refused_after_its_source_and_its_code() {
    let pdk = "sky130A";
    let declared = [comparator(), arrays(&["XP"], &[])];
    let refusal = |cells: &BTreeMap<String, Library>, meets: &[Meet]| -> String {
        match met_rows(pdk, cells, &declared, meets) {
            Err(Error::Rows(words)) => words,
            found => panic!("{found:?}"),
        }
    };
    let opening = "cells.stk:9: meet(contact_set(comparator, net(\"topp\")), \
                   contact_set(left(arrays), net(\"topp\"))): ";
    let [left, right] = dac_meets().try_into().expect("two meets");
    let on = |a: Pins, b: Pins| meet(a, b);
    for (meets, words) in [
        (
            vec![on(pins("nowhere", Half::Whole, "topp"), left.b.clone())],
            "'nowhere' is no row of cells of the frame: a meet joins cells' pins",
        ),
        (
            vec![on(left.b.clone(), right.b.clone())],
            "it joins row arrays to itself",
        ),
        (
            vec![on(left.b.clone(), pins("comparator", Half::Left, "topp"))],
            "row comparator has no axis, and so no halves",
        ),
        (
            vec![on(left.a.clone(), pins("arrays", Half::Whole, "topp"))],
            "it would move mirrored row arrays whole, off the axis",
        ),
        (
            vec![
                on(left.b.clone(), pins("comparator", Half::Whole, "topp")),
                right.clone(),
            ],
            "the meets place rows arrays, comparator each by another",
        ),
        (
            vec![on(
                pins("comparator", Half::Whole, "vdd"),
                pins("arrays", Half::Left, "vdd"),
            )],
            "there are no pins of vdd in the left half of row arrays",
        ),
        (
            vec![on(
                pins("arrays", Half::Whole, "vss"),
                pins("comparator", Half::Whole, "vss"),
            )],
            "the pins of vss in row arrays are 2 and the pins of vss in row comparator 1",
        ),
        (
            vec![
                left.clone(),
                on(
                    pins("comparator", Half::Whole, "vss"),
                    pins("arrays", Half::Left, "vss"),
                ),
            ],
            "it moves the pins of vss in the left half of row arrays by",
        ),
        (
            vec![
                left.clone(),
                on(
                    pins("comparator", Half::Whole, "topp"),
                    pins("arrays", Half::Right, "topn"),
                ),
            ],
            "it joins pins of topp to pins of topn, which touching would short: a meet joins \
             one net's pins",
        ),
        (
            vec![on(left.b.clone(), pins("comparator", Half::Whole, "topp"))],
            "it would move XC, which stands with its own axis on the frame's,",
        ),
    ] {
        let found = refusal(&libraries(pdk), &meets);
        assert!(found.starts_with("cells.stk:9: meet("), "{found}");
        assert!(found.contains(words), "{words}: {found}");
    }
    // The two meets of a mirrored row's halves that move them other than as
    // mirror images: the comparator's inputs no mirror images.
    let mut cells = libraries(pdk);
    redrawn(&mut cells, "latch", "inn", None, Some((500, 800)));
    let found = refusal(&cells, &dac_meets());
    assert!(
        found.starts_with("cells.stk:9: meet(contact_set(comparator, net(\"topn\"))"),
        "{found}"
    );
    assert!(
        found.contains("it moves the right half of mirrored row arrays by"),
        "{found}"
    );
    // Pins on two layers, which touching doesn't join.
    let mut cells = libraries(pdk);
    redrawn(&mut cells, "half", "top", Some("m2"), None);
    assert_eq!(
        refusal(&cells, std::slice::from_ref(&left)),
        format!(
            "{opening}XC's pin of topp is on m3 and XP's on m2: pins join by touching on one \
             layer"
        )
    );
    // Middles an odd number of grid steps apart.
    let mut cells = libraries(pdk);
    redrawn(&mut cells, "latch", "inp", None, Some((-700, -395)));
    assert!(
        refusal(&cells, std::slice::from_ref(&left))
            .contains("stand an odd number of sky130A's 5 nm grid steps apart"),
    );
    // Halves moved across each other, and a grid step nearer each than the
    // rules allow.
    let mut cells = libraries(pdk);
    redrawn(&mut cells, "latch", "inp", None, Some((-300, 0)));
    redrawn(&mut cells, "latch", "inn", None, Some((0, 300)));
    let found = refusal(&cells, &dac_meets());
    assert!(found.starts_with(opening), "{found}");
    assert!(
        found.contains("towards the axis each, their boxes"),
        "{found}"
    );
    let (alone, _) = met_rows(pdk, &libraries(pdk), &declared, &[]).expect("placed");
    let x0 = alone[1].cells[1].bbox.x0;
    let mut cells = libraries(pdk);
    redrawn(
        &mut cells,
        "latch",
        "inp",
        None,
        Some((-x0 - 495, -x0 - 195)),
    );
    redrawn(&mut cells, "latch", "inn", None, Some((x0 + 195, x0 + 495)));
    let found = refusal(&cells, &dac_meets());
    assert!(found.starts_with(opening), "{found}");
    assert!(
        found.contains(
            "it moves the halves of mirrored row arrays 5 nm towards the axis each, 10 nm nearer \
             each other than the rules between their shapes allow"
        ),
        "{found}"
    );
}

#[test]
fn a_mirrored_row_keeps_cuts_clear_of_an_array_that_only_its_finished_halves_make() {
    // Four gf180mcuD cells of 1 by 4 via2 cuts, two a half: placed one by
    // one against those before them and their own images, each pair would
    // see 8 or 12 cuts, and the finished row would make a 4 by 4 array whose
    // seams stand under the arrays' space. Placed, no seam of the row joins
    // cuts into an array, the halves still mirror images.
    let pdk = "gf180mcuD";
    let tech = tech(pdk);
    let via2 = via2(&tech);
    let instance = |name: &str| Instance {
        name: name.to_string(),
        module: "arrayed".to_string(),
        connections: vec![circuit_rust_proto::ledare::Connection {
            port: "n".to_string(),
            net: "n".to_string(),
            ..Default::default()
        }],
        ..Default::default()
    };
    let instances: BTreeMap<String, Instance> = ["A1", "A2", "A3", "A4"]
        .into_iter()
        .map(|n| (n.to_string(), instance(n)))
        .collect();
    let cells: BTreeMap<String, Library> = [(
        "arrayed".to_string(),
        arrayed(pdk, 1, 4, via2.size_nm, via2.array_space_nm),
    )]
    .into_iter()
    .collect();
    let children = Children {
        differing: &BTreeSet::new(),
        instances: &instances,
        cells: &cells,
        modules: &BTreeMap::new(),
        subcells: &BTreeMap::new(),
        child_interfaces: None,
    };
    let row = named(
        "arrays",
        &["A1", "A2"],
        Some(&["A3", "A4"]),
        &["A1", "A2"],
        &[],
    );
    let found = drawn(&tech, LeastRows::default(), &children, &row).expect("placed");
    for k in 1..4 {
        let shapes = |cells: &[Placed]| -> Vec<Shape> {
            cells.iter().flat_map(|c| c.shapes.clone()).collect()
        };
        let (left, right) = found.cells.split_at(k);
        assert_eq!(
            array_clearance(&tech, &shapes(left), &shapes(right)).expect("a clearance"),
            0,
            "the seam after {k}"
        );
    }
    assert_eq!(found.cells[0].bbox, reflected(&found.cells[3].bbox));
    assert_eq!(found.cells[1].bbox, reflected(&found.cells[2].bbox));
}

/// A Library of one cell `name`, its pins of port p on each of `layers` at
/// one place, (0, `y0`) to (300, `y0` + 300), in that order, each on its
/// metal, and an m1 square of no net at the other edge, which sets its box
/// 1000 nm tall.
fn coincident(pdk: &str, name: &str, layers: &[&str], y0: i64) -> Library {
    use cell_rust_proto::ledare::{
        Cell, Geometry, Pin as PinMessage, Rect as RectMessage, Shape as ShapeMessage,
    };
    let rect = |x0: i64, y0: i64, x1: i64, y1: i64| {
        buffa::MessageField::some(RectMessage {
            x0,
            y0,
            x1,
            y1,
            ..Default::default()
        })
    };
    let mut shapes: Vec<ShapeMessage> = layers
        .iter()
        .map(|layer| ShapeMessage {
            layer: layer.to_string(),
            net: "p".to_string(),
            rect: rect(0, y0, 300, y0 + 300),
            ..Default::default()
        })
        .collect();
    let far = if y0 == 0 { 700 } else { 0 };
    shapes.push(ShapeMessage {
        layer: "m1".to_string(),
        rect: rect(1000, far, 1300, far + 300),
        ..Default::default()
    });
    let pins = layers
        .iter()
        .map(|layer| PinMessage {
            net: "p".to_string(),
            layer: layer.to_string(),
            rect: rect(0, y0, 300, y0 + 300),
            ..Default::default()
        })
        .collect();
    Library {
        cells: vec![Cell {
            name: name.to_string(),
            body: Some(cell::Body::from(Geometry {
                shapes,
                pins,
                ..Default::default()
            })),
            ..Default::default()
        }],
        top: name.to_string(),
        pdk: pdk.to_string(),
        ..Default::default()
    }
}

#[test]
fn pins_at_one_place_pair_by_their_layers_whatever_their_cells_order() {
    // A cell above whose pins of p, on m2 and m3 at one place on its bottom
    // edge, it records m3 first, over one that records them m2 first at its
    // top edge: the meet pairs m2 with m2 and m3 with m3.
    let pdk = "sky130A";
    let tech = tech(pdk);
    let instance = |name: &str, module: &str| Instance {
        name: name.to_string(),
        module: module.to_string(),
        connections: vec![circuit_rust_proto::ledare::Connection {
            port: "p".to_string(),
            net: "j".to_string(),
            ..Default::default()
        }],
        ..Default::default()
    };
    let instances: BTreeMap<String, Instance> = [instance("XU", "upper"), instance("XL", "lower")]
        .into_iter()
        .map(|i| (i.name.clone(), i))
        .collect();
    let cells: BTreeMap<String, Library> = [
        coincident(pdk, "upper", &["m3", "m2"], 0),
        coincident(pdk, "lower", &["m2", "m3"], 700),
    ]
    .into_iter()
    .map(|l| (l.top.clone(), l))
    .collect();
    let modules: BTreeMap<String, Module> = ["upper", "lower"]
        .into_iter()
        .map(|name| {
            (
                name.to_string(),
                Module {
                    name: name.to_string(),
                    ..Default::default()
                },
            )
        })
        .collect();
    let children = Children {
        differing: &BTreeSet::new(),
        instances: &instances,
        cells: &cells,
        modules: &modules,
        subcells: &BTreeMap::new(),
        child_interfaces: None,
    };
    let (above, below) = (
        named("above", &["XU"], None, &[], &[]),
        named("below", &["XL"], None, &[], &[]),
    );
    let mut rows = Vec::new();
    for row in [&above, &below] {
        rows.push(Named {
            name: row.name.str().expect("a name").to_string(),
            declared: row,
            drawn: drawn(&tech, LeastRows::default(), &children, row).expect("placed"),
        });
    }
    let found = met(
        &tech,
        LeastRows::default(),
        &mut rows,
        &[meet(
            pins("above", Half::Whole, "j"),
            pins("below", Half::Whole, "j"),
        )],
        &[],
    )
    .expect("met");
    let [pairs] = found.as_slice() else {
        panic!("one meet's pairs");
    };
    assert_eq!(pairs.len(), 2);
    for (a, b) in pairs {
        assert_eq!(
            rows[0].drawn.pin(*a).shape.layer,
            rows[1].drawn.pin(*b).shape.layer
        );
    }
}

/// A line-up written at the diagram's line 10.
fn line_up(a: Pins, b: Pins) -> LineUp {
    LineUp {
        a,
        b,
        source: Some("cells.stk:10".to_string()),
    }
}

/// The DAC's meets as line-ups: each array's top under the comparator's
/// input of its net, joined to nothing.
fn dac_line_ups() -> Vec<LineUp> {
    dac_meets().into_iter().map(|m| line_up(m.a, m.b)).collect()
}

/// A cell of [`Pinned`]: its instance, its width, and its pins of port p,
/// each on its layer from x0 to x1.
type PinnedCell<'a> = (&'a str, i64, &'a [(&'a str, i64, i64)]);

/// Cells that line-ups place, each an instance of a module of its own,
/// named as the instance in lower case: its cell `width` nm wide and 1000
/// tall, its box set by an m1 strip of no net across its top, with pins of
/// port p, each on its layer from x0 to x1 along its bottom edge, 300 tall,
/// on metal of its own; the instance joins p to the layout's net j.
struct Pinned {
    instances: BTreeMap<String, Instance>,
    cells: BTreeMap<String, Library>,
    modules: BTreeMap<String, Module>,
    differing: BTreeSet<String>,
    subcells: BTreeMap<String, Subcell>,
}

impl Pinned {
    fn new(pdk: &str, drawn: &[PinnedCell<'_>]) -> Pinned {
        use cell_rust_proto::ledare::{
            Cell, Geometry, Pin as PinMessage, Rect as RectMessage, Shape as ShapeMessage,
        };
        let rect = |x0: i64, y0: i64, x1: i64, y1: i64| {
            buffa::MessageField::some(RectMessage {
                x0,
                y0,
                x1,
                y1,
                ..Default::default()
            })
        };
        let mut found = Pinned {
            instances: BTreeMap::new(),
            cells: BTreeMap::new(),
            modules: BTreeMap::new(),
            differing: BTreeSet::new(),
            subcells: BTreeMap::new(),
        };
        for &(instance, width, pins) in drawn {
            let module = instance.to_lowercase();
            found.instances.insert(
                instance.to_string(),
                Instance {
                    name: instance.to_string(),
                    module: module.clone(),
                    connections: vec![circuit_rust_proto::ledare::Connection {
                        port: "p".to_string(),
                        net: "j".to_string(),
                        ..Default::default()
                    }],
                    ..Default::default()
                },
            );
            let mut shapes: Vec<ShapeMessage> = pins
                .iter()
                .map(|&(layer, x0, x1)| ShapeMessage {
                    layer: layer.to_string(),
                    net: "p".to_string(),
                    rect: rect(x0, 0, x1, 300),
                    ..Default::default()
                })
                .collect();
            shapes.push(ShapeMessage {
                layer: "m1".to_string(),
                rect: rect(0, 700, width, 1000),
                ..Default::default()
            });
            let pins = pins
                .iter()
                .map(|&(layer, x0, x1)| PinMessage {
                    net: "p".to_string(),
                    layer: layer.to_string(),
                    rect: rect(x0, 0, x1, 300),
                    ..Default::default()
                })
                .collect();
            found.cells.insert(
                module.clone(),
                Library {
                    cells: vec![Cell {
                        name: module.clone(),
                        body: Some(cell::Body::from(Geometry {
                            shapes,
                            pins,
                            ..Default::default()
                        })),
                        ..Default::default()
                    }],
                    top: module.clone(),
                    pdk: pdk.to_string(),
                    ..Default::default()
                },
            );
            found.modules.insert(
                module.clone(),
                Module {
                    name: module,
                    ..Default::default()
                },
            );
        }
        found
    }

    /// The rows of `declared` placed on `pdk` of these cells, and then by
    /// `meets` and `line_ups`.
    fn placed(
        &self,
        pdk: &str,
        declared: &[Instances],
        meets: &[Meet],
        line_ups: &[LineUp],
    ) -> Result<(Vec<Drawn>, Vec<Pairs>)> {
        let children = Children {
            instances: &self.instances,
            cells: &self.cells,
            differing: &self.differing,
            modules: &self.modules,
            subcells: &self.subcells,
            child_interfaces: None,
        };
        placed_across(pdk, &children, declared, meets, line_ups)
    }
}

/// A row of cells named `name` of `names`, without an axis.
fn plain(name: &str, names: &[&str]) -> Instances {
    named(name, names, None, &[], &[])
}

/// Four times the middle across of `row`'s pins on net j: twice its
/// leftmost pin's middle and twice its rightmost's.
fn four_middles(row: &Drawn) -> i64 {
    let twice: Vec<i64> = row
        .cells
        .iter()
        .flat_map(|c| &c.pins)
        .filter(|p| p.shape.net == "j")
        .map(|p| p.shape.rect.x0 + p.shape.rect.x1)
        .collect();
    twice.iter().min().expect("a pin") + twice.iter().max().expect("a pin")
}

#[test]
fn a_line_up_places_a_narrow_row_under_the_end_of_a_wide_one_from_either_side() {
    // A 20 um row whose pin of j stands at its right end, 18 to 18.4 um
    // across, and a 3 um row whose pin stands 1 um in, centred under the
    // wide row's middle: lined up, the narrow row moves so that its pin's
    // middle stands at the wide row's, below it or above it, and with a
    // row between them, which a meet refuses (native/meets.rs, `neighbours`).
    for pdk in PDKS {
        let pinned = Pinned::new(
            pdk,
            &[
                ("XW", 20_000, &[("m3", 18_000, 18_400)]),
                ("XN", 3_000, &[("m3", 1_000, 1_300)]),
                ("XM", 8_000, &[]),
            ],
        );
        let (wide, narrow, middle) = (
            plain("wide", &["XW"]),
            plain("narrow", &["XN"]),
            plain("middle", &["XM"]),
        );
        let (alone, _) = pinned
            .placed(pdk, &[wide.clone(), narrow.clone()], &[], &[])
            .expect("placed");
        // Centred, the wide row's pin stands at 8.2 um, the narrow row's at
        // -0.35 um.
        assert_eq!(four_middles(&alone[0]), 4 * 8_200, "{pdk}");
        assert_eq!(four_middles(&alone[1]), 4 * -350, "{pdk}");
        let lined = [line_up(
            pins("wide", Half::Whole, "j"),
            pins("narrow", Half::Whole, "j"),
        )];
        for order in [
            vec![wide.clone(), narrow.clone()],
            vec![narrow.clone(), wide.clone()],
            vec![wide.clone(), middle.clone(), narrow.clone()],
            vec![narrow.clone(), middle.clone(), wide.clone()],
        ] {
            let what = format!(
                "{pdk} {:?}",
                order.iter().map(|r| r.name.repr()).collect::<Vec<_>>()
            );
            let (rows, pairs) = pinned.placed(pdk, &order, &[], &lined).expect("lined up");
            let at = |name: &str| {
                order
                    .iter()
                    .position(|r| r.name.str() == Some(name))
                    .expect("a row")
            };
            let (w, n) = (&rows[at("wide")], &rows[at("narrow")]);
            // The wide row stands where it stood, and the narrow one 8.55 um
            // to its right, its pin under the wide row's.
            assert_eq!(*w, alone[0], "{what}");
            assert_eq!(four_middles(n), four_middles(w), "{what}");
            assert_eq!(
                n.cells[0].transform.x,
                alone[1].cells[0].transform.x + 8_550,
                "{what}"
            );
            assert_eq!(
                n.cells[0].bbox,
                alone[1].cells[0].bbox.moved(8_550, 0),
                "{what}"
            );
            // A line-up joins no pins.
            assert!(pairs.is_empty(), "{what}");
            if order.len() == 3 {
                assert_eq!(rows[1].cells[0].transform.x, -4_000, "{what}");
            }
        }
    }
}

#[test]
fn a_line_up_places_one_pin_against_two_on_any_layers() {
    // A plate's trunk drawn as two m4 pins, 17 to 17.4 um and 18.6 to 19
    // um across a 20 um cell, their middle at 18 um, and a driver's output
    // drawn as one m3 pin: lined up either way, the middle of each set
    // stands at the other's, where a meet refuses both the counts and the
    // layers.
    for pdk in PDKS {
        let pinned = Pinned::new(
            pdk,
            &[
                (
                    "XT",
                    20_000,
                    &[("m4", 17_000, 17_400), ("m4", 18_600, 19_000)],
                ),
                ("XD", 3_000, &[("m3", 1_000, 1_300)]),
            ],
        );
        let rows = [plain("array", &["XT"]), plain("driver", &["XD"])];
        let (array, driver) = (
            pins("array", Half::Whole, "j"),
            pins("driver", Half::Whole, "j"),
        );
        let (alone, _) = pinned.placed(pdk, &rows, &[], &[]).expect("placed");
        assert_eq!(four_middles(&alone[0]), 4 * 8_000, "{pdk}");
        assert_eq!(four_middles(&alone[1]), 4 * -350, "{pdk}");
        // The driver under the trunk's middle, and the array over the
        // driver's pin.
        let (found, _) = pinned
            .placed(pdk, &rows, &[], &[line_up(array.clone(), driver.clone())])
            .expect("lined up");
        assert_eq!(found[0], alone[0], "{pdk}");
        assert_eq!(four_middles(&found[1]), 4 * 8_000, "{pdk}");
        let (found, _) = pinned
            .placed(pdk, &rows, &[], &[line_up(driver.clone(), array.clone())])
            .expect("lined up");
        assert_eq!(found[1], alone[1], "{pdk}");
        assert_eq!(four_middles(&found[0]), 4 * -350, "{pdk}");
        let Err(Error::Rows(refused)) = pinned.placed(pdk, &rows, &[meet(array, driver)], &[])
        else {
            panic!("{pdk}: a meet of two pins and one is refused");
        };
        assert!(refused.contains("are 2 and"), "{refused}");
    }
}

#[test]
fn pins_of_unlike_widths_that_a_meet_pairs_move_alike_by_either_word() {
    // Two m3 pins 2 um apart, 500 nm and 300 nm wide, over two 600 nm wide
    // at the same spacing: a meet pairs them by their middles, and a line-up
    // moves the row by the same amount, as a set's middle is its pins'
    // middles', not its edges'. The middle of the upper set's edges, 2.1 um,
    // stands 50 nm left of its pins' middles', 2.15 um, so a line-up by
    // edges would move the row 700 nm, not 650. A meet and a line-up of
    // them together agree.
    for pdk in PDKS {
        let pinned = Pinned::new(
            pdk,
            &[
                ("XA", 6_000, &[("m3", 900, 1_400), ("m3", 3_000, 3_300)]),
                ("XB", 4_000, &[("m3", 500, 1_100), ("m3", 2_500, 3_100)]),
            ],
        );
        let rows = [plain("upper", &["XA"]), plain("lower", &["XB"])];
        let (a, b) = (
            pins("upper", Half::Whole, "j"),
            pins("lower", Half::Whole, "j"),
        );
        let (alone, _) = pinned.placed(pdk, &rows, &[], &[]).expect("placed");
        let (met, pairs) = pinned
            .placed(pdk, &rows, &[meet(a.clone(), b.clone())], &[])
            .expect("met");
        let (lined, none) = pinned
            .placed(pdk, &rows, &[], &[line_up(a.clone(), b.clone())])
            .expect("lined up");
        assert_eq!(lined, met, "{pdk}");
        assert_ne!(lined[1], alone[1], "{pdk}");
        assert_eq!(
            lined[1].cells[0].transform.x,
            alone[1].cells[0].transform.x - 650,
            "{pdk}"
        );
        assert_eq!(pairs[0].len(), 2, "{pdk}");
        assert!(none.is_empty(), "{pdk}");
        let (both, pairs) = pinned
            .placed(
                pdk,
                &rows,
                &[meet(a.clone(), b.clone())],
                &[line_up(a.clone(), b.clone()), line_up(a, b)],
            )
            .expect("a meet and two line-ups of one set that agree");
        assert_eq!(both, met, "{pdk}");
        assert_eq!(pairs.len(), 1, "{pdk}");
    }
}

#[test]
fn middles_a_fraction_of_a_grid_step_apart_are_lined_up_rounded_towards_zero() {
    // A pin 305 nm wide over one 300 nm wide: their middles stand 997.5 nm
    // apart, which a meet refuses and a line-up rounds towards zero to the
    // grid, either way across.
    for pdk in PDKS {
        let grid = tech(pdk).grid();
        // Each case's pins, and four times the exact move.
        for (upper, lower, four) in [
            ((1_000, 1_305), (1_000, 1_300), -3_990),
            ((4_695, 5_000), (2_700, 3_000), 3_990),
        ] {
            let what = format!("{pdk} {four}");
            let pinned = Pinned::new(
                pdk,
                &[
                    ("XA", 6_000, &[("m3", upper.0, upper.1)]),
                    ("XB", 4_000, &[("m3", lower.0, lower.1)]),
                ],
            );
            let rows = [plain("upper", &["XA"]), plain("lower", &["XB"])];
            let (a, b) = (
                pins("upper", Half::Whole, "j"),
                pins("lower", Half::Whole, "j"),
            );
            let (alone, _) = pinned.placed(pdk, &rows, &[], &[]).expect("placed");
            assert_eq!(
                four_middles(&alone[0]) - four_middles(&alone[1]),
                four,
                "{what}"
            );
            let (lined, _) = pinned
                .placed(pdk, &rows, &[], &[line_up(a.clone(), b.clone())])
                .expect("lined up");
            let dx = lined[1].cells[0].transform.x - alone[1].cells[0].transform.x;
            // On the grid, towards zero from the exact move, and less than a
            // grid step short of it: 995 nm on a 5 nm grid.
            assert_eq!(dx.rem_euclid(grid), 0, "{what}");
            assert_eq!(dx.signum(), four.signum(), "{what}");
            let short = four.abs() - 4 * dx.abs();
            assert!(0 < short && short < 4 * grid, "{what}: {dx}");
            if grid == 5 {
                assert_eq!(dx, 995 * four.signum(), "{what}");
            }
            assert_eq!(lined[0], alone[0], "{what}");
            let Err(Error::Rows(refused)) = pinned.placed(pdk, &rows, &[meet(a, b)], &[]) else {
                panic!("{what}: a meet of middles half a step apart is refused");
            };
            assert!(refused.contains("stand an odd number of"), "{refused}");
        }
    }
}

#[test]
fn a_line_up_moves_a_mirrored_row_s_half_with_its_image_as_a_meet_does() {
    for pdk in PDKS {
        let declared = [comparator(), arrays(&["XP"], &[])];
        let (meets, line_ups) = (dac_meets(), dac_line_ups());
        for (m, l) in [
            (&meets[..], &line_ups[..]),
            (&meets[..1], &line_ups[..1]),
            (&meets[1..], &line_ups[1..]),
        ] {
            let what = format!("{pdk} {} line-ups", l.len());
            let (met, _) = across_rows(pdk, &libraries(pdk), &declared, m, &[]).expect("met");
            let (lined, pairs) =
                across_rows(pdk, &libraries(pdk), &declared, &[], l).expect("lined up");
            assert_eq!(lined, met, "{what}");
            assert!(pairs.is_empty(), "{what}");
            let [xp, xn] = lined[1].cells.as_slice() else {
                panic!("two cells");
            };
            assert_eq!(xp.bbox, reflected(&xn.bbox), "{what}");
        }
        // Moved by a meet of one half and a line-up of the other, as by two
        // meets.
        let (met, _) = across_rows(pdk, &libraries(pdk), &declared, &meets, &[]).expect("met");
        let (both, pairs) =
            across_rows(pdk, &libraries(pdk), &declared, &meets[..1], &line_ups[1..])
                .expect("a meet and a line-up that agree");
        assert_eq!(both, met, "{pdk}");
        assert_eq!(pairs.len(), 1, "{pdk}");
    }
}

#[test]
fn a_row_is_lined_up_and_then_met_or_met_and_then_lined_up() {
    // Three rows, the middle placed by the top one and the bottom by the
    // middle, by either word each, in either order of their statements.
    let pdk = "sky130A";
    let pinned = Pinned::new(
        pdk,
        &[
            ("XA", 6_000, &[("m3", 1_000, 1_300), ("m3", 3_000, 3_300)]),
            ("XB", 4_000, &[("m3", 500, 1_100), ("m3", 2_500, 3_100)]),
            ("XC", 4_000, &[("m3", 500, 1_100), ("m3", 2_500, 3_100)]),
        ],
    );
    let rows = [
        plain("top", &["XA"]),
        plain("middle", &["XB"]),
        plain("bottom", &["XC"]),
    ];
    let set = |row: &str| pins(row, Half::Whole, "j");
    let (alone, _) = pinned.placed(pdk, &rows, &[], &[]).expect("placed");
    for (meets, line_ups) in [
        (
            vec![meet(set("middle"), set("bottom"))],
            vec![line_up(set("top"), set("middle"))],
        ),
        (
            vec![meet(set("top"), set("middle"))],
            vec![line_up(set("middle"), set("bottom"))],
        ),
    ] {
        let (found, pairs) = pinned
            .placed(pdk, &rows, &meets, &line_ups)
            .expect("placed");
        assert_eq!(found[0], alone[0]);
        for row in &found[1..] {
            assert_eq!(
                row.cells[0].transform.x,
                alone[1].cells[0].transform.x - 650
            );
        }
        assert_eq!(pairs.len(), 1);
    }
}

#[test]
fn a_cycle_is_refused_at_a_statement_of_the_cycle_naming_its_rows_alone() {
    // The middle row placed by the bottom one by a meet and the bottom by
    // the middle by a line-up, a cycle; and the top row placed by the middle
    // by a meet written first, which only waits for the cycle: the refusal
    // names the cycle's first meet and its two rows, not the top row nor
    // the meet that places it.
    let pdk = "sky130A";
    let pinned = Pinned::new(
        pdk,
        &[
            ("XA", 4_000, &[("m3", 500, 1_100)]),
            ("XB", 4_000, &[("m3", 500, 1_100)]),
            ("XC", 4_000, &[("m3", 500, 1_100)]),
        ],
    );
    let rows = [
        plain("top", &["XA"]),
        plain("middle", &["XB"]),
        plain("bottom", &["XC"]),
    ];
    let set = |row: &str| pins(row, Half::Whole, "j");
    let Err(Error::Rows(found)) = pinned.placed(
        pdk,
        &rows,
        &[
            meet(set("middle"), set("top")),
            meet(set("bottom"), set("middle")),
        ],
        &[line_up(set("middle"), set("bottom"))],
    ) else {
        panic!("a cycle is refused");
    };
    assert!(
        found.starts_with(
            "cells.stk:9: meet(contact_set(bottom, net(\"j\")), contact_set(middle, net(\"j\"))): the \
             meets and line_ups place rows bottom, middle each by another"
        ),
        "{found}"
    );
}

#[test]
fn a_line_up_that_can_t_be_placed_is_refused_after_its_source_saying_what_to_write() {
    let pdk = "sky130A";
    let declared = [comparator(), arrays(&["XP"], &[])];
    let refusal =
        |cells: &BTreeMap<String, Library>, meets: &[Meet], line_ups: &[LineUp]| match across_rows(
            pdk, cells, &declared, meets, line_ups,
        ) {
            Err(Error::Rows(words)) => words,
            found => panic!("{found:?}"),
        };
    let [left, right] = dac_line_ups().try_into().expect("two line-ups");
    let [met_left, _] = dac_meets().try_into().expect("two meets");
    let left_code = "cells.stk:10: line_up(contact_set(comparator, net(\"topp\")), \
                     contact_set(left(arrays), net(\"topp\")))";
    for (line_ups, words) in [
        (
            vec![line_up(
                pins("nowhere", Half::Whole, "topp"),
                left.b.clone(),
            )],
            "'nowhere' is no row of cells of the frame: a line_up places a row of cells by its \
             cells' pins, so name one of the frame's rows of cells"
                .to_string(),
        ),
        (
            vec![line_up(left.b.clone(), right.b.clone())],
            "it lines up row arrays with itself: a line_up moves its row b to its row a, so name \
             two rows"
                .to_string(),
        ),
        (
            vec![line_up(
                left.b.clone(),
                pins("comparator", Half::Left, "topp"),
            )],
            "row comparator has no axis, and so no halves: name it whole, \
             contact_set(comparator, net(\"topp\"))"
                .to_string(),
        ),
        (
            vec![line_up(left.a.clone(), pins("arrays", Half::Whole, "topp"))],
            "it would move mirrored row arrays whole, off the axis: name the half that it moves, \
             with its image, left(arrays) or right(arrays)"
                .to_string(),
        ),
        (
            vec![line_up(
                pins("comparator", Half::Whole, "topp"),
                pins("arrays", Half::Right, "topn"),
            )],
            "it lines up pins of topp with pins of topn: a line_up lines up the pins of one net, \
             which a wire of the net joins, so name one net in both sets"
                .to_string(),
        ),
        (
            vec![line_up(
                pins("comparator", Half::Whole, "vdd"),
                pins("arrays", Half::Left, "vdd"),
            )],
            "there are no pins of vdd in the left half of row arrays: a line_up places a row by \
             its cells' pins on the net, so name a net that the cells of the left half of row \
             arrays have pins on"
                .to_string(),
        ),
        (
            vec![
                line_up(left.b.clone(), pins("comparator", Half::Whole, "topp")),
                right.clone(),
            ],
            "the line_ups place rows arrays, comparator each by another: each moves its row b to \
             its row a, which stands first, so leave one of these rows unmoved, the b of none of \
             them"
                .to_string(),
        ),
    ] {
        let found = refusal(&libraries(pdk), &[], &line_ups);
        assert!(found.starts_with("cells.stk:10: line_up("), "{found}");
        assert!(found.contains(&words), "{words}: {found}");
    }
    // A lone cell on its own axis, which the line-up would move off it.
    let found = refusal(
        &libraries(pdk),
        &[],
        &[line_up(
            left.b.clone(),
            pins("comparator", Half::Whole, "topp"),
        )],
    );
    assert!(
        found.starts_with(
            "cells.stk:10: line_up(contact_set(left(arrays), net(\"topp\")), \
             contact_set(comparator, net(\"topp\"))): it would move XC, which stands with its own \
             axis on the frame's, "
        ),
        "{found}"
    );
    assert!(
        found.ends_with(
            " nm off it: line up the other row with the cell's pins instead, the cell's as a and \
             the other row's as b"
        ),
        "{found}"
    );
    // Two line-ups that move one half by different amounts.
    let found = refusal(
        &libraries(pdk),
        &[],
        &[
            left.clone(),
            line_up(
                pins("comparator", Half::Whole, "vss"),
                pins("arrays", Half::Left, "vss"),
            ),
        ],
    );
    assert!(
        found.starts_with(
            "cells.stk:10: line_up(contact_set(comparator, net(\"vss\")), \
             contact_set(left(arrays), net(\"vss\"))): it moves the pins of vss in the left half of \
             row arrays by "
        ),
        "{found}"
    );
    assert!(
        found.contains(&format!("where {left_code} moves them by ")),
        "{found}"
    );
    assert!(found.ends_with(&format!(" nm: {ONE_PLACE}")), "{found}");
    // A meet and a line-up that move one half by different amounts, the
    // line-up named first, as the meets are read first.
    let found = refusal(
        &libraries(pdk),
        std::slice::from_ref(&met_left),
        &[line_up(
            pins("comparator", Half::Whole, "vss"),
            pins("arrays", Half::Left, "vss"),
        )],
    );
    assert!(found.starts_with("cells.stk:10: line_up("), "{found}");
    assert!(
        found.contains(
            "where cells.stk:9: meet(contact_set(comparator, net(\"topp\")), \
             contact_set(left(arrays), net(\"topp\"))) moves them by"
        ),
        "{found}"
    );
    assert!(found.ends_with(ONE_PLACE), "{found}");
    // A cycle through a meet and a line-up, named at the meet, which is
    // read first.
    let found = refusal(
        &libraries(pdk),
        std::slice::from_ref(&met_left),
        &[line_up(
            left.b.clone(),
            pins("comparator", Half::Whole, "topp"),
        )],
    );
    assert_eq!(
        found,
        "cells.stk:9: meet(contact_set(comparator, net(\"topp\")), contact_set(left(arrays), \
         net(\"topp\"))): the meets and line_ups place rows arrays, comparator each by another: each \
         moves its row b to its row a, which stands first, so leave one of these rows unmoved, \
         the b of none of them"
    );
    // The two line-ups of a mirrored row's halves that move them other than
    // as mirror images: the comparator's inputs no mirror images.
    let mut cells = libraries(pdk);
    redrawn(&mut cells, "latch", "inn", None, Some((500, 800)));
    let found = refusal(&cells, &[], &dac_line_ups());
    assert!(
        found.starts_with("cells.stk:10: line_up(contact_set(comparator, net(\"topn\"))"),
        "{found}"
    );
    assert!(
        found.contains("it moves the right half of mirrored row arrays by"),
        "{found}"
    );
    assert!(found.ends_with(MIRRORED_HALVES), "{found}");
    // Halves moved across each other.
    let mut cells = libraries(pdk);
    redrawn(&mut cells, "latch", "inp", None, Some((-300, 0)));
    redrawn(&mut cells, "latch", "inn", None, Some((0, 300)));
    let found = refusal(&cells, &[], &dac_line_ups());
    assert!(found.starts_with(left_code), "{found}");
    assert!(
        found.contains("towards the axis each, their boxes"),
        "{found}"
    );
    assert!(
        found.ends_with(
            ": they stand no nearer the axis than the rules place them, so line up the other row \
             with this half instead, the half's pins as a"
        ),
        "{found}"
    );
    // What a meet refuses and a line-up doesn't: pins on two layers, and
    // middles an odd number of grid steps apart.
    let mut cells = libraries(pdk);
    redrawn(&mut cells, "half", "top", Some("m2"), None);
    redrawn(&mut cells, "latch", "inp", None, Some((-700, -395)));
    across_rows(pdk, &cells, &declared, &[], std::slice::from_ref(&left))
        .expect("a line-up of pins on two layers, a fraction of a step apart");
}

#[test]
fn a_seam_s_metal_is_read_merged_on_each_layer() {
    let r = |x0: i64, y0: i64, x1: i64, y1: i64| Rect::new(x0, y0, x1, y1);
    let space = 300;
    let of = |rects: &[Rect]| -> Vec<(Rect, i64)> { rects.iter().map(|&r| (r, space)).collect() };
    // The layer's least width, gf180mcuD's m3's (M3.1).
    let width = 280;
    let seam_of = |first: &[Rect], second: &[Rect]| seam(&of(first), &of(second), width);
    let below = r(0, 0, 300, 400);
    let above = r(0, 400, 300, 800);
    // Edge to edge, they join.
    assert_eq!(seam_of(&[below], &[above]), Seam::Joined);
    // A rectangle that the column covers, stopping 100 nm short of the
    // seam, adds nothing: taken alone, it would stand under the space.
    assert_eq!(
        seam_of(&[below, r(50, 100, 250, 300)], &[above]),
        Seam::Joined
    );
    // A column to the seam and a bar across stopping 100 nm short of it,
    // under metal as wide as the bar: joined at the column, a notch either
    // side of it.
    let (column, bar) = (r(100, 0, 200, 400), r(0, 100, 300, 300));
    assert_eq!(
        seam_of(&[column, bar], &[above]),
        Seam::Gap {
            first: bar,
            second: above,
            squared: 100 * 100,
            space,
        }
    );
    // Filled between, from the column out, no notch.
    assert_eq!(
        seam_of(&[column, bar, r(0, 300, 300, 400)], &[above]),
        Seam::Joined
    );
    // Apart: under the space a gap, at the space or more none, and no join.
    let gap = |dy: i64| seam_of(&[below], &[r(0, 400 + dy, 300, 800 + dy)]);
    assert!(matches!(
        gap(200),
        Seam::Gap {
            squared: 40_000,
            ..
        }
    ));
    assert_eq!(gap(300), Seam::Apart);
    // Two bars offset so that they share 100 nm of edge, from 900 to 1000:
    // joined, with no gap, but in a neck under the least width, between
    // two inner corners; sharing 280 nm, the width, joined.
    let offset = |at: i64| seam_of(&[r(0, 0, 1000, 400)], &[r(at, 400, at + 1000, 800)]);
    assert_eq!(
        offset(900),
        Seam::Neck {
            from: (900, 400),
            to: (1000, 400),
            width
        }
    );
    assert_eq!(offset(720), Seam::Joined);
    // Two stretches, each part of a wider one on its line, merged: the bar
    // above over two columns below that meet it edge to edge between them.
    assert_eq!(
        seam_of(
            &[r(0, 0, 200, 400), r(200, 0, 500, 400)],
            &[r(0, 400, 500, 800)]
        ),
        Seam::Joined
    );
    // At a corner alone, a gap of 0; an inner corner of one piece, none.
    assert!(matches!(
        seam_of(&[below], &[r(300, 400, 600, 800)]),
        Seam::Gap { squared: 0, .. }
    ));
    assert_eq!(seam_of(&[below], &[r(0, 400, 600, 800)]), Seam::Joined);
    // Corner to corner, Euclidean: 100 across and 50 up, under the space;
    // 300 across and 50 up, past it.
    assert!(matches!(
        seam_of(&[below], &[r(400, 450, 700, 850)]),
        Seam::Gap {
            squared: 12_500,
            ..
        }
    ));
    assert_eq!(seam_of(&[below], &[r(600, 450, 900, 850)]), Seam::Apart);
    // The larger space of the two holds.
    assert_eq!(
        seam(&[(below, 100)], &[(r(0, 600, 300, 900), 250)], width),
        Seam::Gap {
            first: below,
            second: r(0, 600, 300, 900),
            squared: 40_000,
            space: 250
        }
    );
    // On two layers, each merged alone: m2 50 nm beside the m3 across the
    // seam keeps no space from it, and each layer joins.
    let part = |layer: &str, rect: Rect| Part {
        shape: Shape::new(layer, rect, "top"),
        meets: [0].into(),
        space,
    };
    let first = [part("m3", below), part("m2", r(350, 0, 650, 400))];
    let second = [part("m3", above), part("m2", r(350, 400, 650, 800))];
    let none = BTreeSet::new();
    let gf = tech("gf180mcuD");
    assert_eq!(unjoined(&gf, &first, &second, &none), None);
    // A layer on which one row alone has metal joins nothing there.
    let found = unjoined(&gf, &first, &second[..1], &none);
    assert_eq!(found, Some(("m2".to_string(), Seam::Apart)));
    // Nor one of the meet's pins' layers on which neither has any, as pins
    // that no metal backs.
    let pinned: BTreeSet<String> = ["m3".to_string(), "m4".to_string()].into();
    assert_eq!(
        unjoined(&gf, &first, &second, &pinned),
        Some(("m4".to_string(), Seam::Apart))
    );
    // The first layer that doesn't join, by name.
    let notched = [
        part("m3", column),
        part("m3", bar),
        part("m2", r(350, 0, 650, 400)),
    ];
    assert!(matches!(
        unjoined(&gf, &notched, &second, &none),
        Some((layer, Seam::Gap { .. })) if layer == "m3"
    ));
    // At the layer's least width, M3.1's 280 nm on gf180mcuD: the m3 of the
    // two rows offset so that they share 100 nm of edge, a neck.
    let offset = [part("m3", r(0, 0, 1000, 400))];
    let across = [part("m3", r(900, 400, 1900, 800))];
    assert_eq!(
        unjoined(&gf, &offset, &across, &none),
        Some((
            "m3".to_string(),
            Seam::Neck {
                from: (900, 400),
                to: (1000, 400),
                width: 280
            }
        ))
    );
}

/// `row` placed on `pdk` of the fixtures' cells and modules, its instances
/// `module`'s, each cell of `abutting` stating that it abuts its
/// neighbours at those of its own edges.
fn placed_abutting(
    pdk: &str,
    module: &str,
    row: &Instances,
    abutting: &[(&str, &[port::Edge])],
) -> Drawn {
    placed_changed(pdk, module, row, abutting, &|_, _| {})
}

/// [`placed_abutting`]'s, each cell's geometry changed by `change` first.
fn placed_changed(
    pdk: &str,
    module: &str,
    row: &Instances,
    abutting: &[(&str, &[port::Edge])],
    change: &dyn Fn(&str, &mut cell_rust_proto::ledare::Geometry),
) -> Drawn {
    let modules = cell_modules();
    let instances = instances_of(&modules, module);
    let mut cells = libraries(pdk);
    for (name, library) in cells.iter_mut() {
        if let Some(cell::Body::Geometry(geometry)) = library.cells[0].body.as_mut() {
            change(name, geometry);
        }
    }
    for (name, edges) in abutting {
        let library = cells.get_mut(*name).expect("its Library");
        let Some(cell::Body::Geometry(geometry)) = library.cells[0].body.as_mut() else {
            panic!("{name}'s geometry");
        };
        geometry.abutting = edges.iter().map(|&e| e.into()).collect();
    }
    let children = Children {
        instances: &instances,
        cells: &cells,
        differing: &BTreeSet::new(),
        modules: &modules,
        subcells: &BTreeMap::new(),
        child_interfaces: None,
    };
    let found = drawn(&tech(pdk), LeastRows::default(), &children, row).expect("placed");
    backstop_holds(&tech(pdk), &found);
    found
}

/// That the backstop over the final geometry holds of `found`, as the rows'
/// placement checks it (`native::meets::joined`): no metal that joins across
/// its seams asks more than its cells' own pieces of it.
fn backstop_holds(tech: &Tech, found: &Drawn) {
    let cells: Vec<&[Shape]> = found.cells.iter().map(|c| c.shapes.as_slice()).collect();
    assert_eq!(
        crate::stacking::joined_more(tech, LeastRows::default(), &cells),
        Ok(None)
    );
}

#[test]
fn a_cells_edges_turn_and_mirror_with_its_placement() {
    // cell.proto's placement mirrors about the x axis, then turns
    // counterclockwise: the right edge goes to the top by a quarter, and a
    // mirror left to right (`oriented`) swaps the left and the right.
    let at = |mirror: bool, rotation: i32| Transform {
        x: 0,
        y: 0,
        rotation,
        mirror,
    };
    let all = [Side::Top, Side::Bottom, Side::Left, Side::Right];
    let placed = |t: Transform| all.map(|s| s.placed(&t));
    use Side::{Bottom, Left, Right, Top};
    assert_eq!(placed(at(false, 0)), [Top, Bottom, Left, Right]);
    assert_eq!(placed(at(false, 90)), [Left, Right, Bottom, Top]);
    assert_eq!(placed(at(false, 180)), [Bottom, Top, Right, Left]);
    assert_eq!(placed(at(false, 270)), [Right, Left, Top, Bottom]);
    assert_eq!(placed(at(true, 0)), [Bottom, Top, Left, Right]);
    assert_eq!(placed(oriented(true, 0)), [Top, Bottom, Right, Left]);
    assert_eq!(placed(oriented(true, 90)), placed(at(true, 270)));
    // In each of the eight, as the cell's rectangles are placed: an edge's
    // middle goes to the middle of the placed box's edge of that side.
    let own = r(0, 0, 2000, 1000);
    for mirror in [false, true] {
        for rotation in [0, 90, 180, 270] {
            let t = at(mirror, rotation);
            let bbox = t.rect(&own);
            let middle = |s: Side, b: &Rect| match s {
                Side::Top => (b.x0 + b.x1, 2 * b.y1),
                Side::Bottom => (b.x0 + b.x1, 2 * b.y0),
                Side::Left => (2 * b.x0, b.y0 + b.y1),
                Side::Right => (2 * b.x1, b.y0 + b.y1),
            };
            for s in all {
                // The middle of the own edge, doubled, as a point where t
                // puts it, which t, of no move, puts doubled too.
                let (mx, my) = middle(s, &own);
                let point = t.rect(&r(mx, my, mx, my));
                assert_eq!(
                    (point.x0, point.y0),
                    middle(s.placed(&t), &bbox),
                    "{s:?} {mirror} {rotation}"
                );
            }
        }
    }
}

#[test]
fn cells_that_both_abut_stand_edge_to_edge_where_their_edges_match() {
    use port::Edge::{LEFT, RIGHT, TOP};
    for pdk in PDKS {
        // Two units, whose ground and supply rails and n-well reach their
        // left and right edges, and whose input's pad reaches the left:
        // apart by the rules where neither states `abut`.
        let gap = |found: &Drawn| found.cells[1].bbox.x0 - found.cells[0].bbox.x1;
        let pair = row(&["X1", "X2"], &[], &[]);
        let apart = gap(&placed_abutting(pdk, "top", &pair, &[]));
        assert!(apart > 0, "{pdk}");
        // Both abut at the edges that face, but the second's input pad, of
        // the net between them, meets nothing of the first's at the seam:
        // the rules.
        let both: &[port::Edge] = &[LEFT, RIGHT];
        let found = placed_abutting(pdk, "top", &pair, &[("unit", both)]);
        assert_eq!(gap(&found), apart, "{pdk}");
        assert_eq!(
            found.cells[0].abutting,
            [Side::Left, Side::Right].into(),
            "{pdk}"
        );
        // The pad drawn within the edge's margin, off it: each cell's
        // rails and well meet the other's on one net and layer, edge to
        // edge.
        fn inset(name: &str, geometry: &mut cell_rust_proto::ledare::Geometry) {
            if name == "unit" {
                for s in geometry
                    .shapes
                    .iter_mut()
                    .filter(|s| s.layer == "m2" && s.net == "a")
                {
                    s.rect.get_or_insert_default().x0 = 150;
                }
            }
        }
        let matched = |row: &Instances, edges: &[port::Edge]| {
            gap(&placed_changed(pdk, "top", row, &[("unit", edges)], &inset))
        };
        assert_eq!(matched(&pair, both), 0, "{pdk}");
        // The first's right abuts, the second's left doesn't: the rules.
        assert!(matched(&pair, &[RIGHT]) > 0, "{pdk}");
        // Mirrored left to right, the second faces the first with its own
        // right edge, its rails at their heights: edge to edge.
        let mirrored = row(&["X1", "X2"], &["X2"], &[]);
        assert_eq!(matched(&mirrored, both), 0, "{pdk}");
        // Turned by 180, it faces the first with its own right edge, but
        // its supply rail stands where the first's ground rail does: the
        // rules, as their meeting would short them.
        let turned = row(&["X1", "X2"], &[], &[("X2", 180)]);
        assert!(matched(&turned, both) > 0, "{pdk}");
        // Turned a quarter, its own top, its supply rail along it, faces
        // the first's right edge, which both rails reach: the rules.
        let quarter = row(&["X1", "X2"], &[], &[("X2", 90)]);
        assert!(matched(&quarter, &[TOP, RIGHT]) > 0, "{pdk}");
    }
}

#[test]
fn a_mirrored_rows_halves_abut_at_the_axis_where_their_cells_abut_there() {
    use port::Edge::{LEFT, RIGHT};
    for pdk in PDKS {
        // The DAC's arrays, each half's own left edge at the axis, its
        // image's mirrored: apart by the rules between a half and its
        // image where the half doesn't abut there, edge to edge at the
        // axis where it does, the image abutting by the half's own edge.
        let arrays = arrays(&["XP"], &[]);
        let at_axis = |found: &Drawn| (found.cells[0].bbox.x1, found.cells[1].bbox.x0);
        let (left, right) = at_axis(&placed_abutting(pdk, "dac", &arrays, &[]));
        assert!(left < 0 && right > 0, "{pdk}");
        assert_eq!(
            at_axis(&placed_abutting(pdk, "dac", &arrays, &[("half", &[LEFT])])),
            (0, 0),
            "{pdk}"
        );
        let (left, right) = at_axis(&placed_abutting(pdk, "dac", &arrays, &[("half", &[RIGHT])]));
        assert!(left < 0 && right > 0, "{pdk}");
    }
}

/// Cells of `libraries`' tops, instances A1, A2, ... joining ports n, a and
/// b each to the net of its name, placed side by side on `tech`'s rules.
fn in_a_row(tech: &Tech, libraries: Vec<Library>) -> Drawn {
    in_a_row_grouped(tech, libraries, &[])
}

/// [`in_a_row`], the instances of each of `fill_groups` an `exclude_fill`
/// group ([`drawn_in`]).
fn in_a_row_grouped(tech: &Tech, libraries: Vec<Library>, fill_groups: &[Vec<String>]) -> Drawn {
    let found = placed_in_a_row(tech, libraries, fill_groups).expect("placed");
    backstop_holds(tech, &found);
    found
}

/// [`in_a_row_grouped`], or what refuses it.
fn placed_in_a_row(
    tech: &Tech,
    libraries: Vec<Library>,
    fill_groups: &[Vec<String>],
) -> Result<Drawn> {
    placed_as(tech, libraries, fill_groups, &|names| row(names, &[], &[]))
}

/// [`placed_in_a_row`], the row of instances A1, A2, ... that `row` makes
/// of their names.
fn placed_as(
    tech: &Tech,
    libraries: Vec<Library>,
    fill_groups: &[Vec<String>],
    row: &dyn Fn(&[&str]) -> Instances,
) -> Result<Drawn> {
    let names: Vec<String> = (1..=libraries.len()).map(|k| format!("A{k}")).collect();
    let instances: BTreeMap<String, Instance> = names
        .iter()
        .zip(&libraries)
        .map(|(name, l)| {
            let instance = Instance {
                name: name.clone(),
                module: l.top.clone(),
                connections: ["n", "a", "b"]
                    .map(|port| circuit_rust_proto::ledare::Connection {
                        port: port.to_string(),
                        net: port.to_string(),
                        ..Default::default()
                    })
                    .to_vec(),
                ..Default::default()
            };
            (name.clone(), instance)
        })
        .collect();
    let cells: BTreeMap<String, Library> =
        libraries.into_iter().map(|l| (l.top.clone(), l)).collect();
    let children = Children {
        instances: &instances,
        cells: &cells,
        differing: &BTreeSet::new(),
        modules: &BTreeMap::new(),
        subcells: &BTreeMap::new(),
        child_interfaces: None,
    };
    let names: Vec<&str> = names.iter().map(String::as_str).collect();
    let groups: Vec<crate::native::FillGroup> = fill_groups
        .iter()
        .map(|instances| crate::native::FillGroup {
            instances: instances.clone(),
            rows: Vec::new(),
            source: None,
        })
        .collect();
    drawn_in(tech, LeastRows::default(), &children, &row(&names), &groups)
}

/// `library`'s cell with a pin of n on m2 over `bbox`, which sets its box,
/// and abutting its neighbours at `edges`.
fn boxed(mut library: Library, bbox: Rect, edges: &[port::Edge]) -> Library {
    let Some(cell::Body::Geometry(geometry)) = library.cells[0].body.as_mut() else {
        panic!("a geometry");
    };
    geometry.pins.push(cell_rust_proto::ledare::Pin {
        net: "n".to_string(),
        layer: "m2".to_string(),
        rect: buffa::MessageField::some(cell_rust_proto::ledare::Rect {
            x0: bbox.x0,
            y0: bbox.y0,
            x1: bbox.x1,
            y1: bbox.y1,
            ..Default::default()
        }),
        ..Default::default()
    });
    geometry.abutting = edges.iter().map(|&e| e.into()).collect();
    library
}

#[test]
fn abutting_cells_keep_an_array_that_a_third_cells_cuts_complete_through_them() {
    // gf180mcuD: cells A, B and C of four rows of via2 each, in 1, 2 and 1
    // columns at the pitch of via2's space, B's right and C's left abutting:
    // A's cuts 380 nm from B's, by the boxes edge to edge, and C's 360 nm
    // from B's where it abuts, the seam's space for via2. Either pair alone
    // has 12 cuts, no array, and B and C alone abut; the three together
    // make a 4 by 4 array through B, which no promise of the two abutting
    // cells' holds: C keeps the rules, past the cuts' reach from B's,
    // 405 nm.
    let pdk = "gf180mcuD";
    let tech = tech(pdk);
    let via2 = via2(&tech);
    assert_eq!(
        (via2.size_nm, via2.array_space_nm, via2.array_reach_nm),
        (260, 360, 400)
    );
    let column = |x0: i64| -> Vec<(&'static str, Rect)> {
        (0..4)
            .map(|j| ("via2", r(x0, j * 520, x0 + 260, j * 520 + 260)))
            .collect()
    };
    let tall = 1820;
    let a = || boxed(drawing(pdk, "a", &column(550)), r(0, 0, 1000, tall), &[]);
    let b = || {
        let mut cuts = column(190);
        cuts.extend(column(710));
        boxed(
            drawing(pdk, "b", &cuts),
            r(0, 0, 1150, tall),
            &[port::Edge::RIGHT],
        )
    };
    let c = || {
        boxed(
            drawing(pdk, "c", &column(180)),
            r(0, 0, 640, tall),
            &[port::Edge::LEFT],
        )
    };
    let cut_gap = |found: &Drawn, k: usize| {
        let right = |cell: &Placed| cell.shapes.iter().map(|s| s.rect.x1).max().expect("cuts");
        let left = |cell: &Placed| cell.shapes.iter().map(|s| s.rect.x0).min().expect("cuts");
        left(&found.cells[k + 1]) - right(&found.cells[k])
    };
    // B and C alone abut, edge to edge, their cuts 360 nm apart.
    let pair = in_a_row(&tech, vec![b(), c()]);
    assert_eq!(pair.cells[1].bbox.x0, pair.cells[0].bbox.x1);
    assert_eq!(cut_gap(&pair, 0), 360);
    // With A before them: A and B stand edge to edge by the rules, 380 nm
    // apart, and C past the reach from B.
    let three = in_a_row(&tech, vec![a(), b(), c()]);
    assert_eq!(cut_gap(&three, 0), 380);
    assert_eq!(cut_gap(&three, 1), 405);
    assert!(three.cells[2].bbox.x0 > three.cells[1].bbox.x1);
}

#[test]
fn two_cells_abut_only_where_each_ones_edge_metal_meets_the_others() {
    // sky130A: two cells 2 um wide and 1 um tall, each abutting at its
    // left and right edges, each with an m1 rail of n along its bottom from
    // edge to edge. Their rails meet at the seam on n: edge to edge.
    let pdk = "sky130A";
    let tech = tech(pdk);
    let cell = |name: &str, shapes: &[(&str, Rect, &str)]| -> Library {
        let mut library = drawing(pdk, name, &[]);
        let Some(cell::Body::Geometry(geometry)) = library.cells[0].body.as_mut() else {
            panic!("a geometry");
        };
        for (layer, r, net) in shapes {
            geometry.shapes.push(cell_rust_proto::ledare::Shape {
                layer: layer.to_string(),
                net: net.to_string(),
                rect: buffa::MessageField::some(cell_rust_proto::ledare::Rect {
                    x0: r.x0,
                    y0: r.y0,
                    x1: r.x1,
                    y1: r.y1,
                    ..Default::default()
                }),
                ..Default::default()
            });
        }
        boxed(
            library,
            r(0, 0, 2000, 1000),
            &[port::Edge::LEFT, port::Edge::RIGHT],
        )
    };
    fn rail(y0: i64, net: &str) -> (&'static str, Rect, &str) {
        ("m1", r(0, y0, 2000, y0 + 300), net)
    }
    let gap = |left: Library, right: Library| {
        let found = in_a_row(&tech, vec![left, right]);
        found.cells[1].bbox.x0 - found.cells[0].bbox.x1
    };
    assert_eq!(
        gap(cell("a", &[rail(0, "n")]), cell("b", &[rail(0, "n")])),
        0
    );
    // Overlapping along the edge, though 100 nm offset: the join would step
    // at the seam, a notch or a corner under m1's width or space, which
    // `finish` refuses: the rules.
    assert!(gap(cell("a", &[rail(0, "n")]), cell("b", &[rail(100, "n")])) > 0);
    // Apart along the edge, each faces the other's ordinary shapes, which
    // keep half a space from the edge: the rules.
    assert!(gap(cell("a", &[rail(0, "n")]), cell("b", &[rail(500, "n")])) > 0);
    // Of two nets, a net within the second cell: the rules.
    assert!(gap(cell("a", &[rail(0, "n")]), cell("b", &[rail(0, "x")])) > 0);
    // On two layers, the second's m1 drawn 100 nm within its edge: no
    // abutting, and the rules keep m1's space between the first's rail and
    // the second's m1.
    let m2 = ("m2", r(0, 0, 2000, 300), "n");
    let within = ("m1", r(100, 0, 2000, 300), "n");
    assert!(gap(cell("a", &[rail(0, "n")]), cell("b", &[m2, within])) > 0);
    // A second shape at the second's edge that meets nothing of the
    // first's: the rules.
    let pad = ("m2", r(0, 600, 400, 800), "n");
    assert!(gap(cell("a", &[rail(0, "n")]), cell("b", &[rail(0, "n"), pad])) > 0);
    // None of either at the edges: nothing to meet, edge to edge.
    let inner = ("m1", r(500, 0, 1500, 300), "n");
    assert_eq!(gap(cell("a", &[inner]), cell("b", &[inner])), 0);
}

/// A Library of one cell, `name`, drawing `shapes`, each a layer, its
/// rectangle and its net, with a pin of n on m2 over `bbox` and abutting
/// its neighbours at `edges`, on `pdk`.
fn edged(
    pdk: &str,
    name: &str,
    shapes: &[(&str, Rect, &str)],
    bbox: Rect,
    edges: &[port::Edge],
) -> Library {
    let mut library = drawing(pdk, name, &[]);
    let Some(cell::Body::Geometry(geometry)) = library.cells[0].body.as_mut() else {
        panic!("a geometry");
    };
    for (layer, r, net) in shapes {
        geometry.shapes.push(cell_rust_proto::ledare::Shape {
            layer: layer.to_string(),
            net: net.to_string(),
            rect: buffa::MessageField::some(cell_rust_proto::ledare::Rect {
                x0: r.x0,
                y0: r.y0,
                x1: r.x1,
                y1: r.y1,
                ..Default::default()
            }),
            ..Default::default()
        });
    }
    boxed(library, bbox, edges)
}

#[test]
fn a_seam_abuts_only_where_its_metal_neither_shorts_nor_crowds() {
    use port::Edge::{LEFT, RIGHT};
    let pdk = "sky130A";
    let tech = tech(pdk);
    let both: &[port::Edge] = &[LEFT, RIGHT];
    let gap = |left: Library, right: Library| {
        let found = in_a_row(&tech, vec![left, right]);
        found.cells[1].bbox.x0 - found.cells[0].bbox.x1
    };
    let tall = r(0, 0, 2000, 2400);
    let m1 = |y0: i64, y1: i64, net: &'static str| ("m1", r(0, y0, 2000, y1), net);
    // Each edge shape of either touches one of the other's on its net,
    // left a's at 0 to 1 um and b's at 1.4 to 2.4, right a's at 0 to 0.3
    // and b's at 0.7 to 2.0: but left a touches right b, which would short
    // a to b. The rules.
    let left = || {
        edged(
            pdk,
            "l",
            &[m1(0, 1000, "a"), m1(1400, 2400, "b")],
            tall,
            both,
        )
    };
    let right = edged(pdk, "r", &[m1(0, 300, "a"), m1(700, 2000, "b")], tall, both);
    assert!(gap(left(), right) > 0);
    // Rails of one net meeting where they face, edge for edge: edge to
    // edge.
    let rails = || [m1(0, 1000, "a"), m1(1400, 2400, "b")];
    assert_eq!(gap(left(), edged(pdk, "r", &rails(), tall, both)), 0);
    // A rail that meets the other's, which keeps no margin, and the other
    // cell's metal of another piece within its margin, 150 nm from the
    // edge and 200 nm above the first's a rail: under m1's 280 nm across a
    // seam, the rules, though each keeps its margin.
    let inset = ("m1", r(150, 1200, 1000, 1300), "b");
    let mut with_inset = rails().to_vec();
    with_inset.push(inset);
    assert!(gap(left(), edged(pdk, "r", &with_inset, tall, both)) > 0);
    assert_eq!(
        crate::seams::space(&tech, LeastRows::default(), "m1", "m1", &["m1"].into()),
        Ok(280)
    );
    // Two shapes both within their edges, m3 150 nm from each, half m3's
    // space, its margin: 300 nm apart, under the seam's 400 for m3, which
    // is the most of any rule whatever the widths, but their margins make
    // the rule's space between them, which `finish` checks of each cell:
    // edge to edge.
    let strap = |x0: i64| ("m3", r(x0, 500, x0 + 300, 1300), "b");
    let mut with_strap = rails().to_vec();
    with_strap.push(strap(1550));
    let mut right = rails().to_vec();
    right.push(strap(150));
    assert_eq!(
        gap(
            edged(pdk, "l", &with_strap, tall, both),
            edged(pdk, "r", &right, tall, both)
        ),
        0
    );
    assert_eq!(
        crate::seams::space(&tech, LeastRows::default(), "m3", "m3", &["m3"].into()),
        Ok(400)
    );
    // A shape of the rail's own piece, overlapping it, 150 nm from the edge
    // and so under the space from the first's b rail: one piece of metal
    // with the rail, which joins the other's, edge to edge.
    let own = ("m1", r(150, 1500, 1000, 1900), "b");
    let mut with_own = rails().to_vec();
    with_own.push(own);
    assert_eq!(gap(left(), edged(pdk, "r", &with_own, tall, both)), 0);
}

/// How far the second of `found`'s two cells stands right of the first's
/// box, and its first shape on `layer` from the first's last.
fn seam_on(found: &Drawn, layer: &str) -> (i64, i64) {
    let on = |k: usize| {
        found.cells[k]
            .shapes
            .iter()
            .filter(|s| s.layer == layer)
            .map(|s| s.rect)
            .collect::<Vec<Rect>>()
    };
    let last = on(0)
        .iter()
        .map(|r| r.x1)
        .max()
        .expect("a shape of the first");
    let first = on(1)
        .iter()
        .map(|r| r.x0)
        .min()
        .expect("a shape of the second");
    (
        found.cells[1].bbox.x0 - found.cells[0].bbox.x1,
        first - last,
    )
}

#[test]
fn an_inset_pair_of_which_either_asks_more_than_its_layers_space_keeps_the_seams() {
    use port::Edge::{LEFT, RIGHT};
    let both: &[port::Edge] = &[LEFT, RIGHT];
    // gf180mcuD's m5 keeps 460 nm at the least (MT.2a), and 600 from metal
    // wider than 10 um both ways (MT.2b), which holds a narrow stub of a
    // wide plate wide (third_party/drc/gf180mcuD/sections/metal.drc).
    let pdk = "gf180mcuD";
    let gf = tech(pdk);
    let m5 = gf.layer("m5").expect("m5");
    assert_eq!(
        (m5.min_space_nm, m5.wide_width_nm, m5.wide_space_nm),
        (460, 10005, 600)
    );
    // A plate of m5 10.005 um square, the least on the grid past "wider
    // than 10 um", 1 um within its cell's right edge, and a narrow stub of it
    // out to 255 nm within the edge; beyond the seam, a narrow pad 255 nm
    // within the other cell's left edge, facing the stub. Each keeps its
    // margin as `finish` sizes it, by its rectangle: 510 nm apart, past
    // MT.2a's 460 but under MT.2b's 600. The stub, of a wide piece, asks
    // more than m5's space, and the pair keeps the seam's 600: the rules.
    let plated = |tall: i64| {
        edged(
            pdk,
            "plated",
            &[
                ("m5", r(0, 0, 10005, tall), "n"),
                ("m5", r(10005, 4000, 10750, 4500), "n"),
            ],
            r(0, 0, 11005, 10005),
            both,
        )
    };
    let pad = |pdk: &str, layer: &str, rect: Rect| {
        edged(
            pdk,
            "pad",
            &[(layer, rect, "n")],
            r(0, 0, 2000, 10000),
            both,
        )
    };
    let m5_pad = || pad(pdk, "m5", r(255, 4000, 1255, 4500));
    let (gap, metal) = seam_on(&in_a_row(&gf, vec![plated(10005), m5_pad()]), "m5");
    assert!(gap > 0);
    assert_eq!(metal, 600);
    // A plate 9 um tall, narrow, with its stub: their margins hold, edge to
    // edge.
    assert_eq!(
        seam_on(&in_a_row(&gf, vec![plated(9000), m5_pad()]), "m5"),
        (0, 510)
    );
    // sky130A: a MIM capacitor's top plate over its m3 bottom plate, and a
    // narrow stub of the bottom plate out to 150 nm within the cell's right
    // edge, half m3's 300 nm; beyond the seam, m3 150 nm within the other
    // cell's left edge, 300 nm from the stub. A row of cells holds every
    // shape of a bottom plate's metal in a cell that draws the top plate at
    // the capacitor's 1.2 um from other metal (`stacking::own_spaces`),
    // which the stub's margin doesn't keep: the rules. Without the top
    // plate, edge to edge.
    let pdk = "sky130A";
    let sky = tech(pdk);
    let capped = |plate: bool| {
        let mut shapes = vec![
            ("m3", r(60, 360, 1140, 1640), "n"),
            ("m3", r(1140, 800, 2850, 1100), "n"),
        ];
        if plate {
            shapes.push(("capm", r(200, 500, 1000, 1500), "n"));
        }
        edged(pdk, "capped", &shapes, r(0, 0, 3000, 10000), both)
    };
    let m3_pad = || pad(pdk, "m3", r(150, 800, 450, 1100));
    let (gap, metal) = seam_on(&in_a_row(&sky, vec![capped(true), m3_pad()]), "m3");
    assert!(gap > 0);
    assert_eq!(metal, 1200);
    assert_eq!(
        seam_on(&in_a_row(&sky, vec![capped(false), m3_pad()]), "m3"),
        (0, 300)
    );
    // Two square contacts, each half the contact's 170 nm within its edge,
    // 170 apart: the seam's table holds every contact 510 nm from another
    // (licon.2c), which it can't tell slotted contacts from square ones by:
    // the rules.
    let contact = |name: &str, x0: i64| {
        edged(
            pdk,
            name,
            &[("contact", r(x0, 4000, x0 + 170, 4170), "n")],
            r(0, 0, 1000, 10000),
            both,
        )
    };
    let (gap, cuts) = seam_on(
        &in_a_row(&sky, vec![contact("l", 745), contact("r", 85)]),
        "contact",
    );
    assert!(gap > 0);
    assert_eq!(cuts, 510);
}

#[test]
fn pieces_that_join_across_a_seam_through_others_are_one_piece_of_metal() {
    use port::Edge::{LEFT, RIGHT};
    let both: &[port::Edge] = &[LEFT, RIGHT];
    // sky130A's m1, 280 nm across a seam, 140 within a cell: each cell's
    // edge shapes at 0 to 0.3 um up, 0.5 to 0.8 and 1.0 to 1.2, each
    // meeting the other's edge for edge, all of n: L1, L2 and L3 of the
    // first, L2 and L3 joined by a bar within its edge; R1, R2 and R3 of
    // the second, R1 and R3 joined by a bar 600 nm within its edge, which
    // passes R2. L1 meets R1, whose piece meets L3 at R3, whose piece meets
    // R2 at L2: one piece of metal, though L1 and R2, 200 nm apart along
    // the edge, meet neither each other nor each other's pieces. Edge to
    // edge.
    let pdk = "sky130A";
    let sky = tech(pdk);
    let tall = r(0, 0, 2000, 1400);
    let first = || {
        edged(
            pdk,
            "l",
            &[
                ("m1", r(1000, 0, 2000, 300), "n"),
                ("m1", r(1000, 500, 2000, 800), "n"),
                ("m1", r(1000, 1000, 2000, 1200), "n"),
                ("m1", r(1000, 500, 1300, 1200), "n"),
            ],
            tall,
            both,
        )
    };
    let second = |bar: bool| {
        let mut shapes = vec![
            ("m1", r(0, 0, 900, 300), "n"),
            ("m1", r(0, 500, 300, 800), "n"),
            ("m1", r(0, 1000, 900, 1200), "n"),
        ];
        if bar {
            shapes.push(("m1", r(600, 0, 900, 1200), "n"));
        }
        edged(pdk, "r", &shapes, tall, both)
    };
    let gap = |found: Drawn| found.cells[1].bbox.x0 - found.cells[0].bbox.x1;
    assert_eq!(gap(in_a_row(&sky, vec![first(), second(true)])), 0);
    // Without the bar, R1 and R3 are two pieces, and L1's and R2's are two
    // pieces of metal 200 nm apart: the rules.
    assert!(gap(in_a_row(&sky, vec![first(), second(false)])) > 0);
}

#[test]
fn a_join_across_seams_that_makes_wide_metal_of_narrow_pieces_keeps_the_rules() {
    use port::Edge::{LEFT, RIGHT};
    let both: &[port::Edge] = &[LEFT, RIGHT];
    // sky130A's m3, wide from 3 um both ways (`stacking::wide_from`): two
    // plates at the seam, 3.2 um tall, 1.5 um and 1.6 um across, each
    // narrow, join 3.1 um across, wide metal, which the decks measure
    // merged and whose wide space neither cell kept from its own metal by
    // its plate. The rules: the seam's 400 nm for m3.
    let pdk = "sky130A";
    let sky = tech(pdk);
    let tall = r(0, 0, 2000, 3400);
    let first = edged(pdk, "l", &[("m3", r(500, 0, 2000, 3200), "n")], tall, both);
    let second = |across: i64| edged(pdk, "r", &[("m3", r(0, 0, across, 3200), "n")], tall, both);
    let found = in_a_row(&sky, vec![first.clone(), second(1600)]);
    assert_eq!(seam_on(&found, "m3"), (400, 400));
    // 1.4 um across: 2.9 um joined, narrow, edge to edge.
    let found = in_a_row(&sky, vec![first, second(1400)]);
    assert_eq!(seam_on(&found, "m3"), (0, 0));
    // gf180mcuD's m5, wide from 10 um both ways: plates 11 um tall in cells
    // of a row, two 3.5 um across, the third's 3.5 too with a narrow stub
    // out to 255 nm within its right edge, a fourth cell's narrow pad 255 nm
    // within its left. Each two plates join 7 um across, narrow, but the
    // three 10.75 um across with the stub, wide metal, whose stub would
    // stand 510 nm from the pad, under MT.2b's 600: the third keeps the
    // rules from the second, the seam's 600 nm, and then, its own plate
    // narrow, abuts the fourth.
    let pdk = "gf180mcuD";
    let gf = tech(pdk);
    let tall = 11000;
    let plate = edged(
        pdk,
        "plate",
        &[("m5", r(0, 0, 3500, tall), "n")],
        r(0, 0, 3500, tall),
        both,
    );
    let stubbed = edged(
        pdk,
        "stubbed",
        &[
            ("m5", r(0, 0, 3500, tall), "n"),
            ("m5", r(3500, 5000, 3745, 5500), "n"),
        ],
        r(0, 0, 4000, tall),
        both,
    );
    let pad = edged(
        pdk,
        "pad",
        &[("m5", r(255, 5000, 1255, 5500), "n")],
        r(0, 0, 2000, tall),
        both,
    );
    let found = in_a_row(&gf, vec![plate.clone(), plate, stubbed, pad]);
    let gaps: Vec<i64> = found
        .cells
        .windows(2)
        .map(|pair| pair[1].bbox.x0 - pair[0].bbox.x1)
        .collect();
    assert_eq!(gaps, [0, 600, 0]);
}

#[test]
fn metal_that_joins_no_top_plate_is_no_bottom_plate_though_its_cell_draws_a_capacitor() {
    use port::Edge::{LEFT, RIGHT};
    let both: &[port::Edge] = &[LEFT, RIGHT];
    // gf180mcuD: a cell with a MIM capacitor, its top plate over its m4
    // bottom plate, and apart from it an m4 plate 12 um square at its right
    // edge, wide metal; beyond the seam, another cell's m4 plate 12 um
    // square at its left edge. The two plates join, wide metal of two wide
    // pieces; the first's joins no top plate, so it is no bottom plate, and
    // nothing of the join asks more than its cells' own pieces: edge to
    // edge. With the plate under the top plate too, it is the capacitor's
    // bottom plate, which the second's isn't: the rules.
    let pdk = "gf180mcuD";
    let gf = tech(pdk);
    let capacitor = |joined: bool| {
        let mut shapes = vec![
            ("m4", r(1000, 1000, 7000, 7000), "b"),
            ("capm", r(1600, 1600, 6400, 6400), "t"),
            ("m4", r(12000, 0, 24000, 12000), "n"),
        ];
        if joined {
            shapes.push(("m4", r(7000, 3000, 12000, 3500), "n"));
        }
        edged(pdk, "capacitor", &shapes, r(0, 0, 24000, 12000), both)
    };
    let plate = || {
        edged(
            pdk,
            "plate",
            &[("m4", r(0, 0, 12000, 12000), "n")],
            r(0, 0, 12000, 12000),
            both,
        )
    };
    let gap = |found: Drawn| found.cells[1].bbox.x0 - found.cells[0].bbox.x1;
    assert_eq!(gap(in_a_row(&gf, vec![capacitor(false), plate()])), 0);
    assert!(gap(in_a_row(&gf, vec![capacitor(true), plate()])) > 0);
}

#[test]
fn joined_poly_that_the_table_holds_further_together_than_alone_keeps_the_rules() {
    use port::Edge::{LEFT, RIGHT};
    let both: &[port::Edge] = &[LEFT, RIGHT];
    // gf180mcuD's poly, 240 nm apart at the least: 400 from poly where a
    // cell draws `hres` (HRES.3), 600 where one draws `res_mk` (PRES.2),
    // as the seam's table holds it. Two cells' poly joins at the seam, the
    // first drawing `hres` 1 um within its edge, the second `res_mk`: the
    // joined poly is held 600 nm from other poly together, more than the
    // first's own 400, which its cell kept: the rules. With `hres` in both,
    // 400 both alone and together: edge to edge.
    let pdk = "gf180mcuD";
    let gf = tech(pdk);
    let held = |drawn: &[&str]| {
        crate::seams::beyond_pieces(
            &gf,
            LeastRows::default(),
            "poly",
            &drawn.iter().copied().collect(),
        )
    };
    assert_eq!(gf.layer("poly").map(|l| l.min_space_nm), Ok(240));
    assert_eq!(held(&["poly", "hres"]), Ok(400));
    assert_eq!(held(&["poly", "res_mk"]), Ok(600));
    let cell = |name: &str, marker: &'static str, x0: i64| {
        edged(
            pdk,
            name,
            &[
                ("poly", r(0, 300, 3000, 700), "n"),
                (marker, r(x0, 200, x0 + 1000, 800), ""),
            ],
            r(0, 0, 3000, 1000),
            both,
        )
    };
    let gap = |found: Drawn| found.cells[1].bbox.x0 - found.cells[0].bbox.x1;
    let first = || cell("first", "hres", 1000);
    assert!(gap(in_a_row(&gf, vec![first(), cell("second", "res_mk", 1000)])) > 0);
    assert_eq!(
        gap(in_a_row(&gf, vec![first(), cell("second", "hres", 1000)])),
        0
    );
}

#[test]
fn cells_of_an_exclude_fill_group_keep_no_fill_markers_space_between_them() {
    // gf180mcuD: two cells under NDMY, its fill exclusion, edge to edge
    // with their boxes, which keeps 20 um from another's (DE.4), each its
    // box stated fill-sensitive (PMNDMY), and m1 within them. Of no group,
    // or one of which only one is, they keep it; of one group, whose
    // statement draws NDMY over the box of their stated areas where those
    // stand nearer than 20 um, they keep none, and stand as the rules
    // between their m1 allow.
    let pdk = "gf180mcuD";
    let gf = tech(pdk);
    assert_eq!(gf.layer("ndmy").map(|l| l.min_space_nm), Ok(20000));
    let marked = |name: &str, stated: Rect| {
        edged(
            pdk,
            name,
            &[
                ("ndmy", r(0, 0, 2000, 1000), ""),
                ("pmndmy", stated, ""),
                ("m1", r(500, 300, 1500, 700), "n"),
            ],
            r(0, 0, 2000, 1000),
            &[],
        )
    };
    let whole = r(0, 0, 2000, 1000);
    let gap = |a: Rect, b: Rect, groups: &[Vec<String>]| {
        let found = in_a_row_grouped(&gf, vec![marked("a", a), marked("b", b)], groups);
        found.cells[1].bbox.x0 - found.cells[0].bbox.x1
    };
    let group = |names: &[&str]| names.iter().map(|n| n.to_string()).collect::<Vec<_>>();
    let both = [group(&["A1", "A2"])];
    assert_eq!(gap(whole, whole, &[]), 20000);
    assert_eq!(gap(whole, whole, &[group(&["A1"]), group(&["A2"])]), 20000);
    assert!(gap(whole, whole, &both) < 1000);
    // Each NDMY reaching the facing edge, its cell's stated area further
    // back, as a MIM capacitor's own NDMY over its bottom plate beyond the
    // area that its cell states: the statement would draw no NDMY between
    // them where the areas stand 20 um apart or more, and none over the
    // markers that the areas don't cover, so the markers keep the space.
    let back = (r(0, 0, 1000, 1000), r(1000, 0, 2000, 1000));
    assert_eq!(gap(back.0, back.1, &both), 20000);
}

#[test]
fn a_cell_keeps_the_fill_exclusions_space_from_where_a_group_will_draw_it() {
    // gf180mcuD: A1, 40 um tall, and A2, 1 um tall, of one `exclude_fill`
    // group, each under NDMY within its stated area; A3, of no group, its
    // NDMY 30 um up. A2's own NDMY stands 29 um below A3's, past the space,
    // so A3 would keep only A1's 20 um, 18 um from A2's box; but the
    // group's statement draws NDMY over the box of A1's and A2's areas, 40
    // um tall up to A2's right edge, from which A3 keeps the 20 um.
    let pdk = "gf180mcuD";
    let gf = tech(pdk);
    let cell = |name: &str, tall: i64, marked: Rect, stated: bool| {
        let mut shapes = vec![("ndmy", marked, ""), ("m1", r(500, 300, 1500, 700), "n")];
        if stated {
            shapes.push(("pmndmy", marked, ""));
        }
        edged(pdk, name, &shapes, r(0, 0, 2000, tall), &[])
    };
    let found = in_a_row_grouped(
        &gf,
        vec![
            cell("tall", 40000, r(0, 0, 2000, 40000), true),
            cell("short", 1000, r(0, 0, 2000, 1000), true),
            cell("plain", 40000, r(0, 30000, 2000, 31000), false),
        ],
        &[["A1", "A2"].map(String::from).to_vec()],
    );
    assert!(found.cells[1].bbox.x0 - found.cells[0].bbox.x1 < 1000);
    assert_eq!(found.cells[2].bbox.x0 - found.cells[1].bbox.x1, 20000);
}

#[test]
fn a_grouped_cell_keeps_the_space_where_its_groups_box_would_come_near_another_marker() {
    // gf180mcuD, Sol's case, left to right: A1, of no group, 6 um wide and
    // 55 um tall, its NDMY over [0, 5] x [50, 55] um; A2, 5 um square, and
    // A3, 5 by 55 um, of one group, each under NDMY within its stated
    // area. Under the waiver A2 would stand over [6, 11] x [0, 5] and A3,
    // keeping A1's 20 um, over [25, 30] x [0, 55], 14 um from A2; but the
    // box over their areas that the group's statement would then draw
    // would stand 1 um from A1's NDMY, which breaks DE.4. So A3 keeps the
    // whole space from A2, and their areas, 20 um apart, have no box.
    let pdk = "gf180mcuD";
    let gf = tech(pdk);
    let um = 1000;
    let cell = |name: &str, wide: i64, tall: i64, marked: Rect, stated: bool| {
        let mut shapes = vec![("ndmy", marked, ""), ("m1", r(500, 300, 1500, 700), "n")];
        if stated {
            shapes.push(("pmndmy", marked, ""));
        }
        edged(pdk, name, &shapes, r(0, 0, wide, tall), &[])
    };
    let found = in_a_row_grouped(
        &gf,
        vec![
            cell("a", 6 * um, 55 * um, r(0, 50 * um, 5 * um, 55 * um), false),
            cell("b", 5 * um, 5 * um, r(0, 0, 5 * um, 5 * um), true),
            cell("c", 5 * um, 55 * um, r(0, 0, 5 * um, 55 * um), true),
        ],
        &[["A2", "A3"].map(String::from).to_vec()],
    );
    let [a, b, c] = [0, 1, 2].map(|k| found.cells[k].bbox);
    assert_eq!((b.x0 - a.x0, b.x1 - a.x0), (6 * um, 11 * um));
    assert_eq!(c.x0 - b.x1, 20 * um);
}

#[test]
fn a_grouped_cell_keeps_the_space_where_its_groups_box_would_come_near_another_groups() {
    // gf180mcuD, Sol's case, left to right: A1 over [0, 5] x [0, 55] um
    // and A2 over [5, 27] x [0, 5], of one group, each under NDMY within
    // its stated area, their box [0, 27] x [0, 55]; A3 over [28, 33] x
    // [75, 80] and A4 over [x, x + 5] x [25, 75], of another. A4 keeps the
    // first box's 20 um, at x = 47, 14 um from A3 under the waiver; but the
    // second box, [28, 52] x [25, 80], would then stand 1 um from the
    // first, which no marker of a cell shows. So A4 keeps the whole space
    // from A3, and their areas, 20 um apart, have no box.
    let pdk = "gf180mcuD";
    let gf = tech(pdk);
    let um = 1000;
    let cell = |name: &str, wide: i64, tall: i64, marked: Rect| {
        let shapes = [
            ("ndmy", marked, ""),
            ("pmndmy", marked, ""),
            ("m1", r(500, 300, 1500, 700), "n"),
        ];
        edged(pdk, name, &shapes, r(0, 0, wide, tall), &[])
    };
    let found = in_a_row_grouped(
        &gf,
        vec![
            cell("tall", 5 * um, 55 * um, r(0, 0, 5 * um, 55 * um)),
            cell("wide", 23 * um, 5 * um, r(0, 0, 22 * um, 5 * um)),
            cell("high", 5 * um, 80 * um, r(0, 75 * um, 5 * um, 80 * um)),
            cell("long", 5 * um, 75 * um, r(0, 25 * um, 5 * um, 75 * um)),
        ],
        &[
            ["A1", "A2"].map(String::from).to_vec(),
            ["A3", "A4"].map(String::from).to_vec(),
        ],
    );
    let [a1, a2, a3, a4] = [0, 1, 2, 3].map(|k| found.cells[k].bbox);
    assert_eq!(
        (a2.x0 - a1.x0, a3.x0 - a1.x0),
        (5 * um, 28 * um),
        "{a1:?} {a2:?} {a3:?}"
    );
    assert_eq!(a4.x0 - a3.x1, 20 * um);
}

#[test]
fn a_grouped_cell_keeps_the_space_where_its_groups_box_would_touch_another_marker() {
    // gf180mcuD: A1, of no group, 5 um wide and 55 um tall, its NDMY over
    // its top 5 um, edge to edge with A2, 5 um square, of a group with A3,
    // 5 by 55 um, each under NDMY within its stated area. Under the
    // waiver A3 would stand 15 um from A2, keeping A1's 20 um, and the
    // box over their areas would touch A1's NDMY along A2's left edge: one
    // piece, whose outline the placement doesn't measure. So A3 keeps the
    // whole space from A2.
    let pdk = "gf180mcuD";
    let gf = tech(pdk);
    let um = 1000;
    let cell = |name: &str, tall: i64, marked: Rect, stated: bool| {
        let mut shapes = vec![("ndmy", marked, ""), ("m1", r(500, 300, 1500, 700), "n")];
        if stated {
            shapes.push(("pmndmy", marked, ""));
        }
        edged(pdk, name, &shapes, r(0, 0, 5 * um, tall), &[])
    };
    let found = in_a_row_grouped(
        &gf,
        vec![
            cell("a", 55 * um, r(0, 50 * um, 5 * um, 55 * um), false),
            cell("b", 5 * um, r(0, 0, 5 * um, 5 * um), true),
            cell("c", 55 * um, r(0, 0, 5 * um, 55 * um), true),
        ],
        &[["A2", "A3"].map(String::from).to_vec()],
    );
    let [a, b, c] = [0, 1, 2].map(|k| found.cells[k].bbox);
    assert_eq!(b.x0, a.x1, "{a:?} {b:?}");
    assert_eq!(c.x0 - b.x1, 20 * um);
}

#[test]
fn a_mirrored_row_waives_the_space_only_where_both_halves_do() {
    // gf180mcuD, Sol's case: a mirrored row A1 A2 | A3 A4 of one cell, 6 um
    // wide, under NDMY 5 um wide within its stated area, the left half
    // mirrored, and A3 and A4 alone of one group. The waiver would let A4
    // stand edge to edge with A3, their NDMY 1 um apart, which their
    // statement merges; but A1 and A2, their images, of no group, would
    // stand so too, 1 um apart unmerged. So each pair keeps the whole 20
    // um between its NDMY, 19 um between the cells, and A2 and A3 the 20
    // um across the axis, their cells 20 um apart as their NDMY reach the
    // facing edges; and so, turned by half a turn, the left by 180 degrees
    // and the right by 180, A2's and A3's NDMY then 1 um back from the
    // axis, their cells 18 um apart.
    let pdk = "gf180mcuD";
    let gf = tech(pdk);
    let um = 1000;
    let marked = r(0, 0, 5 * um, 5 * um);
    let cell = edged(
        pdk,
        "c",
        &[
            ("ndmy", marked, ""),
            ("pmndmy", marked, ""),
            ("m1", r(500, 300, 1500, 700), "n"),
        ],
        r(0, 0, 6 * um, 5 * um),
        &[],
    );
    let groups = [["A3", "A4"].map(String::from).to_vec()];
    for turn in [0, 180] {
        let turned: Vec<(&str, i64)> = if turn == 0 {
            Vec::new()
        } else {
            ["A1", "A2", "A3", "A4"].map(|n| (n, turn)).to_vec()
        };
        let found = placed_as(&gf, vec![cell.clone(); 4], &groups, &|names| {
            named(
                "cells",
                &names[..2],
                Some(&names[2..]),
                &names[..2],
                &turned,
            )
        })
        .expect("placed");
        backstop_holds(&gf, &found);
        let gaps: Vec<i64> = found
            .cells
            .windows(2)
            .map(|w| w[1].bbox.x0 - w[0].bbox.x1)
            .collect();
        let ndmy: Vec<Rect> = found
            .cells
            .iter()
            .flat_map(|c| c.shapes.iter())
            .filter(|s| s.layer == "ndmy")
            .map(|s| s.rect)
            .collect();
        let axis = if turn == 0 { 20 * um } else { 18 * um };
        assert_eq!(gaps, [19 * um, axis, 19 * um], "turned {turn}");
        for pair in ndmy.windows(2) {
            assert!(
                pair[1].x0 - pair[0].x1 >= 20 * um,
                "turned {turn}: {ndmy:?}, {gaps:?}"
            );
        }
    }
}

#[test]
fn a_mirrored_rows_cell_keeps_the_space_from_a_box_that_only_the_other_half_draws() {
    // gf180mcuD: a mirrored row A1 A2 A3 | A4 A5 A6, the left half
    // mirrored, A2 and A3 alone of one group. A3 and A4, 2 um wide and 40
    // um tall, under NDMY within their stated areas; A2 and A5, 22 um wide
    // and 1 um tall, stated whole, their NDMY over the 2 um furthest from
    // the axis, so that their areas meet A3's and A4's while their NDMY
    // stand 20 um off; A1 and A6, of no group, their NDMY 30 um up. The
    // left group's box spans A3 and A2, 40 um tall. A6 would stand by the
    // right half alone, of no group, beside A5, its NDMY 29 um above A5's;
    // but A1, its image, would then stand by that box. With the existing
    // cells of the right half taking their images' groups too, the box
    // stands reflected over A4 and A5, and A6 keeps 20 um from it, and so
    // A1 from the left's.
    let pdk = "gf180mcuD";
    let gf = tech(pdk);
    let um = 1000;
    let m1 = ("m1", r(500, 300, 1500, 700), "n");
    let tall = edged(
        pdk,
        "t",
        &[
            ("ndmy", r(0, 0, 2 * um, 40 * um), ""),
            ("pmndmy", r(0, 0, 2 * um, 40 * um), ""),
            m1,
        ],
        r(0, 0, 2 * um, 40 * um),
        &[],
    );
    let wide = edged(
        pdk,
        "s",
        &[
            ("ndmy", r(20 * um, 0, 22 * um, um), ""),
            ("pmndmy", r(0, 0, 22 * um, um), ""),
            m1,
        ],
        r(0, 0, 22 * um, um),
        &[],
    );
    let plain = edged(
        pdk,
        "p",
        &[("ndmy", r(0, 30 * um, 2 * um, 31 * um), ""), m1],
        r(0, 0, 2 * um, 40 * um),
        &[],
    );
    let found = placed_as(
        &gf,
        vec![plain.clone(), wide.clone(), tall.clone(), tall, wide, plain],
        &[["A2", "A3"].map(String::from).to_vec()],
        &|names| named("cells", &names[..3], Some(&names[3..]), &names[..3], &[]),
    )
    .expect("placed");
    backstop_holds(&gf, &found);
    let gaps: Vec<i64> = found
        .cells
        .windows(2)
        .map(|w| w[1].bbox.x0 - w[0].bbox.x1)
        .collect();
    assert_eq!((gaps[0], gaps[4]), (20 * um, 20 * um), "{gaps:?}");
}

#[test]
fn a_group_with_a_cell_drawn_elsewhere_is_never_placed_under_the_waiver() {
    // gf180mcuD: A1 and A2 of one group, each under NDMY within its stated
    // area, A2 an external GDS, whose shapes the placement doesn't know:
    // it refuses the row rather than place A2 by its pins alone, so it
    // waives no space beside a cell that isn't wholly in the request.
    let pdk = "gf180mcuD";
    let gf = tech(pdk);
    let marked = |name: &str| {
        edged(
            pdk,
            name,
            &[
                ("ndmy", r(0, 0, 2000, 1000), ""),
                ("pmndmy", r(0, 0, 2000, 1000), ""),
            ],
            r(0, 0, 2000, 1000),
            &[],
        )
    };
    let mut elsewhere = marked("b");
    elsewhere.cells[0].body = Some(cell::Body::from(
        cell_rust_proto::ledare::ExternalGds::default(),
    ));
    let Err(refused) = placed_in_a_row(
        &gf,
        vec![marked("a"), elsewhere],
        &[["A1", "A2"].map(String::from).to_vec()],
    ) else {
        panic!("placed beside a cell drawn elsewhere");
    };
    let words = refused.to_string();
    assert!(words.contains("its cell b is drawn elsewhere"), "{words}");
}

#[test]
fn a_lone_area_near_a_clusters_box_joins_it() {
    // gf180mcuD: A1, 40 um tall, and A2, 22 um wide and 1 um tall, of one
    // group, their areas a cluster whose box is 40 um tall; A3, of the
    // group too, its area from 30 to 31 um up, 22 um and more from A1's
    // area and 29 um above A2's, but beside the box, which it joins, as
    // two boxes so near would break DE.4: the box then spans A3. A4, of no
    // group, its NDMY at the bottom, 29 um below A3's, keeps the 20 um from
    // that box, past A3's right edge.
    let pdk = "gf180mcuD";
    let gf = tech(pdk);
    let um = 1000;
    let cell = |name: &str, wide: i64, tall: i64, marked: Rect, stated: bool| {
        let mut shapes = vec![("ndmy", marked, ""), ("m1", r(500, 300, 1500, 700), "n")];
        if stated {
            shapes.push(("pmndmy", marked, ""));
        }
        edged(pdk, name, &shapes, r(0, 0, wide, tall), &[])
    };
    let found = in_a_row_grouped(
        &gf,
        vec![
            cell("tall", 2 * um, 40 * um, r(0, 0, 2 * um, 40 * um), true),
            cell("wide", 22 * um, um, r(0, 0, 22 * um, um), true),
            cell(
                "lone",
                2 * um,
                31 * um,
                r(0, 30 * um, 2 * um, 31 * um),
                true,
            ),
            cell("plain", 2 * um, 40 * um, r(0, 0, 2 * um, um), false),
        ],
        &[["A1", "A2", "A3"].map(String::from).to_vec()],
    );
    let [a1, _, a3, a4] = [0, 1, 2, 3].map(|k| found.cells[k].bbox);
    assert!(a3.x0 - a1.x1 >= 20 * um, "{a1:?} {a3:?}");
    assert_eq!(a4.x0 - a3.x1, 20 * um);
}

#[test]
fn a_mirrored_rows_every_seam_abuts_on_its_own_instances_nets() {
    // sky130A: a mirrored row A1 A2 | A3 A4, the inner two of cell c and the
    // outer two of cell d, each of the left mirrored: c's rail of its port
    // p at its right edge, d's at its left, so that A3's meets A4's, and A2's
    // meets A1's on the left, each on the net that its instance joins p
    // to. With A1's p on the net of the others', every seam abuts; with
    // A1's on another, the left's seam would short it, and the right's
    // matching seam doesn't excuse it: A4 stands by the rules, and so its
    // image A1.
    let pdk = "sky130A";
    let tech = tech(pdk);
    use port::Edge::{LEFT, RIGHT};
    let rail = ("m1", r(0, 0, 2000, 300), "p");
    let c = edged(
        pdk,
        "c",
        &[("m1", r(1000, 0, 2000, 300), "p")],
        r(0, 0, 2000, 1000),
        &[LEFT, RIGHT],
    );
    let d = edged(pdk, "d", &[rail], r(0, 0, 2000, 1000), &[LEFT, RIGHT]);
    let place = |outer_left: &str| -> Drawn {
        let instance = |name: &str, module: &str, net: &str| Instance {
            name: name.to_string(),
            module: module.to_string(),
            connections: vec![
                circuit_rust_proto::ledare::Connection {
                    port: "n".to_string(),
                    net: "n".to_string(),
                    ..Default::default()
                },
                circuit_rust_proto::ledare::Connection {
                    port: "p".to_string(),
                    net: net.to_string(),
                    ..Default::default()
                },
            ],
            ..Default::default()
        };
        let instances: BTreeMap<String, Instance> = [
            instance("A1", "d", outer_left),
            instance("A2", "c", "q"),
            instance("A3", "c", "q"),
            instance("A4", "d", "q"),
        ]
        .into_iter()
        .map(|i| (i.name.clone(), i))
        .collect();
        let cells: BTreeMap<String, Library> = [c.clone(), d.clone()]
            .into_iter()
            .map(|l| (l.top.clone(), l))
            .collect();
        let children = Children {
            instances: &instances,
            cells: &cells,
            differing: &BTreeSet::new(),
            modules: &BTreeMap::new(),
            subcells: &BTreeMap::new(),
            child_interfaces: None,
        };
        let row = named(
            "cells",
            &["A1", "A2"],
            Some(&["A3", "A4"]),
            &["A1", "A2"],
            &[],
        );
        drawn(&tech, LeastRows::default(), &children, &row).expect("placed")
    };
    let gaps = |found: &Drawn| -> Vec<i64> {
        found
            .cells
            .windows(2)
            .map(|w| w[1].bbox.x0 - w[0].bbox.x1)
            .collect()
    };
    assert_eq!(gaps(&place("q")), [0, 0, 0]);
    let shorted = gaps(&place("other"));
    assert_eq!(shorted[1], 0, "{shorted:?}");
    assert!(shorted[0] > 0 && shorted[2] == shorted[0], "{shorted:?}");
}

/// `library` with pins of its port n, each on a layer at a rectangle.
fn with_pins(mut library: Library, pins: &[(&str, Rect)]) -> Library {
    use cell_rust_proto::ledare::{Pin as PinMessage, Rect as RectMessage};
    let Some(cell::Body::Geometry(geometry)) = library.cells[0].body.as_mut() else {
        panic!("a cell of shapes");
    };
    for (layer, rect) in pins {
        geometry.pins.push(PinMessage {
            net: "n".to_string(),
            layer: layer.to_string(),
            rect: buffa::MessageField::some(RectMessage {
                x0: rect.x0,
                y0: rect.y0,
                x1: rect.x1,
                y1: rect.y1,
                ..Default::default()
            }),
            ..Default::default()
        });
    }
    library
}

/// `library`'s top placed alone, as instance A1, its port n on the net n,
/// on `tech`'s rules, its module declaring no pairs, so that it stands
/// centred on the row's axis.
fn alone(tech: &Tech, library: Library) -> Drawn {
    let instance = Instance {
        name: "A1".to_string(),
        module: library.top.clone(),
        connections: vec![circuit_rust_proto::ledare::Connection {
            port: "n".to_string(),
            net: "n".to_string(),
            ..Default::default()
        }],
        ..Default::default()
    };
    let instances: BTreeMap<String, Instance> = [("A1".to_string(), instance)].into();
    let module = Module {
        name: library.top.clone(),
        ..Default::default()
    };
    let modules: BTreeMap<String, Module> = [(library.top.clone(), module)].into();
    let cells: BTreeMap<String, Library> = [(library.top.clone(), library)].into();
    let children = Children {
        instances: &instances,
        cells: &cells,
        differing: &BTreeSet::new(),
        modules: &modules,
        subcells: &BTreeMap::new(),
        child_interfaces: None,
    };
    drawn(
        tech,
        LeastRows::default(),
        &children,
        &row(&["A1"], &[], &[]),
    )
    .expect("placed")
}

/// Each pin's refused cuts, by its cut alone, in the cell's order of its
/// pins.
fn refused_cuts(found: &Drawn) -> Vec<Vec<&str>> {
    found.cells[0]
        .pins
        .iter()
        .map(|p| p.no_cuts.iter().map(|(cut, _)| cut.as_str()).collect())
        .collect()
}

#[test]
fn a_pin_refuses_the_cuts_that_its_cells_mim_plate_stands_too_near() {
    // A sky130A MIM capacitor: its top plate, capm, 2 um square, its
    // bottom plate's m3 around it by capm.3's 0.14 um, a strip of m3 on
    // from it to the right, a top plate's cut, capm_via, and m4 over the
    // plate. Pins of its port on the strip, 0.3, 0.1 and 0.6 um right of
    // the top plate, and on the m4 over it. A via at a pin draws its cut
    // within the pin's metal: sky130A's decks ask via3 0.4 um from the top
    // plate (the capacitor's space from its top plate to its plate's cuts,
    // capm_via, on via3's GDS layer) and via2 0.14 um (capm.8), which the
    // rules' spaces between the layers, by which the proof keeps a via
    // from the shapes drawn before it, don't ask. So the pin 0.3 um away
    // refuses via3; 0.1 um away, via2 and via3; 0.6 um away, none; on the
    // plate's m4, via2 and via3, as a via there down to m2 would draw them
    // over the plate, while via4 over the plate asks nothing of it.
    let sky = tech("sky130A");
    let mim = with_pins(
        drawing(
            "sky130A",
            "mim",
            &[
                ("capm", r(0, 0, 2000, 2000)),
                ("m3", r(-140, -140, 2140, 2140)),
                ("m3", r(2140, 0, 2900, 300)),
                ("capm_via", r(900, 900, 1100, 1100)),
                ("m4", r(0, 0, 2000, 2000)),
            ],
        ),
        &[
            ("m3", r(2300, 0, 2600, 300)),
            ("m3", r(2100, 0, 2400, 300)),
            ("m3", r(2600, 0, 2900, 300)),
            ("m4", r(0, 0, 2000, 2000)),
        ],
    );
    let found = alone(&sky, mim);
    assert_eq!(
        refused_cuts(&found),
        [
            vec!["via3"],
            vec!["via2", "via3"],
            vec![],
            vec!["via2", "via3"]
        ]
    );
    let words: Vec<&str> = found.cells[0].pins[1]
        .no_cuts
        .iter()
        .map(|(_, why)| why.as_str())
        .collect();
    assert_eq!(
        words,
        [
            "A1's capm stands 0.1 um from its metal, where capm asks 0.14 um of via2 \
             (rows/seams.rs)",
            "A1's capm stands 0.1 um from its metal, where capm asks 0.4 um of via3 \
             (rows/seams.rs)",
        ]
    );
}

#[test]
fn a_pin_on_a_mim_bottom_plate_refuses_a_via3_on_gf180mcu() {
    // A gf180mcuD MIM capacitor: its top plate, capm, 5 um square, its
    // bottom plate's m4 around it by MIMTM.3's 0.6 um, a top plate's cut
    // and m5 over the plate, and m4 pins of its port: one on a strip that
    // touches the bottom plate, 0.6 um right of the top plate; one on an
    // island of m4 of its own, 2 um right of it; and one on the bottom
    // plate, 0.1 um right of the top plate. The decks refuse via3 on the
    // bottom plate's metal, Metal4 that interacts with FuseTop, outside
    // FuseTop (MIMTM.10, as third_party/drc/gf180mcuD/sections/metal.drc codes it), so
    // the pins of the plate's metal refuse via3, however far from the top
    // plate, and the island none. The pin 0.1 um from the top plate refuses
    // via4 too, which the seam's table holds 0.4 um from it (the
    // capacitor's space from its top plate to its plate's cuts, on via4's
    // GDS layer, for MIMTM.5's 0.4 um between the top plate and a Via4 on
    // the bottom plate), bottom up.
    let gf = tech("gf180mcuD");
    let mim = with_pins(
        drawing(
            "gf180mcuD",
            "mim",
            &[
                ("capm", r(0, 0, 5000, 5000)),
                ("m4", r(-600, -600, 5600, 5600)),
                ("m4", r(5600, 0, 6000, 400)),
                ("m4", r(7000, 0, 7400, 400)),
                ("capm_via", r(2000, 2000, 2260, 2260)),
                ("m5", r(0, 0, 5000, 5000)),
            ],
        ),
        &[
            ("m4", r(5600, 0, 6000, 400)),
            ("m4", r(7000, 0, 7400, 400)),
            ("m4", r(5100, 0, 5500, 400)),
        ],
    );
    let found = alone(&gf, mim);
    assert_eq!(
        refused_cuts(&found),
        [vec!["via3"], vec![], vec!["via3", "via4"]]
    );
    assert_eq!(
        found.cells[0].pins[0].no_cuts[0].1,
        "its metal is of A1's MIM capacitor's bottom plate, on m4, which gf180mcuD's decks \
         reach from above alone: no via3 on it (MIMTM.10)"
    );
    // sky130A's bottom plate takes via2 from below: no capacitor refuses a cut
    // there by itself (`CapacitorLayout.forbidden_bottom_cuts`).
    let sky = tech("sky130A");
    assert!(
        sky.pdk()
            .layout
            .capacitors
            .iter()
            .all(|c| c.forbidden_bottom_cuts.is_empty())
    );
}

#[test]
fn the_bound_keeps_what_any_rule_asks_of_a_cut_that_it_stands_for_and_measures_the_rest() {
    // A bound keeps, on each cut of the routing that it stands for, the
    // largest seam's space between a layer below the routing's metals that
    // its cells draw and the routing's (`seams::space`), less how far within
    // the bound the cells' shapes on that layer come nearest an edge; it
    // stands for no metal of the routing. A top plate flush
    // with the cell's left edge, as no DRC-clean cell draws it, so that its
    // spaces from other layers show: on sky130A the bound stands for no
    // layer of the routing, and the plate's 0.5 um of m3 (capm.11), its 0.4
    // of via3 (its space to its plate's cuts, which share via3's GDS layer)
    // and its 0.14 of via2 (capm.8) are the seam's spaces by which the proof
    // measures the routing against the cell's shapes (`Drawn::crosses`);
    // the m3 within it, of the plate's
    // piece, is an object that keeps the bottom plate's 1.2 um from every
    // net.
    let sky = tech("sky130A");
    let plate = drawing(
        "sky130A",
        "plate",
        &[
            ("capm", r(0, 0, 2000, 2000)),
            ("m3", r(900, 900, 1100, 1100)),
        ],
    );
    let found = alone(&sky, plate);
    assert!(found.bound_spaces.is_empty(), "{:?}", found.bound_spaces);
    for (other, nm) in [("m3", 500), ("via3", 400), ("via2", 140)] {
        assert!(
            found
                .crosses
                .iter()
                .any(|(l, o, n)| l == "capm" && o == other && *n == nm),
            "{other}: {:?}",
            found.crosses
        );
    }
    let open: Vec<(&str, i64, i64)> = found.cells[0]
        .open
        .iter()
        .map(|o| (o.shape.layer.as_str(), o.space, o.net_space))
        .collect();
    assert_eq!(open, [("m3", 1200, 1200)]);
    // On gf180mcuD, the plate's cuts 0.1 um in: the bound stands for via4,
    // on whose GDS layer they are, and the seam's table holds via4 0.4 um
    // from the plate and 0.5 from its cuts (MIMTM.5 and MIMTM.9,
    // conservatively, whatever the via4), less 0.1, past via4's 0.26; its
    // m5, flush and 5 um across, is an object of its own. A cell's via4 of
    // its own, flush with an edge, asks no more of the routing's via4 than
    // its space: the proof keeps the two the cut's space, and the arrays'
    // rule the arrays' (`array_rule`).
    let gf = tech("gf180mcuD");
    let plate = drawing(
        "gf180mcuD",
        "plate",
        &[
            ("capm", r(0, 0, 5000, 5000)),
            ("capm_via", r(100, 2000, 360, 2260)),
            ("m5", r(0, 0, 5000, 5000)),
        ],
    );
    assert_eq!(alone(&gf, plate).bound_spaces, [("via4".to_string(), 400)]);
    let cuts = drawing(
        "gf180mcuD",
        "cuts",
        &[
            ("m4", r(0, 0, 1000, 1000)),
            ("via4", r(0, 0, 260, 260)),
            ("m5", r(0, 0, 1000, 1000)),
        ],
    );
    assert!(
        !alone(&gf, cuts)
            .bound_spaces
            .iter()
            .any(|(l, _)| l == "via4"),
        "via4"
    );
}

#[test]
fn a_bottom_plates_metal_keeps_its_space_as_an_object_of_every_net() {
    // sky130A: a MIM capacitor's bottom plate keeps 1.2 um from every m3
    // polygon that doesn't touch it, whatever its net (capm.2b_a), which
    // each shape of the plate's metal, a piece that holds a shape under the
    // top plate, keeps as an object (`stacking::bottom_plates`), of its own
    // net too. Two m3 strips of the cell's, which join no plate, keep m3's
    // drawn space, 0.3 um, not the plate's.
    let sky = tech("sky130A");
    let apart = drawing(
        "sky130A",
        "apart",
        &[
            ("capm", r(2140, 2140, 3860, 3860)),
            ("m3", r(2000, 2000, 4000, 4000)),
            ("m3", r(0, 0, 300, 6000)),
            ("m3", r(5700, 0, 6000, 6000)),
        ],
    );
    let found = alone(&sky, apart);
    assert!(found.bound_spaces.is_empty(), "{:?}", found.bound_spaces);
    let open: Vec<(i64, i64)> = found.cells[0]
        .open
        .iter()
        .map(|o| (o.space, o.net_space))
        .collect();
    assert_eq!(open, [(1200, 1200), (300, 300), (300, 300)]);
    // gf180mcuD, whose decks grow the plate by its reach and hold it from
    // every shape of its metal, its own net's too (MIMTM.1,
    // `Capacitor.plate_reach_nm`): the plate's metal keeps the capacitor's
    // space of its own net as well, from the plate as drawn, which holds the
    // grown plate within it.
    let gf = tech("gf180mcuD");
    let space = gf
        .pdk()
        .layout
        .capacitors
        .iter()
        .find(|c| c.plate_reach_nm > 0)
        .expect("a capacitor with a reach")
        .space_nm;
    let plate = drawing(
        "gf180mcuD",
        "plate",
        &[
            ("capm", r(2600, 2600, 7400, 7400)),
            ("m4", r(2000, 2000, 8000, 8000)),
        ],
    );
    let found = alone(&gf, plate);
    let open: Vec<(i64, i64)> = found.cells[0]
        .open
        .iter()
        .map(|o| (o.space, o.net_space))
        .collect();
    assert_eq!(open, [(space, space)]);
}

#[test]
fn the_bound_stands_for_a_layer_that_the_decks_cant_tell_from_what_its_cells_draw() {
    // A sky130A cell that draws a top plate's cut, capm_via, on via3's GDS
    // layer: its bound stands for via3, whose own shapes in a cell are
    // objects of their own, as a parent's via3 over the cell would be a top
    // plate's cut to the decks. A cell that draws no capm_via leaves via3 to
    // its objects (`bound_layers`).
    let sky = tech("sky130A");
    let plate = drawing(
        "sky130A",
        "plate",
        &[
            ("capm", r(0, 0, 2000, 2000)),
            ("capm_via", r(900, 900, 1100, 1100)),
        ],
    );
    let found = alone(&sky, plate);
    assert!(object_layers(&sky).contains("via3"));
    assert!(!bound_layers(&sky).iter().any(|l| l == "via3"));
    assert!(
        found.layers.iter().any(|l| l == "via3"),
        "{:?}",
        found.layers
    );
    let bare = drawing("sky130A", "bare", &[("m1", r(0, 0, 1000, 1000))]);
    assert!(!alone(&sky, bare).layers.iter().any(|l| l == "via3"));
}

#[test]
fn a_pin_met_to_a_mim_bottom_plates_pin_refuses_what_the_plate_refuses() {
    // gf180mcuD: a row above of a MIM capacitor, its top plate 5 um square,
    // its bottom plate's m4 around it by 0.6 um and a strip of m4 down to
    // its bottom edge, its pin of p there, 0.6 um from the top plate, which
    // refuses via3 (MIMTM.10); and a row below of an m4 pad, its pin of p
    // at its top edge, met to the plate's: the meet's pins touch, and the
    // decks merge their metal, so the pad's pin is the plate too and
    // refuses via3, saying whose pin it takes it from (`met_no_cuts`).
    let pdk = "gf180mcuD";
    let tech = tech(pdk);
    let instance = |name: &str, module: &str| Instance {
        name: name.to_string(),
        module: module.to_string(),
        connections: vec![circuit_rust_proto::ledare::Connection {
            port: "n".to_string(),
            net: "j".to_string(),
            ..Default::default()
        }],
        ..Default::default()
    };
    let instances: BTreeMap<String, Instance> = [instance("XU", "plate"), instance("XL", "pad")]
        .into_iter()
        .map(|i| (i.name.clone(), i))
        .collect();
    let plate = with_pins(
        drawing(
            pdk,
            "plate",
            &[
                ("capm", r(0, 1000, 5000, 6000)),
                ("m4", r(-600, 400, 5600, 6600)),
                ("m4", r(2300, 0, 2700, 400)),
            ],
        ),
        &[("m4", r(2300, 0, 2700, 400))],
    );
    let pad = with_pins(
        drawing(pdk, "pad", &[("m4", r(0, 0, 400, 400))]),
        &[("m4", r(0, 0, 400, 400))],
    );
    let cells: BTreeMap<String, Library> = [plate, pad]
        .into_iter()
        .map(|l| (l.top.clone(), l))
        .collect();
    let modules: BTreeMap<String, Module> = ["plate", "pad"]
        .into_iter()
        .map(|name| {
            (
                name.to_string(),
                Module {
                    name: name.to_string(),
                    ..Default::default()
                },
            )
        })
        .collect();
    let children = Children {
        differing: &BTreeSet::new(),
        instances: &instances,
        cells: &cells,
        modules: &modules,
        subcells: &BTreeMap::new(),
        child_interfaces: None,
    };
    let (above, below) = (
        named("above", &["XU"], None, &[], &[]),
        named("below", &["XL"], None, &[], &[]),
    );
    let mut rows = Vec::new();
    for row in [&above, &below] {
        rows.push(Named {
            name: row.name.str().expect("a name").to_string(),
            declared: row,
            drawn: drawn(&tech, LeastRows::default(), &children, row).expect("placed"),
        });
    }
    let refused = |rows: &[Named<'_>]| -> Vec<Vec<String>> {
        rows.iter()
            .map(|r| {
                r.drawn.cells[0].pins[0]
                    .no_cuts
                    .iter()
                    .map(|(cut, _)| cut.clone())
                    .collect()
            })
            .collect()
    };
    assert_eq!(refused(&rows), [vec!["via3".to_string()], vec![]]);
    let meets = [meet(
        pins("above", Half::Whole, "j"),
        pins("below", Half::Whole, "j"),
    )];
    let pairs = met(&tech, LeastRows::default(), &mut rows, &meets, &[]).expect("met");
    met_no_cuts(&tech, &mut rows, &meets, &pairs).expect("their cuts");
    assert_eq!(
        refused(&rows),
        [vec!["via3".to_string()], vec!["via3".to_string()]]
    );
    assert_eq!(
        rows[1].drawn.cells[0].pins[0].no_cuts[0].1,
        "it meets above.XU.n, which refuses via3: its metal is of XU's MIM capacitor's bottom \
         plate, on m4, which gf180mcuD's decks reach from above alone: no via3 on it \
         (MIMTM.10)"
    );
}

#[test]
fn a_shape_below_the_routing_s_metals_is_no_object_of_its_own() {
    // A sky130A cell that draws a MIM top plate, capm, and its cut,
    // capm_via: neither is an object of its own, as the row reads its
    // cells' own shapes on the routing's metals and their cuts alone, and
    // its bound stands for both (`bound_layers`), and for via3 on
    // capm_via's GDS layer.
    let sky = tech("sky130A");
    let plate = drawing(
        "sky130A",
        "plate",
        &[
            ("capm", r(0, 0, 2000, 2000)),
            ("capm_via", r(900, 900, 1100, 1100)),
        ],
    );
    let found = alone(&sky, plate);
    assert!(found.cells[0].open.is_empty(), "{:?}", found.cells[0].open);
    for layer in ["capm", "capm_via", "via3"] {
        assert!(
            found.layers.iter().any(|l| l == layer),
            "{layer}: {:?}",
            found.layers
        );
    }
}

#[test]
fn a_metal_that_the_decks_cant_tell_from_a_top_plate_stands_for_the_plates_spaces() {
    // Neither descriptor puts a layer that the decks ask more of on a
    // routing metal's GDS layer, and no seam's space between two of the
    // routing's layers is more than the rules': `Open::also` gives nothing
    // on either as they are. sky130A varied so that its MIM top plate,
    // capm, shares m4's GDS layer: a cell's m4 is then a top plate to the
    // decks, and its object stands too for via2, m3 and via3 at the plate's
    // spaces from them, which the rules between those and m4 don't ask:
    // 0.14 um of via2 (capm.8) and 0.5 of m3 (capm.11), from the seam's
    // table, and 0.4 of via3, whose GDS layer the plate's cut, capm_via,
    // shares (`spacing::plate_cut_space`). The row puts them on the
    // object's layers and spaces (native/records.rs's `instance_row`).
    let gds = tech("sky130A")
        .pdk()
        .layout
        .layers
        .iter()
        .find(|l| l.name == "m4")
        .expect("sky130A's m4")
        .gds
        .clone();
    let varied = crate::fixtures::with_layer("sky130A", "capm", |l| l.gds = gds.clone());
    let found = alone(
        &varied,
        drawing("sky130A", "plate", &[("m4", r(0, 0, 2000, 2000))]),
    );
    let also: Vec<(&str, Vec<(&str, i64)>)> = found.cells[0]
        .open
        .iter()
        .map(|o| {
            let also = o.also.iter().map(|(l, nm)| (l.as_str(), *nm)).collect();
            (o.shape.layer.as_str(), also)
        })
        .collect();
    assert_eq!(
        also,
        [("m4", vec![("via2", 140), ("m3", 500), ("via3", 400)])]
    );
    for (route, _) in &also[0].1 {
        let rules = spacing::layer_space(&varied, "m4", route).expect("the rules' space");
        assert_eq!(rules, 0, "{route}: the rules ask nothing of m4");
    }
}

/// A cell of cells nested `depth` deep, `c0` placing `c1` as X, a nm to the
/// right, and so on, the deepest drawing m1 on its port a, which every
/// level connects to its own a, and on p, which none connects.
fn nested(depth: usize) -> (Library, BTreeMap<String, Module>) {
    use cell_rust_proto::ledare::{
        Cell, Geometry, Placement, Rect as RectMessage, Shape as ShapeMessage,
    };
    use circuit_rust_proto::ledare::{Connection, Netlist};
    let shape = |net: &str| ShapeMessage {
        layer: "m1".to_string(),
        net: net.to_string(),
        rect: buffa::MessageField::some(RectMessage {
            x0: 0,
            y0: 0,
            x1: 10,
            y1: 10,
            ..Default::default()
        }),
        ..Default::default()
    };
    let mut cells = Vec::with_capacity(depth + 1);
    let mut modules = BTreeMap::new();
    for k in 0..=depth {
        let name = format!("c{k}");
        let geometry = if k == depth {
            Geometry {
                shapes: vec![shape("a"), shape("p")],
                ..Default::default()
            }
        } else {
            let next = format!("c{}", k + 1);
            modules.insert(
                name.clone(),
                Module {
                    name: name.clone(),
                    body: Some(module::Body::from(Netlist {
                        instances: vec![Instance {
                            name: "X".to_string(),
                            module: next.clone(),
                            connections: vec![Connection {
                                port: "a".to_string(),
                                net: "a".to_string(),
                                ..Default::default()
                            }],
                            ..Default::default()
                        }],
                        ..Default::default()
                    })),
                    ..Default::default()
                },
            );
            Geometry {
                placements: vec![Placement {
                    name: "X".to_string(),
                    cell: next,
                    x: 1,
                    ..Default::default()
                }],
                ..Default::default()
            }
        };
        cells.push(Cell {
            name,
            body: Some(cell::Body::from(geometry)),
            ..Default::default()
        });
    }
    let library = Library {
        cells,
        top: "c0".to_string(),
        pdk: "sky130A".to_string(),
        ..Default::default()
    };
    (library, modules)
}

/// A cell nested 3,000 deep, deeper than a thread's stack of 256 KiB holds
/// a frame a level, is flattened whole, its deepest shapes where each
/// placement puts them and on the nets that each level connects them to, a
/// net that none connects its own at its path: the walk keeps a stack of its
/// own, on a thread of a 256 KiB stack, which the recursion that it replaced
/// overflowed at this depth.
#[test]
fn a_cell_nested_deeper_than_the_stack_is_flattened_whole() {
    const DEPTH: usize = 3_000;
    let found = std::thread::Builder::new()
        .stack_size(256 * 1024)
        .spawn(|| {
            let (library, modules) = nested(DEPTH);
            let mut found = Flattening {
                library: &library,
                modules: &modules,
                path: Vec::new(),
                shapes: Vec::new(),
                rects: Vec::new(),
                records: None,
            };
            flat(
                &mut found,
                "c0",
                &|r: &Rect| *r,
                &|n: &str| n.to_string(),
                None,
            )
            .map(|()| (found.shapes, found.path))
        })
        .unwrap()
        .join()
        .unwrap();
    let (shapes, path) = found.unwrap();
    assert!(path.is_empty(), "{path:?}");
    let at = r(DEPTH as i64, 0, DEPTH as i64 + 10, 10);
    let private = format!("{}p", "X/".repeat(DEPTH));
    assert_eq!(
        shapes,
        [Shape::new("m1", at, "a"), Shape::new("m1", at, &private)]
    );
}

#[test]
fn filtered_pin_sets_narrow_line_up_and_meet_and_refuse_invalid_filters() {
    use crate::declarations::{PinFilter, PinRef};

    let pin_ref = |device: &str, terminal: &str| PinRef {
        device: device.to_string(),
        terminal: terminal.to_string(),
        block: true,
        pin_key: None,
    };
    let filtered = |row: &str, half: Half, net: &str, filter: PinFilter| Pins {
        row: row.to_string(),
        half,
        net: net.to_string(),
        filter: Some(filter),
    };

    // Formatting of filtered PinSets.
    assert_eq!(
        pins_repr(&filtered(
            "cells",
            Half::Whole,
            "vss",
            PinFilter::Only(vec![pin_ref("X1", "vss")])
        )),
        "contact_set(cells, net(\"vss\"), only = [port(\"X1.vss\")])"
    );
    assert_eq!(
        pins_repr(&filtered(
            "arrays",
            Half::Left,
            "topp",
            PinFilter::Without(vec![pin_ref("XP", "top")])
        )),
        "contact_set(left(arrays), net(\"topp\"), without = [port(\"XP.top\")])"
    );

    // On `top`, row `upper` has `X1 X2` (both on `vss`) and row `lower` has
    // `X3` (one pin on `vss`). Narrowing `upper` with `only = [port("X1.vss")]`
    // aligns `X3.vss` with `X1.vss`, whereas `without = [port("X1.vss")]` aligns
    // `X3.vss` with `X2.vss`.
    let modules = cell_modules();
    let instances = instances_of(&modules, "top");
    let libs = libraries("sky130A");
    let children = Children {
        differing: &BTreeSet::new(),
        instances: &instances,
        cells: &libs,
        modules: &modules,
        subcells: &BTreeMap::new(),
        child_interfaces: None,
    };
    let declared = [
        named("upper", &["X1", "X2"], None, &[], &[]),
        named("lower", &["X3"], None, &[], &[]),
    ];
    let middle = |r: Rect| r.x0 + r.x1;

    let only_x1 = LineUp {
        a: filtered(
            "upper",
            Half::Whole,
            "vss",
            PinFilter::Only(vec![pin_ref("X1", "vss")]),
        ),
        b: pins("lower", Half::Whole, "vss"),
        source: Some("cells.stk:9".to_string()),
    };
    let (rows_x1, _) =
        placed_across("sky130A", &children, &declared, &[], &[only_x1]).expect("only X1.vss");
    let x1_vss = middle(pin_of(&rows_x1[0].cells[0], "vss").shape.rect);
    let x2_vss = middle(pin_of(&rows_x1[0].cells[1], "vss").shape.rect);
    let x3_at_x1 = middle(pin_of(&rows_x1[1].cells[0], "vss").shape.rect);
    assert_ne!(x1_vss, x2_vss);
    assert_eq!(x3_at_x1, x1_vss);

    let without_x1 = LineUp {
        a: filtered(
            "upper",
            Half::Whole,
            "vss",
            PinFilter::Without(vec![pin_ref("X1", "vss")]),
        ),
        b: pins("lower", Half::Whole, "vss"),
        source: Some("cells.stk:9".to_string()),
    };
    let (rows_x2, _) =
        placed_across("sky130A", &children, &declared, &[], &[without_x1]).expect("without X1.vss");
    let x3_at_x2 = middle(pin_of(&rows_x2[1].cells[0], "vss").shape.rect);
    assert_eq!(x3_at_x2, x2_vss);

    // Same narrowing works on `meet`, pairing only X2.vss with X3.vss (an
    // unfiltered `meet` would fail because `upper` has 2 `vss` pins vs 1).
    let filtered_meet = meet(
        filtered(
            "upper",
            Half::Whole,
            "vss",
            PinFilter::Only(vec![pin_ref("X2", "vss")]),
        ),
        pins("lower", Half::Whole, "vss"),
    );
    let (met_rows, pairs) = placed_across("sky130A", &children, &declared, &[filtered_meet], &[])
        .expect("filtered meet");
    assert_eq!(pairs.len(), 1);
    assert_eq!(pairs[0].len(), 1);
    assert_eq!(met_rows[0].cells[pairs[0][0].0.cell].instance, "X2");
    assert_eq!(met_rows[1].cells[pairs[0][0].1.cell].instance, "X3");

    // Refusals for malformed or mismatched filters.
    for (filter, expected) in [
        (PinFilter::Only(vec![]), "only names nothing"),
        (
            PinFilter::Only(vec![pin_ref("", "vss")]),
            "a port or a terminal is its part, a dot and its name",
        ),
        (
            PinFilter::Only(vec![pin_ref("X1", "vss"), pin_ref("X1", "vss")]),
            "names port(\"X1.vss\") twice",
        ),
        (
            PinFilter::Only(vec![pin_ref("X3", "vss")]),
            "X3 is no cell of row upper",
        ),
        (
            PinFilter::Only(vec![pin_ref("X1", "nope")]),
            "X1 has no port or terminal 'nope'",
        ),
        (
            PinFilter::Only(vec![pin_ref("X1", "y")]),
            "whose net is 'mid', not 'vss'",
        ),
        (
            PinFilter::Without(vec![pin_ref("X1", "vss"), pin_ref("X2", "vss")]),
            "there are no pins of vss (without X1.vss, X2.vss) in row upper",
        ),
    ] {
        let bad = LineUp {
            a: filtered("upper", Half::Whole, "vss", filter),
            b: pins("lower", Half::Whole, "vss"),
            source: Some("cells.stk:9".to_string()),
        };
        let err = placed_across("sky130A", &children, &declared, &[], &[bad])
            .expect_err("expected refusal");
        let words = format!("{err}");
        assert!(words.contains(expected), "expected {expected:?} in {words}");
    }

    // Half-specific filter checks on the mirrored DAC `arrays` row (`XP | XN`):
    // naming a cell from the opposite half is refused, and `without` on a half
    // excludes only that half's pin (here leaving none in `left(arrays)`).
    let dac_declared = [comparator(), arrays(&["XP"], &[])];
    for (filter, expected) in [
        (
            PinFilter::Only(vec![pin_ref("XN", "vss")]),
            "XN is no cell of the left half of row arrays",
        ),
        (
            PinFilter::Without(vec![pin_ref("XP", "vss")]),
            "there are no pins of vss (without XP.vss) in the left half of row arrays",
        ),
    ] {
        let bad = LineUp {
            a: pins("comparator", Half::Whole, "vss"),
            b: filtered("arrays", Half::Left, "vss", filter),
            source: Some("dac.stk:9".to_string()),
        };
        let err = across_rows("sky130A", &libs, &dac_declared, &[], &[bad])
            .expect_err("expected half refusal");
        let words = format!("{err}");
        assert!(words.contains(expected), "expected {expected:?} in {words}");
    }
}
