use buffa::MessageField;
use signoff_table_rust_proto::ledare::signoff::table::{
    Basis, CheckedBy, Item, LeftOut, Line, Part, ProcessTable, Rating, Resting, Sentence,
    SignoffTable, left_out, resting, sentence,
};

use super::*;
use crate::render;

fn sample_table() -> SignoffTable {
    SignoffTable {
        target: "//blocks/demo:demo_signoff_table".to_owned(),
        block: "//blocks/demo:demo".to_owned(),
        introduction: vec!["What sign-off checks for `demo`.".to_owned()],
        processes: vec![ProcessTable {
            pdk: "sky130A".to_owned(),
            parts: vec![
                Part {
                    basis: Basis::RULE.into(),
                    summary: "1 OK, 1 Not OK".to_owned(),
                    lines: vec![
                        Line {
                            key: "drc".to_owned(),
                            check: "DRC".to_owned(),
                            basis: Basis::RULE.into(),
                            rating: Rating::OK.into(),
                            result: "No violations. `density` left out: block check".to_owned(),
                            joined: true,
                            by: "KLayout `sky130A_mr.drc`".to_owned(),
                            sentences: vec![
                                Sentence {
                                    words: "No violations".to_owned(),
                                    of: Some(sentence::Of::Note(Box::default())),
                                    ..Sentence::default()
                                },
                                Sentence {
                                    words: "`density` left out: block check".to_owned(),
                                    of: Some(sentence::Of::LeftOut(Box::new(LeftOut {
                                        what: vec!["density".to_owned()],
                                        why: "block check".to_owned(),
                                        whose: left_out::Whose::PDK.into(),
                                        ..LeftOut::default()
                                    }))),
                                    ..Sentence::default()
                                },
                            ],
                            ..Line::default()
                        },
                        Line {
                            key: "em".to_owned(),
                            check: "Electromigration".to_owned(),
                            basis: Basis::RULE.into(),
                            rating: Rating::NOT_OK.into(),
                            resting: "against Ledare's rough estimate".to_owned(),
                            rests_on: vec![Resting {
                                words: "against Ledare's rough estimate".to_owned(),
                                kind: resting::Kind::AGAINST_ESTIMATE.into(),
                                ..Resting::default()
                            }],
                            against_estimate: true,
                            rests_on_figure: true,
                            result: "Worst 1.25 of its figure, `vdd: m2`".to_owned(),
                            joined: true,
                            by: "Current density check".to_owned(),
                            items: vec![Item {
                                item: "vdd: m2</script>".to_owned(),
                                held: true,
                                value: 1.25,
                                limit: 1.0,
                                ratio: 1.25,
                                unit: "mA per um".to_owned(),
                                over: true,
                                ..Item::default()
                            }],
                            ..Line::default()
                        },
                    ],
                    ..Part::default()
                },
                Part {
                    basis: Basis::GUIDELINE.into(),
                    summary: "2 OK".to_owned(),
                    lines: vec![
                        Line {
                            key: "DF.1b".to_owned(),
                            check: "Diff spacing".to_owned(),
                            basis: Basis::GUIDELINE.into(),
                            rating: Rating::OK.into(),
                            result: "No findings".to_owned(),
                            by: "Guideline deck `DF.1b`".to_owned(),
                            joined: true,
                            sentences: vec![Sentence {
                                words: "No findings".to_owned(),
                                of: Some(sentence::Of::Note(Box::default())),
                                ..Sentence::default()
                            }],
                            checked_by: MessageField::some(CheckedBy {
                                deck_guideline: "DF.1b".to_owned(),
                                ..CheckedBy::default()
                            }),
                            ..Line::default()
                        },
                        Line {
                            key: "PL.1a".to_owned(),
                            check: "Poly spacing".to_owned(),
                            basis: Basis::GUIDELINE.into(),
                            rating: Rating::OK.into(),
                            result: "No findings".to_owned(),
                            by: "Guideline deck `PL.1a`".to_owned(),
                            joined: true,
                            sentences: vec![Sentence {
                                words: "No findings".to_owned(),
                                of: Some(sentence::Of::Note(Box::default())),
                                ..Sentence::default()
                            }],
                            checked_by: MessageField::some(CheckedBy {
                                deck_guideline: "PL.1a".to_owned(),
                                ..CheckedBy::default()
                            }),
                            ..Line::default()
                        },
                    ],
                    ..Part::default()
                },
            ],
            ..ProcessTable::default()
        }],
        ..SignoffTable::default()
    }
}

#[test]
fn script_and_style_have_no_closing_tags() {
    assert!(!SCRIPT.to_ascii_lowercase().contains("</script"));
    assert!(!STYLE.to_ascii_lowercase().contains("</style"));
    assert!(
        !STYLE.contains(".lv-strip"),
        "signoff_view.css must not reach inside .lv-strip"
    );
}

#[test]
fn fragment_and_page_embed_chrome_full_static_fallback_json_and_alpine_once() {
    let table = sample_table();
    let opts = Options::default();
    let frag = render(&table, "sky130A", &opts, true).unwrap();
    assert!(frag.contains("class=\"ledare-view signoff-view\""));
    let host_open_end = frag.find('>').expect("opening host tag");
    assert!(
        !frag[..host_open_end].contains("tabindex="),
        "sign-off shadow host must not carry tabindex (would block Tab into shadow root): {}",
        &frag[..host_open_end]
    );
    assert!(frag.contains("<template shadowrootmode=\"open\"><style>"));
    assert!(frag.contains(view_common::html::CHROME_CSS));
    assert!(frag.contains("--lv-fold-duration"));
    assert!(frag.contains(".lv-strip"));
    assert!(frag.contains("data-probe-group=\"//blocks/demo:demo@sky130A\""));
    assert!(!frag.contains("Alpine has already been initialized"));

    // Static fallback holds Check, Result words, What checked it, Rating,
    // inline resting words (not hidden in a title attribute), unfolded deck
    // lines, closed legend with both Share bounds and Unchecked spec-held
    // clause, and closed left-out disclosure.
    let static_start = frag.find("<div class=\"static\">").unwrap();
    let static_end = frag.find("<template class=\"live\">").unwrap();
    let static_part = &frag[static_start..static_end];
    for expected in [
        "What checked it",
        "DRC",
        "KLayout <code>sky130A_mr.drc</code>",
        "Electromigration",
        "Current density check",
        "Rests on: against Ledare's rough estimate",
        "Diff spacing",
        "Guideline deck <code>DF.1b</code>",
        "Poly spacing",
        "Guideline deck <code>PL.1a</code>",
        "<details class=\"legend-panel inspector\">",
        "<span class=\"title\">Legend</span>",
        "for a least, figure against value",
        "spec-held guideline",
        "not the foundry's sign-off.",
        "<details class=\"left-out inspector\">",
        "Left out of checks that pass",
        "<div class=\"not-listed\"><h5>Not listed</h5>",
    ] {
        assert!(
            static_part.contains(expected),
            "static fallback missing {expected:?}"
        );
    }
    // "Not listed" belongs in the bottom drawer, not the top Legend panel.
    let legend_end = static_part.find("</details>").unwrap();
    assert!(
        !static_part[..legend_end].contains("Not listed"),
        "top Legend panel must not contain Not listed"
    );
    assert!(!static_part.contains("What sign-off checks for"));
    assert!(
        !static_part.contains("lv-strip"),
        "static fallback carries words alone, no strips"
    );
    assert!(
        !static_part.contains("data-legend=\"toggle\""),
        "static fallback uses closed <details> instead of a JS Legend button"
    );

    // Live template places the Legend toggle in the top bar right of the order
    // toggle, opens it in an animated `.lwrap` box, and omits `details.legend-panel`.
    let live_end = frag.find("<script type=\"application/json\">").unwrap();
    let live_part = &frag[static_end..live_end];
    for expected in [
        "class=\"seg legend-seg\"",
        "data-legend=\"toggle\"",
        "x-bind:aria-expanded=\"legendExpanded()\"",
        "x-on:click=\"toggleLegend()\"",
        "class=\"fwrap lwrap shut\"",
        "x-effect=\"slideLegend($el)\"",
        "x-if=\"legendOpen\"",
        "x-if=\"hasOwnTransients\"",
        "x-on:focusin=\"onFocusIn($event)\"",
        "class=\"legend-box inspector\"",
        "<details class=\"left-out inspector\">",
    ] {
        assert!(
            live_part.contains(expected),
            "live template missing {expected:?}"
        );
    }
    assert!(
        !live_part.contains("details class=\"legend-panel"),
        "live template must not render a top legend <details> panel row"
    );

    // Inline JSON escapes </script> cleanly and round-trips.
    let json_start = frag.find("<script type=\"application/json\">").unwrap()
        + "<script type=\"application/json\">".len();
    let json_end = frag[json_start..].find("</script>").unwrap() + json_start;
    let raw_json = &frag[json_start..json_end];
    assert!(!raw_json.contains("</script>"));
    let parsed: serde_json::Value = serde_json::from_str(raw_json).unwrap();
    assert_eq!(parsed["badge"], "demo \u{b7} sky130A");
    assert_eq!(parsed["has_estimates"], true);
    assert_eq!(parsed["has_own_transients"], false);
    assert_eq!(parsed["tabs"].as_array().unwrap().len(), 1);
    assert_eq!(parsed["parts"][1]["rows"].as_array().unwrap().len(), 1);
    assert_eq!(parsed["parts"][1]["rows"][0]["folded"], true);

    // Page embeds Alpine exactly once after the fragment.
    let full = render(&table, "sky130A", &opts, false).unwrap();
    assert!(full.starts_with("<!DOCTYPE html>"));
    assert!(full.contains("<title>demo on sky130A: sign-off</title>"));
    assert_eq!(
        full.matches("Alpine has already been initialized").count(),
        1
    );
}

#[test]
fn invalid_id_is_rejected() {
    let table = sample_table();
    let err = render(
        &table,
        "sky130A",
        &Options {
            id: Some("1bad".to_owned()),
            ..Options::default()
        },
        true,
    )
    .unwrap_err();
    assert!(err.contains("--id=1bad"), "{err}");
}
