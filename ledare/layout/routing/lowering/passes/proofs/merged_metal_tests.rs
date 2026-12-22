// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Physical cases derive gap coverage and corner and neck limits of a net's
//! merged metal.

use failures::Lack;
use graph_order::UNHELD;
use lowered_rows::Object;

use crate::testing::request_testing::graph::pin::NativeArea;
use crate::testing::request_testing::pin;
use crate::testing::{
    Physical, fixed_box, lacked_text, metal, named_lack, names, optional_lack, request_testing,
    tech,
};

use super::*;

#[test]
fn an_unfilled_gap_keeps_its_common_extent_past_64_bits() {
    // Two shapes of one conductor on sky130A's m1, 2^62 + 500 nm long
    // either side of the origin and 100 nm apart, along x and along y,
    // whose common extent passes 64 bits: the gap unfilled, its extent
    // over the least width.
    let tech = tech("sky130A");
    let coordinates: placing::Coordinates = [("$zero".to_string(), 0)].into();
    let at = |f: &Footprint| f.shape(&coordinates);
    let h: i64 = (1 << 62) / 5 * 5 + 500;
    for (a, b) in [
        ((0, -h, 140, h), (240, -h, 380, h)),
        ((-h, 0, h, 140), (-h, 240, h, 380)),
    ] {
        let a = fixed_box("a", "m1", "x", a, &["j"]);
        let b = fixed_box("b", "m1", "x", b, &["j"]);
        let both = [a.clone(), b.clone()];
        let metal = Metal::new(&both, &[], &at);
        let found = unfilled(&tech, &a, &b, &at, &metal).expect("a lack");
        // a/b own no fills and have no recorded object names: the lack
        // names a,m1,b,m1, with empty name lists. Both are net x on m1.
        // Edge gap=240-140=100 < m1.min_space=140; each rectangle's
        // narrow side is 140, below the wide-metal threshold 3000.
        // No metal covers the strip. Neither has `of`, so fill=False.
        // Common extent=2h=9_223_372_036_854_776_800 >= min_width=140:
        // across=None means "not too narrow", not a truncated i64 width.
        // Narrowing 2h to i64 would make it negative and report Some.
        assert_eq!(
            lacked_text(&found),
            ["a m1 b m1 [] [] | unfilled a x b x m1 100 140 False None 140"]
        );
    }
}

#[test]
fn the_corners_of_a_layout_past_32_bits_are_refused() {
    // A shape on sky130A's m1, 140 nm wide and apart, at each end of the
    // 32 bits in which the decks take a coordinate less its 140 nm, and a
    // nm past it, along x and along y; and its least width at the end of
    // the 32 bits in which they take a distance, and past it.
    let top: i64 = (1 << 31) - 1;
    let bottom: i64 = -(1 << 31);
    let coordinates: placing::Coordinates = [("$zero".to_string(), 0)].into();
    let at = |f: &Footprint| f.shape(&coordinates);
    let tech = tech("sky130A");
    let refused = |r: (i64, i64, i64, i64), reach: i64| {
        format!(
            "m1 (x): {}, with the rules' {reach} nm around it, past the 32 bits in which the \
             decks take a coordinate",
            Rect::new(r.0, r.1, r.2, r.3)
        )
    };
    for (r, past) in [
        ((top - 640, 0, top - 140, 500), false),
        ((top - 639, 0, top - 139, 500), true),
        ((bottom + 140, 0, bottom + 640, 500), false),
        ((bottom + 139, 0, bottom + 639, 500), true),
        ((0, top - 640, 500, top - 140), false),
        ((0, top - 639, 500, top - 139), true),
        ((0, bottom + 140, 500, bottom + 640), false),
        ((0, bottom + 139, 500, bottom + 639), true),
    ] {
        let a = fixed_box("a", "m1", "x", r, &["j"]);
        let found = match corners(&tech, &[a], &[], &at) {
            Ok(_) => None,
            Err(Failed::Layout(text)) => Some(text),
            Err(error) => panic!("{error:?}"),
        };
        assert_eq!(found, past.then(|| refused(r, 140)), "{r:?}");
    }
    for (width, said) in [
        ((1_i64 << 32) - 1, refused((0, 0, 500, 500), (1 << 32) - 1)),
        (
            1 << 32,
            format!(
                "m1 (x): its least width, {} nm, past the 32 bits in which the decks take a \
                 distance",
                1_i64 << 32
            ),
        ),
    ] {
        let mut descriptor = request_testing::descriptor("sky130A");
        for layer in &mut descriptor.layout.get_or_insert_default().layers {
            if layer.name == "m1" {
                layer.min_width_nm = width;
            }
        }
        let wide = Tech::new(descriptor).expect("the rules");
        let a = fixed_box("a", "m1", "x", (0, 0, 500, 500), &["j"]);
        let found = match corners(&wide, &[a], &[], &at) {
            Ok(_) => None,
            Err(Failed::Layout(text)) => Some(text),
            Err(error) => panic!("{error:?}"),
        };
        assert_eq!(found, Some(said), "{width}");
    }
}

#[test]
fn separate_same_net_metal_keeps_space_even_when_a_strip_covers_the_gap() {
    let mut scene = Physical::new("gf180mcuD");
    scene
        .base
        .push(Shape::new("m1", Rect::new(1000, 0, 1400, 1000), "n"));
    let space = scene.tech.space("m1", None).unwrap();
    for gap in [space, space - scene.tech.grid()] {
        let pad = metal("pad", (600 - gap, 200, 1000 - gap, 600), &["w"]);
        let found = scene.proof(std::slice::from_ref(&pad), &[]);
        // No native pin joins this piece: clearance is space, with the
        // boundary accepted and one grid step under it lacking a proof.
        assert_eq!(
            names(&found),
            optional_lack(gap != space, named_lack("pad", "m1", UNHELD))
        );
        if gap < space {
            let cover = metal("cover", (1000 - gap, 200, 1000, 600), &["w"]);
            let found = scene.proof(&[pad], &[cover]);
            assert_eq!(
                names(&found),
                vec![
                    named_lack("pad", "m1", UNHELD),
                    named_lack("cover", "m1", UNHELD),
                ]
            );
            assert!(
                found
                    .iter()
                    .all(|(_, why)| matches!(why, Lacking::Unseparated(u) if u.one_net))
            );
        }
    }
}

#[test]
fn a_joined_gap_needs_actual_coverage_at_and_below_the_minimum_fill_width() {
    let mut scene = Physical::new("gf180mcuD");
    scene.pin("c", Rect::new(1100, 100, 1300, 300), "n");
    scene
        .base
        .push(Shape::new("m1", Rect::new(1000, 0, 1400, 2000), "n"));
    let (space, width, grid) = (
        scene.tech.space("m1", None).unwrap(),
        scene.tech.width("m1").unwrap(),
        scene.tech.grid(),
    );
    for across in [width - grid, width] {
        let gap = space - grid;
        let pad = metal("pad", (600 - gap, 2000 - across, 1000 - gap, 2400), &["c"]);
        let found = scene.proof(std::slice::from_ref(&pad), &[]);
        assert_eq!(names(&found), vec![named_lack("pad", "m1", UNHELD)]);
        // Facing extent = 2000-(2000-across). Even at the least width,
        // an absent strip is not coverage. A narrower strip records why
        // realization cannot fill it legally.
        assert_eq!(
            found[0].1,
            Lacking::Unfilled(Unfilled {
                first: "pad".into(),
                first_net: "n".into(),
                second: UNHELD.into(),
                second_net: "n".into(),
                layer: "m1".into(),
                gap,
                space,
                fill: false,
                across: (across < width).then_some(across),
                least: width,
            })
        );
        // A broad same-net rectangle covers the entire strip, including
        // both ends. Coverage of the union is sufficient at either extent.
        let cover = metal("over", (0, 0, 1400, 2400), &["c"]);
        assert!(scene.proof(&[pad], &[cover]).is_empty());
    }
}

#[test]
fn an_unfilled_gap_at_a_fill_names_each_of_its_objects_in_order() {
    let scene = Physical::new("sky130A");
    let mut fill = fixed_box("fill", "m2", "n", (0, 0, 500, 500), &["j"]);
    fill.of = vec!["p".into(), "q".into()];
    let b = fixed_box("b", "m2", "n", (600, 0, 1100, 500), &["j"]);
    let found = scene.proof(&[fill, b], &[]);
    // The gap is 600-500=100 < m2 space; its common 500 nm extent
    // exceeds the least width. No metal covers it. The fill's p and q
    // each get the same unfilled reason, marked with its fill's name.
    let expected: Vec<_> = ["p", "q"]
        .into_iter()
        .map(|owner| {
            (
                Lack {
                    first_fill: "fill".into(),
                    ..named_lack(owner, "m2", "b")
                },
                Lacking::Unfilled(Unfilled {
                    first: "fill".into(),
                    first_net: "n".into(),
                    second: "b".into(),
                    second_net: "n".into(),
                    layer: "m2".into(),
                    gap: 100,
                    space: scene.tech.space("m2", None).unwrap(),
                    fill: true,
                    across: None,
                    least: scene.tech.width("m2").unwrap(),
                }),
            )
        })
        .collect();
    assert_eq!(found, expected);
}

#[test]
fn a_gap_beside_a_fill_reports_its_objects_before_the_next_gap() {
    let scene = Physical::new("gf180mcuD");
    let width = scene.tech.width("m1").unwrap();
    let gap = scene.tech.space("m1", None).unwrap() - scene.tech.grid();
    let mut fill = metal("fill.uv", (1000, 0, 1000 + gap, 1000), &["j"]);
    fill.of = vec!["u".into(), "v".into()];
    let original = vec![
        metal("u", (0, 0, 1000, 1000), &["j"]),
        metal("v", (1000 + gap, 0, 2000 + gap, 1000), &["j"]),
        fill,
        metal("uw", (1000 - width, -gap, 1000, 0), &["j"]),
        metal("vw", (1000 + gap, -gap, 1000 + gap + width, 0), &["j"]),
        metal(
            "w",
            (1000 - width, -gap - 400, 1000 + gap + width, -gap),
            &["j"],
        ),
    ];
    let found = scene.proof(&original, &[]);
    // The u-v strip and both downward strips are filled. The remaining
    // hole faces fill.uv and w, then uw and vw; fills aren't filled again.
    assert_eq!(
        names(&found),
        vec![
            Lack {
                first_fill: "fill.uv".into(),
                ..named_lack("u", "m1", "w")
            },
            Lack {
                first_fill: "fill.uv".into(),
                ..named_lack("v", "m1", "w")
            },
            named_lack("uw", "m1", "vw"),
        ]
    );
    assert!(matches!(&found[0].1, Lacking::Unfilled(u) if u.fill && u.gap == gap));
}

#[test]
fn diagonal_gaps_and_necks_are_checked_on_the_merged_metal() {
    let scene = Physical::new("gf180mcuD");
    let (width, space) = (
        scene.tech.width("m1").unwrap(),
        scene.tech.space("m1", None).unwrap(),
    );
    // The 3-4-5 boundary passes exactly at space; one grid step below fails.
    let (x, y) = (3 * space / 5, 4 * space / 5);
    assert_eq!(x * x + y * y, space * space);
    for (dx, dy, lacking) in [
        (x, y, false),
        (x - scene.tech.grid(), y - scene.tech.grid(), true),
    ] {
        let found = scene.proof(
            &joined_pair((1000 + dx, 1000 + dy, 2000 + dx, 2000 + dy)),
            &[],
        );
        assert_eq!(
            names(&found),
            optional_lack(lacking, named_lack("u", "m1", "v"))
        );
        if lacking {
            assert!(
                matches!(&found[0].1, Lacking::Corner(c) if c.kind == CornerKind::Space && c.figure == space)
            );
        }
    }
    let (ox, oy) = (width / 2, width / 4);
    for (x, y, cover, lacking) in [
        (ox, oy, false, true),
        (ox, oy, true, false),
        (width, width, false, false),
    ] {
        let mut original = joined_pair((1000 - x, 1000 - y, 2000 - x, 2000 - y));
        if cover {
            original.push(metal(
                "cover",
                (1000 - x - width, 1000 - y, 1000 - x, 1000 + width),
                &["j"],
            ));
        }
        let found = scene.proof(&original, &[]);
        // Concave corners across the junction are sqrt(x²+y²) apart,
        // below width for (width/2,width/4), above it for (width,width).
        assert_eq!(
            names(&found),
            optional_lack(lacking, named_lack("u", "m1", "v"))
        );
        if lacking {
            assert!(
                matches!(&found[0].1, Lacking::Corner(c) if c.kind == CornerKind::Width && c.figure == width)
            );
        }
    }
    // Moving a concave corner by a small square changes the union's neck.
    // Its corners remain sqrt((ox-grid)²+(oy+grid)²) < width apart.
    let grid = scene.tech.grid();
    let x = 1000 - ox + grid;
    let y = 1000 + grid;
    let mut merged = joined_pair((1000 - ox, 1000 - oy, 2000 - ox, 2000 - oy));
    merged.push(metal("w", (x - width, y - width, x, y), &["j"]));
    let found = scene.proof(&merged, &[]);
    assert_eq!(names(&found), vec![named_lack("v", "m1", "u")]);
    assert!(matches!(&found[0].1, Lacking::Corner(c) if c.kind == CornerKind::Width));
    // A point contact has zero exterior space and zero interior width;
    // these are two distinct ordered diagnostics for the same owners.
    let found = scene.proof(&joined_pair((1000, 1000, 2000, 2000)), &[]);
    assert_eq!(names(&found), vec![named_lack("u", "m1", "v"); 2]);
    assert_eq!(
        found
            .iter()
            .map(|(_, why)| match why {
                Lacking::Corner(c) => (c.kind, c.distance, c.figure),
                _ => panic!("a corner"),
            })
            .collect::<Vec<_>>(),
        vec![(CornerKind::Space, 0, space), (CornerKind::Width, 0, width)]
    );
}

#[test]
fn a_diagonal_gap_that_the_nets_metal_covers_is_no_lack() {
    let scene = Physical::new("gf180mcuD");
    let (width, space, grid) = (
        scene.tech.width("m1").unwrap(),
        scene.tech.space("m1", None).unwrap(),
        scene.tech.grid(),
    );
    // v's lower left corner a grid step inside the 3-4-5 boundary from u's
    // upper right, (1000, 1000): sqrt(dx² + dy²) < space, a diagonal gap
    // that the merged metal leaves, so the proof lacks u and v.
    let (dx, dy) = (3 * space / 5 - grid, 4 * space / 5 - grid);
    assert!(dx * dx + dy * dy < space * space);
    let pair = joined_pair((1000 + dx, 1000 + dy, 2000 + dx, 2000 + dy));
    assert_eq!(
        names(&scene.proof(&pair, &[])),
        vec![named_lack("u", "m1", "v")]
    );
    // w, of their conductor, from m1's width inside u's corner to m1's
    // width past v's, holds both corners inside it, so the merged metal
    // has no gap between them. Where w meets u, the two concave corners,
    // (1000 - width, 1000) and (1000, 1000 - width), stand width·√2 apart,
    // as do the two where it meets v: no neck under the width. No lack,
    // whether w is routed or a fill.
    let cover = metal(
        "w",
        (
            1000 - width,
            1000 - width,
            1000 + dx + width,
            1000 + dy + width,
        ),
        &["j"],
    );
    let routed: Vec<Footprint> = pair.iter().cloned().chain([cover.clone()]).collect();
    assert_eq!(names(&scene.proof(&routed, &[])), vec![]);
    assert_eq!(names(&scene.proof(&pair, &[cover])), vec![]);
}

#[test]
fn a_native_point_contact_reports_space_and_width_against_its_holder() {
    for (pdk, layer) in [("sky130A", "m1"), ("gf180mcuD", "m5")] {
        let mut scene = Physical::new(pdk);
        scene.graph.nodes.push(pin("p", "p", NativeArea::OFF));
        scene.terminals.insert(
            "p".into(),
            Shape::new(layer, Rect::new(1100, 1100, 1300, 1300), "n"),
        );
        let native = Rect::new(1000, 1000, 2000, 2000);
        scene.base.push(Shape::new(layer, native, "n"));
        scene.objects.insert("native".into(), Object::of(native));
        let route = fixed_box("route", layer, "n", (0, 0, 1000, 1000), &["p"]);
        let found = scene.proof(&[route], &[]);
        // The union meets only at (1000,1000): exterior space and interior
        // width are both zero. Native membership avoids a separate spacing
        // lack; both corner diagnostics must name the native holder.
        let expected: Vec<_> = [
            (CornerKind::Space, scene.tech.space(layer, None).unwrap()),
            (CornerKind::Width, scene.tech.width(layer).unwrap()),
        ]
        .into_iter()
        .map(|(kind, figure)| {
            (
                named_lack("route", layer, "native"),
                Lacking::Corner(Corner {
                    first: "route".into(),
                    second: "native".into(),
                    layer: layer.into(),
                    net: "n".into(),
                    distance: 0,
                    kind,
                    figure,
                }),
            )
        })
        .collect();
        assert_eq!(found, expected, "{pdk} {layer}");
    }
}

/// Two pads on one conductor; the lower square fixes the geometric origin.
fn joined_pair(r: (i64, i64, i64, i64)) -> Vec<Footprint> {
    vec![
        metal("u", (0, 0, 1000, 1000), &["j"]),
        metal("v", r, &["j"]),
    ]
}
