// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The end pads that the sign-off program records of a cell
//! (decisions/routing.md, "The lowering keeps the room of the end pad
//! ..."), as the DMF.5 marker's reader reads them (`stated_pad_why`,
//! `measured_pad_blocker`, `unflagged_ends`), on the program's reports of
//! the fixtures (end_pads_fixtures.py), as excepted_end_pads_test.py read
//! them in process until step 16i-15f of proposals/done/layout_in_rust.md: the
//! ends of one cut that a flattened subcell and its placer each judged,
//! each recorded with its drawing, a statement explaining its own
//! drawing's end alone; and an end that no pass judged among the assembled
//! metal. The records alone, the cuts that a `no_end_pads` excepts among
//! them, are records_tests.rs'; the records of these fixtures whole, the
//! golden test's (testdata/guidelines_reports_golden.txtpb).

use cell_rust_proto::ledare::{EndPadStatus, Geometry, cell};
use drc_proto::drc::{Place, Rect, Violation};
use guidelines::{Finding, Source, measured_pad_blocker, stated_pad_why, unflagged_ends};
use report_rust_proto::ledare::SignoffReport;
use signoff_fixtures::{library, report};

const PACKAGE: &str = "ledare/signoff/guidelines";

/// The PDK that every fixture is drawn and read on.
const PDK: &str = "gf180mcuD";

/// The marker of via1's end pads on m1, which most cases read.
const VIA1: &str = "DMF.5_Via1_Metal1";

/// The via that most fixtures draw, in nm (end_pads_fixtures.py's `_CUT`).
const CUT: [i64; 4] = [100, 100, 360, 360];

/// The perpendicular subcell's via where its placer placed it, moved by
/// (5000, 3000) and mirrored about the x axis
/// (`PERPENDICULAR_TURN`).
const MOVED: [i64; 4] = [5100, 2640, 5360, 2900];

/// The reason of the perpendicular subcell's statement
/// (`PERPENDICULAR_WHY`).
const SUBCELL_WHY: &str = "the subcell's measured coupling";

/// The program's report of the fixture `case`.
fn found(case: &str) -> SignoffReport {
    report(PACKAGE, &format!("{case}_{PDK}"))
}

/// A DMF.5 marker in the cell `top` over `r`.
fn marker(r: [i64; 4]) -> Violation {
    Violation {
        places: vec![Place {
            cell: "top".into(),
            bounds_nm: Some(Rect {
                x0: r[0],
                y0: r[1],
                x1: r[2],
                y1: r[3],
                ..Default::default()
            })
            .into(),
            ..Default::default()
        }],
        ..Default::default()
    }
}

/// What `stated_pad_why` says of the marker `output` over `r`, of `source`,
/// on `found`'s records.
fn why(found: &SignoffReport, output: &str, r: [i64; 4], source: Source) -> String {
    let violation = marker(r);
    let finding = Finding {
        output,
        violation: &violation,
        source: source.into(),
    };
    stated_pad_why(&finding, Some(found)).to_string()
}

/// What `measured_pad_blocker` says of a generated via1 marker over `r` on
/// `found`'s records.
fn blocker(found: &SignoffReport, r: [i64; 4]) -> String {
    let violation = marker(r);
    let finding = Finding {
        output: VIA1,
        violation: &violation,
        source: Source::GENERATED.into(),
    };
    measured_pad_blocker(&finding, Some(found)).to_string()
}

/// `items`, sorted, as Python's `sorted` orders tuples of strs and bools.
fn sorted<T: Ord>(mut items: Vec<T>) -> Vec<T> {
    items.sort();
    items
}

/// The subcells of the fixture `case`'s top cell, each by its path and the
/// blocks that its drawing placed.
fn subcells(case: &str) -> Vec<(String, Vec<String>)> {
    let library = library(PACKAGE, &format!("{case}_{PDK}"));
    let top = library
        .cells
        .iter()
        .find(|c| c.name == library.top)
        .expect("the top cell");
    let geometry: &Geometry = match &top.body {
        Some(cell::Body::Geometry(geometry)) => geometry,
        _ => panic!("{case}'s top cell has no geometry"),
    };
    sorted(
        geometry
            .subcells
            .iter()
            .map(|s| (s.path.clone(), s.instances.clone()))
            .collect(),
    )
}

fn text(items: &[&str]) -> Vec<String> {
    items.iter().map(|s| s.to_string()).collect()
}

/// The ends of one cut that two drawings judged, a flattened subcell's and
/// its placer's: each carries its drawing and its direction.
#[test]
fn each_end_carries_its_drawing_and_direction() {
    let found = found("perpendicular_drawn");
    let mut ends: Vec<_> = found
        .end_pads
        .iter()
        .map(|o| (o.scope.clone(), o.along.clone(), o.status.as_known()))
        .collect();
    ends.sort_by(|a, b| (&a.0, &a.1).cmp(&(&b.0, &b.1)));
    assert_eq!(
        ends,
        [
            (
                String::new(),
                "y".to_string(),
                Some(EndPadStatus::END_PAD_DRAWN),
            ),
            (
                "first".to_string(),
                "x".to_string(),
                Some(EndPadStatus::END_PAD_STATED_NO_END_PADS),
            )
        ]
    );
    assert_eq!(
        found
            .stated_no_end_pads
            .iter()
            .map(|s| s.scope.as_str())
            .collect::<Vec<_>>(),
        ["first"]
    );
    assert_eq!(
        sorted(
            found
                .end_pad_landings
                .iter()
                .map(|x| (x.scope.clone(), x.along.clone()))
                .collect()
        ),
        [
            (String::new(), "y".to_string()),
            ("first".to_string(), "x".to_string())
        ]
    );
    // The cell's end is at the subcell's via where the cell placed it.
    let mine = found.end_pads.iter().find(|o| o.scope.is_empty()).unwrap();
    let cut = mine
        .cut
        .as_option()
        .and_then(|c| c.rect.as_option())
        .unwrap();
    assert_eq!([cut.x0, cut.y0, cut.x1, cut.y1], MOVED);
}

/// The subcell's statement explains its own end alone.
#[test]
fn the_subcells_statement_explains_its_own_end_alone() {
    assert_eq!(
        why(
            &found("perpendicular_drawn"),
            VIA1,
            MOVED,
            Source::GENERATED
        ),
        SUBCELL_WHY
    );
    let blocked = found("perpendicular_blocked");
    assert_eq!(why(&blocked, VIA1, MOVED, Source::GENERATED), "");
    assert_eq!(
        blocker(&blocked, MOVED),
        "metal or cut spacing, or abutment"
    );
    let bare = found("perpendicular_bare");
    assert_eq!(why(&bare, VIA1, MOVED, Source::GENERATED), "");
    assert_eq!(blocker(&bare, MOVED), "");
}

/// No outcome at the cut: its landings are its ends. The subcell's
/// statement explains its own line's end where the cell lands no metal
/// there, and not the cell's line's, which has no reason.
#[test]
fn a_cut_that_no_pass_judged_is_its_landings() {
    let unlanded = found("perpendicular_unjudged_unlanded");
    assert!(unlanded.end_pads.is_empty());
    assert_eq!(why(&unlanded, VIA1, MOVED, Source::GENERATED), SUBCELL_WHY);
    let landed = found("perpendicular_unjudged");
    assert_eq!(why(&landed, VIA1, MOVED, Source::GENERATED), "");
    assert_eq!(blocker(&landed, MOVED), "");
}

/// A contact at the end of a narrow poly line, whose statement of poly
/// excepts it: its poly end is recorded, the cell's, and the statement
/// explains a DMF.5 marker of the contact on poly.
#[test]
fn a_stated_contacts_poly_end_is_read() {
    let found = found("contact_poly");
    assert_eq!(
        found
            .end_pad_landings
            .iter()
            .map(|x| (x.metal.as_str(), x.along.as_str(), x.scope.as_str()))
            .collect::<Vec<_>>(),
        [("poly", "x", "")]
    );
    assert_eq!(
        why(
            &found,
            "DMF.5_Contact_Poly2",
            [-110, -110, 110, 110],
            Source::BLOCK
        ),
        "gate head"
    );
}

/// Two ends of one cut on m1, along x and along y, which the cell's pass
/// judged apart: the one along x padded, the one along y without room. The
/// marker is the blocker's; the padded end lends the other nothing.
#[test]
fn a_cuts_two_ends_on_one_metal_are_each_their_own() {
    let found = found("two_ends");
    let mut ends: Vec<_> = found
        .end_pads
        .iter()
        .map(|o| (o.along.clone(), o.status.as_known()))
        .collect();
    ends.sort_by(|a, b| a.0.cmp(&b.0));
    assert_eq!(
        ends,
        [
            ("x".to_string(), Some(EndPadStatus::END_PAD_DRAWN)),
            ("y".to_string(), Some(EndPadStatus::END_PAD_BLOCKED))
        ]
    );
    assert_eq!(blocker(&found, CUT), "no room");
}

/// A placed block's via, its m1 a square about its cut, which its statement
/// excepts; the parent's m1 runs into the cut, the only end there, which no
/// statement of the parent's covers: the end is the parent's, and the
/// block's statement doesn't explain a marker of it.
#[test]
fn a_blocks_statement_explains_no_end_that_its_parent_draws() {
    let found = found("block_statement");
    assert_eq!(
        sorted(
            found
                .end_pad_landings
                .iter()
                .map(|x| (x.cell.clone(), x.along.clone(), x.scope.clone()))
                .collect()
        ),
        [("top".to_string(), "x".to_string(), String::new())]
    );
    assert_eq!(why(&found, VIA1, CUT, Source::BLOCK), "");
}

/// A block's generated via, its end without a pad for want of room, and
/// the parent's m1 joining the block's landing beside the cut, an end along
/// y that no pass judged: the block's blocker explains its own end alone,
/// and the marker stands unexplained; the block placed alone, its blocker
/// explains it.
#[test]
fn an_end_that_no_outcome_judged_needs_its_own_evidence() {
    let found = found("unjudged_end");
    assert_eq!(
        sorted(
            found
                .end_pad_landings
                .iter()
                .filter(|x| x.cell == "top")
                .map(|x| (x.along.clone(), x.scope.clone()))
                .collect()
        ),
        [
            ("x".to_string(), "X1".to_string()),
            ("y".to_string(), String::new())
        ]
    );
    assert_eq!(blocker(&found, CUT), "");
    assert_eq!(blocker(&self::found("unjudged_end_alone"), CUT), "no room");
}

/// A block's end that its pass left without a pad at its boundary, with no
/// direction and with one, under a parent's m1 that covers the cut and the
/// line's end: the block's outcome stands under the block alone, and under
/// the parent no end of it is left that the deck doesn't flag. Where the
/// parent's metal only lands beside the end, the end still reads under the
/// parent.
#[test]
fn a_blocks_end_that_its_parent_covers_is_none_of_the_parents() {
    for along in ["undirected", "along_x"] {
        let covered = found(&format!("covered_{along}"));
        assert_eq!(
            covered
                .end_pads
                .iter()
                .map(|o| (o.cell.as_str(), o.why.as_str(), o.along.as_str()))
                .collect::<Vec<_>>(),
            [("block", "cell boundary", "x")],
            "{along}"
        );
        assert_eq!(unflagged_ends(&[], &covered, "top"), Vec::<usize>::new());
        let beside = found(&format!("covered_{along}_beside"));
        assert_eq!(
            sorted(
                beside
                    .end_pads
                    .iter()
                    .map(|o| (o.cell.clone(), o.scope.clone(), o.along.clone()))
                    .collect()
            ),
            [
                ("block".to_string(), String::new(), "x".to_string()),
                ("top".to_string(), "X1".to_string(), "x".to_string())
            ],
            "{along}"
        );
    }
}

/// A block's via without room, and the parent's strip beside the line past
/// its far station: the parent's metal draws the end too, which the
/// block's pass never judged, so the block's blocker stands under the block
/// alone. The parent's own via on the block's rail, whose end its pass
/// judged among its own metal: its blocker explains the marker, its strip
/// there or not.
#[test]
fn a_blocks_blocker_explains_no_end_that_its_parent_changed() {
    let changed = found("changed");
    assert_eq!(
        changed
            .end_pads
            .iter()
            .map(|o| (o.cell.as_str(), o.along.as_str(), o.scope.as_str()))
            .collect::<Vec<_>>(),
        [("block", "x", "")]
    );
    assert_eq!(
        changed
            .end_pad_landings
            .iter()
            .filter(|x| x.cell == "top")
            .map(|x| (x.along.as_str(), x.scope.as_str()))
            .collect::<Vec<_>>(),
        [("x", ""), ("x", "X1")]
    );
    assert_eq!(blocker(&changed, CUT), "");
    assert_eq!(blocker(&found("changed_alone"), CUT), "no room");
    for case in ["rail", "rail_strip"] {
        assert_eq!(blocker(&found(case), CUT), "metal spacing", "{case}");
    }
}

/// The parent's own via on a block's m1 rail, at its end: the parent's
/// pass measured a blocker for the rail's end, and the reader takes it for
/// the marker; so too where the via's drawing is a subcell `held` that
/// places the block, which its placer flattened, the scope recording the
/// block as `held`'s, loaded back from its library or not, and where
/// `held` is a block placed itself.
#[test]
fn a_parents_blocker_explains_the_blocks_end_it_judged() {
    let parents = found("parents_via");
    assert_eq!(
        parents
            .end_pads
            .iter()
            .map(|o| (o.along.as_str(), o.scope.as_str()))
            .collect::<Vec<_>>(),
        [("x", "")]
    );
    assert_eq!(
        parents
            .end_pad_landings
            .iter()
            .map(|x| (x.along.as_str(), x.scope.as_str()))
            .collect::<Vec<_>>(),
        [("x", "X1")]
    );
    assert_eq!(blocker(&parents, CUT), "metal spacing");
    assert_eq!(
        subcells("held_flattened"),
        [("held".to_string(), text(&["X1"]))]
    );
    for case in ["held_flattened", "held_loaded", "held_block"] {
        let held = found(case);
        assert!(
            held.end_pads
                .iter()
                .any(|o| (o.cell.as_str(), o.along.as_str(), o.scope.as_str())
                    == ("top", "x", "held")),
            "{case}"
        );
        assert_eq!(blocker(&held, CUT), "metal spacing", "{case}");
    }
}

/// The parent-via case two subcells deep, `outer` placing `held`, each
/// flattened by its placer: the blocker stands, `outer/held`'s; where a
/// strip of the cell's, or of `outer`'s, beside the rail reaches its far
/// station, neither drawing is within `outer/held`, and the blocker explains
/// no marker.
#[test]
fn a_nested_subcells_blocker_is_of_its_deepest_placer() {
    assert_eq!(
        subcells("nested_flattened"),
        [
            ("outer".to_string(), text(&["X1"])),
            ("outer/held".to_string(), text(&["X1"]))
        ]
    );
    for case in ["nested_flattened", "nested_loaded"] {
        let nested = found(case);
        assert_eq!(
            nested
                .end_pads
                .iter()
                .map(|o| (o.cell.as_str(), o.along.as_str(), o.scope.as_str()))
                .collect::<Vec<_>>(),
            [("top", "x", "outer/held")],
            "{case}"
        );
        assert_eq!(blocker(&nested, CUT), "metal spacing", "{case}");
    }
    for case in ["nested_strip_top", "nested_strip_outer"] {
        let nested = found(case);
        assert!(nested.end_pads.is_empty(), "{case}");
        assert_eq!(blocker(&nested, CUT), "", "{case}");
    }
}

/// A block's via without room, its one end there recorded with no
/// direction, and the parent widening the line past its far station and
/// bridging the landing to the block's rail: under the parent the cut's
/// one end runs along y, the block's rail's, which the block's pass never
/// judged; the blocker is of the end along x, as its cell judged it, and
/// explains no marker of the parent's.
#[test]
fn an_undirected_blocker_is_of_the_end_that_its_cell_judged() {
    let found = found("undirected");
    assert_eq!(
        found
            .end_pads
            .iter()
            .map(|o| (o.cell.as_str(), o.why.as_str(), o.along.as_str()))
            .collect::<Vec<_>>(),
        [("block", "no room", "x")]
    );
    assert_eq!(
        found
            .end_pad_landings
            .iter()
            .filter(|x| x.cell == "top")
            .map(|x| (x.along.as_str(), x.scope.as_str()))
            .collect::<Vec<_>>(),
        [("y", "X1")]
    );
    assert_eq!(blocker(&found, CUT), "");
}
