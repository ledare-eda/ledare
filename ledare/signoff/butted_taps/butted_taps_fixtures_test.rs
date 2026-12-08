// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The butted taps' check on the cells that the rows draw on both PDKs
//! (butted_taps_fixtures.py), read as the sign-off program reads them
//! (`signoff_cells::Cells`): the devices at a row's outer ends whose sources
//! are on their bodies, NMOS and PMOS, butted and not, turned up and down;
//! a mirrored row's devices of one finger, whose sources the rows share at
//! the axis unless they butt them; a source that isn't on its body; a placed
//! block's devices, which are its own; and an answer that isn't the rule's.
//! The program's reports of the fixtures are read here as the Python's
//! report tests read them, and their part that the check writes is the
//! golden test's (testdata/butted_taps_reports_golden.txtpb).

use pdk_rust_proto::ledare::Unchecked;
use signoff_fixtures::{cells, report, signoff};
use signoff_rust_proto::ledare::{ButtedTaps, butted_taps};

const PACKAGE: &str = "ledare/signoff/butted_taps";
const PDKS: [&str; 2] = ["gf180mcuD", "sky130A"];

/// gf180mcuD's answer, by LU.8, which the check holds both PDKs' cells to.
fn lu8() -> ButtedTaps {
    signoff(PACKAGE, "gf180mcuD")
        .butted_taps
        .as_option()
        .cloned()
        .expect("LU.8")
}

/// The ends that the check holds, by device and side: every device whose
/// source is on its body, MA and MB at the mirrored row's outer ends, whose
/// sources the rows unbutted share at the axis, and not MD.
const HELD: [(&str, &str); 6] = [
    ("MA", "left"),
    ("MB", "right"),
    ("MP", "left"),
    ("MP", "right"),
    ("MS", "left"),
    ("MS", "right"),
];

/// The ends of `fixture`, by device and side, sorted, with whether each is
/// butted.
fn ends(fixture: &str) -> (Vec<(String, &'static str)>, Vec<bool>) {
    let found = cells(PACKAGE, fixture).butted_ends().expect("the ends");
    let mut by: Vec<(String, &'static str)> =
        found.iter().map(|e| (e.device.clone(), e.side)).collect();
    by.sort();
    (by, found.iter().map(|e| e.butted).collect())
}

fn held() -> Vec<(String, &'static str)> {
    HELD.iter().map(|&(d, s)| (d.to_string(), s)).collect()
}

/// Each device at a row's outer end whose source is on its body, NMOS and
/// PMOS, turned up and down, a finding citing LU.8; MA's and MB's too,
/// whose drains stand at the mirrored row's outer ends, as the rows turn
/// them to share their sources at the axis, which butting them would turn
/// outwards; MD, its source off its body, none.
#[test]
fn an_unbutted_source_on_its_body_falls_short() {
    let rule = lu8();
    for pdk in PDKS {
        for way in ["up", "down"] {
            let fixture = format!("unbutted_{way}_{pdk}");
            let (found, butted) = ends(&fixture);
            assert_eq!(found, held(), "{fixture}");
            assert!(butted.iter().all(|b| !b), "{fixture}");
            let cells = cells(PACKAGE, &fixture);
            let findings = cells.butted_taps(&rule).expect("the findings");
            let items: Vec<&str> = findings.iter().map(|f| f.item.as_str()).collect();
            assert_eq!(items, ["MA", "MB", "MP", "MS"], "{fixture}");
            let ms = findings.iter().find(|f| f.item == "MS").expect("MS");
            assert_eq!(
                (ms.hazard.as_str(), &ms.source),
                ("butted_taps", &rule.source)
            );
            assert!(ms.guideline, "{fixture}");
            assert!(ms.context.contains("left and right ends"), "{}", ms.context);
            assert!(ms.context.contains("LU.8"), "{}", ms.context);
            assert_eq!(cells.butted_held().expect("held"), 4, "{fixture}");
        }
    }
}

/// The same rows butted, turned up and down: each end butted, the mirrored
/// row's sources turned to its outer ends; no finding.
#[test]
fn butted_rows_sources_are_held() {
    let rule = lu8();
    for pdk in PDKS {
        for way in ["up", "down"] {
            let fixture = format!("butted_{way}_{pdk}");
            let (found, butted) = ends(&fixture);
            assert_eq!(found, held(), "{fixture}");
            assert!(butted.iter().all(|b| *b), "{fixture}");
            let findings = cells(PACKAGE, &fixture)
                .butted_taps(&rule)
                .expect("the findings");
            assert_eq!(findings, Vec::new(), "{fixture}");
        }
    }
}

/// Two frames side by side whose rows overlap in y: the tall bridge `MD` in
/// the left frame does not chain the right frame's butted PMOS `MP` with its
/// dummied NMOS `MS` below, and the interior row ends (`MB` right, `MS` left)
/// are held rather than swallowed.
#[test]
fn frames_side_by_side_keep_their_rows_apart() {
    let rule = lu8();
    for pdk in PDKS {
        let fixture = format!("framed_{pdk}");
        let cells = cells(PACKAGE, &fixture);
        // Confirm the fixture actually triggers the old cross-frame chaining
        // geometry: MD's y span overlaps both MS below and MP above, and MS's
        // rightmost dummy extends past MP's rightmost channel.
        let fingers = cells.fingers().expect("the fingers");
        let y_span = |dev: &str| {
            let matching: Vec<_> = fingers.iter().filter(|f| f.device == dev).collect();
            assert!(!matching.is_empty(), "{fixture}: {dev}");
            (
                matching.iter().map(|f| f.channel.y0).min().unwrap(),
                matching.iter().map(|f| f.channel.y1).max().unwrap(),
            )
        };
        let (md_y0, md_y1) = y_span("MD");
        let (ms_y0, ms_y1) = y_span("MS");
        let (mp_y0, mp_y1) = y_span("MP");
        assert!(
            md_y0 < ms_y1 && ms_y0 < md_y1,
            "{fixture}: MD must overlap MS in y"
        );
        assert!(
            md_y0 < mp_y1 && mp_y0 < md_y1,
            "{fixture}: MD must overlap MP in y"
        );
        assert!(ms_y1 < mp_y0, "{fixture}: MS must sit strictly below MP");
        let mp_max_x = fingers
            .iter()
            .filter(|f| f.device == "MP")
            .map(|f| f.channel.x0)
            .max()
            .unwrap();
        let dummy_max_x = fingers
            .iter()
            .filter(|f| f.dummy)
            .map(|f| f.channel.x0)
            .max()
            .unwrap();
        assert!(
            dummy_max_x > mp_max_x,
            "{fixture}: MS's rightmost dummy ({dummy_max_x}) must extend past MP ({mp_max_x})"
        );
        let found = cells.butted_ends().expect("the ends");
        let mut summary: Vec<(&str, &str, bool)> = found
            .iter()
            .map(|e| (e.device.as_str(), e.side, e.butted))
            .collect();
        summary.sort();
        assert_eq!(
            summary,
            [
                ("MA", "left", false),
                ("MB", "right", false),
                ("MP", "left", true),
                ("MP", "right", true),
                ("MS", "left", false),
                ("MS", "right", false),
            ],
            "{fixture}"
        );
        let findings = cells.butted_taps(&rule).expect("the findings");
        let items: Vec<&str> = findings.iter().map(|f| f.item.as_str()).collect();
        assert_eq!(items, ["MA", "MB", "MS"], "{fixture}");
    }
}

/// A parent that places the rows' block holds none of its devices, which
/// the block's own sign-off holds.
#[test]
fn a_placed_blocks_devices_are_its_own() {
    let cells = cells(PACKAGE, "placed_gf180mcuD");
    assert_eq!(cells.butted_ends().expect("the ends"), Vec::new());
    assert_eq!(cells.butted_taps(&lu8()).expect("the findings"), Vec::new());
}

/// An answer that isn't the rule's finds nothing: the hazard unchecked, as
/// the report lists it without a finding.
#[test]
fn an_unchecked_answer_finds_nothing() {
    let unchecked = ButtedTaps {
        answer: Some(butted_taps::Answer::Unchecked(Box::new(Unchecked {
            reason: "a test's".to_string(),
            ..Default::default()
        }))),
        ..Default::default()
    };
    let cells = cells(PACKAGE, "unbutted_up_gf180mcuD");
    assert_eq!(
        cells.butted_taps(&unchecked).expect("the findings"),
        Vec::new()
    );
}

/// The check's run by each PDK's answer, in the program's report of the
/// unbutted rows: gf180mcuD answers it by LU.8, so it ran and found the
/// four devices; sky130A answers it unchecked, which the report lists
/// without a finding.
#[test]
fn it_runs_by_the_pdks_answer() {
    for pdk in PDKS {
        let found = report(PACKAGE, &format!("unbutted_up_{pdk}"));
        let answer = signoff(PACKAGE, pdk)
            .butted_taps
            .as_option()
            .cloned()
            .unwrap_or_default();
        let held = found
            .findings
            .iter()
            .filter(|f| f.hazard == "butted_taps")
            .count();
        if matches!(answer.answer, Some(butted_taps::Answer::Limits(_))) {
            assert!(found.checked.iter().any(|h| h == "butted_taps"), "{pdk}");
            assert_eq!(held, 4, "{pdk}");
        } else {
            assert_eq!(held, 0, "{pdk}");
            assert!(
                found.unchecked.iter().any(|u| u.hazard == "butted_taps"),
                "{pdk}"
            );
        }
    }
    // Each PDK's answer is as the report's test reads it.
    assert!(matches!(
        signoff(PACKAGE, "gf180mcuD")
            .butted_taps
            .as_option()
            .and_then(|b| b.answer.as_ref()),
        Some(butted_taps::Answer::Limits(_))
    ));
}

/// Narrow flared rows on gf180mcuD attribute outer butted taps to the live
/// devices (including left-only single-finger butt `ML`, NMOS/PMOS `220 nm`,
/// mirrored `355 nm` pair `MA | MB`, and dummy-bridged attribution across
/// `dummies = 2`), while leaving source-off-bulk `MD` unheld.
#[test]
fn narrow_flared_butted_taps_and_dummy_bridged_attribution() {
    let rule = lu8();
    let expected: Vec<(String, &'static str)> = [
        ("MA", "left"),
        ("MB", "right"),
        ("ML", "left"),
        ("MP", "left"),
        ("MP", "right"),
        ("MS", "left"),
        ("MS", "right"),
    ]
    .into_iter()
    .map(|(d, s)| (d.to_string(), s))
    .collect();

    // Unbutted narrow flared rows report every live outer bulk device.
    let (found_unbutted, butted_flags) = ends("flared_unbutted_up_gf180mcuD");
    assert_eq!(found_unbutted, expected);
    assert!(butted_flags.iter().all(|b| !b));
    let findings = cells(PACKAGE, "flared_unbutted_up_gf180mcuD")
        .butted_taps(&rule)
        .expect("the findings");
    let items: Vec<&str> = findings.iter().map(|f| f.item.as_str()).collect();
    assert_eq!(items, ["MA", "MB", "ML", "MP", "MS"]);

    // Butted narrow flared rows (turned up and down, and with `dummies = 2`
    // bridging the outer butted taps to the live devices) attribute every outer
    // butted tap to its live device with zero findings.
    for fixture in [
        "flared_butted_up_gf180mcuD",
        "flared_butted_down_gf180mcuD",
        "flared_butted_dummies_gf180mcuD",
    ] {
        let (found, flags) = ends(fixture);
        assert_eq!(found, expected, "{fixture}");
        assert!(flags.iter().all(|b| *b), "{fixture}: {flags:?}");
        let findings = cells(PACKAGE, fixture)
            .butted_taps(&rule)
            .expect("the findings");
        assert_eq!(findings, Vec::new(), "{fixture}");
    }

    // Confirm `flared_butted_dummies_gf180mcuD` actually has generated dummies
    // between the outer taps and the live fingers.
    let dummies = cells(PACKAGE, "flared_butted_dummies_gf180mcuD")
        .fingers()
        .expect("fingers")
        .iter()
        .filter(|f| f.dummy)
        .count();
    assert!(dummies >= 16, "expected generated dummies, got {dummies}");
}
