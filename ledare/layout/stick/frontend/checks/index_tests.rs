// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Tests of the pairs that the written order binds, and of the layers that a
//! net has metal on.

use crate::tests::fixtures::{schema, schematic, unset};
use crate::*;

#[test]
fn the_variant_carries_the_pairs_that_the_written_order_binds() {
    // `a` and `c` overlap in height, on m3 and at t1 on m2, and so do `b`
    // and `d` at t2; `f`, from edge to edge, overlaps each on m3. t1's,
    // t2's and t3's wires are all on m2, so each two of the tracks are
    // bound, t3's, of one column, though it passes neither. `a` reaches
    // `top` within its ends, and `f` both bands right of theirs.
    let text = "layout(
    frames = [
        frame(
            columns = [
                left_end(top, bottom),
                a := column(net(\"x\"), to = \"top\"),
                b := column(net(\"y\")),
                c := column(net(\"x\")),
                d := column(net(\"y\")),
                right_end(top, bottom),
                e := column(net(\"z\")),
                f := column(net(\"z\"), to = [\"top\", \"bottom\"]),
            ],
            rows = [
                top := rail(net(\"vss\")),
                t1 := track(wire(net(\"x\"), a, c)),
                t2 := track(wire(net(\"y\"), b, d)),
                t3 := track(wire(net(\"z\"), e)),
                bottom := rail(net(\"vss\")),
            ],
        ),
    ],
    statements = [
        left_to_right(e, a, layers = [\"m2\"]),
    ],
    interface = interface(
        exports = [
            expose(port(\"z\"), f),
        ],
    ),
)
";
    let document = read(text, &schema()).unwrap();
    let facts = Facts {
        module: schematic(&["x", "y", "z", "vss"]),
        devices: Default::default(),
        ports: [("vss".to_string(), Port { role: Role::Ground })].into(),
        groups: Vec::new(),
        resistance_critical: Default::default(),
        placed: Vec::new(),
        pairs: Vec::new(),
        images: Default::default(),
        pdk: PdkLayers {
            layers: ["m1", "m2", "m3"].map(String::from).into(),
            metals: ["m1", "m2", "m3"].map(String::from).to_vec(),
            ..Default::default()
        },
        cut: false,
        diode_bodies: Default::default(),
        units: Default::default(),
        unit_sizes: Default::default(),
        capacitors: Default::default(),
        port_groups: Default::default(),
        instance_port_groups: Default::default(),
        check_ports_pinned: false,
    };
    let pdk = Pdk::new("gf180mcuD");
    let values = evaluate(&document, &unset(), pdk.clone()).unwrap();
    let switches = switches(&document, &unset(), pdk);
    let variant = resolve(&document, &switches, &values, &facts).unwrap();
    let id = |label: &str| {
        let at = variant
            .things
            .iter()
            .position(|t| t.label.as_deref() == Some(label))
            .unwrap_or_else(|| panic!("{label}"));
        variant::Id(at as u32)
    };
    let wire = |track: &str| variant.track(id(track)).wires[0];
    let layers = |l: &[&str]| l.iter().map(|l| l.to_string()).collect::<Vec<_>>();
    use variant::{Against, Bound};
    let columns = |left: &str, right: &str, l: &[&str]| Bound::Columns {
        left: id(left),
        right: id(right),
        layers: layers(l),
    };
    let tracks = |upper: &str, lower: &str| Bound::Tracks {
        upper: id(upper),
        lower: id(lower),
        wires: vec![(wire(upper), wire(lower), "m2".to_string())],
    };
    let end = |column: &str, band: &str, against| Bound::End {
        column: id(column),
        band: id(band),
        against,
    };
    assert_eq!(
        variant.bound,
        vec![
            columns("a", "c", &["m3", "m2"]),
            columns("a", "f", &["m3"]),
            columns("b", "d", &["m3", "m2"]),
            columns("b", "f", &["m3"]),
            columns("c", "f", &["m3"]),
            columns("d", "f", &["m3"]),
            columns("e", "f", &["m3"]),
            tracks("t1", "t2"),
            tracks("t1", "t3"),
            tracks("t2", "t3"),
            end("a", "top", Against::Within),
            end("f", "top", Against::Right),
            end("f", "bottom", Against::Right),
        ]
    );
    assert_eq!(
        variant.statements[0].text,
        "left_to_right(e, a, layers = [\"m2\"])"
    );
}

#[test]
fn the_variant_binds_no_pair_of_a_column_and_a_band_that_it_is_unordered_against() {
    // `a` and `b` both reach `top`, `mid` and `bottom` and stand within
    // their ends; `a` is unordered against `mid`, so the variant binds `a`
    // against `top` and `bottom` alone, and `b` against all three. The two
    // columns' order against each other stays.
    let text = "layout(
    frames = [
        frame(
            columns = [
                left_end(top, mid, bottom),
                a := column(net(\"x\"), unordered = [mid], to = [\"top\", \"bottom\"]),
                b := column(net(\"y\"), to = [\"top\", \"bottom\"]),
                right_end(top, mid, bottom),
            ],
            rows = [
                top := rail(net(\"vss\")),
                mid := rail(net(\"vss\")),
                bottom := rail(net(\"vss\")),
            ],
        ),
    ],
    interface = interface(
        exports = [
            expose(port(\"x\"), a),
            expose(port(\"y\"), b),
        ],
    ),
)
";
    let document = read(text, &schema()).unwrap();
    let facts = Facts {
        module: schematic(&["x", "y", "vss"]),
        devices: Default::default(),
        ports: [("vss".to_string(), Port { role: Role::Ground })].into(),
        groups: Vec::new(),
        resistance_critical: Default::default(),
        placed: Vec::new(),
        pairs: Vec::new(),
        images: Default::default(),
        pdk: PdkLayers {
            layers: ["m1", "m2", "m3"].map(String::from).into(),
            metals: ["m1", "m2", "m3"].map(String::from).to_vec(),
            ..Default::default()
        },
        cut: false,
        diode_bodies: Default::default(),
        units: Default::default(),
        unit_sizes: Default::default(),
        capacitors: Default::default(),
        port_groups: Default::default(),
        instance_port_groups: Default::default(),
        check_ports_pinned: false,
    };
    let pdk = Pdk::new("gf180mcuD");
    let values = evaluate(&document, &unset(), pdk.clone()).unwrap();
    let switches = switches(&document, &unset(), pdk);
    let variant = resolve(&document, &switches, &values, &facts).unwrap();
    let id = |label: &str| {
        let at = variant
            .things
            .iter()
            .position(|t| t.label.as_deref() == Some(label))
            .unwrap_or_else(|| panic!("{label}"));
        variant::Id(at as u32)
    };
    use variant::{Against, Bound};
    let end = |column: &str, band: &str| Bound::End {
        column: id(column),
        band: id(band),
        against: Against::Within,
    };
    assert_eq!(variant.column(id("a")).unordered, [id("mid")]);
    assert_eq!(
        variant.bound,
        vec![
            Bound::Columns {
                left: id("a"),
                right: id("b"),
                layers: vec!["m3".to_string()],
            },
            end("a", "top"),
            end("a", "bottom"),
            end("b", "top"),
            end("b", "mid"),
            end("b", "bottom"),
        ]
    );
}

/// A diagram's net layers where it lands on a row of cells' pins: the
/// route's own layer for certain, and the via stack from a pin of a
/// child's, on a layer that the front end doesn't know, maybe, down to m1,
/// as the via rises to the route; a row of transistors' contacts land from
/// m1, certain.
#[test]
fn a_landing_on_a_cells_pins_holds_only_the_routes_layer() {
    let text = "layout(
    frames = [
        frame(
            columns = [
                left_end(stages, pair),
                right_end(stages, pair),
            ],
            rows = [
                stages := cell(
                    part(\"X1\"),
                    above = [t_a := track(wire(net(\"a\"), contacts(stages), layer = \"m4\"))],
                ),
                pair := row(\"M1\", sd = \"up\"),
                t_s := track(wire(net(\"s\"), contacts(pair), layer = \"m3\")),
            ],
        ),
    ],
)
";
    let document = read(text, &schema()).unwrap();
    let terminals = |pairs: &[(&str, &str)]| {
        pairs
            .iter()
            .map(|(t, n)| (t.to_string(), n.to_string()))
            .collect()
    };
    let devices = [
        (
            "X1".to_string(),
            Device {
                kind: DeviceKind::Instance,
                terminals: terminals(&[("a", "a"), ("y", "s")]),
            },
        ),
        (
            "M1".to_string(),
            Device {
                kind: DeviceKind::Mosfet,
                terminals: terminals(&[("d", "a"), ("g", "a"), ("s", "s"), ("b", "s")]),
            },
        ),
    ];
    let metals: Vec<String> = ["m1", "m2", "m3", "m4"].map(String::from).to_vec();
    let mut facts = Facts {
        module: schematic(&["a", "s"]),
        devices: devices.into(),
        ports: Default::default(),
        groups: Vec::new(),
        resistance_critical: Default::default(),
        placed: Vec::new(),
        pairs: Vec::new(),
        images: Default::default(),
        pdk: PdkLayers::default(),
        cut: false,
        diode_bodies: Default::default(),
        units: Default::default(),
        unit_sizes: Default::default(),
        capacitors: Default::default(),
        port_groups: Default::default(),
        instance_port_groups: Default::default(),
        check_ports_pinned: false,
    };
    // Its PDK's metals, whatever else a PDK's layers hold.
    facts.pdk.layers = metals.iter().cloned().collect();
    facts.pdk.metals = metals;
    let pdk = Pdk::new("sky130A");
    let values = evaluate(&document, &unset(), pdk.clone()).unwrap();
    let switches = switches(&document, &unset(), pdk);
    let variant = resolve(&document, &switches, &values, &facts).unwrap();
    let index = crate::checks::Index::new(&variant, &facts);
    let layers =
        |net: &str| -> Vec<&str> { index.layers[net].iter().map(String::as_str).collect() };
    assert_eq!(
        layers("a"),
        ["m4"],
        "not m1 to m4, as a pin needn't be on m1"
    );
    assert_eq!(
        layers("s"),
        ["m1", "m2", "m3"],
        "a transistor's contact is on m1"
    );
    let maybe = |net: &str| -> Vec<&str> { index.maybe[net].iter().map(String::as_str).collect() };
    assert_eq!(
        maybe("a"),
        ["m1", "m2", "m3", "m4"],
        "a pin's via rises to the route from any layer below it"
    );
    assert_eq!(maybe("s"), layers("s"), "a contact's layers are certain");
}
