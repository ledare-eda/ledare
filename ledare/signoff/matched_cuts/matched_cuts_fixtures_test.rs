// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The matched cuts' check on matched transistors and resistors that the
//! rows and the resistors draw on both PDKs (matched_cuts_fixtures.py), read
//! as the sign-off program reads them (`signoff_cells::Cells`), each by its
//! PDK's own answer: the cuts that it holds, of matched transistors and
//! resistors, gf180mcuD's at CO.6iii's figure and, drawn as a PDK that holds
//! no figure draws them, short; a via1 on a matched device's metal, which
//! falls short of Vn.3iii and Vn.4iii, and one beyond it through m1, but not
//! one joined through m2 alone; sky130A's mcons at TCONOVLP's figure, in a
//! turned and a mirrored row too, and flush, short; an unmatched device's
//! cuts not held; the statements of the devices that keep their least
//! enclosures, a placed block's its own, a cut that two groups share; a
//! resistor-critical net's devices; a matched resistor whose strip isn't
//! found; and the program's reports of them, each finding whole, whose part
//! that the check writes is the golden test's
//! (testdata/matched_cuts_reports_golden.txtpb).

use std::collections::BTreeSet;

use geometry::Rect;
use pdk_rust_proto::ledare::MatchedCuts;
use report_rust_proto::ledare::{SignoffFinding, StatedMatchedCuts, finding_part};
use signoff_fixtures::{bytes, cells, flat, geometry, library, report, signoff};

const PACKAGE: &str = "ledare/signoff/matched_cuts";
const HAZARD: &str = "matched_cuts";

/// What the old relaxed_rules.py's `MATCHED_PAD` says of a G13 line: a matched
/// device's via whose pads its group doesn't draw alike.
const MATCHED_PAD: &str = "its matched group's pads aren't drawn alike";

/// The PDK of `fixture`, "<case>_<pdk>".
fn pdk_of(fixture: &str) -> &str {
    fixture
        .rsplit_once('_')
        .map(|(_, pdk)| pdk)
        .expect("<case>_<pdk>")
}

/// The PDK's own answer, which the fixtures are read and reported by.
fn answer(pdk: &str) -> MatchedCuts {
    signoff(PACKAGE, pdk)
        .matched_cuts
        .as_option()
        .cloned()
        .expect("the PDK's answer")
}

/// The check's findings of `fixture` by its PDK's own answer.
fn found(fixture: &str) -> Vec<SignoffFinding> {
    cells(PACKAGE, fixture)
        .matched_findings(&answer(pdk_of(fixture)))
        .unwrap_or_else(|e| panic!("{fixture}: {e:?}"))
}

fn items(found: &[SignoffFinding]) -> Vec<&str> {
    found.iter().map(|f| f.item.as_str()).collect()
}

/// A cut that the check holds: its device, its layer, its place, its net
/// and the matched devices whose metal it serves.
#[derive(Clone, Debug, PartialEq)]
struct Held {
    device: String,
    layer: String,
    rect: Rect,
    net: String,
    owners: Vec<String>,
}

/// The cuts that the check holds of `fixture`.
fn held(fixture: &str) -> Vec<Held> {
    let cells = cells(PACKAGE, fixture);
    let cuts = cells
        .matched_cuts()
        .unwrap_or_else(|e| panic!("{fixture}: {e:?}"));
    cuts.iter()
        .map(|c| Held {
            device: c.device.clone(),
            layer: c.layer.clone(),
            rect: c.rect,
            net: c.net.clone(),
            owners: c.owners.clone(),
        })
        .collect()
}

fn devices(held: &[Held]) -> BTreeSet<&str> {
    held.iter().map(|c| c.device.as_str()).collect()
}

fn nets(held: &[Held]) -> BTreeSet<&str> {
    held.iter().map(|c| c.net.as_str()).collect()
}

/// The one via1 that the check holds of `fixture`, by its device and net.
fn the_via(fixture: &str) -> Held {
    let vias: Vec<Held> = held(fixture)
        .into_iter()
        .filter(|c| c.layer == "via1")
        .collect();
    assert_eq!(vias.len(), 1, "{fixture}: {vias:?}");
    vias[0].clone()
}

/// The statements of `fixture`'s cells, with how many cuts each waives, by
/// its PDK's own answer.
fn stated(fixture: &str) -> Vec<StatedMatchedCuts> {
    cells(PACKAGE, fixture)
        .matched_stated(&answer(pdk_of(fixture)))
        .unwrap_or_else(|e| panic!("{fixture}: {e:?}"))
}

/// As unittest's assertAlmostEqual: equal to 7 decimal places.
fn close(a: f64, b: f64) -> bool {
    (a - b).abs() < 5e-8
}

/// On gf180mcuD, the rows draw 0.12 um of m1 around every contact of the
/// matched pair, on its sources and drains and on its gates; the check
/// holds them and none falls short, its nearest item at the figure, which
/// may equal it; the program's report checks it.
#[test]
fn the_rows_enclose_a_matched_pairs_contacts_by_the_figure() {
    let held = held("pair_gf180mcuD");
    assert!(!held.is_empty());
    assert_eq!(devices(&held), BTreeSet::from(["M1", "M2"]));
    let found = found("pair_gf180mcuD");
    assert_eq!(found.len(), 1, "{:?}", items(&found));
    let nearest = &found[0];
    assert!(close(nearest.value, 0.12), "{}", nearest.value);
    assert!(close(nearest.ratio, 1.0), "{}", nearest.ratio);
    assert!(nearest.may_equal);
    let report = report(PACKAGE, "pair_gf180mcuD");
    assert!(report.checked.iter().any(|h| h == HAZARD));
}

/// A matched device's head's contacts are among its cuts, on poly, beside
/// its sources' and drains' on diffusion; the unmatched M3's aren't.
#[test]
fn each_devices_gates_are_held_with_its_sources_and_drains() {
    let held = held("pair_gf180mcuD");
    let nets = nets(&held);
    for net in ["g1", "g2", "d1", "d2", "b"] {
        assert!(nets.contains(net), "{net}: {nets:?}");
    }
    assert!(!nets.contains("g3") && !nets.contains("d3"), "{nets:?}");
}

/// Drawn as a PDK that holds no figure draws them, the matched pair's
/// contacts have 5 nm of m1 on their narrowest side, CO.6's least, above and
/// below the two contacts of each gate's head, 24 times short of 0.12 um,
/// each device's at its worst; unmatched, nothing is held.
#[test]
fn the_least_metal_falls_short_and_an_unmatched_pair_isnt_held() {
    let found = found("pair_unheld_gf180mcuD");
    assert_eq!(items(&found), ["M1: contact", "M2: contact"]);
    // Each of its item's device, and of no net.
    let named: Vec<&[String]> = found.iter().map(|f| f.devices.as_slice()).collect();
    assert_eq!(named, [["M1".to_owned()], ["M2".to_owned()]]);
    assert!(found.iter().all(|f| f.nets.is_empty()));
    for finding in &found {
        assert!(close(finding.value, 0.005), "{}", finding.value);
        assert!(close(finding.ratio, 24.0), "{}", finding.ratio);
        assert!(
            finding
                .context
                .contains("m1 reaches 0.005 um past a contact"),
            "{}",
            finding.context
        );
    }
    assert_eq!(found_of("plain_unheld_gf180mcuD"), Vec::new());
}

fn found_of(fixture: &str) -> Vec<SignoffFinding> {
    found(fixture)
}

/// A via1 on M1's drain strap, its pads the layers' own, is among the
/// matched pair's cuts: m1 reaches 0.1 um past it, the matched strap's
/// 0.46 um about a 0.26 um cut, and m2 10 nm, Vn.4iii's figure 12 times it,
/// M1's via1 the worst item, which G13 leaves at the least, as M2 has no
/// via1 relaxed alike; the same pair unmatched holds none of its cuts.
#[test]
fn a_straps_first_via1_with_the_least_metal_falls_short() {
    let via = the_via("pair_strap_gf180mcuD");
    assert_eq!((via.device.as_str(), via.net.as_str()), ("M1", "d1"));
    let found = found("pair_strap_gf180mcuD");
    assert_eq!(items(&found), ["M1: via1"]);
    let worst = &found[0];
    assert!(close(worst.value, 0.01), "{}", worst.value);
    assert!(close(worst.ratio, 12.0), "{}", worst.ratio);
    assert!(
        worst.context.contains("m2 reaches 0.01 um past a via1"),
        "{}",
        worst.context
    );
    let lines: Vec<(String, String)> = geometry(PACKAGE, "pair_strap_gf180mcuD")
        .g13_lines
        .iter()
        .map(|l| {
            let layer = l
                .line
                .as_option()
                .map(|s| s.layer.clone())
                .unwrap_or_default();
            (layer, l.why.clone())
        })
        .collect();
    assert!(
        lines.contains(&("m2".to_string(), MATCHED_PAD.to_string())),
        "{lines:?}"
    );
    assert_eq!(found_of("plain_strap_gf180mcuD"), Vec::new());
}

/// A via1 at the end of an m1 wire that leaves M1's head beyond the row
/// stands on the m1 that joins the device's contacts, and is held as one on
/// the head is: its pads the layers' own, it falls short.
#[test]
fn a_via1_that_a_wire_leaves_the_devices_metal_for_is_held() {
    let via = the_via("pair_past_gf180mcuD");
    assert_eq!((via.device.as_str(), via.net.as_str()), ("M1", "g1"));
    let worst = &found("pair_past_gf180mcuD")[0];
    assert_eq!(worst.item, "M1: via1");
    assert!(worst.ratio > 1.0, "{}", worst.ratio);
}

/// Of two via1s of M1's gate joined by m2, the one on its head is held, and
/// the one on m1 of the net that doesn't join the head there isn't.
#[test]
fn a_via1_on_m1_that_joins_the_device_through_m2_isnt_held() {
    let fixture = "pair_apart_gf180mcuD";
    let mut drawn: Vec<Rect> = flat(PACKAGE, fixture)
        .into_iter()
        .filter(|s| s.layer == "via1" && s.net == "g1")
        .map(|s| s.rect)
        .collect();
    drawn.sort_by_key(|r| r.cy());
    assert_eq!(drawn.len(), 2);
    let held: Vec<Rect> = held(fixture)
        .into_iter()
        .filter(|c| c.layer == "via1")
        .map(|c| c.rect)
        .collect();
    assert_eq!(held, drawn[..1]);
}

/// A via1 on the tap's rail, which the m1 of every source joins, M3's too,
/// is held once, as the first matched device's by name, M1's.
#[test]
fn a_via1_on_a_shared_rail_is_held_once_by_the_first_device() {
    let via = the_via("pair_rail_gf180mcuD");
    assert_eq!((via.device.as_str(), via.net.as_str()), ("M1", "b"));
}

/// A via1 at the end of two m1 wires that leave M1's head is held: the m1
/// joins the head through every shape on the way.
#[test]
fn a_via1_through_a_chain_of_m1_is_held() {
    let via = the_via("pair_chain_gf180mcuD");
    assert_eq!((via.device.as_str(), via.net.as_str()), ("M1", "g1"));
}

/// A via1 that a parent draws on its child's matched drain strap is the
/// child's device's first via, named by its path, X1/M1.
#[test]
fn a_parents_via1_on_a_childs_matched_strap_is_held() {
    let via = the_via("parent_gf180mcuD");
    assert_eq!((via.device.as_str(), via.net.as_str()), ("X1/M1", "d1"));
}

/// On sky130A, whose answer holds the mcons between a matched device's li
/// and its m1 to TCONOVLP's 0.12 um, the rows draw li that far past every
/// mcon of the matched pair, on its sources and drains and on its heads,
/// and the check holds them, none short, its nearest at the figure; the
/// licons and the via1s have no figure there.
#[test]
fn sky130a_draws_li_over_a_matched_pairs_mcons_by_the_figure() {
    let mcons: Vec<Held> = held("minimal_sky130A")
        .into_iter()
        .filter(|c| c.layer == "mcon")
        .collect();
    assert_eq!(devices(&mcons), BTreeSet::from(["M1", "M2"]));
    let nets = nets(&mcons);
    for net in ["g1", "g2", "d1", "d2", "b"] {
        assert!(nets.contains(net), "{net}: {nets:?}");
    }
    let found = found("minimal_sky130A");
    assert_eq!(found.len(), 1, "{:?}", items(&found));
    let nearest = &found[0];
    assert!(
        nearest.item == "M1: mcon" || nearest.item == "M2: mcon",
        "{}",
        nearest.item
    );
    assert!(close(nearest.value, 0.12), "{}", nearest.value);
    assert!(close(nearest.ratio, 1.0), "{}", nearest.ratio);
    assert_eq!(nearest.guideline, answer("sky130A").guideline);
}

/// A moderately matched pair, whose M1 the rows turn, and a symmetric pair
/// in a mirrored row, at the least length: each draws, and none of its
/// mcons falls short, its nearest item alone.
#[test]
fn sky130a_mirrored_and_turned_rows_draw_the_figure() {
    for fixture in ["turned_sky130A", "mirrored_sky130A"] {
        let found = found(fixture);
        let short: Vec<f64> = found.iter().map(|f| f.ratio).filter(|&r| r > 1.0).collect();
        assert_eq!(short, Vec::<f64>::new(), "{fixture}");
        assert_eq!(found.len(), 1, "{fixture}");
    }
}

/// Beside the matched pair, the unmatched M3's drain keeps its strap and
/// its mcons as the pair drawn unmatched has them, along the row alone,
/// flush with its li, as ct.4 allows; the check doesn't hold them.
#[test]
fn sky130a_draws_an_unmatched_devices_mcons_as_before() {
    let drain = |fixture: &str| -> Vec<(String, (i64, i64, i64, i64))> {
        let shapes: Vec<(String, Rect)> = flat(PACKAGE, fixture)
            .into_iter()
            .filter(|s| s.net == "d3")
            .map(|s| (s.layer, s.rect))
            .collect();
        let x = shapes.iter().map(|(_, r)| r.x0).min().expect("d3's shapes");
        let mut moved: Vec<(String, (i64, i64, i64, i64))> = shapes
            .into_iter()
            .map(|(layer, r)| (layer, (r.x0 - x, r.y0, r.x1 - x, r.y1)))
            .collect();
        moved.sort();
        moved
    };
    assert_eq!(drain("minimal_sky130A"), drain("plain_sky130A"));
    let minimal = held("minimal_sky130A");
    let nets = nets(&minimal);
    assert!(!nets.contains("d3") && !nets.contains("g3"), "{nets:?}");
}

/// Drawn as a PDK that holds no figure draws them, the matched pair's mcons
/// are flush with their li, ct.4's 0, which the check finds short of
/// TCONOVLP, each device's mcons an item; unmatched, nothing is held.
#[test]
fn sky130a_mcons_flush_with_their_li_fall_short() {
    let found = found("minimal_unheld_sky130A");
    assert_eq!(items(&found), ["M1: mcon", "M2: mcon"]);
    for finding in &found {
        assert_eq!(finding.value, 0.0);
        assert_eq!(finding.ratio, f64::INFINITY);
        assert!(
            finding.context.contains("li reaches 0 um past a mcon"),
            "{}",
            finding.context
        );
    }
    assert_eq!(found_of("plain_unheld_sky130A"), Vec::new());
}

/// A shape's layer, its rectangle's edges and its net.
type Drawn = (String, (i64, i64, i64, i64), String);

/// The shapes of `fixture`, flat, in order.
fn shapes(fixture: &str) -> Vec<Drawn> {
    let mut shapes: Vec<Drawn> = flat(PACKAGE, fixture)
        .into_iter()
        .map(|s| (s.layer, (s.rect.x0, s.rect.y0, s.rect.x1, s.rect.y1), s.net))
        .collect();
    shapes.sort();
    shapes
}

/// On sky130A, the matched pair that the block states keeps its least
/// enclosures, named or as every matched device, is drawn as the same pair
/// unmatched is, and the check finds none of its cuts but states them, each
/// device's mcons, flush with their li, with the statement's reason, which
/// the program's report holds; the sign-off judge's verdict on it is
/// matched_cuts_verdicts_test's.
#[test]
fn a_declined_pair_is_drawn_as_any_other_and_stated() {
    let plain = shapes("plain_sky130A");
    for fixture in ["declined_named_sky130A", "declined_all_sky130A"] {
        assert_eq!(shapes(fixture), plain, "{fixture}");
        assert_eq!(found(fixture), Vec::new(), "{fixture}");
        let stated = stated(fixture);
        assert_eq!(stated.len(), 1, "{fixture}");
        let record = &stated[0];
        assert_eq!(
            (record.path.as_str(), &record.devices, record.why.as_str()),
            ("", &vec!["M1".to_string(), "M2".to_string()], "a test's"),
            "{fixture}"
        );
        assert!(record.cuts > 0, "{fixture}");
        assert_eq!(report(PACKAGE, fixture).stated_matched_cuts, stated);
    }
}

/// Two placed blocks that each state their pair's least enclosures are two
/// statements, each with its instance path, its devices and the cuts that
/// it waives, which the parent's check finds none of.
#[test]
fn each_placed_blocks_statement_is_its_own() {
    let stated = stated("two_pairs_sky130A");
    let named: Vec<(&str, Vec<&str>, &str)> = stated
        .iter()
        .map(|s| {
            (
                s.path.as_str(),
                s.devices.iter().map(String::as_str).collect(),
                s.why.as_str(),
            )
        })
        .collect();
    assert_eq!(
        named,
        [
            ("X1", vec!["X1/M1", "X1/M2"], "a child's"),
            ("X2", vec!["X2/M1", "X2/M2"], "a child's"),
        ]
    );
    assert_eq!(stated[0].cuts, stated[1].cuts);
    assert!(stated[0].cuts > 0);
    assert_eq!(found("two_pairs_sky130A"), Vec::new());
}

/// Of two matched groups whose sources one rail joins, M1 and M2 and M3 and
/// M4, with a via1 on the rail with the layers' own pads, which serves both
/// groups, that via is the one cut that falls short: undeclined, the only
/// item that falls short is M1's via1, the first of its devices, as an item
/// is each of its device's cuts that fall short.
#[test]
fn the_rails_via1_is_the_quads_one_cut_short() {
    let via = the_via("quad_gf180mcuD");
    assert_eq!(via.owners, ["M1", "M2", "M3", "M4"]);
    let found = found("quad_gf180mcuD");
    let short: Vec<&str> = found
        .iter()
        .filter(|f| f.ratio > 1.0)
        .map(|f| f.item.as_str())
        .collect();
    assert_eq!(short, ["M1: via1"]);
}

/// The one statement of `fixture`, its devices and the cuts that it waives.
fn the_statement(fixture: &str) -> StatedMatchedCuts {
    let stated = stated(fixture);
    assert_eq!(stated.len(), 1, "{fixture}: {stated:?}");
    stated[0].clone()
}

/// On gf180mcuD, where the block declines M1 and M2, the via1 on the rail,
/// which serves both groups, stays M3's, the first of its devices that keep
/// the guideline, and falls short, and the statement waives M1's and M2's
/// own cuts alone, as it does M3's and M4's of their own where the block
/// declines those; where it declines both groups, the via is waived with
/// their own cuts, each cut counted once: both groups' and the via, every
/// cut that the check holds, as every declined device is drawn as an
/// unmatched one is, short of the figure.
#[test]
fn a_cut_that_another_group_shares_stays_its_own() {
    let via = the_via("quad_m1m2_gf180mcuD");
    assert_eq!(via.owners, ["M1", "M2", "M3", "M4"]);
    let found = found("quad_m1m2_gf180mcuD");
    assert!(items(&found).contains(&"M3: via1"), "{:?}", items(&found));
    // Of the device that holds it, not the first that it serves.
    let via1 = found
        .iter()
        .find(|f| f.item == "M3: via1")
        .expect("M3's via1");
    assert_eq!(via1.devices, ["M3"]);
    assert!(
        !found
            .iter()
            .any(|f| f.item.starts_with("M1:") || f.item.starts_with("M2:")),
        "{:?}",
        items(&found)
    );
    let first = the_statement("quad_m1m2_gf180mcuD");
    assert_eq!(first.devices, ["M1", "M2"]);
    let second = the_statement("quad_m3m4_gf180mcuD");
    assert_eq!(second.devices, ["M3", "M4"]);
    assert!(items(&self::found("quad_m3m4_gf180mcuD")).contains(&"M1: via1"));
    assert!(first.cuts > 0 && second.cuts > 0);
    assert_eq!(self::found("quad_all_gf180mcuD"), Vec::new());
    let both = the_statement("quad_all_gf180mcuD");
    assert_eq!(both.cuts, first.cuts + second.cuts + 1);
    let held = held("quad_all_gf180mcuD");
    assert_eq!(usize::try_from(both.cuts), Ok(held.len()));
}

/// On gf180mcuD, the two groups whose sources the rail joins, declined in
/// two statements: the via1 on the rail, waived only as both stand, counts
/// for each, one cut more than each waives on its own, so that the two
/// count it twice; the check finds nothing. The sign-off judge's verdict on
/// statements of that via alone, and on these, is
/// matched_cuts_verdicts_test's.
#[test]
fn a_cut_that_two_statements_waive_counts_for_both() {
    let fixture = "quad_both_gf180mcuD";
    the_via(fixture);
    let first = the_statement("quad_m1m2_gf180mcuD").cuts;
    let second = the_statement("quad_m3m4_gf180mcuD").cuts;
    let counts: Vec<(Vec<String>, i32)> = stated(fixture)
        .into_iter()
        .map(|s| (s.devices, s.cuts))
        .collect();
    assert_eq!(
        counts,
        [
            (vec!["M1".to_string(), "M2".to_string()], first + 1),
            (vec!["M3".to_string(), "M4".to_string()], second + 1),
        ]
    );
    let whole = the_statement("quad_all_gf180mcuD").cuts;
    assert_eq!(first + 1 + second + 1, whole + 1);
    assert_eq!(found(fixture), Vec::new());
}

/// On gf180mcuD, the heads of a matched pair of resistors have 0.12 um of
/// m1 around their contacts, which the check holds, each device's two
/// heads; drawn as a PDK that holds no figure draws them, they fall short;
/// unmatched, nothing is held.
#[test]
fn a_matched_resistors_heads_are_held() {
    let held = held("chain_gf180mcuD");
    assert_eq!(devices(&held), BTreeSet::from(["R1", "R2"]));
    let r1: BTreeSet<&str> = held
        .iter()
        .filter(|c| c.device == "R1")
        .map(|c| c.net.as_str())
        .collect();
    assert_eq!(r1, BTreeSet::from(["a", "m"]));
    let found = found("chain_gf180mcuD");
    assert_eq!(found.len(), 1);
    assert!(found[0].value >= 0.12 - 1e-9, "{}", found[0].value);
    assert_eq!(
        items(&found_of("chain_unheld_gf180mcuD")),
        ["R1: contact", "R2: contact"]
    );
    assert_eq!(found_of("plain_chain_unheld_gf180mcuD"), Vec::new());
}

/// On sky130A, a matched resistor's head draws its li 0.12 um past each
/// mcon, wider than the licon slot under it, which held none at the figure,
/// and the check holds them; drawn as a PDK that holds no figure draws them,
/// li reaches 10 nm past them, short.
#[test]
fn sky130a_draws_li_over_a_matched_resistors_mcons() {
    let mcons: Vec<Held> = held("chain_sky130A")
        .into_iter()
        .filter(|c| c.layer == "mcon")
        .collect();
    assert_eq!(devices(&mcons), BTreeSet::from(["R1", "R2"]));
    let found = found("chain_sky130A");
    assert_eq!(found.len(), 1);
    assert!(close(found[0].value, 0.12), "{}", found[0].value);
    let unheld = found_of("chain_unheld_sky130A");
    assert_eq!(items(&unheld), ["R1: mcon", "R2: mcon"]);
    for finding in &unheld {
        assert!(close(finding.value, 0.01), "{}", finding.value);
    }
}

/// A via1 on R1's head a is held as R1's first via, short of the figure
/// with the layers' own pads.
#[test]
fn a_matched_resistors_heads_first_via1_is_held() {
    let via = the_via("chain_via_gf180mcuD");
    assert_eq!((via.device.as_str(), via.net.as_str()), ("R1", "a"));
    assert!(items(&found("chain_via_gf180mcuD")).contains(&"R1: via1"));
}

/// A matched resistor whose strip the check doesn't find, here R1's, its
/// head on a moved to another net, as a resistor drawn as strips in series
/// would have a head on their joint, is an error, a ValueError's words as
/// the Python's StripError was one, which the program's report holds as
/// the check's error, rather than a resistor left out. The rows record the
/// strip as R1's, so the error says what the drawing contradicts of the
/// record; with no record, it says that no strip of R1's nets is found.
#[test]
fn a_matched_resistor_whose_strip_isnt_found_is_an_error() {
    let fixture = "chain_strip_gf180mcuD";
    let failure = cells(PACKAGE, fixture)
        .matched_findings(&answer("gf180mcuD"))
        .expect_err("R1's strip isn't found");
    let signoff_cells::Failure::Strips(error) = &failure else {
        panic!("{failure:?}")
    };
    let top = library(PACKAGE, fixture).top;
    assert_eq!(
        error.problems,
        [
            format!(
                "{top}: resistor body at (-1.2, 0)-(-0.2, 5) um (between m and q) is recorded \
                 as R1's, which is between a and m"
            ),
            format!("{top}: R1 has 1 unit in the schematic but 0 in the cell"),
        ]
    );
    assert_eq!(failure.python().0, "ValueError");
    let failure = recordless(fixture)
        .matched_findings(&answer("gf180mcuD"))
        .expect_err("R1's strip isn't found");
    let signoff_cells::Failure::Strips(error) = &failure else {
        panic!("{failure:?}")
    };
    assert_eq!(
        error.problems,
        ["R1: no resistor strip of ppolyf_u_1k whose heads are on a and m"]
    );
    let report = report(PACKAGE, fixture);
    let errors: Vec<&str> = report
        .errors
        .iter()
        .filter(|e| e.hazard == HAZARD)
        .map(|e| e.reason.as_str())
        .collect();
    assert_eq!(errors.len(), 1);
    assert!(errors[0].contains(" is recorded as R1's"), "{}", errors[0]);
    assert!(!report.checked.iter().any(|h| h == HAZARD));
}

/// The cells of `fixture` with every cell's record of its strips and
/// plates cleared, as a cell drawn before the record is read.
fn recordless(fixture: &str) -> signoff_cells::Cells {
    use buffa::Message;
    let mut cleared = library(PACKAGE, fixture);
    let mut recorded = false;
    for cell in &mut cleared.cells {
        if let Some(cell_rust_proto::ledare::cell::Body::Geometry(drawn)) = &mut cell.body {
            recorded |= !drawn.passives.is_empty();
            drawn.passives.clear();
        }
    }
    assert!(recorded, "{fixture} records no strips");
    signoff_cells::Cells::read(
        cleared.encode_to_vec(),
        bytes(PACKAGE, &format!("{fixture}.circuit.binpb")),
        &bytes(PACKAGE, &format!("{fixture}.descriptor.binpb")),
    )
    .unwrap_or_else(|e| panic!("{fixture}'s cells can't be read: {e:?}"))
}

/// The rows record each strip that they draw with its resistor, so the
/// check takes each matched resistor's strips from the record. Where its
/// nets, size and markers already tell the resistors apart, the record
/// changes nothing: each fixture's held cuts, their owners and order,
/// findings, judgements and statements are those of its cells with the
/// record cleared.
#[test]
fn recorded_strips_hold_what_the_nets_found() {
    for fixture in [
        "chain_gf180mcuD",
        "chain_sky130A",
        "chain_critical_gf180mcuD",
        "chain_critical_sky130A",
        "chain_unheld_gf180mcuD",
        "chain_unheld_sky130A",
        "chain_via_gf180mcuD",
    ] {
        let hazard = answer(pdk_of(fixture));
        // A guideline of the deck for each cut and conductor that the answer
        // holds.
        let guidelines: Vec<(String, String, String)> = match &hazard.answer {
            Some(pdk_rust_proto::ledare::matched_cuts::Answer::Limits(limits)) => {
                (limits.enclosures.iter())
                    .map(|e| {
                        (
                            e.cut.clone(),
                            e.layer.clone(),
                            format!("{}.{}", e.cut, e.layer),
                        )
                    })
                    .collect()
            }
            _ => Vec::new(),
        };
        let (recorded, cleared) = (cells(PACKAGE, fixture), recordless(fixture));
        let cuts = recorded.matched_cuts().expect("the recorded strips");
        assert!(
            cuts.iter().any(|c| c.device.starts_with('R')),
            "{fixture}: {cuts:?}"
        );
        assert_eq!(
            cuts,
            cleared.matched_cuts().expect("the strips by their nets"),
            "{fixture}"
        );
        assert_eq!(
            recorded.matched_findings(&hazard).expect("findings"),
            cleared.matched_findings(&hazard).expect("findings"),
            "{fixture}"
        );
        assert_eq!(
            recorded
                .matched_judgements(&hazard, &guidelines)
                .expect("judgements"),
            cleared
                .matched_judgements(&hazard, &guidelines)
                .expect("judgements"),
            "{fixture}"
        );
        assert_eq!(
            recorded.matched_stated(&hazard).expect("statements"),
            cleared.matched_stated(&hazard).expect("statements"),
            "{fixture}"
        );
    }
}

/// M3's drain, d3, stated resistance-critical: the rows draw its cuts by
/// the PDK's figure, as a matched device's, its gates' too, and the check
/// holds them, none short; M1 and M2, unmatched and on no such net, aren't
/// held. Drawn as a PDK that holds no figure draws them, M3's fall short.
#[test]
fn a_transistor_on_the_net_is_drawn_and_held_as_a_matched_one() {
    for (pdk, cut) in [("gf180mcuD", "contact"), ("sky130A", "mcon")] {
        let fixture = format!("critical_{pdk}");
        let held = held(&fixture);
        assert_eq!(devices(&held), BTreeSet::from(["M3"]), "{fixture}");
        let nets = nets(&held);
        assert!(nets.contains("d3") && nets.contains("g3"), "{nets:?}");
        let found = found(&fixture);
        assert_eq!(found.len(), 1, "{fixture}");
        assert_eq!(found[0].item, format!("M3: {cut}"));
        assert!(close(found[0].value, 0.12), "{}", found[0].value);
        let unheld = found_of(&format!("critical_unheld_{pdk}"));
        assert_eq!(items(&unheld), [format!("M3: {cut}").as_str()]);
        assert!(unheld[0].ratio > 1.0, "{}", unheld[0].ratio);
    }
}

/// R1's end a stated resistance-critical: its heads are drawn by the figure
/// and held, both of them, as a matched resistor's; R2, with no end on a,
/// isn't.
#[test]
fn a_resistor_with_an_end_on_the_net_is_drawn_and_held() {
    for (pdk, cut) in [("gf180mcuD", "contact"), ("sky130A", "mcon")] {
        let fixture = format!("chain_critical_{pdk}");
        let held = held(&fixture);
        assert_eq!(devices(&held), BTreeSet::from(["R1"]), "{fixture}");
        let on: BTreeSet<&str> = held
            .iter()
            .filter(|c| c.layer == cut)
            .map(|c| c.net.as_str())
            .collect();
        assert_eq!(on, BTreeSet::from(["a", "m"]), "{fixture}");
        let found = found(&fixture);
        assert_eq!(found.len(), 1, "{fixture}");
        assert!(found[0].value >= 0.12 - 1e-9, "{}", found[0].value);
    }
}

/// The fixtures whose reports the program wrote whole, all but the one
/// whose strip isn't found.
const REPORTED: [&str; 44] = [
    "chain_gf180mcuD",
    "chain_sky130A",
    "chain_critical_gf180mcuD",
    "chain_critical_sky130A",
    "chain_unheld_gf180mcuD",
    "chain_unheld_sky130A",
    "chain_via_gf180mcuD",
    "critical_gf180mcuD",
    "critical_sky130A",
    "critical_unheld_gf180mcuD",
    "critical_unheld_sky130A",
    "declined_all_sky130A",
    "declined_named_sky130A",
    "flared_step_220_700_gf180mcuD",
    "flared_step_220_700_under_outer_gf180mcuD",
    "flared_step_220_700_under_shared_gf180mcuD",
    "flared_step_220_830_butted_gf180mcuD",
    "flared_step_220_830_butted_under_outer_gf180mcuD",
    "flared_step_220_830_butted_under_shared_gf180mcuD",
    "minimal_sky130A",
    "minimal_unheld_sky130A",
    "mirrored_sky130A",
    "pair_gf180mcuD",
    "pair_apart_gf180mcuD",
    "pair_chain_gf180mcuD",
    "pair_past_gf180mcuD",
    "pair_rail_gf180mcuD",
    "pair_strap_gf180mcuD",
    "pair_unheld_gf180mcuD",
    "parent_gf180mcuD",
    "plain_sky130A",
    "plain_chain_unheld_gf180mcuD",
    "plain_strap_gf180mcuD",
    "plain_unheld_gf180mcuD",
    "plain_unheld_sky130A",
    "quad_gf180mcuD",
    "quad_all_gf180mcuD",
    "quad_both_gf180mcuD",
    "quad_m1m2_gf180mcuD",
    "quad_m3m4_gf180mcuD",
    "straight_step_420_1500_both_gf180mcuD",
    "straight_step_420_1500_narrow_gf180mcuD",
    "turned_sky130A",
    "two_pairs_sky130A",
];

/// The program's report of each fixture holds the check's findings and
/// statements of its cells by its PDK's own answer, whole, the hazard
/// checked and no error of it: what the golden test holds of the reports is
/// the cells' findings.
#[test]
fn the_reports_hold_the_cells_findings() {
    for fixture in REPORTED {
        let found = report(PACKAGE, fixture);
        let of: Vec<SignoffFinding> = found
            .findings
            .iter()
            .filter(|f| f.hazard == HAZARD)
            .cloned()
            .collect();
        assert_eq!(of, self::found(fixture), "{fixture}");
        assert_eq!(found.stated_matched_cuts, stated(fixture), "{fixture}");
        assert!(found.checked.iter().any(|h| h == HAZARD), "{fixture}");
        assert!(
            !found.errors.iter().any(|e| e.hazard == HAZARD),
            "{fixture}"
        );
    }
}

/// Matched narrow `220 nm` device sharing a Case A step with an unmatched wider
/// neighbor (`220 ~ 700 nm` ordinary and `220 ~ 830 nm` butted) owns BOTH its
/// flared outer contact AND the shared Case A contact on `"x"` (while leaving
/// the unmatched wide neighbor's own cuts unowned), passes at CO.6iii's
/// `0.12 um` enclosure, and catches deliberate `20 nm` under-enclosure at BOTH
/// the outer contact and that shared Case A cut.
#[test]
fn narrow_flared_case_a_steps_own_outer_and_shared_cuts_and_catch_under_enclosure() {
    for (base, outer_net, unmatched_net) in [
        ("flared_step_220_700", "s1", "d3"),
        ("flared_step_220_830_butted", "b", "g3"),
    ] {
        let good = format!("{base}_gf180mcuD");
        let cuts = held(&good);
        assert_eq!(devices(&cuts), BTreeSet::from(["MA", "MA2"]), "{good}");
        assert!(
            !nets(&cuts).contains(unmatched_net),
            "{good}: unmatched wide neighbor's net {unmatched_net} must not be held"
        );
        // MA owns its outer contact and the shared Case A cut on "x".
        assert!(
            cuts.iter()
                .any(|c| c.net == outer_net && c.owners == ["MA"] && c.layer == "contact"),
            "{good}: expected MA outer contact on {outer_net}: {cuts:?}"
        );
        let shared: Vec<&Held> = cuts
            .iter()
            .filter(|c| c.net == "x" && c.layer == "contact")
            .collect();
        assert_eq!(shared.len(), 1, "{good}: {shared:?}");
        assert_eq!(shared[0].owners, ["MA"], "{good}");

        // Clean baseline passes CO.6iii (`value == 0.12`, `ratio == 1.0`).
        let clean = found(&good);
        assert_eq!(clean.len(), 1, "{good}: {clean:?}");
        assert!(close(clean[0].value, 0.12), "{good}: {}", clean[0].value);
        assert!(close(clean[0].ratio, 1.0), "{good}: {}", clean[0].ratio);

        // Deliberate 20 nm under-enclosure at BOTH outer and shared cuts is caught.
        for (which, expected_net) in [("under_outer", outer_net), ("under_shared", "x")] {
            let bad = format!("{base}_{which}_gf180mcuD");
            let bad_found = found(&bad);
            assert_eq!(items(&bad_found), ["MA: contact"], "{bad}");
            assert!(
                close(bad_found[0].value, 0.02),
                "{bad}: {}",
                bad_found[0].value
            );
            assert!(
                close(bad_found[0].ratio, 6.0),
                "{bad}: {}",
                bad_found[0].ratio
            );
            // Verify the failing cut is on the intended net.
            let Some(finding_part::Detail::MatchedCut(mc)) = &bad_found[0].parts[0].detail else {
                panic!("{bad}: expected matched_cut part: {:?}", bad_found[0].parts);
            };
            let bad_cut_rect = mc.cut.as_option().expect("failing matched_cut rect");
            let target_rect = Rect {
                x0: bad_cut_rect.x0,
                y0: bad_cut_rect.y0,
                x1: bad_cut_rect.x1,
                y1: bad_cut_rect.y1,
            };
            assert!(
                cuts.iter()
                    .any(|c| c.net == expected_net && c.rect == target_rect),
                "{bad}: failing cut {target_rect:?} must be on net {expected_net}"
            );
        }
    }
}

/// Unchanged straight `420 ~ 1500 nm` step preservation regression:
/// - When only `MA` (`420 nm`) is matched, `MA` owns ONLY the bottom cut on
///   `"x"` (1 of the 3 cuts, never expanding to the upper two).
/// - When both `MA` (`420 nm`) and `MB` (`1500 nm`) are matched with `MA`
///   sorting first, the 3 cuts on `"x"` (bottom to top) have exact owners
///   `["MA", "MB"]`, `["MB"]`, `["MB"]`.
#[test]
fn straight_420_1500_step_preserves_cut_sets_and_owners() {
    let ma_channel_y0 = |fixture: &str| -> i64 {
        // MA sits in the top row `r1` with channel height 420 nm.
        flat(PACKAGE, fixture)
            .iter()
            .filter(|s| s.layer == "diff" && s.net.is_empty() && s.rect.height() == 420)
            .map(|s| s.rect.y0)
            .max()
            .unwrap_or_else(|| panic!("{fixture}: missing MA 420 nm channel"))
    };
    let drawn_x_rel = |fixture: &str, ch_y0: i64| -> Vec<(i64, i64, i64, i64)> {
        let mut rects: Vec<(i64, i64, i64, i64)> = flat(PACKAGE, fixture)
            .iter()
            .filter(|s| s.layer == "contact" && s.net == "x")
            .map(|s| (s.rect.x0, s.rect.x1, s.rect.y0 - ch_y0, s.rect.y1 - ch_y0))
            .collect();
        rects.sort();
        rects
    };

    let narrow_y0 = ma_channel_y0("straight_step_420_1500_narrow_gf180mcuD");
    let both_y0 = ma_channel_y0("straight_step_420_1500_both_gf180mcuD");

    // Pin the complete drawn 3-cut set on `"x"` in BOTH fixtures before
    // verifying ownership separately, so losing either unowned upper cut in
    // the narrow-only fixture cannot pass.
    let drawn_narrow = drawn_x_rel("straight_step_420_1500_narrow_gf180mcuD", narrow_y0);
    let drawn_both = drawn_x_rel("straight_step_420_1500_both_gf180mcuD", both_y0);
    assert_eq!(drawn_narrow.len(), 3, "{drawn_narrow:?}");
    assert_eq!(drawn_narrow, drawn_both);
    let drawn_y_spans: Vec<(i64, i64)> = drawn_narrow
        .iter()
        .map(|&(_, _, y0, y1)| (y0, y1))
        .collect();
    assert_eq!(drawn_y_spans, [(170, 390), (640, 860), (1110, 1330)]);

    let narrow_x: Vec<Held> = held("straight_step_420_1500_narrow_gf180mcuD")
        .into_iter()
        .filter(|c| c.net == "x" && c.layer == "contact")
        .collect();
    assert_eq!(narrow_x.len(), 1, "{narrow_x:?}");
    assert_eq!(narrow_x[0].owners, ["MA"]);
    assert_eq!(
        (
            narrow_x[0].rect.x0,
            narrow_x[0].rect.x1,
            narrow_x[0].rect.y0 - narrow_y0,
            narrow_x[0].rect.y1 - narrow_y0,
        ),
        drawn_narrow[0]
    );

    let mut both_x: Vec<Held> = held("straight_step_420_1500_both_gf180mcuD")
        .into_iter()
        .filter(|c| c.net == "x" && c.layer == "contact")
        .collect();
    both_x.sort_by_key(|c| c.rect.y0);
    assert_eq!(both_x.len(), 3, "{both_x:?}");
    let both_rel: Vec<(i64, i64, i64, i64)> = both_x
        .iter()
        .map(|c| {
            (
                c.rect.x0,
                c.rect.x1,
                c.rect.y0 - both_y0,
                c.rect.y1 - both_y0,
            )
        })
        .collect();
    assert_eq!(both_rel, drawn_both);
    let owners: Vec<Vec<&str>> = both_x
        .iter()
        .map(|c| c.owners.iter().map(String::as_str).collect())
        .collect();
    assert_eq!(owners, [vec!["MA", "MB"], vec!["MB"], vec!["MB"]]);
}
