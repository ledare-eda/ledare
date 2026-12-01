// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The guard rings' check on cells whose rows the rows draw with rings on
//! both PDKs, and on cells made of them (guard_rings_fixtures.py), read as
//! the sign-off program reads them (`signoff_cells::Cells`), by the tests'
//! rules, gf180mcuD's 14.3.4 items 4 and 5, on both PDKs: rings as the rows
//! draw them, which hold as many contacts as fit, their metal closed, and
//! fall short of nothing but their metal's width, beside which the cell
//! leaves room, a finding of each side but where another net's metal takes
//! the room; a flattened subcell's rings in its frame; a feed past a ring, a
//! jogged rail, a long section across both heights and a widening, each
//! held; rings of several rows of contacts; a placed block's nets as its
//! parent names them; a column short of a contact or of its metal, and room
//! within a ring, each a finding; a cell without a ring, none; the check's
//! run by each PDK's answer; a deep chain, and sides past 64 bits; each
//! fixture's rings counted; and the program's reports of the fixtures, each
//! finding whole, whose part that the check writes is the golden test's
//! (testdata/guard_rings_reports_golden.txtpb).

use cell_rust_proto::ledare::Rect as RectMessage;
use geometry::Rect;
use guard_rings::{Ring, Shape as RingShape, closed, footprints, metal};
use pdk_rust_proto::ledare::Unchecked;
use report_rust_proto::ledare::SignoffFinding;
use signoff_fixtures::{cells, descriptor, flat, geometry, named, report, signoff};
use signoff_rust_proto::ledare::{GuardRings, guard_rings as answer};

const PACKAGE: &str = "ledare/signoff/guard_rings";
const PDKS: [&str; 2] = ["gf180mcuD", "sky130A"];
const HAZARD: &str = "guard_rings";
const SIDES: [&str; 4] = ["top", "bottom", "left", "right"];

/// The tests' rules: gf180mcuD's answer, by 14.3.4 items 4 and 5, which the
/// fixtures' reports are written by on both PDKs.
fn rules() -> GuardRings {
    signoff(PACKAGE, "gf180mcuD")
        .guard_rings
        .as_option()
        .cloned()
        .expect("14.3.4 items 4 and 5")
}

/// The check's findings of `fixture` by the tests' rules.
fn found(fixture: &str) -> Vec<SignoffFinding> {
    cells(PACKAGE, fixture)
        .guard_rings(&rules())
        .unwrap_or_else(|e| panic!("{fixture}: {e:?}"))
}

fn items(found: &[SignoffFinding]) -> Vec<&str> {
    found.iter().map(|f| f.item.as_str()).collect()
}

/// How many rings of `fixture` the check holds.
fn held(fixture: &str) -> usize {
    cells(PACKAGE, fixture).guard_rings_held()
}

fn rect(r: Option<&RectMessage>) -> Rect {
    let r = r.cloned().unwrap_or_default();
    Rect {
        x0: r.x0,
        y0: r.y0,
        x1: r.x1,
        y1: r.y1,
    }
}

/// The rings that `fixture`'s top cell records, each by its name, as the
/// check reads them.
fn rings(fixture: &str) -> Vec<(String, Ring)> {
    geometry(PACKAGE, fixture)
        .guard_rings
        .iter()
        .map(|r| {
            let ring = Ring {
                net: r.net.clone(),
                well: r.well,
                top: rect(r.top.as_option()),
                bottom: rect(r.bottom.as_option()),
                left: rect(r.left.as_option()),
                right: rect(r.right.as_option()),
                contact_rows: i128::from(r.contact_rows),
            };
            (r.name.clone(), ring)
        })
        .collect()
}

fn ring(fixture: &str, name: &str) -> Ring {
    rings(fixture)
        .into_iter()
        .find(|(n, _)| n == name)
        .map(|(_, r)| r)
        .unwrap_or_else(|| panic!("{fixture} has no ring {name}"))
}

fn side(ring: &Ring, side: &str) -> Rect {
    match side {
        "top" => ring.top,
        "bottom" => ring.bottom,
        "left" => ring.left,
        _ => ring.right,
    }
}

/// `fixture`'s shapes flat, as the check reads them.
fn shapes(fixture: &str) -> Vec<RingShape> {
    flat(PACKAGE, fixture)
        .into_iter()
        .map(|s| RingShape {
            layer: s.layer,
            rect: s.rect,
            net: s.net,
        })
        .collect()
}

/// The rectangles of `fixture`'s m1 on `net`, flat.
fn m1_of(fixture: &str, net: &str) -> Vec<Rect> {
    flat(PACKAGE, fixture)
        .into_iter()
        .filter(|s| s.layer == "m1" && s.net == net)
        .map(|s| s.rect)
        .collect()
}

/// m1's least width on `fixture`'s descriptor.
fn m1_width(fixture: &str) -> i64 {
    descriptor(PACKAGE, fixture)
        .layout
        .as_option()
        .and_then(|l| l.layers.iter().find(|l| l.name == "m1"))
        .map(|l| l.min_width_nm)
        .expect("m1")
}

/// The n-ring's top tap of `fixture`, and the rail that the m1 on vss over
/// it makes, of the shapes that run across its middle (the fixtures'
/// `_over`).
fn rail(fixture: &str) -> (Rect, Rect) {
    let top = ring(fixture, "nring").top;
    let over = m1_of(fixture, "vss")
        .into_iter()
        .filter(|r| r.overlaps(&top) && r.x0 < top.cx() && top.cx() < r.x1);
    (top, Rect::bounding(over).expect("a rail over the top"))
}

/// The one finding of `item` among `found`.
fn the_one(found: &[SignoffFinding], item: &str) -> SignoffFinding {
    let of: Vec<&SignoffFinding> = found.iter().filter(|f| f.item == item).collect();
    assert_eq!(of.len(), 1, "{item}: {:?}", items(found));
    of[0].clone()
}

/// That each side of the rings of `fixture`'s drawing holds as many
/// contacts as fit, at least one: its `short` fixture, a contact taken out
/// of the middle of each side of each ring, falls short of each side by
/// that one, its contacts' findings one a side, in the rings' order, each
/// side's top, bottom, left, right, as the check counts them, at least one
/// fitting.
fn as_many_as_fit(short: &str) {
    let found = found(short);
    let contacts: Vec<&SignoffFinding> = found
        .iter()
        .filter(|f| f.item.ends_with(" contacts"))
        .collect();
    let each: Vec<String> = rings(short)
        .iter()
        .flat_map(|(name, _)| SIDES.map(|side| format!("{name}: {side} contacts")))
        .collect();
    let named: Vec<&str> = contacts.iter().map(|f| f.item.as_str()).collect();
    assert_eq!(named, each, "{short}");
    for finding in contacts {
        assert!(finding.at_least, "{short}: {}", finding.item);
        assert!(finding.limit >= 1.0, "{short}: {}", finding.item);
        assert_eq!(
            finding.value,
            finding.limit - 1.0,
            "{short}: {}",
            finding.item
        );
        assert_eq!(finding.unit, "contacts");
    }
}

/// That each side of each ring of `fixture`'s own holds as many contacts as
/// fit, at least one, as the check counts them (`guard_rings::contacts`), on
/// the cell's rules: the counts that no finding gives where they are equal.
fn each_side_full(fixture: &str) {
    let read = cells(PACKAGE, fixture);
    let flat = shapes(fixture);
    let rings = rings(fixture);
    assert_eq!(rings.len(), 2, "{fixture}");
    for (name, ring) in rings {
        let counted = guard_rings::contacts(&mut read.guard_ring_rules(), &ring, &flat)
            .unwrap_or_else(|e| panic!("{fixture}: {name}: {e:?}"));
        let sides: Vec<&str> = counted.iter().map(|(side, ..)| *side).collect();
        assert_eq!(sides, SIDES, "{fixture}: {name}");
        for (side, drawn, fit) in counted {
            assert_eq!(drawn, fit, "{fixture}: {name}: {side}");
            assert!(fit > 0, "{fixture}: {name}: {side}");
        }
    }
}

/// A flattened subcell's rings, turned 180 or mirrored, are held as in the
/// subcell's own cell, in its frame, by its tap rows, each named by its
/// path; and a contact missing from its ring's side falls short there too.
#[test]
fn a_flattened_subcells_rings_are_held_in_its_frame() {
    for pdk in PDKS {
        let own: Vec<(String, String)> = found(&format!("up_{pdk}"))
            .into_iter()
            .map(|f| (format!("first/{}", f.item), f.context))
            .collect();
        for turn in ["flat180", "flatmirror"] {
            let fixture = format!("{turn}_{pdk}");
            let found: Vec<(String, String)> = found(&fixture)
                .into_iter()
                .map(|f| (f.item, f.context))
                .collect();
            assert_eq!(found, own, "{fixture}");
            assert_eq!(held(&fixture), 2, "{fixture}");
            let short = found_short(&format!("{turn}_short_{pdk}"));
            assert!(short.contains(&"first/nring: left contacts".to_string()));
        }
    }
}

fn found_short(fixture: &str) -> Vec<String> {
    found(fixture).into_iter().map(|f| f.item).collect()
}

/// Of nothing but their metal's width, which the rows draw at its least
/// beside the room that the stacking leaves; with another net's metal in
/// that room, of nothing. Each side holds as many contacts as fit, and each
/// ring's metal is closed.
#[test]
fn rings_as_the_rows_draw_them_fall_short_of_their_widths() {
    for pdk in PDKS {
        for way in ["up", "down"] {
            let fixture = format!("{way}_{pdk}");
            assert_eq!(held(&fixture), 2, "{fixture}");
            let found = found(&fixture);
            assert!(!found.is_empty(), "{fixture}");
            for finding in &found {
                assert!(finding.item.ends_with(" width"), "{}", finding.item);
                assert!(finding.context.contains("m1's least width"));
                assert!(finding.context.contains("14.3.4 item 4"));
            }
            assert_eq!(
                self::found(&format!("{way}_taken_{pdk}")),
                Vec::new(),
                "{fixture}"
            );
            each_side_full(&fixture);
            as_many_as_fit(&format!("{way}_short_{pdk}"));
            let flat = shapes(&fixture);
            for (name, ring) in rings(&fixture) {
                assert_eq!(closed(&ring, &flat), Ok(true), "{fixture}: {name}");
            }
        }
    }
}

/// The metal that the fixtures' `_taken` adds, y's beside each side's metal,
/// stands beside the bands that the check reads of it (`metal`, with no
/// footprint), two strips of m1's least width a band, as the test's
/// `_taken` took them of the binding's `metal`.
#[test]
fn the_taken_strips_stand_beside_the_checks_bands() {
    for pdk in PDKS {
        for drawing in ["up", "down", "rows2", "rows4"] {
            let drawn = format!("{drawing}_{pdk}");
            let taken = format!("{drawing}_taken_{pdk}");
            let w = m1_width(&drawn);
            let mut beside: Vec<Rect> = Vec::new();
            for (_, ring) in rings(&drawn) {
                let own = m1_of(&drawn, &ring.net);
                for name in SIDES {
                    let horizontal = name == "top" || name == "bottom";
                    let bands = metal(&side(&ring, name), horizontal, &own, &[])
                        .unwrap_or_else(|| panic!("{drawn}: no m1 over {name}"));
                    for b in bands {
                        if horizontal {
                            beside.push(Rect::new(b.x0, b.y1, b.x1, b.y1 + w));
                            beside.push(Rect::new(b.x0, b.y0 - w, b.x1, b.y0));
                        } else {
                            beside.push(Rect::new(b.x1, b.y0, b.x1 + w, b.y1));
                            beside.push(Rect::new(b.x0 - w, b.y0, b.x0, b.y1));
                        }
                    }
                }
            }
            let before = flat(PACKAGE, &drawn);
            let after = flat(PACKAGE, &taken);
            assert_eq!(after[..before.len()], before[..], "{taken}");
            let added = &after[before.len()..];
            assert!(
                added.iter().all(|s| s.layer == "m1" && s.net == "y"),
                "{taken}"
            );
            let mut added: Vec<Rect> = added.iter().map(|s| s.rect).collect();
            let key = |r: &Rect| (r.x0, r.y0, r.x1, r.y1);
            added.sort_by_key(key);
            beside.sort_by_key(key);
            assert_eq!(added, beside, "{taken}");
        }
    }
}

/// MN's ring's top tap 2 um above MN's row, beside whose rail the cell
/// leaves room within the ring, and an m1 feed on vss over the rail, three
/// times as long as the ring is wide, with another net's metal beside its
/// ends beyond the ring: the room beside the rail over the ring's top is
/// still found.
#[test]
fn a_feed_past_the_ring_hides_no_room_beside_its_rail() {
    for pdk in PDKS {
        assert!(items(&found(&format!("gap_{pdk}"))).contains(&"nring: top width"));
        assert!(items(&found(&format!("feed_{pdk}"))).contains(&"nring: top width"));
    }
}

/// MN's ring's top rail, of taps of four rows of contacts, as two sections
/// at different heights, each m1's least width, joined by a jog in the
/// middle and by the columns at their ends, closed, with room beside them
/// within the tap: its sections and the jog are held, but the columns'
/// footprints, a finding of the top's width; and a side with no m1 over its
/// tap along part of its span, a finding that says so.
#[test]
fn a_jogged_rails_sections_are_held() {
    for pdk in PDKS {
        let (top, rail) = rail(&format!("rows4_{pdk}"));
        let jogged = format!("jogged_{pdk}");
        let w = m1_width(&jogged);
        let nring = ring(&jogged, "nring");
        assert_eq!(nring.top, top);
        assert_eq!(closed(&nring, &shapes(&jogged)), Ok(true), "{jogged}");
        let bands = metal(
            &top,
            true,
            &m1_of(&jogged, "vss"),
            &footprints(&nring, "top", &[]),
        )
        .expect("the jogged rail's bands");
        let spans: Vec<(i64, i64)> = bands
            .iter()
            .filter(|b| b.width() >= w)
            .map(|b| (b.y0, b.y1))
            .collect();
        assert_eq!(
            spans,
            [
                (rail.y0, rail.y0 + w),
                (rail.y0, rail.y1),
                (rail.y1 - w, rail.y1)
            ],
            "{jogged}"
        );
        let width = the_one(&found(&jogged), "nring: top width");
        assert!(
            width.context.contains("within its top side's m1"),
            "{}",
            width.context
        );
        let gone = format!("jogged_gone_{pdk}");
        assert_eq!(metal(&top, true, &m1_of(&gone, "vss"), &[]), None);
        let width = the_one(&found(&gone), "nring: top width");
        assert!(
            width.context.contains("doesn't run over its tap"),
            "{}",
            width.context
        );
    }
}

/// `value` down and up to `fixture`'s grid, as `Tech` snaps it.
fn snapped(fixture: &str, value: i64) -> (i64, i64) {
    let grid = descriptor(PACKAGE, fixture).grid_nm;
    let down = value.div_euclid(grid) * grid;
    (down, if down == value { value } else { down + grid })
}

/// MN's ring, around 16 fingers, its top rail, of taps of four rows of
/// contacts, as three sections, closed: a low one at its left, a high one
/// at its right, each m1's least width, and between them one along half the
/// tap, longer than it is wide, that spans both heights; other nets' metal
/// beside the low and high sections' far ends: the middle section is no
/// transition but a stretch of the rail, held, a finding of the top's width
/// beside it.
#[test]
fn a_long_section_across_both_heights_is_held() {
    for pdk in PDKS {
        let base = format!("rows4_16_{pdk}");
        let (top, rail) = rail(&base);
        let w = m1_width(&base);
        let (a, _) = snapped(&base, top.x0 + top.width() / 4);
        let (_, b) = snapped(&base, top.x1 - top.width() / 4);
        assert!(b - a > rail.height(), "{base}");
        assert!(rail.y0 + w < rail.y1 - w, "{base}");
        let long = format!("long_{pdk}");
        let nring = ring(&long, "nring");
        assert_eq!(closed(&nring, &shapes(&long)), Ok(true), "{long}");
        assert!(items(&found(&long)).contains(&"nring: top width"));
        let bands = metal(&top, true, &m1_of(&long, "vss"), &[]).expect("the bands");
        assert!(
            bands.contains(&Rect::new(a, rail.y0, b, rail.y1)),
            "{long}: {bands:?}"
        );
    }
}

/// MN's ring, around 16 fingers, its top rail, of taps of four rows of
/// contacts, one continuous rail: m1's least width either side of a square
/// widening in its middle three times as wide, closed; other nets' metal
/// beside the narrow stretches' far ends: the widening is a stretch of the
/// rail, held for the room beside it, a finding of the top's width.
#[test]
fn a_widening_of_the_rail_is_held() {
    for pdk in PDKS {
        let base = format!("rows4_16_{pdk}");
        let (_, rail) = rail(&base);
        assert!(3 * m1_width(&base) <= rail.height(), "{base}");
        let widening = format!("widening_{pdk}");
        let nring = ring(&widening, "nring");
        assert_eq!(closed(&nring, &shapes(&widening)), Ok(true), "{widening}");
        assert!(items(&found(&widening)).contains(&"nring: top width"));
    }
}

/// Rings whose taps hold two and four rows of contacts, the latter an
/// array's on gf180mcuD (CO.2b), as many as fit in each side; with the room
/// beside their metal taken, nothing.
#[test]
fn rings_of_several_rows_of_contacts_fall_short_of_nothing() {
    for pdk in PDKS {
        for rows in [2, 4] {
            let fixture = format!("rows{rows}_{pdk}");
            for (name, ring) in rings(&fixture) {
                assert_eq!(ring.contact_rows, rows, "{fixture}: {name}");
            }
            each_side_full(&fixture);
            as_many_as_fit(&format!("rows{rows}_short_{pdk}"));
            assert_eq!(found(&format!("rows{rows}_taken_{pdk}")), Vec::new());
        }
    }
}

/// A placed block's m1 on its own vss, in the room below MN's ring's top
/// tap, 600 nm wide and 300 high, a contact's pitch below the tap: joined to
/// the parent's vssa, another net than the ring's, it leaves no room there;
/// joined to the parent's vss, the ring's net, it is the ring's own metal,
/// and the room is found.
#[test]
fn a_placed_blocks_nets_are_the_parents() {
    for (joined, room) in [("vssa", false), ("vss", true)] {
        let fixture = format!("placed_{joined}_gf180mcuD");
        let cut = descriptor(PACKAGE, &fixture)
            .layout
            .as_option()
            .and_then(|l| l.cuts.iter().find(|c| c.name == "contact"))
            .map(|c| c.size_nm + c.space_nm)
            .expect("contact");
        let top = ring(&fixture, "nring").top;
        let at = Rect::new(
            top.cx() - 300,
            top.y0 - cut,
            top.cx() + 300,
            top.y0 - cut + 300,
        );
        let placed: Vec<(String, Rect, String)> = named(PACKAGE, &fixture)
            .into_iter()
            .filter(|(path, _)| path == "X1")
            .map(|(_, s)| (s.layer, s.rect, s.net))
            .collect();
        assert_eq!(
            placed,
            [("m1".to_string(), at, joined.to_string())],
            "{fixture}"
        );
        let found = found(&fixture);
        assert_eq!(
            items(&found).contains(&"nring: top room"),
            room,
            "{fixture}: {:?}",
            items(&found)
        );
    }
}

#[test]
fn a_column_short_of_a_contact_falls_short() {
    for pdk in PDKS {
        let fixture = format!("without_contact_{pdk}");
        let found: Vec<SignoffFinding> = found(&fixture)
            .into_iter()
            .filter(|f| !f.item.ends_with(" width"))
            .collect();
        assert_eq!(items(&found), ["nring: left contacts"], "{fixture}");
        let short = &found[0];
        assert!(short.at_least);
        assert_eq!(short.value, short.limit - 1.0);
        assert!(short.context.contains("14.3.4 item 4"), "{}", short.context);
    }
}

#[test]
fn a_columns_metal_broken_falls_short() {
    for pdk in PDKS {
        let fixture = format!("without_m1_{pdk}");
        assert!(
            items(&found(&fixture)).contains(&"nring: metal"),
            "{fixture}"
        );
    }
}

/// MN's ring's top tap 2 um above MN's row leaves room below it for
/// another row of contacts; the p-ring none.
#[test]
fn room_within_a_ring_falls_short() {
    for pdk in PDKS {
        let found = found(&format!("gap_{pdk}"));
        let top = the_one(&found, "nring: top room");
        assert!(
            top.context.contains("within its top side"),
            "{}",
            top.context
        );
        assert!(top.context.contains("14.3.4 item 5"), "{}", top.context);
        assert!(
            !found
                .iter()
                .any(|f| f.item.ends_with("room") && f.item.contains("pring")),
            "{pdk}"
        );
    }
}

#[test]
fn a_cell_without_a_ring_holds_none() {
    assert_eq!(held("ringless_gf180mcuD"), 0);
    assert_eq!(found("ringless_gf180mcuD"), Vec::new());
}

/// gf180mcuD answers it by 14.3.4 items 4 and 5, which the sign-off checks'
/// action runs; sky130A unchecked, which it lists without a finding; an
/// unchecked answer finds nothing.
#[test]
fn it_runs_by_the_pdks_answer() {
    for pdk in PDKS {
        let found = report(PACKAGE, &format!("gap_{pdk}"));
        let hazards: Vec<&str> = found.findings.iter().map(|f| f.hazard.as_str()).collect();
        let own = signoff(PACKAGE, pdk)
            .guard_rings
            .as_option()
            .cloned()
            .unwrap_or_default();
        if matches!(own.answer, Some(answer::Answer::Limits(_))) {
            assert!(found.checked.iter().any(|h| h == HAZARD), "{pdk}");
            assert!(hazards.contains(&HAZARD), "{pdk}");
        } else {
            assert!(!hazards.contains(&HAZARD), "{pdk}");
            assert!(found.unchecked.iter().any(|u| u.hazard == HAZARD), "{pdk}");
        }
    }
    let unchecked = GuardRings {
        answer: Some(answer::Answer::Unchecked(Box::new(Unchecked {
            reason: "a test's".to_string(),
            ..Default::default()
        }))),
        ..Default::default()
    };
    assert_eq!(
        cells(PACKAGE, "gap_gf180mcuD").guard_rings(&unchecked),
        Ok(Vec::new())
    );
}

/// The fixtures whose reports the program wrote by the tests' rules.
fn by_the_rules() -> Vec<String> {
    let both = [
        "up",
        "down",
        "up_taken",
        "down_taken",
        "up_short",
        "down_short",
        "flat180",
        "flatmirror",
        "flat180_short",
        "flatmirror_short",
        "feed",
        "rows2",
        "rows2_taken",
        "rows2_short",
        "rows4",
        "rows4_taken",
        "rows4_short",
        "jogged",
        "jogged_gone",
        "rows4_16",
        "long",
        "widening",
        "without_contact",
        "without_m1",
    ];
    let mut fixtures: Vec<String> = both
        .iter()
        .flat_map(|case| PDKS.map(|pdk| format!("{case}_{pdk}")))
        .collect();
    fixtures.extend(
        [
            "gap_gf180mcuD",
            "room_sky130A",
            "placed_vssa_gf180mcuD",
            "placed_vss_gf180mcuD",
            "ringless_gf180mcuD",
        ]
        .map(String::from),
    );
    fixtures
}

/// How many rings each fixture holds, the cell's own and its flattened
/// subcells': the two rings that the rows draw around MN and MP, of every
/// fixture but `ringless`, which records none, as the Python's tests held
/// the Python's count of every fixture to the program's (`_alike`).
#[test]
fn each_fixture_holds_its_rings() {
    for fixture in by_the_rules() {
        let rings = if fixture == "ringless_gf180mcuD" {
            0
        } else {
            2
        };
        assert_eq!(held(&fixture), rings, "{fixture}");
    }
}

/// The program's report of each fixture holds the check's findings of its
/// cells by the tests' rules, whole, with the hazard checked and no error:
/// what the golden test holds of the reports is the cells' findings, as the
/// Python's tests held the cells' to the Python's.
#[test]
fn the_reports_hold_the_cells_findings() {
    for fixture in by_the_rules() {
        let found = report(PACKAGE, &fixture);
        let of: Vec<SignoffFinding> = found
            .findings
            .iter()
            .filter(|f| f.hazard == HAZARD)
            .cloned()
            .collect();
        assert_eq!(of, self::found(&fixture), "{fixture}");
        assert!(found.checked.iter().any(|h| h == HAZARD), "{fixture}");
        assert!(
            !found.errors.iter().any(|e| e.hazard == HAZARD),
            "{fixture}"
        );
    }
}

/// A ringed cell that places a chain of 1,100 cells, each the next, an m2
/// shape at its bottom: the program walks the chain, as the nets' walk
/// takes any depth (decisions/layout_library.md), and finds what it finds
/// of the cell alone, where the Python raised a RecursionError at its own
/// limit and found the same with it raised.
#[test]
fn a_deep_chains_rings_are_held_unbounded() {
    let deep = found("deep_gf180mcuD");
    assert!(!deep.is_empty());
    assert_eq!(deep, found("up_gf180mcuD"));
    assert_eq!(held("deep_gf180mcuD"), 2);
}

/// The class and words of the program's refusal of `fixture`'s rings.
fn refused(fixture: &str) -> (&'static str, String) {
    match cells(PACKAGE, fixture).guard_rings(&rules()) {
        Err(failure) => failure.python(),
        Ok(found) => panic!("{fixture}: {:?}", items(&found)),
    }
}

/// A ring's top whose ends hold in 64 bits and whose width doesn't: an
/// OverflowError, as the other refusals past 64 bits, where the drawing's
/// arithmetic of its contacts panicked.
#[test]
fn a_side_wider_than_64_bits_is_refused_as_an_overflow() {
    let (class, words) = refused("wide_top_gf180mcuD");
    assert_eq!(class, "OverflowError");
    assert!(words.contains("64 bits"), "{words}");
}

/// Contacts 1,000 nm square 1,001 nm apart less, on a grid of 1 nm: of a
/// ring whose top holds contacts in a region 1 nm wide at 2^63 - 201, the
/// first contact's edge passes 64 bits, which the last's doesn't show; an
/// OverflowError, where the drawing's arithmetic panicked (commit 4eb6293ae's
/// re-check).
#[test]
fn a_negative_pitchs_first_contact_past_64_bits_is_refused() {
    let (class, words) = refused("negative_pitch_gf180mcuD");
    assert_eq!(class, "OverflowError");
    assert!(words.contains("64 bits"), "{words}");
}
