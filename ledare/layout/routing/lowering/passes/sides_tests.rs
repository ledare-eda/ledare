// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The pads near other shapes and the sides that they take: a distance
//! that nothing bounds; a shape's width that the pads' sides give the
//! rules' wide metal on both sides of the 64 bits in which they take it;
//! a pad under a wire that continues a rail, which the rail holds while it
//! stays within the wire; the sides that a near pair keeps of those that
//! the differences leave it; the side that a via's pads stand on of an
//! item's shapes at the solve's point, as a decision carries it; and the
//! differences that a statement of a side holds.

#[path = "../testing/request_testing.rs"]
mod request_testing;

use std::collections::{BTreeSet, HashMap};

use super::*;

#[test]
fn a_distance_that_nothing_bounds_is_under_every_gap() {
    assert!(under(None, 0));
    assert!(under(Some(99), 100));
    assert!(!under(Some(100), 100));
}

#[test]
fn a_shapes_width_beside_a_pads_sides_past_64_bits_is_refused() {
    // A via's m1 pad, wider two cuts along x, beside another net's m1 2^63
    // nm wide and high, refused, or a nm less, taken.
    let tech = Tech::new(request_testing::descriptor("sky130A")).expect("the rules");
    let one = vec![Shape::new("m1", Rect::new(-100, -100, 100, 100), "n")];
    let wide = vec![Shape::new("m1", Rect::new(-200, -100, 200, 100), "n")];
    let mut of: Ordered<Way, Vec<Shape>> = Ordered::new();
    of.insert(Way::One, one.clone());
    of.insert(Way::X, wide);
    of.insert(Way::Y, one.clone());
    let mut ways = Ordered::new();
    ways.insert("v".to_string(), of);
    let pad = placing::at("v", "v", &one[0], BTreeSet::from(["v".to_string()]));
    let none = Ordered::new();
    let holding: Holding = (Ordered::new(), Ordered::new());
    let (spaced, clustered) = (Asked::default(), Clusters::default());
    let given = Near {
        tech: &tech,
        ways: &ways,
        spaced: &spaced,
        clustered: &clustered,
        continued: &none,
        sources: &none,
        holding: &holding,
        pieces: &Ordered::new(),
        rail_sides: &Ordered::new(),
        widths: &Default::default(),
    };
    for (size, refused) in [
        (i128::from(i64::MAX), false),
        (i128::from(i64::MAX) + 1, true),
    ] {
        let far = i64::try_from(i128::from(i64::MIN) + size).expect("an edge");
        let edge = |v: i64| Expr::new("$zero", v.into());
        let q = Footprint {
            owner: "q".into(),
            layer: "m1".into(),
            net: "o".into(),
            x0: edge(i64::MIN),
            y0: edge(i64::MIN),
            x1: edge(far),
            y1: edge(far),
            joins: BTreeSet::new(),
            of: Vec::new(),
        };
        let mut c = Constraints::new(tech.grid(), &[], metric::Native);
        let found = match near_sides(&mut c, &[pad.clone(), q], &[], &given) {
            Ok(_) => None,
            Err(Error::Layout(text)) => Some(text),
            Err(error) => panic!("not a refusal: {error:?}"),
        };
        assert_eq!(
            found,
            refused.then(|| format!(
                "v's pads near q (m1, o): {size} nm wide, past the 64 bits in which the rules \
                 take a width"
            )),
            "{size}"
        );
    }
}

#[test]
fn a_pad_under_a_wire_that_continues_a_rail_is_the_rails_while_it_stays_within_it() {
    // A via V whose cuts the solve chooses, its one cut 260 nm square on
    // m1 and two along x 780 nm wide, under a wire that continues a rail
    // and covers it, of a half width just under, at and over the larger
    // pad's reach of 390 nm: what the proof takes the rails to hold where
    // the larger way is taken, V held by its rail only where the half width
    // is at least the pad's reach. Another via covered, and a pad that a
    // rail holds, stay held whatever the way.
    let tech = Tech::new(request_testing::descriptor("gf180mcuD")).expect("the rules");
    let one = Shape::new("m1", Rect::new(-130, -130, 130, 130), "a");
    let two = Shape::new("m1", Rect::new(-390, -130, 390, 130), "a");
    let joins = BTreeSet::from(["V".to_string()]);
    let p = placing::at("V", "V", &one, joins.clone());
    let big = placing::at("V", "V", &two, joins);
    let mut of = Ordered::new();
    of.insert(Way::One, vec![one]);
    of.insert(Way::X, vec![two]);
    let mut ways = Ordered::new();
    ways.insert("V".to_string(), of);
    let mut by_layer = Ordered::new();
    by_layer.insert("m1".to_string(), vec![Of::Routed(0)]);
    for (half, expected) in [
        (389, "x: U rail m1, W rail m2"),
        (390, "x: U rail m1, V rail m1, W rail m2"),
        (391, "x: U rail m1, V rail m1, W rail m2"),
    ] {
        let mut held = Ordered::new();
        held.insert("W".to_string(), ("rail".to_string(), "m2".to_string()));
        let mut covered = Ordered::new();
        covered.insert(
            "V".to_string(),
            ("rail".to_string(), "m1".to_string(), half),
        );
        covered.insert("U".to_string(), ("rail".to_string(), "m1".to_string(), 0));
        let holding = (held, covered);
        let mut layer_cache = LayerCache::new(&tech);
        let p_layer_id = layer_cache.id(&p.layer);
        let by_layer_ids: Vec<usize> = by_layer
            .iter()
            .map(|(layer, _)| layer_cache.id(layer))
            .collect();
        let mut all_held = holding.0.clone();
        for (v, (source, layer, _)) in holding.1.iter() {
            all_held.insert(v.clone(), (source.clone(), layer.clone()));
        }
        let pad = pad_ways(
            &p,
            p_layer_id,
            &ways,
            &big,
            &by_layer,
            &by_layer_ids,
            &mut layer_cache,
            &holding,
            &all_held,
        )
        .expect("a pad")
        .expect("a larger way");
        assert_eq!(pad.same_held, half >= 390, "same_held for half={half}");
        let found: Vec<String> = pad
            .ways
            .iter()
            .map(|(way, _, h)| {
                let mut items: Vec<String> =
                    h.iter().map(|(v, (s, l))| format!("{v} {s} {l}")).collect();
                items.sort();
                let way = match way {
                    Way::X => "x",
                    Way::Y => "y",
                    Way::One => "None",
                };
                format!("{way}: {}", items.join(", "))
            })
            .collect();
        assert_eq!(found.join("; "), expected, "{half}");
    }
}

#[test]
fn a_near_pair_keeps_the_sides_that_the_differences_leave_it() {
    // `near`'s pair, v's point free: each of the four sides, which nothing
    // bounds. With v at most 100 nm right of the origin, the pad can't
    // stand right of the shape, from 150: left of it, which v's 100 bounds
    // at -100 (`$zero - v.x >= -100`), below and above it. With v at most
    // 60 nm left of it, it stands left of the shape wherever it stands, 10
    // nm past its 50: no side to choose, no pair.
    let open = |side: usize, before: &str, after: &str, units: i128, least: Option<i128>| Open {
        side,
        before: before.into(),
        after: after.into(),
        units,
        least,
    };
    let mut c = Constraints::new(5, &[], metric::Native);
    let found = opened(&mut c, near()).expect("its sides").expect("a pair");
    assert_eq!(
        found.open,
        vec![
            open(0, "v.x", "$zero", 10, None),
            open(1, "$zero", "v.x", 30, None),
            open(2, "v.y", "$zero", 10, None),
            open(3, "$zero", "v.y", 30, None),
        ]
    );
    c.add("v.x", "$zero", -100, "v at most 100", &[], "")
        .expect("a difference");
    let found = opened(&mut c, near()).expect("its sides").expect("a pair");
    assert_eq!(
        found.open,
        vec![
            open(0, "v.x", "$zero", 10, Some(-100)),
            open(2, "v.y", "$zero", 10, None),
            open(3, "$zero", "v.y", 30, None),
        ]
    );
    c.add("v.x", "$zero", 60, "v at most -60", &[], "")
        .expect("a difference");
    assert_eq!(opened(&mut c, near()), Ok(None));
}

/// A footprint of `owner` on m1 of net `net`, about the point (`x`, `y`)
/// from `x0` to `x1` and from `y0` to `y1`, its point a variable of the
/// solve's, or the origin where `x` is "$zero".
fn box_of(owner: &str, net: &str, x: &str, y: &str, edges: [i64; 4]) -> Footprint {
    let [x0, y0, x1, y1] = edges;
    Footprint {
        owner: owner.into(),
        layer: "m1".into(),
        net: net.into(),
        x0: Expr::new(x, x0.into()),
        y0: Expr::new(y, y0.into()),
        x1: Expr::new(x, x1.into()),
        y1: Expr::new(y, y1.into()),
        joins: BTreeSet::new(),
        of: Vec::new(),
    }
}

/// v's pad on m1, 100 nm square about its point (v.x, v.y).
fn pad() -> Footprint {
    box_of("v", "n", "v.x", "v.y", [-50, -50, 50, 50])
}

/// A shape of w's on m1, where it stands.
fn shape(edges: [i64; 4]) -> Footprint {
    box_of("w", "o", "$zero", "$zero", edges)
}

/// The rules of sky130A, no spacing stated and no arrays' rule; and m1's
/// least space, 140 nm, which keeps a pad from a shape under 3000 nm wide.
fn sky130a() -> (Tech, i128) {
    let tech = Tech::new(request_testing::descriptor("sky130A")).expect("the rules");
    let space = spacing::layer_space(&tech, "m1", "m1").expect("m1's space");
    (tech, i128::from(space))
}

/// A near pair of v's pad, 100 nm square about (v.x, v.y), and a shape
/// from 0 to 100 in x and y, 50 nm apart on each side: v stands left of it
/// at v.x <= -50, right of it at v.x >= 150, below at v.y <= -50 and above
/// at v.y >= 150.
fn near() -> NearPair {
    let side = |before: &str, after: &str, distance: i128| Wide {
        before: before.into(),
        after: after.into(),
        distance,
        reason: "v's pad near the shape".into(),
        names: Vec::new(),
    };
    NearPair {
        via: "v".into(),
        ways: BTreeSet::from([Way::X]),
        sides: vec![
            side("v.x", "$zero", 50),
            side("$zero", "v.x", 150),
            side("v.y", "$zero", 50),
            side("$zero", "v.y", 150),
        ],
        why: "v's pad near the shape".into(),
        layer: "m1".into(),
        other: None,
        base: None,
        open: Vec::new(),
        stated: false,
    }
}

#[test]
fn a_pairs_side_is_the_first_of_its_four_that_holds_at_the_point() {
    // `near`'s pair, as `settle` takes a choice's first option that its
    // point stands in: each side where it alone holds gives its relation,
    // in the sides' order, so that a mapping that swapped two gives
    // another; where two hold, the first, not the last; at its bound
    // exactly (v.x = 150, 50 past the shape's right edge), held; and where
    // none holds, none.
    let pair = near();
    let at = |x: i128, y: i128| HashMap::from([("$zero", 0), ("v.x", x), ("v.y", y)]);
    for (x, y, expected) in [
        (-60, 40, Some(Relation::LeftOf)),
        (160, 40, Some(Relation::RightOf)),
        (40, -60, Some(Relation::Below)),
        (40, 160, Some(Relation::Above)),
        (-50, -50, Some(Relation::LeftOf)),
        (150, 200, Some(Relation::RightOf)),
        (40, 40, None),
    ] {
        assert_eq!(side_at(&pair, &at(x, y)), expected, "({x}, {y})");
    }
}

#[test]
fn a_keys_side_is_the_first_that_holds_for_every_pad_and_every_shape() {
    // The side of a key that holds several pads or shapes, a via's cuts:
    // v's pad against two shapes of w's, at the solve's point (v.x, v.y),
    // each 140 nm (m1's space) from the pad where it stands on a side. (A
    // key of shapes drawn before the routing holds one shape, whose side is
    // the pair's; two shapes of a routed item stand closer than these.)
    let (tech, space) = sky130a();
    let (spaced, clustered) = (Asked::default(), Clusters::default());
    let spaces = Spaces {
        tech: &tech,
        spaced: &spaced,
        clustered: &clustered,
        widths: &Default::default(),
    };
    let p = pad();
    let at = |x: i128, y: i128| HashMap::from([("$zero", 0), ("v.x", x), ("v.y", y)]);
    // Shapes side by side, from 0 to 100 and from 1000 to 1100 in x, 0 to
    // 100 in y; the pad from 500 to 600 in x, its bottom at 100 + 140:
    // right of the first and left of the second, which each pair takes
    // first of its sides, and above both, exactly at the space, the one
    // side of them both. A rule of the first pair's own side gives right
    // of; one that held a side short of the space, `>` for `>=`, none.
    let apart = [shape([0, 0, 100, 100]), shape([1000, 0, 1100, 100])];
    let shapes: Vec<(&Footprint, bool)> = apart.iter().map(|q| (q, false)).collect();
    assert_eq!(
        key_relation(&[&p], &shapes, &at(550, 150 + space), &spaces).expect("a side"),
        Some(Relation::Above)
    );
    // The same pad 1 nm lower stands above neither: no side of them both.
    assert_eq!(
        key_relation(&[&p], &shapes, &at(550, 149 + space), &spaces).expect("a side"),
        None
    );
    // Shapes one above the other, from 0 to 100 and from 1000 to 1100 in
    // y; the pad between them, from 500 to 600: above the first and below
    // the second, no side of them both, though each pair has its own (a
    // rule of the first pair's side would give above).
    let stacked = [shape([0, 0, 100, 100]), shape([0, 1000, 100, 1100])];
    let shapes: Vec<(&Footprint, bool)> = stacked.iter().map(|q| (q, false)).collect();
    assert_eq!(
        key_relation(&[&p], &shapes, &at(50, 550), &spaces).expect("a side"),
        None
    );
    // The pad left of and below one shape, from 760 to 860 in x (1000 -
    // 860 = 140) and from -240 to -140 in y (0 - -140 = 140): left of, the
    // first of the four sides in their order, not below, the last that
    // holds; and not right of, as a rule that swapped left and right gives.
    let one = [shape([1000, 0, 1100, 100])];
    let shapes: Vec<(&Footprint, bool)> = one.iter().map(|q| (q, false)).collect();
    assert_eq!(
        key_relation(&[&p], &shapes, &at(810, -190), &spaces).expect("a side"),
        Some(Relation::LeftOf)
    );
}

#[test]
fn a_stated_side_holds_each_pad_apart_from_each_shape_by_the_choices_space() {
    // side('v', 'w', 'above', layer='m1') with v's pad and two shapes of
    // w's, one 100 nm square and one 4000 nm square: a difference for each
    // pad and each shape, each above, the pad's bottom (v.y - 50) at least
    // the space above the shape's top, so v.y - $zero >= 150 + space over
    // the narrow one (top 100) and 4050 + space over the wide one (top
    // 4000); the space m1's 140 from the narrow shape, and from the wide
    // one, at least 3000 nm wide both ways, the wide metal's 280, as the
    // choice of that side keeps it (`gap`), not the layer's least alone.
    // Each names the statement, which a conflict that it is among then
    // names.
    let (tech, space) = sky130a();
    let wide = i128::from(tech.wide_space("m1", 4000).expect("m1's wide space"));
    assert!(wide > space, "the wide metal keeps more than the least");
    let (spaced, clustered) = (Asked::default(), Clusters::default());
    let spaces = Spaces {
        tech: &tech,
        spaced: &spaced,
        clustered: &clustered,
        widths: &Default::default(),
    };
    let statement = statements::Sided {
        via: "v".into(),
        other: "w".into(),
        relation: Relation::Above,
        layer: "m1".into(),
        shape: None,
    };
    let p = pad();
    let narrow = shape([0, 0, 100, 100]);
    let broad = shape([0, 0, 4000, 4000]);
    let held = stated(
        statement.relation,
        &statement.to_string(),
        &[&p],
        &[(&narrow, false), (&broad, false)],
        &spaces,
    )
    .expect("its differences");
    let why = "side('v', 'w', 'above', layer='m1')";
    let above = |distance: i128| Wide {
        before: "$zero".into(),
        after: "v.y".into(),
        distance,
        reason: why.into(),
        names: vec!["v".into(), "w".into()],
    };
    assert_eq!(held, vec![above(150 + space), above(4050 + wide)]);
    // Left of the narrow shape instead: the pad's right edge (v.x + 50) the
    // space short of its left (0), $zero - v.x >= 50 + space.
    let left = statements::Sided {
        relation: Relation::LeftOf,
        ..statement
    };
    let held = stated(
        left.relation,
        &left.to_string(),
        &[&p],
        &[(&narrow, false)],
        &spaces,
    )
    .expect("its difference");
    assert_eq!(
        held,
        vec![Wide {
            before: "v.x".into(),
            after: "$zero".into(),
            distance: 50 + space,
            reason: "side('v', 'w', 'left of', layer='m1')".into(),
            names: vec!["v".into(), "w".into()],
        }]
    );
}

#[test]
fn near_sides_handles_covered_via_with_way_dependent_holding_and_distance_cache() {
    // A via V covered by a rail continuation of half-width 300 nm: Way::One
    // (reach 130) and Way::Y (reach 250 along y) stay inside the rail, while
    // Way::X (reach 390 along x) extends past it and is no longer held as one
    // conductor with a same-net wire sourced from that rail.
    let tech = Tech::new(request_testing::descriptor("gf180mcuD")).expect("the rules");
    let one = Shape::new("m1", Rect::new(-130, -130, 130, 130), "a");
    let wide_x = Shape::new("m1", Rect::new(-390, -130, 390, 130), "a");
    let tall_y = Shape::new("m1", Rect::new(-130, -250, 130, 250), "a");
    let mut of = Ordered::new();
    of.insert(Way::One, vec![one.clone()]);
    of.insert(Way::X, vec![wide_x]);
    of.insert(Way::Y, vec![tall_y]);
    let mut ways = Ordered::new();
    ways.insert("V".to_string(), of);
    let pad = placing::at("V", "V", &one, BTreeSet::from(["V".to_string()]));
    let rail_wire = placing::fixed("wire", &Shape::new("m1", Rect::new(0, 0, 200, 200), "a"));
    let mut rail_wire = rail_wire;
    rail_wire.joins.insert("r".to_string());
    let other_wire = placing::fixed("other", &Shape::new("m1", Rect::new(0, 0, 200, 200), "b"));
    let mut sources = Ordered::new();
    sources.insert("r".to_string(), "rail".to_string());
    let mut covered = Ordered::new();
    covered.insert("V".to_string(), ("rail".to_string(), "m1".to_string(), 300));
    let holding: Holding = (Ordered::new(), covered);
    let (spaced, clustered) = (Asked::default(), Clusters::default());
    let given = Near {
        tech: &tech,
        ways: &ways,
        spaced: &spaced,
        clustered: &clustered,
        continued: &Ordered::new(),
        sources: &sources,
        holding: &holding,
        pieces: &Ordered::new(),
        rail_sides: &Ordered::new(),
        widths: &Default::default(),
    };
    let mut c = Constraints::new(tech.grid(), &[], metric::Native);
    let found = near_sides(&mut c, &[pad, rail_wire, other_wire], &[], &given).expect("near sides");
    let by_other: HashMap<&str, &BTreeSet<Way>> = found
        .iter()
        .map(|n| (n.other.as_ref().expect("other").owner.as_str(), &n.ways))
        .collect();
    // Against `wire` (same net, sourced from `rail`): Way::Y stays held
    // (reach 250 <= 300) so only Way::X needs separation.
    assert_eq!(by_other.get("wire"), Some(&&BTreeSet::from([Way::X])));
    // Against `other` (different net): both Way::X and Way::Y need separation.
    assert_eq!(
        by_other.get("other"),
        Some(&&BTreeSet::from([Way::X, Way::Y]))
    );
}
