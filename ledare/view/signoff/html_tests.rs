// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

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
        "pickedItem(entry.row).bound_words",
        "pickedItem(entry.row).places_first",
        "pickedItem(entry.row).places_variant_text",
        "f.places_variant_short",
        "m.places_variant_short",
        "data-toggle=\"places-all\"",
        "x-bind:aria-expanded=\"placesExpandedAttr()\"",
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
    assert!(
        parsed.get("has_own_transients").is_none(),
        "false page flags omitted from JSON"
    );
    for unread in ["block", "block_label", "pdk", "probe_group"] {
        assert!(
            parsed.get(unread).is_none(),
            "unread PageModel key {unread:?} must not be serialized"
        );
    }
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

#[test]
fn fragment_with_layout_embeds_hidden_fragment_and_layout_tab_markup() {
    let mut table = sample_table();
    // Add one placed item alongside the unplaced shortfall in `Electromigration`
    // so the page carries both `layout_groups` and `layout_unplaced`.
    table.processes[0].parts[0].lines[1].items.push(Item {
        item: "vss: m1".to_owned(),
        held: true,
        value: 0.5,
        limit: 1.0,
        ratio: 0.5,
        unit: "mA per um".to_owned(),
        over: false,
        places: vec![signoff_table_rust_proto::ledare::signoff::table::Place {
            nets: vec!["vss".to_owned()],
            layer: "m1".to_owned(),
            ..Default::default()
        }],
        ..Item::default()
    });
    let stub = "<div id=\"lv-1\" class=\"ledare-view layout-view\"></div>";
    let opts = Options {
        height: Some(540),
        layout: Some(stub.to_owned()),
        ..Options::default()
    };
    let frag = render(&table, "sky130A", &opts, true).unwrap();

    // Host carries fixed-height marker when --height is given, and keeps
    // signoff JSON BEFORE `.layout-embed` so outer JSON scanners find it first.
    assert!(frag.contains("data-fixed-height=\"1\""));
    let json_pos = frag.find("<script type=\"application/json\">").unwrap();
    let embed_pos = frag
        .find("<div class=\"layout-embed\" hidden>")
        .expect("hidden layout-embed present");
    let script_pos = frag.rfind("<script>(function(__ledareHost").unwrap();
    assert!(json_pos < embed_pos && embed_pos < script_pos);
    assert!(frag.contains(stub));
    assert!(!frag.contains("layout-filter"));

    // Static fallback stays Lines-only (never embeds the layout fragment).
    let static_end = frag.find("<template class=\"live\">").unwrap();
    assert!(!frag[..static_end].contains("layout-embed"));
    assert!(frag.contains("<span class=\"title\">The rest</span>"));
    assert!(!frag.contains("Within their figures"));
    assert!(frag.contains("x-text=\"layoutCountText\""));
    assert!(frag.contains("<span class=\"rate quiet\" x-text=\"grp.rating\"></span>"));

    // Inline JSON carries two tabs, has_layout = true, pointer-based `layout_groups`
    // (`count_text`, `shortfalls` and `within`), and pointer-based `layout_unplaced`
    // (no copied item fields).
    let json_start = json_pos + "<script type=\"application/json\">".len();
    let json_end = frag[json_start..].find("</script>").unwrap() + json_start;
    let parsed: serde_json::Value = serde_json::from_str(&frag[json_start..json_end]).unwrap();
    assert_eq!(parsed["has_layout"], true);
    assert_eq!(parsed["tabs"].as_array().unwrap().len(), 2);
    assert_eq!(parsed["tabs"][1]["id"], "layout");
    assert_eq!(parsed["tabs"][1]["label"], "On the layout");
    assert_eq!(parsed["layout_groups"]["count_text"], "1 item");
    assert!(
        parsed["layout_groups"].get("shortfalls").is_none(),
        "empty shortfalls vector omitted from JSON"
    );
    assert_eq!(
        parsed["layout_groups"]["within"].as_array().unwrap().len(),
        1
    );
    let grp = &parsed["layout_groups"]["within"][0];
    let p_idx = usize::try_from(grp["part_index"].as_u64().unwrap()).unwrap();
    let r_idx = usize::try_from(grp["row_index"].as_u64().unwrap()).unwrap();
    let i_idx = usize::try_from(grp["items"][0]["item_index"].as_u64().unwrap()).unwrap();
    assert!(grp["items"][0].get("focus").is_none());
    assert!(grp["items"][0].get("item").is_none());
    assert_eq!(
        parsed["parts"][p_idx]["rows"][r_idx]["check"],
        "Electromigration"
    );
    let item_json = &parsed["parts"][p_idx]["rows"][r_idx]["items"][i_idx];
    assert_eq!(item_json["item"], "vss: m1");
    assert!(
        item_json.get("places").is_none(),
        "ItemModel.places must not be serialized alongside places_first/places_rest"
    );
    assert!(
        parsed["layout_unplaced"].get("total").is_none(),
        "unread UnplacedSummaryModel.total must not be serialized"
    );
    assert_eq!(
        parsed["layout_unplaced"]["heading"],
        "No placed item falls short; 1 finding has no place in the data"
    );
    let u_p = usize::try_from(
        parsed["layout_unplaced"]["lines"][0]["part_index"]
            .as_u64()
            .unwrap(),
    )
    .unwrap();
    let u_r = usize::try_from(
        parsed["layout_unplaced"]["lines"][0]["row_index"]
            .as_u64()
            .unwrap(),
    )
    .unwrap();
    assert_eq!(
        parsed["parts"][u_p]["rows"][u_r]["check"],
        "Electromigration"
    );

    // Fixed-height marker also appears when `--height` is passed without `--layout`.
    let fixed_no_layout = render(
        &table,
        "sky130A",
        &Options {
            height: Some(540),
            ..Options::default()
        },
        true,
    )
    .unwrap();
    assert!(fixed_no_layout.contains("data-fixed-height=\"1\""));
}

#[test]
fn note_legend_is_emitted_in_rust_only_when_a_note_line_exists() {
    let without_note = render(&sample_table(), "sky130A", &Options::default(), true).unwrap();
    assert!(
        !without_note.contains("an ungraded observation"),
        "page without Rating::NOTE must emit no Note legend item"
    );
    assert!(
        !without_note.contains("hasNotes") && !without_note.contains("has_notes"),
        "page without Rating::NOTE must carry no hasNotes JS/JSON plumbing"
    );

    let mut with_note_table = sample_table();
    with_note_table.processes[0].parts[0].lines.push(Line {
        key: "fill_mirrored".to_owned(),
        check: "Fill mirrored across the middle".to_owned(),
        basis: Basis::RULE.into(),
        rating: Rating::NOTE.into(),
        result: "72 squares of the top cell's own fill mirrored across the middle".to_owned(),
        joined: true,
        by: "The layout's mirrored-fill count action".to_owned(),
        sentences: vec![Sentence {
            words: "72 squares of the top cell's own fill mirrored across the middle".to_owned(),
            of: Some(sentence::Of::Note(Box::default())),
            ..Sentence::default()
        }],
        ..Line::default()
    });
    let with_note = render(&with_note_table, "sky130A", &Options::default(), true).unwrap();
    let static_start = with_note.find("<div class=\"static\">").unwrap();
    let live_start = with_note.find("<template class=\"live\">").unwrap();
    let json_start = with_note
        .find("<script type=\"application/json\">")
        .unwrap();
    let static_part = &with_note[static_start..live_start];
    let live_part = &with_note[live_start..json_start];
    let needle = "<span class=\"rate quiet\">Note</span></dt><dd>an ungraded observation";
    assert!(
        static_part.contains(needle),
        "static fallback must contain Note legend item when a Note line is present"
    );
    assert!(
        live_part.contains(needle),
        "live template must contain Note legend item when a Note line is present"
    );
    assert!(
        !with_note.contains("hasNotes") && !with_note.contains("has_notes"),
        "Rust-rendered Note legend needs no hasNotes JS/JSON"
    );
}

#[test]
fn coupling_placement_note_line_renders_with_note_legend_and_quiet_badge() {
    let mut table = sample_table();
    table.processes[0].parts[0].lines.push(Line {
        family: signoff_table_rust_proto::ledare::signoff::table::Family::COUPLING_PLACEMENT.into(),
        key: "coupling_placement".to_owned(),
        check: "Coupling placement".to_owned(),
        basis: Basis::RULE.into(),
        rating: Rating::NOTE.into(),
        result: "Resistance-weighted coupling placement across 2 mirrored terminal pairs \
                 (diagnostic only; no pass/fail): worst internal 0 ohm; worst port 4.5 ohm"
            .to_owned(),
        joined: true,
        by: "The symmetry check's coupling-placement diagnostic".to_owned(),
        sentences: vec![Sentence {
            words: "Resistance-weighted coupling placement across 2 mirrored terminal pairs \
                    (diagnostic only; no pass/fail): worst internal 0 ohm; worst port 4.5 ohm"
                .to_owned(),
            of: Some(sentence::Of::Note(Box::default())),
            ..Sentence::default()
        }],
        items: vec![signoff_table_rust_proto::ledare::signoff::table::Item {
            item: "coupling placement of vdd to clk at M3.s".to_owned(),
            role: "coupling placement".to_owned(),
            quantity: "coupling placement".to_owned(),
            value: 4.5,
            unit: "ohm".to_owned(),
            detail: "0 ohm against its mirror image's, coupling placement of vdd to clk at M4.s, \
                     4.5 ohm (4.5 ohm apart; 6 fF; port)"
                .to_owned(),
            ..Default::default()
        }],
        ..Line::default()
    });
    let rendered = render(&table, "sky130A", &Options::default(), true).unwrap();
    assert!(rendered.contains("Coupling placement"));
    assert!(rendered.contains("worst port 4.5 ohm"));
    assert!(rendered.contains("<span class=\"rate quiet\">Note</span>"));
}

#[test]
fn unimplemented_entries_render_inside_closed_left_out_drawer_only() {
    use signoff_table_rust_proto::ledare::signoff::table::UnimplementedEntry;

    // Without unimplemented entries, static fallback emits no .unchecked-pdk block.
    let without = render(&sample_table(), "sky130A", &Options::default(), true).unwrap();
    let static_end = without.find("<template class=\"live\">").unwrap();
    assert!(
        !without[..static_end].contains("Unchecked by the PDK"),
        "static fallback must omit Unchecked by the PDK when empty"
    );

    let mut with_unimpl_table = sample_table();
    with_unimpl_table.processes[0].unimplemented = vec![UnimplementedEntry {
        key: "aging".to_owned(),
        check: "Aging".to_owned(),
        reason: "No `TDDB` or BTI model published".to_owned(),
        ..UnimplementedEntry::default()
    }];
    let frag = render(&with_unimpl_table, "sky130A", &Options::default(), true).unwrap();
    let static_start = frag.find("<div class=\"static\">").unwrap();
    let live_start = frag.find("<template class=\"live\">").unwrap();
    let json_start = frag.find("<script type=\"application/json\">").unwrap();
    let static_part = &frag[static_start..live_start];
    let live_part = &frag[live_start..json_start];

    // Static fallback places it inside `<details class="left-out inspector">`,
    // never inside `<table class="lines static-lines">`.
    let table_end = static_part.find("</table>").unwrap();
    assert!(
        !static_part[..table_end].contains("Aging"),
        "unimplemented entry must not appear in the findings table"
    );
    let left_out_start = static_part
        .find("<details class=\"left-out inspector\">")
        .unwrap();
    let left_out_part = &static_part[left_out_start..];
    assert!(
        left_out_part.contains("<div class=\"unchecked-pdk\"><h5>Unchecked by the PDK</h5>"),
        "{left_out_part}"
    );
    assert!(
        left_out_part
            .contains("<dt>Aging</dt><dd>No <code>TDDB</code> or BTI model published</dd>"),
        "{left_out_part}"
    );

    // Live template binds `unimplemented` inside `details.left-out.inspector`.
    assert!(
        live_part.contains("x-if=\"unimplemented.length &gt; 0\""),
        "{live_part}"
    );
    assert!(
        live_part.contains("x-for=\"u in unimplemented\""),
        "{live_part}"
    );

    // Inline JSON carries `unimplemented`.
    let raw_start = json_start + "<script type=\"application/json\">".len();
    let raw_end = frag[raw_start..].find("</script>").unwrap() + raw_start;
    let parsed: serde_json::Value = serde_json::from_str(&frag[raw_start..raw_end]).unwrap();
    assert_eq!(parsed["unimplemented"][0]["key"], "aging");
    assert_eq!(parsed["unimplemented"][0]["check"], "Aging");
}

#[test]
fn inherited_legend_emitted_only_when_inherited_sentence_present() {
    use signoff_table_rust_proto::ledare::signoff::table::Inherited;

    let without = render(&sample_table(), "sky130A", &Options::default(), true).unwrap();
    assert!(
        !without.contains("<dt>Inherited</dt>"),
        "page without inherited sentences must omit Inherited legend item"
    );

    let mut with_inh_table = sample_table();
    with_inh_table.processes[0].parts[1].lines.push(Line {
        key: "redundant_cuts".to_owned(),
        check: "Redundant cuts".to_owned(),
        basis: Basis::GUIDELINE.into(),
        rating: Rating::NOT_FOLLOWED.into(),
        result: "Inherits from `//blocks/inverter:inverter` (X1), as its own sign-off judges it: 2 findings".to_owned(),
        joined: true,
        by: "Redundant cuts".to_owned(),
        sentences: vec![Sentence {
            words: "Inherits from [`//blocks/inverter:inverter`](../inverter/inverter_signoff.md) (X1), as its own sign-off judges it: 2 findings".to_owned(),
            of: Some(sentence::Of::Inherited(Box::new(Inherited {
                target: "//blocks/inverter:inverter".to_owned(),
                instances: vec!["X1".to_owned()],
                count: 2,
                table: "../inverter/inverter_signoff.md".to_owned(),
                ..Inherited::default()
            }))),
            ..Sentence::default()
        }],
        ..Line::default()
    });

    let with_inh = render(&with_inh_table, "sky130A", &Options::default(), true).unwrap();
    let static_start = with_inh.find("<div class=\"static\">").unwrap();
    let live_start = with_inh.find("<template class=\"live\">").unwrap();
    let json_start = with_inh.find("<script type=\"application/json\">").unwrap();
    let static_part = &with_inh[static_start..live_start];
    let live_part = &with_inh[live_start..json_start];
    let needle = "<dt>Inherited</dt><dd>rests on the placed child's own sign-off; run the block's _signoff_tree test to sign off the whole hierarchy.</dd>";
    assert!(
        static_part.contains(needle),
        "static fallback must contain Inherited legend item when inherited sentence is present"
    );
    assert!(
        live_part.contains(needle),
        "live template must contain Inherited legend item when inherited sentence is present"
    );
    assert!(
        !with_inh.contains("hasInherited") && !with_inh.contains("has_inherited"),
        "Rust-rendered Inherited legend needs no hasInherited JS/JSON"
    );
}

#[test]
fn postlayout_subset_clause_renders_beside_rating_only_when_present() {
    use signoff_table_rust_proto::ledare::signoff::table::{Resting, resting};

    // Without POSTLAYOUT_SUBSET, HTML/CSS/JSON stay free of subset markup/CSS.
    let without = render(&sample_table(), "sky130A", &Options::default(), true).unwrap();
    assert!(
        !without.contains("rate-sub") && !without.contains("subset_clause"),
        "page without POSTLAYOUT_SUBSET must omit subset markup and CSS"
    );

    let mut with_subset = sample_table();
    with_subset.processes[0].parts[0].lines.push(Line {
        key: "spec".to_owned(),
        check: "Spec".to_owned(),
        basis: Basis::RULE.into(),
        rating: Rating::OK.into(),
        result: "Passed before and after layout on the conditions checked. In `ac`, post-layout ran 2 of 15 conditions."
            .to_owned(),
        joined: true,
        resting: "after layout, 2 of 15 conditions".to_owned(),
        rests_on: vec![Resting {
            kind: resting::Kind::POSTLAYOUT_SUBSET.into(),
            words: "after layout, 2 of 15 conditions".to_owned(),
            ..Resting::default()
        }],
        sentences: vec![Sentence {
            words: "Passed before and after layout on the conditions checked".to_owned(),
            of: Some(sentence::Of::Note(Box::default())),
            ..Sentence::default()
        }],
        ..Line::default()
    });
    let frag = render(&with_subset, "sky130A", &Options::default(), true).unwrap();
    let static_start = frag.find("<div class=\"static\">").unwrap();
    let live_start = frag.find("<template class=\"live\">").unwrap();
    let json_start = frag.find("<script type=\"application/json\">").unwrap();
    let style_part = &frag[..static_start];
    let static_part = &frag[static_start..live_start];
    let live_part = &frag[live_start..json_start];

    assert!(
        style_part.contains(".lines col.c-rate{width:140px}") && style_part.contains(".rate-sub{"),
        "subset CSS must be layered when has_subsets is true"
    );
    assert!(
        static_part.contains(
            "<span class=\"rate ok\">OK</span><span class=\"dim rate-sub\">after layout, 2 of 15 conditions</span>"
        ),
        "static fallback must show subset clause beside the rating: {static_part}"
    );
    assert!(
        live_part.contains("x-if=\"entry.row.subset_clause?.length &gt; 0\"")
            && live_part.contains("mountRich($el, entry.row.subset_clause)"),
        "live row must render subset_clause beside the rating: {live_part}"
    );
    assert!(
        !frag.contains("has_subsets"),
        "Rust-only has_subsets flag must not serialize"
    );
}
