// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Tests of two rows' gate straps of one wire that the expansion joins on
//! one via by a reach (reaching.rs; proposals/shared_via_any_offset.md, step
//! 3), each diagram placed on real rows, expanded, and where the rule takes
//! the pair, lowered and its joint held to joints.rs' checks: which join
//! keeps the via, by the wire's stops, with a column beside both joins, one
//! on each side and an edge's pin; a third strap beside the pair; the
//! stated cuts that the kept via takes and draws; the grid points on each
//! side of what two vias need; a reaching strap alone marked; and the
//! symmetry statements whose images reach the same way, and those that
//! don't, which keep today's refusal. The expansion's own tests hold the
//! rest of the rule on moved straps (stick/expansion's reach_tests.rs).

use cell_rust_proto::ledare::Shape;
use expansion_cases::joints::{self, R};
use expansion_cases::reaching::{self, assert_joint, diagram, joint, straps, turns};
use expansion_cases::{LoweredFixture, PDKS, PlacedFixture};
use placed_rust_proto::ledare::rows::{Rows, Uncontacted};

/// The column of "g" to the top edge, its pin.
const COLUMN: &str = "                c := column(\"g\", to = \"top\", pin = True),\n";

/// The track `t` of the wire `wire`.
fn track(wire: &str) -> String {
    format!("                t := track({wire}),\n")
}

/// The wire of the downstream latch's output, a column beside both joins,
/// before them.
const LATCH: &str = "wire(\"g\", c, gate(upper, \"g\"), gate(lower, \"g\"))";

/// A device of a block: its name, its gate's net and its length in nm.
type Device = (&'static str, &'static str, i64);

/// Two rows' devices, each its spacer before its gate's device: the upper
/// row's `MSA MG1`, the lower one's `MSB MG0`, the strap of the row whose
/// spacer is the longer standing `offset` nm right of the other's, the
/// upper one's where `upper_right`.
fn two_rows(offset: i64, upper_right: bool) -> Vec<(&'static str, &'static str, i64)> {
    let (a, b) = if upper_right {
        (500 + 2 * offset, 500)
    } else {
        (500, 500 + 2 * offset)
    };
    vec![
        ("MSA", "bias", a),
        ("MSB", "bias", b),
        ("MG1", "g", 500),
        ("MG0", "g", 500),
    ]
}

/// `text` placed on `pdk` of `devices`, `critical` of them marked.
fn place(
    tag: &str,
    pdk: &str,
    text: &str,
    devices: &[(&str, &str, i64)],
    critical: &[&str],
) -> PlacedFixture {
    place_paired(tag, pdk, text, devices, critical, &[])
}

/// [`place`], with `pairs` of the devices declared symmetric.
fn place_paired(
    tag: &str,
    pdk: &str,
    text: &str,
    devices: &[(&str, &str, i64)],
    critical: &[&str],
    pairs: &[(&str, &str)],
) -> PlacedFixture {
    let block = reaching::block(pdk, devices, critical, pairs);
    reaching::placed(tag, pdk, text, &block)
}

/// The left edge of `shape`'s window, and its middle.
fn left(shape: &Shape) -> i64 {
    joints::rect_of(shape).0
}

/// `placed` expanded and lowered, or a panic with what refused it.
fn lowered(label: &str, placed: PlacedFixture) -> LoweredFixture {
    let expanded =
        reaching::expanded(&placed).unwrap_or_else(|said| panic!("{label}: refused: {said}"));
    reaching::lowered(placed, expanded)
        .unwrap_or_else(|e| panic!("{label}: refused: {}", e.refusal.failure.said()))
}

/// A pair of the latch's wire, placed and held: on `pdk`, the straps
/// `offset` apart, the upper one right of the lower where `upper_right`,
/// marked as `critical` says, its wire `wire` with the columns `columns`
/// and its statements `statements`: the expansion's joint, the keeping
/// strap the one that `keeps` names, "upper" or "lower", and the joint
/// drawn and checked. The drawing and the kept via's stacks.
#[allow(clippy::too_many_arguments)]
fn reaches(
    label: &str,
    pdk: &str,
    offset: i64,
    upper_right: bool,
    critical: &[&str],
    columns: &str,
    wire: &str,
    statements: &str,
    keeps: &str,
) -> (LoweredFixture, joints::Joint) {
    let text = diagram("MSA MG1", "MSB MG0", columns, &track(wire), "", statements);
    let tag = label.replace(|c: char| !c.is_ascii_alphanumeric(), "_");
    let placed = place(&tag, pdk, &text, &two_rows(offset, upper_right), critical);
    let [(upper, u)] = &straps(&placed.rows, "upper")[..] else {
        panic!("{label}: one upper strap");
    };
    let [(lower, l)] = &straps(&placed.rows, "lower")[..] else {
        panic!("{label}: one lower strap");
    };
    let apart = if upper_right {
        left(u) - left(l)
    } else {
        left(l) - left(u)
    };
    assert_eq!(apart, offset, "{label}: the straps as placed");
    let (keeping, reaching) = if keeps == "upper" {
        ((upper, u), (lower, l))
    } else {
        ((lower, l), (upper, u))
    };
    let joint = joint("t.g", keeping.0, reaching.0);
    let expanded =
        reaching::expanded(&placed).unwrap_or_else(|said| panic!("{label}: refused: {said}"));
    assert_eq!(
        turns(&expanded),
        std::slice::from_ref(&joint.turn),
        "{label}"
    );
    assert!(expanded.apart.is_empty(), "{label}: {:?}", expanded.apart);
    let (keeping, reaching) = (keeping.1.clone(), reaching.1.clone());
    let lowered = reaching::lowered(placed, expanded)
        .unwrap_or_else(|e| panic!("{label}: refused: {}", e.refusal.failure.said()));
    let stacks = assert_joint(
        label,
        &lowered,
        &joint,
        &keeping,
        &reaching,
        !columns.is_empty(),
        !critical.is_empty(),
    );
    assert_eq!(
        stacks.keys().collect::<Vec<_>>(),
        [&joint.via],
        "{label}: the vias of g"
    );
    (lowered, joint)
}

#[test]
fn the_latchs_wire_keeps_the_via_at_its_outer_join() {
    // `wire("op", op_c, gate(n_p, "op"), gate(p_p, "op"))`: the column
    // before both joins, so that the strap farther from it is the wire's
    // last stop and keeps the via, the upper one or the lower one.
    for pdk in PDKS {
        for (upper_right, keeps) in [(true, "upper"), (false, "lower")] {
            let label = format!("{pdk} latch, {keeps} outer");
            reaches(&label, pdk, 250, upper_right, &[], COLUMN, LATCH, "", keeps);
        }
    }
}

#[test]
fn a_column_on_each_side_leaves_the_via_at_the_upper_join() {
    // Neither join is the wire's end: its run passes over both whichever
    // keeps the via, and the upper one keeps it, the reaching strap on
    // either side of it.
    let columns = format!("{COLUMN}                d := column(\"g\", to = \"top\"),\n");
    let wire = "wire(\"g\", c, gate(upper, \"g\"), gate(lower, \"g\"), d)";
    for pdk in PDKS {
        for upper_right in [true, false] {
            let label = format!("{pdk} two columns, upper right {upper_right}");
            reaches(
                &label,
                pdk,
                250,
                upper_right,
                &[],
                &columns,
                wire,
                "",
                "upper",
            );
        }
    }
}

#[test]
fn a_pin_at_an_edge_is_the_piece_from_the_edge_to_the_kept_via() {
    // The wire to the left edge, its pin there, the reaching strap nearer
    // the edge: the pin is the run from the edge to the kept via, over the
    // reaching strap.
    for pdk in PDKS {
        let label = format!("{pdk} pin at the left edge");
        let wire = "wire(\"g\", gate(upper, \"g\"), gate(lower, \"g\"), to = [\"left\"], pin = \
                    \"left\")";
        let (lowered, joint) = reaches(&label, pdk, 250, false, &[], "", wire, "", "lower");
        let pins: Vec<R> = lowered
            .pin_rects()
            .into_iter()
            .filter(|(net, _)| *net == "g")
            .map(|(_, r)| (r.x0, r.y0, r.x1, r.y1))
            .collect();
        let [pin] = pins[..] else {
            panic!("{label}: one pin of g: {pins:?}");
        };
        let (x, _) = lowered.points()[joint.via.as_str()];
        let edge = lowered.bbox().x0;
        assert!(
            pin.0 == edge && pin.0 < x && x < pin.2,
            "{label}: the pin {pin:?} from the edge at {edge} past the kept via at {x}"
        );
    }
}

#[test]
fn a_lower_strap_reaches_the_nearer_of_two_upper_ones() {
    // Two straps of the row above, MG1 and MG2 two devices' pitch apart,
    // and the lower row's MG0 250 nm right of MG1: MG0 reaches MG1's via,
    // the pair neither end of the wire, so the upper one keeps it; MG2
    // takes a via of its own, which nothing records against MG0.
    for pdk in PDKS {
        let label = format!("{pdk} two upper straps");
        let text = diagram(
            "MSA MG1 MSE MG2",
            "MSB MG0 MSC MSF",
            COLUMN,
            &track(LATCH),
            "",
            "",
        );
        let devices = [
            ("MSA", "bias", 500),
            ("MSB", "bias", 1000),
            ("MSC", "bias", 500),
            ("MSE", "bias", 500),
            ("MSF", "bias", 500),
            ("MG1", "g", 500),
            ("MG2", "g", 500),
            ("MG0", "g", 500),
        ];
        let placed = place("two_upper", pdk, &text, &devices, &[]);
        let upper = straps(&placed.rows, "upper");
        let lower = straps(&placed.rows, "lower");
        let (mg1, mg2, mg0) = (&upper[0], &upper[1], &lower[0]);
        assert_eq!(left(&mg0.1) - left(&mg1.1), 250, "{label}");
        let joint = joint("t.g", &mg1.0, &mg0.0);
        let expanded = reaching::expanded(&placed).unwrap();
        assert_eq!(
            turns(&expanded),
            std::slice::from_ref(&joint.turn),
            "{label}"
        );
        assert!(expanded.apart.is_empty(), "{label}: {:?}", expanded.apart);
        let (keeping, reach) = (mg1.1.clone(), mg0.1.clone());
        let other = format!("t.g/{}.via", mg2.0);
        let lowered = reaching::lowered(placed, expanded)
            .unwrap_or_else(|e| panic!("{label}: refused: {}", e.refusal.failure.said()));
        let stacks = assert_joint(&label, &lowered, &joint, &keeping, &reach, true, false);
        assert_eq!(
            stacks.keys().collect::<Vec<_>>(),
            [&joint.via, &other],
            "{label}: the vias of g"
        );
    }
}

#[test]
fn an_upper_strap_reaches_the_lower_ones_via_beside_a_third_of_its_own_row() {
    // The third strap on the reaching strap's row: MG1 250 nm right of the
    // lower row's MG0, and MG2 two devices' pitch right of MG1, the column
    // after them all. MG0, the wire's first stop, keeps its via, which MG1
    // reaches; MG2 takes a via of its own, and the keeping strap's pair with
    // it is neither refused nor recorded.
    let wire = "wire(\"g\", gate(upper, \"g\"), gate(lower, \"g\"), c)";
    for pdk in PDKS {
        let label = format!("{pdk} a third of the reaching row");
        let text = diagram(
            "MSA MG1 MSE MG2",
            "MSB MG0 MSC MSF",
            COLUMN,
            &track(wire),
            "",
            "",
        );
        let devices = [
            ("MSA", "bias", 1000),
            ("MSB", "bias", 500),
            ("MSC", "bias", 500),
            ("MSE", "bias", 500),
            ("MSF", "bias", 500),
            ("MG1", "g", 500),
            ("MG2", "g", 500),
            ("MG0", "g", 500),
        ];
        let placed = place("third_reaching_row", pdk, &text, &devices, &[]);
        let upper = straps(&placed.rows, "upper");
        let lower = straps(&placed.rows, "lower");
        let (mg1, mg2, mg0) = (&upper[0], &upper[1], &lower[0]);
        assert_eq!(left(&mg1.1) - left(&mg0.1), 250, "{label}");
        let joint = joint("t.g", &mg0.0, &mg1.0);
        let expanded = reaching::expanded(&placed).unwrap_or_else(|s| panic!("{label}: {s}"));
        assert_eq!(
            turns(&expanded),
            std::slice::from_ref(&joint.turn),
            "{label}"
        );
        assert!(expanded.apart.is_empty(), "{label}: {:?}", expanded.apart);
        let (keeping, reach) = (mg0.1.clone(), mg1.1.clone());
        let other = format!("t.g/{}.via", mg2.0);
        let lowered = reaching::lowered(placed, expanded)
            .unwrap_or_else(|e| panic!("{label}: refused: {}", e.refusal.failure.said()));
        let stacks = assert_joint(&label, &lowered, &joint, &keeping, &reach, true, false);
        assert_eq!(
            stacks.keys().collect::<Vec<_>>(),
            [&joint.via, &other],
            "{label}: the vias of g"
        );
    }
}

#[test]
fn a_third_strap_beside_an_aligned_pair_takes_its_own_via() {
    // MG1 over MG0, aligned, share MG1's via, and MG2 beyond MG1 takes
    // its own: no reach, and no pair recorded, as today.
    for pdk in PDKS {
        let label = format!("{pdk} aligned with a third");
        let text = diagram(
            "MSA MG1 MSE MG2",
            "MSB MG0 MSC MSF",
            COLUMN,
            &track(LATCH),
            "",
            "",
        );
        let devices = [
            ("MSA", "bias", 500),
            ("MSB", "bias", 500),
            ("MSC", "bias", 500),
            ("MSE", "bias", 500),
            ("MSF", "bias", 500),
            ("MG1", "g", 500),
            ("MG2", "g", 500),
            ("MG0", "g", 500),
        ];
        let placed = place("aligned_third", pdk, &text, &devices, &[]);
        let expanded = reaching::expanded(&placed).unwrap();
        assert!(turns(&expanded).is_empty(), "{label}");
        assert!(expanded.apart.is_empty(), "{label}: {:?}", expanded.apart);
        let upper = straps(&placed.rows, "upper");
        let vias: Vec<String> = upper.iter().map(|(s, _)| format!("t.g/{s}.via")).collect();
        let (keeping, reach) = (
            upper[0].1.clone(),
            straps(&placed.rows, "lower")[0].1.clone(),
        );
        let lowered = reaching::lowered(placed, expanded)
            .unwrap_or_else(|e| panic!("{label}: refused: {}", e.refusal.failure.said()));
        let found = joints::drawn_at(&lowered, &keeping, &reach, &vias[0]);
        assert_eq!(
            found.stacks.keys().cloned().collect::<Vec<_>>(),
            vias,
            "{label}"
        );
        assert_eq!(found.joined, (true, true), "{label}");
    }
}

/// The axis of two cuts: "x" where they stand side by side.
fn axis(cuts: &[R]) -> &'static str {
    match cuts {
        [a, b] if a.1 == b.1 && a.0 != b.0 => "x",
        [a, b] if a.0 == b.0 && a.1 != b.1 => "y",
        _ => "neither",
    }
}

#[test]
fn the_kept_via_draws_the_cuts_that_the_joins_state() {
    // The lower strap reaches the upper one's via, which takes the cuts
    // that either join states, and draws them; two that differ keep today's
    // refusal.
    for pdk in PDKS {
        for (upper, lower, along) in [
            ("", "", None),
            ("", ", cuts = \"two_y\"", Some("y")),
            (", cuts = \"two_x\"", ", cuts = \"two_x\"", Some("x")),
        ] {
            let label = format!("{pdk} cuts{upper}{lower}");
            let wire =
                format!("wire(\"g\", c, gate(upper, \"g\"{upper}), gate(lower, \"g\"{lower}))");
            let (lowered, joint) = reaches(&label, pdk, 250, true, &[], COLUMN, &wire, "", "upper");
            let (keeping, reach) = (
                straps(&lowered.rows, "upper")[0].1.clone(),
                straps(&lowered.rows, "lower")[0].1.clone(),
            );
            let found = joints::drawn_at(&lowered, &keeping, &reach, &joint.via);
            let cuts = &found.stacks[&joint.via];
            match along {
                None => assert!((1..=2).contains(&cuts.len()), "{label}: {cuts:?}"),
                Some(along) => assert_eq!(axis(cuts), along, "{label}: {cuts:?}"),
            }
        }
        let wire = "wire(\"g\", c, gate(upper, \"g\", cuts = \"two_x\"), gate(lower, \"g\", cuts \
                    = \"two_y\"))";
        let text = diagram("MSA MG1", "MSB MG0", COLUMN, &track(wire), "", "");
        let placed = place("cuts_differ", pdk, &text, &two_rows(250, true), &[]);
        let said = reaching::expanded(&placed).err().unwrap_or_default();
        assert_eq!(
            said.matches("stand too near across for a via each").count(),
            2,
            "{pdk}: {said}"
        );
    }
}

#[test]
fn a_wire_two_metals_above_its_straps_keeps_todays_rule() {
    // On m3, over the straps' m1: its two stacks were never drawn, and the
    // pair is refused at both joins, as today.
    for pdk in PDKS {
        let column =
            "                c := column(\"g\", layer = \"m4\", to = \"top\", pin = True),\n";
        let wire = "wire(\"g\", c, gate(upper, \"g\"), gate(lower, \"g\"), layer = \"m3\")";
        let text = diagram("MSA MG1", "MSB MG0", column, &track(wire), "", "");
        let placed = place("on_m3", pdk, &text, &two_rows(250, true), &[]);
        let said = reaching::expanded(&placed).err().unwrap_or_default();
        assert_eq!(
            said.matches("stand too near across for a via each").count(),
            2,
            "{pdk}: {said}"
        );
    }
}

#[test]
fn one_stack_draws_under_what_two_vias_need_and_two_from_it_on() {
    // Under what two vias need by the descriptor, the pair reaches, one
    // stack; from it on, a via each, as today, two stacks where two draw
    // today: at 730 nm with both gf180mcuD straps marked, at 400 nm on
    // sky130A, and on gf180mcuD unmarked at 530 nm, as 520 and 525 nm fail
    // in the lowering today (the proposal's step 5).
    for (pdk, critical, under, from) in [
        ("gf180mcuD", &["MG0", "MG1"][..], 725, 730),
        ("gf180mcuD", &[][..], 515, 530),
        ("sky130A", &[][..], 395, 400),
    ] {
        let label = format!("{pdk} {under} nm, marked {critical:?}");
        reaches(
            &label, pdk, under, true, critical, COLUMN, LATCH, "", "upper",
        );
        let label = format!("{pdk} {from} nm, marked {critical:?}");
        let text = diagram("MSA MG1", "MSB MG0", COLUMN, &track(LATCH), "", "");
        let placed = place("two_stacks", pdk, &text, &two_rows(from, true), critical);
        let expanded = reaching::expanded(&placed).unwrap();
        assert!(turns(&expanded).is_empty(), "{label}");
        assert_eq!(expanded.apart.len(), 1, "{label}");
        let lowered = lowered(&label, placed);
        let (u, l) = (
            straps(&lowered.rows, "upper")[0].clone(),
            straps(&lowered.rows, "lower")[0].clone(),
        );
        let found = joints::drawn(&lowered, &u.1, &l.1);
        assert_eq!(
            found.stacks.keys().cloned().collect::<Vec<_>>(),
            [format!("t.g/{}.via", l.0), format!("t.g/{}.via", u.0)],
            "{label}"
        );
    }
    // At what two vias need on gf180mcuD unmarked, 520 nm, and a grid point
    // past it, the rule takes nothing: a via each, no turn, and the pair
    // recorded, which the lowering refuses, as before, on the metal 1
    // between one strap's via and the other row's strap, which no figure of
    // the vias gives.
    for from in [520, 525] {
        let label = format!("gf180mcuD {from} nm, unmarked");
        let text = diagram("MSA MG1", "MSB MG0", COLUMN, &track(LATCH), "", "");
        let placed = place(
            "at_the_figure",
            "gf180mcuD",
            &text,
            &two_rows(from, true),
            &[],
        );
        let expanded = reaching::expanded(&placed).unwrap();
        assert!(turns(&expanded).is_empty(), "{label}");
        assert_eq!(expanded.apart.len(), 1, "{label}");
        assert!(
            reaching::lowered(placed, expanded).is_err(),
            "{label}: drawn, where it failed before"
        );
    }
}

#[test]
fn a_reaching_strap_alone_marked_encloses_the_kept_via_as_a_matched_devices() {
    // MG0, the lower row's, alone a matched device's: its strap reaches the
    // upper one's via, the kept via its first via through the joint, which
    // takes gf180mcuD's 120 nm of m1 and of m2 around its cuts.
    let label = "gf180mcuD, the reaching strap alone marked";
    let (lowered, _) = reaches(
        label,
        "gf180mcuD",
        250,
        true,
        &["MG0"],
        COLUMN,
        LATCH,
        "",
        "upper",
    );
    let matched = |row: &str| {
        lowered
            .rows
            .rows
            .as_option()
            .into_iter()
            .flat_map(|r| &r.rows)
            .filter(|r| r.name == row)
            .flat_map(|r| &r.contacts)
            .find(|c| c.shape.as_option().is_some_and(|s| s.net == "g"))
            .is_some_and(|c| c.matched)
    };
    assert_eq!(
        (matched("upper"), matched("lower")),
        (false, true),
        "{label}"
    );
}

/// Of four g devices, two rows with halves, mirrored about their axis: the
/// upper row's `MG1 MSA | MSB MG2` over the lower one's `MG0 MSC | MSD
/// MG3`, each half placed from the axis out, MSC and MSD 250 nm the longer,
/// so that each lower strap stands outside the upper one of its half, 250
/// nm from it; and the pairs that the rows' mirror declares symmetric.
fn halves() -> (Vec<Device>, Vec<(&'static str, &'static str)>) {
    (
        vec![
            ("MSA", "bias", 500),
            ("MSB", "bias", 500),
            ("MSC", "bias", 750),
            ("MSD", "bias", 750),
            ("MG1", "g", 500),
            ("MG2", "g", 500),
            ("MG0", "g", 500),
            ("MG3", "g", 500),
        ],
        vec![
            ("MG1", "MG2"),
            ("MG0", "MG3"),
            ("MSA", "MSB"),
            ("MSC", "MSD"),
        ],
    )
}

#[test]
fn a_mirror_x_pairs_two_reaches_where_their_images_reach_the_same_way() {
    // One wire over both halves, its column on the axis between them: each
    // half's lower strap, the wire's first or last stop, keeps its via, and
    // the statement maps each to the other, each reaching strap to the
    // other, its turn to the other's.
    let symmetry = "                mirror_x(columns = {c: c}),\n";
    let wire = |to: &str| {
        format!(
            "wire(\"g\", gate(left(upper), \"g\"), gate(left(lower), \"g\"), c, \
             gate(right(upper), \"g\"), gate(right(lower), \"g\"){to})"
        )
    };
    let (devices, pairs) = halves();
    for pdk in PDKS {
        let label = format!("{pdk} mirror_x");
        let text = diagram(
            "MG1 MSA | MSB MG2",
            "MG0 MSC | MSD MG3",
            COLUMN,
            &track(&wire("")),
            symmetry,
            "",
        );
        let placed = place_paired("mirror_x", pdk, &text, &devices, &[], &pairs);
        let upper = straps(&placed.rows, "upper");
        let lower = straps(&placed.rows, "lower");
        assert_eq!(left(&upper[0].1) - left(&lower[0].1), 250, "{label}");
        let left_joint = joint("t.g", &lower[0].0, &upper[0].0);
        let right_joint = joint("t.g", &lower[1].0, &upper[1].0);
        let expanded = reaching::expanded(&placed).unwrap_or_else(|s| panic!("{label}: {s}"));
        assert_eq!(
            turns(&expanded),
            [left_joint.turn.clone(), right_joint.turn.clone()],
            "{label}"
        );
        let pairs_of: Vec<(String, String)> = expanded
            .graph
            .as_option()
            .unwrap()
            .correspondences
            .iter()
            .flat_map(|c| &c.pairs)
            .map(|p| (p.first.clone(), p.second.clone()))
            .collect();
        let turned = |a: &str, b: &str| {
            pairs_of.contains(&(a.to_string(), b.to_string()))
                || pairs_of.contains(&(b.to_string(), a.to_string()))
        };
        assert!(
            turned(&left_joint.turn, &right_joint.turn),
            "{label}: {pairs_of:?}"
        );
        let lowered = reaching::lowered(placed, expanded)
            .unwrap_or_else(|e| panic!("{label}: refused: {}", e.refusal.failure.said()));
        for (joint, k) in [(&left_joint, 0), (&right_joint, 1)] {
            assert_joint(
                &label,
                &lowered,
                joint,
                &lower[k].1,
                &upper[k].1,
                true,
                false,
            );
        }
        // A pair whose image isn't one: the upper strap on the axis, its
        // own image, and the lower one 250 nm right of it with none at its
        // mirror place, a column on each side, each the other's image, so
        // that the statement maps one of the pair's joins and not the
        // other. Neither reaches: refused at both, as today, which without
        // the statement reaches, the upper strap keeping the via.
        let devices = [
            ("MSA", "bias", 500),
            ("MSB", "bias", 500),
            ("MSC", "bias", 1000),
            ("MSD", "bias", 500),
            ("MG1", "g", 500),
            ("MG0", "g", 500),
        ];
        let columns = format!("{COLUMN}                d := column(\"g\", to = \"top\"),\n");
        let wire = "wire(\"g\", c, gate(upper, \"g\"), gate(lower, \"g\"), d)";
        for (symmetry, reaches) in [
            ("", true),
            ("                mirror_x(columns = {c: d}),\n", false),
        ] {
            let label = format!("{pdk} mirror_x {}, the upper strap on the axis", !reaches);
            let text = diagram(
                "MSA MG1 MSB",
                "MSC MG0 MSD",
                &columns,
                &track(wire),
                symmetry,
                "",
            );
            let placed = place("mirror_x_axis", pdk, &text, &devices, &[]);
            let (u, l) = (
                straps(&placed.rows, "upper")[0].1.clone(),
                straps(&placed.rows, "lower")[0].1.clone(),
            );
            let (ru, rl) = (joints::rect_of(&u), joints::rect_of(&l));
            assert_eq!((ru.0 + ru.2, rl.0 - ru.0), (0, 250), "{label}");
            match reaching::expanded(&placed) {
                Ok(expanded) => {
                    assert!(reaches, "{label}: drawn");
                    assert_eq!(turns(&expanded).len(), 1, "{label}");
                }
                Err(said) => {
                    assert!(!reaches, "{label}: {said}");
                    assert_eq!(
                        said.matches("stand too near across for a via each").count(),
                        2,
                        "{label}: {said}"
                    );
                }
            }
        }
    }
}

#[test]
fn a_half_turn_about_a_pairs_own_middle_keeps_todays_refusal() {
    // MG1 125 nm right of the middle and MG0 125 nm left of it, a column on
    // each side, each the other's image: the upper strap keeps the via,
    // and a half turn about the middle maps it to the reaching one, which
    // would ask for the via at two places across.
    let devices = [
        ("MSA", "bias", 750),
        ("MSB", "bias", 500),
        ("MSC", "bias", 500),
        ("MSD", "bias", 750),
        ("MG1", "g", 500),
        ("MG0", "g", 500),
    ];
    let columns = format!("{COLUMN}                d := column(\"g\", to = \"bottom\"),\n");
    let wire = "wire(\"g\", c, gate(upper, \"g\"), gate(lower, \"g\"), d)";
    for pdk in PDKS {
        for (symmetry, reaches) in [
            ("", true),
            (
                "                half_turn(within = [upper, lower], columns = {c: d}),\n",
                false,
            ),
        ] {
            let label = format!("{pdk} half_turn {}", !symmetry.is_empty());
            let text = diagram(
                "MSA MG1 MSB",
                "MSC MG0 MSD",
                &columns,
                &track(wire),
                symmetry,
                "",
            );
            let placed = place("half_turn", pdk, &text, &devices, &[]);
            let (u, l) = (
                straps(&placed.rows, "upper")[0].1.clone(),
                straps(&placed.rows, "lower")[0].1.clone(),
            );
            let (ru, rl) = (joints::rect_of(&u), joints::rect_of(&l));
            assert_eq!(
                ru.0 + ru.2,
                -(rl.0 + rl.2),
                "{label}: mirrored about the middle"
            );
            assert_eq!(ru.0 - rl.0, 250, "{label}");
            match reaching::expanded(&placed) {
                Ok(expanded) => {
                    assert!(reaches, "{label}: drawn");
                    assert_eq!(turns(&expanded).len(), 1, "{label}");
                }
                Err(said) => {
                    assert!(!reaches, "{label}: {said}");
                    assert_eq!(
                        said.matches("stand too near across for a via each").count(),
                        2,
                        "{label}: {said}"
                    );
                }
            }
        }
    }
}

/// The words that a refusal of two rows' gate straps adds of a row's
/// region drawn without a contact (rows::uncontacted::gates_moved), here
/// the lower row's, of x between MSC and MG0.
const MOVED: &str = "; or, as the row `lower` draws a region without a contact, between MSC \
                     and MG0, of x, which stands its gates nearer: write \".\" there, on it, \
                     to draw the row with its contacts and its gates where they were";

#[test]
fn a_kept_refusal_names_a_region_without_a_contact_of_its_rows() {
    // The half turn's pair, whose reach the statement undoes, keeps the
    // refusal that the reach rule judged it with (run.rs's candidates),
    // which names a region that the lower row draws without a contact and
    // the `.` that keeps its contact. The region is written into the placed
    // rows that the expansion reads (placed.proto's `Row.uncontacted`), as
    // these rows draw none of their own: their drains share `tail`.
    let devices = [
        ("MSA", "bias", 750),
        ("MSB", "bias", 500),
        ("MSC", "bias", 500),
        ("MSD", "bias", 750),
        ("MG1", "g", 500),
        ("MG0", "g", 500),
    ];
    let columns = format!("{COLUMN}                d := column(\"g\", to = \"bottom\"),\n");
    let wire = "wire(\"g\", c, gate(upper, \"g\"), gate(lower, \"g\"), d)";
    let text = diagram(
        "MSA MG1 MSB",
        "MSC MG0 MSD",
        &columns,
        &track(wire),
        "                half_turn(within = [upper, lower], columns = {c: d}),\n",
        "",
    );
    let placed = place("half_turn_moved", "gf180mcuD", &text, &devices, &[]);
    let bytes = std::fs::read(&placed.rows_path).expect("the placed rows");
    let mut rows: Rows = buffa::Message::decode_from_slice(&bytes).expect("Rows");
    let lower = rows
        .rows
        .iter_mut()
        .find(|r| r.name == "lower")
        .expect("the lower row");
    lower.uncontacted.push(Uncontacted {
        net: "x".to_string(),
        left: "MSC".to_string(),
        right: "MG0".to_string(),
        ..Default::default()
    });
    std::fs::write(&placed.rows_path, buffa::Message::encode_to_vec(&rows)).expect("written");
    let said = reaching::expanded(&placed).expect_err("the kept refusal");
    assert_eq!(
        said.matches("stand too near across for a via each").count(),
        2,
        "{said}"
    );
    assert_eq!(said.matches(MOVED).count(), 2, "{said}");
}

/// A diagram of four rows of `rows_devices`' patterns, two channels each
/// with a track of a wire of "g" over its two rows' straps, written as
/// `wire` writes them of two rows, `first` and `second`, between tap rails
/// of "vss", its columns `columns`, mirrored top to bottom.
fn four_rows(columns: &str, wire: &str) -> String {
    let wire = |first: &str, second: &str| wire.replace("FIRST", first).replace("SECOND", second);
    format!(
        r#"# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""
    Four rows, two channels each with a wire of two rows' gate straps of "g", mirrored top to bottom.
"""

layout(
    frames = [
        frame(
            columns = [
                left_end(top, r1, r2, r3, r4, ground),
{columns}                right_end(top, r1, r2, r3, r4, ground),
            ],
            rows = [
                top := rail("vss"),
                r1 := row("S1 G1", sd = "up"),
                t1 := track({}),
                r2 := row("S2 G2", sd = "down"),
                r3 := row("S3 G3", sd = "up"),
                t2 := track({}),
                r4 := row("S4 G4", sd = "down"),
                ground := rail("vss"),
            ],
            symmetry = [
                mirror_y(),
            ],
        ),
    ],
)
"#,
        wire("r1", "r2"),
        wire("r3", "r4"),
    )
}

#[test]
fn a_mirror_y_of_four_rows_reaches_where_each_pair_keeps_its_outer_join() {
    // The two wires' pairs are each other's images, the upper and lower
    // joins exchanged: the outer join keeps the via in both where each pair
    // has its wire's last stop, which reach alike; where neither does, the
    // upper join keeps it in both, which maps one's keeping strap to the
    // other's reaching one, and neither reaches.
    let devices = [
        ("S1", "bias", 1000),
        ("S2", "bias", 500),
        ("S3", "bias", 500),
        ("S4", "bias", 1000),
        ("G1", "g", 500),
        ("G2", "g", 500),
        ("G3", "g", 500),
        ("G4", "g", 500),
    ];
    let one = "wire(\"g\", c, gate(FIRST, \"g\"), gate(SECOND, \"g\"))";
    let two = "wire(\"g\", c, gate(FIRST, \"g\"), gate(SECOND, \"g\"), d)";
    let columns = format!("{COLUMN}                d := column(\"g\", to = \"top\"),\n");
    for pdk in PDKS {
        let label = format!("{pdk} mirror_y, the outer joins keeping");
        let placed = place("mirror_y", pdk, &four_rows(COLUMN, one), &devices, &[]);
        let strap = |row: &str| straps(&placed.rows, row)[0].clone();
        let (g1, g2, g3, g4) = (strap("r1"), strap("r2"), strap("r3"), strap("r4"));
        assert_eq!(left(&g1.1) - left(&g2.1), 250, "{label}");
        assert_eq!(left(&g4.1) - left(&g3.1), 250, "{label}");
        let first = joint("t1.g", &g1.0, &g2.0);
        let second = joint("t2.g", &g4.0, &g3.0);
        let expanded = reaching::expanded(&placed).unwrap_or_else(|s| panic!("{label}: {s}"));
        assert_eq!(
            turns(&expanded),
            [first.turn.clone(), second.turn.clone()],
            "{label}"
        );
        let lowered = reaching::lowered(placed, expanded)
            .unwrap_or_else(|e| panic!("{label}: refused: {}", e.refusal.failure.said()));
        assert_joint(&label, &lowered, &first, &g1.1, &g2.1, true, false);
        assert_joint(&label, &lowered, &second, &g4.1, &g3.1, true, false);
        let label = format!("{pdk} mirror_y, the upper joins keeping");
        let placed = place(
            "mirror_y_two",
            pdk,
            &four_rows(&columns, two),
            &devices,
            &[],
        );
        let said = reaching::expanded(&placed).err().unwrap_or_default();
        assert_eq!(
            said.matches("stand too near across for a via each").count(),
            4,
            "{label}: {said}"
        );
    }
}
