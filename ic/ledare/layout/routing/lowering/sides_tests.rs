//! The pads near other shapes and the sides that they take: a distance
//! that nothing bounds; a shape's width that the pads' sides give the
//! rules' wide metal on both sides of the 64 bits in which they take it;
//! and a pad under a wire that continues a rail, which the rail holds while
//! it stays within the wire.

#[path = "request_testing.rs"]
mod request_testing;

use std::collections::BTreeSet;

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
        let pad = pad_ways(&tech, &p, &ways, &big, &by_layer, &(held, covered))
            .expect("a pad")
            .expect("a larger way");
        let found: Vec<String> = pad
            .way_held
            .iter()
            .map(|(way, h)| {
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
fn a_pads_side_is_a_choice_of_a_pads_side() {
    // A pad of via v, its point free, near a fixed shape from 0 to 100 in
    // x and y, 50 nm apart on each side: no side holds wherever v stands,
    // so the solve chooses one of the four, a choice that says it chooses
    // a pad's side, which a failure at a limit counts among the pads'
    // sides (failures.rs's `OpenChoices`), and none of the frames', the
    // latch-up's or the same metal's.
    let side = |before: &str, after: &str, distance: i128, word: &str| Wide {
        before: before.into(),
        after: after.into(),
        distance,
        reason: format!("v {word} the shape"),
        names: Vec::new(),
    };
    let pair = NearPair {
        via: "v".into(),
        ways: BTreeSet::from([Way::X]),
        sides: vec![
            side("v.x", "$zero", 50, "left of"),
            side("$zero", "v.x", 150, "right of"),
            side("v.y", "$zero", 50, "below"),
            side("$zero", "v.y", 150, "above"),
        ],
        why: "v's pad near the shape".into(),
        layer: "m1".into(),
        other: None,
        base: None,
    };
    let mut c = Constraints::new(5, &[], metric::Native);
    let binaries = side_choice(&mut c, "side.0", &pair, 1_000_000).expect("its sides");
    assert_eq!(binaries.len(), 4);
    let kinds: Vec<Chooses> = c.choices.iter().map(|c| c.chooses).collect();
    assert_eq!(kinds, [Chooses::PadSide]);
}
