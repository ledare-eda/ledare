// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Unit tests for [`crate::json`].

use super::json;
use crate::data::{Bounds, data};
use crate::lyp;

const HIERARCHY: &[u8] = include_bytes!("testdata/hierarchy.gds");
const SQUARE: &[u8] = include_bytes!("testdata/square.gds");
const SQUARE_LYP: &str = include_str!("testdata/square.lyp");

#[test]
fn json_holds_the_data_compactly() {
    let model = data(&gds::read(HIERARCHY).unwrap(), None).unwrap();
    let encoded = json(&model, "klayout");
    assert!(
        encoded.starts_with("{\"unit\":0.001,\"style\":\"klayout\","),
        "{encoded}"
    );
    assert!(
        encoded.contains("\"layers\":[[1,0,\"1/0\",\"#"),
        "a layer: its numbers, name and colours: {encoded}"
    );
    // A placement that only moves, one turned, and an array.
    assert!(encoded.contains("[0,0,1000]"), "{encoded}");
    assert!(encoded.contains("[0,6000,0,0,1,-1,0]"), "{encoded}");
    assert!(
        encoded.contains("[0,0,4000,1,0,0,1,2,3,2000,0,0,3000]"),
        "{encoded}"
    );
    // The leaf: its bounds, its layers, its rectangle and its triangle.
    assert!(
        encoded.contains(
            "[\"leaf\",[0,0,1000,2000],[0,1],1,[[0,[0,0,1000,500],[]],[1,[],[[0,1000,1000,1000,0,2000]]]],[],[[2,500,250,\"a\",1,1]]]"
        ),
        "{encoded}"
    );
    assert!(encoded.ends_with(",\"tops\":[1,2]}"), "{encoded}");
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
    let encoded = json(&data(&library, None).unwrap(), "klayout");
    assert!(
        encoded.contains(
            "[[0,[5000,-2000,1000,1000,-5000,2000,10000,10000,20000,30000,1000,500],[]],"
        ),
        "{encoded}"
    );
}

#[test]
fn json_writes_no_tag_into_its_element() {
    let mut library = gds::read(SQUARE).unwrap();
    library.structures[0].name = "</script><b>\"\\".to_owned();
    let encoded = json(&data(&library, None).unwrap(), "klayout");
    assert!(!encoded.contains('<'), "{encoded}");
    let escaped = "\"\\u003c/script>\\u003cb>\\\"\\\\\"";
    assert!(encoded.contains(escaped), "{escaped} in {encoded}");
}

#[test]
fn json_encodes_lyp_layers_stipples_and_groups() {
    let properties = lyp::read(SQUARE_LYP).unwrap();
    let mut library = gds::read(SQUARE).unwrap();
    let mut unlisted = library.structures[0].elements[0].clone();
    if let gds::ElementKind::Boundary(boundary) = &mut unlisted.kind {
        boundary.layer = 7;
    }
    library.structures[0].elements.push(unlisted);
    let model = data(&library, Some(&properties)).unwrap();
    let encoded = json(&model, "klayout");
    assert!(
        encoded.contains("\"layers\":[[1,0,\"outer\",\"#ff0000\",\"#800000\",1,0,1,\"**..\",0,0,0,[0],1],[2,0,\"inner\",\"#80ff80\",\"#004000\",0,1,2,\"\",1,1,0,[1],2],[3,0,\"pins 3/0\",\"#0000ff\",\"#0000ff\",1,-1,1,\"\",0,0,null,[2],3],[1,0,\"outer again\",\"#ffff00\",\"#ffff00\",1,2,2,\"*.\",0,0,null,[0],4],[7,0,\"7/0\","),
        "{encoded}"
    );
    assert!(
        encoded.contains(",null,[3],0]],\"stipples\":[[\"..*.\",\"*...\"],[\"*.......\","),
        "{encoded}"
    );
    assert!(
        encoded.contains("],\"groups\":[\"squares\"],\"structures\":"),
        "{encoded}"
    );
}

#[test]
fn non_finite_gds_geometry_serializes_as_zero_never_null() {
    let mut model = data(&gds::read(SQUARE).unwrap(), None).unwrap();
    model.extent = Some(Bounds {
        x0: f64::NEG_INFINITY,
        y0: f64::NAN,
        x1: f64::INFINITY,
        y1: 10.0,
    });
    let encoded = json(&model, "klayout");
    assert!(
        encoded.contains(r#""extent":[0,0,0,10]"#),
        "non-finite extent must serialize as 0, got: {encoded}"
    );
}
