// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! single_cut_vias_test.py's cases on segment_cases.py's `three_vias`
//! (single_cut_vias.rs): the lowering makes no room for a second cut at
//! the vias that a statement names, as it makes room at every other via of
//! their nets, and `finish` records the statement and the cuts that they
//! drew; a name that leaves out a mirror image, or that is no via of the
//! statement's nets, is refused, and `finish` refuses a name that no
//! lowering found, each in its words whole. Each drawing is applied, as the
//! Python applied it (`apply_lowering`).

use std::collections::BTreeMap;

use cell_rust_proto::ledare::NamedCut;
use cell_rust_proto::ledare::cell::Body;
use lowering_cases::{drawn, first, refused, result_of};
use lowering_rust_proto::ledare::lowering;
use lowering_rust_proto::ledare::lowering::refused::Kind;
use rows_cases::Placed;
use rows_cases::single_cut_vias::{PDKS, UNFOUND, WHY, at_vias, misnamed, unlowered};

/// Why the lowering kept a via's one cut where no statement named it.
const NO_ROOM: &str = "the solve finds no room for a second cut";

/// The specimen's block on `pdk`, by its name, and its rows as `finish`'s
/// refusal reports them.
fn block(pdk: &str) -> (&'static str, &'static str) {
    match pdk {
        "gf180mcuD" => (
            "segment_bend_fc79c266e919",
            "Rows:\nNative frames, left to right, aligned at the middles of rows r0, r1_lift's \
            rails; gaps between them (nm): (2360,), stated as (2360,):\nframe 'r0', its axis at \
            x = 0 um:\n  resistors('R0', name='r0', tap='down'): active x = -0.9 to 0.9 um, y = -1.68 to 6.62 \
            um\n  minimum gaps (nm): ()\nframe 'r1', its axis at x = 4.48 um:\n  \
            resistors('R1', name='r1', tap='down'): active x = 3.58 to 5.38 um, y = 9.52 to 17.82 um\n  \
            tap(\"vss\", name=\"r1_lift\"): active x = 3.42 to 5.54 um, y = -1.67 to -1.31 \
            um\n  minimum gaps (nm): (10670,)",
        ),
        "sky130A" => (
            "segment_bend_954b147d49ce",
            "Rows:\nNative frames, left to right, aligned at the middles of rows r0, r1_lift's \
            rails; gaps between them (nm): (2520,), stated as (2520,):\nframe 'r0', its axis at \
            x = 0 um:\n  resistors('R0', name='r0', tap='down'): active x = -0.635 to 0.635 um, y = -2.805 \
            to 8.08 um\n  minimum gaps (nm): ()\nframe 'r1', its axis at x = 4.04 um:\n  \
            resistors('R1', name='r1', tap='down'): active x = 3.405 to 4.675 um, y = 10.85 to 21.735 \
            um\n  tap(\"vss\", name=\"r1_lift\"): active x = 3.28 to 4.8 um, y = -2.73 to \
            -2.56 um\n  minimum gaps (nm): (13285,)",
        ),
        _ => panic!("no specimen on {pdk}"),
    }
}

/// What `request`'s first request drew, applied to `placed`.
fn applied(placed: &mut Placed, request: lowering::Request) -> lowering::Result {
    let result = result_of(&first(request));
    placed.apply(&result);
    result
}

/// The name of `placed`'s cut between m1 and m2.
fn via1(placed: &Placed) -> String {
    let tech = &placed.inputs.tech;
    let at = tech.cut_between("m1", "m2").expect("via1");
    tech.pdk().layout.cuts[at].name.clone()
}

/// How many cuts of via1 each via drew (the test's `_cuts`), by via.
fn cuts(placed: &Placed, result: &lowering::Result) -> BTreeMap<String, usize> {
    let via1 = via1(placed);
    let mut found = BTreeMap::new();
    for owned in &drawn(result).shapes {
        if owned.shape.as_option().is_some_and(|s| s.layer == via1) {
            *found.entry(owned.owner.clone()).or_default() += 1;
        }
    }
    found
}

/// `vj`'s, `vp`'s and `vq`'s cuts.
fn counts(vj: usize, vp: usize, vq: usize) -> BTreeMap<String, usize> {
    BTreeMap::from([("vj".into(), vj), ("vp".into(), vp), ("vq".into(), vq)])
}

/// Why the lowerings kept vias at one cut, by via (`Layout._cuts_kept`).
fn kept(placed: &Placed) -> BTreeMap<String, String> {
    placed
        .drawing
        .own
        .cuts_kept
        .entries()
        .iter()
        .cloned()
        .collect()
}

/// A named cut's via, cut layer and corner (the test's `_by_via`).
fn by_via(named: &NamedCut) -> (String, String, i64, i64) {
    let cut = named.cut.as_option().expect("the cut");
    let at = cut.rect.as_option().expect("its rect");
    (named.via.clone(), cut.layer.clone(), at.x0, at.y0)
}

/// Unstated, the lowering makes room for a second cut at every via, and
/// keeps the pads' one cut, which it says why it kept; stated at the pads,
/// it doesn't try there, and the corner's via takes two all the same.
/// `finish` records the statement and the cuts that the named vias drew in
/// the cell, for the redundant cuts' check.
#[test]
fn the_named_vias_keep_one_cut_and_the_others_take_two() {
    for pdk in PDKS {
        let (mut unstated, request) = at_vias(pdk, &[], false);
        let result = applied(&mut unstated.placed, request);
        assert_eq!(cuts(&unstated.placed, &result), counts(2, 1, 1), "{pdk}");
        assert_eq!(
            kept(&unstated.placed),
            BTreeMap::from([("vp".into(), NO_ROOM.into()), ("vq".into(), NO_ROOM.into())]),
            "{pdk}"
        );
        let (mut stated, request) = at_vias(pdk, &["vp", "vq"], false);
        let result = applied(&mut stated.placed, request);
        assert_eq!(cuts(&stated.placed, &result), counts(2, 1, 1), "{pdk}");
        assert_eq!(kept(&stated.placed), BTreeMap::new(), "{pdk}");
        let via1 = via1(&stated.placed);
        let cell = stated.placed.finished();
        let Some(Body::Geometry(geometry)) = &cell.body else {
            panic!("the cell's geometry: {cell:?}");
        };
        assert_eq!(
            geometry.single_cuts,
            vec![parameters_rust_proto::ledare::SingleCuts {
                nets: vec!["link".into()],
                why: Some(WHY.into()),
                at: vec!["vp".into(), "vq".into()],
                ..Default::default()
            }],
            "{pdk}"
        );
        let mut named: Vec<NamedCut> = drawn(&result)
            .shapes
            .iter()
            .filter(|o| ["vp", "vq"].contains(&o.owner.as_str()))
            .filter(|o| o.shape.as_option().is_some_and(|s| s.layer == via1))
            .map(|o| NamedCut {
                via: o.owner.clone(),
                cut: o.shape.clone(),
                ..Default::default()
            })
            .collect();
        named.sort_by_key(by_via);
        let mut recorded = geometry.named_cuts.clone();
        recorded.sort_by_key(by_via);
        assert_eq!(recorded, named, "{pdk}");
        assert_eq!(recorded.len(), 2, "{pdk}");
    }
}

/// The corner's via, named, is drawn as the first solve drew it, one cut,
/// where unnamed it takes two.
#[test]
fn a_named_via_that_would_take_two_keeps_one() {
    for pdk in PDKS {
        let (mut case, request) = at_vias(pdk, &["vj", "vp", "vq"], false);
        let result = applied(&mut case.placed, request);
        assert_eq!(cuts(&case.placed, &result), counts(1, 1, 1), "{pdk}");
        assert_eq!(kept(&case.placed), BTreeMap::new(), "{pdk}");
    }
}

/// The pads' vias paired as mirror images take their cuts alike, so a
/// statement that names one names the other, as the lowering takes them
/// (`mirror_groups`).
#[test]
fn a_via_named_without_its_mirror_image_is_refused() {
    for pdk in PDKS {
        let (name, _) = block(pdk);
        let (_, request) = at_vias(pdk, &["vp"], true);
        assert_eq!(
            refused(&result_of(&first(request))),
            (
                Kind::REQUEST,
                format!(
                    "{name}: single_cuts(\"link\", at=\"vp\", why='the test\\'s subject'): names \
                    vp but not its mirror image vq, at which the lowering would make room for a \
                    second cut: name it too, as mirror images take their cuts alike"
                )
            )
        );
        let (mut both, request) = at_vias(pdk, &["vp", "vq"], true);
        let result = applied(&mut both.placed, request);
        assert_eq!(cuts(&both.placed, &result), counts(2, 1, 1), "{pdk}");
    }
}

/// A statement at a wire or a pin of the routing, or at a via of another
/// net than its own, is refused.
#[test]
fn a_name_of_no_via_of_the_nets_is_refused() {
    for pdk in PDKS {
        let (name, _) = block(pdk);
        let found: Vec<(Kind, String)> = misnamed(pdk)
            .into_iter()
            .map(|(_, _, request)| refused(&result_of(&first(request))))
            .collect();
        assert_eq!(
            found,
            [
                format!(
                    "{name}: single_cuts(\"link\", at=\"link.rise\", why='the test\\'s subject'): \
                    link.rise is a wire of the routing, not a via"
                ),
                format!(
                    "{name}: single_cuts(\"link\", at=\"p\", why='the test\\'s subject'): p is a \
                    pin of the routing, not a via"
                ),
                format!(
                    "{name}: single_cuts(\"b0\", at=\"vp\", why='the test\\'s subject'): vp is a \
                    via of link, not of the statement's nets"
                ),
            ]
            .map(|words| (Kind::REQUEST, words)),
            "{pdk}"
        );
    }
}

/// A name that is no routing object of the layout, as a picture edit that
/// renames a via leaves it, fails `finish`, which knows that no other
/// lowering will find it; and one where no lowering drew, on a layout drawn
/// directly, which has no routing objects to name.
#[test]
fn a_name_that_no_lowering_found_is_refused() {
    for pdk in PDKS {
        let (name, rows) = block(pdk);
        let (mut case, request) = at_vias(pdk, &UNFOUND, false);
        applied(&mut case.placed, request);
        assert_eq!(
            case.placed.finish(),
            Err(format!(
                "{name}:\n  single_cuts(\"link\", at=(\"via.E.sink1+3\", \"vp\", \"vq\"), \
                why='the test\\'s subject'): via.E.sink1+3 is no routing object of the layout: \
                name the vias as its routing names them, and again after an edit renames \
                them\n\n{rows}"
            ))
        );
        let mut case = unlowered(pdk);
        assert_eq!(
            case.placed.finish(),
            Err(format!(
                "{name}:\n  port link has no pin\n  single_cuts(\"link\", at=\"vp\", why='the \
                test\\'s subject') names vias, but the layout lowers no routing, whose vias at \
                names: a layout drawn directly states its nets' single cuts whole\n\n{rows}"
            ))
        );
    }
}
