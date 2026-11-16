//! The solve's footprints and figures: a footprint's shape at
//! coordinates, a shape at a point, fixed or moving with its row and frame
//! where they aren't pinned, a segment's width on both PDKs, the solve's
//! extent, a footprint's narrowest fixed size, a distance's rounded root,
//! and how far two rectangles face each other, their common extent past 64
//! bits too.

use pdk_rust_proto::ledare::Pdk;

use super::*;

use buffa::Message;

#[test]
fn a_region_has_its_requested_size_with_an_odd_extra_nm_on_the_positive_side() {
    // Split each dimension into floor(n / 2) below the origin and the
    // remainder above it. Odd, unequal dimensions distinguish negating
    // before division (-5 // 2 = -3) from after it (-(5 // 2) = -2),
    // and distinguish truncating both ends or exchanging the axes.
    assert_eq!(
        Region::about(5, 7),
        Region {
            x0: -2,
            y0: -3,
            x1: 3,
            y1: 4
        }
    );
    assert_eq!(
        Region::about(8, 3),
        Region {
            x0: -4,
            y0: -1,
            x1: 4,
            y1: 2
        }
    );
}

fn shape(layer: &str, rect: (i64, i64, i64, i64), net: &str) -> Shape {
    Shape::new(layer, Rect::new(rect.0, rect.1, rect.2, rect.3), net)
}

fn coordinates(values: &[(&str, i64)]) -> Coordinates {
    values
        .iter()
        .map(|&(n, v)| (n.to_string(), i128::from(v)))
        .collect()
}

/// A mapping in the given order, as the reading's are (`exact::Ordered`).
fn ordered<K: Clone + Eq + std::hash::Hash, V>(entries: Vec<(K, V)>) -> Ordered<K, V> {
    let mut found = Ordered::new();
    for (k, v) in entries {
        found.insert(k, v);
    }
    found
}

fn tech(name: &str) -> tech::Tech {
    let runfiles = runfiles::Runfiles::create().expect("the test's runfiles");
    let path = std::env::var(name.to_uppercase()).expect("an rlocation path");
    let file = runfiles.rlocation(&path).expect("the descriptor");
    let bytes = std::fs::read(file).expect("read");
    tech::Tech::new(Pdk::decode_from_slice(&bytes).expect("decodes")).expect("rules")
}

#[test]
fn a_footprint_at_a_point_is_its_shape_moved_there() {
    let pad = shape("m1", (-50, -70, 50, 70), "a");
    let found = at("via", "via.p", &pad, BTreeSet::from(["w".to_string()]));
    assert_eq!(found.x0, Expr::new("via.p.x", -50));
    assert_eq!(found.y1, Expr::new("via.p.y", 70));
    assert_eq!(found.joins, BTreeSet::from(["w".to_string()]));
    let placed = found
        .shape(&coordinates(&[("via.p.x", 1000), ("via.p.y", 200)]))
        .expect("a shape");
    assert_eq!(placed, shape("m1", (950, 130, 1050, 270), "a"));
    assert_eq!(static_width(&found), 100);
}

#[test]
#[should_panic(expected = "empty rectangle")]
fn a_footprint_that_turns_inside_out_is_refused() {
    let wire = Footprint {
        x1: Expr::new("b", 0),
        ..at("w", "a", &shape("m1", (0, 0, 10, 10), ""), BTreeSet::new())
    };
    let _ = wire.shape(&coordinates(&[("a.x", 100), ("a.y", 0), ("b", 50)]));
}

#[test]
fn a_footprints_edge_past_64_bits_is_refused_first_of_left_bottom_right_top() {
    // A pad at a point whose right edge stands at 2^63 - 1 nm, and a nm
    // past; whose left edge stands at -2^63 nm, and a nm past; and one past
    // on every side, whose left edge is refused first, each in the
    // refusal's own words.
    let pad = at(
        "v",
        "p",
        &shape("m2", (-10, -10, 10, 10), "x"),
        BTreeSet::new(),
    );
    let at_point = |x: i128, y: i128| {
        let point: Coordinates = [("p.x".to_string(), x), ("p.y".to_string(), y)].into();
        pad.shape(&point).map(|s| s.rect)
    };
    let most = i128::from(i64::MAX);
    let least = i128::from(i64::MIN);
    let past = |side: &str, edge: i128| {
        Err(format!(
            "m2 (x) of v: its {side} edge at {edge} nm, past the 64 bits in which a shape holds \
             its rectangle"
        ))
    };
    assert_eq!(
        at_point(most - 10, 0),
        Ok(Rect::new(i64::MAX - 20, -10, i64::MAX, 10))
    );
    assert_eq!(at_point(most - 9, 0), past("right", most + 1));
    assert_eq!(
        at_point(least + 10, 0),
        Ok(Rect::new(i64::MIN, -10, i64::MIN + 20, 10))
    );
    assert_eq!(at_point(least + 9, 0), past("left", least - 1));
    assert_eq!(at_point(0, most - 9), past("top", most + 1));
    assert_eq!(at_point(0, least + 9), past("bottom", least - 1));
    let wide = Footprint {
        x0: Expr::new("p.x", -(1 << 64)),
        y0: Expr::new("p.y", -(1 << 64)),
        x1: Expr::new("p.x", 1 << 64),
        y1: Expr::new("p.y", 1 << 64),
        ..pad.clone()
    };
    let point: Coordinates = [("p.x".to_string(), 0), ("p.y".to_string(), 0)].into();
    assert_eq!(wide.shape(&point).map(|s| s.rect), past("left", -(1 << 64)));
}

#[test]
fn a_shape_moves_with_its_row_and_frame_where_they_arent_pinned() {
    let s = shape("m2", (100, 200, 300, 400), "n");
    let rows = ordered(vec![(s.clone(), "$row.upper".to_string())]);
    let frames = ordered(vec![(s.clone(), "$frame.left".to_string())]);
    let at = ordered(vec![
        ("$row.upper".to_string(), 150),
        ("$frame.left".to_string(), 40),
    ]);
    let found = moving(&BTreeMap::new(), "o", &s, &rows, &at, &frames);
    assert_eq!(
        (found.x0, found.y0, found.x1, found.y1),
        (
            Expr::new("$frame.left", 60),
            Expr::new("$row.upper", 50),
            Expr::new("$frame.left", 260),
            Expr::new("$row.upper", 250),
        )
    );
    // The row pinned: across the frames alone.
    let pinned = BTreeMap::from([("$row.upper".to_string(), 150)]);
    let found = moving(&pinned, "o", &s, &rows, &at, &frames);
    assert_eq!(
        (found.x0.variable.as_str(), found.y0.clone()),
        ("$frame.left", Expr::new("$zero", 200))
    );
    // Both pinned, or neither known: where it is.
    let both = BTreeMap::from([
        ("$row.upper".to_string(), 150),
        ("$frame.left".to_string(), 40),
    ]);
    assert_eq!(moving(&both, "o", &s, &rows, &at, &frames), fixed("o", &s));
    assert_eq!(
        moving(
            &BTreeMap::new(),
            "o",
            &s,
            &Ordered::new(),
            &at,
            &Ordered::new()
        ),
        fixed("o", &s)
    );
}

#[test]
fn a_segments_width_is_even_in_grid_steps() {
    for (pdk, m1, m2) in [("sky130A", 140, 140), ("gf180mcuD", 230, 280)] {
        let tech = tech(pdk);
        for (layer, width, expected) in [
            ("m1", 0, m1),
            ("m2", 0, m2),
            ("m1", 145, 150),
            ("m1", 151, 160),
            ("m2", 1, 10),
        ] {
            assert_eq!(
                wide(&tech, width, layer),
                Ok(expected),
                "{pdk} {layer} {width}"
            );
        }
    }
}

#[test]
fn the_solves_extent_is_twice_round_what_it_draws_on() {
    assert_eq!(big(&[]), 100_000);
    let shapes = [
        shape("m1", (0, 0, 100, 50), ""),
        shape("m2", (-200, 300, -100, 400), ""),
    ];
    // The box from (-200, 0) to (100, 400): 2 x (300 + 400) + 100,000.
    assert_eq!(big(&shapes), 101_400);
}

#[test]
fn a_footprints_narrowest_fixed_size_is_its_own() {
    let wire = Footprint {
        x1: Expr::new("b.x", 0),
        ..at(
            "w",
            "a",
            &shape("m1", (-70, -70, 70, 70), ""),
            BTreeSet::new(),
        )
    };
    assert_eq!(static_width(&wire), 140);
    let free = Footprint {
        y1: Expr::new("b.y", 0),
        ..wire
    };
    assert_eq!(static_width(&free), 0);
}

#[test]
fn a_footprints_shape_has_no_source() {
    // A footprint of a block's shape gives a shape of source 0 (UNKNOWN),
    // as a footprint holds none, equal to the block's all the same, as a
    // shape compares without its source.
    let block = Shape {
        source: 2,
        ..shape("m1", (0, 0, 10, 20), "a")
    };
    let placed = at("o", "p", &block, BTreeSet::new())
        .shape(&coordinates(&[("p.x", 0), ("p.y", 0)]))
        .expect("a shape");
    assert_eq!(placed.source, shapes::UNKNOWN);
    assert_eq!(placed, block);
}

#[test]
fn the_two_integer_squares_beside_a_half_root_choose_opposite_nearest_roots() {
    let r = (1_u128 << 24) - 1;
    // (r+1/2)^2 = r^2+r+1/4. The largest integer square input below
    // that threshold is r^2+r, and the first above is r^2+r+1.
    // Scaling by four makes both strict comparisons exact integers.
    let below = r * r + r;
    let above = below + 1;
    let half_squared_times_four = (2 * r + 1) * (2 * r + 1);
    assert_eq!(4 * below + 1, half_squared_times_four);
    assert_eq!(4 * above - 3, half_squared_times_four);
    assert_eq!(rounded_root(below), r);
    assert_eq!(rounded_root(above), r + 1);
}

#[test]
fn a_root_rounds_to_the_nearest_whole_nm() {
    // As the float root rounds below 2^25 nm, where no root of a whole
    // square is a half: of small squares, and on either side of each half
    // just below 2^25 nm.
    for square in 0..100_000_u128 {
        let float = (square as f64).sqrt().round() as u128;
        assert_eq!(rounded_root(square), float, "{square}");
    }
    for root in (1_u128 << 25) - 2000..1 << 25 {
        let half = root * root + root;
        assert_eq!(rounded_root(half), root);
        assert_eq!(rounded_root(half + 1), root + 1);
    }
    // Past the bound, the exact nearest, where the float's rounds up.
    assert_eq!(rounded_root(1_126_196_379_763_650), 33_558_849);
}

#[test]
fn offsets_and_extent_are_exact_past_64_bits() {
    // A shape at the left edge of 64 bits moving with its row and its frame,
    // whose offsets pass 64 bits, each edge less its row's or frame's
    // offset, -2^63 - 5 and so on; and the extent of a shape across all of
    // them, 4 (2^64 - 1) + 100,000.
    let s = Shape::new("m1", Rect::new(i64::MIN, 0, i64::MIN + 10, 10), "a");
    let rows = ordered(vec![(s.clone(), "$row.r".to_string())]);
    let frames = ordered(vec![(s.clone(), "$frame.f".to_string())]);
    let at = ordered(vec![("$row.r".to_string(), 7), ("$frame.f".to_string(), 5)]);
    let f = moving(&BTreeMap::new(), "o", &s, &rows, &at, &frames);
    assert_eq!(
        [f.x0.offset, f.y0.offset, f.x1.offset, f.y1.offset],
        [
            -9_223_372_036_854_775_813,
            -7,
            -9_223_372_036_854_775_803,
            3
        ]
    );
    let every = Shape::new("m1", Rect::new(i64::MIN, i64::MIN, i64::MAX, i64::MAX), "");
    assert_eq!(big(&[every]), 73_786_976_294_838_306_460);
}

#[test]
fn facing_rectangles_report_space_and_common_extent_on_either_axis() {
    // Along x, along y, either first, at the space and touching along each,
    // and at a corner; and two rectangles 2^62 + 500 nm long either side of
    // the origin, their common extent past 64 bits, along x and along y:
    // each as connectivity.py's `facing_gap`, of which this is a copy,
    // gives it.
    type Edges = (i64, i64, i64, i64);
    let h: i64 = (1 << 62) / 5 * 5 + 500;
    let cases: [(&str, Edges, Edges); 10] = [
        ("along x", (0, 0, 500, 500), (600, 100, 1100, 800)),
        ("along y", (0, 0, 500, 500), (100, 600, 800, 1100)),
        ("the other first", (600, 100, 1100, 800), (0, 0, 500, 500)),
        ("at the space", (0, 0, 500, 500), (640, 0, 1140, 500)),
        ("touching", (0, 0, 500, 500), (500, 0, 1000, 500)),
        ("at a corner", (0, 0, 500, 500), (600, 600, 1100, 1100)),
        (
            "at the space along y",
            (0, 0, 500, 500),
            (0, 640, 500, 1140),
        ),
        ("touching along y", (0, 0, 500, 500), (0, 500, 500, 1000)),
        ("past 64 bits along x", (0, -h, 140, h), (240, -h, 380, h)),
        ("past 64 bits along y", (-h, 0, h, 140), (-h, 240, h, 380)),
    ];
    let rect = |r: Edges| Rect::new(r.0, r.1, r.2, r.3);
    let found: Vec<(&str, String)> = cases
        .iter()
        .map(|&(name, a, b)| {
            let text = match facing_gap(&rect(a), &rect(b), 140) {
                None => "None".to_string(),
                Some(f) => format!(
                    "{} {} {} {} {} {}",
                    f.gap, f.strip.x0, f.strip.y0, f.strip.x1, f.strip.y1, f.across
                ),
            };
            (name, text)
        })
        .collect();
    let expected: Vec<(&str, String)> = [
        ("along x", "100 500 100 600 500 400"),
        ("along y", "100 100 500 500 600 400"),
        ("the other first", "100 500 100 600 500 400"),
        ("at the space", "None"),
        ("touching", "None"),
        ("at a corner", "None"),
        ("at the space along y", "None"),
        ("touching along y", "None"),
        (
            "past 64 bits along x",
            "100 140 -4611686018427388400 240 4611686018427388400 9223372036854776800",
        ),
        (
            "past 64 bits along y",
            "100 -4611686018427388400 140 4611686018427388400 240 9223372036854776800",
        ),
    ]
    .iter()
    .map(|(n, t)| (*n, t.to_string()))
    .collect();
    assert_eq!(found, expected);
}
