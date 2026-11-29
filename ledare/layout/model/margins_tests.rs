// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! How far shapes keep from an abutting edge, as abutment.py's `margins`
//! gave it on gf180mcuD's and sky130A's descriptors: supplies_test.py's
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
fn every_layer_derives_its_abutment_margin_from_its_spacing_rules() {
    // Derive the margin from descriptor figures, without asking Tech or
    // spacing to calculate the expected answer. On grid g, a neighbour's
    // narrow shape keeps H = g*ceil(S/(2g)). Our shape keeps
    // g*ceil(max(H, N-H)/g), where N is the greatest applicable space.
    // A metal's S includes the descriptor's relaxed-space percentage;
    // wide_space applies only if BOTH dimensions reach wide_width.
    // All rectangles start at (0,0), so each bottom overlaps a top plate:
    // that capacitor's space also contributes to N. A cut uses its own
    // space, even when a same-named drawing layer gives none.
    for name in ["gf180mcuD", "sky130A"] {
        let tech = tech(name);
        let layout = &tech.pdk().layout;
        let grid = tech.pdk().grid_nm;
        let up = |n: i64| (n + grid - 1) / grid * grid;
        let names = layers(&tech);
        let mut shapes = Vec::new();
        let mut expected = Vec::new();
        for name in &names {
            let layer = layout.layers.iter().find(|l| l.name == *name);
            let cut = layout.cuts.iter().find(|c| c.name == *name);
            let w = layer
                .filter(|l| l.min_width_nm > 0)
                .map_or(100, |l| l.min_width_nm)
                .max(grid);
            for (width, height) in [(w, 10 * w), (30_000, 30_000)] {
                shapes.push(shape(name, 0, 0, width, height, "a"));
                let mut space =
                    cut.map_or_else(|| layer.map_or(0, |l| l.min_space_nm), |c| c.space_nm);
                if layout.metals.contains(name) {
                    let percent = i64::from(layout.relaxed_space_percent.unwrap_or(0));
                    space += up((space * percent + 99) / 100);
                }
                let half = up((space + 1) / 2);
                let wide = layer
                    .filter(|l| {
                        cut.is_none() && l.wide_width_nm > 0 && width.min(height) >= l.wide_width_nm
                    })
                    .map_or(0, |l| l.wide_space_nm);
                let capacitor = layout
                    .capacitors
                    .iter()
                    .filter(|c| c.bottom == *name)
                    .map(|c| c.space_nm)
                    .max()
                    .unwrap_or(0);
                let need = space.max(wide).max(capacitor);
                expected.push(if half == 0 {
                    0
                } else {
                    up(half.max(need - half))
                });
            }
        }
        shapes.push(shape("nope", 0, 0, 100, 100, "a"));
        expected.push(0); // Unknown markers impose no spacing.
        // SKY130 m1: S=140, H=70; the 30 um square needs 280,
        // so keeps 210, rather than the narrow shape's 70. This catches
        // using half the wide space (140), or ignoring shape size (70).
        // GF180 m3: S=280+ceil_grid(28)=310, H=155, both sizes 155.
        assert_eq!(
            margins(&tech, &shapes, LeastRows::default()),
            Ok(expected.clone()),
            "{name}"
        );
        // LeastRows affects poly-to-diff and diffusion step rules, not
        // same-layer spaces, so every entry is unchanged.
        assert_eq!(
            margins(&tech, &shapes, LeastRows::of(["poly", "diff"])),
            Ok(expected),
            "{name}"
        );
    }
}

#[test]
fn a_bottom_plate_keeps_what_its_capacitor_needs() {
    // A MIM capacitor's bottom plate under its top plate keeps its
    // capacitor's space less the half that a neighbour keeps; the top
    // plate half its own; the plate's metal beside it, of another net,
    // half the metal's, as abutment.py gave them.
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
