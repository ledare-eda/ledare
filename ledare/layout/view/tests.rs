//! The page's data, its JSON and its HTML, on the files in testdata/, which
//! write_testdata.py writes: hierarchy.gds, a leaf placed as it is, turned
//! and as an array, a path, labels and a second top, and square.gds, two
//! squares and a label.

use std::collections::BTreeSet;

use std::path::Path;

use crate::data::{Bounds, Data, Fill, Label, Lattice, data};
use crate::html::{self, Options};
use crate::{Arguments, json, lyp, parse, view};

const HIERARCHY: &[u8] = include_bytes!("testdata/hierarchy.gds");
const SQUARE: &[u8] = include_bytes!("testdata/square.gds");

fn hierarchy() -> Data {
    data(&gds::read(HIERARCHY).unwrap(), None).unwrap()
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
    data(&gds::read(bytes).unwrap(), None).unwrap()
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
    let json = json::json(&data(&library, None).unwrap(), "klayout");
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
    let json = json::json(&data(&library, None).unwrap(), "klayout");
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
        None,
        None,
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
        None,
        None,
        true,
        &options("gds-view-hierarchy"),
    )
    .unwrap();
    let second = view(
        SQUARE,
        Path::new("square.gds"),
        None,
        None,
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
    let fragment = view(
        SQUARE,
        Path::new("dir/square.gds"),
        None,
        None,
        true,
        &options,
    )
    .unwrap();
    let page = view(
        SQUARE,
        Path::new("dir/square.gds"),
        None,
        None,
        false,
        &options,
    )
    .unwrap();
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
    view(bytes, Path::new(path), None, None, true, &options).unwrap()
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

const SQUARE_LYP: &str = include_str!("testdata/square.lyp");

#[test]
fn a_lyp_reads_into_its_entries_in_order_with_groups_and_patterns() {
    // testdata/square.lyp, as KLayout's LayoutView 0.30.12 saved it: a group
    // of two, each member its own <group-members>, a layer twice.
    let properties = lyp::read(SQUARE_LYP).unwrap();
    // Each entry's source, layer, name and group.
    type Row<'a> = (
        &'a str,
        Option<(i32, i32)>,
        Option<&'a str>,
        Option<&'a str>,
    );
    let entries: Vec<Row> = properties
        .entries
        .iter()
        .map(|entry| {
            (
                entry.source.as_str(),
                entry.selection.exact(),
                entry.name.as_deref(),
                entry.group.as_deref(),
            )
        })
        .collect();
    assert_eq!(
        entries,
        [
            ("1/0@1", Some((1, 0)), Some("outer"), Some("squares")),
            ("2/0@1", Some((2, 0)), Some("inner"), Some("squares")),
            ("pins 3/0@1", Some((3, 0)), None, None),
            ("1/0@1", Some((1, 0)), Some("outer again"), None),
            ("9/9@1", Some((9, 9)), Some("absent"), None),
        ]
    );
    let inner = &properties.entries[1];
    assert_eq!(inner.fill, Some(lyp::Colour(0, 255, 0)));
    assert_eq!((inner.fill_brightness, inner.frame_brightness), (128, -128));
    assert_eq!(inner.stipple, Some(lyp::Reference::BuiltIn(9)));
    assert_eq!(inner.width, Some(2));
    assert!(!inner.visible && inner.transparent && inner.xfill && inner.valid);
    assert!(!properties.entries[2].valid);
    assert_eq!(
        properties.stipple(lyp::Reference::Custom(0)).unwrap().rows,
        ["..*.", "*..."]
    );
    assert_eq!(
        properties.line_style(lyp::Reference::Custom(0)).unwrap(),
        "**.."
    );
    assert_eq!(
        properties.entries[3].line_style,
        Some(lyp::Reference::BuiltIn(1))
    );
    assert!(
        properties
            .stipple(lyp::Reference::BuiltIn(1))
            .unwrap()
            .is_hollow()
    );
}

#[test]
fn a_hidden_group_hides_its_members_and_groups_nest() {
    let text = r#"<layer-properties>
 <properties><name>outer</name><visible>false</visible>
  <group-members><name>a</name><source>1/0@1</source></group-members>
  <group-members><name>inner</name><visible>true</visible>
   <group-members><name>b</name><source>2/0@1</source></group-members>
  </group-members>
 </properties>
</layer-properties>"#;
    let properties = lyp::read(text).unwrap();
    let entries: Vec<(&str, bool, Option<&str>)> = properties
        .entries
        .iter()
        .map(|entry| {
            (
                entry.name.as_deref().unwrap(),
                entry.visible,
                entry.group.as_deref(),
            )
        })
        .collect();
    assert_eq!(
        entries,
        [("a", false, Some("outer")), ("b", false, Some("inner"))]
    );
}

#[test]
fn sources_select_as_klayout_selects_or_are_refused() {
    let select = |source: &str| lyp::Selection::parse(source).unwrap();
    // Every layer of the first layout, and of any.
    for source in ["*/*@1", "*/*@*", "*/*"] {
        assert!(
            select(source).matches((1, 0)) && select(source).matches((235, 4)),
            "{source}"
        );
    }
    // Another layout's, which a page of one file hasn't.
    assert!(!select("1/0@2").matches((1, 0)));
    // A range, a layer's name before its numbers, and a name alone.
    assert!(select("10-20/0").matches((15, 0)) && !select("10-20/0").matches((21, 0)));
    assert!(select("COMP 22/0@1").matches((22, 0)));
    assert_eq!(select("COMP"), lyp::Selection::Nothing);
    assert_eq!(select("68/20@1").exact(), Some((68, 20)));
    assert_eq!(select("*/20").exact(), None);
    // KLayout's other selectors, which the view doesn't apply.
    for source in ["1/0@1#1", "1/0@1 (r90)", "1/0@1 [prop]", "1/0,2/0", "1"] {
        let error = lyp::Selection::parse(source).unwrap_err().to_string();
        assert!(
            error.contains("that the view doesn't apply"),
            "{source}: {error}"
        );
    }
    // And a .lyp with one is refused.
    let refused = lyp::read(
        "<layer-properties><properties><source>1/0@1#1</source></properties></layer-properties>",
    );
    assert!(refused.is_err());
}
#[test]
fn a_pattern_that_the_file_or_the_view_hasnt_is_refused() {
    let properties = lyp::read(SQUARE_LYP).unwrap();
    assert_eq!(
        properties
            .stipple(lyp::Reference::Custom(1))
            .unwrap_err()
            .to_string(),
        "C1: no stipple of order 2 in the file"
    );
    assert_eq!(
        properties
            .stipple(lyp::Reference::BuiltIn(7))
            .unwrap_err()
            .to_string(),
        "I7: a stipple of KLayout's that the view doesn't hold"
    );
    assert!(lyp::read("<svg/>").is_err());
    assert!(lyp::read("not xml").is_err());
    assert!(lyp::read("<layer-properties><properties><fill-color>red</fill-color></properties></layer-properties>").is_err());
}

#[test]
fn brightness_as_klayout_draws_it() {
    // What KLayout's LayoutView 0.30.12 drew of a solid layer of each colour
    // at each brightness.
    for (colour, brightness, drawn) in [
        (0x804020, -128, 0x402010),
        (0x804020, -64, 0x5a2d16),
        (0x804020, -32, 0x6b351a),
        (0x804020, 32, 0x955f44),
        (0x804020, 64, 0xa67862),
        (0x804020, 128, 0xc0a090),
        (0x804020, 200, 0xd4bfb4),
        (0x20c0f0, -128, 0x106078),
        (0x20c0f0, -64, 0x1687a9),
        (0x20c0f0, -32, 0x1aa1c9),
        (0x20c0f0, 32, 0x44cbf3),
        (0x20c0f0, 64, 0x62d3f5),
        (0x20c0f0, 128, 0x90e0f8),
        (0x20c0f0, 200, 0xb4eafa),
    ] {
        let [_, r, g, b] = u32::to_be_bytes(colour);
        let [_, dr, dg, db] = u32::to_be_bytes(drawn);
        assert_eq!(
            lyp::Colour(r, g, b).brightened(brightness),
            lyp::Colour(dr, dg, db),
            "#{colour:06x} at {brightness}"
        );
    }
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

    let json = json::json(&data, "klayout");
    assert!(
        json.contains("\"layers\":[[1,0,\"outer\",\"#ff0000\",\"#800000\",1,0,1,\"**..\",0,0,0,[0],1],[2,0,\"inner\",\"#80ff80\",\"#004000\",0,1,2,\"\",1,1,0,[1],2],[3,0,\"pins 3/0\",\"#0000ff\",\"#0000ff\",1,-1,1,\"\",0,0,null,[2],3],[1,0,\"outer again\",\"#ffff00\",\"#ffff00\",1,2,2,\"*.\",0,0,null,[0],4],[7,0,\"7/0\","),
        "{json}"
    );
    assert!(
        json.contains(",null,[3],0]],\"stipples\":[[\"..*.\",\"*...\"],[\"*.......\","),
        "{json}"
    );
    assert!(
        json.contains("],\"groups\":[\"squares\"],\"structures\":"),
        "{json}"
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
    let data = crate::data::data(&gds::read(SQUARE).unwrap(), Some(&other_layout)).unwrap();
    // It selects nothing, so every layer is one that it doesn't list, hidden.
    assert!(
        data.layers
            .iter()
            .all(|layer| !layer.visible && layer.listed.is_none())
    );
}
#[test]
fn layer_properties_are_an_argument() {
    assert_eq!(
        arguments(&["a.gds", "--output=o.html"])
            .unwrap()
            .layer_properties,
        None
    );
    assert_eq!(
        arguments(&["a.gds", "--output=o.html", "--layer-properties=pdk/x.lyp"])
            .unwrap()
            .layer_properties
            .as_deref(),
        Some(Path::new("pdk/x.lyp"))
    );
}

#[test]
fn a_view_with_layer_properties_that_dont_read_is_refused() {
    let error = view(
        SQUARE,
        Path::new("square.gds"),
        Some("<svg/>"),
        None,
        false,
        &options("v"),
    )
    .unwrap_err();
    assert!(error.starts_with("layer properties: "), "{error}");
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
    let pdk = crate::PdkLayers {
        pins: [(2, 0), (3, 0), (7, 0)].into(),
        fill_marks: [(1, 0), (3, 0)].into(),
        layer_properties: String::new(),
    };
    crate::data::show(&mut data, &pdk.pins, &pdk.fill_marks);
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
fn a_groups_source_completes_its_members_as_klayout_resolves_it() {
    // KLayout's own example: 10/* in a group of */5 is 10/5.
    let properties = lyp::read(
        "<layer-properties><properties><name>g</name><source>*/5</source>\
         <group-members><name>m</name><source>10/*</source></group-members>\
         <group-members><name>n</name><source>*/*@2</source></group-members>\
         </properties></layer-properties>",
    )
    .unwrap();
    let m = properties.entries[0].selection;
    assert_eq!(m.exact(), Some((10, 5)));
    assert!(m.matches((10, 5)) && !m.matches((10, 6)) && !m.matches((11, 5)));
    // The member's own layout, the second, selects nothing.
    assert_eq!(properties.entries[1].selection, lyp::Selection::Nothing);
    // And a group's layout reaches its members.
    let other = lyp::read(
        "<layer-properties><properties><source>*/*@2</source>\
         <group-members><source>1/0</source></group-members>\
         </properties></layer-properties>",
    )
    .unwrap();
    assert_eq!(other.entries[0].selection, lyp::Selection::Nothing);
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
    crate::data::show(&mut data, &[(2, 0)].into(), &BTreeSet::new());
    assert!(data.layers[0].visible);
}
