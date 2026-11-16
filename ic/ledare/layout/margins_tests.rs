//! How far shapes keep from an abutting edge, as abutment.py's `margins`
//! gives it on gf180mcuD's and sky130A's descriptors: supplies_test.py's
//! m3; a narrow and a wide shape of every layer and cut of each, a layer
//! that neither has, and so with the rows' figures at the least; a MIM
//! capacitor's bottom plate under its top plate; and a grid of 0, where the
//! Python raises.

use buffa::Message;
use geometry::Rect;
use pdk_rust_proto::ledare::Pdk;

use super::*;

/// A PDK's descriptor, which the build compiled, by its name.
fn descriptor(name: &str) -> Pdk {
    let runfiles = runfiles::Runfiles::create().expect("the test's runfiles");
    let path = std::env::var(name.to_uppercase()).expect("the descriptor's rlocation path");
    let file = runfiles
        .rlocation(&path)
        .unwrap_or_else(|| panic!("{path} is not in the runfiles"));
    let bytes = std::fs::read(file).expect("the descriptor's bytes");
    Pdk::decode_from_slice(&bytes).expect("the descriptor decodes")
}

fn tech(name: &str) -> Tech {
    Tech::new(descriptor(name)).expect("it has layout rules")
}

fn shape<'a>(layer: &'a str, x0: i64, y0: i64, x1: i64, y1: i64, net: &'a str) -> Shape<'a> {
    Shape {
        layer,
        rect: Rect::new(x0, y0, x1, y1),
        net,
    }
}

#[test]
fn half_m3s_drawn_space_is_far_enough() {
    // supplies_test.py: half the space that the layout draws two nets' m3
    // at on gf180mcuD, 0.31 um.
    let tech = tech("gf180mcuD");
    let found = margins(
        &tech,
        &[shape("m3", 4000, 9000, 4280, 10000, "b")],
        LeastRows::default(),
    );
    assert_eq!(found, Ok(vec![155]));
    assert_eq!(margins(&tech, &[], LeastRows::default()), Ok(vec![]));
}

/// Each layer's and cut's name, in the descriptor's order, layers first.
fn layers(tech: &Tech) -> Vec<String> {
    let layout = &tech.pdk().layout;
    let layers = layout.layers.iter().map(|layer| layer.name.clone());
    layers
        .chain(layout.cuts.iter().map(|cut| cut.name.clone()))
        .collect()
}

#[test]
fn every_layer_keeps_its_abutment_margin_independent_of_shape_size() {
    // A shape of each layer and cut ten of its least widths long, and one
    // 30 um square, and one of a layer that the descriptor lacks, which
    // keeps nothing: the margins that abutment.py gives, which wide metal
    // and the rows' figures at the least, which no layer's own space
    // reads, leave alike.
    for (name, expected) in [
        (
            "gf180mcuD",
            vec![
                0, 0, 300, 300, 250, 250, 125, 125, 140, 140, 0, 0, 200, 200, 0, 0, 430, 430, 130,
                170, 155, 155, 155, 155, 1045, 1045, 255, 345, 0, 0, 10000, 10000, 200, 200, 700,
                700, 0, 0, 120, 120, 200, 200, 0, 0, 0, 0, 210, 210, 140, 140, 130, 130, 130, 130,
                130, 130, 130, 130, 125, 125, 130, 130, 130, 130, 130, 130, 130, 130, 250, 250, 0,
            ],
        ),
        (
            "sky130A",
            vec![
                0, 0, 420, 420, 100, 100, 85, 85, 135, 135, 85, 85, 70, 210, 70, 210, 1050, 1050,
                150, 250, 800, 800, 95, 95, 135, 135, 190, 190, 635, 635, 105, 105, 0, 0, 190, 190,
                0, 0, 420, 420, 135, 135, 85, 85, 100, 100, 100, 100, 400, 400, 0, 0, 0, 0, 0, 0,
                0, 0, 0, 0, 0, 0, 0, 0, 85, 85, 95, 95, 85, 85, 100, 100, 100, 100, 400, 400, 100,
                100, 0,
            ],
        ),
    ] {
        let tech = tech(name);
        let names = layers(&tech);
        let grid = tech.grid();
        let mut shapes = Vec::new();
        for layer in &names {
            let w = tech.width(layer).unwrap_or(100).max(grid);
            shapes.push(shape(layer, 0, 0, w, 10 * w, "a"));
            shapes.push(shape(layer, 0, 0, 30_000, 30_000, "a"));
        }
        shapes.push(shape("nope", 0, 0, 100, 100, "a"));
        assert_eq!(
            margins(&tech, &shapes, LeastRows::default()),
            Ok(expected.clone())
        );
        let least = LeastRows::of(["poly", "diff"]);
        assert_eq!(margins(&tech, &shapes, least), Ok(expected), "{name}");
    }
}

#[test]
fn a_bottom_plate_keeps_what_its_capacitor_needs() {
    // A MIM capacitor's bottom plate under its top plate keeps its
    // capacitor's space less the half that a neighbour keeps; the top
    // plate half its own; the plate's metal beside it, of another net,
    // half the metal's, as abutment.py gives them.
    for (name, expected) in [
        ("gf180mcuD", [1045, 300, 155]),
        ("sky130A", [1050, 420, 150]),
    ] {
        let tech = tech(name);
        let capacitor = &tech.pdk().layout.capacitors[0];
        let (bottom, plate) = (capacitor.bottom.clone(), capacitor.plate.clone());
        let shapes = [
            shape(&bottom, 0, 0, 5000, 5000, "b"),
            shape(&plate, 1000, 1000, 4000, 4000, "t"),
            shape(&bottom, 10_000, 0, 10_500, 5000, "c"),
        ];
        assert_eq!(
            margins(&tech, &shapes, LeastRows::default()),
            Ok(expected.to_vec()),
            "{name}"
        );
    }
}

#[test]
fn a_zero_grid_is_refused_only_where_a_margin_needs_snapping() {
    // The half of a layer's space snaps to the grid, which a grid of 0
    // can't, where the Python raises ZeroDivisionError; a layer of no
    // spacing needs no grid.
    let mut pdk = descriptor("sky130A");
    pdk.grid_nm = 0;
    let tech = Tech::new(pdk).expect("it has layout rules");
    let m1 = [shape("m1", 0, 0, 140, 1400, "a")];
    assert_eq!(
        margins(&tech, &m1, LeastRows::default()),
        Err(Error::NoGrid)
    );
    let marker = [shape("nope", 0, 0, 140, 1400, "a")];
    assert_eq!(margins(&tech, &marker, LeastRows::default()), Ok(vec![0]));
}

#[test]
fn half_an_odd_space_rounds_up() {
    // Half a space of 3 nm on a grid of 1 nm is 2, Python's `-(-3 // 2)`, so
    // that a wide shape that needs 11 nm keeps 9 and a narrow one 2; half
    // rounded down, 1, would keep 10, nearer the edge than the rules want
    // of a neighbour's narrow shape keeping its 2.
    let mut pdk = descriptor("sky130A");
    pdk.grid_nm = 1;
    let poly = pdk
        .layout
        .get_or_insert_default()
        .layers
        .iter_mut()
        .find(|layer| layer.name == "poly")
        .expect("poly");
    (poly.min_space_nm, poly.wide_width_nm, poly.wide_space_nm) = (3, 10, 11);
    let tech = Tech::new(pdk).expect("it has layout rules");
    assert!(!tech.is_metal("poly"));
    let shapes = [
        shape("poly", 0, 0, 20, 20, "a"),
        shape("poly", 0, 0, 5, 20, "a"),
    ];
    assert_eq!(
        margins(&tech, &shapes, LeastRows::default()),
        Ok(vec![9, 2])
    );
}
