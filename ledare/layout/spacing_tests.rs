//! What spacing_test.py and the spacing's callers' tests, which reach the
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
