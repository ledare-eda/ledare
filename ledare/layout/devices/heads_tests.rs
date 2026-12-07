// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The heads' problem case by case, as `mos_row` draws its rows on each
//! PDK's descriptor (proposals/done/uncontacted_stacks.md, "Gate heads"): an
//! isolated pair, the middle of a chain of three, the review's four gates
//! of sky130A with a contacted region between two without, a gf180mcuD
//! pair's tie-break, matched heads, which don't move, and a descriptor
//! without the figure, which draws every region contacted; and the solver
//! on problems of its own, where a gap of a fixed length holds two heads
//! apart and where a mirrored row's last heads keep their space across the
//! axis.

use buffa::Message;
use pdk_rust_proto::ledare::Pdk;
use tech::{LeastRows, Tech};

use super::*;
use crate::mos::{self, Group, RowOptions};
use crate::{Rect, Shape};

fn descriptor(name: &str) -> Pdk {
    let runfiles = runfiles::Runfiles::create().expect("the test's runfiles");
    let path = std::env::var(name.to_uppercase()).expect("the descriptor's rlocation path");
    let file = runfiles
        .rlocation(&path)
        .unwrap_or_else(|| panic!("{path} is not in the runfiles"));
    let bytes = std::fs::read(file).expect("the descriptor's bytes");
    Pdk::decode_from_slice(&bytes).expect("the descriptor decodes")
}

fn tech(name: &str) -> Tech {
    Tech::new(descriptor(name)).expect("the descriptor has layout rules")
}

/// A group of `fingers` NMOS fingers of `device`, from `s` to `d`, gated
/// by `g`, `length` long and 1 um wide.
fn nfet(device: &str, (s, d, g): (&str, &str, &str), fingers: i64, length: i64) -> Group {
    Group {
        device: device.to_string(),
        d: d.to_string(),
        g: g.to_string(),
        s: s.to_string(),
        b: "vss".to_string(),
        polarity: mos::NMOS,
        width: 1000,
        length,
        fingers,
        ..Group::default()
    }
}

fn least(tech: &Tech) -> i64 {
    let core = tech
        .pdk()
        .device_classes
        .iter()
        .find(|c| c.name == "core")
        .expect("the PDK has core devices");
    core.nmos.min_length_nm.max(core.pmos.min_length_nm)
}

/// The groups' sorted unique widths, as the rows give a row
/// (`RowOptions::widths`).
fn widths(groups: &[Group]) -> Vec<i64> {
    let mut found: Vec<i64> = groups.iter().map(|g| g.width).collect();
    found.sort_unstable();
    found.dedup();
    found
}

fn drawn(tech: &Tech, groups: &[Group], uncontacted: &[usize]) -> mos::Row {
    let options = RowOptions {
        uncontacted: uncontacted.to_vec(),
        widths: widths(groups),
        ..RowOptions::default()
    };
    mos::mos_row(tech, LeastRows::default(), groups, &options).expect("the row draws")
}

/// The x span of the diffusion of `net` between gates.
fn region(row: &mos::Row, net: &str) -> (i64, i64) {
    let found: Vec<&Shape> = row
        .shapes
        .iter()
        .filter(|s| s.layer == "diff" && s.net == net)
        .collect();
    let [one] = found[..] else {
        panic!("one region of {net}: {found:?}");
    };
    (one.rect.x0, one.rect.x1)
}

fn length(row: &mos::Row, net: &str) -> i64 {
    let (x0, x1) = region(row, net);
    x1 - x0
}

/// Whether any contact stands on `net`'s region of diffusion.
fn contacted(row: &mos::Row, net: &str) -> bool {
    let (x0, x1) = region(row, net);
    row.shapes
        .iter()
        .any(|s| s.layer == "contact" && s.rect.y0 >= 0 && s.rect.x0 >= x0 && s.rect.x1 <= x1)
}

/// How far the head on gate net `g` stands off its gates' centre: its
/// terminal strap's middle less its gates' middle, which the centred head
/// snaps down to the grid as the row draws it.
fn offset(tech: &Tech, row: &mos::Row, g: &str) -> i64 {
    let gates: Vec<Rect> = row
        .shapes
        .iter()
        .filter(|s| s.layer == "poly" && s.net == g && s.rect.y1 > 0)
        .map(|s| s.rect)
        .collect();
    let (x0, x1) = (
        gates.iter().map(|r| r.x0).min().expect("its gates"),
        gates.iter().map(|r| r.x1).max().expect("its gates"),
    );
    let strap = row
        .terminals
        .iter()
        .find(|t| t.side == "gate" && t.net == g)
        .expect("its terminal")
        .strap;
    let centre = tech
        .snap_down((x0 + x1).div_euclid(2))
        .expect("on the grid");
    (strap.x0 + strap.x1).div_euclid(2) - centre
}

/// Every two shapes of `layer` of different nets stand at least `space`
/// apart, corner to corner as the decks measure it.
fn apart(row: &mos::Row, layer: &str, space: i64) {
    let on: Vec<&Shape> = row.shapes.iter().filter(|s| s.layer == layer).collect();
    for a in &on {
        for b in &on {
            if a.net == b.net || a.net.is_empty() || b.net.is_empty() {
                continue;
            }
            let (gx, gy) = a.rect.gaps(&b.rect);
            let squared = u128::from(gx).pow(2) + u128::from(gy).pow(2);
            assert!(
                !a.rect.touches(&b.rect) && squared >= u128::from(space.unsigned_abs()).pow(2),
                "{layer}: {a:?} and {b:?} stand nearer than {space} nm"
            );
        }
    }
}

const PDKS: [&str; 2] = ["gf180mcuD", "sky130A"];

/// Two gate nets' heads, both free to move, give the figures: 260 nm on
/// gf180mcuD and 210 nm on sky130A at the least length, without a contact.
#[test]
fn an_isolated_pairs_region_is_the_figure() {
    for (name, figure) in PDKS.into_iter().zip([260, 210]) {
        let tech = tech(name);
        let l = least(&tech);
        let pair = [
            nfet("MNA", ("vss", "x", "a"), 1, l),
            nfet("MNB", ("x", "y", "b"), 1, l),
        ];
        let row = drawn(&tech, &pair, &[0]);
        assert_eq!(length(&row, "x"), figure, "{name}");
        assert!(!contacted(&row, "x"), "{name}");
        assert!(
            row.terminals.iter().all(|t| t.net != "x"),
            "{name}: x has no terminal"
        );
        apart(&row, "poly", tech.space("poly", None).unwrap());
        // Contacted, as today: 520 nm and 390 nm.
        let today = drawn(&tech, &pair, &[]);
        assert_eq!(
            length(&today, "x"),
            [520, 390][usize::from(name == "sky130A")]
        );
        assert!(contacted(&today, "x"), "{name}");
    }
}

/// gf180mcuD's pair reaches the figure with its heads 60 nm off their
/// centres in sum, in several ways: the first head, read left to right,
/// nearest its centre, 20 nm left, the other 40 nm right. sky130A's heads
/// each stand off by all of their overhang, 90 nm, away from the region.
#[test]
fn a_pairs_heads_take_the_first_nearest_their_centres() {
    for (name, offsets) in PDKS.into_iter().zip([(-20, 40), (-90, 90)]) {
        let tech = tech(name);
        let l = least(&tech);
        let pair = [
            nfet("MNA", ("vss", "x", "a"), 1, l),
            nfet("MNB", ("x", "y", "b"), 1, l),
        ];
        let row = drawn(&tech, &pair, &[0]);
        assert_eq!(
            (offset(&tech, &row, "a"), offset(&tech, &row, "b")),
            offsets,
            "{name}"
        );
        let today = drawn(&tech, &pair, &[]);
        assert_eq!(
            (offset(&tech, &today, "a"), offset(&tech, &today, "b")),
            (0, 0),
            "{name}"
        );
    }
}

/// The middle head of a chain of three on three gate nets can't move away
/// from both regions: 280 nm each on gf180mcuD and 300 nm on sky130A, the
/// outer heads moved, the middle one centred.
#[test]
fn a_chains_middle_regions_are_longer() {
    for (name, (figure, outer)) in PDKS.into_iter().zip([(280, 40), (300, 90)]) {
        let tech = tech(name);
        let l = least(&tech);
        let chain = [
            nfet("MNA", ("vss", "x", "a"), 1, l),
            nfet("MNB", ("x", "z", "b"), 1, l),
            nfet("MNC", ("z", "y", "c"), 1, l),
        ];
        let row = drawn(&tech, &chain, &[0, 1]);
        assert_eq!(
            (length(&row, "x"), length(&row, "z")),
            (figure, figure),
            "{name}"
        );
        assert_eq!(
            (
                offset(&tech, &row, "a"),
                offset(&tech, &row, "b"),
                offset(&tech, &row, "c")
            ),
            (-outer, 0, outer),
            "{name}"
        );
        apart(&row, "poly", tech.space("poly", None).unwrap());
    }
}

/// The review's case on sky130A: four gates on distinct nets, 150, 280,
/// 280 and 150 nm long, the outer regions without a contact and the middle
/// one contacted, which keeps its length: no two heads stand nearer than
/// poly's space, the middle region's included, which the local rule let
/// two moved heads meet across.
#[test]
fn heads_keep_their_space_across_a_contacted_region() {
    let tech = tech("sky130A");
    let four = [
        nfet("MNA", ("vss", "x", "a"), 1, 150),
        nfet("MNB", ("x", "m", "b"), 1, 280),
        nfet("MNC", ("m", "z", "c"), 1, 280),
        nfet("MND", ("z", "y", "d"), 1, 150),
    ];
    let row = drawn(&tech, &four, &[0, 2]);
    let today = drawn(&tech, &four, &[]);
    assert!(contacted(&row, "m") && !contacted(&row, "x") && !contacted(&row, "z"));
    assert_eq!(length(&row, "m"), length(&today, "m"));
    apart(&row, "poly", tech.space("poly", None).unwrap());
    // The outer heads off by all of their overhang; of the two inner
    // heads, whose moves into the middle region sum to its slack, 20 nm,
    // the first nearest its centre: b centred and c 20 nm left.
    assert_eq!(
        (
            offset(&tech, &row, "a"),
            offset(&tech, &row, "b"),
            offset(&tech, &row, "c"),
            offset(&tech, &row, "d")
        ),
        (-90, 0, -20, 90)
    );
    assert_eq!((length(&row, "x"), length(&row, "z")), (235, 215));
}

/// A matched head doesn't move: two matched groups on two gate nets keep
/// their heads centred and the region as long as their straps' drawn space
/// needs, beyond the figure; an unmatched neighbour of a matched head
/// moves alone.
#[test]
fn matched_heads_dont_move() {
    for name in PDKS {
        let tech = tech(name);
        let l = least(&tech);
        let matched = |g: Group| Group { matched: true, ..g };
        let pair = [
            matched(nfet("MNA", ("vss", "x", "a"), 1, l)),
            matched(nfet("MNB", ("x", "y", "b"), 1, l)),
        ];
        let row = drawn(&tech, &pair, &[0]);
        assert_eq!(
            (offset(&tech, &row, "a"), offset(&tech, &row, "b")),
            (0, 0),
            "{name}"
        );
        assert!(!contacted(&row, "x"), "{name}");
        assert!(length(&row, "x") >= tech.pdk().source_drain.uncontacted_nm);
        apart(&row, "poly", tech.space("poly", None).unwrap());
        for layer in ["li", "m1"] {
            if tech.has(layer) {
                apart(
                    &row,
                    layer,
                    tech.drawn_space(layer, None, LeastRows::default()).unwrap(),
                );
            }
        }
        let mixed = [
            matched(nfet("MNA", ("vss", "x", "a"), 1, l)),
            nfet("MNB", ("x", "y", "b"), 1, l),
        ];
        let row = drawn(&tech, &mixed, &[0]);
        assert_eq!(offset(&tech, &row, "a"), 0, "{name}");
        assert!(offset(&tech, &row, "b") > 0, "{name}");
        apart(&row, "poly", tech.space("poly", None).unwrap());
    }
}

/// gf180mcuD's two matched groups at 360 nm, a contact's head wide: their
/// straps set the region, the drawn space of "m1" and each matched pad's
/// 50 nm past its gates, 355 nm, where `head_spacing`'s allowances for a
/// centred head of unknown place give 370 nm.
#[test]
fn matched_heads_at_a_contacts_length_are_their_straps_apart() {
    let tech = tech("gf180mcuD");
    let matched = |g: Group| Group { matched: true, ..g };
    let pair = [
        matched(nfet("MNA", ("vss", "x", "a"), 1, 360)),
        matched(nfet("MNB", ("x", "y", "b"), 1, 360)),
    ];
    let row = drawn(&tech, &pair, &[0]);
    assert_eq!(length(&row, "x"), 355);
    apart(
        &row,
        "m1",
        tech.drawn_space("m1", None, LeastRows::default()).unwrap(),
    );
}

/// A descriptor without the figure draws every region contacted, its heads
/// centred, as a row of no region without a contact does; and a region
/// stepped between two widths keeps its contact.
#[test]
fn without_the_figure_or_at_a_step_every_region_is_contacted() {
    for name in PDKS {
        let mut pdk = descriptor(name);
        pdk.source_drain.get_or_insert_default().uncontacted_nm = 0;
        let bare = Tech::new(pdk).unwrap();
        let l = least(&bare);
        let pair = [
            nfet("MNA", ("vss", "x", "a"), 1, l),
            nfet("MNB", ("x", "y", "b"), 1, l),
        ];
        assert_eq!(
            drawn(&bare, &pair, &[0]),
            drawn(&bare, &pair, &[]),
            "{name}"
        );
        let tech = tech(name);
        let step = [
            nfet("MNA", ("vss", "x", "a"), 1, l),
            Group {
                width: 2000,
                ..nfet("MNB", ("x", "y", "b"), 1, l)
            },
        ];
        let marked = RowOptions {
            marks: vec![mos::SHARE.to_string()],
            uncontacted: vec![0],
            widths: widths(&step),
            ..RowOptions::default()
        };
        let plain = RowOptions {
            uncontacted: Vec::new(),
            ..marked.clone()
        };
        let named = mos::mos_row(&tech, LeastRows::default(), &step, &marked)
            .unwrap_or_else(|e| panic!("{name}: the stepped row named draws: {e}"));
        let unnamed = mos::mos_row(&tech, LeastRows::default(), &step, &plain)
            .unwrap_or_else(|e| panic!("{name}: the stepped row draws: {e}"));
        assert_eq!(named, unnamed, "{name}");
        // x's region, two rectangles of the step's two widths, keeps its
        // contacts and its strap's terminal.
        let x: Vec<Rect> = named
            .shapes
            .iter()
            .filter(|s| s.layer == "diff" && s.net == "x")
            .map(|s| s.rect)
            .collect();
        assert!(!x.is_empty(), "{name}");
        assert!(
            named.shapes.iter().any(|s| s.layer == "contact"
                && s.net == "x"
                && x.iter().any(|r| r.contains(&s.rect))),
            "{name}: the stepped region keeps its contact"
        );
        assert!(
            named.terminals.iter().any(|t| t.net == "x"),
            "{name}: and its terminal"
        );
    }
}

/// A head's poly reaches past its run by unlike amounts where its centre
/// snaps: an unmatched 285 nm gate on gf180mcuD's reaches 40 nm left and 35
/// nm right centred. Beside a matched head, which doesn't move, it moves left,
/// away from the region without a contact, no further than it reaches on the
/// right, 35 nm, so that its poly still covers its gate, where one allowance
/// both ways let it move 40 nm.
#[test]
fn a_head_moves_each_way_no_further_than_it_reaches_on_the_other() {
    let tech = tech("gf180mcuD");
    let pair = [
        nfet("MNA", ("vss", "x", "a"), 1, 285),
        Group {
            matched: true,
            ..nfet("MNB", ("x", "y", "b"), 1, 280)
        },
    ];
    let centred = drawn(&tech, &pair, &[]);
    let row = drawn(&tech, &pair, &[0]);
    assert_eq!(
        (offset(&tech, &centred, "a"), offset(&tech, &row, "a")),
        (0, -35)
    );
    let ends = tech.enclosure("poly", "contact").unwrap().ends;
    let gate = row
        .shapes
        .iter()
        .find(|s| s.layer == "poly" && s.net == "a" && s.rect.y1 > 0)
        .expect("a's gate")
        .rect;
    let cuts: Vec<Rect> = row
        .shapes
        .iter()
        .filter(|s| s.layer == "contact" && s.net == "a")
        .map(|s| s.rect)
        .collect();
    // The poly that encloses its contacts reaches over the gate on both
    // sides, as drawn: none of the head's own reach is clipped to the gate.
    assert!(cuts.iter().map(|r| r.x0).min().unwrap() - ends <= gate.x0);
    assert!(cuts.iter().map(|r| r.x1).max().unwrap() + ends >= gate.x1);
    apart(&row, "poly", tech.space("poly", None).unwrap());
    apart(
        &row,
        "m1",
        tech.drawn_space("m1", None, LeastRows::default()).unwrap(),
    );
}

/// A join that no two groups make is refused; a half of a mirrored row
/// places its heads only with the other half's (`placed_halves`).
#[test]
fn a_join_of_no_groups_and_a_half_alone_are_refused() {
    let tech = tech("gf180mcuD");
    let pair = [
        nfet("MNA", ("vss", "x", "a"), 1, 280),
        nfet("MNB", ("x", "y", "b"), 1, 280),
    ];
    let far = RowOptions {
        uncontacted: vec![1],
        widths: widths(&pair),
        ..RowOptions::default()
    };
    assert!(matches!(
        mos::mos_row(&tech, LeastRows::default(), &pair, &far),
        Err(crate::Error::Mos(words)) if words.contains("no join 1")
    ));
    let half = RowOptions {
        axis: Some("gap".to_string()),
        uncontacted: vec![0],
        widths: widths(&pair),
        ..RowOptions::default()
    };
    assert!(matches!(
        mos::mos_row(&tech, LeastRows::default(), &pair, &half),
        Err(crate::Error::Mos(words)) if words.contains("over both halves")
    ));
}

/// A head of one place and reaches past its run of `before` and `past` on
/// poly alone.
fn fixed(before: i64, past: i64) -> Head {
    Head {
        offsets: vec![0],
        reaches: vec![vec![Some((before, past))]],
        matched: false,
    }
}

/// A head that may stand `reach` either way, a grid step of 10 at a time,
/// centred with `reach` on either side.
fn free(reach: i64) -> Head {
    let mut offsets = vec![0];
    let mut step = 10;
    while step <= reach {
        offsets.extend([-step, step]);
        step += 10;
    }
    let reaches = offsets
        .iter()
        .map(|&o| vec![Some(((reach - o).max(0), (reach + o).max(0)))])
        .collect();
    Head {
        offsets,
        reaches,
        matched: false,
    }
}

fn half(heads: Vec<Head>, joins: Vec<Join>, axis: Option<i64>) -> Half {
    let mut head_of = vec![0];
    for join in &joins {
        let last = *head_of.last().unwrap();
        head_of.push(last + usize::from(*join != Join::Within));
    }
    Half {
        heads,
        head_of,
        joins,
        axis,
    }
}

/// A gap of a fixed length that a fixed head and a centred one fill holds
/// the latter still, though the region without a contact beside it would
/// be shorter with it moved; with room in the gap, it moves into it; and
/// a gap short of every place has no placement.
#[test]
fn a_fixed_gap_holds_its_heads() {
    let problem = |gap: i64| Problem {
        halves: vec![half(
            vec![fixed(0, 40), free(40), fixed(0, 0)],
            vec![Join::Between(Some(gap)), Join::Between(None)],
            None,
        )],
        free: vec![None, Some(0)],
        spaces: vec![100],
        figure: 100,
        grid: 10,
    };
    let tight = placed(&problem(180)).unwrap();
    assert_eq!(
        (tight.offsets, tight.lengths),
        (vec![vec![0, 0, 0]], vec![140])
    );
    let room = placed(&problem(220)).unwrap();
    assert_eq!(
        (room.offsets, room.lengths),
        (vec![vec![0, -40, 0]], vec![100])
    );
    let some = placed(&problem(170)).unwrap();
    assert_eq!(
        (some.offsets, some.lengths),
        (vec![vec![0, 10, 0]], vec![150])
    );
    assert!(placed(&problem(130)).is_err());
}

/// A mirrored row's halves: a region and its image of one length, the
/// longer that either half's heads need, and their last heads' spaces
/// across the axis as placed, the right half's in its own frame.
#[test]
fn a_mirrored_rows_halves_are_one_problem() {
    let halves = |axis: i64| {
        vec![
            half(
                vec![free(40), free(40)],
                vec![Join::Between(None)],
                Some(axis),
            ),
            half(
                vec![free(40), fixed(0, 30)],
                vec![Join::Between(None)],
                Some(axis),
            ),
        ]
    };
    let problem = |axis: i64| Problem {
        halves: halves(axis),
        free: vec![Some(0)],
        spaces: vec![100],
        figure: 100,
        grid: 10,
    };
    // Room at the axis: each half's heads stand away from their region,
    // which takes the figure in both.
    let wide = placed(&problem(200)).unwrap();
    assert_eq!(wide.lengths, vec![100]);
    assert_eq!(wide.offsets, vec![vec![-40, 40], vec![-40, 0]]);
    // At 70 nm from the axis each, the halves' last heads' runs 140 nm
    // apart: the left's may reach 10 nm past its run toward the axis,
    // beside the right's 30 nm, so it stands 30 nm left of its centre; the
    // left half's region, 170 nm, sets its image's too, beside which the
    // right half's first head needs no move.
    let tight = placed(&problem(70)).unwrap();
    assert_eq!(tight.offsets, vec![vec![-40, -30], vec![0, 0]]);
    assert_eq!(tight.lengths, vec![170]);
}
