// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! What the spacing's callers' tests, which reach the
//! spacing through spacing.py, don't: the rules that `layer_space` reads
//! both ways, the order of the capacitors' spaces and of the plates'
//! problems with their words, and the clearance's lengths, on sky130A's
//! descriptor and changes of it.

use buffa::Message;
use pdk_rust_proto::ledare::{Pdk, Rule};

use super::*;

/// A PDK's descriptor, which the build compiled, by its name.
fn descriptor(name: &str) -> Pdk {
    let runfiles = runfiles::Runfiles::create().expect("the test's runfiles");
    let path = std::env::var(name.to_uppercase()).expect("the descriptor's rlocation path");
    let file = runfiles
        .rlocation(&path)
        .unwrap_or_else(|| panic!("{path} is not in the runfiles"));
    let bytes = std::fs::read(file).expect("the descriptor's bytes");
    Pdk::decode_from_slice(&bytes).expect("the descriptor decodes")
}

fn sky130(change: impl FnOnce(&mut Pdk)) -> Tech {
    let mut pdk = descriptor("sky130A");
    change(&mut pdk);
    Tech::new(pdk).expect("it has layout rules")
}

fn gf180(change: impl FnOnce(&mut Pdk)) -> Tech {
    let mut pdk = descriptor("gf180mcuD");
    change(&mut pdk);
    Tech::new(pdk).expect("it has layout rules")
}

fn shape<'a>(layer: &'a str, x0: i64, y0: i64, x1: i64, y1: i64, net: &'a str) -> Shape<'a> {
    Shape {
        layer,
        rect: Rect::new(x0, y0, x1, y1),
        net,
    }
}

#[test]
fn a_layer_space_is_the_most_that_a_rule_gives_either_way() {
    let tech = sky130(|pdk| {
        for (layer, other, space) in [("m1", "m2", 7), ("m2", "m1", 9)] {
            pdk.layout.get_or_insert_default().rules.push(Rule {
                layer: layer.to_string(),
                other: other.to_string(),
                space_nm: Some(space),
                ..Default::default()
            });
        }
    });
    assert_eq!(layer_space(&tech, "m1", "m2"), Ok(9));
    assert_eq!(layer_space(&tech, "m2", "m1"), Ok(9));
    assert_eq!(layer_space(&tech, "poly", "diff"), Ok(75));
    // No rule, or a rule without a space (an enclosure's), is no space.
    assert_eq!(layer_space(&tech, "m1", "poly"), Ok(0));
    assert_eq!(layer_space(&tech, "poly", "contact"), Ok(0));
    assert_eq!(layer_space(&tech, "nowhere", "m1"), Ok(0));
    // A layer's own space: a cut's, or a layer's least, whatever it is.
    assert_eq!(layer_space(&tech, "m1", "m1"), Ok(140));
    let mcon = tech.cut("mcon").expect("a cut").space_nm;
    assert_eq!(layer_space(&tech, "mcon", "mcon"), Ok(mcon));
    assert_eq!(
        layer_space(&tech, "nowhere", "nowhere"),
        Err(Error::Rules("sky130A has no layer 'nowhere'".to_string()))
    );
}

#[test]
fn the_capacitors_spaces_keep_the_order_in_which_their_rules_find_them() {
    // A second capacitor whose plate covers the first bottom plate, which
    // the first rule finds after the second bottom plate.
    let tech = sky130(|pdk| {
        let mut other = pdk.layout.capacitors[0].clone();
        other.plate = "m4".to_string();
        other.space_nm = 5000;
        pdk.layout.get_or_insert_default().capacitors.push(other);
    });
    let shapes = [
        shape("m3", 0, 0, 100, 100, "a"),
        shape("m4", 50, 50, 60, 60, "a"),
        shape("m3", 1000, 0, 1100, 100, "b"),
        shape("capm", 1050, 50, 1060, 60, "b"),
        shape("m3", 2000, 0, 2100, 100, "c"),
    ];
    assert_eq!(capacitor_spaces(&tech, &shapes), [(2, 1200), (0, 5000)]);
    // A shape that both find keeps the most.
    let both = [
        shape("m3", 0, 0, 100, 100, "a"),
        shape("capm", 10, 10, 20, 20, "a"),
        shape("m4", 10, 10, 20, 20, "a"),
    ];
    assert_eq!(capacitor_spaces(&tech, &both), [(0, 5000)]);
    assert_eq!(capacitor_spaces(&tech, &shapes[..1]), []);
}

#[test]
fn plate_checks_report_straddling_shapes_and_keep_problem_order() {
    let tech = sky130(|_| {});
    let shapes = [
        shape("capm", 0, 0, 10_000, 10_000, "top"),
        shape("m2", -1500, 2000, 500, 2345, "wire"),
        shape("m2", -1000, -1000, 11_000, 11_000, "around"),
        shape("m1", 20_000, 0, 21_000, 1000, "away"),
        shape("m1", 9500, 6000, 11_500, 6345, "top"),
    ];
    // SKY130 capm.10's no-straddle rule projects capm onto nwell, diff, tap,
    // poly, li, m1, m2, in that descriptor order. The wire intersects the
    // plate on [0,500] x [2000,2345] without containing [0,10000]^2;
    // around contains it, and away is disjoint. The later m1 shape
    // intersects x=[9500,10000] without enclosing the plate: its matching
    // net top grants no exemption. m1 precedes m2 in no_straddle, so that
    // later shape reports first. Divide nm edges by 1000 for um text.
    // Treating any overlap as a violation would also report around;
    // iterating shapes before projected layers would report wire first.
    assert_eq!(
        plate_problems(&tech, &shapes),
        [
            "m1 (9.5, 6)-(11.5, 6.345) um (top) has an edge under a MIM top plate at \
          (0, 0)-(10, 10) um; keep it outside, or enclosing the whole plate",
            "m2 (-1.5, 2)-(0.5, 2.345) um (wire) has an edge under a MIM top plate at \
          (0, 0)-(10, 10) um; keep it outside, or enclosing the whole plate"
        ]
    );
    let plates = plate_obstacles(&tech, &shapes);
    let layers: Vec<&str> = plates.iter().map(|o| o.layer).collect();
    assert_eq!(layers, ["nwell", "diff", "tap", "poly", "li", "m1", "m2"]);
    // Every projection comes from shapes[0], keeps its rectangle, and is
    // a no-straddle constraint (no gap and no electrical join).
    assert!(
        plates.iter().all(|o| {
            o.of == 0 && o.rect == shapes[0].rect && o.plate && !o.joins && o.space == 0
        })
    );
    // A PDK whose capacitors straddle nothing projects no plate.
    let none = sky130(|pdk| {
        for capacitor in &mut pdk.layout.get_or_insert_default().capacitors {
            capacitor.no_straddle.clear();
        }
    });
    assert_eq!(plate_obstacles(&none, &shapes), []);
    assert_eq!(plate_problems(&none, &shapes), Vec::<String>::new());
}

#[test]
fn an_obstacle_keeps_its_drawn_wide_and_bottom_plates_space() {
    let tech = sky130(|_| {});
    let shapes = [
        shape("m1", 0, 0, 100, 100, "a"),
        // Wide metal both ways.
        shape("m1", 0, 0, 3005, 3005, "b"),
        shape("mcon", 0, 0, 170, 170, "a"),
        // A bottom plate under a top plate.
        shape("m3", 0, 0, 5000, 5000, "bottom"),
        shape("capm", 100, 100, 4000, 4000, "top"),
    ];
    let found = obstacles_of(&tech, &shapes, LeastRows::default()).expect("known layers");
    let spaces: Vec<(usize, &str, i64, bool)> = found
        .iter()
        .map(|o| (o.of, o.layer, o.space, o.plate))
        .collect();
    let mcon = tech.cut("mcon").expect("a cut").space_nm;
    let capm = layer_space(&tech, "capm", "capm").expect("a layer");
    assert_eq!(
        spaces[..5],
        [
            (0, "m1", 140, false),
            (1, "m1", 280, false),
            (2, "mcon", mcon, false),
            (3, "m3", 1200, false),
            (4, "capm", capm, false),
        ]
    );
    // Then the top plate's projections.
    assert_eq!(spaces.len(), 5 + 7);
    assert!(
        spaces[5..]
            .iter()
            .all(|&(of, _, space, plate)| of == 4 && space == 0 && plate)
    );
    let unknown = [shape("nowhere", 0, 0, 1, 1, "")];
    assert_eq!(
        obstacles_of(&tech, &unknown, LeastRows::default()),
        Err(Error::Rules("sky130A has no layer 'nowhere'".to_string()))
    );
}

#[test]
fn the_right_moves_as_far_as_its_nearest_shape_needs() {
    let tech = sky130(|_| {});
    let least = LeastRows::default();
    let left = [
        shape("m1", 0, 0, 100, 100, "a"),
        shape("poly", 0, 500, 100, 600, ""),
    ];
    // Level with the left's m1: its space from the left's right edge.
    let right = [shape("m1", 0, 0, 100, 100, "b")];
    assert_eq!(clearance(&tech, &left, &right, least), Ok(100 + 140));
    // Above it by its space or more, it needn't move.
    let above = [shape("m1", 0, 240, 100, 300, "b")];
    assert_eq!(clearance(&tech, &left, &above, least), Ok(0));
    // Between two layers, their rule's space; the poly's, from diffusion.
    let diff = [shape("diff", 0, 550, 100, 560, "")];
    assert_eq!(clearance(&tech, &left, &diff, least), Ok(100 + 75));
    // A shape on a top plate's no-straddle layer, under the plate's edge,
    // moves wholly past it.
    let plate = [shape("capm", 0, 0, 1000, 1000, "top")];
    let wire = [shape("m2", 900, 400, 1500, 500, "w")];
    assert_eq!(clearance(&tech, &plate, &wire, least), Ok(1000 - 900));
    // No shapes, no move.
    assert_eq!(clearance(&tech, &[], &right, least), Ok(0));
}

#[test]
fn the_shapes_above_move_up_as_far_as_their_nearest_needs_but_from_none_that_they_join() {
    let tech = sky130(|_| {});
    let least = LeastRows::default();
    let none = |_: usize, _: usize| false;
    let below = [
        shape("m1", 0, 0, 100, 100, "a"),
        shape("m3", 1000, 0, 1300, 100, "p"),
    ];
    // Level with the m1 below: its space from its top edge.
    let above = [shape("m1", 0, 0, 100, 100, "b")];
    assert_eq!(
        clearance_above(&tech, &below, &above, least, &none, (&[], &[])),
        Ok(100 + 140)
    );
    // Beside it by its space or more, it needn't move.
    let beside = [shape("m1", 240, 0, 300, 100, "b")];
    assert_eq!(
        clearance_above(&tech, &below, &beside, least, &none, (&[], &[])),
        Ok(0)
    );
    // Over the m3 below, m3's space; but where the two join, as a meet's
    // pins, none.
    let over = [shape("m3", 1000, 100, 1300, 400, "p")];
    assert_eq!(
        clearance_above(&tech, &below, &over, least, &none, (&[], &[])),
        Ok(300)
    );
    let joined = |i: usize, j: usize| (i, j) == (1, 0);
    assert_eq!(
        clearance_above(&tech, &below, &over, least, &joined, (&[], &[])),
        Ok(0)
    );
    // A join of other shapes keeps the space of those that don't.
    let not = |i: usize, j: usize| (i, j) == (0, 0);
    assert_eq!(
        clearance_above(&tech, &below, &over, least, &not, (&[], &[])),
        Ok(300)
    );
    // A floor keeps a shape's space at least its own, as a piece of wide
    // metal keeps the whole's: the m1 above, level with the m1 below, a
    // floor of 500 on either.
    assert_eq!(
        clearance_above(&tech, &below, &above, least, &none, (&[500], &[])),
        Ok(100 + 500)
    );
    assert_eq!(
        clearance_above(&tech, &below, &above, least, &none, (&[], &[500])),
        Ok(100 + 500)
    );
}

#[test]
fn a_projection_clears_what_is_apart_or_encloses_it_and_a_space_by_its_square() {
    let plate = Obstacle {
        of: 0,
        layer: "m2",
        rect: Rect::new(0, 0, 100, 100),
        space: 0,
        joins: false,
        plate: true,
    };
    assert!(plate.clears(&Rect::new(100, 0, 200, 100), 50));
    assert!(plate.clears(&Rect::new(-1, -1, 101, 101), 0));
    assert!(!plate.clears(&Rect::new(50, 0, 200, 100), 0));
    let metal = Obstacle {
        plate: false,
        space: 5,
        ..plate
    };
    assert!(metal.clears(&Rect::new(103, 104, 200, 200), 0));
    assert!(!metal.clears(&Rect::new(103, 103, 200, 200), 0));
    assert!(!metal.clears(&Rect::new(103, 104, 200, 200), 6));
}

#[test]
fn a_clearance_past_64_bits_is_an_overflow_and_a_width_is_not() {
    let tech = sky130(|_| {});
    let left = [shape("m1", 0, 0, i64::MAX, 100, "a")];
    let right = [shape("m1", i64::MIN, 0, i64::MIN + 1, 100, "b")];
    assert_eq!(
        clearance(&tech, &left, &right, LeastRows::default()),
        Err(Error::Overflow)
    );
    // A shape as wide as 64 bits can hold, past them, is an obstacle as
    // Python made it.
    let wide = [
        shape("m1", i64::MIN, 0, i64::MAX, 100, "a"),
        shape("m1", i64::MIN, i64::MIN, i64::MAX, i64::MAX, "b"),
    ];
    let found = obstacles_of(&tech, &wide, LeastRows::default()).expect("known layers");
    let spaces: Vec<i64> = found.iter().map(|o| o.space).collect();
    assert_eq!(spaces, [140, 280]);
}

#[test]
fn a_stub_of_a_wide_plate_keeps_the_wide_space_where_the_decks_hold_the_plate_whole() {
    // gf180mcuD's m5, MT.2b: wide from 10.005 um both ways, 0.6 um from
    // other metal, a short stub of a wide plate too (`wide_stubs: WHOLE`).
    // A 12 um plate of p, a 1 um stub of it, and q's narrow strip beyond
    // the stub's end.
    let tech = gf180(|_| {});
    let plate = shape("m5", 0, 0, 12_000, 12_000, "p");
    let stub = shape("m5", 12_000, 5500, 13_000, 6500, "p");
    let strip = |gap: i64, net| shape("m5", 13_000 + gap, 5250, 13_600 + gap, 6750, net);
    let shapes = [plate, stub, strip(520, "q")];
    assert_eq!(
        wide_stubs(&tech, &shapes).unwrap(),
        [WideStub {
            stub: 1,
            wide: 0,
            other: 2,
            squared: 520 * 520,
            space: 600,
            reading: WideStubs::Whole,
        }]
    );
    assert_eq!(
        wide_stub_problems(&tech, &shapes).unwrap(),
        [
            "m5 (12, 5.5)-(13, 6.5) um (p) is of a wide piece of p's merged metal, with m5 \
          (0, 0)-(12, 12) um among it, which the decks hold wide whole, a short stub of it \
          too (`Layer.wide_stubs`), and stands 0.520 um from m5 (13.52, 5.25)-(14.12, \
          6.75) um (q), under the wide metal's space, 0.6 um, which DRC finds"
        ]
    );
    // At MT.2b's 0.6 um, nothing; nor 10 nm short of it.
    assert_eq!(
        wide_stubs(&tech, &[plate, stub, strip(600, "q")]).unwrap(),
        []
    );
    assert_eq!(
        wide_stubs(&tech, &[plate, stub, strip(590, "q")])
            .unwrap()
            .len(),
        1
    );
    // The whole stub, however far it runs from the plate: a stub 3 um long.
    let long = shape("m5", 12_000, 5500, 15_000, 6500, "p");
    let past = shape("m5", 15_520, 5250, 16_120, 6750, "q");
    assert_eq!(wide_stubs(&tech, &[plate, long, past]).unwrap().len(), 1);
    // A diagonal neighbour, nearer than the space by the euclidean distance
    // alone: 0.4 um across and 0.4 up, 0.566 um apart.
    let diagonal = shape("m5", 13_400, 6900, 14_000, 8000, "q");
    assert_eq!(
        wide_stubs(&tech, &[plate, stub, diagonal]).unwrap().len(),
        1
    );
    // The stub alone, and with a plate 10.000 um wide, which the decks hold
    // narrow ("wider than 10 um"): its piece holds no wide metal.
    assert_eq!(wide_stubs(&tech, &[stub, strip(520, "q")]).unwrap(), []);
    let ten = shape("m5", 2000, 0, 12_000, 12_000, "p");
    assert_eq!(
        wide_stubs(&tech, &[ten, stub, strip(520, "q")]).unwrap(),
        []
    );
    // Metal of p's own net that isn't of the piece is another shape too,
    // as the decks space polygons whatever their nets.
    assert_eq!(
        wide_stubs(&tech, &[plate, stub, strip(520, "p")])
            .unwrap()
            .len(),
        1
    );
    // The plate itself near q's metal is DRC's, as any wide shape's space
    // is, and a shape that touches the stub is a short, which `finish`
    // names apart.
    let beside = shape("m5", 12_300, 0, 12_900, 3000, "q");
    assert_eq!(wide_stubs(&tech, &[plate, beside]).unwrap(), []);
    let touching = shape("m5", 13_000, 5250, 13_600, 6750, "q");
    assert_eq!(wide_stubs(&tech, &[plate, stub, touching]).unwrap(), []);
    // Where the decks space the opened wide region alone, as gf180mcuD's
    // M1.2b to M4.2b do, a stub keeps the layer's space: nothing on m4,
    // nor on a descriptor that reads m5 so.
    let m4 = |s: Shape<'static>| Shape { layer: "m4", ..s };
    assert_eq!(
        wide_stubs(&tech, &[m4(plate), m4(stub), m4(strip(280, "q"))]).unwrap(),
        []
    );
    let unread = gf180(|pdk| {
        for layer in &mut pdk.layout.get_or_insert_default().layers {
            layer.wide_stubs = Default::default();
        }
    });
    assert_eq!(wide_stubs(&unread, &shapes).unwrap(), []);
}

#[test]
fn a_stub_of_huge_metal_keeps_the_wide_space_within_its_halo() {
    // sky130A's m3, m3.3c: a stub of HugeM, at least 3 um wide both ways,
    // within 0.4 um of it keeps 0.4 um from other metal (`wide_stubs:
    // HALO`), as the DRC package's own deck holds it and its fixture draws
    // it (third_party/drc/sky130A/fixtures.py's `huge`, own_test.py's `huge_cases`): a
    // 4 um plate, a 1 um wide stub reaching 0.4 um past it, and an island
    // across a gap from the stub's end.
    let tech = sky130(|_| {});
    let plate = shape("m3", -4000, -2000, 0, 2000, "p");
    let stub = |reach: i64| shape("m3", -500, -500, reach, 500, "p");
    let island = |from: i64| shape("m3", from, -500, from + 1000, 500, "q");
    let found = wide_stubs(&tech, &[plate, stub(400), island(795)]).unwrap();
    assert_eq!(
        found,
        [WideStub {
            stub: 1,
            wide: 0,
            other: 2,
            squared: 395 * 395,
            space: 400,
            reading: WideStubs::Halo,
        }]
    );
    assert_eq!(
        wide_stub_problems(&tech, &[plate, stub(400), island(795)]).unwrap(),
        [
            "m3 (-0.5, -0.5)-(0.4, 0.5) um (p) is of a wide piece of p's merged metal, with \
          m3 (-4, -2)-(0, 2) um among it, whose metal within 0.4 um of its wide region the \
          decks hold to its space (`Layer.wide_stubs`), and stands 0.395 um from m3 \
          (0.795, -0.5)-(1.795, 0.5) um (q), under the wide metal's space, 0.4 um, which \
          DRC finds"
        ]
    );
    // At 0.4 um, nothing; a stub 1 um long, whose end is past the halo, at
    // 0.395 um from its end, nothing, as the deck finds; nor where the plate
    // is 2.995 um wide, narrow; at 3.000 um, inclusive, found.
    assert_eq!(
        wide_stubs(&tech, &[plate, stub(400), island(800)]).unwrap(),
        []
    );
    assert_eq!(
        wide_stubs(&tech, &[plate, stub(1000), island(1395)]).unwrap(),
        []
    );
    for (width, held) in [(2995, false), (3000, true)] {
        let plate = shape("m3", -width, -2000, 0, 2000, "p");
        let found = wide_stubs(&tech, &[plate, stub(400), island(795)]).unwrap();
        assert_eq!(found.len(), usize::from(held), "{width}");
    }
    // m1, m1.3a, within 0.28 um: found at 0.275, nothing at 0.28.
    let m1 = |s: Shape<'static>| Shape { layer: "m1", ..s };
    let short = shape("m1", -500, -500, 280, 500, "p");
    for (gap, held) in [(275, true), (280, false)] {
        let island = m1(island(280 + gap));
        let found = wide_stubs(&tech, &[m1(plate), short, island]).unwrap();
        assert_eq!(found.len(), usize::from(held), "m1 {gap}");
    }
}

#[test]
fn a_wide_region_is_the_merged_metals_however_it_is_drawn_in_pieces() {
    // The decks open the merged metal (sky130A's own.drc:45 to 53), so a
    // wide region drawn in pieces is wide whole: a 4.5 um m3 plate, drawn
    // whole, or as a 4 um plate and a flush, full-height 0.5 um strip, or
    // as four quarters and the strip, none of them 3 um wide both ways
    // alone but the first; a 1 um stub reaching 0.4 um past it, whose tip
    // m3.3c holds within the plate's halo, and an island 0.395 um beyond
    // the tip, which the deck finds, as DRC of each found it, and nothing at
    // 0.4 um.
    let tech = sky130(|_| {});
    let stub = shape("m3", -500, -500, 900, 500, "p");
    let island = |from: i64| shape("m3", from, -500, from + 1000, 500, "q");
    let whole = vec![shape("m3", -4000, -2000, 500, 2000, "p")];
    let split = vec![
        shape("m3", -4000, -2000, 0, 2000, "p"),
        shape("m3", 0, -2000, 500, 2000, "p"),
    ];
    let quarters = vec![
        shape("m3", -4000, -2000, -2000, 0, "p"),
        shape("m3", -2000, -2000, 0, 0, "p"),
        shape("m3", -4000, 0, -2000, 2000, "p"),
        shape("m3", -2000, 0, 0, 2000, "p"),
        shape("m3", 0, -2000, 500, 2000, "p"),
    ];
    for (name, plate) in [("whole", whole), ("split", split), ("quarters", quarters)] {
        for (gap, held) in [(395, true), (400, false)] {
            let mut shapes = plate.clone();
            shapes.extend([stub, island(900 + gap)]);
            let found = wide_stubs(&tech, &shapes).unwrap();
            assert_eq!(found.len(), usize::from(held), "{name} {gap}");
            if held {
                assert_eq!(
                    (found[0].stub, found[0].squared),
                    (plate.len(), 395 * 395),
                    "{name}"
                );
            }
        }
    }
    // On gf180mcuD's m5, held whole, a 12 um plate as two 6 um halves, none
    // wide alone: its stub found at 0.52 um, as of the plate whole.
    let gf = gf180(|_| {});
    let halves = [
        shape("m5", 0, 0, 6000, 12_000, "p"),
        shape("m5", 6000, 0, 12_000, 12_000, "p"),
        shape("m5", 12_000, 5500, 13_000, 6500, "p"),
        shape("m5", 13_520, 5250, 14_120, 6750, "q"),
    ];
    assert_eq!(wide_stubs(&gf, &halves).unwrap().len(), 1);
}

#[test]
fn a_stubs_edges_are_held_within_the_halo_not_a_face_where_it_ends() {
    // A centred 1 um stub reaching 0.45 um past a 4 um m3 plate, and a
    // centred 0.5 um island 0.31 um beyond its tip: the deck holds the
    // stub's edges within 0.4 um of the plate, its sides from the plate to
    // 0.4 um, which stand 0.438 um from the island, and not its tip, past
    // the halo, whose 0.31 um keeps m3's ordinary space; DRC finds nothing.
    // A rectangle clipped at the halo would measure 0.36 um from its face
    // at 0.4 um, which no metal has.
    let tech = sky130(|_| {});
    let shapes = [
        shape("m3", -4000, -2000, 0, 2000, "p"),
        shape("m3", -500, -500, 450, 500, "p"),
        shape("m3", 760, -250, 1260, 250, "q"),
    ];
    assert_eq!(wide_stubs(&tech, &shapes).unwrap(), []);
    // An island above and right of the tip, its corner 0.374 um from the
    // top side's end at 0.4 um, which m3.3c holds, and 0.326 um from the
    // tip, past the halo, at m3's ordinary space: found, at the held side.
    let above = [shapes[0], shapes[1], shape("m3", 760, 600, 1260, 1100, "q")];
    let found = wide_stubs(&tech, &above).unwrap();
    assert_eq!(found.len(), 1);
    assert_eq!(
        (found[0].stub, found[0].squared),
        (1, 360 * 360 + 100 * 100)
    );
}

#[test]
fn other_metal_is_measured_outside_the_pdks_halo_as_the_deck_does() {
    // sky130A's deck measures a stub's held edges from other metal's edges
    // outside the PDK's own halo, its strict opening's grown by 0.4 um
    // (third_party/drc/sky130A/sections/huge_metal.drc:23 to 27), which the wide
    // region's own rule spaces: a 4 um m3 plate ending at (0, 0), drawn as
    // two 2 x 4 um halves, a stub from (0, -0.5) to (0.45, 0), and an island
    // from (0.095, 0.39) to (0.395, 1.39), whose bottom edge is within the
    // halo's corner and its other edges 0.4 um from the stub or more: the
    // deck finds nothing (KLayout's m3.3c). With the island's right edge at
    // 0.405, the stretch of its bottom edge past the halo stands 0.39 um
    // from the stub's top: m3.3c finds it, and so does this.
    let tech = sky130(|_| {});
    let shapes = |right: i64| {
        [
            shape("m3", -4000, -4000, -2000, 0, "p"),
            shape("m3", -2000, -4000, 0, 0, "p"),
            shape("m3", 0, -500, 450, 0, "p"),
            shape("m3", 95, 390, right, 1390, "q"),
        ]
    };
    assert_eq!(wide_stubs(&tech, &shapes(395)).unwrap(), []);
    let found = wide_stubs(&tech, &shapes(405)).unwrap();
    assert_eq!(found.len(), 1);
    assert_eq!((found[0].stub, found[0].squared), (2, 390 * 390));
    // Metal exactly 3.000 um wide, which the PDK's strict opening doesn't
    // keep, has no PDK halo: the island's every edge is measured, and its
    // bottom 0.39 um from the stub's top is found, as DRC of the case finds
    // it (m3.3c).
    let exact = [
        shape("m3", -3000, -3000, 0, 0, "p"),
        shape("m3", 0, -500, 450, 0, "p"),
        shape("m3", 95, 390, 395, 1390, "q"),
    ];
    assert_eq!(wide_stubs(&tech, &exact).unwrap().len(), 1);
}

#[test]
fn a_top_plate_keeps_a_cut_on_its_plate_cuts_gds_layer_its_contact_space() {
    // gf180mcuD's via4 shares the top plate's cut's GDS layer: MIMTM.5,
    // which no rule between via4 and capm by name gives, so that
    // `layer_space` keeps nothing between them and `shapes_space` 0.4 um;
    // sky130A's via3 likewise, at its capacitor's contact space.
    let gf = gf180(|_| {});
    assert_eq!(plate_cut_space(&gf, "via4", "capm"), 400);
    assert_eq!(plate_cut_space(&gf, "capm", "via4"), 400);
    assert_eq!(plate_cut_space(&gf, "capm", "capm_via"), 400);
    assert_eq!(plate_cut_space(&gf, "via3", "capm"), 0);
    assert_eq!(plate_cut_space(&gf, "m4", "capm"), 0);
    assert_eq!(layer_space(&gf, "via4", "capm").unwrap(), 0);
    assert_eq!(shapes_space(&gf, "via4", "capm").unwrap(), 400);
    let sky = sky130(|_| {});
    assert_eq!(plate_cut_space(&sky, "via3", "capm"), 400);
    assert_eq!(plate_cut_space(&sky, "via2", "capm"), 0);
    assert!(one_gds(&gf, "via4", "capm_via"));
    assert!(!one_gds(&gf, "via3", "capm_via"));
}

#[test]
fn a_deck_plate_is_its_metal_within_the_top_plates_reach() {
    // A gf180mcuD unit: a 5 um top plate, its plate enclosing it 0.6 um, a
    // leg 2 um down from the plate's middle and another net's metal
    // touching nothing. The decks' plate is the plate and the leg's first
    // 0.46 um, within 1.06 um of the top plate; sky130A states no reach.
    let tech = gf180(|_| {});
    let shapes = [
        shape("capm", 600, 600, 5600, 5600, "top"),
        shape("m4", 0, 0, 6200, 6200, "bottom"),
        shape("m4", 2960, -2000, 3240, 0, "bottom"),
        shape("m4", 9000, 0, 9500, 500, "other"),
    ];
    let plates = deck_plates(&tech, &shapes);
    assert_eq!(plates.len(), 1);
    let plate = &plates[0];
    let reach = Rect::new(-460, -460, 6660, 6660);
    assert_eq!((plate.layer, plate.space, plate.reach), ("m4", 1200, 1060));
    assert_eq!(plate.reaches, vec![reach]);
    assert_eq!(plate.piece, vec![1, 2]);
    assert_eq!(
        plate.parts,
        vec![
            (1, Rect::new(0, 0, 6200, 6200), reach),
            (2, Rect::new(2960, -460, 3240, 0), reach),
        ]
    );
    assert!(deck_plates(&sky130(|_| {}), &shapes).is_empty());
}

#[test]
fn a_run_continues_a_part_out_of_the_reach_within_its_width() {
    // The leg's part of the decks' plate, which reaches the reach's lower
    // side: a run as wide below it continues it, from within it too; a
    // wider one, one beside it, or one from a part that ends within the
    // reach doesn't.
    let reach = Rect::new(-460, -460, 6660, 6660);
    let part = Rect::new(2960, -460, 3240, 0);
    assert!(continues(
        &Rect::new(2960, -2000, 3240, -460),
        &part,
        &reach
    ));
    assert!(continues(
        &Rect::new(2960, -2000, 3240, -180),
        &part,
        &reach
    ));
    assert!(!continues(
        &Rect::new(2910, -2000, 3290, -460),
        &part,
        &reach
    ));
    assert!(!continues(
        &Rect::new(3300, -2000, 3580, -460),
        &part,
        &reach
    ));
    let short = Rect::new(2960, -440, 3240, 0);
    assert!(!continues(
        &Rect::new(2960, -2000, 3240, -440),
        &short,
        &reach
    ));
}

#[test]
fn a_toys_layers_without_a_rule_keep_no_space_and_a_layer_it_lacks_is_refused() {
    // The old core_extension_test.py's
    // `test_the_spacing_reads_the_rules_and_raises_the_callers_error`, of the
    // binding `layer_space`: on a toy of a grid of 5 nm and one layer, m1, at
    // least 100 nm wide, no space between m1 and m2, and m2 to itself
    // refused in the rules' words.
    use buffa::MessageField;
    use pdk_rust_proto::ledare::{Layer, LayoutRules};
    let toy = Tech::new(Pdk {
        name: "toy".into(),
        grid_nm: 5,
        layout: MessageField::some(LayoutRules {
            layers: vec![Layer {
                name: "m1".into(),
                min_width_nm: 100,
                ..Default::default()
            }],
            ..Default::default()
        }),
        ..Default::default()
    })
    .expect("the toy's rules");
    assert_eq!(layer_space(&toy, "m1", "m2"), Ok(0));
    assert_eq!(
        layer_space(&toy, "m2", "m2"),
        Err(Error::Rules("toy has no layer 'm2'".to_string()))
    );
}

#[test]
fn a_toys_obstacles_and_its_clearance_from_a_layer_it_lacks() {
    // core_extension_test.py's
    // `test_the_spacing_reads_the_rules_and_raises_the_callers_error`, after
    // review (F-1b), of the crate's `obstacles_of`, `plate_obstacles` and
    // `clearance`, which the bindings that F-2 deleted called: on the same
    // toy, an m1 shape of net a is one obstacle, at m1's space, 0, as the
    // toy gives none, and no plate's projection; and the clearance of an m2
    // shape from it is refused in the rules' words.
    use buffa::MessageField;
    use pdk_rust_proto::ledare::{Layer, LayoutRules};
    let toy = Tech::new(Pdk {
        name: "toy".into(),
        grid_nm: 5,
        layout: MessageField::some(LayoutRules {
            layers: vec![Layer {
                name: "m1".into(),
                min_width_nm: 100,
                ..Default::default()
            }],
            ..Default::default()
        }),
        ..Default::default()
    })
    .expect("the toy's rules");
    let shapes = [Shape {
        layer: "m1",
        rect: Rect::new(0, 0, 100, 100),
        net: "a",
    }];
    assert_eq!(
        obstacles_of(&toy, &shapes, LeastRows::default()),
        Ok(vec![Obstacle {
            of: 0,
            layer: "m1",
            rect: Rect::new(0, 0, 100, 100),
            space: 0,
            joins: true,
            plate: false,
        }])
    );
    assert_eq!(plate_obstacles(&toy, &shapes), []);
    let m2 = [Shape {
        layer: "m2",
        rect: Rect::new(0, 0, 1, 1),
        net: "",
    }];
    assert_eq!(
        clearance(&toy, &shapes, &m2, LeastRows::default()),
        Err(Error::Rules("toy has no layer 'm2'".to_string()))
    );
}

#[test]
fn a_space_is_kept_by_the_squares_exactly() {
    // spacing_test.py's ClearsTest.test_a_space_is_kept_by_the_squares_exactly,
    // ported (F-1b): at 67 mm the distance's float rounds to a space that
    // the shapes are short of by less than a nanometre; the squares, which
    // another language computes alike, tell them apart (decisions/rows.md,
    // "The placement computes as another language can, ...").
    let space: i64 = 67_117_699;
    let obstacle = Obstacle {
        of: 0,
        layer: "m1",
        rect: Rect::new(0, 0, 1, 1),
        space,
        joins: false,
        plate: false,
    };
    let short = Rect::new(67_117_699, 11_587, 67_117_700, 11_588);
    assert_eq!(obstacle.rect.distance(&short), Some(space as f64));
    assert_eq!(
        obstacle.rect.squared_distance(&short),
        Some((space as u128) * (space as u128) - 1)
    );
    assert!(!obstacle.clears(&short, 0));
    assert!(obstacle.clears(&Rect::new(space + 1, 0, space + 2, 1), 0));
    assert!(!obstacle.clears(&Rect::new(space, 0, space + 1, 1), 0));
}

/// mirrored_test.py's `_rects`: every rectangle with corners among
/// `coordinates`.
fn every_rect(coordinates: &[i64]) -> Vec<Rect> {
    let spans: Vec<(i64, i64)> = (0..coordinates.len())
        .flat_map(|i| (i + 1..coordinates.len()).map(move |j| (coordinates[i], coordinates[j])))
        .collect();
    (spans.iter())
        .flat_map(|&(x0, x1)| spans.iter().map(move |&(y0, y1)| Rect::new(x0, y0, x1, y1)))
        .collect()
}

/// The Python's `Obstacle.clears`, from its definition, as an oracle
/// apart from the crate's rectangles: a projection clears a rectangle
/// that doesn't overlap it or that contains it; another obstacle one at
/// least the greater of the spaces away, by the squares of their
/// distances, exact.
fn clears_as_python(obstacle: &Rect, space: i64, plate: bool, rect: &Rect, least: i64) -> bool {
    if plate {
        let overlaps = rect.x0 < obstacle.x1
            && obstacle.x0 < rect.x1
            && rect.y0 < obstacle.y1
            && obstacle.y0 < rect.y1;
        let contains = rect.x0 <= obstacle.x0
            && obstacle.x1 <= rect.x1
            && rect.y0 <= obstacle.y0
            && obstacle.y1 <= rect.y1;
        return !overlaps || contains;
    }
    let least = i128::from(least.max(space)).abs();
    let gap = |a0: i64, a1: i64, b0: i64, b1: i64| {
        (i128::from(b0) - i128::from(a1))
            .max(i128::from(a0) - i128::from(b1))
            .max(0)
    };
    let dx = gap(rect.x0, rect.x1, obstacle.x0, obstacle.x1);
    let dy = gap(rect.y0, rect.y1, obstacle.y0, obstacle.y1);
    if dx >= least || dy >= least {
        // Either gap's square alone is past the space's.
        return true;
    }
    // Both under the space, at most 2^63: their squares' sum fits.
    let (dx, dy, least) = (dx as u128, dy as u128, least as u128);
    dx * dx + dy * dy >= least * least
}

#[test]
fn an_obstacle_clears_as_the_pythons_did_on_every_mirrored_case() {
    // mirrored_test.py's cases of `spacing::Obstacle::clears`, which held
    // it to spacing.py's `Obstacle.clears` until F-2 deleted that, ported
    // (F-1b) with the Python's definition as the oracle: every rectangle in
    // 0..3 against every other, at spaces 0 to 2, as a projection or not,
    // asked at 0 to 2; and every rectangle with edges at the ends of 64
    // bits and of a float's 53 against every other, at spaces 0, 2^31 and
    // the most of 64 bits, asked at that space; 5,062,176 cases.
    let mut cases = 0usize;
    let small = every_rect(&[0, 1, 2, 3]);
    for rect in &small {
        for other in &small {
            for space in 0..3 {
                for plate in [false, true] {
                    let obstacle = Obstacle {
                        of: 0,
                        layer: "m1",
                        rect: *rect,
                        space,
                        joins: !plate,
                        plate,
                    };
                    for least in 0..3 {
                        assert_eq!(
                            obstacle.clears(other, least),
                            clears_as_python(rect, space, plate, other, least),
                            "{rect:?} {other:?} {space} {plate} {least}"
                        );
                        cases += 1;
                    }
                }
            }
        }
    }
    let (low, high) = (i64::MIN, i64::MAX);
    let large = every_rect(&[
        low,
        low + 1,
        -(1 << 53) - 1,
        -1,
        0,
        1,
        (1 << 53) + 1,
        high - 1,
        high,
    ]);
    for rect in &large {
        for other in &large {
            for space in [0, 1 << 31, high] {
                let obstacle = Obstacle {
                    of: 0,
                    layer: "m1",
                    rect: *rect,
                    space,
                    joins: true,
                    plate: false,
                };
                assert_eq!(
                    obstacle.clears(other, space),
                    clears_as_python(rect, space, false, other, space),
                    "{rect:?} {other:?} {space}"
                );
                cases += 1;
            }
        }
    }
    assert_eq!(cases, 5_062_176);
}

/// [`apart`] as it read every pair of the two sides' obstacles: the
/// reference that the search is held to.
#[allow(clippy::too_many_arguments)]
fn apart_every_pair(
    tech: &Tech,
    first: &[Shape<'_>],
    second: &[Shape<'_>],
    least: LeastRows,
    up: bool,
    joined: &dyn Fn(usize, usize) -> bool,
    first_floors: &[i64],
    second_floors: &[i64],
) -> Result<i64, Error> {
    // A rectangle's ends along the way that `second` moves, and across it.
    let along = |r: &Rect| -> (i128, i128) {
        if up {
            (i128::from(r.y0), i128::from(r.y1))
        } else {
            (i128::from(r.x0), i128::from(r.x1))
        }
    };
    let across = |r: &Rect| -> (i128, i128) {
        if up {
            (i128::from(r.x0), i128::from(r.x1))
        } else {
            (i128::from(r.y0), i128::from(r.y1))
        }
    };
    let (left, right) = (first, second);
    // The right's obstacles by layer, the layers in the order of their
    // first obstacle, as Python's dict kept them.
    let mut by_layer: Vec<(&str, Vec<Obstacle<'_>>)> = Vec::new();
    for o in obstacles_of(tech, right, least)? {
        let o = floored(o, second_floors);
        match by_layer.iter_mut().find(|(layer, _)| *layer == o.layer) {
            Some((_, obstacles)) => obstacles.push(o),
            None => by_layer.push((o.layer, vec![o])),
        }
    }
    // Each left layer's space to each of the right's, as `layer_space`
    // gives it, found once.
    let mut spaces: Vec<(&str, Vec<i64>)> = Vec::new();
    let mut need: i128 = 0;
    for o in obstacles_of(tech, left, least)? {
        let o = floored(o, first_floors);
        let a = o.rect;
        let at = match spaces.iter().position(|(layer, _)| *layer == o.layer) {
            Some(at) => at,
            None => {
                let found = by_layer
                    .iter()
                    .map(|(layer, _)| layer_space(tech, o.layer, layer))
                    .collect::<Result<Vec<_>, _>>()?;
                spaces.push((o.layer, found));
                spaces.len() - 1
            }
        };
        for ((layer, obstacles), &between) in by_layer.iter().zip(&spaces[at].1) {
            let same = *layer == o.layer;
            if between == 0 && !same {
                continue;
            }
            for other in obstacles {
                if joined(o.of, other.of) {
                    continue;
                }
                if o.plate || other.plate {
                    if !same || (o.plate && other.plate) {
                        continue;
                    }
                    let (projection, metal) = if o.plate { (&o, other) } else { (other, &o) };
                    if !projection.clears(&metal.rect, 0) {
                        need = need.max(along(&a).1 - along(&other.rect).0);
                    }
                    continue;
                }
                let space = if same {
                    between.max(o.space).max(other.space)
                } else {
                    between
                };
                if space == 0 {
                    continue;
                }
                let b = other.rect;
                let space = i128::from(space);
                let (a0, a1) = across(&a);
                let (b0, b1) = across(&b);
                if b0 < a1 + space && a0 < b1 + space {
                    need = need.max(along(&a).1 + space - along(&b).0);
                }
            }
        }
    }
    i64::try_from(need).map_err(|_| Error::Overflow)
}

/// A deterministic stream of numbers, for the shapes that a test
/// generates.
struct Stream(u64);

impl Stream {
    /// The next number from 0 up to `n`, not `n`.
    fn below(&mut self, n: i64) -> i64 {
        self.0 = self
            .0
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1_442_695_040_888_963_407);
        i64::try_from((self.0 >> 33) % u64::try_from(n).unwrap()).unwrap()
    }
}

/// `shapes` turned, x for y: a case one above the other, side by side.
fn turned<'a>(shapes: &[Shape<'a>]) -> Vec<Shape<'a>> {
    shapes
        .iter()
        .map(|s| Shape {
            layer: s.layer,
            rect: Rect::new(s.rect.y0, s.rect.x0, s.rect.y1, s.rect.x1),
            net: s.net,
        })
        .collect()
}

#[test]
fn the_search_asks_what_reading_every_pair_asks() {
    // Two sides of shapes on each PDK's layers, its capacitors' plates,
    // whose projections stand on their no-straddle layers, and its fill
    // exclusion among them, narrow and as wide as a row, near the other
    // side and far from it, either way, some of them joined and some held
    // to a floor: each asks for the move that reading every pair asked
    // for.
    for pdk in ["gf180mcuD", "sky130A"] {
        let tech = if pdk == "sky130A" {
            sky130(|_| {})
        } else {
            gf180(|_| {})
        };
        let layout = &tech.pdk().layout;
        let mut layers: Vec<String> = layout
            .layers
            .iter()
            .filter(|l| tech.is_metal(&l.name) || tech.is_cut(&l.name))
            .map(|l| l.name.clone())
            .collect();
        for c in &layout.capacitors {
            layers.push(c.plate.clone());
            layers.push(c.bottom.clone());
            layers.extend(c.no_straddle.iter().cloned());
        }
        if !layout.fill_exclusion.is_empty() {
            layers.push(layout.fill_exclusion.clone());
        }
        for extra in ["poly", "diff", "tap", "nwell", "nplus", "pplus"] {
            if tech.layer(extra).is_ok() {
                layers.push(extra.to_string());
            }
        }
        let mut stream = Stream(11);
        let (mut asked, mut projected) = (0, 0);
        for case in 0..300 {
            let side = |stream: &mut Stream, from: i64| -> Vec<Shape<'_>> {
                (0..stream.below(40))
                    .map(|_| {
                        let layer = &layers[usize::try_from(
                            stream.below(i64::try_from(layers.len()).unwrap()),
                        )
                        .unwrap()];
                        let wide = match stream.below(5) {
                            0 => 5 * (1 + stream.below(100)),
                            1 => 5 * (1 + stream.below(20_000)),
                            _ => 5 * (1 + stream.below(1_000)),
                        };
                        let tall = 5 * (1 + stream.below(800));
                        let x0 = 5 * (stream.below(8_000) - 4_000);
                        let y0 = from + 5 * stream.below(1_500);
                        shape(layer, x0, y0, x0 + wide, y0 + tall, "n")
                    })
                    .collect()
            };
            let floors = |stream: &mut Stream, shapes: &[Shape<'_>]| -> Vec<i64> {
                let count = stream.below(i64::try_from(shapes.len()).unwrap() + 1);
                (0..count)
                    .map(|_| match stream.below(3) {
                        0 => 5 * stream.below(600),
                        _ => 0,
                    })
                    .collect()
            };
            let first = side(&mut stream, -7_500);
            // The second side's shapes from 10 um below the first's top to
            // as far above it.
            let from = 5 * stream.below(4_000) - 10_000;
            let second = side(&mut stream, from);
            let (first_floors, second_floors) =
                (floors(&mut stream, &first), floors(&mut stream, &second));
            let seed = usize::try_from(stream.below(5)).unwrap();
            let joined =
                move |i: usize, j: usize| seed > 0 && (i * 31 + j * 17 + seed).is_multiple_of(7);
            projected += usize::from(
                !plate_obstacles(&tech, &first).is_empty()
                    && !plate_obstacles(&tech, &second).is_empty(),
            );
            for up in [true, false] {
                let (first, second) = if up {
                    (first.clone(), second.clone())
                } else {
                    (turned(&first), turned(&second))
                };
                let least = LeastRows::default();
                let found = apart(
                    &tech,
                    &first,
                    &second,
                    least,
                    up,
                    &joined,
                    &first_floors,
                    &second_floors,
                );
                let every = apart_every_pair(
                    &tech,
                    &first,
                    &second,
                    least,
                    up,
                    &joined,
                    &first_floors,
                    &second_floors,
                );
                assert_eq!(found, every, "{pdk} case {case} up {up}");
                asked += usize::from(matches!(found, Ok(n) if n > 0));
            }
        }
        assert!(asked > 200, "{pdk}: {asked} asked for a move");
        // Only a PDK whose capacitors name no-straddle layers has
        // projections: sky130A's does, gf180mcuD's none.
        let straddled = layout.capacitors.iter().any(|c| !c.no_straddle.is_empty());
        assert_eq!(straddled, pdk == "sky130A", "{pdk}");
        assert_eq!(
            projected > 50,
            straddled,
            "{pdk}: {projected} with projections"
        );
    }
}

#[test]
fn the_search_asks_what_reading_every_pair_asks_at_the_edges() {
    // Shapes one above the other, each case's move as both ask it: at
    // m1's space exactly and a nm nearer, up and across; a shape whose
    // ends run backwards across, below and above; shapes across the whole
    // of 64 bits; a shape under a top plate's edge, and one the most past
    // it; a far shape whose floor reaches; and a move past 64 bits, which
    // both refuse. Side by side, each case turned, the same.
    let tech = sky130(|_| {});
    let least = LeastRows::default();
    let s = layer_space(&tech, "m1", "m1").expect("m1's space");
    let m1 = |x0: i64, y0: i64, x1: i64, y1: i64| shape("m1", x0, y0, x1, y1, "n");
    let lower = m1(0, 0, 500, 500);
    type Side<'a> = Vec<Shape<'a>>;
    type Floors = (Vec<i64>, Vec<i64>);
    // A case's shapes below and above, their floors, and the move asked
    // up, or none where it is refused.
    type Case<'a> = (Side<'a>, Side<'a>, Floors, Option<i64>);
    let none: Floors = (vec![], vec![]);
    let cases: Vec<Case<'_>> = vec![
        // Up: the space apart, and a nm nearer.
        (
            vec![lower],
            vec![m1(0, 500 + s, 500, 1000 + s)],
            none.clone(),
            Some(0),
        ),
        (
            vec![lower],
            vec![m1(0, 499 + s, 500, 1000 + s)],
            none.clone(),
            Some(1),
        ),
        // Across: the space apart, which faces nothing, and a nm nearer.
        (
            vec![lower],
            vec![m1(500 + s, 500, 900 + s, 1000)],
            none.clone(),
            Some(0),
        ),
        (
            vec![lower],
            vec![m1(499 + s, 500, 900 + s, 1000)],
            none.clone(),
            Some(s),
        ),
        // Ends across that run backwards, above and below.
        (
            vec![lower],
            vec![m1(400, 500, 100, 1000)],
            none.clone(),
            Some(s),
        ),
        (
            vec![m1(500, 0, 0, 500)],
            vec![m1(100, 500, 400, 1000)],
            none.clone(),
            Some(if 100 < s { s } else { 0 }),
        ),
        // Across the whole of 64 bits, either way: a shape that wide is
        // wide metal by neither side, 500 nm.
        (
            vec![m1(i64::MIN, 0, i64::MAX, 500)],
            vec![
                m1(i64::MIN, 500, i64::MIN + 10, 1000),
                m1(i64::MAX - 10, 500, i64::MAX, 1000),
            ],
            none.clone(),
            Some(s),
        ),
        (
            vec![
                m1(i64::MIN, 0, i64::MIN + 10, 500),
                m1(i64::MAX - 10, 0, i64::MAX, 500),
            ],
            vec![m1(i64::MIN, 500, i64::MAX, 1000)],
            none.clone(),
            Some(s),
        ),
        // A shape on a top plate's no-straddle layer, under the plate's
        // edge, moves wholly past it, whichever side the plate is on; one
        // that starts where the plate ends moves nowhere.
        (
            vec![shape("capm", 0, 0, 1000, 1000, "top")],
            vec![shape("m2", 400, 900, 500, 1500, "w")],
            none.clone(),
            Some(100),
        ),
        (
            vec![shape("m2", 400, 0, 500, 600, "w")],
            vec![shape("capm", 0, 500, 1000, 1500, "top")],
            none.clone(),
            Some(100),
        ),
        (
            vec![shape("capm", 0, 0, 1000, 1000, "top")],
            vec![shape("m2", 400, 1000, 500, 1500, "w")],
            none.clone(),
            Some(0),
        ),
        // A shape far below the others whose floor reaches the shape
        // above, and one a nm short of it.
        (
            vec![m1(0, -5000, 500, -4500), lower],
            vec![m1(0, 500 + s, 500, 1000 + s)],
            (vec![5000 + s + 1], vec![]),
            Some(1),
        ),
        (
            vec![m1(0, -5000, 500, -4500), lower],
            vec![m1(0, 500 + s, 500, 1000 + s)],
            (vec![5000 + s], vec![]),
            Some(0),
        ),
        // A move past 64 bits.
        (
            vec![m1(0, i64::MAX - 500, 500, i64::MAX)],
            vec![m1(0, i64::MIN, 500, i64::MIN + 500)],
            none.clone(),
            None,
        ),
    ];
    let unjoined = |_: usize, _: usize| false;
    for (k, (first, second, floors, asked)) in cases.iter().enumerate() {
        for up in [true, false] {
            let (first, second) = if up {
                (first.clone(), second.clone())
            } else {
                (turned(first), turned(second))
            };
            let found = apart(
                &tech, &first, &second, least, up, &unjoined, &floors.0, &floors.1,
            );
            let every = apart_every_pair(
                &tech, &first, &second, least, up, &unjoined, &floors.0, &floors.1,
            );
            assert_eq!(found, every, "case {k} up {up}");
            assert_eq!(found.ok(), *asked, "case {k} up {up}");
        }
    }
}

#[test]
fn a_layer_that_the_descriptor_lacks_is_refused_however_far_its_shape_stands() {
    // A shape of a layer that the descriptor lacks, on each side, as far
    // from the other side as any: both readings refuse it, in the same
    // words, though no pair of the search reads it; and the second side's
    // first, whose obstacles are made first.
    let tech = sky130(|_| {});
    let least = LeastRows::default();
    let unjoined = |_: usize, _: usize| false;
    let first = [
        shape("m1", 0, 0, 500, 500, "n"),
        shape("nowhere", 0, -1_000_000, 500, -999_000, "n"),
    ];
    let second = [
        shape("m1", 0, 1000, 500, 1500, "n"),
        shape("elsewhere", 0, 2_000_000, 500, 2_001_000, "n"),
    ];
    for up in [true, false] {
        let found = apart(&tech, &first, &second, least, up, &unjoined, &[], &[]);
        let every = apart_every_pair(&tech, &first, &second, least, up, &unjoined, &[], &[]);
        assert_eq!(found, every, "up {up}");
        assert_eq!(
            found,
            Err(Error::Rules("sky130A has no layer 'elsewhere'".to_string())),
            "up {up}"
        );
        let found = apart(&tech, &first, &second[..1], least, up, &unjoined, &[], &[]);
        let every = apart_every_pair(&tech, &first, &second[..1], least, up, &unjoined, &[], &[]);
        assert_eq!(found, every, "up {up}");
        assert_eq!(
            found,
            Err(Error::Rules("sky130A has no layer 'nowhere'".to_string())),
            "up {up}"
        );
    }
    // And a layer that only the space between two layers is read of: a
    // top plate's projection onto a no-straddle layer that the descriptor
    // lacks is an obstacle that no rule is read for until its layer's
    // space to the other side's is, which both readings refuse, the plates
    // as far apart as any.
    let straddled = sky130(|pdk| {
        let layout = pdk.layout.get_or_insert_default();
        layout.capacitors[0].no_straddle.push("nowhere".to_string());
    });
    let plates = |from: i64| [shape("capm", 0, from, 1000, from + 1000, "top")];
    let (first, second) = (plates(0), plates(5_000_000));
    assert!(obstacles_of(&straddled, &first, least).is_ok());
    for up in [true, false] {
        let (first, second) = if up {
            (first.to_vec(), second.to_vec())
        } else {
            (turned(&first), turned(&second))
        };
        let found = apart(&straddled, &first, &second, least, up, &unjoined, &[], &[]);
        let every = apart_every_pair(&straddled, &first, &second, least, up, &unjoined, &[], &[]);
        assert_eq!(found, every, "up {up}");
        assert_eq!(
            found,
            Err(Error::Rules("sky130A has no layer 'nowhere'".to_string())),
            "up {up}"
        );
    }
}

#[test]
fn shapes_of_no_space_ask_for_no_move_wherever_they_stand() {
    // Two squares of a layer that keeps no space, one on the other or
    // across its edge: no move, as reading every pair asked for none of a
    // space of 0. So of a layer, and of a cut, whose space the descriptor
    // gives below 0: an obstacle's space is at least 0, and two of one
    // layer keep the most of their own and their layer's.
    let least = LeastRows::default();
    let unjoined = |_: usize, _: usize| false;
    let spaced = |layer: &str, space: i64| {
        sky130(|pdk| {
            let layout = pdk.layout.get_or_insert_default();
            for l in layout.layers.iter_mut().filter(|l| l.name == layer) {
                l.min_space_nm = space;
            }
            for c in layout.cuts.iter_mut().filter(|c| c.name == layer) {
                c.space_nm = space;
            }
        })
    };
    let square = |layer: &'static str, x0: i64| [shape(layer, x0, 0, x0 + 100, 100, "n")];
    // The tech, the layer and its space there.
    let cases = [
        (spaced("poly", 0), "poly", 0),
        (spaced("poly", -30), "poly", -30),
        (spaced("mcon", 0), "mcon", 0),
        (spaced("mcon", -30), "mcon", -30),
    ];
    for (k, (tech, layer, space)) in cases.iter().enumerate() {
        assert_eq!(layer_space(tech, layer, layer), Ok(*space), "case {k}");
        for start in [0, 60, 99, -99] {
            for up in [true, false] {
                let (first, second) = (square(layer, 0), square(layer, start));
                let (first, second) = if up {
                    (first.to_vec(), second.to_vec())
                } else {
                    (turned(&first), turned(&second))
                };
                let found = apart(tech, &first, &second, least, up, &unjoined, &[], &[]);
                let every = apart_every_pair(tech, &first, &second, least, up, &unjoined, &[], &[]);
                assert_eq!(found, every, "case {k} at {start} up {up}");
                assert_eq!(found, Ok(0), "case {k} at {start} up {up}");
            }
        }
    }
}

#[test]
fn two_arrays_one_above_the_other_read_the_pairs_at_their_seam_alone() {
    // Two arrays of forty by forty squares of m1, one 100 nm above the
    // other: the search asks `joined` of the pairs that it reads, each
    // square of the lower array's top row with the one above it, where
    // reading every pair asked it of 1600 times 1600; and beside each
    // other, turned, the same. The move is as reading every pair asks it.
    let tech = sky130(|_| {});
    let least = LeastRows::default();
    let s = layer_space(&tech, "m1", "m1").expect("m1's space");
    let array = |from: i64| -> Vec<Shape<'static>> {
        (0..40)
            .flat_map(|row| {
                (0..40).map(move |column| {
                    let (x, y) = (400 * column, from + 400 * row);
                    shape("m1", x, y, x + 100, y + 100, "n")
                })
            })
            .collect()
    };
    // The lower array's top row ends at 15.7 um.
    let (lower, upper) = (array(0), array(15_800));
    for up in [true, false] {
        let (first, second) = if up {
            (lower.clone(), upper.clone())
        } else {
            (turned(&lower), turned(&upper))
        };
        let read = std::cell::Cell::new(0usize);
        let counted = |_: usize, _: usize| {
            read.set(read.get() + 1);
            false
        };
        let found = apart(&tech, &first, &second, least, up, &counted, &[], &[]);
        assert_eq!(read.get(), 40, "pairs read, up {up}");
        let unjoined = |_: usize, _: usize| false;
        let every = apart_every_pair(&tech, &first, &second, least, up, &unjoined, &[], &[]);
        assert_eq!(found, every, "up {up}");
        // The upper array's bottom row stands 100 nm above the lower's
        // top row: m1's space less that.
        assert!(s > 100, "m1's space, {s}");
        assert_eq!(found, Ok(s - 100), "up {up}");
    }
}

#[test]
fn wide_zones_blocks_other_and_attached_on_whole_and_halo() {
    // gf180mcuD m5 (WHOLE): raw 34.5 um MIM top plate and corner pad
    // protruding 30 nm left toward bot's widened m5 strip (595 nm vs 600 nm).
    let gf = gf180(|_| {});
    let plate = shape("m5", -16_910, 31_490, 16_910, 65_210, "top");
    let stub = shape("m5", 16_910, 48_000, 17_500, 49_000, "top");
    let m4_wide = shape("m4", 0, 0, 12_000, 12_000, "p");
    let zones = wide_zones(&gf, &[plate, stub, m4_wide]).unwrap();
    // m4 is WideStubs::Region, so only m5 produces a zone.
    assert_eq!(zones.len(), 1);
    let z = &zones[0];
    assert_eq!((z.layer(), z.net(), z.space()), ("m5", "top", 600));
    assert!(z.has_member(&plate.rect));
    assert!(z.has_member(&stub.rect));
    assert!(z.touches(&Rect::new(-16_940, 31_435, -16_500, 31_880)));
    // blocks_other checks existing held stub edges at 595 vs 600 nm.
    assert!(z.blocks_other(&Rect::new(18_095, 48_000, 18_600, 49_000)));
    assert!(!z.blocks_other(&Rect::new(18_100, 48_000, 18_600, 49_000)));
    // blocks_attached checks the 30 nm proud corner pad against bot's strip.
    let pad = Rect::new(-16_940, 31_435, -16_500, 31_880);
    let bot_595 = Rect::new(-17_560, 31_000, -17_535, 65_700);
    let bot_600 = Rect::new(-17_560, 31_000, -17_540, 65_700);
    assert!(z.blocks_attached(&[pad], &[], &[bot_595]));
    assert!(!z.blocks_attached(&[pad], &[], &[bot_600]));
    // A pad wholly inside the plate exposes no new edge.
    let inside = Rect::new(-16_800, 32_000, -16_400, 32_400);
    assert!(!z.blocks_attached(&[inside], &[], &[bot_595]));

    // sky130A m3 (HALO): attached pad clipped to 400 nm halo and measured
    // against other metal outside pdk_halo.
    let sky = sky130(|_| {});
    let sky_plate = shape("m3", -4_000, -4_000, 0, 0, "p");
    let sky_stub = shape("m3", 0, -500, 450, 0, "p");
    let sky_zones = wide_zones(&sky, &[sky_plate, sky_stub]).unwrap();
    assert_eq!(sky_zones.len(), 1);
    let sz = &sky_zones[0];
    // Tip of a pad past the 400 nm halo (at x = 450..600) is not held.
    let tip_pad = Rect::new(400, -500, 600, 0);
    let past_halo_other = Rect::new(910, -500, 1_400, 0); // 310 nm from tip, 510 nm from halo
    assert!(!sz.blocks_attached(&[tip_pad], &[], &[past_halo_other]));
    // Side inside halo (x = 0..400) IS held to 400 nm outside pdk_halo.
    let halo_pad = Rect::new(-100, -500, 350, 50);
    let outside_pdk_390 = Rect::new(95, 440, 450, 1_400); // 390 nm above y = 50, extends past pdk_halo x = 400
    assert!(sz.blocks_attached(&[halo_pad], &[], &[outside_pdk_390]));
    // Island whose bottom edge lies wholly inside pdk_halo is skipped, matching
    // sky130A's m3.3c deck (`other_metal_is_measured_outside_the_pdks_halo_as_the_deck_does`).
    assert!(!sz.blocks_other(&Rect::new(95, 390, 395, 1_390)));
    assert!(sz.blocks_other(&Rect::new(95, 390, 405, 1_390)));

    // Exact 3.000 um plate has an empty pre-pass `pdk_halo`, but adding a 5 nm
    // strip along its top edge activates the strict opening (`> 3.000 um`) and
    // its `pdk_halo`, masking an island corner that `wide_stubs` passes.
    let exact_plate = shape("m3", -4_000, -3_000, 0, 0, "p");
    let exact_zones = wide_zones(&sky, &[exact_plate]).unwrap();
    assert_eq!(exact_zones.len(), 1);
    let widen_top = Rect::new(-4_000, 0, 125, 5);
    let masked_island = Rect::new(300, 300, 600, 850);
    assert_eq!(
        wide_stubs(
            &sky,
            &[
                exact_plate,
                shape("m3", -4_000, 0, 125, 5, "p"),
                shape("m3", 300, 300, 600, 850, "q"),
            ],
        )
        .unwrap(),
        []
    );
    assert!(!exact_zones[0].blocks_attached(&[widen_top], &[], &[masked_island]));
}

#[test]
fn wide_piece_reports_carry_members_region_and_all_edge_owners() {
    let gf = gf180(|_| {});
    let shapes = [
        shape("m5", 0, 0, 6_000, 12_000, "p"),
        shape("m5", 6_000, 0, 12_000, 12_000, "p"),
        shape("m5", 12_000, 5_500, 13_000, 6_500, "p"),
        shape("m5", 12_200, 5_600, 13_000, 6_400, "p"),
        shape("m5", 13_520, 5_250, 14_120, 6_750, "q"),
    ];
    let reports = wide_piece_reports(&gf, &shapes).unwrap();
    assert_eq!(reports.len(), 1);
    assert_eq!(reports[0].members, vec![0, 1, 2, 3]);
    assert_eq!(reports[0].region, vec![Rect::new(0, 0, 12_000, 12_000)]);
    assert!(reports[0].findings.iter().all(|f| f.other == 4));
    // The shared violating tip edge reports both overlapping stubs regardless of order.
    assert!(
        reports[0].findings.iter().any(|f| f.stubs == vec![2, 3]),
        "{:?}",
        reports[0].findings
    );

    // Left-facing stub whose ONLY violating edge is its left vertical tip
    // (`[x, x]` where the stub starts at `x`) is found by both `wide_stubs`
    // and `wide_piece_reports`, matching its horizontal reflection, and
    // `WideZone::touches` detects edge-only contact on the left side of a plate.
    let plate = Rect::new(0, 0, 12_000, 12_000);
    let stub = Rect::new(-1_000, 5_000, 0, 7_000);
    let other = Rect::new(-2_000, 5_700, -1_520, 6_300); // 520 nm left of tip, >= 872 nm from top/bottom
    let zones = wide_zones(
        &gf,
        &[Shape {
            layer: "m5",
            rect: plate,
            net: "p",
        }],
    )
    .unwrap();
    assert!(zones[0].touches(&stub));
    for reflect in [false, true] {
        let tx = |r: Rect| {
            if reflect {
                Rect::new(-r.x1, r.y0, -r.x0, r.y1)
            } else {
                r
            }
        };
        let case = [
            Shape {
                layer: "m5",
                rect: tx(plate),
                net: "p",
            },
            Shape {
                layer: "m5",
                rect: tx(stub),
                net: "p",
            },
            Shape {
                layer: "m5",
                rect: tx(other),
                net: "q",
            },
        ];
        let found = wide_stubs(&gf, &case).unwrap();
        assert_eq!(found.len(), 1, "reflect={reflect}");
        assert_eq!(
            (found[0].stub, found[0].other, found[0].squared),
            (1, 2, 520 * 520)
        );
        let reps = wide_piece_reports(&gf, &case).unwrap();
        assert_eq!(reps.len(), 1, "reflect={reflect}");
        assert_eq!(reps[0].findings.len(), 1, "reflect={reflect}");
        assert_eq!(reps[0].findings[0].stubs, vec![1]);
        assert_eq!(reps[0].findings[0].other, 2);
    }
}
