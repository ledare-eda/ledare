// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

use symbol_rust_proto::ledare::schematic::{self as proto, path_segment, shape};

use crate::coords::Point;
use crate::svg::{ALLOWED_CLASSES, parse_art};

#[test]
fn parses_all_allowed_elements_and_classes() {
    let art = r#"
        <path d="M-2 -1 L0 1 H2 V-1 C2.5 -1 2.5 1 3 1 Q3.5 0 4 1 A1 0.5 0 0 1 6 1 Z" class="outline"/>
        <line x1="-1" y1="0" x2="1" y2="0" class="pin"/>
        <polyline points="0,0 1,1 2,0" class="thin"/>
        <polygon points="-1,-1 1,-1 0,1" class="fill"/>
        <rect x="-1" y="-1" width="2" height="2" rx="0.2" class="outline"/>
        <circle cx="0" cy="0" r="0.3" class="mark"/>
        <ellipse cx="0" cy="0" rx="0.5" ry="0.25" class="mark"/>
        <text x="-1.5" y="0" text-anchor="middle" class="label">+</text>
        <text x="1.5" y="0">out</text>
    "#;
    let parsed = parse_art(art).expect("valid SVG subset artwork");
    assert_eq!(parsed.shapes.len(), 7);
    assert_eq!(parsed.texts.len(), 2);

    // Verify rect rx defaulted ry = rx.
    let Some(shape::Kind::Rect(r)) = &parsed.shapes[4].kind else {
        panic!("expected rect");
    };
    assert_eq!((r.rx, r.ry), (0.2, 0.2));

    // Verify text anchors.
    assert_eq!(
        parsed.texts[0].anchor.as_known(),
        Some(proto::TextAnchor::MIDDLE)
    );
    assert_eq!(parsed.texts[0].text, "+");
    assert_eq!(
        parsed.texts[1].anchor.as_known(),
        Some(proto::TextAnchor::START)
    );
    assert_eq!(parsed.texts[1].css_class, "label");

    // Verify every allowed class parses.
    for cls in ALLOWED_CLASSES {
        let snippet = format!(r#"<circle cx="0" cy="0" r="1" class="{cls}"/>"#);
        let p = parse_art(&snippet).unwrap();
        assert_eq!(p.shapes[0].css_class, cls);
    }
}

#[test]
fn path_relative_commands_implicit_repeats_packed_arc_flags_and_close_reset() {
    let art = r#"<path d="m1 2 2 0 0 3 h-1 v-1 l-1-1 c0.5 0 1 0.5 1 1 q0.5-0.5 1 0 a1 2 45 012 3 z l1 0"/>"#;
    let parsed = parse_art(art).expect("valid relative path");
    let Some(shape::Kind::Path(p)) = &parsed.shapes[0].kind else {
        panic!("expected path");
    };
    // Segments: m(1,2), implicit l(3,2), implicit l(3,5), h(2,5), v(2,4), l(1,3), c(2,4), q(3,4), a(5,7), z(back to 1,2), l(2,2)
    assert_eq!(p.segments.len(), 11);
    let Some(path_segment::Kind::MoveTo(m)) = &p.segments[0].kind else {
        panic!("expected MoveTo");
    };
    assert_eq!(
        Point::from_proto(m.to.as_option().unwrap()),
        Point::new(1.0, 2.0)
    );

    let Some(path_segment::Kind::LineTo(l1)) = &p.segments[1].kind else {
        panic!("expected implicit LineTo after m");
    };
    assert_eq!(
        Point::from_proto(l1.to.as_option().unwrap()),
        Point::new(3.0, 2.0)
    );

    let Some(path_segment::Kind::ArcTo(arc)) = &p.segments[8].kind else {
        panic!("expected ArcTo");
    };
    assert!(!arc.large_arc);
    assert!(arc.sweep);
    assert_eq!(arc.x_rotation, 45.0);
    assert_eq!(
        Point::from_proto(arc.to.as_option().unwrap()),
        Point::new(5.0, 7.0)
    );

    // After z, cur resets to subpath start (1, 2), so l1 0 goes to (2, 2).
    let Some(path_segment::Kind::LineTo(after_z)) = &p.segments[10].kind else {
        panic!("expected LineTo after Z");
    };
    assert_eq!(
        Point::from_proto(after_z.to.as_option().unwrap()),
        Point::new(2.0, 2.0)
    );
}

#[test]
fn empty_art_is_allowed() {
    let parsed = parse_art("   \n\t  ").expect("empty art is valid");
    assert!(parsed.shapes.is_empty());
    assert!(parsed.texts.is_empty());
}

#[test]
fn refuses_disallowed_xml_and_svg_constructs() {
    let cases = [
        // Root <svg>
        r#"<svg><circle cx="0" cy="0" r="1"/></svg>"#,
        // XML declaration & DOCTYPE & comments & PIs
        r#"<?xml version="1.0"?><circle cx="0" cy="0" r="1"/>"#,
        r#"<!DOCTYPE svg><circle cx="0" cy="0" r="1"/>"#,
        r#"<!-- comment --><circle cx="0" cy="0" r="1"/>"#,
        r#"<?target data?><circle cx="0" cy="0" r="1"/>"#,
        // Namespaces & unknown elements
        r#"<g><line x1="0" y1="0" x2="1" y2="1"/></g>"#,
        r#"<script>alert(1)</script>"#,
        r#"<image x="0" y="0" width="1" height="1"/>"#,
        r#"<a href="https://example.com"><circle cx="0" cy="0" r="1"/></a>"#,
        r#"<circle xmlns="http://www.w3.org/2000/svg" cx="0" cy="0" r="1"/>"#,
        // Nested children & stray text
        r#"<circle cx="0" cy="0" r="1"><title>x</title></circle>"#,
        r#"<text x="0" y="0"><tspan>hi</tspan></text>"#,
        r#"stray text<circle cx="0" cy="0" r="1"/>"#,
        r#"<text x="0" y="0">   </text>"#,
        // Disallowed styling/scripting/identity attributes
        r#"<circle cx="0" cy="0" r="1" style="fill:red"/>"#,
        r#"<circle cx="0" cy="0" r="1" stroke="black"/>"#,
        r#"<circle cx="0" cy="0" r="1" fill="none"/>"#,
        r#"<circle cx="0" cy="0" r="1" color="red"/>"#,
        r#"<text x="0" y="0" font-size="12">a</text>"#,
        r#"<circle cx="0" cy="0" r="1" transform="translate(1,1)"/>"#,
        r#"<circle cx="0" cy="0" r="1" id="c1"/>"#,
        r#"<circle cx="0" cy="0" r="1" href="x"/>"#,
        r#"<circle cx="0" cy="0" r="1" onclick="x()"/>"#,
        // Bad class & text-anchor
        r#"<circle cx="0" cy="0" r="1" class="fancy"/>"#,
        r#"<circle cx="0" cy="0" r="1" class=""/>"#,
        r#"<text x="0" y="0" text-anchor="justify">a</text>"#,
        // Non-finite, negative, zero dimensions
        r#"<circle cx="0" cy="0" r="0"/>"#,
        r#"<circle cx="0" cy="0" r="-1"/>"#,
        r#"<circle cx="NaN" cy="0" r="1"/>"#,
        r#"<circle cx="inf" cy="0" r="1"/>"#,
        r#"<circle cx="1px" cy="0" r="1"/>"#,
        r#"<rect x="0" y="0" width="0" height="1"/>"#,
        r#"<rect x="0" y="0" width="1" height="-1"/>"#,
        r#"<rect x="0" y="0" width="1" height="1" rx="-0.1"/>"#,
        r#"<ellipse cx="0" cy="0" rx="0" ry="1"/>"#,
        // Malformed points
        r#"<polyline points=""/>"#,
        r#"<polyline points="0,0"/>"#,
        r#"<polygon points="0,0 1,1"/>"#,
        r#"<polyline points="0,0 1"/>"#,
        r#"<polyline points="0,,0 1,1"/>"#,
        r#"<polyline points="0,0 1,1,"/>"#,
        // Malformed path d
        r#"<path d=""/>"#,
        r#"<path d="L1 1"/>"#,
        r#"<path d="M0 0 S1 1 2 2"/>"#,
        r#"<path d="M0 0 T1 1"/>"#,
        r#"<path d="M0"/>"#,
        r#"<path d="M0 0 A1 1 0 2 0 2 2"/>"#,
        r#"<path d="M0 0 A0 1 0 0 0 2 2"/>"#,
        r#"<path d="M0 0 A-1 1 0 0 0 2 2"/>"#,
        r#"<path d="M0 0, L1 1"/>"#,
        r#"<path d="M0,,0"/>"#,
        // Non-finite derived coordinates from finite inputs
        r#"<path d="M1e308 0 h1e308"/>"#,
        r#"<path d="M0 1e308 v1e308"/>"#,
        r#"<path d="M1e308 0 l1e308 0"/>"#,
        r#"<path d="M1e308 0 m1e308 0"/>"#,
        r#"<path d="M1e308 0 c1e308 0 0 0 0 0"/>"#,
        r#"<path d="M1e308 0 q1e308 0 0 0"/>"#,
        r#"<path d="M1e308 0 a1 1 0 0 1 1e308 0"/>"#,
        r#"<rect x="1e308" y="0" width="1e308" height="1"/>"#,
        r#"<rect x="0" y="1e308" width="1" height="1e308"/>"#,
        r#"<circle cx="1e308" cy="0" r="1e308"/>"#,
        r#"<circle cx="-1e308" cy="0" r="1e308"/>"#,
        r#"<ellipse cx="1e308" cy="0" rx="1e308" ry="1"/>"#,
        r#"<ellipse cx="0" cy="-1e308" rx="1" ry="1e308"/>"#,
    ];

    for case in cases {
        assert!(
            parse_art(case).is_err(),
            "expected artwork to be refused: {case}"
        );
    }
}
