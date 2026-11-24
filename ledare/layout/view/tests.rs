//! The page's data, its JSON and its HTML, on the files in testdata/, which
//! write_testdata.py writes: hierarchy.gds, a leaf placed as it is, turned
//! and as an array, a path, labels and a second top, and square.gds, two
//! squares and a label.

use std::collections::BTreeSet;

use std::path::Path;

use crate::data::{Bounds, Data, Label, Lattice, data};
use crate::html::{self, Options};
use crate::{Arguments, json, parse, view};

const HIERARCHY: &[u8] = include_bytes!("testdata/hierarchy.gds");
const SQUARE: &[u8] = include_bytes!("testdata/square.gds");

fn hierarchy() -> Data {
    data(&gds::read(HIERARCHY).unwrap()).unwrap()
}

fn options(id: &str) -> Options {
    Options {
        id: Some(id.to_owned()),
        height: 600,
        style: "klayout".to_owned(),
    }
}

/// The structure of the data named `name`.
fn structure<'data>(data: &'data Data, name: &str) -> &'data crate::data::Structure {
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

fn data_of(bytes: &[u8]) -> Data {
    data(&gds::read(bytes).unwrap()).unwrap()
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
    let error = data(&library).unwrap_err();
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
    let error = data(&library).unwrap_err();
    assert!(error.to_string().ends_with("places itself"), "{error}");
}

#[test]
fn json_holds_the_data_compactly() {
    let json = json::json(&hierarchy(), "klayout");
    assert!(
        json.starts_with("{\"unit\":0.001,\"style\":\"klayout\","),
        "{json}"
    );
    assert!(
        json.contains("\"layers\":[[1,0,\"1/0\",\"#"),
        "a layer: its numbers, name and colours: {json}"
    );
    // A placement that only moves, one turned, and an array.
    assert!(json.contains("[0,0,1000]"), "{json}");
    assert!(json.contains("[0,6000,0,0,1,-1,0]"), "{json}");
    assert!(
        json.contains("[0,0,4000,1,0,0,1,2,3,2000,0,0,3000]"),
        "{json}"
    );
    // The leaf: its bounds, its layers, its rectangle and its triangle.
    assert!(
        json.contains(
            "[\"leaf\",[0,0,1000,2000],[0,1],1,[[0,[0,0,1000,500],[]],[1,[],[[0,1000,1000,1000,0,2000]]]],[],[[2,500,250,\"a\",1,1]]]"
        ),
        "{json}"
    );
    assert!(json.ends_with(",\"tops\":[1,2]}"), "{json}");
}

#[test]
fn json_writes_each_rectangle_from_the_one_before_by_least_y_then_x() {
    let mut library = gds::read(SQUARE).unwrap();
    let square = library.structures[0].elements[0].clone();
    for (x0, y0, x1, y1) in [(20000, 30000, 21000, 30500), (5000, -2000, 6000, -1000)] {
        let mut element = square.clone();
        if let gds::ElementKind::Boundary(boundary) = &mut element.kind {
            boundary.points = [(x0, y0), (x1, y0), (x1, y1), (x0, y1), (x0, y0)]
                .into_iter()
                .map(|(x, y)| gds::Point { x, y })
                .collect();
        }
        library.structures[0].elements.push(element);
    }
    let json = json::json(&data(&library).unwrap(), "klayout");
    assert!(
        json.contains(
            "[[0,[5000,-2000,1000,1000,-5000,2000,10000,10000,20000,30000,1000,500],[]],"
        ),
        "{json}"
    );
}

#[test]
fn json_writes_no_tag_into_its_element() {
    let mut library = gds::read(SQUARE).unwrap();
    library.structures[0].name = "</script><b>\"\\".to_owned();
    let json = json::json(&data(&library).unwrap(), "klayout");
    assert!(!json.contains('<'), "{json}");
    let escaped = "\"\\u003c/script>\\u003cb>\\\"\\\\\"";
    assert!(json.contains(escaped), "{escaped} in {json}");
}

/// The values of the attribute `name` in `html`, in its order.
fn attributes<'html>(html: &'html str, name: &str) -> Vec<&'html str> {
    let marker = format!(" {name}=\"");
    html.match_indices(&marker)
        .map(|(start, _)| {
            let value = &html[start + marker.len()..];
            &value[..value.find('"').unwrap()]
        })
        .collect()
}

/// The selectors of the fragment's style element.
fn selectors(fragment: &str) -> Vec<String> {
    let style =
        &fragment[fragment.find("<style>").unwrap() + 7..fragment.find("</style>").unwrap()];
    style
        .split('}')
        .filter(|rule| !rule.trim().is_empty())
        .map(|rule| rule[..rule.find('{').unwrap()].trim().to_owned())
        .collect()
}

#[test]
fn a_fragment_is_one_element_whose_style_applies_under_it_alone() {
    let fragment = view(
        HIERARCHY,
        Path::new("hierarchy.gds"),
        true,
        &options("view-a"),
    )
    .unwrap();
    assert!(
        fragment.starts_with("<div id=\"view-a\" class=\"gds-view\">"),
        "{fragment}"
    );
    assert!(fragment.ends_with("</script></div>"));
    for tag in ["<html", "<head", "<body", "<!doctype", "<link", " src="] {
        assert!(!fragment.contains(tag), "{tag} in the fragment");
    }
    assert_eq!(attributes(&fragment, "id"), ["view-a"]);
    for selector in selectors(&fragment) {
        assert!(selector.starts_with("#view-a"), "{selector}");
    }
    // Its data and its script inline, the script once, which nothing in it
    // can end early.
    assert!(fragment.contains("<script type=\"application/json\">{\"unit\":"));
    assert_eq!(fragment.matches(html::SCRIPT).count(), 1);
    assert!(!html::SCRIPT.to_ascii_lowercase().contains("</script"));
    assert!(!html::SCRIPT.contains("<!--"));
    assert!(fragment.contains("height:600px"));
}

#[test]
fn two_fragments_in_one_page_share_no_id() {
    let first = view(
        HIERARCHY,
        Path::new("hierarchy.gds"),
        true,
        &options("gds-view-hierarchy"),
    )
    .unwrap();
    let second = view(
        SQUARE,
        Path::new("square.gds"),
        true,
        &options("gds-view-square"),
    )
    .unwrap();
    let page = html::page("both", &format!("{first}{second}"));
    let ids = attributes(&page, "id");
    assert_eq!(ids, ["gds-view-hierarchy", "gds-view-square"]);
    for (fragment, id) in [(&first, "gds-view-hierarchy"), (&second, "gds-view-square")] {
        for selector in selectors(fragment) {
            assert!(
                selector.starts_with(&format!("#{id}>")) || selector == format!("#{id}"),
                "{selector}"
            );
        }
    }
}

#[test]
fn a_page_is_the_fragment_in_a_skeleton() {
    let options = options("gds-view-square");
    let fragment = view(SQUARE, Path::new("dir/square.gds"), true, &options).unwrap();
    let page = view(SQUARE, Path::new("dir/square.gds"), false, &options).unwrap();
    assert!(page.starts_with("<!doctype html>\n<html lang=\"en\">"));
    assert!(page.contains("<title>square.gds</title>"));
    assert_eq!(page.matches(&fragment).count(), 1);
    assert!(page.ends_with("</body>\n</html>\n"));
    // The skeleton sets no style of its own on html or body.
    assert_eq!(page.matches("<style>").count(), 1);
}

#[test]
fn ids_by_the_file_and_a_hash_unless_given() {
    assert_eq!(
        html::default_id(
            Path::new("bazel-bin/blocks/ota/ota_sky130A.gds"),
            "0123456789abcdef"
        ),
        "gds-view-ota_sky130A-01234567"
    );
    assert_eq!(
        html::default_id(Path::new("a b.c.gds"), "fedcba98"),
        "gds-view-a-b-c-fedcba98"
    );
    assert_eq!(html::digest(&[b"a", b"bc"]).len(), 64);
    assert_ne!(html::digest(&[b"a", b"bc"]), html::digest(&[b"ab", b"c"]));
    assert!(html::valid_id("view-1_a"));
    for invalid in ["", "1view", "a b", "a:b", "-a"] {
        assert!(!html::valid_id(invalid), "{invalid}");
    }
}

/// A fragment of `bytes`, named `path`, of the default id at `height`.
fn default_fragment(bytes: &[u8], path: &str, height: u32) -> String {
    let options = Options {
        id: None,
        height,
        style: "klayout".to_owned(),
    };
    view(bytes, Path::new(path), true, &options).unwrap()
}

#[test]
fn two_default_id_fragments_in_one_page_keep_their_own_style() {
    // One file at two heights.
    let tall = default_fragment(SQUARE, "square.gds", 300);
    let short = default_fragment(SQUARE, "square.gds", 200);
    // Two files of one name.
    let before = default_fragment(SQUARE, "before/cell.gds", 300);
    let after = default_fragment(HIERARCHY, "after/cell.gds", 300);
    let page = html::page(
        "all",
        &[&tall, &short, &before, &after]
            .map(|f| f.as_str())
            .concat(),
    );
    let ids = attributes(&page, "id");
    assert_eq!(ids.len(), 4);
    assert_eq!(ids.iter().collect::<BTreeSet<_>>().len(), 4, "{ids:?}");
    for (fragment, height) in [(&tall, 300), (&short, 200), (&before, 300), (&after, 300)] {
        let id = attributes(fragment, "id")[0];
        assert!(id.starts_with("gds-view-"), "{id}");
        for selector in selectors(fragment) {
            assert!(
                selector == format!("#{id}") || selector.starts_with(&format!("#{id}>")),
                "{selector} in {id}"
            );
        }
        assert!(fragment.contains(&format!("#{id}{{display:grid;")), "{id}");
        assert!(fragment.contains(&format!("height:{height}px")), "{id}");
    }
    // The same file with the same options: one id, the same style.
    assert_eq!(
        attributes(&default_fragment(SQUARE, "square.gds", 300), "id"),
        attributes(&tall, "id")
    );
}

fn arguments(values: &[&str]) -> Result<Arguments, String> {
    parse(values.iter().map(|&value| value.to_owned()))
}

#[test]
fn arguments_read_as_the_usage_says() {
    let read = arguments(&["in/ota.gds", "--output=out.html"]).unwrap();
    assert_eq!(read.input, Path::new("in/ota.gds"));
    assert_eq!(read.output, Path::new("out.html"));
    assert!(!read.fragment);
    assert_eq!(
        read.options,
        Options {
            id: None,
            height: 600,
            style: "klayout".to_owned(),
        }
    );
    let read = arguments(&[
        "--fragment",
        "--id=mine",
        "--height=400",
        "--style=klayout",
        "--output=o.html",
        "a.gds",
    ])
    .unwrap();
    assert!(read.fragment);
    assert_eq!(
        read.options,
        Options {
            id: Some("mine".to_owned()),
            height: 400,
            style: "klayout".to_owned(),
        }
    );
    for wrong in [
        &["a.gds"][..],
        &["--output=o.html"],
        &["a.gds", "b.gds", "--output=o.html"],
        &["a.gds", "--output=o.html", "--id=1"],
        &["a.gds", "--output=o.html", "--height=0"],
        &["a.gds", "--output=o.html", "--height=1.5"],
        &["a.gds", "--output=o.html", "--style=smooth"],
        &["a.gds", "--output=o.html", "--zoom"],
    ] {
        assert!(arguments(wrong).is_err(), "{wrong:?}");
    }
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
    let data = data(&library).unwrap();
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
    let json = json::json(&data, "klayout");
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
    let data = data(&library).unwrap();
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
    let data = data(&library).unwrap();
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
    let data = data(&library).unwrap();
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
