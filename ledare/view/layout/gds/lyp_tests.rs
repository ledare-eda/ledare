// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Unit tests for [`crate::lyp`].

use super::{Colour, Reference, Selection, read};

const SQUARE_LYP: &str = include_str!("testdata/square.lyp");

#[test]
fn a_lyp_reads_into_its_entries_in_order_with_groups_and_patterns() {
    // testdata/square.lyp, as KLayout's LayoutView 0.30.12 saved it: a group
    // of two, each member its own <group-members>, a layer twice.
    let properties = read(SQUARE_LYP).unwrap();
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
    assert_eq!(inner.fill, Some(Colour(0, 255, 0)));
    assert_eq!((inner.fill_brightness, inner.frame_brightness), (128, -128));
    assert_eq!(inner.stipple, Some(Reference::BuiltIn(9)));
    assert_eq!(inner.width, Some(2));
    assert!(!inner.visible && inner.transparent && inner.xfill && inner.valid);
    assert!(!properties.entries[2].valid);
    assert_eq!(
        properties.stipple(Reference::Custom(0)).unwrap().rows,
        ["..*.", "*..."]
    );
    assert_eq!(properties.line_style(Reference::Custom(0)).unwrap(), "**..");
    assert_eq!(
        properties.entries[3].line_style,
        Some(Reference::BuiltIn(1))
    );
    assert!(
        properties
            .stipple(Reference::BuiltIn(1))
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
    let properties = read(text).unwrap();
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
    let select = |source: &str| Selection::parse(source).unwrap();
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
    assert_eq!(select("COMP"), Selection::Nothing);
    assert_eq!(select("68/20@1").exact(), Some((68, 20)));
    assert_eq!(select("*/20").exact(), None);
    // KLayout's other selectors, which the view doesn't apply.
    for source in ["1/0@1#1", "1/0@1 (r90)", "1/0@1 [prop]", "1/0,2/0", "1"] {
        let error = Selection::parse(source).unwrap_err().to_string();
        assert!(
            error.contains("that the view doesn't apply"),
            "{source}: {error}"
        );
    }
    // And a .lyp with one is refused.
    let refused = read(
        "<layer-properties><properties><source>1/0@1#1</source></properties></layer-properties>",
    );
    assert!(refused.is_err());
}

#[test]
fn a_pattern_that_the_file_or_the_view_hasnt_is_refused() {
    let properties = read(SQUARE_LYP).unwrap();
    assert_eq!(
        properties
            .stipple(Reference::Custom(1))
            .unwrap_err()
            .to_string(),
        "C1: no stipple of order 2 in the file"
    );
    assert_eq!(
        properties
            .stipple(Reference::BuiltIn(7))
            .unwrap_err()
            .to_string(),
        "I7: a stipple of KLayout's that the view doesn't hold"
    );
    assert!(read("<svg/>").is_err());
    assert!(read("not xml").is_err());
    assert!(read("<layer-properties><properties><fill-color>red</fill-color></properties></layer-properties>").is_err());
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
            Colour(r, g, b).brightened(brightness),
            Colour(dr, dg, db),
            "#{colour:06x} at {brightness}"
        );
    }
}

#[test]
fn a_groups_source_completes_its_members_as_klayout_resolves_it() {
    // KLayout's own example: 10/* in a group of */5 is 10/5.
    let properties = read(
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
    assert_eq!(properties.entries[1].selection, Selection::Nothing);
    // And a group's layout reaches its members.
    let other = read(
        "<layer-properties><properties><source>*/*@2</source>\
         <group-members><source>1/0</source></group-members>\
         </properties></layer-properties>",
    )
    .unwrap();
    assert_eq!(other.entries[0].selection, Selection::Nothing);
}
