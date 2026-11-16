//! Coverage geometry, crossing classification and arithmetic boundaries.

use super::*;

// Equal coverage: one 2,000 × 1,000 nm gate per member. M1 ends before the
// axis and M2 starts at x=260; the routing crosses only M2.
fn placed_gates() -> Vec<Gate> {
    pair([
        Rect::new(-2260, 4040, -260, 5040),
        Rect::new(260, 4040, 2260, 5040),
    ])
}

fn placed_with_shares(
    f: &Footprint,
    variable: &str,
    bounds: (i64, i64),
    old_width: i64,
    equal: bool,
) -> (i128, Rect) {
    let mut c = Constraints::new(5, &[], metric::Native);
    between(&mut c, variable, bounds.0, bounds.1);
    c.objective.insert(variable.into(), 1);
    c.ties.push(variable.into());
    let gates = placed_gates();
    let old = Shape::new("m3", Rect::new(-260 - old_width, 4040, -260, 5040), "old");
    if equal {
        let crossing = crossing_shape(&mut c, f, &gates)
            .unwrap()
            .expect("a fixed overlap on one axis");
        covered_equally(
            &mut c,
            0,
            "e",
            &["M1".into(), "M2".into()],
            &gates,
            &[crossing],
            std::slice::from_ref(&old),
            100_000,
        )
        .unwrap();
    }
    let point = solved(&mut c);
    let drawn = f.shape(&point).unwrap();
    if equal {
        check_kept_off(&gates, &[(f.owner.clone(), drawn.clone())], &[old]).unwrap();
    }
    (point[variable], drawn.rect)
}

#[test]
fn a_column_ending_inside_the_band_matches_its_clamped_overlap_at_x_310() {
    let column = footprint(
        "rise",
        "m3",
        [Expr::new("c", -140), Expr::new("c", 140)],
        [fixed(4500), fixed(7000)],
    );
    let gates = placed_gates();
    // Its vertical overlap is min(7000,5040)-max(4500,4040)=540.
    // M1 already has 120*1000 / 2,000,000 = 6% coverage. M2 must
    // have 5..7%: 100,000 <= 540*(x+140-260) <= 140,000 on entry.
    // Thus x >= 120+100,000/540 = 305.185..., snapped up to 310.
    let legal: Vec<i64> = (0..=3000)
        .step_by(5)
        .filter(|&x| {
            let area = overlap(gates[1].channel, Rect::new(x - 140, 4500, x + 140, 7000));
            (area - 120_000).abs() * 100 <= 2_000_000
        })
        .collect();
    // The other legal interval is the symmetric exit of the column.
    assert_eq!(
        legal,
        (310..=375)
            .step_by(5)
            .chain((2145..=2210).step_by(5))
            .collect::<Vec<_>>()
    );
    assert_eq!(placed_with_shares(&column, "c", (0, 3000), 120, false).0, 0);
    let (x, drawn) = placed_with_shares(&column, "c", (0, 3000), 120, true);
    assert_eq!(x, 310);
    // 190 nm × 540 nm = 102,600 nm², or 5.13%; 0.87% below M1.
    assert_eq!(overlap(gates[1].channel, drawn), 190 * 540);
    assert_eq!(overlap(gates[0].channel, drawn), 0);
}

#[test]
fn a_track_matches_fourteen_percent_coverage_at_y_3890() {
    let track = footprint(
        "track",
        "m3",
        [fixed(-200), fixed(3000)],
        [Expr::new("t", 0), Expr::new("t", 280)],
    );
    let gates = placed_gates();
    // M1's old strip covers 280*1000 / 2,000,000 = 14%. A track
    // crossing all 2000 nm of M2 needs 130..150 nm of its 1000 nm
    // height: 13..15%. Entering from below, y+280-4040 >= 130,
    // so y >= 3890. On exit, 5040-y is again 130..150.
    let legal: Vec<i64> = (3000..=6000)
        .step_by(5)
        .filter(|&y| {
            let area = overlap(gates[1].channel, Rect::new(-200, y, 3000, y + 280));
            (area - 280_000).abs() * 100 <= 2_000_000
        })
        .collect();
    assert_eq!(
        legal,
        (3890..=3910)
            .step_by(5)
            .chain((4890..=4910).step_by(5))
            .collect::<Vec<_>>()
    );
    assert_eq!(
        placed_with_shares(&track, "t", (3000, 6000), 280, false).0,
        3000
    );
    let (y, drawn) = placed_with_shares(&track, "t", (3000, 6000), 280, true);
    assert_eq!(y, 3890);
    assert_eq!(overlap(gates[1].channel, drawn), 2000 * 130);
    assert_eq!(overlap(gates[0].channel, drawn), 0);
}

#[test]
fn an_unbounded_crossing_rounds_its_off_grid_reach_outward() {
    let gates = pair([Rect::new(0, 0, 500, 1000), Rect::new(1000, 0, 1500, 1000)]);
    let column = footprint(
        "col",
        "m2",
        [Expr::new("p.x", -100), Expr::new("p.x", 100)],
        [fixed(-500), fixed(1500)],
    );
    for direction in [1, -1] {
        let mut c = Constraints::new(5, &[], metric::Native);
        // Neither direction has a placement bound: the domain must use
        // ceil(100001/5)*5 = 100005 nm, rather than a supplied bound.
        assert_eq!(c.between("$zero", "p.x").unwrap(), (None, None));
        let crossed = crossing_shape(&mut c, &column, &gates).unwrap().unwrap();
        covered_equally(
            &mut c,
            0,
            "e",
            &["M1".into(), "M2".into()],
            &gates,
            &[crossed],
            &[],
            100_001,
        )
        .unwrap();
        c.objective.insert("p.x".into(), direction);
        // At either extreme the column covers neither gate: 0% = 0%.
        // Minimising x reaches -100005; minimising -x reaches +100005.
        assert_eq!(solved(&mut c)["p.x"], -i128::from(direction) * 100_005);
    }
}

#[test]
fn reversed_members_keep_the_physical_gap_and_the_option_at_its_bound() {
    let req = equal_request(Coverage::NONE);
    let channels = [Rect::new(1000, 0, 1500, 1000), Rect::new(0, 0, 500, 1000)];
    let column = footprint(
        "col",
        "m2",
        [Expr::new("p.x", -100), Expr::new("p.x", 100)],
        [fixed(-500), fixed(1500)],
    );
    for (lower, minimum) in [(-100, -100), (400, 600)] {
        let mut c = Constraints::new(5, &[("$row.r", 0)], metric::Native);
        c.add("$zero", "p.x", lower, "col's lower bound", &[], "")
            .unwrap();
        let kept = keep(
            &req,
            &mut c,
            channels,
            std::slice::from_ref(&column),
            Some(0),
        )
        .unwrap();
        assert!(kept.ruled_out.is_none());
        let banded = bands(&kept.gates);
        let (band, members) = banded.iter().next().unwrap();
        assert_eq!(banded.len(), 1);
        assert_eq!((band.row.as_str(), band.y0, band.y1), ("$row.r", 0, 1000));
        // Physical order is M2:[0,500], M1:[1000,1500], despite the
        // statement's M1/M2 order. The sole gap admits centres 600..900.
        assert_eq!(
            members
                .iter()
                .map(|g| g.member.as_str())
                .collect::<Vec<_>>(),
            ["M2", "M1"]
        );
        // At the other bound, x>=-100 and the left option x<=-100
        // meet at equality. Propagation must leave that legal option.
        c.ties.push("p.x".into());
        assert_eq!(solved(&mut c)["p.x"], minimum);
    }
}

#[test]
fn supplied_crossings_allow_equal_coverage_only_for_the_named_shape() {
    let req = equal_request(Coverage::EQUAL);
    let shapes: Vec<_> = finger(Rect::new(0, 0, 500, 1000), "d1")
        .into_iter()
        .chain(finger(Rect::new(1000, 0, 1500, 1000), "d2"))
        .collect();
    let column = footprint(
        "col",
        "m2",
        [Expr::new("p.x", -100), Expr::new("p.x", 100)],
        [fixed(-500), fixed(1500)],
    );
    let track = footprint(
        "trk",
        "m1",
        [fixed(-500), fixed(2000)],
        [Expr::new("q.y", -100), Expr::new("q.y", 100)],
    );
    let crossing = Crossing {
        owner: "col".into(),
        layer: "m2".into(),
        band: Band {
            statement: "e".into(),
            row: "$zero".into(),
            y0: 0,
            y1: 1000,
            frame: "$zero".into(),
        },
    };
    // Both shapes geometrically cross the band, but discovery admits only
    // the column. An empty set instead makes both shapes keep off.
    for listed in [BTreeSet::new(), BTreeSet::from([crossing])] {
        let mut c = Constraints::new(5, &[], metric::Native);
        between(&mut c, "p.x", 0, 2000);
        between(&mut c, "q.y", 0, 2000);
        let kept = kept_off(
            &req,
            &req.graph,
            &mut c,
            &[column.clone(), track.clone()],
            &shapes,
            &Ordered::new(),
            &Ordered::new(),
            &Ordered::new(),
            Some(&listed),
            &Tech::new(req.rules.clone()).unwrap(),
        )
        .unwrap();
        assert_eq!(kept.crossed, listed);
        assert!(kept.ruled_out.is_none());
        c.ties = vec!["p.x".into(), "q.y".into()];
        let at = solved(&mut c);
        // A listed column may cover 5*1000/500000=1% of M1 at x=595;
        // otherwise its left edge must reach 500, hence x=600.
        assert_eq!(at["p.x"], if listed.is_empty() { 600 } else { 595 });
        // The unlisted track must stand above: y-100>=1000, y>=1100.
        // Reclassifying it as equal would admit y=0 (10% on each gate).
        assert_eq!(at["q.y"], 1100);
    }
}

#[test]
fn measured_shares_use_the_union_and_compare_each_conductor_separately() {
    let gates = pair([Rect::new(0, 0, 500, 1000), Rect::new(1000, 0, 1500, 1000)]);
    let old = Shape::new("m1", Rect::new(0, 0, 500, 100), "old");
    let wire = Shape::new("m1", Rect::new(1000, 0, 1500, 100), "wire");
    // Each union covers 500*100 / 500,000 = 10%, even when the
    // same rectangle is supplied as both existing and routed metal.
    check_kept_off(
        &gates,
        &[("wire".into(), wire.clone())],
        &[old.clone(), wire],
    )
    .unwrap();
    let unequal = Shape::new("m2", Rect::new(1000, 0, 1500, 20), "wire");
    // m1 still matches; m2 covers 2% of M2 and 0% of M1.
    let text = refused_text(check_kept_off(
        &gates,
        &[("wire".into(), unequal)],
        &[old, Shape::new("m1", Rect::new(1000, 0, 1500, 100), "wire")],
    ));
    assert!(
        text.contains("m2 over 2 % of M2's, 0 % of M1's gate area, 2 % apart"),
        "{text}"
    );
}

#[test]
fn a_post_solve_fill_may_touch_a_kept_off_gate_but_may_not_overlap_it() {
    let mut gates = pair([Rect::new(0, 0, 500, 1000), Rect::new(1000, 0, 1500, 1000)]);
    for gate in &mut gates {
        gate.coverage = "none".into();
    }
    let fill = |x| {
        (
            "fill".into(),
            Shape::new("m1", Rect::new(x, 900, 600, 1100), "x"),
        )
    };
    // At x=500 intersection width is zero. At 499 it is 1*100 nm².
    check_kept_off(&gates, &[fill(500)], &[]).unwrap();
    check_kept_off(
        &gates,
        &[(
            "gate poly".into(),
            Shape::new("poly", gates[0].channel, "g"),
        )],
        &[],
    )
    .unwrap();
    // A via1 cut over the whole of M1's gate is no metal over it: the
    // check counts the layers that the matching test counts as covering
    // a gate (`COVERING`, li, m1 to m5 and capm), and a cut layer is none
    // of them, so the cut is accepted where m1 a nm into the gate is not.
    check_kept_off(
        &gates,
        &[(
            "$pad_join:a".into(),
            Shape::new("via1", gates[0].channel, "x"),
        )],
        &[],
    )
    .unwrap();
    let text = refused_text(check_kept_off(&gates, &[fill(499)], &[]));
    assert!(text.contains("fill (m1, x)"), "{text}");
    assert!(text.contains("stands over M1's gate"), "{text}");
    assert!(
        text.contains("the lowering draws it after the solve"),
        "{text}"
    );
}

#[test]
fn a_crossing_place_just_below_one_grid_step_is_refused_and_one_step_is_legal() {
    let req = equal_request(Coverage::EQUAL);
    let channels = [Rect::new(0, 0, 500, 1000), Rect::new(1000, 0, 1500, 1000)];
    // A 496 nm column inside a 500 nm gate has edge events at 0 and
    // 500-496=4 nm: less than the 5 nm placement grid. At width 495
    // those events are exactly one step apart.
    for width in [496, 495] {
        let column = footprint(
            "col",
            "m2",
            [Expr::new("p.x", 0), Expr::new("p.x", width)],
            [fixed(-500), fixed(1500)],
        );
        let mut c = Constraints::new(5, &[], metric::Native);
        between(&mut c, "p.x", 0, 2000);
        c.ties.push("p.x".into());
        let kept = keep(&req, &mut c, channels, &[column], None);
        if width == 496 {
            assert_eq!(
                refused_text(kept),
                "e: col (m2, x), over the gates of M1 and M2 from y = 0 to 1 um: 4 nm from x = 0 um to x = 0.004 um, where its edges meet a gate's, less than the 5 nm grid on which the solve places it"
            );
        } else {
            assert_eq!(kept.unwrap().gates.len(), 2);
            // At x=495, 5*1000/500,000=1% of M1 and none of M2 is
            // covered: the tolerance admits it. At x=490 the share is 2%.
            assert_eq!(solved(&mut c)["p.x"], 495);
        }
    }
}

#[test]
fn equal_coverage_needs_one_grid_square_of_gate_area() {
    let req = equal_request(Coverage::EQUAL);
    for height in [4, 5] {
        let mut c = Constraints::new(5, &[], metric::Native);
        // 5*4=20 < 25 nm², whereas 5*5=25 is one countable square.
        let channels = [Rect::new(0, 0, 5, height), Rect::new(1000, 0, 1005, height)];
        let found = keep(&req, &mut c, channels, &[], None);
        if height == 4 {
            assert_eq!(
                refused_text(found),
                "e: M1's and M2's gates each less than a 5 nm grid square in area, which the solve's shares count"
            );
        } else {
            assert_eq!(found.unwrap().gates.len(), 2);
            // No covering conductor: each member's measured share is 0/25.
            check_kept_off(&pair(channels), &[], &[]).unwrap();
            solved(&mut c);
        }
    }
}

#[test]
fn a_gate_edge_off_the_grid_that_a_column_may_cross_is_refused_and_one_on_it_lowers() {
    // Two matched one-finger MOSFETs that ask for no unrelated conductors,
    // 1000 nm tall, M2 at x = 1000 to 1500, and another net's m2 column,
    // 200 nm wide at p.x, 0 <= p.x <= 2000, across their row. It may cross
    // a gate's edge by as much of its member's 1 % as is left, a depth that
    // the solve holds on the 5 nm grid from the edge; its options, in
    // order: left of M1, between M1 and M2 (right of M1, left of M2), and
    // right of M2.
    let req = pair_request(NC, None);
    let m2 = Rect::new(1000, 0, 1500, 1000);
    let column = footprint(
        "col",
        "m2",
        [Expr::new("p.x", -100), Expr::new("p.x", 100)],
        [fixed(-500), fixed(1500)],
    );
    let kept = |m1: Rect, c: &mut Constraints<metric::Native>| {
        between(c, "p.x", 0, 2000);
        c.ties.push("p.x".into());
        keep(&req, c, [m1, m2], std::slice::from_ref(&column), None)
    };
    // M1 at x = 1 to 502: both edges off the grid, though the terms that
    // they add to M1's budget, 1000 * 1 and 1000 * 502 nm2, are multiples
    // of 5. At p.x = 600 the
    // column covers 2 * 1000 = 2,000 nm2 of M1, within its 1 % of
    // 501,000, and none of M2, so a layout exists. But a crossing's depth
    // stands on the grid, so the rows would count the crossing left of
    // M1, which the column doesn't make, 5 - 1 nm deep, and the one right
    // of it at x = 500 wherever the column stood: 1,000 * 4 + 1,000 * 2 =
    // 6,000 nm2, past M1's 5,010, a conflict where a layout exists. The
    // first crossing that the options make, left of M1, is refused at
    // M1's left edge.
    let mut c = Constraints::new(5, &[], metric::Native);
    assert_eq!(
        refused_text(kept(Rect::new(1, 0, 502, 1000), &mut c)),
        "no unrelated conductors over M1/M2: col (m2, x) left of M1's gate at x = 0.001 to 0.502 um: the edge at x = 0.001 um, off the 5 nm grid on which the solve holds how deep the routing crosses it"
    );
    // M1 at x = 0 to 501: its left edge on the grid, its right edge off
    // it, which the column, beyond it, crosses the other way: refused
    // there, at the option between M1 and M2, as an edge that the column
    // leaves is held as one that it enters.
    let mut c = Constraints::new(5, &[], metric::Native);
    assert_eq!(
        refused_text(kept(Rect::new(0, 0, 501, 1000), &mut c)),
        "no unrelated conductors over M1/M2: col (m2, x) right of M1's gate at x = 0 to 0.501 um: the edge at x = 0.501 um, off the 5 nm grid on which the solve holds how deep the routing crosses it"
    );
    // M1 at x = 1 to 101: its 1 % of 100,000 nm2, 1,000 nm2, is 1 nm of
    // the column's 1,000 nm height, 0 on the 5 nm grid. A crossing of its
    // left edge as deep as that would stand from up(1) = 5 to down(1 + 0)
    // = 0, and one of its right edge from up(101) = 105 to down(101) =
    // 100: ranges of no point, contradictions of their own differences.
    // The edge is refused first, as at any depth.
    let mut c = Constraints::new(5, &[], metric::Native);
    assert_eq!(
        refused_text(kept(Rect::new(1, 0, 101, 1000), &mut c)),
        "no unrelated conductors over M1/M2: col (m2, x) left of M1's gate at x = 0.001 to 0.101 um: the edge at x = 0.001 um, off the 5 nm grid on which the solve holds how deep the routing crosses it"
    );
    // M1 at x = 0 to 500, on the grid: each member's 1 % is 5,000 nm2, 5
    // nm of the column's 1,000 nm height. The places where it covers at
    // most that of each gate, enumerated: right of M1's right edge less
    // 5 (p.x - 100 >= 495) and left of M2's left edge plus 5 (p.x + 100
    // <= 1005), or right of M2's right edge less 5 (p.x - 100 >= 1495).
    let m1 = Rect::new(0, 0, 500, 1000);
    let legal: Vec<i64> = (0..=2000)
        .step_by(5)
        .filter(|&x| {
            let drawn = Rect::new(x - 100, -500, x + 100, 1500);
            overlap(m1, drawn) * 100 <= 500_000 && overlap(m2, drawn) * 100 <= 500_000
        })
        .collect();
    assert_eq!(
        legal,
        (595..=905)
            .step_by(5)
            .chain((1595..=2000).step_by(5))
            .collect::<Vec<_>>()
    );
    let mut c = Constraints::new(5, &[], metric::Native);
    let found = kept(m1, &mut c).unwrap();
    assert!(found.ruled_out.is_none());
    // The least legal place, at which the column covers M1 by exactly its
    // 1 %: a budget held below it (`<`) would stand it at 600.
    let at = solved(&mut c);
    assert_eq!(at["p.x"], 595);
    let drawn = column.shape(&at).unwrap().rect;
    assert_eq!((overlap(m1, drawn), overlap(m2, drawn)), (5 * 1000, 0));
}

#[test]
fn a_track_crosses_a_rows_gate_edges_where_they_stand_on_the_grid_as_placed() {
    // M1 at x = 0 to 500 and M2 at 1000 to 1500, y = 0 to 1000, in a row
    // placed at y = 1, so their bottom and top stand 1 nm below and 999 nm
    // above the row; another net's m1 track along both, 200 nm tall at
    // q.y, 0 <= q.y <= 2000.
    let req = pair_request(NC, None);
    let channels = [Rect::new(0, 0, 500, 1000), Rect::new(1000, 0, 1500, 1000)];
    let track = footprint(
        "trk",
        "m1",
        [fixed(-500), fixed(2000)],
        [Expr::new("q.y", -100), Expr::new("q.y", 100)],
    );
    let kept = |c: &mut Constraints<metric::Native>| {
        between(c, "q.y", 0, 2000);
        c.ties.push("q.y".into());
        keep(&req, c, channels, std::slice::from_ref(&track), Some(1))
    };
    // Free, the row stands where the solve puts it, on the grid, so its
    // gates' edges stand 1 nm off it: refused at the first that the track
    // may cross, the bottom, named from the row.
    let mut c = Constraints::new(5, &[], metric::Native);
    assert_eq!(
        refused_text(kept(&mut c)),
        "no unrelated conductors over M1/M2: trk (m1, x) below M1 and M2's gates: the edge at $row.r - 0.001 um, off the 5 nm grid on which the solve holds how deep the routing crosses it"
    );
    // Pinned at y = 1, the row holds them at y = 0 and 1000, on the grid,
    // where an edge judged by its offset from the row alone would be
    // refused. Each member's 1 % is 5,000 nm2, 10 nm of its 500 nm width:
    // the track stands above them, from y = 1000 - 10 (q.y - 100 >= 990),
    // as below them it would stand at q.y <= 10 - 100, under 0. At q.y =
    // 1085 it would cover 15 * 500 = 7,500 nm2 of each.
    let legal: Vec<i64> = (0..=2000)
        .step_by(5)
        .filter(|&y| {
            let drawn = Rect::new(-500, y - 100, 2000, y + 100);
            channels
                .iter()
                .all(|&gate| overlap(gate, drawn) * 100 <= 500_000)
        })
        .collect();
    assert_eq!(legal, (1090..=2000).step_by(5).collect::<Vec<_>>());
    let mut c = Constraints::new(5, &[("$row.r", 1)], metric::Native);
    assert!(kept(&mut c).unwrap().ruled_out.is_none());
    let at = solved(&mut c);
    assert_eq!(at["q.y"], 1090);
    let drawn = track.shape(&at).unwrap().rect;
    for gate in channels {
        assert_eq!(overlap(gate, drawn), 10 * 500);
    }
}

#[test]
fn gate_edges_off_the_grid_that_no_crossing_crosses_are_accepted() {
    // M1 at x = 1 to 502, both its x edges off the grid, M2 at x = 1000
    // to 1500, both y = 0 to 1000; another net's m1 track along both,
    // 200 nm tall at q.y, 0 <= q.y <= 2000. The track may cross their
    // bottom or top, which stand on the grid, and never their x edges.
    let req = pair_request(NC, None);
    let channels = [Rect::new(1, 0, 502, 1000), Rect::new(1000, 0, 1500, 1000)];
    let track = footprint(
        "trk",
        "m1",
        [fixed(-500), fixed(2000)],
        [Expr::new("q.y", -100), Expr::new("q.y", 100)],
    );
    // M1's 1 % is 5,010 nm2, 10 nm of its 501 nm width; M2's 5,000 nm2,
    // 10 nm of its 500. The places where the track covers at most that of
    // each, enumerated: above them from y = 1000 - 10, as below them it
    // would stand at q.y <= 10 - 100, under 0.
    let legal: Vec<i64> = (0..=2000)
        .step_by(5)
        .filter(|&y| {
            let drawn = Rect::new(-500, y - 100, 2000, y + 100);
            overlap(channels[0], drawn) * 100 <= 501_000
                && overlap(channels[1], drawn) * 100 <= 500_000
        })
        .collect();
    assert_eq!(legal, (1090..=2000).step_by(5).collect::<Vec<_>>());
    let mut c = Constraints::new(5, &[], metric::Native);
    between(&mut c, "q.y", 0, 2000);
    c.ties.push("q.y".into());
    let found = keep(&req, &mut c, channels, std::slice::from_ref(&track), None).unwrap();
    assert!(found.ruled_out.is_none());
    let at = solved(&mut c);
    assert_eq!(at["q.y"], 1090);
    let drawn = track.shape(&at).unwrap().rect;
    assert_eq!(
        (overlap(channels[0], drawn), overlap(channels[1], drawn)),
        (10 * 501, 10 * 500)
    );
}

#[test]
fn a_column_crosses_a_frames_gate_edges_where_they_stand_on_the_grid_as_placed() {
    // M1 at x = 0 to 500 and M2 at 1000 to 1500, y = 0 to 1000, in a
    // frame placed at x = 1, so their x edges stand 1 nm left of 0, 500,
    // 1000 and 1500 from the frame; another net's m2 column across both,
    // 200 nm wide at p.x, 0 <= p.x <= 2000.
    let req = pair_request(NC, None);
    let channels = [Rect::new(0, 0, 500, 1000), Rect::new(1000, 0, 1500, 1000)];
    let column = footprint(
        "col",
        "m2",
        [Expr::new("p.x", -100), Expr::new("p.x", 100)],
        [fixed(-500), fixed(1500)],
    );
    let kept = |c: &mut Constraints<metric::Native>| {
        between(c, "p.x", 0, 2000);
        c.ties.push("p.x".into());
        keep_moved(
            &req,
            c,
            channels,
            std::slice::from_ref(&column),
            None,
            Some(1),
        )
    };
    // Free, the frame stands where the solve puts it, on the grid, so its
    // gates' edges stand 1 nm off it: refused at the first that the column
    // may cross, M1's left, named from the frame.
    let mut c = Constraints::new(5, &[], metric::Native);
    assert_eq!(
        refused_text(kept(&mut c)),
        "no unrelated conductors over M1/M2: col (m2, x) left of M1's gate at x = 0 to 0.5 um: the edge at $frame.f - 0.001 um, off the 5 nm grid on which the solve holds how deep the routing crosses it"
    );
    // Pinned at x = 1, the frame holds them at 0, 500, 1000 and 1500, on
    // the grid, where the column stands as without a frame
    // (`a_gate_edge_off_the_grid_that_a_column_may_cross_is_refused_and_one_on_it_lowers`'s
    // control): at p.x = 595, the least of the places, enumerated there,
    // where it covers at most 5 nm of each gate's 1,000 nm height.
    let mut c = Constraints::new(5, &[("$frame.f", 1)], metric::Native);
    assert!(kept(&mut c).unwrap().ruled_out.is_none());
    let at = solved(&mut c);
    assert_eq!(at["p.x"], 595);
    let drawn = column.shape(&at).unwrap().rect;
    assert_eq!(
        (overlap(channels[0], drawn), overlap(channels[1], drawn)),
        (5 * 1000, 0)
    );
}

#[test]
fn an_edge_off_the_grid_is_refused_before_a_crossings_depth_past_64_bits() {
    // M1 of two fingers: the first at x = x0 to x0 + 500 or 501, y = 0 to
    // 1000, beside M2 at x = 1000 to 1500; the second far off, from
    // (10^6, 10^6) to (2^60, 2^60), in a band of its own that the column
    // stays below. M1's 1 % of both fingers' area, over the first
    // finger's 1,000 nm height, is how deep the column may cross the first
    // finger's left edge: past the 64 bits in which the solve holds a
    // difference.
    let far = Rect::new(1_000_000, 1_000_000, 1 << 60, 1 << 60);
    let mut req = pair_request(NC, None);
    req.placed.shapes.extend(finger(far, "d1"));
    let column = footprint(
        "col",
        "m2",
        [Expr::new("p.x", -100), Expr::new("p.x", 100)],
        [fixed(-500), fixed(1500)],
    );
    let kept = |first: Rect| {
        let mut c = Constraints::new(5, &[], metric::Native);
        between(&mut c, "p.x", 0, 2000);
        let channels = [first, Rect::new(1000, 0, 1500, 1000)];
        keep(&req, &mut c, channels, std::slice::from_ref(&column), None)
    };
    // On the grid, at x = 0 to 500: the crossing left of M1 stands at most
    // that deep past the edge at 0, a difference that the solve can't
    // hold, refused at its bound, down to the grid.
    let side = BigInt::from((1_i64 << 60) - 1_000_000);
    let area = BigInt::from(500 * 1000) + &side * &side;
    let deep = area / 100 / 1000 / 5 * 5;
    assert!(deep > BigInt::from(i64::MAX));
    assert_eq!(
        refused_text(kept(Rect::new(0, 0, 500, 1000))),
        format!(
            "col (m2, x) left of M1's gate at x = 0 to 0.5 um: $zero - $crossing.0 >= -{deep} nm, past the 64 bits in which the solve holds a difference"
        )
    );
    // Off the grid, at x = 1 to 502, as in the task's example: the edge
    // is refused first, before the crossing's range is stated.
    assert_eq!(
        refused_text(kept(Rect::new(1, 0, 502, 1000))),
        "no unrelated conductors over M1/M2: col (m2, x) left of M1's gate at x = 0.001 to 0.502 um: the edge at x = 0.001 um, off the 5 nm grid on which the solve holds how deep the routing crosses it"
    );
}

#[test]
fn a_track_relative_to_a_pinned_row_requires_an_integral_grid_offset() {
    let req = equal_request(Coverage::EQUAL);
    let track = footprint(
        "trk",
        "m1",
        [fixed(-500), fixed(2000)],
        [Expr::new("q.y", -100), Expr::new("q.y", 100)],
    );
    for row in [1, 5] {
        let mut c = Constraints::new(5, &[("$row.r", row)], metric::Native);
        let channels = [Rect::new(0, 0, 500, 1000), Rect::new(1000, 0, 1500, 1000)];
        // q.y is on the global grid. q.y-row is integral in grid steps
        // exactly when the pinned row's offset is a multiple of 5.
        let found = keep(
            &req,
            &mut c,
            channels,
            std::slice::from_ref(&track),
            Some(row),
        );
        if row == 1 {
            assert_eq!(
                refused_text(found),
                "e: trk (m1, x), along the gates of M1 and M2 from x = 0 to 1.5 um: $row.r pinned at 0.001 um, off the 5 nm grid on which the solve places it"
            );
        } else {
            assert_eq!(found.unwrap().gates.len(), 2);
        }
    }
}

#[test]
fn measured_coverage_accepts_the_last_signed_128_bit_area_and_refuses_the_next() {
    let (low, high) = (i64::MIN, i64::MAX);
    let channel = Rect::new(low, low, 1, high);
    let gates = pair([channel, Rect::new(-2, -2, -1, -1)]);
    let left = Shape::new("m1", Rect::new(low, low, 0, high), "x");
    for top in [-1, 0] {
        let right = Shape::new("m1", Rect::new(0, low, 1, top), "x");
        // Two disjoint rectangles: 2^63*(2^64-1) plus (2^63-1)
        // is exactly 2^127-1 nm². Raising the second top by 1 nm
        // adds one square nm, crossing the rules' signed i128 limit.
        let expected = (BigInt::one() << 127usize) + BigInt::from(top);
        let shapes = [left.clone(), right];
        let on: Vec<&Shape> = shapes.iter().collect();
        let measured = covered_area("e", "M1", "m1", &[channel], &on);
        let checked = check_kept_off(&gates, &[], &shapes);
        let mut c = Constraints::new(5, &[], metric::Native);
        let constructed = covered_equally(
            &mut c,
            0,
            "e",
            &["M1".into(), "M2".into()],
            &gates,
            &[],
            &shapes,
            100_000,
        );
        if top == -1 {
            assert_eq!(measured.unwrap(), expected);
            // M1 is missing only 2^63 nm² of a >2^127 nm² channel;
            // M2 is entirely in the left rectangle. Their spread <1%.
            checked.unwrap();
            constructed.unwrap();
        } else {
            let words = format!(
                "e: M1's gate at {channel}: its area under m1, past the 128 bits in which the rules measure an area"
            );
            assert_eq!(refused_text(measured), words);
            assert_eq!(refused_text(checked), words);
            assert_eq!(refused_text(constructed), words);
        }
    }
}

#[test]
fn coverage_larger_than_64_bits_still_distinguishes_half_from_zero() {
    let gates = pair([
        Rect::new(0, 0, 1 << 32, 1 << 31),
        Rect::new(0, (1 << 31) + 1000, 1 << 32, (1 << 32) + 1000),
    ]);
    // Each gate is 2^32*2^31 = 2^63 nm². With nothing over them both
    // shares are zero; a 2^31*2^31 rectangle covers exactly half of M1.
    check_kept_off(&gates, &[], &[]).unwrap();
    let half = Shape::new("m1", Rect::new(0, 0, 1 << 31, 1 << 31), "x");
    let text = refused_text(check_kept_off(&gates, &[], &[half]));
    assert!(
        text.starts_with("e: m1 over 50 % of M1's, 0 % of M2's gate area, 50 % apart"),
        "{text}"
    );
}

#[test]
fn fixed_coverage_conflicts_and_large_half_areas_are_not_lost() {
    let gates = pair([Rect::new(0, 0, 500, 1000), Rect::new(1000, 0, 1500, 1000)]);
    let mut c = Constraints::new(5, &[], metric::Native);
    let members = ["M1".into(), "M2".into()];
    let old = Shape::new("m2", gates[0].channel, "x");
    covered_equally(&mut c, 0, "e", &members, &gates, &[], &[old], 100_000).unwrap();
    // No moving conductor can repair the fixed 100%-versus-0% spread.
    assert!(matches!(c.solve(), Err(Error::Constraint { .. })));
    let big = i64::MAX - 1000;
    let gates = pair([
        Rect::new(-big, -big, big, big),
        Rect::new(-1000, -1000, -500, -500),
    ]);
    let half = Shape::new("m1", Rect::new(-big, -big, big, 0), "x");
    let req = pair_request(NC, None);
    let mut shapes: Vec<_> = finger(gates[0].channel, "d1")
        .into_iter()
        .chain([half.clone()])
        .collect();
    let (groups, own) = intent_groups(&req);
    let (area, fixed_area) = intent_gates(
        &groups,
        &own,
        &shapes,
        &statements::mosfets(&req.circuit.module),
        &mut Vec::new(),
        &|m, r| gate(m, *r).at,
    )
    .unwrap();
    // Whole gate 4*b² exceeds i128; its half 2*b² still fits exactly.
    let square = BigInt::from(big).pow(2);
    assert_eq!(*area.get("M1").unwrap(), 4 * &square);
    assert_eq!(*fixed_area.get("M1").unwrap(), 2 * &square);
    // Absent M2 contributes no covered area; M1's half fits i128.
    covered_equally(
        &mut Constraints::new(5, &[], metric::Native),
        0,
        "e",
        &members,
        &gates[..1],
        &[],
        std::slice::from_ref(&half),
        100_001,
    )
    .unwrap();
    shapes.push(Shape::new("m1", Rect::new(-big, 0, big, big), "x"));
    let text = refused_text(intent_gates(
        &groups,
        &own,
        &shapes,
        &statements::mosfets(&req.circuit.module),
        &mut Vec::new(),
        &|m, r| gate(m, *r).at,
    ));
    assert!(
        text.contains("its area under other nets' conductors, past the 128 bits"),
        "{text}"
    );
    let text = refused_text(check_kept_off(&gates, &[], &[half]));
    assert!(
        text.starts_with("e: m1 over 100 % of M2's, 50 % of M1's gate area, 50 % apart"),
        "{text}"
    );
}

#[test]
fn clamping_preserves_a_free_bottom_and_a_band_offset_past_64_bits() {
    let mut c = Constraints::new(5, &[], metric::Native);
    between(&mut c, "v.y", -600, 0);
    let gates = pair([Rect::new(0, 0, 500, 1000), Rect::new(1000, 0, 1500, 1000)]);
    let col = footprint(
        "col",
        "m2",
        [Expr::new("p.x", -100), Expr::new("p.x", 100)],
        [Expr::new("v.y", 0), fixed(1500)],
    );
    let crossed = crossing_shape(&mut c, &col, &gates).unwrap().unwrap();
    // Every allowed bottom is <=0, so the overlap is always 1000 nm.
    assert!(crossed.spans.iter().all(|s| s.3 == 1000));
    assert_eq!(crossed.spans.len(), 2);
    let gap = footprint(
        "gap",
        "m1",
        [fixed(600), fixed(900)],
        [Expr::new("q.y", -100), Expr::new("q.y", 100)],
    );
    assert!(
        crossing_shape(&mut c, &gap, &gates)
            .unwrap()
            .unwrap()
            .spans
            .is_empty()
    );
    for row in [-9_223_372_036_854_775_000, -9_223_372_036_854_770_000] {
        let shape = Shape::new("diff", gates[0].channel, "");
        let mut rows = Ordered::new();
        rows.insert(shape, "$row.r".into());
        let mut at = Ordered::new();
        at.insert("$row.r".into(), row);
        let mut g = gates[0].clone();
        g.at = gate_at(&g.member, &g.channel, &rows, &Ordered::new(), &at);
        let held_bands = bands(&[g]);
        let band = held_bands.iter().next().unwrap().0;
        // Absolute 0..1000 becomes -row..1000-row, past i64::MAX.
        assert_eq!(
            (band.y0, band.y1),
            (-i128::from(row), 1000 - i128::from(row))
        );
        let crossing = crossing_of(&col, band);
        assert_eq!(
            results::band_unheld(&BTreeSet::from([crossing])).is_some(),
            row == -9_223_372_036_854_775_000
        );
    }
}
