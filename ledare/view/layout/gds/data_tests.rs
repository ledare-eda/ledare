// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Unit tests for [`crate::data`].

use std::collections::BTreeSet;

use super::{Bounds, Data, Fill, Label, Lattice, Structure, data, show};
use crate::{PdkLayers, lyp};

const HIERARCHY: &[u8] = include_bytes!("testdata/hierarchy.gds");
const SQUARE: &[u8] = include_bytes!("testdata/square.gds");
const SQUARE_LYP: &str = include_str!("testdata/square.lyp");

fn hierarchy() -> Data {
    data(&gds::read(HIERARCHY).unwrap(), None).unwrap()
}

fn data_of(bytes: &[u8]) -> Data {
    data(&gds::read(bytes).unwrap(), None).unwrap()
}

/// The structure of the data named `name`.
fn structure<'data>(data: &'data Data, name: &str) -> &'data Structure {
    data.structures
        .iter()
        .find(|structure| structure.name == name)
        .unwrap()
}

#[test]
fn layers_in_their_numbers_order_each_with_a_colour_by_its_number() {
    let data = hierarchy();
    let names: Vec<&str> = data
        .layers
        .iter()
        .map(|layer| layer.name.as_str())
        .collect();
    assert_eq!(names, ["1/0", "2/0", "3/0", "4/0", "5/7"]);
    let colours: BTreeSet<&str> = data
        .layers
        .iter()
        .map(|layer| layer.fill.as_str())
        .collect();
    assert_eq!(
        colours.len(),
        5,
        "each layer a colour of its own: {colours:?}"
    );
    for layer in &data.layers {
        assert!(layer.visible);
        assert_eq!(layer.fill, layer.frame);
        assert_eq!(layer.fill.len(), 7);
        assert!(layer.fill.starts_with('#'));
        assert!(layer.fill[1..].chars().all(|c| c.is_ascii_hexdigit()));
    }
    // By its number, the same in every file.
    let square = data_of(SQUARE);
    assert_eq!(square.layers[0].fill, data.layers[0].fill);
}

#[test]
fn a_rectangle_is_four_numbers_and_another_polygon_its_points() {
    let data = hierarchy();
    let leaf = structure(&data, "leaf");
    assert_eq!(leaf.shapes.len(), 2);
    assert_eq!(leaf.shapes[0].layer, 0);
    assert_eq!(leaf.shapes[0].rectangles, [[0, 0, 1000, 500]]);
    assert!(leaf.shapes[0].polygons.is_empty());
    assert_eq!(leaf.shapes[1].layer, 1);
    assert!(leaf.shapes[1].rectangles.is_empty());
    assert_eq!(
        leaf.shapes[1].polygons,
        [vec![(0.0, 1000.0), (1000.0, 1000.0), (0.0, 2000.0)]]
    );
}

#[test]
fn a_path_is_its_outline_mitred_at_its_corners() {
    let data = hierarchy();
    let top = structure(&data, "top");
    let path = top.shapes.iter().find(|shapes| shapes.layer == 3).unwrap();
    assert_eq!(
        path.polygons,
        [vec![
            (-1000.0, 14100.0),
            (2900.0, 14100.0),
            (2900.0, 16000.0),
            (3100.0, 16000.0),
            (3100.0, 13900.0),
            (-1000.0, 13900.0),
        ]]
    );
}

#[test]
fn labels_with_their_anchors() {
    let data = hierarchy();
    assert_eq!(
        structure(&data, "leaf").labels,
        [Label {
            layer: 2,
            position: (500, 250),
            text: "a".to_owned(),
            horizontal: 1,
            vertical: 1,
        }]
    );
    assert_eq!(
        structure(&data, "top").labels,
        [Label {
            layer: 2,
            position: (0, 0),
            text: "top".to_owned(),
            horizontal: 0,
            vertical: 2,
        }]
    );
}

#[test]
fn each_structure_once_with_its_placements() {
    let data = hierarchy();
    assert_eq!(data.structures.len(), 3);
    let leaf = data
        .structures
        .iter()
        .position(|structure| structure.name == "leaf")
        .unwrap();
    let top = structure(&data, "top");
    let placements: Vec<_> = top
        .references
        .iter()
        .map(|placement| (placement.structure, placement.matrix, placement.lattice))
        .collect();
    assert_eq!(
        placements,
        [
            (leaf, [1.0, 0.0, 0.0, 1.0, 0.0, 1000.0], None),
            // A quarter turn, exact.
            (leaf, [0.0, 1.0, -1.0, 0.0, 6000.0, 0.0], None),
            (
                leaf,
                [1.0, 0.0, 0.0, 1.0, 0.0, 4000.0],
                Some(Lattice {
                    columns: 2,
                    rows: 3,
                    column_step: (2000.0, 0.0),
                    row_step: (0.0, 3000.0),
                })
            ),
        ]
    );
}

#[test]
fn bounds_and_layers_hold_what_a_structure_places() {
    let data = hierarchy();
    let leaf = structure(&data, "leaf");
    assert_eq!(
        leaf.bounds,
        Some(Bounds {
            x0: 0.0,
            y0: 0.0,
            x1: 1000.0,
            y1: 2000.0,
        })
    );
    assert_eq!(leaf.layers, [0, 1]);
    let top = structure(&data, "top");
    // The turned leaf reaches x 4000 to 6000; the array's last row, y
    // 12000; the path, y 16000.
    assert_eq!(
        top.bounds,
        Some(Bounds {
            x0: -1000.0,
            y0: -1000.0,
            x1: 6000.0,
            y1: 16000.0,
        })
    );
    assert_eq!(top.layers, [0, 1, 3]);
    assert!(leaf.labelled && top.labelled);
    assert!(!structure(&data, "orphan").labelled);
}

#[test]
fn the_view_shows_what_nothing_places() {
    let data = hierarchy();
    let names: Vec<&str> = data
        .tops
        .iter()
        .map(|&top| data.structures[top].name.as_str())
        .collect();
    assert_eq!(names, ["top", "orphan"]);
    assert_eq!(
        data.extent,
        Some(Bounds {
            x0: -1000.0,
            y0: -1000.0,
            x1: 21000.0,
            y1: 16000.0,
        })
    );
    assert_eq!(data.unit, 0.001);
}

#[test]
fn a_reference_to_no_structure_or_to_itself_has_no_view() {
    let mut library = gds::read(HIERARCHY).unwrap();
    let top = library
        .structures
        .iter_mut()
        .find(|structure| structure.name == "top")
        .unwrap();
    for element in &mut top.elements {
        if let gds::ElementKind::Reference(reference) = &mut element.kind {
            reference.structure = "missing".to_owned();
        }
    }
    let error = data(&library, None).unwrap_err();
    assert_eq!(
        error.to_string(),
        "structure top places missing, which the file hasn't"
    );

    let mut library = gds::read(HIERARCHY).unwrap();
    let placement = library
        .structures
        .iter()
        .find(|structure| structure.name == "top")
        .unwrap()
        .elements
        .iter()
        .find(|element| matches!(element.kind, gds::ElementKind::Reference(_)))
        .unwrap()
        .clone();
    let leaf = library
        .structures
        .iter_mut()
        .find(|structure| structure.name == "leaf")
        .unwrap();
    let mut back = placement;
    if let gds::ElementKind::Reference(reference) = &mut back.kind {
        reference.structure = "top".to_owned();
    }
    leaf.elements.push(back);
    let error = data(&library, None).unwrap_err();
    assert!(error.to_string().ends_with("places itself"), "{error}");
}

#[test]
fn a_path_of_absolute_width_keeps_it_under_a_magnified_placement() {
    let mut library = gds::read(HIERARCHY).unwrap();
    let leaf = library
        .structures
        .iter_mut()
        .find(|s| s.name == "leaf")
        .unwrap();
    leaf.elements.push(gds::Element {
        kind: gds::ElementKind::Path(gds::Path {
            layer: 4,
            datatype: 0,
            path_type: Some(2),
            width: Some(-20),
            begin_extension: None,
            end_extension: None,
            points: vec![gds::Point { x: 0, y: 0 }, gds::Point { x: 100, y: 0 }],
        }),
        flags: None,
        plex: None,
        properties: Vec::new(),
    });
    let top = library
        .structures
        .iter_mut()
        .find(|s| s.name == "top")
        .unwrap();
    for element in &mut top.elements {
        if let gds::ElementKind::Reference(reference) = &mut element.kind {
            reference.transform = Some(gds::Transform {
                flags: 0,
                magnification: Some(gds::Real::from_f64(2.0).unwrap()),
                angle: None,
            });
        }
    }
    let data = data(&library, None).unwrap();
    let leaf = structure(&data, "leaf");
    let shapes = leaf.shapes.iter().find(|shapes| shapes.layer == 3).unwrap();
    // No outline of its own, whose width a magnification would scale.
    assert!(shapes.polygons.is_empty());
    let [path] = &shapes.absolute[..] else {
        panic!("{:?}", shapes.absolute);
    };
    assert_eq!((path.half, path.begin, path.end), (10.0, 10.0, 10.0));
    assert_eq!(path.points, [(0.0, 0.0), (100.0, 0.0)]);
    assert_eq!(path.offsets, [(0.0, 1.0), (0.0, 1.0)]);
    // It reaches 10 past the spine and 10 past its ends, unscaled at every
    // level.
    assert_eq!(leaf.margin, 20.0);
    assert_eq!(structure(&data, "top").margin, 20.0);
    let json = crate::json::json(&data, "klayout");
    assert!(json.contains(",[[10,10,10,0,0,0,1,100,0,0,1]]]"), "{json}");
    assert!(json.contains("[\"leaf\",[0,0,1000,2000,20],"), "{json}");
}

#[test]
fn turns_through_many_levels_dont_grow_the_fit() {
    // A 100-unit square under twelve placements, each turned 45 degrees
    // one way or the other.
    let mut library = gds::read(SQUARE).unwrap();
    let square = library.structures[0].clone();
    library.structures[0].elements.truncate(1);
    if let gds::ElementKind::Boundary(boundary) = &mut library.structures[0].elements[0].kind {
        boundary.points = [(0, 0), (100, 0), (100, 100), (0, 100), (0, 0)]
            .map(|(x, y)| gds::Point { x, y })
            .to_vec();
    }
    library.structures[0].name = "level0".to_owned();
    for level in 1..=12 {
        let mut structure = square.clone();
        structure.name = format!("level{level}");
        let angle = if level % 2 == 0 { 45.0 } else { -45.0 };
        structure.elements = vec![gds::Element {
            kind: gds::ElementKind::Reference(gds::Reference {
                structure: format!("level{}", level - 1),
                transform: Some(gds::Transform {
                    flags: 0,
                    magnification: None,
                    angle: Some(gds::Real::from_f64(angle).unwrap()),
                }),
                origin: gds::Point { x: 0, y: 0 },
                array: None,
            }),
            flags: None,
            plex: None,
            properties: Vec::new(),
        }];
        library.structures.push(structure);
    }
    let data = data(&library, None).unwrap();
    let extent = data.extent.unwrap();
    // The square, turned back and forth, ends where it started.
    assert!((extent.x1 - extent.x0 - 100.0).abs() < 1e-6, "{extent:?}");
    assert!((extent.y1 - extent.y0 - 100.0).abs() < 1e-6, "{extent:?}");
}

#[test]
fn a_deep_hierarchy_overflows_no_stack() {
    let mut library = gds::read(SQUARE).unwrap();
    let square = library.structures[0].clone();
    library.structures[0].name = "level0".to_owned();
    let depth = 20_000;
    for level in 1..=depth {
        let mut structure = square.clone();
        structure.name = format!("level{level}");
        structure.elements = vec![gds::Element {
            kind: gds::ElementKind::Reference(gds::Reference {
                structure: format!("level{}", level - 1),
                transform: None,
                origin: gds::Point { x: 1, y: 0 },
                array: None,
            }),
            flags: None,
            plex: None,
            properties: Vec::new(),
        }];
        library.structures.push(structure);
    }
    // Parents first, as a file may order them.
    library.structures.reverse();
    let data = data(&library, None).unwrap();
    assert_eq!(data.extent.unwrap().x0, f64::from(depth));
}

#[test]
fn a_negative_extension_draws_a_path_short_of_its_end() {
    let mut library = gds::read(HIERARCHY).unwrap();
    let leaf = library
        .structures
        .iter_mut()
        .find(|s| s.name == "leaf")
        .unwrap();
    for (width, layer) in [(20, 4), (-20, 5)] {
        leaf.elements.push(gds::Element {
            kind: gds::ElementKind::Path(gds::Path {
                layer,
                datatype: 0,
                path_type: Some(4),
                width: Some(width),
                begin_extension: Some(-10),
                end_extension: Some(5),
                points: vec![gds::Point { x: 0, y: 0 }, gds::Point { x: 100, y: 0 }],
            }),
            flags: None,
            plex: None,
            properties: Vec::new(),
        });
    }
    let data = data(&library, None).unwrap();
    let leaf = structure(&data, "leaf");
    // Layers 1/0, 2/0, 3/0, 4/0, 5/0 and 5/7.
    let ordinary = leaf.shapes.iter().find(|shapes| shapes.layer == 3).unwrap();
    // From 10 in from its first point to 5 past its last.
    assert_eq!(
        ordinary.polygons,
        [vec![
            (10.0, 10.0),
            (105.0, 10.0),
            (105.0, -10.0),
            (10.0, -10.0)
        ]]
    );
    let absolute = &leaf
        .shapes
        .iter()
        .find(|shapes| shapes.layer == 4)
        .unwrap()
        .absolute[0];
    assert_eq!((absolute.begin, absolute.end), (-10.0, 5.0));
    // The bounds' margin by the extensions' size.
    assert_eq!(leaf.margin, 20.0);
}

#[test]
fn layers_take_the_lyp_look_in_its_order_and_others_follow_by_number() {
    let properties = lyp::read(SQUARE_LYP).unwrap();
    let mut library = gds::read(SQUARE).unwrap();
    // A layer that the .lyp doesn't list.
    let mut unlisted = library.structures[0].elements[0].clone();
    if let gds::ElementKind::Boundary(boundary) = &mut unlisted.kind {
        boundary.layer = 7;
    }
    library.structures[0].elements.push(unlisted);
    let data = data(&library, Some(&properties)).unwrap();
    assert_eq!(data.sources, [(1, 0), (2, 0), (3, 0), (7, 0)]);
    type Row<'a> = (
        &'a str,
        &'a str,
        &'a str,
        bool,
        Fill,
        u32,
        &'a str,
        bool,
        bool,
        Option<usize>,
        &'a [usize],
    );
    let layers: Vec<Row> = data
        .layers
        .iter()
        .map(|layer| {
            (
                layer.name.as_str(),
                layer.fill.as_str(),
                layer.frame.as_str(),
                layer.visible,
                layer.stipple,
                layer.width,
                layer.dash.as_str(),
                layer.transparent,
                layer.xfill,
                layer.group,
                layer.sources.as_slice(),
            )
        })
        .collect();
    let by_number = data_of(SQUARE).layers[0].fill.clone();
    assert_eq!(
        layers[..4],
        [
            (
                "outer",
                "#ff0000",
                "#800000",
                true,
                Fill::Stipple(0),
                1,
                "**..",
                false,
                false,
                Some(0),
                &[0][..]
            ),
            (
                "inner",
                "#80ff80",
                "#004000",
                false,
                Fill::Stipple(1),
                2,
                "",
                true,
                true,
                Some(0),
                &[1]
            ),
            (
                "pins 3/0",
                "#0000ff",
                "#0000ff",
                true,
                Fill::Hollow,
                1,
                "",
                false,
                false,
                None,
                &[2]
            ),
            // 1/0 again, as KLayout draws it twice.
            (
                "outer again",
                "#ffff00",
                "#ffff00",
                true,
                Fill::Stipple(2),
                2,
                "*.",
                false,
                false,
                None,
                &[0]
            ),
        ]
    );
    assert_eq!(layers.len(), 5, "9/9, which the file hasn't, isn't listed");
    assert_eq!(layers[4].0, "7/0");
    assert_eq!(layers[4].4, Fill::Translucent);
    // Hidden at first, as KLayout draws none that its .lyp doesn't list.
    assert!(!layers[4].3);
    assert_ne!(layers[4].1, by_number.as_str(), "7/0's colour, not 1/0's");
    assert_eq!(data.groups, ["squares"]);
    assert_eq!(data.stipples.len(), 3);
    assert_eq!(data.stipples[0].rows, ["..*.", "*..."]);
    // The shapes name the file's layers by their place in its numbers'
    // order.
    assert_eq!(
        data.structures[0]
            .shapes
            .iter()
            .map(|shapes| shapes.layer)
            .collect::<Vec<_>>(),
        [0, 1, 3]
    );

    // Each entry's stipple a pixel lower for its place in KLayout's list,
    // the group's own entry counted, as KLayout offsets them; 7/0, which
    // the .lyp doesn't list, not at all.
    assert_eq!(
        data.layers
            .iter()
            .map(|layer| layer.offset)
            .collect::<Vec<_>>(),
        [1, 2, 3, 4, 0]
    );
}

#[test]
fn a_wildcard_entry_draws_every_layer_that_it_selects() {
    let properties = lyp::read(
        "<layer-properties><properties><name>all</name><fill-color>#123456</fill-color><source>*/*@1</source></properties></layer-properties>",
    )
    .unwrap();
    let data = data(&gds::read(SQUARE).unwrap(), Some(&properties)).unwrap();
    assert_eq!(data.layers.len(), 1);
    assert_eq!(data.layers[0].sources, [0, 1, 2]);
    assert_eq!(data.layers[0].listed, None);
    let other_layout = lyp::read(
        "<layer-properties><properties><source>1/0@2</source></properties></layer-properties>",
    )
    .unwrap();
    let data = super::data(&gds::read(SQUARE).unwrap(), Some(&other_layout)).unwrap();
    // It selects nothing, so every layer is one that it doesn't list, hidden.
    assert!(
        data.layers
            .iter()
            .all(|layer| !layer.visible && layer.listed.is_none())
    );
}

#[test]
fn a_pdks_pins_start_shown_and_its_fill_marks_hidden_as_the_render_does() {
    let properties = lyp::read(SQUARE_LYP).unwrap();
    let mut library = gds::read(SQUARE).unwrap();
    let mut unlisted = library.structures[0].elements[0].clone();
    if let gds::ElementKind::Boundary(boundary) = &mut unlisted.kind {
        boundary.layer = 7;
    }
    library.structures[0].elements.push(unlisted);
    let mut data = data(&library, Some(&properties)).unwrap();
    // 2/0 a pin, 1/0 a fill mark, 3/0 both, and 7/0, which the .lyp
    // doesn't list, a pin.
    let pdk = PdkLayers {
        pins: [(2, 0), (3, 0), (7, 0)].into(),
        fill_marks: [(1, 0), (3, 0)].into(),
        ..PdkLayers::default()
    };
    show(&mut data, &pdk.pins, &pdk.fill_marks);
    let visible: Vec<(&str, bool)> = data
        .layers
        .iter()
        .map(|layer| (layer.name.as_str(), layer.visible))
        .collect();
    assert_eq!(
        visible,
        [
            ("outer", false),
            ("inner", true),
            // A fill mark wins, as the render hides them last.
            ("pins 3/0", false),
            ("outer again", false),
            // The render changes only the .lyp's entries.
            ("7/0", false),
        ]
    );
}

#[test]
fn an_override_reaches_an_entry_that_names_a_layer_through_its_group() {
    // 2/* in a group of */0, hidden: it names 2/0 alone, a pin.
    let properties = lyp::read(
        "<layer-properties><properties><name>g</name><source>*/0</source>\
         <group-members><name>m</name><visible>false</visible><source>2/*</source></group-members>\
         </properties></layer-properties>",
    )
    .unwrap();
    let mut data = data(&gds::read(SQUARE).unwrap(), Some(&properties)).unwrap();
    assert_eq!(data.layers[0].listed, Some((2, 0)));
    assert_eq!(data.layers[0].sources, [1]);
    assert!(!data.layers[0].visible);
    show(&mut data, &[(2, 0)].into(), &BTreeSet::new());
    assert!(data.layers[0].visible);
}
