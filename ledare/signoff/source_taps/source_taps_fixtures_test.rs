// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The source's distance to its taps' check on rows that the rows draw on
//! both PDKs and cells made of them (source_taps_fixtures.py), read as the
//! sign-off program reads them (`signoff_cells::Cells`): each source that it
//! measures (`Cells::sources`), and its findings and the devices that it
//! holds by the tests' rule, gf180mcuD's 14.3.4 item 3, on both PDKs. Rows
//! drawn again from what the cells record, each source at its least where
//! the rows stack its taps, and further where a gap is asked for; routing,
//! a feed and a wire that are no part of the rows; the rows' least figures
//! that the cell records; a tap of four rows of contacts, rows of frames of
//! their own, a butted tap, a placed block's taps; rows drawn again that
//! aren't the cell's, each a RebuildError's words; fingers of two widths;
//! flattened subcells' rows in their frames, and a cell's own; a ring's
//! columns; a deep chain; the check's run by each PDK's answer; and the
//! program's reports of them, each finding whole, whose part that the check
//! writes is the golden test's (testdata/source_taps_reports_golden.txtpb).

use std::collections::BTreeSet;

use geometry::{Rect, Transform};
use pdk_rust_proto::ledare::Unchecked;
use report_rust_proto::ledare::SignoffFinding;
use signoff_cells::{Failure, Source, direction_word, side_word};
use signoff_fixtures::{cells, flat, geometry, named, own, report, signoff};
use signoff_rust_proto::ledare::{SourceTapDistance, source_tap_distance as answer};

const PACKAGE: &str = "ledare/signoff/source_taps";
const PDKS: [&str; 2] = ["gf180mcuD", "sky130A"];
const HAZARD: &str = "source_tap_distance";

/// The tests' rule: gf180mcuD's answer, by 14.3.4 item 3, which the
/// fixtures' reports are written by on both PDKs.
fn item_3() -> SourceTapDistance {
    signoff(PACKAGE, "gf180mcuD")
        .source_tap_distance
        .as_option()
        .cloned()
        .expect("14.3.4 item 3")
}

/// Each source that the check measures of `fixture`.
fn sources(fixture: &str) -> Vec<Source> {
    cells(PACKAGE, fixture)
        .sources()
        .unwrap_or_else(|e| panic!("{fixture}: {e:?}"))
}

/// The one source of `fixture`.
fn the_source(fixture: &str) -> Source {
    let found = sources(fixture);
    assert_eq!(found.len(), 1, "{fixture}: {found:?}");
    found[0].clone()
}

/// The source of `fixture` of `device`, which has one.
fn of(found: &[Source], device: &str) -> Source {
    let of: Vec<&Source> = found.iter().filter(|s| s.device == device).collect();
    assert_eq!(of.len(), 1, "{device}: {found:?}");
    of[0].clone()
}

fn devices(found: &[Source]) -> BTreeSet<&str> {
    found.iter().map(|s| s.device.as_str()).collect()
}

/// That `source` stands at its least.
fn at_least(source: &Source) -> bool {
    source.distance == source.least as f64
}

/// The check's findings of `fixture` by the tests' rule, and the devices
/// that it holds.
fn found(fixture: &str) -> (Vec<SignoffFinding>, usize) {
    cells(PACKAGE, fixture)
        .source_taps(&item_3())
        .unwrap_or_else(|e| panic!("{fixture}: {e:?}"))
}

fn items(fixture: &str) -> Vec<String> {
    found(fixture).0.into_iter().map(|f| f.item).collect()
}

/// The words of the RebuildError of `fixture`'s rows drawn again.
fn rebuild(fixture: &str) -> String {
    match cells(PACKAGE, fixture).sources() {
        Err(Failure::Rebuild(words)) => words,
        other => panic!("{fixture}: {other:?}"),
    }
}

/// The report's errors of the check in `fixture`'s report.
fn errors(fixture: &str) -> Vec<String> {
    report(PACKAGE, fixture)
        .errors
        .into_iter()
        .filter(|e| e.hazard == HAZARD)
        .map(|e| e.reason)
        .collect()
}

fn rect(r: Option<&cell_rust_proto::ledare::Rect>) -> Rect {
    let r = r.cloned().unwrap_or_default();
    Rect {
        x0: r.x0,
        y0: r.y0,
        x1: r.x1,
        y1: r.y1,
    }
}

/// MA and MB, of two fingers each, gated by nets of their own, in a
/// mirrored row, "MA MB | MB MA", their gates' heads facing the tap row
/// beside it, as near as the rows stack them: each source at exactly the
/// least of the row as the rows draw it from the plan that the cell
/// records, on both PDKs; and, without that record, a RebuildError, as the
/// check can't draw the row again.
#[test]
fn a_mirrored_row_is_drawn_as_planned() {
    for pdk in PDKS {
        let measured = sources(&format!("gates_mirrored_{pdk}"));
        assert_eq!(devices(&measured), BTreeSet::from(["MA", "MB"]));
        for source in &measured {
            assert!(at_least(source), "{source:?}");
        }
        let words = rebuild(&format!("gates_mirrored_unrecorded_{pdk}"));
        assert!(words.contains("fingers of MA, MB stand in no"), "{words}");
    }
}

/// MG's row 2 um from its tap row falls short, though an m1 wire joins its
/// head's contact to the tap's, which neither row draws: the least is of
/// the rows' own shapes, on both PDKs.
#[test]
fn routing_between_the_rows_is_no_part_of_them() {
    for pdk in PDKS {
        let fixture = format!("wired_{pdk}");
        let source = the_source(&fixture);
        assert_eq!(source.device, "MG");
        assert!(source.distance >= 2000.0, "{source:?}");
        assert!(source.least < 2000, "{source:?}");
        assert_eq!(items(&fixture), ["MG"]);
    }
}

/// MG's row 2 um from its tap row, with the wire from its head's contact
/// down to the tap's as wide as the tap is long, over every contact of the
/// tap: the tap is the rows', its rail as tall as they draw it, so the
/// least is as it was and MG falls short.
#[test]
fn a_feed_as_wide_as_the_tap_is_no_part_of_it() {
    for pdk in PDKS {
        let before = the_source(&format!("wired_{pdk}"));
        let source = the_source(&format!("wired_wide_{pdk}"));
        assert_eq!(source.least, before.least);
        assert!(source.distance >= 2000.0, "{source:?}");
        assert_eq!(items(&format!("wired_wide_{pdk}")), ["MG"]);
    }
}

/// MH, matched to nothing, its gates' head facing its tap row, 20 nm
/// further from it than the rows stack it, with a wire on its gate's net
/// from its head's contact 120 nm towards the tap, past the pad that the
/// rows draw an unmatched head: the least is as it is without the wire, and
/// MH falls short by the 20 nm, on both PDKs.
#[test]
fn a_wire_leaving_a_head_moves_no_limit() {
    for pdk in PDKS {
        let stacked = the_source(&format!("headed_{pdk}"));
        assert!(at_least(&stacked), "{stacked:?}");
        let source = the_source(&format!("headed_reach_{pdk}"));
        assert_eq!(source.least, stacked.least);
        assert_eq!(source.distance, (stacked.least + 20) as f64);
        assert_eq!(items(&format!("headed_reach_{pdk}")), ["MH"]);
    }
}

/// MH, a finger 2 um wide, its gates' head facing its tap row, poly to
/// diffusion at the PDK's least as the block states, which the cell
/// records, 5 nm further from it than the rows stack them: the check,
/// through the program's report and the cell's library, draws the row at
/// the least figures as the rows did, so MH falls short by the 5 nm, on
/// both PDKs. On gf180mcuD the relaxed figure, DFM.7's, would stand the tap
/// 10 nm further.
#[test]
fn the_rows_least_figures_are_the_cells() {
    for pdk in PDKS {
        let stacked = the_source(&format!("headed_poly_{pdk}"));
        assert!(at_least(&stacked), "{stacked:?}");
        let wider = the_source(&format!("headed_wide_{pdk}"));
        if pdk == "gf180mcuD" {
            assert_eq!(wider.least - stacked.least, 10);
        }
        let fixture = format!("headed_poly_5_{pdk}");
        assert_eq!(errors(&fixture), Vec::<String>::new());
        let found: Vec<SignoffFinding> = report(PACKAGE, &fixture)
            .findings
            .into_iter()
            .filter(|f| f.hazard == HAZARD)
            .collect();
        assert_eq!(found.len(), 1, "{fixture}");
        assert_eq!(found[0].item, "MH");
        assert!((found[0].limit - stacked.least as f64 / 1000.0).abs() < 5e-8);
        assert!((found[0].value - (stacked.least + 5) as f64 / 1000.0).abs() < 5e-8);
    }
}

/// MH's tap row of four rows of contacts, taller than the one finger that
/// it spans is long, its gates' head facing it 20 nm further than the rows
/// stack them: the tap is drawn again along x, as the cell records a tap
/// row, so MH falls short by the 20 nm, on both PDKs.
#[test]
fn a_short_tap_of_four_rows_is_drawn_along_its_row() {
    for pdk in PDKS {
        let at = format!("headed_rows4_{pdk}");
        let taps: Vec<Rect> = own(PACKAGE, &at)
            .into_iter()
            .filter(|s| s.layer == "tap")
            .map(|s| s.rect)
            .collect();
        assert_eq!(taps.len(), 1, "{at}");
        assert!(taps[0].height() > taps[0].width(), "{at}");
        let stacked = the_source(&at);
        assert!(at_least(&stacked), "{stacked:?}");
        let source = the_source(&format!("headed_rows4_20_{pdk}"));
        assert_eq!(source.least, stacked.least);
        assert_eq!(source.distance, (stacked.least + 20) as f64);
        assert_eq!(items(&format!("headed_rows4_20_{pdk}")), ["MH"]);
    }
}

/// MA's and MB's rows, in frames of their own whose diffusion shares a band
/// across, turned opposite ways, MA 20 nm further from its tap than the rows
/// stack them: each row is drawn from its own plan, so MA falls short by
/// the 20 nm, and MB, at its least, doesn't, on both PDKs.
#[test]
fn each_frames_row_is_its_own() {
    for pdk in PDKS {
        let stacked = sources(&format!("framed_{pdk}"));
        for source in &stacked {
            assert!(at_least(source), "{source:?}");
        }
        let fixture = format!("framed_20_{pdk}");
        let measured = sources(&fixture);
        let (ma, mb) = (of(&measured, "MA"), of(&measured, "MB"));
        assert_eq!(ma.least, of(&stacked, "MA").least);
        assert_eq!(ma.distance, (of(&stacked, "MA").least + 20) as f64);
        assert!(at_least(&mb), "{mb:?}");
        assert_eq!(items(&fixture), ["MA"]);
    }
}

/// MH 20 nm further from its tap row than the rows stack them, the tap
/// row's rail recorded 2 um taller than the cell drew it, which would raise
/// the limit past the 20 nm: the tap row drawn again reaches past the
/// cell's metal, a RebuildError naming it, which the program's report gives
/// as the check's error, not a limit.
#[test]
fn a_rail_recorded_taller_than_drawn_is_an_error() {
    for pdk in PDKS {
        let fixture = format!("rail_taller_{pdk}");
        let words = rebuild(&fixture);
        assert!(
            words.contains("the tap row at") && words.contains("isn't all drawn"),
            "{words}"
        );
        assert_eq!(errors(&fixture), [words]);
    }
}

/// MH's row, its head's pad or a strap of its source or drain on m1 drawn
/// 10 nm short of what the rows draw at its edge, so that the row drawn
/// again, its diffusion and contacts the cell's, reaches past the cell's
/// metal: a RebuildError naming the row.
#[test]
fn metal_drawn_smaller_than_the_rows_draw_it_is_an_error() {
    for pdk in PDKS {
        for which in ["head", "strap"] {
            let words = rebuild(&format!("trimmed_{which}_{pdk}"));
            let at = words.find("the row of MH at").expect(&words);
            let m1 = words[at..].find(" m1 ").expect(&words);
            assert!(words[at + m1..].contains("isn't all"), "{words}");
        }
    }
}

/// MA's and MB's frames, MA 20 nm further from its tap than the rows stack
/// them, without the transistor rows' records: no row is held to another's,
/// but the check can't draw them again, a RebuildError that the program's
/// report gives as the check's error, its only one, the hazard unchecked.
#[test]
fn rows_without_their_records_are_an_error() {
    for pdk in PDKS {
        let fixture = format!("framed_bare_{pdk}");
        let words = rebuild(&fixture);
        assert!(words.contains("fingers of MA, MB stand in no"), "{words}");
        let found = report(PACKAGE, &fixture);
        let hazards: Vec<&str> = found.errors.iter().map(|e| e.hazard.as_str()).collect();
        assert_eq!(hazards, [HAZARD]);
        assert!(!found.checked.iter().any(|h| h == HAZARD));
    }
}

/// MH 20 nm further from its tap row than the rows stack them, and
/// diffusion on its drain's net drawn against its drain, 300 nm towards
/// the tap, joined to the row along an edge alone: the row drawn again
/// isn't the cell's, a RebuildError, never 300 nm more of the source's
/// allowance.
#[test]
fn diffusion_drawn_beyond_the_row_is_an_error() {
    for pdk in PDKS {
        let words = rebuild(&format!("grown_{pdk}"));
        let at = words.find("the row of MH at").expect(&words);
        assert!(words[at..].contains(" diff isn't"), "{words}");
    }
}

/// MS's and MH's butted row, "MS / MH", MS's butted tap MH's source's
/// nearest: the tap is drawn again as its row draws it, which butts it
/// against the row's diffusion, so MH's source meets its limit, as far
/// within the row as it stands, on both PDKs; the same tap drawn 20 nm off
/// the row, past where its row draws it, isn't the cell's row, a
/// RebuildError.
#[test]
fn a_butted_tap_of_the_sources_row_is_its_rows() {
    for pdk in PDKS {
        let fixture = format!("butted_{pdk}");
        let rows = geometry(PACKAGE, &fixture).transistor_rows;
        assert_eq!(rows.len(), 1);
        assert!(rows[0].butted);
        let active = rect(rows[0].active.as_option());
        let source = the_source(&fixture);
        assert_eq!(source.device, "MH");
        assert!(["left", "right"].contains(&source.side), "{source:?}");
        let tap = source.tap.expect("a tap");
        assert!(tap.touches(&active), "{tap:?}");
        assert!(at_least(&source), "{source:?}");
        assert_eq!(found(&fixture), (Vec::new(), 1));
        // The fixture moved that tap, the source's nearest, off the row.
        let off = format!("butted_off_{pdk}");
        let taps = |f: &str| -> BTreeSet<(i64, i64, i64, i64)> {
            own(PACKAGE, f)
                .into_iter()
                .filter(|s| s.layer == "tap")
                .map(|s| (s.rect.x0, s.rect.y0, s.rect.x1, s.rect.y1))
                .collect()
        };
        let moved: Vec<_> = taps(&fixture).difference(&taps(&off)).copied().collect();
        assert_eq!(moved, [(tap.x0, tap.y0, tap.x1, tap.y1)]);
        rebuild(&off);
    }
}

/// MH's heads facing X1, a placed block whose own tap row, or a butted tap
/// of its own butted row, is MH's source's nearest: the tap is drawn again
/// as the rows draw it in X1's cell, where X1's placement puts it, the
/// butted tap's row stacked as the rows stack it; MH meets its limit where
/// it stands at it, and falls short 20 nm further, on both PDKs.
#[test]
fn a_placed_blocks_taps_are_drawn_again_where_they_stand() {
    for pdk in PDKS {
        for case in ["placed", "placed_butted"] {
            let source = the_source(&format!("{case}_{pdk}"));
            assert_eq!(source.side, "top", "{case}_{pdk}");
            assert!(at_least(&source), "{source:?}");
            let further = format!("{case}_20_{pdk}");
            let source = the_source(&further);
            assert_eq!(source.distance, (source.least + 20) as f64, "{further}");
            assert_eq!(items(&further), ["MH"]);
        }
    }
}

/// The tap that MH's source measures to, at its least and 20 nm further, is
/// one of X1's, where X1's placement puts it: its tap row, or its butted
/// tap, which the fixtures stand over the middle of MH's source's region.
#[test]
fn a_placed_blocks_tap_is_the_one_measured() {
    for pdk in PDKS {
        for case in ["placed", "placed_20", "placed_butted", "placed_butted_20"] {
            let fixture = format!("{case}_{pdk}");
            let taps: Vec<Rect> = named(PACKAGE, &fixture)
                .into_iter()
                .filter(|(path, s)| path == "X1" && s.layer == "tap")
                .map(|(_, s)| s.rect)
                .collect();
            let source = the_source(&fixture);
            let tap = source.tap.expect("a tap");
            assert!(taps.contains(&tap), "{fixture}: {tap:?} of {taps:?}");
            if case.starts_with("placed_butted") {
                assert_eq!(tap.cx(), source.region.cx(), "{fixture}");
            }
        }
    }
}

/// MN's and MP's rows drawn as the rows draw them, then one of MN's
/// contacts taken out, or MN's row's recorded plan flipped over: the row
/// drawn again isn't the cell's, a RebuildError naming the row's devices,
/// which the program's report gives as the check's error, not a limit.
#[test]
fn a_row_drawn_again_otherwise_is_an_error() {
    for pdk in PDKS {
        for change in ["cut", "flipped"] {
            let fixture = format!("drawn_{change}_{pdk}");
            let words = rebuild(&fixture);
            assert!(words.contains("the row of MN at"), "{words}");
            assert_eq!(errors(&fixture), [words]);
            let found = report(PACKAGE, &fixture);
            assert!(!found.checked.iter().any(|h| h == HAZARD));
        }
    }
}

/// MA's source, 0.5 um narrower than MB's, stands 0.5 um further from the
/// tap row that the rows stack beside their row, and so does its limit:
/// neither falls short, on both PDKs.
#[test]
fn a_narrower_fingers_source_keeps_its_place_in_its_row() {
    for pdk in PDKS {
        let fixture = format!("mixed_{pdk}");
        let measured = sources(&fixture);
        assert_eq!(devices(&measured), BTreeSet::from(["MA", "MB"]));
        for source in &measured {
            assert!(at_least(source), "{source:?}");
        }
        assert_eq!(of(&measured, "MA").least - of(&measured, "MB").least, 500);
        assert_eq!(found(&fixture).0, Vec::new());
    }
}

/// A source's device, its region's corner, its distance and its least.
type Measured = (String, (i64, i64), f64, i128);

fn measured(found: &[Source], moved: impl Fn(&Rect) -> Rect) -> Vec<Measured> {
    let mut all: Vec<Measured> = found
        .iter()
        .map(|s| {
            let region = moved(&s.region);
            (
                s.device.clone(),
                (region.x0, region.y0),
                s.distance,
                s.least,
            )
        })
        .collect();
    all.sort_by(|a, b| a.partial_cmp(b).expect("no NaN"));
    all
}

/// The rows and taps of a subcell that the cell's drawing flattened,
/// turned 180 or mirrored, are drawn again in its frame from its records,
/// its fingers held by its rows, and each source measured where it stands
/// as in the subcell's own cell, the nearest tap found among the whole
/// cell's; with a gap between its rows and their taps, each falls short
/// alike.
#[test]
fn a_flattened_subcells_rows_are_drawn_again_in_its_frame() {
    let turns = [
        (
            "flat180",
            Transform {
                x: 40000,
                y: 30000,
                rotation: 180,
                mirror: false,
            },
        ),
        (
            "flatmirror",
            Transform {
                x: 40000,
                y: 30000,
                rotation: 0,
                mirror: true,
            },
        ),
    ];
    for pdk in PDKS {
        for (drawn, suffix) in [("drawn_up", ""), ("drawn_gap", "_gap")] {
            let own = sources(&format!("{drawn}_{pdk}"));
            for (turn, placed) in turns {
                let fixture = format!("{turn}{suffix}_{pdk}");
                let found = sources(&fixture);
                assert_eq!(
                    measured(&own, |r| placed.checked_rect(r).expect("within 64 bits")),
                    measured(&found, |r| *r),
                    "{fixture}"
                );
                assert_eq!(items(&fixture), items(&format!("{drawn}_{pdk}")));
            }
        }
    }
}

/// MN's row, its own tap row of vss below it and MS's row, drawn by a
/// subcell `first`, which passes by itself; flattened, turned 180 or
/// mirrored, 3 um above a tap row of vss of the cell's own, in a cell
/// whose n-well covers the subcell's tap, which is no tap of MN's region
/// there: each of MN's sources' nearest tap is the cell's, found among the
/// whole cell's, further than the rows stack a tap row beside MN's row, a
/// shortfall of the assembled cell alone.
#[test]
fn a_subcells_source_measures_to_the_cells_tap_where_its_own_is_lost() {
    for pdk in PDKS {
        let alone = format!("own_alone_{pdk}");
        assert!(sources(&alone).iter().any(|s| s.device == "MN"));
        assert_eq!(found(&alone).0, Vec::new());
        for turn in ["lost180", "lostmirror"] {
            let fixture = format!("{turn}_{pdk}");
            let rows = geometry(PACKAGE, &fixture).tap_rows;
            assert_eq!(rows.len(), 1);
            let far = rect(rows[0].tap.as_option());
            let held: Vec<Source> = sources(&fixture)
                .into_iter()
                .filter(|s| s.device == "MN")
                .collect();
            assert!(!held.is_empty(), "{fixture}");
            for source in &held {
                assert_eq!(source.tap, Some(far), "{fixture}");
                assert!(source.distance > source.least as f64, "{source:?}");
            }
            assert_eq!(items(&fixture), ["MN"]);
        }
    }
}

/// MH's row, below its tap row, its gate's head on g, which the block
/// keeps single cuts, drawn again with one cut on its head after the cell
/// flattens a subcell: the block's statement, scoped to its own cuts, keeps
/// its own heads' nets still.
#[test]
fn the_cells_own_rows_keep_their_single_cut_heads_by_a_subcell() {
    for pdk in PDKS {
        let beside = format!("single_beside_{pdk}");
        let stated: Vec<(Vec<String>, Option<String>)> = geometry(PACKAGE, &beside)
            .single_cuts
            .into_iter()
            .map(|s| (s.nets, s.why))
            .collect();
        assert_eq!(
            stated,
            [(vec!["g".to_string()], Some("one cut".to_string()))]
        );
        let key = |found: Vec<Source>| -> Vec<(String, Rect, i128)> {
            found
                .into_iter()
                .map(|s| (s.device, s.region, s.least))
                .collect()
        };
        assert_eq!(
            key(sources(&beside)),
            key(sources(&format!("single_alone_{pdk}")))
        );
    }
}

/// The cell's own diffusion of z touching MN's row, which a flattened
/// subcell drew: the row is held to the subcell's own drawing alone
/// (`Shape.scope`), as a placed block's is to its own cell's, and drawn
/// again.
#[test]
fn a_scopes_rows_are_held_to_its_own_drawing() {
    for pdk in PDKS {
        let fixture = format!("scoped_diff_{pdk}");
        assert!(sources(&fixture).iter().any(|s| s.device == "MN"));
    }
}

/// MN's fingers of `fixture`, by their gates, each its diffusion.
fn mn_diffusion(fixture: &str) -> Vec<Rect> {
    let cells = cells(PACKAGE, fixture);
    let mut mn: Vec<(i64, Rect)> = cells
        .fingers()
        .unwrap_or_else(|e| panic!("{fixture}: {e:?}"))
        .iter()
        .filter(|f| f.device == "MN")
        .map(|f| (f.channel.x0, f.diffusion))
        .collect();
    mn.sort_by_key(|(x, _)| *x);
    mn.into_iter().map(|(_, d)| d).collect()
}

/// A flattened subcell's diffusion against an end of MN's row, which the
/// cell's own drawing drew, on the net of the region there, its source's
/// at one end and its drain's at the other: the row is held to the cell's
/// own drawing alone (`Shape.scope` ""), the subcell's diffusion no part
/// of it nor of its fingers' runs, and drawn again, each source measured as
/// without the subcell.
#[test]
fn the_cells_own_rows_are_held_to_its_own_drawing() {
    for pdk in PDKS {
        let drawn = format!("drawn_up_{pdk}");
        let cells = cells(PACKAGE, &drawn);
        let fingers = cells.fingers().expect("the fingers");
        let directions: BTreeSet<&str> = fingers
            .iter()
            .filter(|f| f.device == "MN")
            .map(|f| direction_word(f.direction))
            .collect();
        assert_eq!(directions, BTreeSet::from(["y"]));
        let own = measured(&sources(&drawn), |r| *r);
        let mut on_sources = 0;
        for side in ["left", "right"] {
            let fixture = format!("own_{side}_{pdk}");
            assert_eq!(measured(&sources(&fixture), |r| *r), own, "{fixture}");
            assert_eq!(mn_diffusion(&fixture), mn_diffusion(&drawn), "{fixture}");
            // The subcell's diffusion, flattened into the cell's own shapes:
            // the one shape that `drawn_up` hasn't.
            let before = flat(PACKAGE, &drawn);
            let nets: Vec<String> = flat(PACKAGE, &fixture)
                .into_iter()
                .filter(|s| !before.contains(s))
                .map(|s| {
                    assert_eq!(s.layer, "diff", "{fixture}");
                    s.net
                })
                .collect();
            assert_eq!(nets.len(), 1, "{fixture}");
            on_sources += usize::from(nets[0] == "s");
        }
        // A source's region reaches an end of the run, which the subcell's
        // diffusion there would lengthen.
        assert!(on_sources >= 1, "{pdk}");
        let mn: Vec<&str> = fingers
            .iter()
            .filter(|f| f.device == "MN")
            .filter_map(|f| f.source.map(side_word))
            .collect();
        assert!(mn.contains(&"left") || mn.contains(&"right"), "{mn:?}");
    }
}

/// MN's and MP's fingers, each between tap rows that the rows stack at the
/// least gap, turned up and down: held, none further from its nearest tap
/// than the least, which is that gap; MS not held.
#[test]
fn sources_beside_their_tap_rows_are_within_the_least() {
    for pdk in PDKS {
        for way in ["up", "down"] {
            let fixture = format!("drawn_{way}_{pdk}");
            let measured = sources(&fixture);
            assert_eq!(devices(&measured), BTreeSet::from(["MN", "MP"]));
            for source in &measured {
                assert!(source.tap.is_some(), "{source:?}");
                assert!(at_least(source), "{source:?}");
                assert!(["top", "bottom"].contains(&source.side), "{source:?}");
            }
            assert_eq!(found(&fixture), (Vec::new(), 2));
        }
    }
}

/// With 2 um asked for between each of MN's and MP's rows and their taps:
/// each a finding, by its worst finger, its distance beyond the least by
/// the gap at least, citing 14.3.4 item 3, of its device, at its source.
#[test]
fn a_gap_between_a_row_and_its_taps_falls_short() {
    for pdk in PDKS {
        let (found, _) = found(&format!("drawn_gap_{pdk}"));
        let items: Vec<&str> = found.iter().map(|f| f.item.as_str()).collect();
        assert_eq!(items, ["MN", "MP"]);
        for finding in &found {
            assert_eq!(finding.hazard, HAZARD);
            assert!(finding.guideline);
            assert_eq!(finding.unit, "um");
            assert!(finding.value >= 2.0, "{}", finding.value);
            assert!(finding.value > finding.limit);
            assert!(finding.ratio > 1.0);
            assert_eq!(finding.devices, std::slice::from_ref(&finding.item));
            assert!(finding.nets.is_empty());
            assert!(finding.x_um.is_some() && finding.y_um.is_some());
            assert!(
                finding.context.contains("off its body's"),
                "{}",
                finding.context
            );
            assert!(
                finding.context.contains("14.3.4 item 3"),
                "{}",
                finding.context
            );
        }
    }
}

/// One subcell placed twice, turned apart, flattened, whose scopes the
/// Python shared its records' objects between, and the cells' message
/// copies into each: each placement's sources are the subcell's own, MN's
/// two, at their regions in the placement's frame, each measured to the
/// cell's far tap row at the distance between them, its least the
/// subcell's as the placement turns it: unturned, as the subcell alone
/// measures it; turned a half, as the subcell flattened alone turned a half
/// does.
#[test]
fn a_subcell_placed_twice_holds_each_placements_rows() {
    for pdk in PDKS {
        let fixture = format!("twice_shared_{pdk}");
        let drawn = geometry(PACKAGE, &fixture);
        assert_eq!(drawn.tap_rows.len(), 1, "{fixture}");
        let far = rect(drawn.tap_rows[0].tap.as_option());
        let own: Vec<Source> = sources(&format!("own_alone_{pdk}"))
            .into_iter()
            .filter(|s| s.device == "MN")
            .collect();
        assert_eq!(own.len(), 2, "own_alone_{pdk}");
        let turned: BTreeSet<i128> = sources(&format!("lost180_{pdk}"))
            .into_iter()
            .filter(|s| s.device == "MN")
            .map(|s| s.least)
            .collect();
        assert_eq!(turned.len(), 1, "lost180_{pdk}");
        let found = sources(&fixture);
        assert_eq!(drawn.subcells.len(), 2, "{fixture}");
        assert_eq!(found.len(), 2 * own.len(), "{fixture}");
        let mut each = Vec::new();
        for scope in &drawn.subcells {
            let placed = Transform {
                x: scope.x,
                y: scope.y,
                rotation: scope.rotation,
                mirror: scope.mirror,
            };
            let frame = placed
                .checked_rect(&rect(scope.r#box.as_option()))
                .expect("within 64 bits");
            let mine: Vec<&Source> = found.iter().filter(|s| frame.contains(&s.region)).collect();
            let mut regions: Vec<Rect> = mine.iter().map(|s| s.region).collect();
            let mut expected: Vec<Rect> = own
                .iter()
                .map(|s| placed.checked_rect(&s.region).expect("within 64 bits"))
                .collect();
            let key = |r: &Rect| (r.x0, r.y0, r.x1, r.y1);
            regions.sort_by_key(key);
            expected.sort_by_key(key);
            assert_eq!(regions, expected, "{fixture}: {}", scope.path);
            let least = if scope.rotation == 0 {
                own[0].least
            } else {
                turned.first().copied().expect("lost180's least")
            };
            for source in mine {
                assert_eq!(source.device, "MN", "{fixture}");
                assert_eq!(source.tap, Some(far), "{fixture}");
                assert_eq!(
                    Some(source.distance),
                    source.region.distance(&far),
                    "{fixture}: {source:?}"
                );
                assert_eq!(source.least, least, "{fixture}: {source:?}");
            }
            each.push(scope.rotation);
        }
        assert_eq!(each, [0, 180], "{fixture}");
    }
}

/// MN in a ring whose tap rows stand 2 um off: its sources' nearest taps
/// are the ring's columns, beside its row, each drawn again between the
/// ring's tap rows, on both PDKs (commit f70c56c76).
#[test]
fn a_source_nearest_a_rings_column_is_held_to_it() {
    for pdk in PDKS {
        let sides: BTreeSet<&str> = sources(&format!("ringed_{pdk}"))
            .iter()
            .filter(|s| s.device == "MN")
            .map(|s| s.side)
            .collect();
        assert!(!sides.is_empty());
        assert!(
            sides.is_subset(&BTreeSet::from(["left", "right"])),
            "{sides:?}"
        );
    }
}

/// A layout that places a chain of 1,100 cells, each the next: the program
/// walks the parts, as a hierarchy of any depth is walked
/// (decisions/layout_library.md), and finds what it finds of the cell
/// alone, where the Python raised a RecursionError at its own limit and
/// found the same with it raised (commit f70c56c76).
#[test]
fn a_deep_chains_sources_are_held_unbounded() {
    let deep = found("deep_gf180mcuD");
    assert!(!deep.0.is_empty());
    assert_eq!(deep, found("drawn_gap_gf180mcuD"));
}

/// gf180mcuD answers it by 14.3.4 item 3, which the sign-off checks'
/// action runs; sky130A unchecked, which it lists without a finding; an
/// unchecked answer finds nothing.
#[test]
fn it_runs_by_the_pdks_answer() {
    for pdk in PDKS {
        let found = report(PACKAGE, &format!("drawn_gap_{pdk}"));
        let items: Vec<&str> = found
            .findings
            .iter()
            .filter(|f| f.hazard == HAZARD)
            .map(|f| f.item.as_str())
            .collect();
        let own = signoff(PACKAGE, pdk)
            .source_tap_distance
            .as_option()
            .cloned()
            .unwrap_or_default();
        if matches!(own.answer, Some(answer::Answer::Limits(_))) {
            assert!(found.checked.iter().any(|h| h == HAZARD), "{pdk}");
            assert_eq!(items, ["MN", "MP"]);
        } else {
            assert_eq!(items, Vec::<&str>::new());
            assert!(found.unchecked.iter().any(|u| u.hazard == HAZARD), "{pdk}");
        }
    }
    let unchecked = SourceTapDistance {
        answer: Some(answer::Answer::Unchecked(Box::new(Unchecked {
            reason: "a test's".to_string(),
            ..Default::default()
        }))),
        ..Default::default()
    };
    assert_eq!(
        cells(PACKAGE, "drawn_gap_gf180mcuD").source_taps(&unchecked),
        Ok((Vec::new(), 0))
    );
}

/// The fixtures whose rows the check draws again as the cells drew them,
/// which the program reports by the tests' rule.
const MEASURED: [&str; 33] = [
    "butted",
    "drawn_down",
    "drawn_up",
    "flat180",
    "flat180_gap",
    "flatmirror",
    "flatmirror_gap",
    "framed",
    "framed_20",
    "gates_mirrored",
    "headed",
    "headed_20",
    "headed_poly",
    "headed_poly_5",
    "headed_reach",
    "headed_rows4",
    "headed_rows4_20",
    "headed_wide",
    "lost180",
    "lostmirror",
    "mixed",
    "own_alone",
    "own_left",
    "own_right",
    "placed",
    "placed_20",
    "placed_butted",
    "placed_butted_20",
    "ringed",
    "scoped_diff",
    "single_alone",
    "single_beside",
    "twice_shared",
];

/// The fixtures of two devices that the check holds, by the tests' rule:
/// MN and MP, MA and MB, or MN and MS; each other one's single device.
const TWO: [&str; 15] = [
    "drawn_down",
    "drawn_gap",
    "drawn_up",
    "flat180",
    "flat180_gap",
    "flatmirror",
    "flatmirror_gap",
    "framed",
    "framed_20",
    "gates_mirrored",
    "mixed",
    "own_left",
    "own_right",
    "ringed",
    "scoped_diff",
];

/// How many devices the check holds of each fixture by the tests' rule,
/// two or one, the deep chain's two, whether or not they fall short, as the
/// Python's tests held the Python's count of each fixture to the program's
/// (`_alike`).
#[test]
fn each_fixture_holds_its_devices() {
    for pdk in PDKS {
        for case in MEASURED.iter().chain(&["wired", "wired_wide", "drawn_gap"]) {
            let fixture = format!("{case}_{pdk}");
            let devices = if TWO.contains(case) { 2 } else { 1 };
            assert_eq!(found(&fixture).1, devices, "{fixture}");
        }
    }
    assert_eq!(found("deep_gf180mcuD").1, 2);
}

/// The program's report of each fixture holds the check's findings of its
/// cells by the tests' rule, whole, the hazard checked and no error of it;
/// and of each whose rows it can't draw again, the RebuildError's words as
/// its error, the hazard unchecked.
#[test]
fn the_reports_hold_the_cells_findings() {
    for pdk in PDKS {
        for case in MEASURED.iter().chain(&["wired", "wired_wide"]) {
            let fixture = format!("{case}_{pdk}");
            let found = report(PACKAGE, &fixture);
            let of: Vec<SignoffFinding> = found
                .findings
                .iter()
                .filter(|f| f.hazard == HAZARD)
                .cloned()
                .collect();
            assert_eq!(of, self::found(&fixture).0, "{fixture}");
            assert!(found.checked.iter().any(|h| h == HAZARD), "{fixture}");
            assert_eq!(errors(&fixture), Vec::<String>::new(), "{fixture}");
        }
        for case in [
            "butted_off",
            "drawn_cut",
            "drawn_flipped",
            "framed_bare",
            "gates_mirrored_unrecorded",
            "grown",
            "rail_taller",
            "trimmed_head",
            "trimmed_strap",
        ] {
            let fixture = format!("{case}_{pdk}");
            assert_eq!(errors(&fixture), [rebuild(&fixture)], "{fixture}");
            let found = report(PACKAGE, &fixture);
            assert!(!found.checked.iter().any(|h| h == HAZARD), "{fixture}");
        }
    }
}
