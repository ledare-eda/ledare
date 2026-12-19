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
    let continued = Ordered::new();
    let sources = Ordered::new();
    let holding: Holding = (Ordered::new(), Ordered::new());
    let (spaced, clustered) = (Asked::default(), Clusters::default());
    let given = Near {
        tech: &tech,
        ways: &ways,
        spaced: &spaced,
        clustered: &clustered,
        continued: &continued,
        sources: &sources,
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
        held.insert(
            "W".to_string(),
            vec![("rail".to_string(), "m2".to_string())],
        );
        let mut covered = Ordered::new();
        covered.insert(
            "V".to_string(),
            vec![("rail".to_string(), "m1".to_string(), half)],
        );
        covered.insert(
            "U".to_string(),
            vec![("rail".to_string(), "m1".to_string(), 0)],
        );
        let holding = (held, covered);
        let mut layer_cache = LayerCache::new(&tech);
        let p_layer_id = layer_cache.id(&p.layer);
        let by_layer_ids: Vec<usize> = by_layer
            .iter()
            .map(|(layer, _)| layer_cache.id(layer))
            .collect();
        let mut all_held = holding.0.clone();
        for (v, entries) in holding.1.iter() {
            let list = all_held.setdefault(v.clone(), Vec::new);
            for (source, layer, _) in entries {
                let entry = (source.clone(), layer.clone());
                if !list.contains(&entry) {
                    list.push(entry);
                }
            }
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
                let mut items: Vec<String> = h
                    .iter()
                    .flat_map(|(v, hs)| hs.iter().map(move |(s, l)| format!("{v} {s} {l}")))
                    .collect();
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
    covered.insert(
        "V".to_string(),
        vec![("rail".to_string(), "m1".to_string(), 300)],
    );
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

#[test]
fn near_sides_handles_via_covered_by_two_unequal_width_opposing_rails() {
    // A via V where a narrower left rail continuation (half-width 180) and a
    // wider right rail continuation (half-width 300) meet: Way::Y (reach 250)
    // exceeds the left rail (so it needs separation from `left_wire`) while
    // staying inside the right rail (so it stays one conductor with `right_wire`).
    // Way::X (reach 390) exceeds both rails and needs separation from both.
    let tech = Tech::new(request_testing::descriptor("gf180mcuD")).expect("the rules");
    let one = Shape::new("m1", Rect::new(-130, -130, 130, 130), "vss");
    let wide_x = Shape::new("m1", Rect::new(-390, -130, 390, 130), "vss");
    let tall_y = Shape::new("m1", Rect::new(-130, -250, 130, 250), "vss");
    let mut of = Ordered::new();
    of.insert(Way::One, vec![one.clone()]);
    of.insert(Way::X, vec![wide_x]);
    of.insert(Way::Y, vec![tall_y]);
    let mut ways = Ordered::new();
    ways.insert("V".to_string(), of);
    let pad = placing::at("V", "V", &one, BTreeSet::from(["V".to_string()]));
    let mut left_wire = placing::fixed(
        "left_w",
        &Shape::new("m1", Rect::new(0, 0, 200, 200), "vss"),
    );
    left_wire.joins.insert("r1".to_string());
    let mut right_wire = placing::fixed(
        "right_w",
        &Shape::new("m1", Rect::new(0, 0, 200, 200), "vss"),
    );
    right_wire.joins.insert("r2".to_string());
    let mut sources = Ordered::new();
    sources.insert("r1".to_string(), "rail_left".to_string());
    sources.insert("r2".to_string(), "rail_right".to_string());
    let mut covered = Ordered::new();
    covered.insert(
        "V".to_string(),
        vec![
            ("rail_left".to_string(), "m1".to_string(), 180),
            ("rail_right".to_string(), "m1".to_string(), 300),
        ],
    );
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
    let found = near_sides(&mut c, &[pad, left_wire, right_wire], &[], &given).expect("near sides");
    let by_other: HashMap<&str, &BTreeSet<Way>> = found
        .iter()
        .map(|n| (n.other.as_ref().expect("other").owner.as_str(), &n.ways))
        .collect();
    assert_eq!(
        by_other.get("left_w"),
        Some(&&BTreeSet::from([Way::X, Way::Y]))
    );
    assert_eq!(by_other.get("right_w"), Some(&&BTreeSet::from([Way::X])));
}

fn choice_pad_fp(owner: &str, layer: &str, net: &str) -> Footprint {
    Footprint {
        owner: owner.into(),
        layer: layer.into(),
        net: net.into(),
        x0: Expr::new(&format!("$pad.{owner}.{layer}.x0"), 0),
        y0: Expr::new(&format!("$pad.{owner}.{layer}.y0"), 0),
        x1: Expr::new(&format!("$pad.{owner}.{layer}.x1"), 0),
        y1: Expr::new(&format!("$pad.{owner}.{layer}.y1"), 0),
        joins: BTreeSet::from([owner.into()]),
        of: Vec::new(),
    }
}

fn make_near_pair(
    p: &Footprint,
    q: &Footprint,
    gap: i128,
    grid: i128,
    open_sides: &[usize],
    base: Option<Shape>,
) -> NearPair {
    let sides = sides_of(p, q, gap, "test");
    let open = open_sides
        .iter()
        .map(|&s| Open {
            side: s,
            before: sides[s].before.clone(),
            after: sides[s].after.clone(),
            units: -floor_div_wide(-sides[s].distance, grid),
            least: None,
        })
        .collect();
    NearPair {
        via: p.owner.clone(),
        layer: p.layer.clone(),
        ways: BTreeSet::from([Way::X]),
        sides,
        open,
        why: "test".into(),
        other: Some(q.clone()),
        base,
        stated: false,
    }
}

#[allow(clippy::too_many_arguments)]
fn make_order_bound(
    before: &str,
    after: &str,
    distance: i128,
    kept: i128,
    zero_override: bool,
    across: bool,
    first: &Footprint,
    first_faces: bool,
    second: &Footprint,
    second_faces: bool,
) -> OrderBound {
    OrderBound {
        before: before.into(),
        after: after.into(),
        distance,
        kept,
        base_kept: kept,
        zero_override,
        across,
        first_owner: first.owner.clone(),
        first_layer: first.layer.clone(),
        first_net: first.net.clone(),
        first_edges: edges_of(first),
        first_faces,
        second_owner: second.owner.clone(),
        second_layer: second.layer.clone(),
        second_net: second.net.clone(),
        second_edges: edges_of(second),
        second_faces,
    }
}

fn simple_ways(via: &str, layer: &str, net: &str, half: i64) -> Ordered<Way, Vec<Shape>> {
    let mut of = Ordered::new();
    of.insert(
        Way::One,
        vec![Shape::new(layer, Rect::new(-100, -100, 100, 100), net)],
    );
    of.insert(
        Way::X,
        vec![Shape::new(layer, Rect::new(-half, -half, half, half), net)],
    );
    let _ = via;
    of
}

#[test]
fn without_dominated_prunes_two_option_and_multi_option_dominated_pairs() {
    let tech = Tech::new(request_testing::descriptor("gf180mcuD")).expect("the rules");
    let (spaced, clustered, widths) = (
        Asked::default(),
        Clusters::default(),
        PieceWidths::default(),
    );
    let spaces = Spaces {
        tech: &tech,
        spaced: &spaced,
        clustered: &clustered,
        widths: &widths,
    };
    let grid = i128::from(tech.grid());
    let p = choice_pad_fp("v", "m1", "a");
    let u = choice_pad_fp("u", "m1", "b");
    let q_fixed = placing::fixed(
        "obs",
        &Shape::new("m1", Rect::new(500, 600, 900, 1000), "b"),
    );
    let q_pinned = Footprint {
        owner: "obs_pin".into(),
        layer: "m1".into(),
        net: "b".into(),
        x0: Expr::new("obs.x", -100),
        y0: Expr::new("$zero", 600),
        x1: Expr::new("obs.x", 100),
        y1: Expr::new("$zero", 1000),
        joins: BTreeSet::new(),
        of: Vec::new(),
    };

    let mut ways = Ordered::new();
    ways.insert("v".into(), simple_ways("v", "m1", "a", 200));
    ways.insert("u".into(), simple_ways("u", "m1", "b", 200));

    // (a) 2-option open-order choice (LeftOf + Below) covers both open sides.
    let pair_2opt = make_near_pair(&p, &q_fixed, 230, grid, &[0, 2], None);
    let choice_2opt = vec![
        vec![make_order_bound(
            &p.x1.variable,
            &q_fixed.x0.variable,
            p.x1.offset - q_fixed.x0.offset + 230,
            230,
            false,
            true,
            &p,
            true,
            &q_fixed,
            true,
        )],
        vec![make_order_bound(
            &p.y1.variable,
            &q_fixed.y0.variable,
            p.y1.offset - q_fixed.y0.offset + 250, // strictly larger clearance
            250,
            false,
            false,
            &p,
            true,
            &q_fixed,
            true,
        )],
    ];
    let kept = without_dominated(
        vec![pair_2opt],
        &[p.clone(), q_fixed.clone()],
        &[choice_2opt],
        &std::collections::BTreeMap::new(),
        &spaces,
        &ways,
    )
    .expect("pruned");
    assert!(kept.is_empty(), "2-option choice must dominate the pair");

    // (b) 3-option open-order choice (LeftOf + RightOf + Above) with a pinned
    // variable on q_pinned (`obs.x == 1000`) whose unpinned distance equals the
    // side's exact distance.
    let pinned = std::collections::BTreeMap::from([("obs.x".to_string(), 1000_i64)]);
    let pair_3opt = make_near_pair(&p, &q_pinned, 230, grid, &[0, 1, 3], None);
    let choice_3opt = vec![
        // LeftOf: $zero - $pad.v.m1.x1 >= 0 - 900 + 230 = -670 (via pinned obs.x=1000)
        vec![make_order_bound(
            &p.x1.variable,
            "$zero",
            -900 + 230,
            230,
            false,
            true,
            &p,
            true,
            &q_pinned,
            true,
        )],
        // RightOf: $pad.v.m1.x0 - obs.x >= 100 + 230
        vec![make_order_bound(
            "obs.x",
            &p.x0.variable,
            100 + 230,
            230,
            false,
            true,
            &q_pinned,
            true,
            &p,
            true,
        )],
        // Above: $pad.v.m1.y0 - $zero >= 1000 + 230
        vec![make_order_bound(
            "$zero",
            &p.y0.variable,
            1000 + 230,
            230,
            false,
            false,
            &q_pinned,
            true,
            &p,
            true,
        )],
    ];
    let kept = without_dominated(
        vec![pair_3opt],
        &[p.clone(), q_pinned],
        &[choice_3opt],
        &pinned,
        &spaces,
        &ways,
    )
    .expect("pruned");
    assert!(
        kept.is_empty(),
        "3-option choice with pinned variable must dominate"
    );

    // (c) Choice-via-to-choice-via pair (`v` near `u`) where both ends match
    // their exact choice-pad footprints.
    let pair_c2c = make_near_pair(&p, &u, 230, grid, &[0, 1], None);
    let choice_c2c = vec![
        vec![make_order_bound(
            &p.x1.variable,
            &u.x0.variable,
            230,
            230,
            false,
            true,
            &p,
            true,
            &u,
            true,
        )],
        vec![make_order_bound(
            &u.x1.variable,
            &p.x0.variable,
            230,
            230,
            false,
            true,
            &u,
            true,
            &p,
            true,
        )],
    ];
    let kept = without_dominated(
        vec![pair_c2c],
        &[p, u],
        &[choice_c2c],
        &std::collections::BTreeMap::new(),
        &spaces,
        &ways,
    )
    .expect("pruned");
    assert!(
        kept.is_empty(),
        "choice-to-choice pair with matching pad boxes must dominate"
    );
}

#[test]
fn without_dominated_keeps_partial_insufficient_and_cross_layer_pairs() {
    let tech = Tech::new(request_testing::descriptor("gf180mcuD")).expect("the rules");
    let (spaced, clustered, widths) = (
        Asked::default(),
        Clusters::default(),
        PieceWidths::default(),
    );
    let spaces = Spaces {
        tech: &tech,
        spaced: &spaced,
        clustered: &clustered,
        widths: &widths,
    };
    let grid = i128::from(tech.grid());
    assert_eq!(grid, 5);
    let p = choice_pad_fp("v", "m1", "a");
    let q = placing::fixed("obs", &Shape::new("m1", Rect::new(0, 0, 200, 200), "b"));
    let mut ways = Ordered::new();
    ways.insert("v".into(), simple_ways("v", "m1", "a", 200));
    let pinned = std::collections::BTreeMap::new();

    // (a) Partial coverage: option 0 separates LeftOf (side 0, open), option 1
    // only separates Above (side 3, NOT in pair.open).
    let pair = make_near_pair(&p, &q, 230, grid, &[0, 2], None);
    let partial = vec![
        vec![make_order_bound(
            &p.x1.variable,
            &q.x0.variable,
            230,
            230,
            false,
            true,
            &p,
            true,
            &q,
            true,
        )],
        vec![make_order_bound(
            &q.y1.variable,
            &p.y0.variable,
            200 + 230,
            230,
            false,
            false,
            &q,
            true,
            &p,
            true,
        )],
    ];
    let kept = without_dominated(
        vec![pair.clone()],
        &[p.clone(), q.clone()],
        &[partial],
        &pinned,
        &spaces,
        &ways,
    )
    .expect("kept");
    assert_eq!(kept.len(), 1, "partial option coverage must not prune");

    // (b) Subtle exact-i128-nm clearance vs 5 nm grid rounding:
    // With `m1` space = 230 nm and `q_off` at (2, 2):
    // dist_side = 0 - 2 + 230 = 228 nm -> ceil(228 / 5) = 46 grid units.
    // dist_ord  = 0 - 4 + 230 = 226 nm -> ceil(226 / 5) = 46 grid units (same
    // grid units, 2 nm short in exact nm!). Must NOT be pruned until
    // dist_ord >= 228 nm.
    let q_off = placing::fixed("obs", &Shape::new("m1", Rect::new(2, 2, 202, 202), "b"));
    let q_short = placing::fixed("obs", &Shape::new("m1", Rect::new(4, 2, 204, 202), "b"));
    let pair_nm = make_near_pair(&p, &q_off, 230, grid, &[0, 2], None);
    assert_eq!(pair_nm.sides[0].distance, 228);
    let short_nm = vec![
        vec![make_order_bound(
            &p.x1.variable,
            &q_short.x0.variable,
            226,
            230,
            false,
            true,
            &p,
            true,
            &q_short,
            true,
        )],
        vec![make_order_bound(
            &p.y1.variable,
            &q_off.y0.variable,
            228,
            230,
            false,
            false,
            &p,
            true,
            &q_off,
            true,
        )],
    ];
    let kept = without_dominated(
        vec![pair_nm.clone()],
        &[p.clone(), q_off.clone()],
        &[short_nm],
        &pinned,
        &spaces,
        &ways,
    )
    .expect("kept");
    assert_eq!(
        kept.len(),
        1,
        "2 nm shortfall with equal grid ceiling must not prune"
    );
    let exact_nm = vec![
        vec![make_order_bound(
            &p.x1.variable,
            &q_off.x0.variable,
            228,
            230,
            false,
            true,
            &p,
            true,
            &q_off,
            true,
        )],
        vec![make_order_bound(
            &p.y1.variable,
            &q_off.y0.variable,
            228,
            230,
            false,
            false,
            &p,
            true,
            &q_off,
            true,
        )],
    ];
    let kept = without_dominated(
        vec![pair_nm],
        &[p.clone(), q_off],
        &[exact_nm],
        &pinned,
        &spaces,
        &ways,
    )
    .expect("pruned");
    assert!(kept.is_empty(), "exact nm equality must prune");

    // (c) Cross-layer same-item pair: OrderBound separates on m2 while
    // NearPair is on m1 (even with identical variable names).
    let p_m2 = Footprint {
        layer: "m2".into(),
        ..p.clone()
    };
    let q_m2 = Footprint {
        layer: "m2".into(),
        ..q.clone()
    };
    let cross_layer = vec![
        vec![make_order_bound(
            &p.x1.variable,
            &q.x0.variable,
            500,
            500,
            false,
            true,
            &p_m2,
            true,
            &q_m2,
            true,
        )],
        vec![make_order_bound(
            &p.y1.variable,
            &q.y0.variable,
            500,
            500,
            false,
            false,
            &p_m2,
            true,
            &q_m2,
            true,
        )],
    ];
    let kept = without_dominated(
        vec![pair.clone()],
        &[p.clone(), q.clone()],
        &[cross_layer],
        &pinned,
        &spaces,
        &ways,
    )
    .expect("kept");
    assert_eq!(kept.len(), 1, "cross-layer bound must not prune");

    // (d) Wrong axis (`across = false` on a LeftOf x-side) must not prune.
    let wrong_axis = vec![
        vec![make_order_bound(
            &p.x1.variable,
            &q.x0.variable,
            500,
            500,
            false,
            false,
            &p,
            true,
            &q,
            true,
        )],
        vec![make_order_bound(
            &p.y1.variable,
            &q.y0.variable,
            500,
            500,
            false,
            false,
            &p,
            true,
            &q,
            true,
        )],
    ];
    let kept = without_dominated(vec![pair], &[p, q], &[wrong_axis], &pinned, &spaces, &ways)
        .expect("kept");
    assert_eq!(kept.len(), 1, "mismatched axis must not prune");
}

#[test]
fn without_dominated_guards_choice_pad_provenance_and_draw_pass_wide_space() {
    let tech = Tech::new(request_testing::descriptor("gf180mcuD")).expect("the rules");
    let (spaced, clustered, widths) = (
        Asked::default(),
        Clusters::default(),
        PieceWidths::default(),
    );
    let spaces = Spaces {
        tech: &tech,
        spaced: &spaced,
        clustered: &clustered,
        widths: &widths,
    };
    let grid = i128::from(tech.grid());
    let pinned = std::collections::BTreeMap::new();

    // (a) Choice-pad provenance guard:
    // - Non-choice `q_fixed` must NOT match an OrderBound whose `second` end
    //   is a choice pad box in `choice_boxes` (whose edges get grid-rounded in
    //   Decide vs fixed in Draw).
    // - Choice via `u` (`q_is_choice = true`) must NOT match an OrderBound
    //   referencing a non-pad footprint of `u` (different edges).
    let p = choice_pad_fp("v", "m1", "a");
    let u_pad = choice_pad_fp("u", "m1", "b");
    let u_wire = Footprint {
        owner: "u".into(),
        layer: "m1".into(),
        net: "b".into(),
        x0: Expr::new("$pad.u.m1.x0", 0),
        y0: Expr::new("$pad.u.m1.y0", 0),
        x1: Expr::new("u.wire.x1", 0), // differs from u_pad.x1
        y1: Expr::new("$pad.u.m1.y1", 0),
        joins: BTreeSet::new(),
        of: Vec::new(),
    };
    let q_non_choice = Footprint {
        owner: "obs".into(),
        layer: "m1".into(),
        net: "b".into(),
        x0: u_pad.x0.clone(),
        y0: u_pad.y0.clone(),
        x1: u_pad.x1.clone(),
        y1: u_pad.y1.clone(),
        joins: BTreeSet::new(),
        of: Vec::new(),
    };
    let mut ways = Ordered::new();
    ways.insert("v".into(), simple_ways("v", "m1", "a", 200));
    ways.insert("u".into(), simple_ways("u", "m1", "b", 200));

    let pair_non_choice = make_near_pair(&p, &q_non_choice, 230, grid, &[0], None);
    let choice_via_u_pad = vec![vec![make_order_bound(
        &p.x1.variable,
        &u_pad.x0.variable,
        230,
        230,
        false,
        true,
        &p,
        true,
        &u_pad,
        true,
    )]];
    let kept = without_dominated(
        vec![pair_non_choice],
        &[p.clone(), u_pad.clone(), q_non_choice],
        &[choice_via_u_pad],
        &pinned,
        &spaces,
        &ways,
    )
    .expect("kept");
    assert_eq!(
        kept.len(),
        1,
        "non-choice q must not match a choice-pad box in OrderBound"
    );

    let pair_choice_u = make_near_pair(&p, &u_pad, 230, grid, &[0], None);
    let choice_via_u_wire = vec![vec![make_order_bound(
        &p.x1.variable,
        &u_wire.x0.variable,
        230,
        230,
        false,
        true,
        &p,
        true,
        &u_wire,
        true,
    )]];
    let kept = without_dominated(
        vec![pair_choice_u],
        &[p, u_pad],
        &[choice_via_u_wire],
        &pinned,
        &spaces,
        &ways,
    )
    .expect("kept");
    assert_eq!(
        kept.len(),
        1,
        "choice via q must not match a non-pad footprint with different edges"
    );

    // (b) Draw-pass wide_space guard when `!p_ord.faces` on gf180mcuD m4
    // (non-Whole layer where narrow space < wide space above 10 um).
    assert_ne!(tech.wide_stubs("m4").expect("rules"), WideStubs::Whole);
    let narrow_m4 = i128::from(tech.space("m4", None).expect("m4 space"));
    let wide_m4 =
        i128::from(placing::wide_space_of(&tech, "m4", 12_000, || "m4 wide".into()).expect("wide"));
    assert!(
        wide_m4 > narrow_m4,
        "m4 must have a larger wide_space at 12 um"
    );
    let p_m4 = choice_pad_fp("v", "m4", "a");
    let q_m4 = placing::fixed("obs", &Shape::new("m4", Rect::new(0, 0, 500, 500), "b"));
    let mut ways_m4 = Ordered::new();
    // Via `v` has a 12 um wide pad option in `ways` while Decide's variable
    // footprint has narrow width 0 -> Draw could widen v's pad to 12 um.
    ways_m4.insert("v".into(), simple_ways("v", "m4", "a", 6_000));
    let pair_m4 = make_near_pair(&p_m4, &q_m4, narrow_m4, grid, &[0], None);
    let unguarded = vec![vec![make_order_bound(
        &p_m4.x1.variable,
        &q_m4.x0.variable,
        narrow_m4,
        narrow_m4,
        false,
        true,
        &p_m4,
        false, // !p_ord.faces (e.g. layerless object in open_orders)
        &q_m4,
        false,
    )]];
    let kept = without_dominated(
        vec![pair_m4.clone()],
        &[p_m4.clone(), q_m4.clone()],
        &[unguarded],
        &pinned,
        &spaces,
        &ways_m4,
    )
    .expect("kept");
    assert_eq!(
        kept.len(),
        1,
        "!p_ord.faces without wide_space margin must not prune"
    );
    let with_margin = vec![vec![make_order_bound(
        &p_m4.x1.variable,
        &q_m4.x0.variable,
        wide_m4,
        wide_m4,
        false,
        true,
        &p_m4,
        false,
        &q_m4,
        false,
    )]];
    let kept = without_dominated(
        vec![pair_m4.clone()],
        &[p_m4.clone(), q_m4.clone()],
        &[with_margin],
        &pinned,
        &spaces,
        &ways_m4,
    )
    .expect("pruned");
    assert!(
        kept.is_empty(),
        "!p_ord.faces with full wide_space margin must prune"
    );
    let facing_m4 = vec![vec![make_order_bound(
        &p_m4.x1.variable,
        &q_m4.x0.variable,
        narrow_m4,
        narrow_m4,
        false,
        true,
        &p_m4,
        true, // facing on non-Whole m4 with !zero_override and inset >= 0
        &q_m4,
        true,
    )]];
    let kept = without_dominated(
        vec![pair_m4],
        &[p_m4, q_m4],
        &[facing_m4],
        &pinned,
        &spaces,
        &ways_m4,
    )
    .expect("pruned");
    assert!(
        kept.is_empty(),
        "facing bound on non-Whole layer with no override or protrusion needs no extra margin"
    );

    // (c) `WideStubs::Whole` guard on gf180mcuD m5: another choice via `w` on
    // m5 has a 12 um pad that could merge with a non-choice routed `q` in Draw.
    assert_eq!(tech.wide_stubs("m5").expect("rules"), WideStubs::Whole);
    let narrow_m5 = i128::from(tech.space("m5", None).expect("m5 space"));
    let wide_m5 =
        i128::from(placing::wide_space_of(&tech, "m5", 12_000, || "m5 wide".into()).expect("wide"));
    assert!(wide_m5 > narrow_m5, "m5 must have a larger wide_space");
    let p_m5 = choice_pad_fp("v", "m5", "a");
    let q_m5 = placing::fixed("wire_q", &Shape::new("m5", Rect::new(0, 0, 500, 500), "b"));
    let q_m5_other_owner = Footprint {
        owner: "run_head".into(), // q_ord.owner != q.owner on Whole layer
        ..q_m5.clone()
    };
    let mut ways_m5 = Ordered::new();
    ways_m5.insert("v".into(), simple_ways("v", "m5", "a", 250));
    ways_m5.insert("w".into(), simple_ways("w", "m5", "b", 6_000));
    let pair_m5 = make_near_pair(&p_m5, &q_m5, narrow_m5, grid, &[0], None);
    let whole_short = vec![vec![make_order_bound(
        &p_m5.x1.variable,
        &q_m5.x0.variable,
        narrow_m5,
        narrow_m5,
        false,
        true,
        &p_m5,
        true,
        &q_m5_other_owner,
        true,
    )]];
    let kept = without_dominated(
        vec![pair_m5.clone()],
        &[p_m5.clone(), q_m5.clone()],
        &[whole_short],
        &pinned,
        &spaces,
        &ways_m5,
    )
    .expect("kept");
    assert_eq!(
        kept.len(),
        1,
        "WideStubs::Whole with q_ord.owner != q.owner without margin must not prune"
    );
    let whole_margin = vec![vec![make_order_bound(
        &p_m5.x1.variable,
        &q_m5.x0.variable,
        wide_m5,
        wide_m5,
        false,
        true,
        &p_m5,
        true,
        &q_m5_other_owner,
        true,
    )]];
    let kept = without_dominated(
        vec![pair_m5],
        &[p_m5, q_m5],
        &[whole_margin],
        &pinned,
        &spaces,
        &ways_m5,
    )
    .expect("pruned");
    assert!(
        kept.is_empty(),
        "WideStubs::Whole with full wide_space margin must prune"
    );
}

#[test]
fn without_dominated_guards_zero_override_and_inset_on_draw_rebuild() {
    use graph_rows::{OrderSpaces, order_differences, order_differences_with};
    use graph_rust_proto::ledare::routing::SpatialOrder;
    use graph_rust_proto::ledare::routing::spatial_order::Direction;
    use lowered_rows::Object;

    let tech = Tech::new(request_testing::descriptor("gf180mcuD")).expect("the rules");
    let grid = i128::from(tech.grid());
    let pinned = std::collections::BTreeMap::new();
    let narrow_m4 = i128::from(tech.space("m4", None).expect("m4 space"));
    let wide_m4 =
        i128::from(placing::wide_space_of(&tech, "m4", 12_000, || "m4 wide".into()).expect("wide"));
    assert!(
        wide_m4 > narrow_m4,
        "m4 wide_space at 12 um must exceed narrow space"
    );

    let p_decide = choice_pad_fp("v", "m4", "a");
    let wide_pad_shape = Shape::new("m4", Rect::new(-6_000, -6_000, 6_000, 6_000), "a");
    let p_draw = placing::at("v", "v", &wide_pad_shape, BTreeSet::new());
    let mut ways = Ordered::new();
    ways.insert("v".into(), simple_ways("v", "m4", "a", 6_000));

    let order_v_obs = SpatialOrder {
        direction: Direction::LEFT_TO_RIGHT.into(),
        items: vec!["v".into(), "obs".into()],
        ..Default::default()
    };

    let build_spaces = |obs_rect: Rect,
                        obs_space: Option<i64>|
     -> (Ordered<String, Object>, Ordered<String, String>, Asked) {
        let mut obj = Object::of(obs_rect);
        obj.layers = vec!["m4".into()];
        if let Some(s) = obs_space {
            obj.spaces.insert("m4".into(), s);
        }
        let mut objects = Ordered::new();
        objects.insert("obs".into(), obj);
        (objects, Ordered::new(), Asked::default())
    };

    // (a) Obstacle lists m4 (`first_faces == true`) with explicit own_space == 0
    // (`zero_override == true`), and actual metal `q` is inset by Decide space S.
    // Decide-pass dominance holds with equality (`dist_ord == dist_side == 0`),
    // but rebuilding the order with the selected 12 um pad STILL emits gap 0
    // (effective clearance S < W), so `without_dominated` must NOT prune.
    let obs_rect = Rect::new(0, 0, 2_000, 2_000);
    let obs_fp = placing::fixed("obs", &Shape::new("", obs_rect, ""));
    let q_inset_s_shape = Shape::new(
        "m4",
        Rect::new(i64::try_from(narrow_m4).expect("i64"), 0, 2_000, 2_000),
        "b",
    );
    let q_inset_s = placing::fixed("obs", &q_inset_s_shape);
    let (objects_zero, widened, spaced) = build_spaces(obs_rect, Some(0));
    let mut decide_extents = Ordered::new();
    decide_extents.insert("v".into(), vec![p_decide.clone()]);
    decide_extents.insert("obs".into(), vec![obs_fp.clone()]);
    let decide_spaces = OrderSpaces {
        tech: &tech,
        extents: decide_extents,
        own: Ordered::new(),
        rooms: Ordered::new(),
        objects: &objects_zero,
        default_space: i64::try_from(narrow_m4).expect("i64"),
        widened_by: &widened,
        spaced: &spaced,
        clustered: Clusters::default(),
        widths: PieceWidths::default(),
        gaps: Default::default(),
        wide: Default::default(),
    };
    let (_, bounds_zero) =
        order_differences_with(&decide_spaces, &order_v_obs, "o").expect("decide bounds");
    assert_eq!(bounds_zero.len(), 1);
    assert!(bounds_zero[0].first_faces);
    assert!(bounds_zero[0].zero_override);
    assert_eq!(bounds_zero[0].kept, 0);

    let pair_inset_s = make_near_pair(
        &p_decide,
        &q_inset_s,
        narrow_m4,
        grid,
        &[0],
        Some(q_inset_s_shape),
    );
    assert_eq!(
        bounds_zero[0].distance, pair_inset_s.sides[0].distance,
        "zero-gap order against box must equal Decide side distance for inset-S metal"
    );
    let default_clustered = Clusters::default();
    let default_widths = PieceWidths::default();
    let side_spaces = Spaces {
        tech: &tech,
        spaced: &spaced,
        clustered: &default_clustered,
        widths: &default_widths,
    };
    let kept = without_dominated(
        vec![pair_inset_s],
        std::slice::from_ref(&p_decide),
        &[vec![bounds_zero.clone()]],
        &pinned,
        &side_spaces,
        &ways,
    )
    .expect("kept");
    assert_eq!(
        kept.len(),
        1,
        "zero own_space override with inset S < W must not be pruned"
    );

    // Rebuild the order with the selected wide pad geometry in Draw and verify
    // that the rebuilt order falls short of Draw-pass `near_sides` (`wide_m4`).
    let mut draw_extents = Ordered::new();
    draw_extents.insert("v".into(), vec![p_draw.clone()]);
    draw_extents.insert("obs".into(), vec![obs_fp.clone()]);
    let draw_spaces = OrderSpaces {
        tech: &tech,
        extents: draw_extents,
        own: Ordered::new(),
        rooms: Ordered::new(),
        objects: &objects_zero,
        default_space: i64::try_from(narrow_m4).expect("i64"),
        widened_by: &widened,
        spaced: &spaced,
        clustered: Clusters::default(),
        widths: PieceWidths::default(),
        gaps: Default::default(),
        wide: Default::default(),
    };
    let draw_diffs = order_differences(&draw_spaces, &order_v_obs, "o").expect("draw diffs");
    assert_eq!(draw_diffs.len(), 1);
    let draw_gap = gap(
        &tech,
        &spaced,
        &Clusters::default(),
        &PieceWidths::default(),
        &p_draw,
        &q_inset_s,
        true,
    )
    .expect("draw gap");
    assert_eq!(draw_gap, wide_m4);
    let draw_side = sides_of(&p_draw, &q_inset_s, draw_gap, "").swap_remove(0);
    assert!(
        draw_diffs[0].distance < draw_side.distance,
        "rebuilt Draw order ({}) must fall short of Draw wide_space side ({})",
        draw_diffs[0].distance,
        draw_side.distance
    );

    // (b) When metal `q` is inset by the full Draw wide_space `W`, the zero-gap
    // order guarantees clearance `W` in Draw too, so pruning IS sound.
    let q_inset_w_shape = Shape::new(
        "m4",
        Rect::new(i64::try_from(wide_m4).expect("i64"), 0, 2_000, 2_000),
        "b",
    );
    let q_inset_w = placing::fixed("obs", &q_inset_w_shape);
    let pair_inset_w = make_near_pair(
        &p_decide,
        &q_inset_w,
        narrow_m4,
        grid,
        &[0],
        Some(q_inset_w_shape),
    );
    let kept = without_dominated(
        vec![pair_inset_w],
        std::slice::from_ref(&p_decide),
        &[vec![bounds_zero]],
        &pinned,
        &side_spaces,
        &ways,
    )
    .expect("pruned");
    assert!(
        kept.is_empty(),
        "zero own_space override with inset >= W guarantees Draw clearance and must prune"
    );
    let draw_side_w = sides_of(&p_draw, &q_inset_w, wide_m4, "").swap_remove(0);
    assert!(
        draw_diffs[0].distance >= draw_side_w.distance,
        "rebuilt Draw order ({}) must cover Draw wide_space side ({}) when inset >= W",
        draw_diffs[0].distance,
        draw_side_w.distance
    );

    // (c) Non-zero own_space (`zero_override == false`, `first_faces == true`),
    // where metal `q` protrudes 100 nm left of the object box (`base_offset_ord
    // < base_offset_side`): Decide passes with `own_space = narrow_m4 + 100`
    // (effective clearance `narrow_m4`), but in Draw the rebuilt order still
    // falls short of `wide_m4`, so pruning must NOT happen until `own_space >=
    // wide_m4 + 100`.
    let protrude_box = Rect::new(100, 0, 2_000, 2_000);
    let protrude_fp = placing::fixed("obs", &Shape::new("", protrude_box, ""));
    let q_protrude_shape = Shape::new("m4", Rect::new(0, 0, 2_000, 2_000), "b");
    let q_protrude = placing::fixed("obs", &q_protrude_shape);
    let pair_protrude = make_near_pair(
        &p_decide,
        &q_protrude,
        narrow_m4,
        grid,
        &[0],
        Some(q_protrude_shape),
    );
    for (own_val, expect_pruned) in [
        (i64::try_from(narrow_m4 + 100).expect("i64"), false),
        (i64::try_from(wide_m4 + 100).expect("i64"), true),
    ] {
        let (objects_p, widened_p, spaced_p) = build_spaces(protrude_box, Some(own_val));
        let mut ext_d = Ordered::new();
        ext_d.insert("v".into(), vec![p_decide.clone()]);
        ext_d.insert("obs".into(), vec![protrude_fp.clone()]);
        let sp_decide = OrderSpaces {
            tech: &tech,
            extents: ext_d,
            own: Ordered::new(),
            rooms: Ordered::new(),
            objects: &objects_p,
            default_space: i64::try_from(narrow_m4).expect("i64"),
            widened_by: &widened_p,
            spaced: &spaced_p,
            clustered: Clusters::default(),
            widths: PieceWidths::default(),
            gaps: Default::default(),
            wide: Default::default(),
        };
        let (_, b_p) = order_differences_with(&sp_decide, &order_v_obs, "o").expect("bounds");
        assert!(b_p[0].first_faces && !b_p[0].zero_override);
        let kept = without_dominated(
            vec![pair_protrude.clone()],
            std::slice::from_ref(&p_decide),
            &[vec![b_p]],
            &pinned,
            &side_spaces,
            &ways,
        )
        .expect("result");
        assert_eq!(
            kept.is_empty(),
            expect_pruned,
            "protruding metal own_space={own_val}"
        );

        let mut ext_draw = Ordered::new();
        ext_draw.insert("v".into(), vec![p_draw.clone()]);
        ext_draw.insert("obs".into(), vec![protrude_fp.clone()]);
        let sp_draw = OrderSpaces {
            tech: &tech,
            extents: ext_draw,
            own: Ordered::new(),
            rooms: Ordered::new(),
            objects: &objects_p,
            default_space: i64::try_from(narrow_m4).expect("i64"),
            widened_by: &widened_p,
            spaced: &spaced_p,
            clustered: Clusters::default(),
            widths: PieceWidths::default(),
            gaps: Default::default(),
            wide: Default::default(),
        };
        let rebuilt = order_differences(&sp_draw, &order_v_obs, "o").expect("draw diffs");
        let draw_side_p = sides_of(&p_draw, &q_protrude, wide_m4, "").swap_remove(0);
        assert_eq!(
            rebuilt[0].distance >= draw_side_p.distance,
            expect_pruned,
            "rebuilt Draw clearance must match pruning decision for own_space={own_val}"
        );
    }
}

#[test]
fn without_dominated_handles_cut_cluster_untight_vs_tight_spacing() {
    use graph_rows::{OrderSpaces, order_differences, order_differences_with};
    use graph_rust_proto::ledare::routing::SpatialOrder;
    use graph_rust_proto::ledare::routing::spatial_order::Direction;
    use results::{Before, CutChoice};

    let tech = Tech::new(request_testing::descriptor("gf180mcuD")).expect("the rules");
    let grid = i128::from(tech.grid());
    let pinned = std::collections::BTreeMap::new();
    let space: i64 = 260;
    let past: i128 = 500;

    let p_decide = choice_pad_fp("v", "via1", "a");
    let cut_draw_shape = Shape::new("via1", Rect::new(-130, -130, 130, 130), "a");
    let p_draw = placing::at("v", "v", &cut_draw_shape, BTreeSet::new());
    let q_routed = placing::fixed("u", &Shape::new("via1", Rect::new(0, 0, 260, 260), "b"));
    let q_base_shape = Shape::new("via1", Rect::new(0, 0, 260, 260), "b");
    let q_base = placing::fixed("cell_a", &q_base_shape);
    let mut ways = Ordered::new();
    ways.insert("v".into(), simple_ways("v", "via1", "a", 300));

    let objects = Ordered::new();
    let widened = Ordered::new();
    let spaced = Asked::default();
    let mut gaps = Ordered::new();
    gaps.insert("via1".into(), (space, past));

    let order_vu = SpatialOrder {
        direction: Direction::LEFT_TO_RIGHT.into(),
        items: vec!["v".into(), "u".into()],
        layers: vec!["via1".into()],
        ..Default::default()
    };

    // (a) Routed cut pair `(v, u)` in `Clusters::pairs`:
    // - Untight in Decide: `near_sides` treats `v` as tight (`past = 500`),
    //   while `order_differences_with` uses `&no_tight` (`space = 260`), so
    //   `without_dominated` must NOT prune.
    // - Already tight in Decide: both emit `past = 500`, so `without_dominated`
    //   prunes and Draw-pass `Clusters::held` preserves `past = 500`.
    let mut pairs = BTreeSet::new();
    pairs.insert(("via1".into(), BTreeSet::from(["v".into(), "u".into()])));
    let untight = Clusters {
        pairs: pairs.clone(),
        gaps: gaps.clone(),
        tight: BTreeSet::new(),
        before: Ordered::new(),
    };
    let tight = Clusters {
        pairs,
        gaps: gaps.clone(),
        tight: BTreeSet::from([("v".into(), "via1".into())]),
        before: Ordered::new(),
    };

    let draw_choice = CutChoice {
        name: "v".into(),
        members: vec![("v".into(), BTreeSet::from(["via1".into()]))],
        options: vec![vec![("via1".into(), Way::X)]],
        axis: None,
        line: None,
        left_out: BTreeSet::new(),
        free: "v".into(),
    };

    for (clusters, expect_pruned) in [(untight, false), (tight, true)] {
        let side_gap = gap(
            &tech,
            &spaced,
            &clusters,
            &PieceWidths::default(),
            &p_decide,
            &q_routed,
            false,
        )
        .expect("side gap");
        assert_eq!(side_gap, past, "near_sides always uses tight past gap");
        let pair = make_near_pair(&p_decide, &q_routed, side_gap, grid, &[0], None);

        let mut ext = Ordered::new();
        ext.insert("v".into(), vec![p_decide.clone()]);
        ext.insert("u".into(), vec![q_routed.clone()]);
        let sp = OrderSpaces {
            tech: &tech,
            extents: ext,
            own: Ordered::new(),
            rooms: Ordered::new(),
            objects: &objects,
            default_space: space,
            widened_by: &widened,
            spaced: &spaced,
            clustered: clusters.clone(),
            widths: PieceWidths::default(),
            gaps: Default::default(),
            wide: Default::default(),
        };
        let (_, b) = order_differences_with(&sp, &order_vu, "o").expect("bounds");
        assert_eq!(
            b[0].kept,
            if expect_pruned {
                past
            } else {
                i128::from(space)
            }
        );
        let side_widths = PieceWidths::default();
        let side_spaces = Spaces {
            tech: &tech,
            spaced: &spaced,
            clustered: &clusters,
            widths: &side_widths,
        };
        let kept = without_dominated(
            vec![pair],
            &[p_decide.clone(), q_routed.clone()],
            &[vec![b]],
            &pinned,
            &side_spaces,
            &ways,
        )
        .expect("result");
        assert_eq!(kept.is_empty(), expect_pruned);

        // Verify Draw-pass transition via `Clusters::held`: once `v` picks
        // `Way::X`, `clusters_draw` marks `(v, via1)` tight and emits `past`.
        let clusters_draw = clusters.held(std::slice::from_ref(&draw_choice));
        let mut ext_draw = Ordered::new();
        ext_draw.insert("v".into(), vec![p_draw.clone()]);
        ext_draw.insert("u".into(), vec![q_routed.clone()]);
        let sp_draw = OrderSpaces {
            tech: &tech,
            extents: ext_draw,
            own: Ordered::new(),
            rooms: Ordered::new(),
            objects: &objects,
            default_space: space,
            widened_by: &widened,
            spaced: &spaced,
            clustered: clusters_draw,
            widths: PieceWidths::default(),
            gaps: Default::default(),
            wide: Default::default(),
        };
        let rebuilt = order_differences(&sp_draw, &order_vu, "o").expect("draw diffs");
        let draw_side = sides_of(&p_draw, &q_routed, past, "").swap_remove(0);
        assert_eq!(rebuilt[0].distance, draw_side.distance);
    }

    // (b) Cut drawn before routing (`Clusters::before`): untight & uncrowded
    // emits `space` (not pruned); crowded emits `past` (pruned).
    let order_v_base = SpatialOrder {
        direction: Direction::LEFT_TO_RIGHT.into(),
        items: vec!["v".into(), "cell_a".into()],
        layers: vec!["via1".into()],
        ..Default::default()
    };
    for (crowded, expect_pruned) in [(false, false), (true, true)] {
        let mut before = Ordered::new();
        before.insert(
            ("v".into(), "via1".into()),
            Before {
                holders: BTreeSet::from(["cell_a".into()]),
                crowded,
            },
        );
        let clusters = Clusters {
            pairs: BTreeSet::new(),
            gaps: gaps.clone(),
            tight: BTreeSet::new(),
            before,
        };
        let side_gap = gap(
            &tech,
            &spaced,
            &clusters,
            &PieceWidths::default(),
            &p_decide,
            &q_base,
            true,
        )
        .expect("before side gap");
        assert_eq!(side_gap, past);
        let pair = make_near_pair(
            &p_decide,
            &q_base,
            side_gap,
            grid,
            &[0],
            Some(q_base_shape.clone()),
        );
        let mut ext = Ordered::new();
        ext.insert("v".into(), vec![p_decide.clone()]);
        ext.insert("cell_a".into(), vec![q_base.clone()]);
        let sp = OrderSpaces {
            tech: &tech,
            extents: ext,
            own: Ordered::new(),
            rooms: Ordered::new(),
            objects: &objects,
            default_space: space,
            widened_by: &widened,
            spaced: &spaced,
            clustered: clusters.clone(),
            widths: PieceWidths::default(),
            gaps: Default::default(),
            wide: Default::default(),
        };
        let (_, b) = order_differences_with(&sp, &order_v_base, "o").expect("bounds");
        assert_eq!(
            b[0].kept,
            if expect_pruned {
                past
            } else {
                i128::from(space)
            }
        );
        let side_widths = PieceWidths::default();
        let side_spaces = Spaces {
            tech: &tech,
            spaced: &spaced,
            clustered: &clusters,
            widths: &side_widths,
        };
        let kept = without_dominated(
            vec![pair],
            std::slice::from_ref(&p_decide),
            &[vec![b]],
            &pinned,
            &side_spaces,
            &ways,
        )
        .expect("result");
        assert_eq!(kept.is_empty(), expect_pruned);
    }
}

#[test]
fn without_dominated_guards_shrinking_decide_wide_space_on_draw_rebuild() {
    use graph_rows::{OrderSpaces, order_differences, order_differences_with};
    use graph_rust_proto::ledare::routing::SpatialOrder;
    use graph_rust_proto::ledare::routing::spatial_order::Direction;
    use lowered_rows::Object;

    let tech = Tech::new(request_testing::descriptor("gf180mcuD")).expect("the rules");
    let grid = i128::from(tech.grid());
    let pinned = std::collections::BTreeMap::new();
    let narrow_m4 = i128::from(tech.space("m4", None).expect("m4 space"));
    let wide_m4 =
        i128::from(placing::wide_space_of(&tech, "m4", 12_000, || "m4 wide".into()).expect("wide"));
    assert!(
        wide_m4 > narrow_m4,
        "gf180mcuD m4 wide_space at 12 um must exceed narrow space"
    );

    // Stacked via pad on m4 with a fixed 12 um horizontal span (from one cut
    // layer) and a variable sub-1 um vertical span (from the other cut layer's
    // choice): in Decide `static_width` sees only the fixed 12 um x-span
    // (giving `wide_m4`), while in Draw both spans are fixed and `static_width`
    // drops to 800 nm (giving `narrow_m4`).
    let p_decide = Footprint {
        owner: "v".into(),
        layer: "m4".into(),
        net: "a".into(),
        x0: Expr::new("v.x", -6_000),
        y0: Expr::new("$pad.v.m4.y0", 0),
        x1: Expr::new("v.x", 6_000),
        y1: Expr::new("$pad.v.m4.y1", 0),
        joins: BTreeSet::new(),
        of: Vec::new(),
    };
    assert_eq!(placing::static_width(&p_decide), 12_000);
    let draw_pad_shape = Shape::new("m4", Rect::new(-6_000, -400, 6_000, 400), "a");
    let p_draw = placing::at("v", "v", &draw_pad_shape, BTreeSet::new());
    assert_eq!(placing::static_width(&p_draw), 800);

    let mut via_ways = Ordered::new();
    via_ways.insert(
        Way::One,
        vec![Shape::new("m4", Rect::new(-6_000, -200, 6_000, 200), "a")],
    );
    via_ways.insert(Way::Y, vec![draw_pad_shape]);
    let mut ways = Ordered::new();
    ways.insert("v".into(), via_ways);

    let spaced = Asked::default();
    let clustered = Clusters::default();
    let widths = PieceWidths::default();
    let side_spaces = Spaces {
        tech: &tech,
        spaced: &spaced,
        clustered: &clustered,
        widths: &widths,
    };
    let widened = Ordered::new();

    // (a) Object box coincides with a 12 um wide m4 base shape and has no
    // spacing override (`obs.layers = ["m4"]`). In Decide `p_decide`'s
    // 12 um `static_width` lifts `kept` to `wide_m4`, matching Decide's side
    // distance. In Draw `p_draw` is narrow (800 nm), so the rebuilt order
    // against `obs` shrinks to `narrow_m4` while `q_wide` still requires
    // `wide_m4` -> `without_dominated` must NOT prune.
    let wide_rect = Rect::new(0, 0, 12_000, 12_000);
    let obs_fp = placing::fixed("obs", &Shape::new("", wide_rect, ""));
    let q_wide_shape = Shape::new("m4", wide_rect, "b");
    let q_wide = placing::fixed("obs", &q_wide_shape);

    let mut obs_no_override = Object::of(wide_rect);
    obs_no_override.layers = vec!["m4".into()];
    let mut objects_plain = Ordered::new();
    objects_plain.insert("obs".into(), obs_no_override);

    let order_v_below_obs = SpatialOrder {
        direction: Direction::BOTTOM_TO_TOP.into(),
        items: vec!["v".into(), "obs".into()],
        ..Default::default()
    };

    let mut decide_ext = Ordered::new();
    decide_ext.insert("v".into(), vec![p_decide.clone()]);
    decide_ext.insert("obs".into(), vec![obs_fp.clone()]);
    let decide_sp = OrderSpaces {
        tech: &tech,
        extents: decide_ext,
        own: Ordered::new(),
        rooms: Ordered::new(),
        objects: &objects_plain,
        default_space: i64::try_from(narrow_m4).expect("i64"),
        widened_by: &widened,
        spaced: &spaced,
        clustered: Clusters::default(),
        widths: PieceWidths::default(),
        gaps: Default::default(),
        wide: Default::default(),
    };
    let (_, bounds_shrink) =
        order_differences_with(&decide_sp, &order_v_below_obs, "o").expect("decide bounds");
    assert_eq!(bounds_shrink.len(), 1);
    assert!(bounds_shrink[0].first_faces && !bounds_shrink[0].second_faces);
    assert!(!bounds_shrink[0].zero_override);
    assert_eq!(bounds_shrink[0].kept, wide_m4);
    assert_eq!(bounds_shrink[0].base_kept, narrow_m4);

    let pair_wide = make_near_pair(
        &p_decide,
        &q_wide,
        wide_m4,
        grid,
        &[2],
        Some(q_wide_shape.clone()),
    );
    assert_eq!(
        bounds_shrink[0].distance, pair_wide.sides[2].distance,
        "Decide order distance matches Decide side distance via shrinking static_width"
    );
    let kept = without_dominated(
        vec![pair_wide.clone()],
        std::slice::from_ref(&p_decide),
        &[vec![bounds_shrink.clone()]],
        &pinned,
        &side_spaces,
        &ways,
    )
    .expect("kept");
    assert_eq!(
        kept.len(),
        1,
        "shrinking Decide wide_space against object holding wide shape must not prune"
    );

    // Rebuild the order with the resolved narrow pad in Draw and confirm the
    // rebuilt order shrinks to `narrow_m4` < Draw-pass `near_sides` (`wide_m4`).
    let mut draw_ext = Ordered::new();
    draw_ext.insert("v".into(), vec![p_draw.clone()]);
    draw_ext.insert("obs".into(), vec![obs_fp.clone()]);
    let draw_sp = OrderSpaces {
        tech: &tech,
        extents: draw_ext,
        own: Ordered::new(),
        rooms: Ordered::new(),
        objects: &objects_plain,
        default_space: i64::try_from(narrow_m4).expect("i64"),
        widened_by: &widened,
        spaced: &spaced,
        clustered: Clusters::default(),
        widths: PieceWidths::default(),
        gaps: Default::default(),
        wide: Default::default(),
    };
    let draw_diffs = order_differences(&draw_sp, &order_v_below_obs, "o").expect("draw diffs");
    let draw_gap = gap(&tech, &spaced, &clustered, &widths, &p_draw, &q_wide, true).expect("gap");
    assert_eq!(draw_gap, wide_m4);
    let draw_side = sides_of(&p_draw, &q_wide, draw_gap, "").swap_remove(2);
    assert!(
        draw_diffs[0].distance < draw_side.distance,
        "rebuilt Draw order ({}) shrank below Draw wide_space side ({})",
        draw_diffs[0].distance,
        draw_side.distance
    );

    // (b) When `obs` carries its own spacing `>= wide_m4`, `base_kept` is
    // Draw-stable at `wide_m4`, so pruning IS sound and Draw holds `wide_m4`.
    let mut obs_with_space = Object::of(wide_rect);
    obs_with_space.layers = vec!["m4".into()];
    obs_with_space
        .spaces
        .insert("m4".into(), i64::try_from(wide_m4).expect("i64"));
    let mut objects_stable = Ordered::new();
    objects_stable.insert("obs".into(), obs_with_space);
    let mut decide_ext_s = Ordered::new();
    decide_ext_s.insert("v".into(), vec![p_decide.clone()]);
    decide_ext_s.insert("obs".into(), vec![obs_fp.clone()]);
    let decide_sp_s = OrderSpaces {
        tech: &tech,
        extents: decide_ext_s,
        own: Ordered::new(),
        rooms: Ordered::new(),
        objects: &objects_stable,
        default_space: i64::try_from(narrow_m4).expect("i64"),
        widened_by: &widened,
        spaced: &spaced,
        clustered: Clusters::default(),
        widths: PieceWidths::default(),
        gaps: Default::default(),
        wide: Default::default(),
    };
    let (_, bounds_stable) =
        order_differences_with(&decide_sp_s, &order_v_below_obs, "o").expect("stable bounds");
    assert_eq!(bounds_stable[0].base_kept, wide_m4);
    let kept = without_dominated(
        vec![pair_wide],
        std::slice::from_ref(&p_decide),
        &[vec![bounds_stable]],
        &pinned,
        &side_spaces,
        &ways,
    )
    .expect("pruned");
    assert!(
        kept.is_empty(),
        "Draw-stable own_space == wide_m4 guarantees Draw clearance and must prune"
    );

    // (c) When the base shape inside `obs` is narrow, both Draw order and Draw
    // `near_sides` drop to `narrow_m4`, so pruning IS sound.
    let q_narrow_shape = Shape::new("m4", Rect::new(0, 0, 500, 500), "b");
    let q_narrow = placing::fixed("obs", &q_narrow_shape);
    let pair_narrow = make_near_pair(
        &p_decide,
        &q_narrow,
        wide_m4, // Decide gap uses p_decide's 12 um static_width
        grid,
        &[2],
        Some(q_narrow_shape),
    );
    let kept = without_dominated(
        vec![pair_narrow],
        std::slice::from_ref(&p_decide),
        &[vec![bounds_shrink]],
        &pinned,
        &side_spaces,
        &ways,
    )
    .expect("pruned");
    assert!(
        kept.is_empty(),
        "narrow base shape requires only narrow_m4 in Draw and must prune"
    );
    let draw_side_narrow = sides_of(&p_draw, &q_narrow, narrow_m4, "").swap_remove(2);
    assert_eq!(draw_diffs[0].distance, draw_side_narrow.distance);

    // (d) When `q_ord` IS the wide routed shape itself (`q_ord.faces == true`,
    // matching owner/layer/edges), Draw's rebuilt order preserves `wide_m4` via
    // `q_wide` even after `p_draw` shrinks, so pruning IS sound.
    let q_routed_wide = placing::fixed("wire_wide", &q_wide_shape);
    let order_v_wire = SpatialOrder {
        direction: Direction::BOTTOM_TO_TOP.into(),
        items: vec!["v".into(), "wire_wide".into()],
        layers: vec!["m4".into()],
        ..Default::default()
    };
    let empty_objects = Ordered::new();
    let mut ext_routed = Ordered::new();
    ext_routed.insert("v".into(), vec![p_decide.clone()]);
    ext_routed.insert("wire_wide".into(), vec![q_routed_wide.clone()]);
    let sp_routed = OrderSpaces {
        tech: &tech,
        extents: ext_routed,
        own: Ordered::new(),
        rooms: Ordered::new(),
        objects: &empty_objects,
        default_space: i64::try_from(narrow_m4).expect("i64"),
        widened_by: &widened,
        spaced: &spaced,
        clustered: Clusters::default(),
        widths: PieceWidths::default(),
        gaps: Default::default(),
        wide: Default::default(),
    };
    let (_, bounds_routed) =
        order_differences_with(&sp_routed, &order_v_wire, "o").expect("routed bounds");
    assert_eq!(bounds_routed[0].kept, wide_m4);
    assert_eq!(bounds_routed[0].base_kept, narrow_m4);
    assert!(bounds_routed[0].second_faces);
    let pair_routed = make_near_pair(&p_decide, &q_routed_wide, wide_m4, grid, &[2], None);
    let kept = without_dominated(
        vec![pair_routed],
        &[p_decide, q_routed_wide.clone()],
        &[vec![bounds_routed]],
        &pinned,
        &side_spaces,
        &ways,
    )
    .expect("pruned");
    assert!(
        kept.is_empty(),
        "facing wide routed shape preserves wide_m4 in Draw and must prune"
    );
    let mut ext_routed_draw = Ordered::new();
    ext_routed_draw.insert("v".into(), vec![p_draw.clone()]);
    ext_routed_draw.insert("wire_wide".into(), vec![q_routed_wide.clone()]);
    let sp_routed_draw = OrderSpaces {
        tech: &tech,
        extents: ext_routed_draw,
        own: Ordered::new(),
        rooms: Ordered::new(),
        objects: &empty_objects,
        default_space: i64::try_from(narrow_m4).expect("i64"),
        widened_by: &widened,
        spaced: &spaced,
        clustered: Clusters::default(),
        widths: PieceWidths::default(),
        gaps: Default::default(),
        wide: Default::default(),
    };
    let rebuilt_routed = order_differences(&sp_routed_draw, &order_v_wire, "o").expect("draw");
    let draw_side_routed = sides_of(&p_draw, &q_routed_wide, wide_m4, "").swap_remove(2);
    assert_eq!(rebuilt_routed[0].distance, draw_side_routed.distance);
}
