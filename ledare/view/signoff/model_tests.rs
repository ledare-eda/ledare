// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

use buffa::MessageField;
use signoff_table_rust_proto::ledare::signoff::table::{
    Acceptance, AcceptedItem, Basis, Bound, CheckedBy, Item, LeftOut, Line, Part, ProcessTable,
    Purpose, Rating, Sentence, SignoffTable, Worst, left_out, sentence,
};

use super::*;

fn make_line(
    key: &str,
    check: &str,
    basis: Basis,
    rating: Rating,
    items: Vec<Item>,
    sentences: Vec<Sentence>,
) -> Line {
    Line {
        key: key.to_owned(),
        check: check.to_owned(),
        basis: basis.into(),
        rating: rating.into(),
        joined: true,
        items,
        sentences,
        ..Line::default()
    }
}

fn held_item(name: &str, ratio: f64, over: bool, least: bool) -> Item {
    Item {
        item: name.to_owned(),
        held: true,
        value: 1.0,
        limit: 2.0,
        ratio,
        unit: "um".to_owned(),
        least,
        over,
        ..Item::default()
    }
}

fn note_sentence(words: &str) -> Sentence {
    Sentence {
        words: words.to_owned(),
        of: Some(sentence::Of::Note(Box::default())),
        ..Sentence::default()
    }
}

fn left_out_sentence(words: &str, what: &[&str], why: &str, whose: left_out::Whose) -> Sentence {
    Sentence {
        words: words.to_owned(),
        of: Some(sentence::Of::LeftOut(Box::new(LeftOut {
            what: what.iter().map(|s| (*s).to_owned()).collect(),
            why: why.to_owned(),
            whose: whose.into(),
            ..LeftOut::default()
        }))),
        ..Sentence::default()
    }
}

fn deck_line(key: &str, check: &str, code: &str, rating: Rating) -> Line {
    let mut line = make_line(
        key,
        check,
        Basis::GUIDELINE,
        rating,
        vec![],
        vec![note_sentence("No findings")],
    );
    line.by = format!("Guideline deck `{code}`");
    line.result = "No findings".to_owned();
    line.checked_by = MessageField::some(CheckedBy {
        deck_guideline: code.to_owned(),
        purposes: vec![Purpose {
            words: "manufacturing yield".to_owned(),
            package_reading: false,
            ..Purpose::default()
        }],
        ..CheckedBy::default()
    });
    line
}

#[test]
fn attention_first_and_worst_use_single_share_direction_ignoring_worst_ratio() {
    // Line A: OK with held item ratio 0.90.
    let ok_close = make_line(
        "ok_close",
        "OK close",
        Basis::RULE,
        Rating::OK,
        vec![held_item("M1", 0.90, false, false)],
        vec![],
    );
    // Line B: OK with NO held items, only an unheld item with ratio 0.
    let ok_unheld = make_line(
        "ok_unheld",
        "OK unheld",
        Basis::RULE,
        Rating::OK,
        vec![Item {
            item: "peak".to_owned(),
            held: false,
            unchecked: "no figure".to_owned(),
            ..Item::default()
        }],
        vec![],
    );
    // Line C: OK with `least: true` — Worst.ratio is 1.25 (value/limit),
    // while Item.ratio is 0.80 (limit/value). Both Share and Worst columns and
    // attention-first must use Item.ratio (0.80), never Worst.ratio (1.25).
    let ok_least = make_line(
        "ok_least",
        "OK least",
        Basis::RULE,
        Rating::OK,
        vec![held_item("C1", 0.80, false, true)],
        vec![Sentence {
            words: "Worst 1.25 of at least 3 %, `C1`".to_owned(),
            of: Some(sentence::Of::Worst(Box::new(Worst {
                ratio_words: "1.25".to_owned(),
                ratio: 1.25,
                least: true,
                figure_words: "3 %".to_owned(),
                items: vec!["C1".to_owned()],
                ..Worst::default()
            }))),
            ..Sentence::default()
        }],
    );
    // Line D: OK tie with ok_least at 0.80 — must stay after ok_least (table order).
    let ok_tie = make_line(
        "ok_tie",
        "OK tie",
        Basis::RULE,
        Rating::OK,
        vec![held_item("R1", 0.80, false, false)],
        vec![],
    );
    // Line E: Not OK with finite ratio 1.5 (unaccepted).
    let not_ok_fin = make_line(
        "not_ok_fin",
        "Not OK finite",
        Basis::RULE,
        Rating::NOT_OK,
        vec![held_item("X1", 1.5, true, false)],
        vec![],
    );
    // Line F: Not OK with infinite ratio (value == 0 on a least figure) — must come first!
    let not_ok_inf = make_line(
        "not_ok_inf",
        "Not OK infinite",
        Basis::RULE,
        Rating::NOT_OK,
        vec![held_item("X0", f64::INFINITY, true, true)],
        vec![],
    );
    // Line G: Not OK with no held item — after Not OK lines with held items.
    let not_ok_none = make_line(
        "not_ok_none",
        "Not OK none",
        Basis::RULE,
        Rating::NOT_OK,
        vec![],
        vec![],
    );
    // Line H: Unchecked, Unsupported, Not followed — in rating precedence order.
    let unch = make_line(
        "unch",
        "Unchecked line",
        Basis::RULE,
        Rating::UNCHECKED,
        vec![],
        vec![],
    );
    let unsup = make_line(
        "unsup",
        "Unsupported line",
        Basis::RULE,
        Rating::UNSUPPORTED,
        vec![],
        vec![],
    );
    let notf = make_line(
        "notf",
        "Not followed line",
        Basis::RULE,
        Rating::NOT_FOLLOWED,
        vec![],
        vec![],
    );

    let table = SignoffTable {
        block: "//blocks/demo:demo".to_owned(),
        introduction: vec!["Intro sentence.".to_owned()],
        processes: vec![ProcessTable {
            pdk: "sky130A".to_owned(),
            parts: vec![Part {
                basis: Basis::RULE.into(),
                summary: "4 OK, 3 Not OK".to_owned(),
                lines: vec![
                    ok_unheld,
                    ok_least,
                    ok_tie,
                    ok_close,
                    unsup,
                    unch,
                    not_ok_none,
                    notf,
                    not_ok_fin,
                    not_ok_inf,
                ],
                ..Part::default()
            }],
            ..ProcessTable::default()
        }],
        ..SignoffTable::default()
    };

    let process = select_process(&table, "sky130A").unwrap();
    let model = build(&table, process, None).unwrap();
    assert_eq!(model.block, "demo");
    assert_eq!(model.badge, "demo \u{b7} sky130A");
    assert_eq!(model.tabs.len(), 1);
    assert_eq!(model.tabs[0].id, "lines");

    let part = &model.parts[0];
    let attn_names: Vec<&str> = part
        .attention_order
        .iter()
        .map(|&i| part.rows[i].check.as_str())
        .collect();
    assert_eq!(
        attn_names,
        vec![
            "Not OK infinite",
            "Not OK finite",
            "Not OK none",
            "Not followed line",
            "Unchecked line",
            "Unsupported line",
            "OK close",
            "OK least",
            "OK tie",
            "OK unheld",
        ]
    );

    // Both Share and Worst on `ok_least` use Item.ratio (0.80), never Worst.ratio (1.25).
    let least_row = part.rows.iter().find(|r| r.check == "OK least").unwrap();
    assert_eq!(least_row.held_to, "\u{2265} 3 %");
    let share = least_row.share.as_ref().unwrap();
    assert_eq!(share.max_share, Some(0.8));
    assert_eq!(share.max_share_text, "0.80");
    assert_eq!(share.items_text, "1 item");
    assert_eq!(share.over_text, "");
    let worst = least_row.worst.as_ref().unwrap();
    assert_eq!(worst.ratio_words, "0.80");
    assert_eq!(worst.first_item, "C1");

    // Unaccepted shortfall on a line with no accepted item omits "(not accepted)".
    let fin_row = part
        .rows
        .iter()
        .find(|r| r.check == "Not OK finite")
        .unwrap();
    assert_eq!(fin_row.share.as_ref().unwrap().over_text, "1 falls short");
    assert_eq!(fin_row.share.as_ref().unwrap().over_unaccepted_count, 1);

    // Infinite share is represented cleanly without non-finite JSON float.
    let inf_row = part
        .rows
        .iter()
        .find(|r| r.check == "Not OK infinite")
        .unwrap();
    let inf_share = inf_row.share.as_ref().unwrap();
    assert!(inf_share.infinite);
    assert_eq!(inf_share.max_share, None);
    assert_eq!(inf_share.max_share_text, "\u{221e}");
    assert_eq!(inf_row.worst.as_ref().unwrap().ratio_words, "\u{221e}");
}

#[test]
fn left_out_of_passing_checks_keeps_only_ok_lines_with_display_whose() {
    let ok_with_lo = make_line(
        "drc",
        "DRC",
        Basis::RULE,
        Rating::OK,
        vec![],
        vec![left_out_sentence(
            "`density` left out: block check",
            &["density"],
            "block check",
            left_out::Whose::REPORT,
        )],
    );
    let not_ok_with_lo = make_line(
        "voltages",
        "Voltages: junctions",
        Basis::RULE,
        Rating::NOT_OK,
        vec![],
        vec![left_out_sentence(
            "transients left out: no activity",
            &["transients"],
            "no activity",
            left_out::Whose::SPEC,
        )],
    );
    let ok_clean = make_line(
        "lvs",
        "LVS",
        Basis::RULE,
        Rating::OK,
        vec![],
        vec![note_sentence("Matches")],
    );

    let table = SignoffTable {
        block: "//blocks/demo:demo".to_owned(),
        processes: vec![ProcessTable {
            pdk: "sky130A".to_owned(),
            parts: vec![Part {
                basis: Basis::RULE.into(),
                lines: vec![ok_with_lo, not_ok_with_lo, ok_clean],
                ..Part::default()
            }],
            ..ProcessTable::default()
        }],
        ..SignoffTable::default()
    };

    let model = build(&table, &table.processes[0], None).unwrap();
    assert!(!model.has_estimates);
    assert_eq!(model.left_out_ok.len(), 1);
    assert_eq!(model.left_out_ok[0].check, "DRC");
    assert_eq!(model.left_out_ok[0].entries.len(), 1);
    assert_eq!(model.left_out_ok[0].entries[0].whose, "from check");
    assert_eq!(
        model.parts[0].rows[0].summary_plain,
        "density left out: block check"
    );
    // Non-held OK row with sole note keeps its note.
    assert_eq!(model.parts[0].rows[2].summary_plain, "Matches");
}

#[test]
fn non_held_words_cell_shows_first_sentence_regardless_of_kind_with_shortfall_prefix() {
    // DRC with Note first followed by LeftOut: shows the first sentence ("No violations").
    let drc = make_line(
        "drc",
        "DRC",
        Basis::RULE,
        Rating::OK,
        vec![],
        vec![
            note_sentence("No violations"),
            left_out_sentence(
                "density left out",
                &["density"],
                "die rule",
                left_out::Whose::PDK,
            ),
        ],
    );
    // Unchecked with LeftOut first (`joined: true`): shows its reason.
    let unchecked = make_line(
        "narrow_poly",
        "Narrow poly",
        Basis::RULE,
        Rating::UNCHECKED,
        vec![],
        vec![left_out_sentence(
            "Over the activity cycling, unchecked: holds DC states alone",
            &["cycling"],
            "holds DC states alone",
            left_out::Whose::REPORT,
        )],
    );
    // Redundant cuts with shortfall items + Note first: shortfall count comes
    // first, followed by the first sentence.
    let cuts = make_line(
        "redundant_cuts",
        "Redundant cuts",
        Basis::GUIDELINE,
        Rating::NOT_FOLLOWED,
        vec![Item {
            item: "inn: via1".to_owned(),
            held: false,
            over: true,
            accepted_by: "redundant_cuts".to_owned(),
            ..Item::default()
        }],
        vec![note_sentence("Every other connection holds two cuts")],
    );
    // Route end pads whose first sentence is an Acceptance: keeps shortfall
    // prefix AND shows `sentences[0].words`.
    let pads = make_line(
        "route_end_pads",
        "Route end pads",
        Basis::GUIDELINE,
        Rating::NOT_FOLLOWED,
        vec![Item {
            item: "pad1".to_owned(),
            held: false,
            over: true,
            accepted_by: "pad_blocker".to_owned(),
            ..Item::default()
        }],
        vec![Sentence {
            words: "1 on generated landing left without a pad".to_owned(),
            of: Some(sentence::Of::Acceptance(Box::new(Acceptance {
                statement: "pad_blocker".to_owned(),
                count: 1,
                ..Acceptance::default()
            }))),
            ..Sentence::default()
        }],
    );

    let table = SignoffTable {
        block: "//blocks/demo:demo".to_owned(),
        processes: vec![ProcessTable {
            pdk: "sky130A".to_owned(),
            parts: vec![Part {
                basis: Basis::RULE.into(),
                lines: vec![drc, unchecked, cuts, pads],
                ..Part::default()
            }],
            ..ProcessTable::default()
        }],
        ..SignoffTable::default()
    };

    let model = build(&table, &table.processes[0], None).unwrap();
    let rows = &model.parts[0].rows;
    assert_eq!(rows[0].summary_plain, "No violations");
    assert_eq!(
        rows[1].summary_plain,
        "Over the activity cycling, unchecked: holds DC states alone"
    );
    assert_eq!(rows[2].summary_over_text, "1 falls short (accepted)");
    assert_eq!(
        rows[2].summary_words.plain(),
        "Every other connection holds two cuts"
    );
    assert_eq!(
        rows[2].summary_plain,
        "1 falls short (accepted) \u{b7} Every other connection holds two cuts"
    );
    assert_eq!(rows[3].summary_over_text, "1 falls short (accepted)");
    assert_eq!(
        rows[3].summary_words.plain(),
        "1 on generated landing left without a pad"
    );
    assert_eq!(
        rows[3].summary_plain,
        "1 falls short (accepted) \u{b7} 1 on generated landing left without a pad"
    );
}

#[test]
fn folds_quiet_ok_guideline_deck_lines_and_sorts_fold_by_stated_rule() {
    let lead = make_line(
        "lead",
        "Lead OK",
        Basis::GUIDELINE,
        Rating::OK,
        vec![],
        vec![],
    );
    let d1 = deck_line("DF.1b", "Diff spacing", "DF.1b", Rating::OK);
    let d2_notf = deck_line("DF.2a", "Diff width", "DF.2a", Rating::NOT_FOLLOWED);
    let d3 = deck_line("PL.1a", "Poly spacing", "PL.1a", Rating::OK);
    let after_fold_ok = make_line(
        "g13_end_cap",
        "Relaxed gate end cap",
        Basis::GUIDELINE,
        Rating::OK,
        vec![],
        vec![note_sentence("No findings")],
    );
    let tail = make_line(
        "rows_poly",
        "Poly rows",
        Basis::GUIDELINE,
        Rating::OK,
        vec![held_item("R1", 0.5, false, false)],
        vec![],
    );

    let table = SignoffTable {
        block: "//blocks/demo:demo".to_owned(),
        processes: vec![ProcessTable {
            pdk: "gf180mcuD".to_owned(),
            parts: vec![Part {
                basis: Basis::GUIDELINE.into(),
                summary: "5 OK, 1 Not followed".to_owned(),
                lines: vec![lead, d1, d2_notf, d3, after_fold_ok, tail],
                ..Part::default()
            }],
            ..ProcessTable::default()
        }],
        ..SignoffTable::default()
    };

    let model = build(&table, &table.processes[0], None).unwrap();
    let part = &model.parts[0];
    assert_eq!(part.rows.len(), 5);
    let folded = &part.rows[1];
    assert!(folded.folded);
    assert_eq!(folded.rating, "2 OK");
    assert_eq!(folded.deck_lines.len(), 2);
    assert_eq!(folded.deck_lines[0].deck_guideline, "DF.1b");
    assert_eq!(folded.deck_lines[0].notes[0].plain(), "No findings");
    assert_eq!(folded.deck_lines[0].by.plain(), "Guideline deck DF.1b");

    // In attention order: Not followed, then OK with held item, then OK without
    // held items strictly in table order — placing the fold BEFORE "Relaxed gate end cap".
    let attn_checks: Vec<&str> = part
        .attention_order
        .iter()
        .map(|&i| part.rows[i].check.as_str())
        .collect();
    assert_eq!(
        attn_checks,
        vec![
            "Diff width",
            "Poly rows",
            "Lead OK",
            "The guideline deck's other outputs",
            "Relaxed gate end cap",
        ]
    );
}

#[test]
fn c1_acceptance_index_bounds_counted_acceptances_and_unheld_prose() {
    // 1. Voltages: gate and channel — known_violation via `Item.acceptance` index,
    //    `accepted_as`, `at_most`, and a non-over accepted item on the same line.
    let voltages = make_line(
        "voltages",
        "Voltages: gate and channel",
        Basis::RULE,
        Rating::NOT_OK,
        vec![
            Item {
                item: "M1: V_GB".to_owned(),
                quantity: "V_GB".to_owned(),
                held: true,
                value: 2.411,
                limit: 1.95,
                ratio: 2.411 / 1.95,
                unit: "V".to_owned(),
                over: true,
                state: "slewing".to_owned(),
                condition: "fs, 90 °C".to_owned(),
                time_s: Some(5e-10),
                accepted_by: "known_violation".to_owned(),
                accepted_as: "inn: overshoot".to_owned(),
                acceptance: Some(1),
                accepted: "input overshoot".to_owned(),
                at_most: Some(1.25),
                ..Item::default()
            },
            Item {
                item: "M1: V_GB".to_owned(),
                quantity: "V_GB".to_owned(),
                held: true,
                value: 1.75,
                limit: 1.95,
                ratio: 1.75 / 1.95,
                unit: "V".to_owned(),
                over: false,
                state: "idle".to_owned(),
                accepted_by: "known_violation".to_owned(),
                accepted_as: "inn: overshoot".to_owned(),
                acceptance: Some(1),
                accepted: "input overshoot".to_owned(),
                at_most: Some(1.25),
                ..Item::default()
            },
            Item {
                item: "M2: V_GS".to_owned(),
                quantity: "V_GS".to_owned(),
                held: true,
                value: 2.1,
                limit: 1.95,
                ratio: 2.1 / 1.95,
                unit: "V".to_owned(),
                over: true,
                ..Item::default()
            },
        ],
        vec![
            Sentence {
                words: "Worst 1.2 of 1.95 V, `M1: V_GB`".to_owned(),
                of: Some(sentence::Of::Worst(Box::new(Worst {
                    ratio_words: "1.2".to_owned(),
                    ratio: 2.411 / 1.95,
                    figure_words: "1.95 V".to_owned(),
                    items: vec!["M1: V_GB".to_owned()],
                    ..Worst::default()
                }))),
                ..Sentence::default()
            },
            Sentence {
                words: "Accepts `inn: overshoot` (at most 1.25): input overshoot".to_owned(),
                of: Some(sentence::Of::Acceptance(Box::new(Acceptance {
                    statement: "known_violation".to_owned(),
                    why: "input overshoot".to_owned(),
                    items: vec![AcceptedItem {
                        item: "inn: overshoot".to_owned(),
                        at_most: Some(1.25),
                        bound_words: "at most 1.25".to_owned(),
                        ..AcceptedItem::default()
                    }],
                    ..Acceptance::default()
                }))),
                ..Sentence::default()
            },
        ],
    );

    // 2. Voltages: transients — `transient_figure` has no acceptance sentence,
    //    `own_transients: true`, and a held dot past 1 (`over: false`) gets a caption.
    let mut transients = make_line(
        "voltages",
        "Voltages: transients",
        Basis::RULE,
        Rating::OK,
        vec![Item {
            item: "MN: V_GS".to_owned(),
            quantity: "V_GS".to_owned(),
            held: true,
            value: 2.1,
            limit: 1.95,
            ratio: 1.08,
            unit: "V".to_owned(),
            over: false,
            accepted_by: "transient_figure".to_owned(),
            accepted: "block's transient figure for 1.8 V core".to_owned(),
            ..Item::default()
        }],
        vec![],
    );
    transients.own_transients = true;

    // 3. Redundant cuts — unheld `over: true` items accepted by `redundant_cuts`,
    //    with `at_most` cut count and no raw snake_case tag leak.
    let cuts = make_line(
        "redundant_cuts",
        "Redundant cuts",
        Basis::GUIDELINE,
        Rating::NOT_FOLLOWED,
        vec![Item {
            item: "inn: via1".to_owned(),
            quantity: "redundant_cuts".to_owned(),
            role: "statement".to_owned(),
            held: false,
            over: true,
            detail: "2 single cuts".to_owned(),
            accepted_by: "redundant_cuts".to_owned(),
            acceptance: Some(0),
            accepted: "matched input capacitance".to_owned(),
            at_most: Some(2.0),
            ..Item::default()
        }],
        vec![Sentence {
            words: "Accepts `inn: via1` (2): matched input capacitance".to_owned(),
            of: Some(sentence::Of::Acceptance(Box::new(Acceptance {
                statement: "redundant_cuts".to_owned(),
                why: "matched input capacitance".to_owned(),
                items: vec![AcceptedItem {
                    item: "inn: via1".to_owned(),
                    at_most: Some(2.0),
                    cuts: 2,
                    ..AcceptedItem::default()
                }],
                ..Acceptance::default()
            }))),
            ..Sentence::default()
        }],
    );

    // 4. Route end pads — counted `pad_blocker` acceptance reads as its sentence.
    let end_pads = make_line(
        "DMF.5",
        "Route end pads",
        Basis::GUIDELINE,
        Rating::NOT_FOLLOWED,
        vec![
            Item {
                item: "DMF.5_Via1_Metal1".to_owned(),
                held: false,
                over: true,
                detail: "generated".to_owned(),
                accepted_by: "pad_blocker".to_owned(),
                acceptance: Some(0),
                accepted: "poly-to-diffusion spacing".to_owned(),
                ..Item::default()
            },
            Item {
                item: "DMF.5_Via1_Metal1".to_owned(),
                held: false,
                over: true,
                detail: "generated".to_owned(),
                accepted_by: "pad_blocker".to_owned(),
                acceptance: Some(0),
                accepted: "poly-to-diffusion spacing".to_owned(),
                ..Item::default()
            },
        ],
        vec![Sentence {
            words: "2 on generated landings left without a pad: poly-to-diffusion spacing"
                .to_owned(),
            of: Some(sentence::Of::Acceptance(Box::new(Acceptance {
                statement: "pad_blocker".to_owned(),
                why: "poly-to-diffusion spacing".to_owned(),
                count: 2,
                ..Acceptance::default()
            }))),
            ..Sentence::default()
        }],
    );

    // 5. Symmetry — `mirror comparison` + `mirror image` deduplicated; `Resistor` unheld prose.
    let mixed = make_line(
        "res",
        "Resistor currents",
        Basis::RULE,
        Rating::OK,
        vec![
            Item {
                item: "RZ".to_owned(),
                role: "state".to_owned(),
                held: true,
                value: 1.35e-15,
                limit: 0.5,
                ratio: 2.7e-15,
                unit: "mA per um".to_owned(),
                ..Item::default()
            },
            Item {
                item: "RZ".to_owned(),
                role: "peak".to_owned(),
                held: false,
                unchecked: "no figure holds them".to_owned(),
                ..Item::default()
            },
        ],
        vec![],
    );

    // 6. Voltages: junctions with `Worst.within` tolerance explanation.
    let junctions = make_line(
        "voltages",
        "Voltages: junctions",
        Basis::RULE,
        Rating::OK,
        vec![Item {
            item: "MP: forward V_DB".to_owned(),
            quantity: "forward V_DB".to_owned(),
            held: true,
            value: 0.1016,
            limit: 0.1,
            ratio: 1.016,
            unit: "V".to_owned(),
            over: false,
            ..Item::default()
        }],
        vec![Sentence {
            words: "Worst 1.0 of 0.1 V, `MP: forward V_DB`, which meets it within the tolerance of the analysis that gave it".to_owned(),
            of: Some(sentence::Of::Worst(Box::new(Worst {
                ratio_words: "1.0".to_owned(),
                ratio: 1.016,
                figure_words: "0.1 V".to_owned(),
                items: vec!["MP: forward V_DB".to_owned()],
                within: vec!["MP: forward V_DB".to_owned()],
                ..Worst::default()
            }))),
            ..Sentence::default()
        }],
    );

    let table = SignoffTable {
        block: "//blocks/demo:demo".to_owned(),
        processes: vec![ProcessTable {
            pdk: "sky130A".to_owned(),
            parts: vec![
                Part {
                    basis: Basis::RULE.into(),
                    lines: vec![voltages, transients, mixed, junctions],
                    ..Part::default()
                },
                Part {
                    basis: Basis::GUIDELINE.into(),
                    lines: vec![cuts, end_pads],
                    ..Part::default()
                },
            ],
            ..ProcessTable::default()
        }],
        ..SignoffTable::default()
    };

    let model = build(&table, &table.processes[0], None).unwrap();
    let v_row = &model.parts[0].rows[0];
    let v_share = v_row.share.as_ref().unwrap();
    assert_eq!(v_share.over_count, 2);
    assert_eq!(v_share.over_accepted_count, 1);
    assert_eq!(v_share.over_unaccepted_count, 1);
    assert_eq!(v_share.over_text, "2 fall short (1 accepted)");
    let m1_over = &v_row.items[0];
    assert!(m1_over.accepted_flag);
    assert_eq!(m1_over.accepted_label, "known violation");
    assert_eq!(m1_over.accepted_as, "inn: overshoot");
    assert_eq!(m1_over.accepted_reason.plain(), "input overshoot");
    assert_eq!(m1_over.quantity_label, "V_GB");
    assert_eq!(m1_over.role_label, "");
    assert_eq!(m1_over.where_text, "slewing \u{b7} fs, 90 °C \u{b7} 500 ps");

    assert!(model.has_own_transients);
    let tr_row = &model.parts[0].rows[1];
    assert_eq!(tr_row.items[0].accepted_label, "block's transient figure");
    assert_eq!(
        tr_row.items[0].accepted_reason.plain(),
        "block's transient figure for 1.8 V core"
    );
    let tr_share = tr_row.share.as_ref().unwrap();
    assert_eq!(tr_share.over_count, 0);
    assert_eq!(
        tr_share.past_one_text,
        "1 past 1 (block's transient figure)"
    );
    assert_eq!(tr_share.caption_text, "1 past 1 (block's transient figure)");
    assert_eq!(tr_share.caption_class, "dim");

    let res_row = &model.parts[0].rows[2];
    assert_eq!(res_row.share.as_ref().unwrap().items_text, "1 held of 2");
    assert_eq!(res_row.items_heading, "Items (2; 1 held)");
    assert_eq!(res_row.items[0].role_label, "DC state");
    assert_eq!(
        res_row.items[0].value_limit_text,
        "1.35e\u{2212}15 of 0.5 mA per \u{b5}m"
    );
    assert_eq!(res_row.items[1].role_label, "activity peak");
    assert_eq!(res_row.items[1].value_limit_text, "");
    assert_eq!(
        res_row.items[1].note_text.plain(),
        "unchecked: no figure holds them"
    );

    let j_row = &model.parts[0].rows[3];
    assert_eq!(j_row.notes.len(), 1);
    assert!(j_row.notes[0].plain().contains("within the tolerance"));
    let j_share = j_row.share.as_ref().unwrap();
    assert_eq!(j_share.over_count, 0);
    assert_eq!(j_share.past_one_text, "1 past 1 (within tolerance)");
    assert_eq!(j_share.caption_text, "1 past 1 (within tolerance)");
    assert_eq!(j_share.caption_class, "dim");

    let cuts_row = &model.parts[1].rows[0];
    assert!(!cuts_row.has_held_items);
    assert_eq!(cuts_row.summary_over_text, "1 falls short (accepted)");
    // Standalone statement items (not followed by "gap" items) stay findings;
    // `quantity_label` is suppressed when `quantity == accepted_by` (whole-field
    // equality) so the readout does not repeat the acceptance chip's label.
    assert_eq!(cuts_row.items[0].role_label, "statement");
    assert_eq!(cuts_row.items[0].quantity_label, "");
    assert_eq!(cuts_row.items[0].accepted_label, "stated single cuts");

    let pads_row = &model.parts[1].rows[1];
    assert_eq!(pads_row.summary_over_text, "2 fall short (all accepted)");
    assert!(pads_row.acceptances[0].counted);
    assert_eq!(
        pads_row.acceptances[0].words.plain(),
        "2 on generated landings left without a pad: poly-to-diffusion spacing"
    );
}

#[test]
fn worst_follows_table_over_first_while_attention_keeps_all_held_max_hand_built() {
    // Hand-built proto-line unit test covering the diverging worst rule, tie
    // preference (`over` ahead of `!over` at equal share), and `rests_on_figure`
    // alone. The composed `signoff_table` counterpart lives in
    // `composed_model_test.rs`.
    // 1. Diverging case: accepted-by-own-figure (`over: false`) item at 1.30
    //    beside a failing (`over: true`) item at 1.10. The Worst column, marked
    //    dot, and ShareSummary follow the markdown table (`signoff_table::worst`)
    //    and report 1.10 (`M_over`), while attention-first ordering keeps the
    //    largest share across ALL held items (1.30), ranking this line ahead of
    //    a sibling line whose failing item is 1.20.
    let mut mixed_over = make_line(
        "mixed_over",
        "Mixed over",
        Basis::RULE,
        Rating::NOT_OK,
        vec![
            Item {
                item: "M_over".to_owned(),
                held: true,
                value: 1.10,
                limit: 1.0,
                ratio: 1.10,
                unit: "V".to_owned(),
                over: true,
                ..Item::default()
            },
            Item {
                item: "M_higher_ok".to_owned(),
                held: true,
                value: 1.30,
                limit: 1.0,
                ratio: 1.30,
                unit: "V".to_owned(),
                over: false,
                accepted_by: "transient_figure".to_owned(),
                ..Item::default()
            },
        ],
        vec![],
    );
    mixed_over.against_estimate = true;
    mixed_over.rests_on_figure = true;
    mixed_over.own_transients = true;
    mixed_over.resting =
        "V_GB against Ledare's rough estimate; transients against the block's own figure"
            .to_owned();

    // 2. Sibling Not OK line with worst 1.20 (lower than `mixed_over`'s all-held
    //    max of 1.30, higher than `mixed_over`'s failing worst of 1.10).
    let sibling_over = make_line(
        "sibling_over",
        "Sibling over",
        Basis::RULE,
        Rating::NOT_OK,
        vec![Item {
            item: "S1".to_owned(),
            held: true,
            value: 1.20,
            limit: 1.0,
            ratio: 1.20,
            unit: "V".to_owned(),
            over: true,
            ..Item::default()
        }],
        vec![],
    );

    // 3. `rests_on_figure` alone (neither `against_estimate` nor `own_transients`)
    //    derives `estimate_title` from line flags alone without guessing; also
    //    verify `mirror comparison` and `mirror image` pass through display tables.
    let mut own_fig_only = make_line(
        "tie",
        "Tie check",
        Basis::RULE,
        Rating::NOT_OK,
        vec![
            Item {
                item: "A_not_over".to_owned(),
                role: "mirror comparison".to_owned(),
                quantity: "mirror image".to_owned(),
                held: true,
                value: 1.10,
                limit: 1.0,
                ratio: 1.10,
                unit: "V".to_owned(),
                over: false,
                ..Item::default()
            },
            Item {
                item: "B_over".to_owned(),
                held: true,
                value: 1.10,
                limit: 1.0,
                ratio: 1.10,
                unit: "V".to_owned(),
                over: true,
                ..Item::default()
            },
        ],
        vec![],
    );
    own_fig_only.rests_on_figure = true;
    own_fig_only.resting = "against the block's own figure".to_owned();

    let table = SignoffTable {
        block: "//blocks/demo:demo".to_owned(),
        processes: vec![ProcessTable {
            pdk: "sky130A".to_owned(),
            parts: vec![Part {
                basis: Basis::RULE.into(),
                lines: vec![sibling_over, mixed_over, own_fig_only],
                ..Part::default()
            }],
            ..ProcessTable::default()
        }],
        ..SignoffTable::default()
    };

    let model = build(&table, &table.processes[0], None).unwrap();
    let part = &model.parts[0];
    // Attention order uses all-held max: `Mixed over` (1.30) precedes `Sibling over` (1.20).
    let attn_checks: Vec<&str> = part
        .attention_order
        .iter()
        .map(|&i| part.rows[i].check.as_str())
        .collect();
    assert_eq!(attn_checks, vec!["Mixed over", "Sibling over", "Tie check"]);

    // On `Mixed over`, Worst column, marked `.w` dot, and ShareSummary all follow
    // the table's `over`-first rule and report `M_over` at 1.1 (NOT `M_higher_ok` at 1.3).
    let r0 = &part.rows[1];
    let s0 = r0.share.as_ref().unwrap();
    assert_eq!(s0.max_share, Some(1.10));
    assert_eq!(s0.max_share_text, "1.1");
    let w0 = r0.worst.as_ref().unwrap();
    assert_eq!(w0.ratio_words, "1.1");
    assert_eq!(w0.first_item, "M_over");
    let worst_dot = s0.strip.dots.iter().find(|d| d.worst).unwrap();
    assert_eq!(r0.items[worst_dot.id.unwrap()].item, "M_over");
    // Another item on the line is accepted (`M_higher_ok`), so the unaccepted shortfall
    // distinguishes "(not accepted)".
    assert_eq!(
        s0.caption_text,
        "1 falls short (not accepted) \u{b7} 1 past 1 (block's transient figure)"
    );
    assert_eq!(s0.caption_class, "bad");
    // `estimate_title` derives from line flags alone.
    assert!(
        r0.estimate_title.contains(
            "a figure that the PDK doesn't publish, which the PDK package's author chose"
        ),
        "{}",
        r0.estimate_title
    );
    assert!(
        r0.estimate_title
            .contains("the block's own figure for transients"),
        "{}",
        r0.estimate_title
    );

    let r2 = &part.rows[2];
    assert_eq!(
        r2.estimate_title,
        "against the block's own figure: a figure that the PDK doesn't publish"
    );
    let w2 = r2.worst.as_ref().unwrap();
    assert_eq!(w2.ratio_words, "1.1");
    assert_eq!(w2.first_item, "B_over");
    let worst_dot2 = r2
        .share
        .as_ref()
        .unwrap()
        .strip
        .dots
        .iter()
        .find(|d| d.worst)
        .unwrap();
    assert_eq!(r2.items[worst_dot2.id.unwrap()].item, "B_over");
    let mirror_it = r2.items.iter().find(|i| i.item == "A_not_over").unwrap();
    assert_eq!(mirror_it.role_label, "mirror comparison");
    assert_eq!(mirror_it.quantity_label, "mirror image");
}

#[test]
fn display_tables_pass_unknown_words_through_and_rich_text_handles_unmatched_backtick() {
    assert_eq!(display_statement("known_violation"), "known violation");
    assert_eq!(display_statement("future_tag"), "future_tag");
    assert_eq!(display_role("mirror comparison"), "mirror comparison");
    assert_eq!(display_role("future_role"), "future_role");
    // A matched group's rule, its intent word, reads as its label; any
    // other quantity as `display_statement` reads it.
    assert_eq!(display_quantity("end_dummies"), "end dummies");
    assert_eq!(display_quantity("no_mim_above"), "no MIM above");
    assert_eq!(
        display_quantity("equal_coupling_per_unit"),
        "equal coupling per unit"
    );
    assert_eq!(display_quantity("known_violation"), "known violation");
    assert_eq!(display_quantity("V_GS"), "V_GS");

    let rich = RichText::parse("No `nwell` on `unclosed");
    assert_eq!(rich.0.len(), 3);
    assert_eq!(rich.0[0].text, "No ");
    assert!(!rich.0[0].code);
    assert_eq!(rich.0[1].text, "nwell");
    assert!(rich.0[1].code);
    assert_eq!(rich.0[2].text, " on `unclosed");
    assert!(!rich.0[2].code);
}

#[test]
fn strip_descriptions_use_shared_domain_limit_stacking_order_and_beyond_for_infinity() {
    let acc_sentence = Sentence {
        words: "Accepts `A_over_acc` (at most 1.3): accepted".to_owned(),
        of: Some(sentence::Of::Acceptance(Box::new(Acceptance {
            statement: "known_violation".to_owned(),
            why: "accepted".to_owned(),
            items: vec![AcceptedItem {
                item: "A_over_acc".to_owned(),
                at_most: Some(1.3),
                bound_words: "at most 1.3".to_owned(),
                ..AcceptedItem::default()
            }],
            ..Acceptance::default()
        }))),
        ..Sentence::default()
    };

    let mixed_line = make_line(
        "mixed",
        "Mixed strip",
        Basis::RULE,
        Rating::NOT_OK,
        vec![
            held_item("ok_low", 0.25, false, false),
            held_item("ok_mid", 0.80, false, false),
            Item {
                item: "A_over_acc".to_owned(),
                held: true,
                value: 1.25,
                limit: 1.0,
                ratio: 1.25,
                unit: "V".to_owned(),
                over: true,
                accepted_by: "known_violation".to_owned(),
                acceptance: Some(0),
                accepted_item: Some(0),
                accepted: "accepted".to_owned(),
                at_most: Some(1.3),
                bound: Bound::RATIO.into(),
                bound_words: "at most 1.3".to_owned(),
                ..Item::default()
            },
            held_item("unacc_over", 1.15, true, false),
            held_item("worst_unacc", 1.80, true, false),
            Item {
                item: "unheld_peak".to_owned(),
                held: false,
                unchecked: "no figure".to_owned(),
                ..Item::default()
            },
        ],
        vec![acc_sentence],
    );

    let inf_line = make_line(
        "inf",
        "Infinite strip",
        Basis::RULE,
        Rating::NOT_OK,
        vec![
            held_item("ok_item", 0.50, false, true),
            held_item("zero_val", f64::INFINITY, true, true),
        ],
        vec![],
    );

    let no_held_line = make_line(
        "drc",
        "DRC",
        Basis::RULE,
        Rating::OK,
        vec![],
        vec![note_sentence("No violations")],
    );

    let table = SignoffTable {
        block: "//blocks/demo:demo".to_owned(),
        processes: vec![ProcessTable {
            pdk: "sky130A".to_owned(),
            parts: vec![Part {
                basis: Basis::RULE.into(),
                summary: "1 OK, 2 Not OK".to_owned(),
                lines: vec![mixed_line, inf_line, no_held_line],
                ..Part::default()
            }],
            ..ProcessTable::default()
        }],
        ..SignoffTable::default()
    };

    let process = select_process(&table, "sky130A").unwrap();
    let model = build(&table, process, None).unwrap();

    // Legend carries all six strip-mark descriptions on the shared [0, 1.5] scale.
    let legend_ids: Vec<&str> = model.legend_strips.iter().map(|s| s.id.as_str()).collect();
    assert_eq!(
        legend_ids,
        vec!["limit", "bound", "item", "worst", "failing", "beyond"]
    );
    for ls in &model.legend_strips {
        assert_eq!(ls.strip.mode, "scale");
        assert_eq!(ls.strip.domain, [0.0, 1.5]);
        assert_eq!(ls.strip.limits.high, Some(1.0));
        if ls.id == "bound" {
            assert_eq!(
                ls.strip.marks,
                vec![StripMark {
                    at: 1.35,
                    tip: None,
                }]
            );
        } else {
            assert!(ls.strip.marks.is_empty());
        }
        assert!(ls.strip.dots.iter().all(|d| d.id.is_none()));
    }

    // Row 0 (`Mixed strip`): 5 held dots (unheld item excluded), shared domain/limit,
    // 1 RATIO mark at 1.3 for `A_over_acc`, ordered:
    // non-shortfall first (0.25, 0.80), accepted shortfall (1.25, failing=false),
    // unaccepted shortfall (1.15, failing=true), worst last (1.80, failing=true, worst=true).
    let mixed = &model.parts[0].rows[0];
    let share = mixed.share.as_ref().unwrap();
    let strip = &share.strip;
    assert_eq!(strip.mode, "scale");
    assert_eq!(strip.domain, [0.0, 1.5]);
    assert_eq!(strip.limits.low, None);
    assert_eq!(strip.limits.high, Some(1.0));
    assert_eq!(
        strip.marks,
        vec![StripMark {
            at: 1.3,
            tip: Some("A_over_acc: at most 1.3".to_owned()),
        }]
    );
    assert!(
        strip
            .tip
            .as_deref()
            .unwrap()
            .contains("3 fall short (1 accepted)")
    );
    assert_eq!(strip.dots.len(), 5);

    let dot_names: Vec<&str> = strip
        .dots
        .iter()
        .map(|d| mixed.items[d.id.unwrap()].item.as_str())
        .collect();
    assert_eq!(
        dot_names,
        vec![
            "ok_low",
            "ok_mid",
            "A_over_acc",
            "unacc_over",
            "worst_unacc"
        ]
    );
    assert!(!strip.dots[0].failing && !strip.dots[0].worst);
    assert!(!strip.dots[1].failing && !strip.dots[1].worst);
    // Accepted shortfall: past 1, NOT failing.
    assert!(!strip.dots[2].failing && !strip.dots[2].worst);
    assert_eq!(strip.dots[2].value, Some(1.25));
    // Unaccepted shortfall: failing = true.
    assert!(strip.dots[3].failing && !strip.dots[3].worst);
    assert_eq!(strip.dots[3].value, Some(1.15));
    // Worst dot: last, worst = true, failing = true, value = 1.80 (widget draws beyond 1.5).
    assert!(strip.dots[4].failing && strip.dots[4].worst);
    assert_eq!(strip.dots[4].value, Some(1.80));
    assert_eq!(strip.dots[4].beyond, None);
    assert_eq!(strip.dots[4].tip.as_deref(), Some("worst_unacc \u{b7} 1.8"));

    // Per-item strips exist on held items alone, all with the same [0, 1.5] domain and limit 1.
    for it in &mixed.items {
        if it.held {
            let istrip = it.strip.as_ref().expect("held item has single-dot strip");
            assert_eq!(istrip.domain, [0.0, 1.5]);
            assert_eq!(istrip.limits.high, Some(1.0));
            assert_eq!(istrip.dots.len(), 1);
            assert_eq!(istrip.dots[0].id, None);
            if it.item == "A_over_acc" {
                assert_eq!(
                    istrip.marks,
                    vec![StripMark {
                        at: 1.3,
                        tip: Some("A_over_acc: at most 1.3".to_owned()),
                    }]
                );
            } else {
                assert!(istrip.marks.is_empty());
            }
        } else {
            assert!(it.strip.is_none(), "unheld item has no strip");
        }
    }

    // Row 1 (`Infinite strip`): infinite share encoded as `beyond: "high"`, `value: None`,
    // and serializes cleanly to valid JSON.
    let inf = &model.parts[0].rows[1];
    let inf_strip = &inf.share.as_ref().unwrap().strip;
    assert_eq!(inf_strip.domain, [0.0, 1.5]);
    assert_eq!(inf_strip.limits.high, Some(1.0));
    assert_eq!(inf_strip.dots.len(), 2);
    assert_eq!(inf_strip.dots[0].value, Some(0.5));
    assert_eq!(inf_strip.dots[0].beyond, None);
    assert_eq!(inf_strip.dots[1].value, None);
    assert_eq!(inf_strip.dots[1].beyond, Some("high"));
    assert!(inf_strip.dots[1].failing);
    assert!(inf_strip.dots[1].worst);
    assert_eq!(
        inf_strip.dots[1].tip.as_deref(),
        Some("zero_val \u{b7} \u{221e}")
    );
    // Serialized JSON has no non-finite float tokens.
    let serialized = serde_json::to_string(&model).expect("valid JSON");
    assert!(serialized.contains("\"beyond\":\"high\""));

    // Row 2 (`DRC`): no held items -> `share` is `None`.
    assert!(model.parts[0].rows[2].share.is_none());
}

#[test]
fn gaps_statement_headers_excluded_from_counts_and_whole_kept_exact() {
    const BIG: i64 = 1 << 53;
    // 1. Multi-statement Not OK gaps line: "the block" stands apart (2^53 vs 2^53+1),
    //    "X1" holds equal (600 nm), "X2" stands apart with i64::MIN vs 0 and empty detail.
    let gaps_apart = make_line(
        "gaps_alike",
        "Gaps held equal",
        Basis::RULE,
        Rating::NOT_OK,
        vec![
            Item {
                item: "the block".to_owned(),
                role: "statement".to_owned(),
                detail: "images".to_owned(),
                over: true,
                ..Item::default()
            },
            Item {
                item: "a to b".to_owned(),
                role: "gap".to_owned(),
                value: BIG as f64,
                whole: Some(BIG),
                unit: "nm".to_owned(),
                detail: "images".to_owned(),
                over: true,
                ..Item::default()
            },
            Item {
                item: "c to b".to_owned(),
                role: "gap".to_owned(),
                value: (BIG + 1) as f64,
                whole: Some(BIG + 1),
                unit: "nm".to_owned(),
                detail: "images".to_owned(),
                over: true,
                ..Item::default()
            },
            Item {
                item: "X1".to_owned(),
                role: "statement".to_owned(),
                detail: "images".to_owned(),
                over: false,
                ..Item::default()
            },
            Item {
                item: "a to b".to_owned(),
                role: "gap".to_owned(),
                value: 600.0,
                whole: Some(600),
                unit: "nm".to_owned(),
                detail: "images".to_owned(),
                over: false,
                ..Item::default()
            },
            Item {
                item: "c to b".to_owned(),
                role: "gap".to_owned(),
                value: 600.0,
                whole: Some(600),
                unit: "nm".to_owned(),
                detail: "images".to_owned(),
                over: false,
                ..Item::default()
            },
            Item {
                item: "X2".to_owned(),
                role: "statement".to_owned(),
                detail: String::new(),
                over: true,
                ..Item::default()
            },
            Item {
                item: "xa to b".to_owned(),
                role: "gap".to_owned(),
                value: i64::MIN as f64,
                whole: Some(i64::MIN),
                unit: "nm".to_owned(),
                detail: String::new(),
                over: true,
                ..Item::default()
            },
            Item {
                item: "xc to b".to_owned(),
                role: "gap".to_owned(),
                value: 0.0,
                whole: Some(0),
                unit: "nm".to_owned(),
                detail: String::new(),
                over: true,
                ..Item::default()
            },
        ],
        vec![note_sentence(
            "a to b 9.0072e+12 um and c to b 9.0072e+12 um stand apart: images",
        )],
    );

    // 2. OK gaps line: 1 statement + 2 equal gaps -> 2 items, 0 shortfalls.
    let gaps_ok = make_line(
        "gaps_alike_ok",
        "Gaps held equal OK",
        Basis::RULE,
        Rating::OK,
        vec![
            Item {
                item: "X1".to_owned(),
                role: "statement".to_owned(),
                detail: "symmetric".to_owned(),
                over: false,
                ..Item::default()
            },
            Item {
                item: "a to b".to_owned(),
                role: "gap".to_owned(),
                value: 400.0,
                whole: Some(400),
                unit: "nm".to_owned(),
                detail: "symmetric".to_owned(),
                over: false,
                ..Item::default()
            },
            Item {
                item: "c to d".to_owned(),
                role: "gap".to_owned(),
                value: 400.0,
                whole: Some(400),
                unit: "nm".to_owned(),
                detail: "symmetric".to_owned(),
                over: false,
                ..Item::default()
            },
        ],
        vec![note_sentence("X1's a to b and c to d, 0.4 um: symmetric")],
    );

    // 3. Degenerate 0-gap statement: not followed by any "gap", so kept as a finding.
    let gaps_empty_stmt = make_line(
        "gaps_empty",
        "Gaps empty statement",
        Basis::RULE,
        Rating::NOT_OK,
        vec![Item {
            item: "the block".to_owned(),
            role: "statement".to_owned(),
            detail: "no gaps recorded".to_owned(),
            over: true,
            ..Item::default()
        }],
        vec![note_sentence(" stand apart: no gaps recorded")],
    );

    let table = SignoffTable {
        block: "//blocks/demo:demo".to_owned(),
        processes: vec![ProcessTable {
            pdk: "sky130A".to_owned(),
            parts: vec![Part {
                basis: Basis::RULE.into(),
                lines: vec![gaps_apart, gaps_ok, gaps_empty_stmt],
                ..Part::default()
            }],
            ..ProcessTable::default()
        }],
        ..SignoffTable::default()
    };

    let model = build(&table, &table.processes[0], None).unwrap();
    let apart = &model.parts[0].rows[0];
    assert!(apart.share.is_none());
    // 6 gaps total (3 statement headers excluded), 4 gaps standing apart (not 6!).
    assert_eq!(apart.items.len(), 6);
    assert_eq!(apart.items_heading, "Items (6)");
    assert_eq!(apart.summary_over_count, 4);
    assert_eq!(apart.summary_over_text, "4 fall short");
    // Over gaps come first, preserving statement context and exact int64 `whole` values.
    assert_eq!(apart.items[0].item, "a to b");
    assert_eq!(apart.items[0].where_text, "the block");
    assert_eq!(apart.items[0].role_label, "gap");
    assert_eq!(apart.items[0].value_limit_text, "");
    assert_eq!(apart.items[0].whole_text, "9007199254740992 nm");
    assert_eq!(
        apart.items[0].note_plain,
        "9007199254740992 nm \u{2014} images"
    );
    assert_eq!(apart.items[1].item, "c to b");
    assert_eq!(apart.items[1].where_text, "the block");
    assert_eq!(apart.items[1].whole_text, "9007199254740993 nm");
    assert_eq!(
        apart.items[1].note_plain,
        "9007199254740993 nm \u{2014} images"
    );
    // Negative extreme int64 uses Unicode minus and omits dangling dash when detail is empty.
    assert_eq!(apart.items[2].item, "xa to b");
    assert_eq!(apart.items[2].where_text, "X2");
    assert_eq!(apart.items[2].whole_text, "\u{2212}9223372036854775808 nm");
    assert_eq!(apart.items[2].note_plain, "\u{2212}9223372036854775808 nm");
    // Equal X1 gaps sort after over gaps and carry "X1" context to distinguish from "the block".
    assert_eq!(apart.items[4].item, "a to b");
    assert_eq!(apart.items[4].where_text, "X1");
    assert!(!apart.items[4].over);
    assert_eq!(apart.items[4].whole_text, "600 nm");

    let ok_row = &model.parts[0].rows[1];
    assert_eq!(ok_row.items.len(), 2);
    assert_eq!(ok_row.items_heading, "Items (2)");
    assert_eq!(ok_row.summary_over_count, 0);
    assert_eq!(ok_row.summary_over_text, "");
    assert_eq!(ok_row.items[0].where_text, "X1");
    assert_eq!(ok_row.items[0].whole_text, "400 nm");

    let empty_row = &model.parts[0].rows[2];
    assert_eq!(empty_row.items.len(), 1);
    assert_eq!(empty_row.items[0].role_label, "statement");
    assert_eq!(empty_row.summary_over_count, 1);
    assert_eq!(empty_row.summary_over_text, "1 falls short");
}

#[test]
fn per_item_within_tolerance_quantity_dedup_and_plain_places() {
    use signoff_table_rust_proto::ledare::signoff::table::Box as BoxNm;

    // 1. Per-item `within tolerance`: only items explicitly named in `Worst.within`
    //    get captioned "(within tolerance)"; another `!over` item past 1 gets "1 past 1".
    let junctions = make_line(
        "voltages",
        "Voltages: junctions",
        Basis::RULE,
        Rating::OK,
        vec![
            Item {
                item: "MP: forward V_DB".to_owned(),
                quantity: "forward V_DB".to_owned(),
                held: true,
                value: 0.1016,
                limit: 0.1,
                ratio: 1.016,
                unit: "V".to_owned(),
                over: false,
                places: vec![Place {
                    devices: vec!["MP".to_owned()],
                    nets: vec!["y".to_owned()],
                    ..Place::default()
                }],
                ..Item::default()
            },
            Item {
                item: "MN: forward V_SB".to_owned(),
                quantity: "forward V_SB".to_owned(),
                held: true,
                value: 0.1004,
                limit: 0.1,
                ratio: 1.004,
                unit: "V".to_owned(),
                over: false,
                ..Item::default()
            },
        ],
        vec![Sentence {
            words: "Worst 1.0 of 0.1 V, `MP: forward V_DB`, which meets it within the tolerance of the analysis that gave it".to_owned(),
            of: Some(sentence::Of::Worst(Box::new(Worst {
                ratio_words: "1.0".to_owned(),
                ratio: 1.016,
                figure_words: "0.1 V".to_owned(),
                items: vec!["MP: forward V_DB".to_owned()],
                within: vec!["MP: forward V_DB".to_owned()],
                ..Worst::default()
            }))),
            ..Sentence::default()
        }],
    );

    // 2. Whole-field `quantity == item` suppressed (DRC rule), and `Place` formats
    //    box_nm, frame, layer, nets, drawing, role, and coordinates plainly.
    let drc_and_places = make_line(
        "drc",
        "DRC",
        Basis::RULE,
        Rating::NOT_OK,
        vec![
            Item {
                item: "M1.1".to_owned(),
                quantity: "M1.1".to_owned(),
                held: false,
                over: true,
                places: vec![
                    Place {
                        nets: vec!["a".to_owned()],
                        layer: "m1".to_owned(),
                        frame: "child_cell".to_owned(),
                        drawing: "X1".to_owned(),
                        box_nm: MessageField::some(BoxNm {
                            x0: -915,
                            y0: 950,
                            x1: -685,
                            y1: 1870,
                            ..BoxNm::default()
                        }),
                        ..Place::default()
                    },
                    Place {
                        role: "gate".to_owned(),
                        cell: "X2".to_owned(),
                        child: "//b:c".to_owned(),
                        x_um: Some(-0.25),
                        y_um: Some(3.5),
                        ..Place::default()
                    },
                ],
                ..Item::default()
            },
            Item {
                item: "M2: V_GS".to_owned(),
                quantity: "V_GS".to_owned(),
                held: false,
                over: true,
                ..Item::default()
            },
        ],
        vec![note_sentence("2 violations")],
    );

    let table = SignoffTable {
        block: "//blocks/demo:demo".to_owned(),
        processes: vec![ProcessTable {
            pdk: "gf180mcuD".to_owned(),
            parts: vec![Part {
                basis: Basis::RULE.into(),
                lines: vec![junctions, drc_and_places],
                ..Part::default()
            }],
            ..ProcessTable::default()
        }],
        ..SignoffTable::default()
    };

    let model = build(&table, &table.processes[0], None).unwrap();
    let j_row = &model.parts[0].rows[0];
    let j_share = j_row.share.as_ref().unwrap();
    assert_eq!(
        j_share.past_one_text,
        "1 past 1 (within tolerance) \u{b7} 1 past 1"
    );
    assert_eq!(j_row.items[0].places, vec!["device MP, net y"]);

    let d_row = &model.parts[0].rows[1];
    assert_eq!(d_row.summary_over_text, "2 fall short");
    assert_eq!(d_row.items[0].quantity_label, "");
    assert_eq!(
        d_row.items[0].places,
        vec![
            "net a, layer m1, frame child_cell, drawing X1, (\u{2212}915, 950) to (\u{2212}685, 1870) nm",
            "gate: cell X2 (//b:c), (\u{2212}0.25, 3.5) \u{b5}m",
        ]
    );
    assert_eq!(d_row.items[1].quantity_label, "V_GS");
}

#[test]
fn spec_held_acceptance_resistor_peak_crossing_and_accepted_item_notes() {
    use signoff_table_rust_proto::ledare::signoff::table::Group;

    // 1. Spec-held shortfall with structured Acceptance linked via `Item.acceptance`,
    //    `accepted_as`, `at_most`, and empty `bound_words`.
    let spec_held = make_line(
        "RESISTOR_SIZE",
        "Resistor size for accuracy",
        Basis::GUIDELINE,
        Rating::NOT_FOLLOWED,
        vec![Item {
            item: "ratio_spread: ratio_3sigma".to_owned(),
            state: "after layout".to_owned(),
            over: true,
            accepted_by: "known_violation".to_owned(),
            accepted_as: "spread: ratio_3sigma".to_owned(),
            accepted: "accepted spread after layout".to_owned(),
            at_most: Some(1.25),
            acceptance: Some(0),
            ..Item::default()
        }],
        vec![Sentence {
            words: "`ratio_spread: ratio_3sigma` falls short after layout, which its exceptions file accepts: accepted spread after layout".to_owned(),
            of: Some(sentence::Of::Acceptance(Box::new(Acceptance {
                statement: "known_violation".to_owned(),
                why: "accepted spread after layout".to_owned(),
                items: vec![AcceptedItem {
                    item: "spread: ratio_3sigma".to_owned(),
                    at_most: Some(1.25),
                    ..AcceptedItem::default()
                }],
                ..Acceptance::default()
            }))),
            ..Sentence::default()
        }],
    );

    // 2. Resistor peak is never over and carries both `unchecked` and `detail`.
    let res = make_line(
        "resistor_currents",
        "Resistor currents",
        Basis::RULE,
        Rating::OK,
        vec![
            Item {
                item: "RZ".to_owned(),
                role: "state".to_owned(),
                held: true,
                value: 1e-15,
                limit: 0.5,
                ratio: 2e-15,
                unit: "mA per um".to_owned(),
                detail: "1.05 µm wide".to_owned(),
                ..Item::default()
            },
            Item {
                item: "RZ".to_owned(),
                role: "peak".to_owned(),
                held: false,
                over: false,
                value: 0.02,
                unit: "mA per um".to_owned(),
                unchecked: "no figure holds peaks".to_owned(),
                detail: "1.05 µm wide".to_owned(),
                ..Item::default()
            },
        ],
        vec![],
    );

    // 3. Matching with `Group.inner` (not listed separately; notes carry it),
    //    `crossing` with value + unit `"%"`, and `no_matched_enclosures` acceptance
    //    with `cuts`, `devices`, and `path == item`.
    let mut matching = make_line(
        "matching",
        "Matching",
        Basis::RULE,
        Rating::NOT_OK,
        vec![Item {
            item: "X1/M1+M2: no_unrelated_conductors".to_owned(),
            role: "crossing".to_owned(),
            quantity: "no_unrelated_conductors".to_owned(),
            held: false,
            value: 27.68,
            unit: "%".to_owned(),
            over: false,
            accepted_by: "waiver".to_owned(),
            accepted_as: "X1/M1+M2".to_owned(),
            accepted: "clock wire".to_owned(),
            ..Item::default()
        }],
        vec![
            note_sentence("`X1/M1+M2` (end dummies) falls short as in X1's cell by itself"),
            Sentence {
                words: "Accepts no_matched_enclosures of X1 (4 cuts of 2 devices): tight pitch"
                    .to_owned(),
                of: Some(sentence::Of::Acceptance(Box::new(Acceptance {
                    statement: "no_matched_enclosures".to_owned(),
                    why: "tight pitch".to_owned(),
                    items: vec![AcceptedItem {
                        item: "X1".to_owned(),
                        cuts: 4,
                        path: "X1".to_owned(),
                        devices: vec!["M1".to_owned(), "M2".to_owned()],
                        ..AcceptedItem::default()
                    }],
                    ..Acceptance::default()
                }))),
                ..Sentence::default()
            },
            Sentence {
                words: "Accepts `inn: via1` (2, at `via.E.inn+1`): tight".to_owned(),
                of: Some(sentence::Of::Acceptance(Box::new(Acceptance {
                    statement: "redundant_cuts".to_owned(),
                    why: "tight".to_owned(),
                    items: vec![AcceptedItem {
                        item: "inn: via1".to_owned(),
                        cuts: 2,
                        at: vec!["via.E.inn+1".to_owned()],
                        ..AcceptedItem::default()
                    }],
                    ..Acceptance::default()
                }))),
                ..Sentence::default()
            },
        ],
    );
    matching.by = "The geometric intents of `X1/M1+M2` (precise)".to_owned();
    matching.checked_by = MessageField::some(CheckedBy {
        groups: vec![Group {
            name: "X1/M1+M2".to_owned(),
            level: "precise".to_owned(),
            inner: vec!["end_dummies".to_owned()],
            ..Group::default()
        }],
        ..CheckedBy::default()
    });

    let table = SignoffTable {
        block: "//blocks/demo:demo".to_owned(),
        processes: vec![ProcessTable {
            pdk: "gf180mcuD".to_owned(),
            parts: vec![
                Part {
                    basis: Basis::RULE.into(),
                    lines: vec![res, matching],
                    ..Part::default()
                },
                Part {
                    basis: Basis::GUIDELINE.into(),
                    lines: vec![spec_held],
                    ..Part::default()
                },
            ],
            ..ProcessTable::default()
        }],
        ..SignoffTable::default()
    };

    let model = build(&table, &table.processes[0], None).unwrap();
    let res_row = &model.parts[0].rows[0];
    assert_eq!(res_row.share.as_ref().unwrap().over_count, 0);
    let peak = &res_row.items[1];
    assert!(!peak.over);
    assert_eq!(
        peak.unchecked_text.plain(),
        "unchecked: no figure holds peaks"
    );
    assert_eq!(peak.detail.plain(), "1.05 µm wide");

    let match_row = &model.parts[0].rows[1];
    assert_eq!(match_row.items[0].note_plain, "27.68 %");
    assert!(
        match_row.checked_by.as_ref().unwrap().chips.is_empty(),
        "Line.by already names groups; Group.inner is carried in Notes"
    );
    assert_eq!(
        match_row.acceptances[0].items[0].note_text,
        " (4 cuts of 2 devices)"
    );
    assert_eq!(
        match_row.acceptances[1].items[0].note_text,
        " (2 cuts, at via.E.inn+1)"
    );

    let sh_row = &model.parts[1].rows[0];
    assert_eq!(sh_row.summary_over_count, 1);
    assert_eq!(sh_row.summary_over_text, "1 falls short (accepted)");
    assert_eq!(sh_row.acceptances.len(), 1);
    assert_eq!(sh_row.acceptances[0].items[0].item, "spread: ratio_3sigma");
    assert!(sh_row.items[0].accepted_flag);
    assert_eq!(sh_row.items[0].accepted_as, "spread: ratio_3sigma");
    assert_eq!(
        sh_row.items[0].accepted_reason.plain(),
        "accepted spread after layout"
    );
    assert_eq!(sh_row.items[0].where_text, "after layout");
}

#[test]
fn select_process_reports_missing_pdk() {
    let table = SignoffTable {
        block: "//blocks/demo:demo".to_owned(),
        processes: vec![ProcessTable {
            pdk: "sky130A".to_owned(),
            ..ProcessTable::default()
        }],
        ..SignoffTable::default()
    };
    let err = select_process(&table, "gf180mcuD").unwrap_err();
    assert!(err.contains("gf180mcuD"), "{err}");
    assert!(err.contains("sky130A"), "{err}");
}

#[test]
fn worst_plus_n_reads_worst_sentence_items_and_omits_when_absent_or_mismatched() {
    let items_two = || {
        vec![
            Item {
                item: "M1: V_GB".to_owned(),
                held: true,
                value: 2.0397,
                limit: 1.95,
                ratio: 1.046,
                unit: "V".to_owned(),
                over: true,
                ..Item::default()
            },
            Item {
                item: "M2: V_GD".to_owned(),
                held: true,
                value: 1.97,
                limit: 1.95,
                ratio: 1.01,
                unit: "V".to_owned(),
                over: true,
                ..Item::default()
            },
        ]
    };

    // 1. Worst sentence names 7 items at table worst "1.0" including `M1: V_GB`
    //    (even though exact shares differ): +6 with tip naming 5 others + "and 1 more".
    let with_worst = make_line(
        "with_worst",
        "With worst",
        Basis::RULE,
        Rating::NOT_OK,
        items_two(),
        vec![Sentence {
            words: "Worst 1.0 of 1.95 V, 7 items".to_owned(),
            of: Some(sentence::Of::Worst(Box::new(Worst {
                ratio_words: "1.0".to_owned(),
                ratio: 1.05,
                figure_words: "1.95 V".to_owned(),
                items: vec![
                    "M1: V_GB".to_owned(),
                    "M2: V_GD".to_owned(),
                    "M3: V_GD".to_owned(),
                    "M4: V_GD".to_owned(),
                    "M5: V_GD".to_owned(),
                    "M6: V_GD".to_owned(),
                    "M7: V_GD".to_owned(),
                ],
                ..Worst::default()
            }))),
            ..Sentence::default()
        }],
    );

    // 2. Worst sentence omits the shown item (`M1: V_GB`): no +N and empty tip.
    let mismatched = make_line(
        "mismatched",
        "Mismatched worst",
        Basis::RULE,
        Rating::NOT_OK,
        items_two(),
        vec![Sentence {
            words: "Worst 1.0 of 1.95 V, `M2: V_GD` and `M3: V_GD`".to_owned(),
            of: Some(sentence::Of::Worst(Box::new(Worst {
                ratio_words: "1.0".to_owned(),
                ratio: 1.01,
                figure_words: "1.95 V".to_owned(),
                items: vec!["M2: V_GD".to_owned(), "M3: V_GD".to_owned()],
                ..Worst::default()
            }))),
            ..Sentence::default()
        }],
    );

    // 3. No Worst sentence at all (even with two items at the exact same share):
    //    no +N and empty tip.
    let no_sentence = make_line(
        "no_sentence",
        "No worst sentence",
        Basis::RULE,
        Rating::NOT_OK,
        vec![
            Item {
                item: "A".to_owned(),
                held: true,
                value: 1.2,
                limit: 1.0,
                ratio: 1.2,
                unit: "V".to_owned(),
                over: true,
                ..Item::default()
            },
            Item {
                item: "B".to_owned(),
                held: true,
                value: 1.2,
                limit: 1.0,
                ratio: 1.2,
                unit: "V".to_owned(),
                over: true,
                ..Item::default()
            },
        ],
        vec![],
    );

    let table = SignoffTable {
        block: "//blocks/demo:demo".to_owned(),
        processes: vec![ProcessTable {
            pdk: "sky130A".to_owned(),
            parts: vec![Part {
                basis: Basis::RULE.into(),
                lines: vec![with_worst, mismatched, no_sentence],
                ..Part::default()
            }],
            ..ProcessTable::default()
        }],
        ..SignoffTable::default()
    };
    let model = build(&table, &table.processes[0], None).unwrap();
    let rows = &model.parts[0].rows;

    let w0 = rows[0].worst.as_ref().unwrap();
    assert_eq!(w0.ratio_words, "1.05");
    assert_eq!(w0.first_item, "M1: V_GB");
    assert_eq!(w0.more_count, 6);
    assert_eq!(w0.more_text, "+6");
    assert_eq!(
        w0.more_tip,
        "6 other items at table worst 1.0: M2: V_GD, M3: V_GD, M4: V_GD, M5: V_GD, M6: V_GD, and 1 more"
    );
    assert_eq!(w0.items.len(), 7);

    let w1 = rows[1].worst.as_ref().unwrap();
    assert_eq!(w1.ratio_words, "1.05");
    assert_eq!(w1.first_item, "M1: V_GB");
    assert_eq!(w1.more_count, 0);
    assert_eq!(w1.more_text, "");
    assert_eq!(w1.more_tip, "");
    assert_eq!(w1.items, vec!["M1: V_GB"]);

    let w2 = rows[2].worst.as_ref().unwrap();
    assert_eq!(w2.ratio_words, "1.2");
    assert_eq!(w2.first_item, "A");
    assert_eq!(w2.more_count, 0);
    assert_eq!(w2.more_text, "");
    assert_eq!(w2.more_tip, "");
    assert_eq!(w2.items, vec!["A"]);
}

#[test]
fn um_to_nm_scales_cleanly_without_float_noise() {
    assert_eq!(um_to_nm(0.29), 290.0);
    assert_eq!(um_to_nm(-8.64), -8640.0);
    assert_eq!(um_to_nm(15.485), 15485.0);
    assert_eq!(um_to_nm(-0.2075), -207.5);
    assert_eq!(um_to_nm(0.5525), 552.5);
    assert_eq!(um_to_nm(-0.0).to_bits(), 0.0_f64.to_bits());
}

#[test]
fn focus_from_places_maps_every_place_shape_and_drops_non_targets() {
    use signoff_table_rust_proto::ledare::signoff::table::Box as ProtoBox;

    // Empty / non-focusable places (drawing only, child only, single half-coord) -> None.
    assert_eq!(focus_from_places(&[]), None);
    assert_eq!(
        focus_from_places(&[Place {
            drawing: "first".to_owned(),
            child: "//blocks/child:child".to_owned(),
            x_um: Some(1.0),
            ..Place::default()
        }]),
        None
    );

    // Device + net + agreed net layer + top-cell point + top-frame box + framed box.
    // A framed place gives its box alone: its nets (`out`, and its own `vdd`) and its
    // layer are its cell's, not the top cell's. Standalone `cell: "X3"` IS a device.
    let spec = focus_from_places(&[
        Place {
            devices: vec!["M1".to_owned(), "X1/M3".to_owned()],
            cell: "X1".to_owned(),
            nets: vec!["vdd".to_owned()],
            layer: "m1".to_owned(),
            x_um: Some(0.29),
            y_um: Some(-0.2075),
            box_nm: MessageField::some(ProtoBox {
                x0: 100,
                y0: 200,
                x1: 300,
                y1: 400,
                ..ProtoBox::default()
            }),
            ..Place::default()
        },
        Place {
            nets: vec!["vdd".to_owned(), "out".to_owned()], // the subcell's own names
            layer: "m2".to_owned(),                         // no say in the top cell's nets' layer
            frame: "subcell".to_owned(),
            box_nm: MessageField::some(ProtoBox {
                x0: 10,
                y0: 20,
                x1: 30,
                y1: 40,
                ..ProtoBox::default()
            }),
            ..Place::default()
        },
        Place {
            frame: "subcell".to_owned(),
            box_nm: MessageField::some(ProtoBox {
                x0: 50,
                y0: 60,
                x1: 70,
                y1: 80,
                ..ProtoBox::default()
            }),
            ..Place::default()
        },
        Place {
            cell: "X3".to_owned(), // nothing else on this place -> added to devices
            ..Place::default()
        },
    ])
    .expect("focus spec present");

    assert_eq!(spec.devices, vec!["M1", "X1/M3", "X3"]);
    assert_eq!(spec.nets, vec!["vdd"]);
    assert_eq!(spec.layer.as_deref(), Some("m1"));
    assert_eq!(spec.points, vec![[290.0, -207.5]]);
    assert_eq!(spec.boxes, vec![[100, 200, 300, 400]]);
    assert_eq!(
        spec.cell_boxes,
        vec![CellBoxSpec {
            cell: "subcell".to_owned(),
            boxes: vec![[10, 20, 30, 40], [50, 60, 70, 80]],
        }]
    );
    assert!(spec.reveal);

    // A G13 finding's place: a net of its cell, a layer and a box in that cell's frame.
    // The net isn't sent: the top cell may give the name to another net.
    let g13_like = focus_from_places(&[Place {
        // No composer names a device in a framed place; were one to, it would
        // be its cell's too.
        devices: vec!["M1".to_owned()],
        nets: vec!["y".to_owned()],
        layer: "m1".to_owned(),
        frame: "inverter".to_owned(),
        box_nm: MessageField::some(ProtoBox {
            x0: 1,
            y0: 2,
            x1: 3,
            y1: 4,
            ..ProtoBox::default()
        }),
        ..Place::default()
    }])
    .expect("g13-like focus");
    assert!(g13_like.nets.is_empty());
    assert!(g13_like.devices.is_empty());
    assert_eq!(g13_like.layer, None);
    assert_eq!(
        g13_like.cell_boxes,
        vec![CellBoxSpec {
            cell: "inverter".to_owned(),
            boxes: vec![[1, 2, 3, 4]],
        }]
    );
    // And with no box, a framed place gives the layout view nothing — including
    // its `cell` (an instance in that frame), which `!framed` must suppress.
    assert!(
        focus_from_places(&[Place {
            cell: "X1".to_owned(),
            nets: vec!["y".to_owned()],
            layer: "m1".to_owned(),
            frame: "inverter".to_owned(),
            ..Place::default()
        }])
        .is_none()
    );

    // `cell` paired with net + layer + point (as on buffer EM) does NOT emit `cell` as a device.
    let em_like = focus_from_places(&[Place {
        nets: vec!["vdd".to_owned()],
        layer: "m1".to_owned(),
        cell: "X2".to_owned(),
        x_um: Some(1.5),
        y_um: Some(2.0),
        ..Place::default()
    }])
    .expect("em-like focus");
    assert!(em_like.devices.is_empty());
    assert_eq!(em_like.nets, vec!["vdd"]);
    assert_eq!(em_like.layer.as_deref(), Some("m1"));
    assert_eq!(em_like.points, vec![[1500.0, 2000.0]]);

    // Layer rules across multiple places:
    // 1. Conflicting net layers drop `layer`.
    let conflict = focus_from_places(&[
        Place {
            nets: vec!["a".to_owned()],
            layer: "m1".to_owned(),
            ..Place::default()
        },
        Place {
            nets: vec!["b".to_owned()],
            layer: "m2".to_owned(),
            ..Place::default()
        },
    ])
    .expect("conflict still focuses nets");
    assert_eq!(conflict.nets, vec!["a", "b"]);
    assert_eq!(conflict.layer, None);

    // 2. One net place with no layer + another place with a layer -> `layer: None`
    //    (the other place's layer must NOT filter the unlayered net).
    let unlayered_net = focus_from_places(&[
        Place {
            nets: vec!["a".to_owned()],
            ..Place::default()
        },
        Place {
            devices: vec!["M1".to_owned()],
            layer: "m1".to_owned(),
            ..Place::default()
        },
    ])
    .expect("net + device");
    assert_eq!(unlayered_net.nets, vec!["a"]);
    assert_eq!(unlayered_net.devices, vec!["M1"]);
    assert_eq!(unlayered_net.layer, None);

    // 3. One net place with layer + second net place with no layer -> `layer: None`.
    let partial_net_layer = focus_from_places(&[
        Place {
            nets: vec!["a".to_owned()],
            layer: "m1".to_owned(),
            ..Place::default()
        },
        Place {
            nets: vec!["b".to_owned()],
            ..Place::default()
        },
    ])
    .expect("two nets");
    assert_eq!(partial_net_layer.layer, None);

    // 4. Device-only place with a layer -> `layer: None` (no net places).
    let dev_only_layer = focus_from_places(&[Place {
        devices: vec!["M1".to_owned()],
        layer: "m1".to_owned(),
        ..Place::default()
    }])
    .expect("device only");
    assert_eq!(dev_only_layer.devices, vec!["M1"]);
    assert_eq!(dev_only_layer.layer, None);
}

#[test]
fn build_with_layout_emits_two_tabs_and_groups_over_findings_only() {
    let line = make_line(
        "voltages",
        "Voltages: gate and channel",
        Basis::RULE,
        Rating::NOT_OK,
        vec![
            Item {
                item: "M1: V_GS".to_owned(),
                held: true,
                value: 2.1,
                limit: 1.8,
                ratio: 2.1 / 1.8,
                unit: "V".to_owned(),
                over: true,
                places: vec![Place {
                    devices: vec!["M1".to_owned()],
                    ..Place::default()
                }],
                ..Item::default()
            },
            Item {
                item: "core: supply".to_owned(),
                held: true,
                value: 2.0,
                limit: 1.8,
                ratio: 2.0 / 1.8,
                unit: "V".to_owned(),
                over: true,
                ..Item::default()
            },
            Item {
                item: "M2: V_GS".to_owned(),
                held: true,
                value: 0.9,
                limit: 1.8,
                ratio: 0.5,
                unit: "V".to_owned(),
                over: false,
                places: vec![Place {
                    devices: vec!["M2".to_owned()],
                    ..Place::default()
                }],
                ..Item::default()
            },
        ],
        vec![],
    );
    let table = SignoffTable {
        block: "//blocks/demo:demo".to_owned(),
        processes: vec![ProcessTable {
            pdk: "sky130A".to_owned(),
            parts: vec![Part {
                basis: Basis::RULE.into(),
                lines: vec![line],
                ..Part::default()
            }],
            ..ProcessTable::default()
        }],
        ..SignoffTable::default()
    };

    // Without layout: 1 tab, no focus specs, no layout_groups or layout_unplaced.
    let no_layout = build(&table, &table.processes[0], None).unwrap();
    assert!(!no_layout.has_layout);
    assert_eq!(no_layout.tabs.len(), 1);
    assert!(no_layout.layout_groups.is_none());
    assert!(no_layout.layout_unplaced.is_none());
    assert!(
        no_layout.parts[0].rows[0]
            .items
            .iter()
            .all(|i| i.focus.is_none())
    );

    // With layout: 2 tabs, `layout_groups` holds pointer refs split into
    // `shortfalls` (`M1: V_GS`) and `within` (`M2: V_GS`) — so a line with both
    // appears in both sections — while unplaced shortfalls (`core: supply`) go
    // into `layout_unplaced` alone.
    let with_layout = build_with_layout(&table, &table.processes[0], None, true).unwrap();
    assert!(with_layout.has_layout);
    assert_eq!(with_layout.tabs.len(), 2);
    assert_eq!(with_layout.tabs[0].id, "lines");
    assert_eq!(with_layout.tabs[1].id, "layout");
    assert_eq!(with_layout.tabs[1].label, "On the layout");
    let lg = with_layout
        .layout_groups
        .as_ref()
        .expect("layout_groups present");
    assert_eq!(lg.shortfall_count(), 1);
    assert_eq!(lg.within_count(), 1);
    assert_eq!(lg.total_items(), 2);
    assert_eq!(lg.count_text, "2 items \u{b7} 1 falls short");
    assert_eq!(lg.shortfalls.len(), 1);
    let s_grp = &lg.shortfalls[0];
    let s_row = &with_layout.parts[s_grp.part_index].rows[s_grp.row_index];
    assert_eq!(s_row.check, "Voltages: gate and channel");
    assert_eq!(s_grp.over_count, 1);
    assert_eq!(s_grp.over_accepted_count, 0);
    assert_eq!(s_grp.over_unaccepted_count, 1);
    assert_eq!(s_grp.shortfall_text, "1 of 2 falls short");
    assert_eq!(s_grp.shortfall_class, "bad");
    assert_eq!(s_grp.items.len(), 1);
    let i0 = &s_row.items[s_grp.items[0].item_index];
    assert_eq!(i0.item, "M1: V_GS");
    assert!(i0.over);
    assert_eq!(i0.focus.as_ref().unwrap().devices, vec!["M1"]);

    assert_eq!(lg.within.len(), 1);
    let w_grp = &lg.within[0];
    let w_row = &with_layout.parts[w_grp.part_index].rows[w_grp.row_index];
    assert_eq!(w_row.check, "Voltages: gate and channel");
    assert_eq!(w_grp.over_count, 0);
    assert_eq!(w_grp.over_unaccepted_count, 0);
    assert_eq!(w_grp.shortfall_text, "");
    assert_eq!(w_grp.shortfall_class, "");
    assert_eq!(w_grp.items.len(), 1);
    let i1 = &w_row.items[w_grp.items[0].item_index];
    assert_eq!(i1.item, "M2: V_GS");
    assert!(!i1.over);
    assert_eq!(i1.focus.as_ref().unwrap().devices, vec!["M2"]);

    let unplaced = with_layout
        .layout_unplaced
        .as_ref()
        .expect("unplaced core: supply recorded in summary");
    assert_eq!(unplaced.total, 1);
    assert_eq!(unplaced.heading, "1 finding has no place in the data");
    assert_eq!(unplaced.lines.len(), 1);
    let u_row = &with_layout.parts[unplaced.lines[0].part_index].rows[unplaced.lines[0].row_index];
    assert_eq!(u_row.check, "Voltages: gate and channel");
    assert_eq!(unplaced.lines[0].count, 1);
}

#[test]
fn layout_groups_order_lines_in_attention_order_and_items_shortfalls_first() {
    let place_dev = |dev: &str| {
        vec![Place {
            devices: vec![dev.to_owned()],
            ..Place::default()
        }]
    };
    let held_item =
        |name: &str, ratio: f64, over: bool, accepted_by: &str, dev: Option<&str>| Item {
            item: name.to_owned(),
            held: true,
            value: ratio,
            limit: 1.0,
            ratio,
            unit: "V".to_owned(),
            over,
            accepted_by: accepted_by.to_owned(),
            places: dev.map(place_dev).unwrap_or_default(),
            ..Item::default()
        };
    let unheld_item = |name: &str, over: bool, accepted_by: &str, dev: Option<&str>| Item {
        item: name.to_owned(),
        held: false,
        over,
        accepted_by: accepted_by.to_owned(),
        places: dev.map(place_dev).unwrap_or_default(),
        ..Item::default()
    };

    // Rules part: table order is OK (low share), Not OK (unplaced only), OK (higher share),
    // Not OK (mixed placed items).
    let rule_ok_low = make_line(
        "rule_ok_low",
        "Rule OK low",
        Basis::RULE,
        Rating::OK,
        vec![held_item("R_LOW", 0.3, false, "", Some("M_RL"))],
        vec![],
    );
    let rule_unplaced_only = make_line(
        "rule_unplaced",
        "Rule unplaced",
        Basis::RULE,
        Rating::NOT_OK,
        vec![
            held_item("U1", 1.8, true, "", None),
            held_item("U2", 1.4, true, "", None),
        ],
        vec![],
    );
    let rule_ok_high = make_line(
        "rule_ok_high",
        "Rule OK high",
        Basis::RULE,
        Rating::OK,
        vec![held_item("R_HIGH", 0.9, false, "", Some("M_RH"))],
        vec![],
    );
    // Mixed within-line ordering test: intentionally out of order in data!
    // Data order:
    //  0: PASS_B (share 0.5)
    //  1: ACC_HIGH (over, accepted, share 1.9)
    //  2: UNACC_UNHELD_1 (over, unaccepted, no share)
    //  3: UNACC_LOW (over, unaccepted, share 1.1)
    //  4: PASS_UNHELD_1 (not over, no share)
    //  5: UNACC_INF (over, unaccepted, share inf)
    //  6: PASS_TIE_A (not over, share 0.5)
    //  7: ACC_UNHELD (over, accepted, no share)
    //  8: UNACC_UNHELD_2 (over, unaccepted, no share)
    //  9: PASS_UNHELD_2 (not over, no share)
    // 10: UNACC_HIGH (over, unaccepted, share 1.5)
    // 11: UNPLACED_OVER (over, no place)
    let rule_mixed = make_line(
        "rule_mixed",
        "Rule mixed",
        Basis::RULE,
        Rating::NOT_OK,
        vec![
            held_item("PASS_B", 0.5, false, "", Some("M0")),
            held_item("ACC_HIGH", 1.9, true, "known_violation", Some("M1")),
            unheld_item("UNACC_UNHELD_1", true, "", Some("M2")),
            held_item("UNACC_LOW", 1.1, true, "", Some("M3")),
            unheld_item("PASS_UNHELD_1", false, "", Some("M4")),
            held_item("UNACC_INF", f64::INFINITY, true, "", Some("M5")),
            held_item("PASS_TIE_A", 0.5, false, "", Some("M6")),
            unheld_item("ACC_UNHELD", true, "waiver", Some("M7")),
            unheld_item("UNACC_UNHELD_2", true, "", Some("M8")),
            unheld_item("PASS_UNHELD_2", false, "", Some("M9")),
            held_item("UNACC_HIGH", 1.5, true, "", Some("M10")),
            held_item("UNPLACED_OVER", 1.6, true, "", None),
        ],
        vec![],
    );

    // Guidelines part: Not followed (accepted shortfall only -> warn class) and OK.
    let guide_ok = make_line(
        "guide_ok",
        "Guide OK",
        Basis::GUIDELINE,
        Rating::OK,
        vec![held_item("G_OK", 0.4, false, "", Some("MG0"))],
        vec![],
    );
    let guide_notf = make_line(
        "guide_notf",
        "Guide accepted",
        Basis::GUIDELINE,
        Rating::NOT_FOLLOWED,
        vec![
            held_item("G_ACC", 1.3, true, "known_violation", Some("MG1")),
            held_item("G_PASS", 0.6, false, "", Some("MG2")),
        ],
        vec![],
    );

    // Put Guideline part BEFORE Rule part in input to verify Rules still lead!
    let table = SignoffTable {
        block: "//blocks/demo:demo".to_owned(),
        processes: vec![ProcessTable {
            pdk: "sky130A".to_owned(),
            parts: vec![
                Part {
                    basis: Basis::GUIDELINE.into(),
                    lines: vec![guide_ok, guide_notf],
                    ..Part::default()
                },
                Part {
                    basis: Basis::RULE.into(),
                    lines: vec![rule_ok_low, rule_unplaced_only, rule_ok_high, rule_mixed],
                    ..Part::default()
                },
            ],
            ..ProcessTable::default()
        }],
        ..SignoffTable::default()
    };

    let model = build_with_layout(&table, &table.processes[0], None, true).unwrap();
    let lg = model.layout_groups.as_ref().expect("layout_groups present");
    assert_eq!(lg.shortfall_count(), 8);
    assert_eq!(lg.within_count(), 8);
    assert_eq!(lg.total_items(), 16);
    assert_eq!(lg.count_text, "16 items \u{b7} 8 fall short (3 accepted)");

    // Shortfalls section: Rules before Guidelines, attention order, only lines
    // with placed shortfalls (`Rule unplaced` and OK lines omitted).
    let shortfall_checks: Vec<&str> = lg
        .shortfalls
        .iter()
        .map(|g| model.parts[g.part_index].rows[g.row_index].check.as_str())
        .collect();
    assert_eq!(shortfall_checks, vec!["Rule mixed", "Guide accepted"]);

    // "The rest" section: Rules before Guidelines, attention order; lines
    // with both shortfalls and passing items (`Rule mixed`, `Guide accepted`)
    // appear in both sections.
    let within_checks: Vec<&str> = lg
        .within
        .iter()
        .map(|g| model.parts[g.part_index].rows[g.row_index].check.as_str())
        .collect();
    assert_eq!(
        within_checks,
        vec![
            "Rule mixed",
            "Rule OK high",
            "Rule OK low",
            "Guide accepted",
            "Guide OK",
        ]
    );

    // Within `Rule mixed` shortfalls: unaccepted shortfalls (inf, 1.5, 1.1,
    // unheld 1, unheld 2), then accepted shortfalls (1.9, unheld); header
    // counts 7 shortfalls (2 accepted) out of all 11 placed items on the line.
    let mixed_short = &lg.shortfalls[0];
    let mixed_row = &model.parts[mixed_short.part_index].rows[mixed_short.row_index];
    assert_eq!(mixed_short.over_count, 7);
    assert_eq!(mixed_short.over_accepted_count, 2);
    assert_eq!(mixed_short.over_unaccepted_count, 5);
    assert_eq!(
        mixed_short.shortfall_text,
        "7 of 11 fall short (2 accepted)"
    );
    assert_eq!(mixed_short.shortfall_class, "bad");
    let short_names: Vec<&str> = mixed_short
        .items
        .iter()
        .map(|r| mixed_row.items[r.item_index].item.as_str())
        .collect();
    assert_eq!(
        short_names,
        vec![
            "UNACC_INF",
            "UNACC_HIGH",
            "UNACC_LOW",
            "UNACC_UNHELD_1",
            "UNACC_UNHELD_2",
            "ACC_HIGH",
            "ACC_UNHELD",
        ]
    );

    // Within `Rule mixed` passing group: non-shortfalls (0.5 tie in data order:
    // PASS_B before PASS_TIE_A; then unheld 1, unheld 2 in data order), with
    // empty shortfall header metadata.
    let mixed_within = &lg.within[0];
    assert_eq!(mixed_within.over_count, 0);
    assert_eq!(mixed_within.over_accepted_count, 0);
    assert_eq!(mixed_within.over_unaccepted_count, 0);
    assert_eq!(mixed_within.shortfall_text, "");
    assert_eq!(mixed_within.shortfall_class, "");
    let within_names: Vec<&str> = mixed_within
        .items
        .iter()
        .map(|r| mixed_row.items[r.item_index].item.as_str())
        .collect();
    assert_eq!(
        within_names,
        vec!["PASS_B", "PASS_TIE_A", "PASS_UNHELD_1", "PASS_UNHELD_2"]
    );

    // Accepted-only shortfall group gets `"warn"` class and counts against all
    // placed items on its line; its within group gets empty shortfall text.
    let g_acc_short = &lg.shortfalls[1];
    assert_eq!(g_acc_short.over_accepted_count, 1);
    assert_eq!(g_acc_short.shortfall_text, "1 of 2 falls short (accepted)");
    assert_eq!(g_acc_short.shortfall_class, "warn");
    assert_eq!(g_acc_short.items.len(), 1);
    let g_acc_within = &lg.within[3];
    assert_eq!(g_acc_within.shortfall_text, "");
    assert_eq!(g_acc_within.shortfall_class, "");
    assert_eq!(g_acc_within.items.len(), 1);
    let r_ok = &lg.within[1];
    assert_eq!(r_ok.shortfall_text, "");
    assert_eq!(r_ok.shortfall_class, "");

    // Unplaced findings summary: 3 total across Rule mixed (inf > 1.8) and Rule unplaced,
    // ordered in attention order.
    let unplaced = model.layout_unplaced.as_ref().expect("unplaced summary");
    assert_eq!(unplaced.total, 3);
    assert_eq!(unplaced.heading, "3 findings have no place in the data");
    let unplaced_pairs: Vec<(&str, usize)> = unplaced
        .lines
        .iter()
        .map(|l| {
            (
                model.parts[l.part_index].rows[l.row_index].check.as_str(),
                l.count,
            )
        })
        .collect();
    assert_eq!(
        unplaced_pairs,
        vec![("Rule mixed", 1), ("Rule unplaced", 2)]
    );
}

#[test]
fn layout_groups_disambiguate_same_name_entries_with_layer_and_place_tags() {
    use signoff_table_rust_proto::ledare::signoff::table::Box as ProtoBox;

    let box_place = |net: &str, layer: &str, x0: i64, y0: i64, x1: i64, y1: i64| {
        vec![Place {
            nets: vec![net.to_owned()],
            layer: layer.to_owned(),
            box_nm: MessageField::some(ProtoBox {
                x0,
                y0,
                x1,
                y1,
                ..ProtoBox::default()
            }),
            ..Place::default()
        }]
    };
    let line = make_line(
        "g13",
        "Relaxed metal line width",
        Basis::GUIDELINE,
        Rating::NOT_FOLLOWED,
        vec![
            // 1. Same name `a`, distinct `quantity` (`m1` vs `m2`) -> already distinct via `quantity_label`.
            Item {
                item: "a".to_owned(),
                quantity: "m1".to_owned(),
                held: true,
                value: 1.1,
                limit: 1.0,
                ratio: 1.1,
                over: true,
                places: box_place("a", "m1", 0, 0, 100, 100),
                ..Item::default()
            },
            Item {
                item: "a".to_owned(),
                quantity: "m2".to_owned(),
                held: true,
                value: 1.1,
                limit: 1.0,
                ratio: 1.1,
                over: true,
                places: box_place("a", "m2", 0, 0, 100, 100),
                ..Item::default()
            },
            // 2. Same name `a`, same `quantity` `m3`, differing ONLY by box -> `place_tag` set.
            Item {
                item: "a".to_owned(),
                quantity: "m3".to_owned(),
                held: true,
                value: 1.1,
                limit: 1.0,
                ratio: 1.1,
                over: true,
                places: box_place("a", "m3", 10, 20, 30, 40),
                ..Item::default()
            },
            Item {
                item: "a".to_owned(),
                quantity: "m3".to_owned(),
                held: true,
                value: 1.1,
                limit: 1.0,
                ratio: 1.1,
                over: true,
                places: box_place("a", "m3", 50, 60, 70, 80),
                ..Item::default()
            },
            // 3. Same name `b`, EMPTY `quantity`, differing by `Place.layer` -> `layer_tag` set, no `place_tag`.
            Item {
                item: "b".to_owned(),
                held: true,
                value: 1.1,
                limit: 1.0,
                ratio: 1.1,
                over: true,
                places: box_place("b", "m1", 0, 0, 100, 100),
                ..Item::default()
            },
            Item {
                item: "b".to_owned(),
                held: true,
                value: 1.1,
                limit: 1.0,
                ratio: 1.1,
                over: true,
                places: box_place("b", "m2", 0, 0, 100, 100),
                ..Item::default()
            },
            // 4. Same name `c`, identical places -> `layer_tag` set because base collided, `place_tag` empty.
            Item {
                item: "c".to_owned(),
                held: true,
                value: 1.1,
                limit: 1.0,
                ratio: 1.1,
                over: true,
                places: box_place("c", "m1", 10, 10, 20, 20),
                ..Item::default()
            },
            Item {
                item: "c".to_owned(),
                held: true,
                value: 1.1,
                limit: 1.0,
                ratio: 1.1,
                over: true,
                places: box_place("c", "m1", 10, 10, 20, 20),
                ..Item::default()
            },
        ],
        vec![],
    );
    let table = SignoffTable {
        block: "//blocks/demo:demo".to_owned(),
        processes: vec![ProcessTable {
            pdk: "gf180mcuD".to_owned(),
            parts: vec![Part {
                basis: Basis::GUIDELINE.into(),
                lines: vec![line],
                ..Part::default()
            }],
            ..ProcessTable::default()
        }],
        ..SignoffTable::default()
    };
    let model = build_with_layout(&table, &table.processes[0], None, true).unwrap();
    let lg = model.layout_groups.as_ref().expect("layout_groups present");
    assert!(lg.within.is_empty());
    let grp = &lg.shortfalls[0];
    let row = &model.parts[grp.part_index].rows[grp.row_index];
    assert_eq!(grp.items.len(), 8);

    assert_eq!(row.items[grp.items[0].item_index].quantity_label, "m1");
    assert_eq!(grp.items[0].layer_tag, "");
    assert_eq!(grp.items[0].place_tag, "");
    assert_eq!(row.items[grp.items[1].item_index].quantity_label, "m2");
    assert_eq!(grp.items[1].layer_tag, "");
    assert_eq!(grp.items[1].place_tag, "");

    assert_eq!(grp.items[2].layer_tag, "");
    assert_eq!(grp.items[2].place_tag, "(10, 20) to (30, 40) nm");
    assert_eq!(grp.items[3].layer_tag, "");
    assert_eq!(grp.items[3].place_tag, "(50, 60) to (70, 80) nm");

    assert_eq!(grp.items[4].layer_tag, "m1");
    assert_eq!(grp.items[4].place_tag, "");
    assert_eq!(grp.items[5].layer_tag, "m2");
    assert_eq!(grp.items[5].place_tag, "");

    assert_eq!(grp.items[6].layer_tag, "m1");
    assert_eq!(grp.items[6].place_tag, "");
    assert_eq!(grp.items[7].layer_tag, "m1");
    assert_eq!(grp.items[7].place_tag, "");
}

#[test]
fn layout_unplaced_is_none_when_every_finding_has_a_place() {
    let line = make_line(
        "voltages",
        "Voltages",
        Basis::RULE,
        Rating::NOT_OK,
        vec![Item {
            item: "M1: V_GS".to_owned(),
            held: true,
            value: 2.0,
            limit: 1.8,
            ratio: 2.0 / 1.8,
            unit: "V".to_owned(),
            over: true,
            places: vec![Place {
                devices: vec!["M1".to_owned()],
                ..Place::default()
            }],
            ..Item::default()
        }],
        vec![],
    );
    let table = SignoffTable {
        block: "//blocks/demo:demo".to_owned(),
        processes: vec![ProcessTable {
            pdk: "sky130A".to_owned(),
            parts: vec![Part {
                basis: Basis::RULE.into(),
                lines: vec![line],
                ..Part::default()
            }],
            ..ProcessTable::default()
        }],
        ..SignoffTable::default()
    };
    let model = build_with_layout(&table, &table.processes[0], None, true).unwrap();
    assert!(model.layout_unplaced.is_none());
    let lg = model.layout_groups.as_ref().expect("layout_groups present");
    assert_eq!(lg.shortfalls.len(), 1);
    assert!(lg.within.is_empty());
    assert_eq!(lg.shortfalls[0].shortfall_text, "1 of 1 falls short");
}

#[test]
fn layout_groups_handle_empty_sections_and_scope_disambiguation_per_section() {
    let net_place = |net: &str, layer: &str| {
        vec![Place {
            nets: vec![net.to_owned()],
            layer: layer.to_owned(),
            ..Place::default()
        }]
    };
    // 1. All placed items in "The rest" -> empty `shortfalls`, populated `within`.
    let passing_rule = make_line(
        "em",
        "Electromigration",
        Basis::RULE,
        Rating::OK,
        vec![
            Item {
                item: "vdd".to_owned(),
                held: true,
                value: 0.4,
                limit: 1.0,
                ratio: 0.4,
                unit: "mA".to_owned(),
                over: false,
                places: net_place("vdd", "m1"),
                ..Item::default()
            },
            Item {
                item: "vss".to_owned(),
                held: true,
                value: 0.8,
                limit: 1.0,
                ratio: 0.8,
                unit: "mA".to_owned(),
                over: false,
                places: net_place("vss", "m2"),
                ..Item::default()
            },
        ],
        vec![],
    );
    let passing_guide = make_line(
        "cc",
        "Contact coverage",
        Basis::GUIDELINE,
        Rating::OK,
        vec![Item {
            item: "M1".to_owned(),
            held: true,
            value: 0.5,
            limit: 1.0,
            ratio: 0.5,
            unit: "%".to_owned(),
            over: false,
            places: vec![Place {
                devices: vec!["M1".to_owned()],
                ..Place::default()
            }],
            ..Item::default()
        }],
        vec![],
    );
    let all_pass = SignoffTable {
        block: "//blocks/demo:demo".to_owned(),
        processes: vec![ProcessTable {
            pdk: "sky130A".to_owned(),
            parts: vec![
                Part {
                    basis: Basis::RULE.into(),
                    lines: vec![passing_rule],
                    ..Part::default()
                },
                Part {
                    basis: Basis::GUIDELINE.into(),
                    lines: vec![passing_guide],
                    ..Part::default()
                },
            ],
            ..ProcessTable::default()
        }],
        ..SignoffTable::default()
    };
    let m_pass = build_with_layout(&all_pass, &all_pass.processes[0], None, true).unwrap();
    let lg_pass = m_pass.layout_groups.as_ref().expect("layout_groups");
    assert!(lg_pass.shortfalls.is_empty());
    assert_eq!(lg_pass.shortfall_count(), 0);
    assert_eq!(lg_pass.within_count(), 3);
    assert_eq!(lg_pass.total_items(), 3);
    assert_eq!(lg_pass.count_text, "3 items");
    assert_eq!(lg_pass.within.len(), 2);
    let em_row = &m_pass.parts[lg_pass.within[0].part_index].rows[lg_pass.within[0].row_index];
    assert_eq!(em_row.check, "Electromigration");
    assert_eq!(
        em_row.items[lg_pass.within[0].items[0].item_index].item,
        "vss"
    );
    assert_eq!(
        em_row.items[lg_pass.within[0].items[1].item_index].item,
        "vdd"
    );

    // 2. Zero placed items with layout -> both sections empty.
    let no_placed = SignoffTable {
        block: "//blocks/demo:demo".to_owned(),
        processes: vec![ProcessTable {
            pdk: "sky130A".to_owned(),
            parts: vec![Part {
                basis: Basis::RULE.into(),
                lines: vec![make_line(
                    "drc",
                    "DRC",
                    Basis::RULE,
                    Rating::OK,
                    vec![],
                    vec![],
                )],
                ..Part::default()
            }],
            ..ProcessTable::default()
        }],
        ..SignoffTable::default()
    };
    let m_none = build_with_layout(&no_placed, &no_placed.processes[0], None, true).unwrap();
    let lg_none = m_none.layout_groups.as_ref().expect("layout_groups");
    assert!(lg_none.shortfalls.is_empty());
    assert!(lg_none.within.is_empty());
    assert_eq!(lg_none.total_items(), 0);
    assert_eq!(lg_none.count_text, "0 items");

    // 3. Same-name entries across different sections do not trigger spurious
    //    disambiguation tags inside their respective single-entry groups.
    let split_line = make_line(
        "em",
        "Electromigration",
        Basis::RULE,
        Rating::NOT_OK,
        vec![
            Item {
                item: "vdd".to_owned(),
                held: true,
                value: 1.2,
                limit: 1.0,
                ratio: 1.2,
                unit: "mA".to_owned(),
                over: true,
                places: net_place("vdd", "m1"),
                ..Item::default()
            },
            Item {
                item: "vdd".to_owned(),
                held: true,
                value: 0.4,
                limit: 1.0,
                ratio: 0.4,
                unit: "mA".to_owned(),
                over: false,
                places: net_place("vdd", "m2"),
                ..Item::default()
            },
        ],
        vec![],
    );
    let split_tbl = SignoffTable {
        block: "//blocks/demo:demo".to_owned(),
        processes: vec![ProcessTable {
            pdk: "sky130A".to_owned(),
            parts: vec![Part {
                basis: Basis::RULE.into(),
                lines: vec![split_line],
                ..Part::default()
            }],
            ..ProcessTable::default()
        }],
        ..SignoffTable::default()
    };
    let m_split = build_with_layout(&split_tbl, &split_tbl.processes[0], None, true).unwrap();
    let lg_split = m_split.layout_groups.as_ref().expect("layout_groups");
    assert_eq!(lg_split.shortfalls.len(), 1);
    assert_eq!(lg_split.within.len(), 1);
    assert_eq!(lg_split.count_text, "2 items \u{b7} 1 falls short");
    assert_eq!(lg_split.shortfalls[0].shortfall_text, "1 of 2 falls short");
    assert_eq!(lg_split.shortfalls[0].items[0].layer_tag, "");
    assert_eq!(lg_split.within[0].items[0].layer_tag, "");
}

#[test]
fn layout_tab_shortfall_acceptance_wording_and_joined_unplaced_heading() {
    let place = |dev: &str| {
        vec![Place {
            devices: vec![dev.to_owned()],
            ..Place::default()
        }]
    };
    let mk = |name: &str, over: bool, accepted_by: &str, dev: Option<&str>| Item {
        item: name.to_owned(),
        held: true,
        value: if over { 1.2 } else { 0.5 },
        limit: 1.0,
        ratio: if over { 1.2 } else { 0.5 },
        unit: "V".to_owned(),
        over,
        accepted_by: accepted_by.to_owned(),
        places: dev.map(place).unwrap_or_default(),
        ..Item::default()
    };
    let run = |lines: Vec<Line>| {
        let tbl = SignoffTable {
            block: "//blocks/demo:demo".to_owned(),
            processes: vec![ProcessTable {
                pdk: "sky130A".to_owned(),
                parts: vec![Part {
                    basis: Basis::RULE.into(),
                    lines,
                    ..Part::default()
                }],
                ..ProcessTable::default()
            }],
            ..SignoffTable::default()
        };
        build_with_layout(&tbl, &tbl.processes[0], None, true).unwrap()
    };

    // 1. Uniform all-accepted page with 1 placed shortfall (plus one unplaced
    //    unaccepted shortfall that must not affect placed counts): top line
    //    carries `(accepted)`, group header omits the repetition and keeps `warn`.
    let m1 = run(vec![make_line(
        "l1",
        "Line 1",
        Basis::RULE,
        Rating::NOT_OK,
        vec![
            mk("M1", true, "known_violation", Some("M1")),
            mk("U1", true, "", None),
        ],
        vec![],
    )]);
    let lg1 = m1.layout_groups.as_ref().unwrap();
    assert_eq!(lg1.count_text, "1 item \u{b7} 1 falls short (accepted)");
    assert_eq!(lg1.shortfalls[0].shortfall_text, "1 of 1 falls short");
    assert_eq!(lg1.shortfalls[0].shortfall_class, "warn");
    assert_eq!(
        m1.layout_unplaced.as_ref().unwrap().heading,
        "1 finding has no place in the data"
    );

    // 2. Uniform all-accepted page with multiple shortfall groups (1-item and
    //    2-item groups): top line carries `(all accepted)`, neither group repeats it.
    let m2 = run(vec![
        make_line(
            "l2a",
            "Line 2a",
            Basis::RULE,
            Rating::NOT_OK,
            vec![
                mk("M1", true, "known_violation", Some("M1")),
                mk("M2", false, "", Some("M2")),
            ],
            vec![],
        ),
        make_line(
            "l2b",
            "Line 2b",
            Basis::RULE,
            Rating::NOT_OK,
            vec![
                mk("M3", true, "known_violation", Some("M3")),
                mk("M4", true, "known_violation", Some("M4")),
                mk("M5", false, "", Some("M5")),
            ],
            vec![],
        ),
    ]);
    let lg2 = m2.layout_groups.as_ref().unwrap();
    assert_eq!(lg2.count_text, "5 items \u{b7} 3 fall short (all accepted)");
    assert_eq!(lg2.shortfalls[0].shortfall_text, "1 of 2 falls short");
    assert_eq!(lg2.shortfalls[0].shortfall_class, "warn");
    assert_eq!(lg2.shortfalls[1].shortfall_text, "2 of 3 fall short");
    assert_eq!(lg2.shortfalls[1].shortfall_class, "warn");

    // 3. Uniform none-accepted page with no accepted placed items: bare top
    //    line and bare group header in `bad`.
    let m3_none = run(vec![make_line(
        "l3n",
        "Line 3n",
        Basis::RULE,
        Rating::NOT_OK,
        vec![
            mk("M1", true, "", Some("M1")),
            mk("M2", true, "", Some("M2")),
            mk("M3", false, "", Some("M3")),
        ],
        vec![],
    )]);
    let lg3_none = m3_none.layout_groups.as_ref().unwrap();
    assert_eq!(lg3_none.count_text, "3 items \u{b7} 2 fall short");
    assert_eq!(lg3_none.shortfalls[0].shortfall_text, "2 of 3 fall short");
    assert_eq!(lg3_none.shortfalls[0].shortfall_class, "bad");

    // 4. Uniform none-accepted page alongside an accepted non-shortfall in
    //    "The rest": top line says `(not accepted)` / `(none accepted)` once;
    //    group headers stay bare (`bad`) rather than repeating it.
    let m4 = run(vec![make_line(
        "l4",
        "Line 4",
        Basis::RULE,
        Rating::NOT_OK,
        vec![
            mk("M1", true, "", Some("M1")),
            mk("M2", false, "transient_figure", Some("M2")),
        ],
        vec![],
    )]);
    let lg4 = m4.layout_groups.as_ref().unwrap();
    assert_eq!(
        lg4.count_text,
        "2 items \u{b7} 1 falls short (not accepted)"
    );
    assert_eq!(lg4.shortfalls[0].shortfall_text, "1 of 2 falls short");
    assert_eq!(lg4.shortfalls[0].shortfall_class, "bad");

    let m5 = run(vec![make_line(
        "l5",
        "Line 5",
        Basis::RULE,
        Rating::NOT_OK,
        vec![
            mk("M1", true, "", Some("M1")),
            mk("M2", true, "", Some("M2")),
            mk("M3", false, "transient_figure", Some("M3")),
        ],
        vec![],
    )]);
    let lg5 = m5.layout_groups.as_ref().unwrap();
    assert_eq!(
        lg5.count_text,
        "3 items \u{b7} 2 fall short (none accepted)"
    );
    assert_eq!(lg5.shortfalls[0].shortfall_text, "2 of 3 fall short");
    assert_eq!(lg5.shortfalls[0].shortfall_class, "bad");

    // 5. Mixed page (`0 < P_acc < P_over`): top line says `(4 accepted)` and
    //    every shortfall group qualifies its own acceptance — covering all five
    //    mixed-page group cases: 1 accepted, all accepted (>=2), partial, 1 not
    //    accepted, and >=2 none accepted.
    let m_mixed = run(vec![
        make_line(
            "m_one_acc",
            "One accepted",
            Basis::RULE,
            Rating::NOT_OK,
            vec![
                mk("A1", true, "known_violation", Some("A1")),
                mk("A2", false, "", Some("A2")),
            ],
            vec![],
        ),
        make_line(
            "m_all_acc",
            "All accepted",
            Basis::RULE,
            Rating::NOT_OK,
            vec![
                mk("B1", true, "known_violation", Some("B1")),
                mk("B2", true, "known_violation", Some("B2")),
                mk("B3", false, "", Some("B3")),
            ],
            vec![],
        ),
        make_line(
            "m_partial",
            "Partial",
            Basis::RULE,
            Rating::NOT_OK,
            vec![
                mk("C1", true, "known_violation", Some("C1")),
                mk("C2", true, "", Some("C2")),
                mk("C3", true, "", Some("C3")),
                mk("C4", false, "", Some("C4")),
            ],
            vec![],
        ),
        make_line(
            "m_one_unacc",
            "One unaccepted",
            Basis::RULE,
            Rating::NOT_OK,
            vec![
                mk("D1", true, "", Some("D1")),
                mk("D2", false, "", Some("D2")),
            ],
            vec![],
        ),
        make_line(
            "m_none_acc",
            "None accepted",
            Basis::RULE,
            Rating::NOT_OK,
            vec![
                mk("E1", true, "", Some("E1")),
                mk("E2", true, "", Some("E2")),
            ],
            vec![],
        ),
    ]);
    let lgm = m_mixed.layout_groups.as_ref().unwrap();
    assert_eq!(lgm.count_text, "13 items \u{b7} 9 fall short (4 accepted)");
    let by_check = |name: &str| {
        lgm.shortfalls
            .iter()
            .find(|g| m_mixed.parts[g.part_index].rows[g.row_index].check == name)
            .unwrap()
    };
    assert_eq!(
        by_check("One accepted").shortfall_text,
        "1 of 2 falls short (accepted)"
    );
    assert_eq!(by_check("One accepted").shortfall_class, "warn");
    assert_eq!(
        by_check("All accepted").shortfall_text,
        "2 of 3 fall short (all accepted)"
    );
    assert_eq!(by_check("All accepted").shortfall_class, "warn");
    assert_eq!(
        by_check("Partial").shortfall_text,
        "3 of 4 fall short (1 accepted)"
    );
    assert_eq!(by_check("Partial").shortfall_class, "bad");
    assert_eq!(
        by_check("One unaccepted").shortfall_text,
        "1 of 2 falls short (not accepted)"
    );
    assert_eq!(by_check("One unaccepted").shortfall_class, "bad");
    assert_eq!(
        by_check("None accepted").shortfall_text,
        "2 of 2 fall short (none accepted)"
    );
    assert_eq!(by_check("None accepted").shortfall_class, "bad");

    // 5. Zero placed shortfalls + placed passing items + 1 or N unplaced findings ->
    //    joined single sentence.
    let m6 = run(vec![make_line(
        "l6",
        "Line 6",
        Basis::RULE,
        Rating::NOT_OK,
        vec![mk("M1", false, "", Some("M1")), mk("U1", true, "", None)],
        vec![],
    )]);
    assert_eq!(m6.layout_groups.as_ref().unwrap().count_text, "1 item");
    assert_eq!(
        m6.layout_unplaced.as_ref().unwrap().heading,
        "No placed item falls short; 1 finding has no place in the data"
    );

    let m7 = run(vec![make_line(
        "l7",
        "Line 7",
        Basis::RULE,
        Rating::NOT_OK,
        vec![
            mk("M1", false, "", Some("M1")),
            mk("U1", true, "", None),
            mk("U2", true, "", None),
            mk("U3", true, "", None),
        ],
        vec![],
    )]);
    assert_eq!(
        m7.layout_unplaced.as_ref().unwrap().heading,
        "No placed item falls short; 3 findings have no place in the data"
    );

    // 6. Zero placed items at all + unplaced findings -> NOT prefixed (because
    //    "No items have a layout place." stands above it).
    let m8 = run(vec![make_line(
        "l8",
        "Line 8",
        Basis::RULE,
        Rating::NOT_OK,
        vec![mk("U1", true, "", None), mk("U2", true, "", None)],
        vec![],
    )]);
    assert_eq!(m8.layout_groups.as_ref().unwrap().count_text, "0 items");
    assert_eq!(
        m8.layout_unplaced.as_ref().unwrap().heading,
        "2 findings have no place in the data"
    );
}

#[test]
fn ratio_bounds_mark_row_and_item_strips_unconverted_including_least_and_shared_bounds() {
    // 1. Line with:
    //    - two items named "M1: V_GB" sharing at_most=1.25 (deduplicated in row mark tip);
    //    - two distinct items "M3: V_DS", "M4: V_DS" sharing at_most=1.42 (one mark);
    //    - six distinct items "N1".."N6" sharing at_most=1.03 (one mark, names 4 + "and 2 more");
    //    - an item with no bound ("M_ok");
    let mut shared_items = vec![
        Item {
            item: "M1: V_GB".to_owned(),
            held: true,
            value: 2.41,
            limit: 1.95,
            ratio: 1.24,
            unit: "V".to_owned(),
            over: true,
            accepted_by: "known_violation".to_owned(),
            accepted_as: "inn: overshoot".to_owned(),
            acceptance: Some(0),
            accepted_item: Some(1),
            accepted: "input overshoot".to_owned(),
            at_most: Some(1.25),
            bound: Bound::RATIO.into(),
            bound_words: "at most 1.25".to_owned(),
            ..Item::default()
        },
        Item {
            item: "M1: V_GB".to_owned(),
            held: true,
            value: 2.20,
            limit: 1.95,
            ratio: 1.13,
            unit: "V".to_owned(),
            over: true,
            accepted_by: "known_violation".to_owned(),
            accepted_as: "inn: overshoot".to_owned(),
            acceptance: Some(0),
            accepted_item: Some(1),
            accepted: "input overshoot".to_owned(),
            at_most: Some(1.25),
            bound: Bound::RATIO.into(),
            bound_words: "at most 1.25".to_owned(),
            ..Item::default()
        },
        Item {
            item: "M3: V_DS".to_owned(),
            held: true,
            value: 1.40,
            limit: 1.0,
            ratio: 1.40,
            unit: "V".to_owned(),
            over: true,
            accepted_by: "known_violation".to_owned(),
            accepted: "high swing".to_owned(),
            at_most: Some(1.42),
            bound: Bound::RATIO.into(),
            bound_words: "at most 1.42".to_owned(),
            ..Item::default()
        },
        Item {
            item: "M4: V_DS".to_owned(),
            held: true,
            value: 1.38,
            limit: 1.0,
            ratio: 1.38,
            unit: "V".to_owned(),
            over: true,
            accepted_by: "known_violation".to_owned(),
            accepted: "high swing".to_owned(),
            at_most: Some(1.42),
            bound: Bound::RATIO.into(),
            bound_words: "at most 1.42".to_owned(),
            ..Item::default()
        },
        held_item("M_ok", 0.50, false, false),
    ];
    for n in 1..=6 {
        shared_items.push(Item {
            item: format!("N{n}: V_GS"),
            held: true,
            value: 1.02,
            limit: 1.0,
            ratio: 1.02 - f64::from(n) * 0.001,
            unit: "V".to_owned(),
            over: true,
            accepted_by: "known_violation".to_owned(),
            accepted: "clock kick".to_owned(),
            at_most: Some(1.03),
            bound: Bound::RATIO.into(),
            bound_words: "at most 1.03".to_owned(),
            ..Item::default()
        });
    }
    let shared_line = make_line(
        "voltages",
        "Voltages: gate and channel",
        Basis::RULE,
        Rating::NOT_OK,
        shared_items,
        vec![Sentence {
            words:
                "Accepts `other` (at most 1.1) and `inn: overshoot` (at most 1.25): input overshoot"
                    .to_owned(),
            of: Some(sentence::Of::Acceptance(Box::new(Acceptance {
                statement: "known_violation".to_owned(),
                why: "input overshoot".to_owned(),
                items: vec![
                    AcceptedItem {
                        item: "other".to_owned(),
                        at_most: Some(1.1),
                        bound: Bound::RATIO.into(),
                        bound_words: "at most 1.1".to_owned(),
                        ..AcceptedItem::default()
                    },
                    AcceptedItem {
                        item: "inn: overshoot".to_owned(),
                        at_most: Some(1.25),
                        bound: Bound::RATIO.into(),
                        bound_words: "at most 1.25".to_owned(),
                        ..AcceptedItem::default()
                    },
                ],
                ..Acceptance::default()
            }))),
            ..Sentence::default()
        }],
    );

    // 2. Line whose figure is a least (`least: true`): `at_most` is 1.12 on
    //    `Item.ratio`'s own axis (past 1 falling short), while `bound_words`
    //    says "at least 0.89 of the figure". The strip mark MUST sit at 1.12
    //    unconverted with those exact words.
    let least_line = make_line(
        "contact_coverage",
        "Contact coverage",
        Basis::GUIDELINE,
        Rating::NOT_FOLLOWED,
        vec![Item {
            item: "M1".to_owned(),
            held: true,
            value: 2.7,
            limit: 3.0,
            ratio: 3.0 / 2.7,
            unit: "%".to_owned(),
            least: true,
            over: true,
            accepted_by: "known_violation".to_owned(),
            acceptance: Some(0),
            accepted_item: Some(0),
            accepted: "narrow source".to_owned(),
            at_most: Some(1.12),
            bound: Bound::RATIO.into(),
            bound_words: "at least 0.89 of the figure".to_owned(),
            ..Item::default()
        }],
        vec![Sentence {
            words: "Accepts `M1` (at least 0.89 of the figure): narrow source".to_owned(),
            of: Some(sentence::Of::Acceptance(Box::new(Acceptance {
                statement: "known_violation".to_owned(),
                why: "narrow source".to_owned(),
                items: vec![AcceptedItem {
                    item: "M1".to_owned(),
                    at_most: Some(1.12),
                    least: true,
                    bound: Bound::RATIO.into(),
                    bound_words: "at least 0.89 of the figure".to_owned(),
                    ..AcceptedItem::default()
                }],
                ..Acceptance::default()
            }))),
            ..Sentence::default()
        }],
    );

    // 3. Failing line with a RATIO bound whose `bound_words` is empty (no
    //    acceptance sentence): still emits the mark at `at_most`, never composes
    //    bound words of its own.
    let unworded_ratio = make_line(
        "em",
        "Electromigration",
        Basis::RULE,
        Rating::NOT_OK,
        vec![Item {
            item: "vdd: m1".to_owned(),
            held: true,
            value: 1.2,
            limit: 1.0,
            ratio: 1.2,
            unit: "mA per um".to_owned(),
            over: true,
            accepted_by: "known_violation".to_owned(),
            accepted: "peak wire".to_owned(),
            at_most: Some(1.3),
            bound: Bound::RATIO.into(),
            bound_words: String::new(),
            ..Item::default()
        }],
        vec![],
    );

    let table = SignoffTable {
        block: "//blocks/demo:demo".to_owned(),
        processes: vec![ProcessTable {
            pdk: "sky130A".to_owned(),
            parts: vec![
                Part {
                    basis: Basis::RULE.into(),
                    lines: vec![shared_line, unworded_ratio],
                    ..Part::default()
                },
                Part {
                    basis: Basis::GUIDELINE.into(),
                    lines: vec![least_line],
                    ..Part::default()
                },
            ],
            ..ProcessTable::default()
        }],
        ..SignoffTable::default()
    };

    let model = build(&table, &table.processes[0], None).unwrap();

    // Shared row strip marks sorted ascending: 1.03 (6 items -> 4 + "and 2 more"),
    // 1.25 (two "M1: V_GB" deduplicated to one name), 1.42 (two distinct items).
    let v_row = &model.parts[0].rows[0];
    let v_marks = &v_row.share.as_ref().unwrap().strip.marks;
    assert_eq!(
        v_marks,
        &vec![
            StripMark {
                at: 1.03,
                tip: Some(
                    "N1: V_GS, N2: V_GS, N3: V_GS, N4: V_GS, and 2 more: at most 1.03".to_owned()
                ),
            },
            StripMark {
                at: 1.25,
                tip: Some("M1: V_GB: at most 1.25".to_owned()),
            },
            StripMark {
                at: 1.42,
                tip: Some("M3: V_DS, M4: V_DS: at most 1.42".to_owned()),
            },
        ]
    );
    // Item 2 (M1: V_GB at 1.24) carries its own `bound_words`.
    let m1 = v_row
        .items
        .iter()
        .find(|i| i.item == "M1: V_GB" && i.share == Some(1.24))
        .unwrap();
    assert_eq!(m1.bound, "ratio");
    assert_eq!(m1.at_most, Some(1.25));
    assert_eq!(m1.bound_words, "at most 1.25");
    assert_eq!(m1.bound_words, v_row.acceptances[0].items[1].bound_words);
    assert_eq!(
        m1.accepted_tip,
        "via inn: overshoot \u{2014} at most 1.25 \u{2014} input overshoot"
    );
    assert_eq!(
        m1.strip.as_ref().unwrap().marks,
        vec![StripMark {
            at: 1.25,
            tip: Some("M1: V_GB: at most 1.25".to_owned()),
        }]
    );
    // Item with no bound has no mark and empty bound fields.
    let m_ok = v_row.items.iter().find(|i| i.item == "M_ok").unwrap();
    assert_eq!(m_ok.bound, "");
    assert_eq!(m_ok.at_most, None);
    assert_eq!(m_ok.bound_words, "");
    assert!(m_ok.strip.as_ref().unwrap().marks.is_empty());

    // Least line: mark sits at 1.12 unconverted, worded "at least 0.89 of the figure".
    let least_row = &model.parts[1].rows[0];
    let expected_least_mark = vec![StripMark {
        at: 1.12,
        tip: Some("M1: at least 0.89 of the figure".to_owned()),
    }];
    assert_eq!(
        least_row.share.as_ref().unwrap().strip.marks,
        expected_least_mark
    );
    assert_eq!(
        least_row.items[0].strip.as_ref().unwrap().marks,
        expected_least_mark
    );
    assert_eq!(
        least_row.items[0].bound_words,
        "at least 0.89 of the figure"
    );
    assert_eq!(
        least_row.items[0].accepted_tip,
        "at least 0.89 of the figure \u{2014} narrow source"
    );

    // Unworded RATIO bound: mark at 1.3, tip names the item alone without composing words.
    let em_row = &model.parts[0].rows[1];
    assert_eq!(
        em_row.share.as_ref().unwrap().strip.marks,
        vec![StripMark {
            at: 1.3,
            tip: Some("vdd: m1".to_owned()),
        }]
    );
    assert_eq!(em_row.items[0].bound_words, "");
}

#[test]
fn count_and_unread_bounds_never_mark_strips_but_keep_bound_words() {
    // 1. COUNT bounds with stated words ("1 U", "2 Us"), on items that no figure holds.
    let count_line = make_line(
        "u_shaped_diffusion",
        "U-shaped diffusion",
        Basis::GUIDELINE,
        Rating::NOT_FOLLOWED,
        vec![
            Item {
                item: "M7+MD7".to_owned(),
                held: false,
                over: true,
                accepted_by: "known_violation".to_owned(),
                acceptance: Some(0),
                accepted_item: Some(0),
                accepted: "shallow U".to_owned(),
                at_most: Some(1.0),
                bound: Bound::COUNT.into(),
                bound_words: "1 U".to_owned(),
                counts: "U".to_owned(),
                ..Item::default()
            },
            // A check that counts holds no figure: its items are never held.
            Item {
                item: "M8+MD8".to_owned(),
                held: false,
                over: true,
                accepted_by: "known_violation".to_owned(),
                accepted: "shallow U".to_owned(),
                at_most: Some(2.0),
                bound: Bound::COUNT.into(),
                bound_words: "2 Us".to_owned(),
                counts: "U".to_owned(),
                ..Item::default()
            },
        ],
        vec![Sentence {
            words: "Accepts `M7+MD7` (1 U): shallow U".to_owned(),
            of: Some(sentence::Of::Acceptance(Box::new(Acceptance {
                statement: "known_violation".to_owned(),
                why: "shallow U".to_owned(),
                items: vec![AcceptedItem {
                    item: "M7+MD7".to_owned(),
                    at_most: Some(1.0),
                    bound: Bound::COUNT.into(),
                    bound_words: "1 U".to_owned(),
                    counts: "U".to_owned(),
                    ..AcceptedItem::default()
                }],
                ..Acceptance::default()
            }))),
            ..Sentence::default()
        }],
    );

    // 2. COUNT bound with empty `bound_words` (e.g. redundant_cuts statements):
    //    never marked, never composes bound words.
    let unworded_count = make_line(
        "redundant_cuts",
        "Redundant cuts",
        Basis::GUIDELINE,
        Rating::NOT_FOLLOWED,
        vec![Item {
            item: "inn: via1".to_owned(),
            quantity: "redundant_cuts".to_owned(),
            role: "statement".to_owned(),
            held: false,
            over: true,
            detail: "2 single cuts".to_owned(),
            accepted_by: "redundant_cuts".to_owned(),
            accepted: "matched input cap".to_owned(),
            at_most: Some(2.0),
            bound: Bound::COUNT.into(),
            bound_words: String::new(),
            counts: "stated single cut".to_owned(),
            ..Item::default()
        }],
        vec![],
    );

    // 3. UNREAD bound on a held item: never marked on row or item strip, keeps words.
    let unread_line = make_line(
        "well_bias",
        "Well bias",
        Basis::RULE,
        Rating::NOT_OK,
        vec![Item {
            item: "nwell: M1".to_owned(),
            held: true,
            value: 1.2,
            limit: 1.0,
            ratio: 1.2,
            unit: "V".to_owned(),
            over: true,
            accepted_by: "known_violation".to_owned(),
            accepted: "unvalidated bound".to_owned(),
            at_most: Some(1.3),
            bound: Bound::UNREAD.into(),
            bound_words: "at most 1.3".to_owned(),
            ..Item::default()
        }],
        vec![],
    );

    let table = SignoffTable {
        block: "//blocks/demo:demo".to_owned(),
        processes: vec![ProcessTable {
            pdk: "gf180mcuD".to_owned(),
            parts: vec![
                Part {
                    basis: Basis::RULE.into(),
                    lines: vec![unread_line],
                    ..Part::default()
                },
                Part {
                    basis: Basis::GUIDELINE.into(),
                    lines: vec![count_line, unworded_count],
                    ..Part::default()
                },
            ],
            ..ProcessTable::default()
        }],
        ..SignoffTable::default()
    };

    let model = build(&table, &table.processes[0], None).unwrap();

    // UNREAD: no strip marks on row or item, words preserved.
    let u_row = &model.parts[0].rows[0];
    assert!(u_row.share.as_ref().unwrap().strip.marks.is_empty());
    assert!(u_row.items[0].strip.as_ref().unwrap().marks.is_empty());
    assert_eq!(u_row.items[0].bound, "unread");
    assert_eq!(u_row.items[0].at_most, Some(1.3));
    assert_eq!(u_row.items[0].bound_words, "at most 1.3");
    assert_eq!(
        u_row.items[0].accepted_tip,
        "at most 1.3 \u{2014} unvalidated bound"
    );

    // COUNT with words: a check that counts holds no figure, so its row and
    // its items have no strip to mark; words & counts preserved.
    let c_row = &model.parts[1].rows[0];
    assert!(c_row.share.is_none());
    let other_c = c_row.items.iter().find(|i| i.item == "M8+MD8").unwrap();
    assert!(other_c.strip.is_none());
    assert_eq!(other_c.bound, "count");
    assert_eq!(other_c.at_most, Some(2.0));
    assert_eq!(other_c.counts, "U");
    assert_eq!(other_c.bound_words, "2 Us");
    let unheld_c = c_row.items.iter().find(|i| i.item == "M7+MD7").unwrap();
    assert_eq!(unheld_c.bound, "count");
    assert_eq!(unheld_c.at_most, Some(1.0));
    assert_eq!(unheld_c.counts, "U");
    assert_eq!(unheld_c.bound_words, "1 U");
    assert_eq!(unheld_c.accepted_tip, "1 U \u{2014} shallow U");

    // COUNT without stated words: stays empty (no composed words).
    let rc_row = &model.parts[1].rows[1];
    assert!(rc_row.share.is_none());
    assert_eq!(rc_row.items[0].bound, "count");
    assert_eq!(rc_row.items[0].at_most, Some(2.0));
    assert_eq!(rc_row.items[0].counts, "stated single cut");
    assert_eq!(rc_row.items[0].bound_words, "");
    assert_eq!(rc_row.items[0].accepted_tip, "matched input cap");
}

#[test]
fn accepted_item_beyond_its_bound_gets_no_judgement_or_failing_colour() {
    let line = make_line(
        "electromigration",
        "Electromigration",
        Basis::RULE,
        Rating::NOT_OK,
        vec![
            Item {
                item: "vdd: m1".to_owned(),
                role: "over".to_owned(),
                held: true,
                value: 1.40,
                limit: 1.0,
                ratio: 1.40,
                unit: "mA per um".to_owned(),
                over: true,
                accepted_by: "known_violation".to_owned(),
                accepted: "layer accepted".to_owned(),
                at_most: Some(1.25),
                bound: Bound::RATIO.into(),
                bound_words: "at most 1.25".to_owned(),
                ..Item::default()
            },
            Item {
                item: "vdd: m1".to_owned(),
                role: "worst".to_owned(),
                held: true,
                value: 1.15,
                limit: 1.0,
                ratio: 1.15,
                unit: "mA per um".to_owned(),
                over: true,
                accepted_by: "known_violation".to_owned(),
                accepted: "layer accepted".to_owned(),
                at_most: Some(1.25),
                bound: Bound::RATIO.into(),
                bound_words: "at most 1.25".to_owned(),
                ..Item::default()
            },
        ],
        vec![],
    );
    let table = SignoffTable {
        block: "//blocks/demo:demo".to_owned(),
        processes: vec![ProcessTable {
            pdk: "sky130A".to_owned(),
            parts: vec![Part {
                basis: Basis::RULE.into(),
                lines: vec![line],
                ..Part::default()
            }],
            ..ProcessTable::default()
        }],
        ..SignoffTable::default()
    };

    let model = build(&table, &table.processes[0], None).unwrap();
    let row = &model.parts[0].rows[0];
    let share = row.share.as_ref().unwrap();
    // Both accepted items stay non-failing (no ratio-vs-bound judgement).
    assert_eq!(share.over_unaccepted_count, 0);
    assert_eq!(share.caption_class, "warn");
    assert_eq!(share.caption_text, "2 fall short (all accepted)");
    assert!(share.strip.dots.iter().all(|d| !d.failing));
    assert_eq!(
        share.strip.marks,
        vec![StripMark {
            at: 1.25,
            tip: Some("vdd: m1: at most 1.25".to_owned()),
        }]
    );
    for it in &row.items {
        assert!(it.accepted_flag);
        assert_eq!(it.bound_words, "at most 1.25");
        assert!(!it.accepted_tip.contains("within"));
        assert!(!it.accepted_tip.contains("beyond"));
        let istrip = it.strip.as_ref().unwrap();
        assert!(!istrip.dots[0].failing);
        assert_eq!(istrip.marks.len(), 1);
        assert_eq!(istrip.marks[0].at, 1.25);
    }
}

#[test]
fn item_places_readout_folds_past_three_with_singular_and_plural_labels() {
    use signoff_table_rust_proto::ledare::signoff::table::Box as BoxNm;

    let make_places = |count: usize| -> Vec<Place> {
        (0..count)
            .map(|i| {
                let x = i64::try_from(i).unwrap() * 500;
                Place {
                    box_nm: MessageField::some(BoxNm {
                        x0: x,
                        y0: 100,
                        x1: x + 200,
                        y1: 300,
                        ..BoxNm::default()
                    }),
                    ..Place::default()
                }
            })
            .collect()
    };
    let make_item = |name: &str, count: usize| Item {
        item: name.to_owned(),
        role: "statement".to_owned(),
        quantity: "redundant_cuts".to_owned(),
        over: true,
        places: make_places(count),
        ..Item::default()
    };

    let line = make_line(
        "redundant_cuts",
        "Redundant cuts",
        Basis::GUIDELINE,
        Rating::NOT_FOLLOWED,
        vec![
            make_item("none", 0),
            make_item("one", 1),
            make_item("three", 3),
            make_item("four", 4),
            make_item("five", 5),
            make_item("thirteen", 13),
        ],
        vec![],
    );
    let table = SignoffTable {
        block: "//blocks/demo:demo".to_owned(),
        processes: vec![ProcessTable {
            pdk: "gf180mcuD".to_owned(),
            parts: vec![Part {
                basis: Basis::GUIDELINE.into(),
                lines: vec![line],
                ..Part::default()
            }],
            ..ProcessTable::default()
        }],
        ..SignoffTable::default()
    };

    let model = build_with_layout(&table, &table.processes[0], None, true).unwrap();
    let items = &model.parts[0].rows[0].items;
    assert_eq!(items.len(), 6);

    // 0 places
    let zero = &items[0];
    assert_eq!(zero.item, "none");
    assert!(zero.places.is_empty());
    assert_eq!(zero.places_label, "");
    assert_eq!(zero.places_first, "");
    assert_eq!(zero.places_rest, "");
    assert_eq!(zero.places_more_count, 0);
    assert_eq!(zero.places_more_label, "");
    assert_eq!(zero.places_less_label, "");

    // 1 place
    let one = &items[1];
    assert_eq!(one.item, "one");
    assert_eq!(one.places, vec!["(0, 100) to (200, 300) nm"]);
    assert_eq!(one.places_label, "place: ");
    assert_eq!(one.places_first, "(0, 100) to (200, 300) nm");
    assert_eq!(one.places_rest, "");
    assert_eq!(one.places_more_count, 0);
    assert_eq!(one.places_more_label, "");
    assert_eq!(one.places_less_label, "");

    // 3 places (no toggle, reads verbatim)
    let three = &items[2];
    assert_eq!(three.item, "three");
    assert_eq!(three.places.len(), 3);
    assert_eq!(three.places_label, "places: ");
    assert_eq!(
        three.places_first,
        "(0, 100) to (200, 300) nm; (500, 100) to (700, 300) nm; (1000, 100) to (1200, 300) nm"
    );
    assert_eq!(three.places_rest, "");
    assert_eq!(three.places_more_count, 0);
    assert_eq!(three.places_more_label, "");
    assert_eq!(three.places_less_label, "");

    // 4 places (hiding 1 is not worth a control: shows all 4 verbatim, no button)
    let four = &items[3];
    assert_eq!(four.item, "four");
    assert_eq!(four.places.len(), 4);
    assert_eq!(four.places_label, "places: ");
    assert_eq!(four.places_first, four.places.join("; "));
    assert_eq!(four.places_rest, "");
    assert_eq!(four.places_more_count, 0);
    assert_eq!(four.places_more_label, "");
    assert_eq!(four.places_less_label, "");

    // 5 places (minimum fold threshold: shows 3 and "and 2 more")
    let five = &items[4];
    assert_eq!(five.item, "five");
    assert_eq!(five.places.len(), 5);
    assert_eq!(five.places_label, "places: ");
    assert_eq!(five.places_first, five.places[..3].join("; "));
    assert_eq!(five.places_rest, five.places[3..].join("; "));
    assert_eq!(five.places_more_count, 2);
    assert_eq!(five.places_more_label, "and 2 more");
    assert_eq!(five.places_less_label, "the first 3");

    // 13 places ("and 10 more", focus keeps all 13 boxes)
    let thirteen = &items[5];
    assert_eq!(thirteen.item, "thirteen");
    assert_eq!(thirteen.places.len(), 13);
    assert_eq!(thirteen.places_label, "places: ");
    assert_eq!(thirteen.places_first, thirteen.places[..3].join("; "));
    assert_eq!(thirteen.places_rest, thirteen.places[3..].join("; "));
    assert_eq!(thirteen.places_more_count, 10);
    assert_eq!(thirteen.places_more_label, "and 10 more");
    assert_eq!(thirteen.places_less_label, "the first 3");
    assert_eq!(
        thirteen
            .focus
            .as_ref()
            .expect("13-place item keeps focus")
            .boxes
            .len(),
        13
    );
}

/// Entries of "The rest" fold only where they show the same: two of one
/// name whose context lines differ (another state) stay two rows, and so
/// do one that is held to a figure, which shows a share, and one that
/// isn't, which shows none.
#[test]
fn layout_within_keeps_apart_entries_that_show_differently() {
    let dev = |name: &str| {
        vec![Place {
            devices: vec![name.to_owned()],
            ..Place::default()
        }]
    };
    let item = |state: &str, held: bool| Item {
        item: "RZ".to_owned(),
        quantity: "current".to_owned(),
        state: state.to_owned(),
        held,
        value: 0.2,
        limit: if held { 1.0 } else { 0.0 },
        ratio: if held { 0.2 } else { 0.0 },
        over: false,
        places: dev("RZ"),
        ..Item::default()
    };
    let line = make_line(
        "resistor_currents",
        "Resistor currents",
        Basis::RULE,
        Rating::OK,
        vec![
            item("cycling", true),
            item("idle", true),
            item("idle", true),
            item("idle", false),
        ],
        vec![],
    );
    let table = SignoffTable {
        block: "//blocks/demo:demo".to_owned(),
        processes: vec![ProcessTable {
            pdk: "gf180mcuD".to_owned(),
            parts: vec![Part {
                basis: Basis::RULE.into(),
                lines: vec![line],
                ..Part::default()
            }],
            ..ProcessTable::default()
        }],
        ..SignoffTable::default()
    };
    let model = build_with_layout(&table, &table.processes[0], None, true).unwrap();
    let lg = model.layout_groups.as_ref().expect("layout_groups");
    let group = &lg.within[0];
    let row = &model.parts[group.part_index].rows[group.row_index];
    // "cycling" alone; the two held "idle" at one place as one non-openable row; the unheld "idle" alone.
    assert_eq!(group.item_count, 4);
    let rows: Vec<(String, bool, usize, usize)> = group
        .items
        .iter()
        .map(|e| {
            let it = &row.items[e.item_index];
            (
                it.where_text.clone(),
                it.held,
                e.items.len(),
                e.members.len(),
            )
        })
        .collect();
    assert_eq!(rows.len(), 3, "{rows:?}");
    assert!(
        rows.contains(&("cycling".to_owned(), true, 0, 0)),
        "{rows:?}"
    );
    assert!(rows.contains(&("idle".to_owned(), true, 0, 2)), "{rows:?}");
    assert!(rows.contains(&("idle".to_owned(), false, 0, 0)), "{rows:?}");
}

#[test]
fn layout_within_folds_like_entries_with_union_focus_and_keeps_shortfalls_unfolded() {
    use signoff_table_rust_proto::ledare::signoff::table::Box as ProtoBox;

    let box_place = |net: &str, layer: &str, x0: i64, y0: i64, x1: i64, y1: i64| {
        vec![Place {
            nets: vec![net.to_owned()],
            layer: layer.to_owned(),
            box_nm: MessageField::some(ProtoBox {
                x0,
                y0,
                x1,
                y1,
                ..ProtoBox::default()
            }),
            ..Place::default()
        }]
    };
    let dev_place = |devs: &[&str], nets: &[&str]| {
        vec![Place {
            devices: devs.iter().map(|s| (*s).to_owned()).collect(),
            nets: nets.iter().map(|s| (*s).to_owned()).collect(),
            ..Place::default()
        }]
    };

    // Shortfalls line with 2 entries reading alike -> must NOT fold.
    let short_line = make_line(
        "g13",
        "Relaxed metal line width",
        Basis::GUIDELINE,
        Rating::NOT_FOLLOWED,
        vec![
            Item {
                item: "vdd".to_owned(),
                quantity: "m1".to_owned(),
                held: true,
                value: 1.2,
                limit: 1.0,
                ratio: 1.2,
                over: true,
                places: box_place("vdd", "m1", 0, 0, 100, 100),
                ..Item::default()
            },
            Item {
                item: "vdd".to_owned(),
                quantity: "m1".to_owned(),
                held: true,
                value: 1.1,
                limit: 1.0,
                ratio: 1.1,
                over: true,
                places: box_place("vdd", "m1", 200, 0, 300, 100),
                ..Item::default()
            },
        ],
        vec![],
    );

    // Passing line with:
    // - 3 entries reading alike (different shares 0.90, 0.40, 0.70, different devices/nets) -> fold × 3, rep is 0.90, union focus merges all 3, place tags set.
    // - 2 entries reading alike with IDENTICAL places -> fold × 2, place tags empty.
    // - 2 entries sharing name "bus" with empty quantity, differing by layer m1 vs m2 -> stay separate via layer_tag!
    // - 7 more distinct entries so total rows = 11 > 8 ("all 11 rows" / "first 8 rows", "14 items in 11 rows").
    let mut within_items = vec![
        Item {
            item: "pair R".to_owned(),
            quantity: "mirror image".to_owned(),
            held: true,
            value: 0.4,
            limit: 1.0,
            ratio: 0.4,
            over: false,
            places: dev_place(&["M1"], &["n1"]),
            ..Item::default()
        },
        Item {
            item: "pair R".to_owned(),
            quantity: "mirror image".to_owned(),
            held: true,
            value: 0.9,
            limit: 1.0,
            ratio: 0.9,
            over: false,
            places: dev_place(&["M2"], &["n2"]),
            ..Item::default()
        },
        Item {
            item: "pair R".to_owned(),
            quantity: "mirror image".to_owned(),
            held: true,
            value: 0.7,
            limit: 1.0,
            ratio: 0.7,
            over: false,
            places: dev_place(&["M3"], &["n1"]),
            ..Item::default()
        },
        // Identical places -> fold × 2 with empty place_tag
        Item {
            item: "same place".to_owned(),
            quantity: "mirror image".to_owned(),
            held: true,
            value: 0.85,
            limit: 1.0,
            ratio: 0.85,
            over: false,
            places: dev_place(&["M9"], &["p1"]),
            ..Item::default()
        },
        Item {
            item: "same place".to_owned(),
            quantity: "mirror image".to_owned(),
            held: true,
            value: 0.15,
            limit: 1.0,
            ratio: 0.15,
            over: false,
            places: dev_place(&["M9"], &["p1"]),
            ..Item::default()
        },
        // Same name, distinct layers -> layer_tag tells them apart, so do NOT fold together
        Item {
            item: "bus".to_owned(),
            held: true,
            value: 0.8,
            limit: 1.0,
            ratio: 0.8,
            over: false,
            places: box_place("bus", "m1", 0, 0, 50, 50),
            ..Item::default()
        },
        Item {
            item: "bus".to_owned(),
            held: true,
            value: 0.6,
            limit: 1.0,
            ratio: 0.6,
            over: false,
            places: box_place("bus", "m2", 0, 0, 50, 50),
            ..Item::default()
        },
    ];
    for i in 0..7 {
        within_items.push(Item {
            item: format!("single_{i}"),
            held: true,
            value: 0.5 - f64::from(i) * 0.05,
            limit: 1.0,
            ratio: 0.5 - f64::from(i) * 0.05,
            over: false,
            places: dev_place(&[&format!("S{i}")], &[]),
            ..Item::default()
        });
    }
    let within_line = make_line(
        "sym",
        "Symmetry",
        Basis::RULE,
        Rating::OK,
        within_items,
        vec![],
    );

    let table = SignoffTable {
        block: "//blocks/demo:demo".to_owned(),
        processes: vec![ProcessTable {
            pdk: "gf180mcuD".to_owned(),
            parts: vec![
                Part {
                    basis: Basis::RULE.into(),
                    lines: vec![within_line],
                    ..Part::default()
                },
                Part {
                    basis: Basis::GUIDELINE.into(),
                    lines: vec![short_line],
                    ..Part::default()
                },
            ],
            ..ProcessTable::default()
        }],
        ..SignoffTable::default()
    };

    let model = build_with_layout(&table, &table.processes[0], None, true).unwrap();
    let lg = model.layout_groups.as_ref().expect("layout_groups");
    assert_eq!(lg.shortfall_count(), 2);
    assert_eq!(lg.within_count(), 14);
    assert_eq!(lg.within_count_text, "14");
    assert_eq!(lg.total_items(), 16);

    // Shortfalls never fold.
    let sg = &lg.shortfalls[0];
    assert_eq!(sg.item_count, 2);
    assert_eq!(sg.items.len(), 2);
    assert_eq!(sg.summary_text, "");
    assert!(sg.items.iter().all(|e| e.items.is_empty()));

    // Within folds 14 items into 11 rows.
    let wg = &lg.within[0];
    let wrow = &model.parts[wg.part_index].rows[wg.row_index];
    assert_eq!(wg.item_count, 14);
    assert_eq!(wg.items.len(), 11);
    assert_eq!(wg.summary_text, "14 items in 11 rows");
    assert_eq!(wg.more_label, "all 11 rows");
    assert_eq!(wg.less_label, "first 8 rows");

    // First row is "pair R" folded × 3, representative is the largest share (0.90).
    let f0 = &wg.items[0];
    assert_eq!(wrow.items[f0.item_index].item, "pair R");
    assert_eq!(wrow.items[f0.item_index].share_text, "0.90");
    assert_eq!(f0.count_text, "\u{d7} 3");
    assert_eq!(f0.count_tip, "3 entries that read alike");
    assert_eq!(f0.open_label, "show 3 entries");
    assert_eq!(f0.close_label, "hide");
    assert_eq!(f0.items.len(), 3);
    assert_eq!(wrow.items[f0.items[0].item_index].share_text, "0.90");
    assert_eq!(wrow.items[f0.items[1].item_index].share_text, "0.70");
    assert_eq!(wrow.items[f0.items[2].item_index].share_text, "0.40");
    assert_eq!(f0.items[0].place_tag, "M2");
    assert_eq!(f0.items[1].place_tag, "M3");
    assert_eq!(f0.items[2].place_tag, "M1");
    let uf0 = f0.union_focus.as_ref().expect("union_focus present");
    assert_eq!(uf0.devices, vec!["M2", "M3", "M1"]);
    assert_eq!(uf0.nets, vec!["n2", "n1"]);

    // Second row is "same place" folded × 2 at one place with differing shares
    // (0.85, 0.15): not openable, flat `members`, no union_focus or open/close labels.
    let f1 = &wg.items[1];
    assert_eq!(wrow.items[f1.item_index].item, "same place");
    assert_eq!(wrow.items[f1.item_index].share_text, "0.85");
    assert!(f1.items.is_empty());
    assert_eq!(f1.members.len(), 2);
    assert_eq!(f1.members[0], f1.item_index);
    assert_eq!(wrow.items[f1.members[1]].share_text, "0.15");
    assert_eq!(f1.count_text, "\u{d7} 2");
    assert_eq!(f1.count_tip, "2 entries at one place, largest share shown");
    assert_eq!(f1.open_label, "");
    assert_eq!(f1.close_label, "");
    assert!(f1.union_focus.is_none());

    // "bus" on m1 and "bus" on m2 stay two unfolded rows with layer_tag.
    let bus_rows: Vec<_> = wg
        .items
        .iter()
        .filter(|e| wrow.items[e.item_index].item == "bus")
        .collect();
    assert_eq!(bus_rows.len(), 2);
    assert!(bus_rows.iter().all(|e| e.items.is_empty()));
    assert_eq!(bus_rows[0].layer_tag, "m1");
    assert_eq!(bus_rows[1].layer_tag, "m2");

    // Thousands formatting helper.
    assert_eq!(format_count(0), "0");
    assert_eq!(format_count(999), "999");
    assert_eq!(format_count(1000), "1,000");
    assert_eq!(format_count(3971), "3,971");
    assert_eq!(format_count(1_234_567), "1,234,567");
}

/// A fold in "The rest" opens only to its distinct places, never to entries
/// that light the same focus:
/// (a) one place, differing shares -> not openable, largest share, truthful tip;
/// (b) one place, same shares (and unheld) -> not openable, read-alike tip;
/// (c) each member its own place -> openable to all N ("show N entries");
/// (d) mixed fold -> merges same-place members into one place row ("show K
///     places"), carrying per-place count and largest share;
/// and every member maps to exactly one row, with one-place folds omitting
/// `items`, `open_label`, `close_label`, and `union_focus` from JSON.
#[test]
fn layout_within_folds_open_only_to_distinct_places() {
    use signoff_table_rust_proto::ledare::signoff::table::Box as ProtoBox;

    let dev_place = |devs: &[&str], nets: &[&str]| {
        vec![Place {
            devices: devs.iter().map(|s| (*s).to_owned()).collect(),
            nets: nets.iter().map(|s| (*s).to_owned()).collect(),
            ..Place::default()
        }]
    };
    let box_place = |net: &str, layer: &str, x0: i64, y0: i64, x1: i64, y1: i64| {
        vec![Place {
            nets: vec![net.to_owned()],
            layer: layer.to_owned(),
            box_nm: MessageField::some(ProtoBox {
                x0,
                y0,
                x1,
                y1,
                ..ProtoBox::default()
            }),
            ..Place::default()
        }]
    };
    let held_item = |name: &str, ratio: f64, places: Vec<Place>| Item {
        item: name.to_owned(),
        quantity: "mirror image".to_owned(),
        held: true,
        value: ratio,
        limit: 1.0,
        ratio,
        over: false,
        places,
        ..Item::default()
    };

    let items = vec![
        // (a) One place, differing shares (including reversed device order ->
        // same FocusKey -> still one place!).
        held_item("one_diff", 0.30, dev_place(&["M1", "M2"], &["n1"])),
        held_item("one_diff", 0.85, dev_place(&["M2", "M1"], &["n1"])),
        held_item("one_diff", 0.50, dev_place(&["M1", "M2"], &["n1"])),
        // (b) One place, identical share text (0.40 and 0.40).
        held_item("one_same", 0.40, dev_place(&["M3"], &["n2"])),
        held_item("one_same", 0.40, dev_place(&["M3"], &["n2"])),
        // (b2) One place, unheld (no share shown).
        Item {
            item: "one_unheld".to_owned(),
            held: false,
            over: false,
            places: dev_place(&["M4"], &[]),
            ..Item::default()
        },
        Item {
            item: "one_unheld".to_owned(),
            held: false,
            over: false,
            places: dev_place(&["M4"], &[]),
            ..Item::default()
        },
        // (c) Each member its own place (3 distinct boxes, identical share 0.58).
        held_item("each_own", 0.58, box_place("vss", "m2", 0, 0, 100, 100)),
        held_item("each_own", 0.58, box_place("vss", "m2", 200, 0, 300, 100)),
        held_item("each_own", 0.58, box_place("vss", "m2", 400, 0, 500, 100)),
        // (d) Mixed fold: 5 members across 3 places (interleaved in share order):
        //     - P1 (M10): 0.90 and 0.45 (differing shares -> × 2)
        //     - P2 (M11): 0.65 and 0.65 (same share -> × 2)
        //     - P3 (M12): 0.25 (single member -> no count)
        held_item("mixed", 0.45, dev_place(&["M10"], &["a"])),
        held_item("mixed", 0.65, dev_place(&["M11"], &["b"])),
        held_item("mixed", 0.90, dev_place(&["M10"], &["a"])),
        held_item("mixed", 0.25, dev_place(&["M12"], &["c"])),
        held_item("mixed", 0.65, dev_place(&["M11"], &["b"])),
        // Singleton in the same group.
        held_item("solo", 0.10, dev_place(&["M99"], &[])),
    ];

    let line = make_line("sym", "Symmetry", Basis::RULE, Rating::OK, items, vec![]);
    let table = SignoffTable {
        block: "//blocks/demo:demo".to_owned(),
        processes: vec![ProcessTable {
            pdk: "gf180mcuD".to_owned(),
            parts: vec![Part {
                basis: Basis::RULE.into(),
                lines: vec![line],
                ..Part::default()
            }],
            ..ProcessTable::default()
        }],
        ..SignoffTable::default()
    };

    let model = build_with_layout(&table, &table.processes[0], None, true).unwrap();
    let lg = model.layout_groups.as_ref().expect("layout_groups");
    let grp = &lg.within[0];
    let row = &model.parts[grp.part_index].rows[grp.row_index];
    assert_eq!(grp.item_count, 16);
    assert_eq!(grp.items.len(), 6);
    assert_eq!(grp.summary_text, "16 items in 6 rows");

    let by_name = |name: &str| -> &LayoutEntryRef {
        grp.items
            .iter()
            .find(|e| row.items[e.item_index].item == name)
            .unwrap_or_else(|| panic!("missing entry {name:?}"))
    };

    // (a) One place, differing shares.
    let one_diff = by_name("one_diff");
    assert_eq!(row.items[one_diff.item_index].share_text, "0.85");
    assert!(one_diff.items.is_empty());
    assert_eq!(one_diff.members.len(), 3);
    assert_eq!(one_diff.members[0], one_diff.item_index);
    assert_eq!(row.items[one_diff.members[1]].share_text, "0.50");
    assert_eq!(row.items[one_diff.members[2]].share_text, "0.30");
    assert_eq!(one_diff.count_text, "\u{d7} 3");
    assert_eq!(
        one_diff.count_tip,
        "3 entries at one place, largest share shown"
    );
    assert_eq!(one_diff.open_label, "");
    assert_eq!(one_diff.close_label, "");
    assert!(one_diff.union_focus.is_none());

    // (b) One place, identical shares.
    let one_same = by_name("one_same");
    assert_eq!(row.items[one_same.item_index].share_text, "0.40");
    assert!(one_same.items.is_empty());
    assert_eq!(one_same.members.len(), 2);
    assert_eq!(one_same.members[0], one_same.item_index);
    assert_eq!(one_same.count_text, "\u{d7} 2");
    assert_eq!(
        one_same.count_tip,
        "2 entries that read alike, at one place"
    );
    assert_eq!(one_same.open_label, "");
    assert_eq!(one_same.close_label, "");
    assert!(one_same.union_focus.is_none());

    // (b2) One place, unheld.
    let one_unheld = by_name("one_unheld");
    assert!(one_unheld.items.is_empty());
    assert_eq!(one_unheld.members.len(), 2);
    assert_eq!(one_unheld.count_text, "\u{d7} 2");
    assert_eq!(
        one_unheld.count_tip,
        "2 entries that read alike, at one place"
    );
    assert_eq!(one_unheld.open_label, "");
    assert!(one_unheld.union_focus.is_none());

    // (c) Each member its own place -> "show 3 entries", 3 place rows.
    let each_own = by_name("each_own");
    assert!(each_own.members.is_empty());
    assert_eq!(each_own.items.len(), 3);
    assert_eq!(each_own.count_text, "\u{d7} 3");
    assert_eq!(each_own.count_tip, "3 entries that read alike");
    assert_eq!(each_own.open_label, "show 3 entries");
    assert_eq!(each_own.close_label, "hide");
    assert_eq!(each_own.union_focus.as_ref().unwrap().boxes.len(), 3);
    for place_row in &each_own.items {
        assert!(!place_row.place_tag.is_empty());
        assert!(place_row.members.is_empty());
        assert_eq!(place_row.count_text, "");
        assert_eq!(place_row.count_tip, "");
    }

    // (d) Mixed fold: 5 members merged into 3 places in first-appearance order.
    let mixed = by_name("mixed");
    assert_eq!(row.items[mixed.item_index].share_text, "0.90");
    assert!(mixed.members.is_empty());
    assert_eq!(mixed.items.len(), 3);
    assert_eq!(mixed.count_text, "\u{d7} 5");
    assert_eq!(mixed.count_tip, "5 entries that read alike");
    assert_eq!(mixed.open_label, "show 3 places");
    assert_eq!(mixed.close_label, "hide");
    let mixed_uf = mixed.union_focus.as_ref().expect("union_focus present");
    assert_eq!(mixed_uf.devices, vec!["M10", "M11", "M12"]);

    // Place 0 (M10): 2 members with differing shares (0.90, 0.45).
    let p0 = &mixed.items[0];
    assert_eq!(p0.place_tag, "M10");
    assert_eq!(row.items[p0.item_index].share_text, "0.90");
    assert_eq!(p0.members.len(), 2);
    assert_eq!(p0.members[0], p0.item_index);
    assert_eq!(row.items[p0.members[1]].share_text, "0.45");
    assert_eq!(p0.count_text, "\u{d7} 2");
    assert_eq!(p0.count_tip, "2 entries at one place, largest share shown");

    // Place 1 (M11): 2 members with identical share (0.65, 0.65).
    let p1 = &mixed.items[1];
    assert_eq!(p1.place_tag, "M11");
    assert_eq!(row.items[p1.item_index].share_text, "0.65");
    assert_eq!(p1.members.len(), 2);
    assert_eq!(p1.members[0], p1.item_index);
    assert_eq!(p1.count_text, "\u{d7} 2");
    assert_eq!(p1.count_tip, "2 entries that read alike, at one place");

    // Place 2 (M12): single member -> no count badge or member list.
    let p2 = &mixed.items[2];
    assert_eq!(p2.place_tag, "M12");
    assert_eq!(row.items[p2.item_index].share_text, "0.25");
    assert!(p2.members.is_empty());
    assert_eq!(p2.count_text, "");
    assert_eq!(p2.count_tip, "");

    // Bijection: every item in `row.items` maps to exactly one row/place.
    let mut mapped: Vec<usize> = Vec::new();
    for entry in &grp.items {
        if !entry.items.is_empty() {
            assert!(entry.members.is_empty());
            for place_row in &entry.items {
                if !place_row.members.is_empty() {
                    mapped.extend_from_slice(&place_row.members);
                } else {
                    mapped.push(place_row.item_index);
                }
            }
        } else if !entry.members.is_empty() {
            mapped.extend_from_slice(&entry.members);
        } else {
            mapped.push(entry.item_index);
        }
    }
    mapped.sort_unstable();
    let expected: Vec<usize> = (0..row.items.len()).collect();
    assert_eq!(mapped, expected, "every member maps to exactly one row");

    // Serialized JSON omits `items`, `open_label`, `close_label`, `union_focus`
    // on one-place folds, and omits `members`/`count_*` on single place rows.
    let json = serde_json::to_value(&model).expect("serialize");
    let entries_json = json["layout_groups"]["within"][0]["items"]
        .as_array()
        .unwrap();
    let find_json = |name: &str| {
        entries_json
            .iter()
            .find(|e| {
                let idx = usize::try_from(e["item_index"].as_u64().unwrap()).unwrap();
                row.items[idx].item == name
            })
            .unwrap()
    };
    let one_diff_j = find_json("one_diff");
    for k in ["items", "open_label", "close_label", "union_focus"] {
        assert!(
            one_diff_j.get(k).is_none(),
            "one-place fold must omit {k:?} from JSON"
        );
    }
    assert_eq!(one_diff_j["members"].as_array().unwrap().len(), 3);

    let each_own_j = find_json("each_own");
    assert!(each_own_j.get("members").is_none());
    assert!(each_own_j["union_focus"].is_object());
    for m in each_own_j["items"].as_array().unwrap() {
        for k in ["members", "count_text", "count_tip"] {
            assert!(
                m.get(k).is_none(),
                "single-member place row must omit {k:?}"
            );
        }
    }
}

#[test]
fn serialized_json_omits_unread_and_default_fields() {
    use signoff_table_rust_proto::ledare::signoff::table::{
        Acceptance, AcceptedItem, Bound, CheckedBy, HeldEstimate, LeftOut, Purpose, Resting,
        Sentence, held_estimate, left_out, resting, sentence,
    };

    let line = Line {
        key: "em".to_owned(),
        check: "Electromigration".to_owned(),
        basis: Basis::RULE.into(),
        rating: Rating::NOT_OK.into(),
        resting: "against Ledare's rough estimate".to_owned(),
        rests_on: vec![Resting {
            words: "against Ledare's rough estimate".to_owned(),
            kind: resting::Kind::AGAINST_ESTIMATE.into(),
            holds: "m1".to_owned(),
            estimate: "em_m1".to_owned(),
            ..Resting::default()
        }],
        against_estimate: true,
        rests_on_figure: true,
        joined: true,
        by: "Current density check".to_owned(),
        sentences: vec![
            Sentence {
                words: "Worst 1.2 of its figure, `vdd: m1`".to_owned(),
                of: Some(sentence::Of::Worst(Box::new(
                    signoff_table_rust_proto::ledare::signoff::table::Worst {
                        ratio_words: "1.2 of its figure".to_owned(),
                        items: vec!["vdd: m1".to_owned()],
                        ..Default::default()
                    },
                ))),
                ..Sentence::default()
            },
            Sentence {
                words: "Block accepts `vdd: m1`: power rail".to_owned(),
                of: Some(sentence::Of::Acceptance(Box::new(Acceptance {
                    statement: "known_violation".to_owned(),
                    why: "power rail".to_owned(),
                    count: 1,
                    items: vec![AcceptedItem {
                        item: "vdd: m1".to_owned(),
                        bound_words: "at most 1.5 of figure".to_owned(),
                        detail: "m1".to_owned(),
                        cuts: 1,
                        path: "X1".to_owned(),
                        why: "wide rail".to_owned(),
                        ..Default::default()
                    }],
                    ..Default::default()
                }))),
                ..Sentence::default()
            },
            Sentence {
                words: "`vss` left out: tie-off".to_owned(),
                of: Some(sentence::Of::LeftOut(Box::new(LeftOut {
                    what: vec!["vss".to_owned()],
                    why: "tie-off".to_owned(),
                    whose: left_out::Whose::BLOCK.into(),
                    ..Default::default()
                }))),
                ..Default::default()
            },
        ],
        checked_by: MessageField::some(CheckedBy {
            kind: "foundry".to_owned(),
            inventory: "12 wires".to_owned(),
            purposes: vec![Purpose {
                words: "reliability".to_owned(),
                package_reading: true,
                ..Default::default()
            }],
            estimates: vec![HeldEstimate {
                estimate: "em_m1".to_owned(),
                holds: "m1".to_owned(),
                taken: held_estimate::Taken::AS_LEDARES.into(),
                firmness: "rough".to_owned(),
                basis: "literature".to_owned(),
                source: "handbook".to_owned(),
                missing: "PDK omits".to_owned(),
                why: "conservative".to_owned(),
                ..Default::default()
            }],
            ..Default::default()
        }),
        items: vec![
            Item {
                item: "vdd: m1".to_owned(),
                quantity: "current density".to_owned(),
                role: "worst".to_owned(),
                held: true,
                over: true,
                least: false,
                value: 1.2,
                limit: 1.0,
                ratio: 1.2,
                unit: "mA/um".to_owned(),
                accepted_by: "known_violation".to_owned(),
                acceptance: Some(1),
                bound: Bound::RATIO.into(),
                at_most: Some(1.5),
                bound_words: "at most 1.5 of figure".to_owned(),
                counts: "wires".to_owned(),
                estimate: "em_m1".to_owned(),
                places: vec![Place {
                    nets: vec!["vdd".to_owned()],
                    layer: "m1".to_owned(),
                    ..Default::default()
                }],
                ..Default::default()
            },
            Item {
                item: "unplaced: m2".to_owned(),
                held: false,
                over: true,
                detail: "no place".to_owned(),
                ..Default::default()
            },
        ],
        ..Default::default()
    };

    let table = SignoffTable {
        block: "//blocks/demo:demo".to_owned(),
        processes: vec![ProcessTable {
            pdk: "sky130A".to_owned(),
            parts: vec![Part {
                basis: Basis::RULE.into(),
                lines: vec![line],
                ..Part::default()
            }],
            ..ProcessTable::default()
        }],
        ..SignoffTable::default()
    };
    let model = build_with_layout(&table, &table.processes[0], None, true).unwrap();
    // Rust model still keeps internal / Rust-read fields intact.
    assert_eq!(model.pdk, "sky130A");
    assert_eq!(model.parts[0].rows[0].items[0].places.len(), 1);
    assert_eq!(model.parts[0].rows[0].items[0].bound, "ratio");
    assert_eq!(model.layout_unplaced.as_ref().unwrap().total, 1);

    let json = serde_json::to_value(&model).expect("serialize PageModel");

    // Unread PageModel fields omitted.
    for k in [
        "block",
        "block_label",
        "pdk",
        "probe_group",
        "has_own_transients",
        "has_notes",
        "has_subsets",
        "left_out_ok",
        "unimplemented",
    ] {
        assert!(json.get(k).is_none(), "PageModel.{k} must not serialize");
    }

    let row = &json["parts"][0]["rows"][0];
    for k in [
        "rating_class",
        "subset_clause",
        "resting",
        "folded",
        "held_to",
        "summary_over_count",
        "summary_unaccepted_count",
        "summary_over_text",
        "summary_words",
        "summary_plain",
        "unjoined_result",
        "failures",
        "unfinishing",
        "notes",
        "deck_lines",
    ] {
        assert!(row.get(k).is_none(), "RowModel.{k} must not serialize");
    }

    // ShareSummary keeps only caption_text, caption_class (when non-empty), and strip.
    let share = &row["share"];
    for k in [
        "max_share",
        "infinite",
        "max_share_text",
        "held_count",
        "items_text",
        "over_count",
        "over_accepted_count",
        "over_unaccepted_count",
        "over_text",
        "past_one_text",
        "accepted_count",
        "item_count",
    ] {
        assert!(
            share.get(k).is_none(),
            "ShareSummary.{k} must not serialize"
        );
    }
    assert!(share["strip"].is_object());

    // WorstModel omits `items` and zero/empty more_* fields.
    let worst = &row["worst"];
    for k in ["items", "more_count", "more_text", "more_tip"] {
        assert!(worst.get(k).is_none(), "WorstModel.{k} must not serialize");
    }

    // RestingModel keeps only `words`.
    for k in ["kind", "holds", "estimate"] {
        assert!(
            row["rests_on"][0].get(k).is_none(),
            "RestingModel.{k} must not serialize"
        );
    }

    // AcceptanceModel and AcceptedItemModel keep only rendered fields.
    for k in ["statement", "count", "counted"] {
        assert!(
            row["acceptances"][0].get(k).is_none(),
            "AcceptanceModel.{k} must not serialize"
        );
    }
    for k in ["bound_words", "detail", "cuts", "path", "why"] {
        assert!(
            row["acceptances"][0]["items"][0].get(k).is_none(),
            "AcceptedItemModel.{k} must not serialize"
        );
    }

    // LeftOutModel keeps only `words` and `whose`.
    for k in ["what", "why"] {
        assert!(
            row["left_out"][0].get(k).is_none(),
            "LeftOutModel.{k} must not serialize"
        );
    }

    // CheckedByModel / PurposeModel / EstimateModel omit unread fields.
    assert!(row["checked_by"].get("inventory").is_none());
    assert!(row["checked_by"].get("chips").is_none());
    for k in ["words", "package_reading"] {
        assert!(row["checked_by"]["purposes"][0].get(k).is_none());
    }
    for k in [
        "holds",
        "taken",
        "firmness",
        "basis",
        "source",
        "missing",
        "why",
        "figures_text",
    ] {
        assert!(row["checked_by"]["estimates"][0].get(k).is_none());
    }

    // ItemModel omits every unread field (`places`, `quantity`, `role`, `least`,
    // `share`, `infinite`, `accepted_by`, `bound`, `at_most`, `counts`, `estimate`)
    // as well as default/empty values (`share_text: "—"` on unheld items, `false` flags).
    let held_item = &row["items"][0];
    for k in [
        "places",
        "quantity",
        "role",
        "least",
        "share",
        "infinite",
        "accepted_by",
        "bound",
        "at_most",
        "counts",
        "estimate",
        "whole_text",
        "unchecked_text",
        "note_text",
        "note_plain",
        "where_text",
        "detail",
        "accepted_as",
        "places_cap_text",
        "places_cap_short",
        "places_variant_text",
        "places_variant_short",
    ] {
        assert!(
            held_item.get(k).is_none(),
            "ItemModel.{k} must not serialize"
        );
    }
    assert_eq!(
        held_item["places_first"].as_str(),
        Some("net vdd, layer m1")
    );

    let unheld_item = &row["items"][1];
    for k in [
        "held",
        "share_text",
        "value_limit_text",
        "accepted_flag",
        "strip",
        "focus",
    ] {
        assert!(
            unheld_item.get(k).is_none(),
            "unheld ItemModel.{k} must not serialize"
        );
    }

    // LayoutGroupModel and UnplacedSummaryModel omit unread counts.
    let sgrp = &json["layout_groups"]["shortfalls"][0];
    for k in ["over_count", "over_accepted_count", "over_unaccepted_count"] {
        assert!(
            sgrp.get(k).is_none(),
            "LayoutGroupModel.{k} must not serialize"
        );
    }
    assert!(json["layout_groups"].get("within").is_none());
    assert!(json["layout_unplaced"].get("total").is_none());
}

#[test]
fn capped_places_in_all_words_item_box_and_layout_entry_without_family_rules() {
    use signoff_table_rust_proto::ledare::signoff::table::Box as BoxNm;

    let make_boxes = |n: usize| -> Vec<Place> {
        (0..n)
            .map(|i| {
                let x = i64::try_from(i).unwrap() * 100;
                Place {
                    box_nm: MessageField::some(BoxNm {
                        x0: x,
                        y0: 0,
                        x1: x + 50,
                        y1: 50,
                        ..BoxNm::default()
                    }),
                    ..Place::default()
                }
            })
            .collect()
    };

    let line = make_line(
        "deck_rule",
        "Antenna",
        Basis::RULE,
        Rating::NOT_OK,
        vec![
            // Capped: 100 carried of 1,234 in all.
            Item {
                item: ".met1.1".to_owned(),
                role: "rule".to_owned(),
                over: true,
                places: make_boxes(100),
                places_in_all: 1234,
                ..Item::default()
            },
            // Uncapped (`places_in_all == 0`): no cap wording serialized.
            Item {
                item: ".met2.1".to_owned(),
                role: "rule".to_owned(),
                over: true,
                places: make_boxes(5),
                places_in_all: 0,
                ..Item::default()
            },
            // Equal (`places_in_all == places.len()`): treated as uncapped.
            Item {
                item: ".met3.1".to_owned(),
                role: "rule".to_owned(),
                over: true,
                places: make_boxes(5),
                places_in_all: 5,
                ..Item::default()
            },
        ],
        vec![],
    );
    let table = SignoffTable {
        block: "//blocks/demo:demo".to_owned(),
        processes: vec![ProcessTable {
            pdk: "sky130A".to_owned(),
            parts: vec![Part {
                basis: Basis::RULE.into(),
                lines: vec![line],
                ..Part::default()
            }],
            ..ProcessTable::default()
        }],
        ..SignoffTable::default()
    };

    let model = build_with_layout(&table, &table.processes[0], None, true).unwrap();
    let items = &model.parts[0].rows[0].items;
    let capped = &items[0];
    assert_eq!(capped.places.len(), 100);
    assert_eq!(capped.places_more_count, 97);
    assert_eq!(capped.places_more_label, "and 97 more");
    assert_eq!(capped.places_less_label, "the first 3");
    assert_eq!(
        capped.places_cap_text,
        "the data carries only the first 100 of 1,234 places"
    );
    assert_eq!(
        capped.places_cap_short,
        "lights the first 100 of 1,234 places"
    );
    assert_eq!(capped.focus.as_ref().unwrap().boxes.len(), 100);

    // Uncapped and equal items emit no cap strings and omit the keys in JSON.
    for other in [&items[1], &items[2]] {
        assert_eq!(other.places_cap_text, "");
        assert_eq!(other.places_cap_short, "");
    }
    let json = serde_json::to_value(&model).expect("serialize");
    let j_items = json["parts"][0]["rows"][0]["items"].as_array().unwrap();
    assert_eq!(
        j_items[0]["places_cap_text"].as_str(),
        Some("the data carries only the first 100 of 1,234 places")
    );
    assert_eq!(
        j_items[0]["places_cap_short"].as_str(),
        Some("lights the first 100 of 1,234 places")
    );
    assert!(j_items[1].get("places_cap_text").is_none());
    assert!(j_items[1].get("places_cap_short").is_none());
    assert!(j_items[2].get("places_cap_text").is_none());
    assert!(j_items[2].get("places_cap_short").is_none());
}

#[test]
fn variant_places_word_each_place_item_sentence_layout_short_and_capped_forms() {
    use signoff_table_rust_proto::ledare::signoff::table::Box as BoxNm;

    let plain_box = |x0: i64, y0: i64, x1: i64, y1: i64| Place {
        box_nm: MessageField::some(BoxNm {
            x0,
            y0,
            x1,
            y1,
            ..BoxNm::default()
        }),
        ..Place::default()
    };
    let variant_box = |x0: i64, y0: i64, x1: i64, y1: i64, cell: &str, variant: &str| Place {
        box_nm: MessageField::some(BoxNm {
            x0,
            y0,
            x1,
            y1,
            ..BoxNm::default()
        }),
        variant_cell: cell.to_owned(),
        variant: variant.to_owned(),
        ..Place::default()
    };

    let mut capped_places: Vec<Place> = (0..100i64)
        .map(|i| plain_box(i * 100, 0, i * 100 + 50, 50))
        .collect();
    capped_places[0] = variant_box(0, 0, 50, 50, "CHILD", "r0");
    capped_places[1] = variant_box(100, 0, 150, 50, "CHILD", "m90");

    let line = make_line(
        "drc",
        "DRC",
        Basis::RULE,
        Rating::NOT_OK,
        vec![
            // 0. Plain box without variant fields: unchanged, variant keys omitted.
            Item {
                item: "plain".to_owned(),
                over: true,
                places: vec![plain_box(17000, 2000, 19000, 2100)],
                ..Item::default()
            },
            // 1. One place, a variant's (singular).
            Item {
                item: "one_of_one".to_owned(),
                over: true,
                places: vec![variant_box(17000, 2000, 19000, 2100, "CHILD", "m90")],
                ..Item::default()
            },
            // 2. Several places, one a variant's (1 of 3).
            Item {
                item: "one_of_three".to_owned(),
                over: true,
                places: vec![
                    variant_box(17000, 2000, 19000, 2100, "CHILD", "m90"),
                    plain_box(1000, 2000, 3000, 2100),
                    plain_box(5000, 2000, 6000, 2100),
                ],
                ..Item::default()
            },
            // 3. Several places, all variants' (2 of 2).
            Item {
                item: "all_two".to_owned(),
                over: true,
                places: vec![
                    variant_box(1000, 2000, 3000, 2100, "CHILD", "r0"),
                    variant_box(17000, 2000, 19000, 2100, "CHILD", "m90"),
                ],
                ..Item::default()
            },
            // 4. Several places, some (>1, <n) variants' (2 of 5, folded past 3).
            Item {
                item: "two_of_five".to_owned(),
                over: true,
                places: vec![
                    plain_box(0, 0, 50, 50),
                    plain_box(100, 0, 150, 50),
                    plain_box(200, 0, 250, 50),
                    variant_box(300, 0, 350, 50, "cdac", "1"),
                    variant_box(400, 0, 450, 50, "cdac", "r90"),
                ],
                ..Item::default()
            },
            // 5. Capped (100 of 1,234) with 2 variant boxes among the 100 carried.
            Item {
                item: "capped_two".to_owned(),
                over: true,
                places: capped_places,
                places_in_all: 1234,
                ..Item::default()
            },
            // 6. Variant place with role and negative coordinates.
            Item {
                item: "with_role".to_owned(),
                over: true,
                places: vec![Place {
                    role: "gate".to_owned(),
                    box_nm: MessageField::some(BoxNm {
                        x0: -915,
                        y0: 950,
                        x1: -685,
                        y1: 1870,
                        ..BoxNm::default()
                    }),
                    variant_cell: "cdac".to_owned(),
                    variant: "1".to_owned(),
                    ..Place::default()
                }],
                ..Item::default()
            },
            // 7. Defensive: only one of variant_cell / variant set -> treated as non-variant.
            Item {
                item: "half_set".to_owned(),
                over: true,
                places: vec![Place {
                    box_nm: MessageField::some(BoxNm {
                        x0: 100,
                        y0: 200,
                        x1: 300,
                        y1: 400,
                        ..BoxNm::default()
                    }),
                    variant_cell: "CHILD".to_owned(),
                    ..Place::default()
                }],
                ..Item::default()
            },
        ],
        vec![],
    );
    let table = SignoffTable {
        block: "//blocks/demo:demo".to_owned(),
        processes: vec![ProcessTable {
            pdk: "gf180mcuD".to_owned(),
            parts: vec![Part {
                basis: Basis::RULE.into(),
                lines: vec![line],
                ..Part::default()
            }],
            ..ProcessTable::default()
        }],
        ..SignoffTable::default()
    };

    let model = build_with_layout(&table, &table.processes[0], None, true).unwrap();
    let items = &model.parts[0].rows[0].items;

    // 0. Plain box: unchanged.
    assert_eq!(items[0].places, vec!["(17000, 2000) to (19000, 2100) nm"]);
    assert_eq!(items[0].places_variant_text, "");
    assert_eq!(items[0].places_variant_short, "");

    // 1. One place, a variant's.
    assert_eq!(
        items[1].places_first,
        "(17000, 2000) to (19000, 2100) nm, at one placement of CHILD's variant m90"
    );
    assert_eq!(
        items[1].places_variant_text,
        "this box is at one placement of a cell's variant; the marker is at every placement of the variant, which may be placed elsewhere too"
    );
    assert_eq!(
        items[1].places_variant_short,
        "its box is at one placement of a cell's variant"
    );
    // Highlight on the layout still takes the top-cell box unchanged.
    assert_eq!(
        items[1].focus.as_ref().unwrap().boxes,
        vec![[17000, 2000, 19000, 2100]]
    );
    assert!(items[1].focus.as_ref().unwrap().cell_boxes.is_empty());

    // 2. Several places, 1 a variant's.
    assert_eq!(
        items[2].places_variant_text,
        "1 of these 3 boxes is at one placement of a cell's variant; its marker is at every placement of the variant, which may be placed elsewhere too"
    );
    assert_eq!(
        items[2].places_variant_short,
        "1 of 3 boxes is at one placement of a cell's variant"
    );

    // 3. Several places, all variants'.
    assert_eq!(
        items[3].places_first,
        "(1000, 2000) to (3000, 2100) nm, at one placement of CHILD's variant r0; \
         (17000, 2000) to (19000, 2100) nm, at one placement of CHILD's variant m90"
    );
    assert_eq!(
        items[3].places_variant_text,
        "each of these 2 boxes is at one placement of a cell's variant; a box's marker is at every placement of its variant, which may be placed elsewhere too"
    );
    assert_eq!(
        items[3].places_variant_short,
        "2 boxes are each at one placement of a cell's variant"
    );

    // 4. Several places, 2 of 5 variants' (hidden in places_rest behind "and 2 more").
    assert_eq!(items[4].places_more_count, 2);
    assert_eq!(
        items[4].places_rest,
        "(300, 0) to (350, 50) nm, at one placement of cdac's variant 1; \
         (400, 0) to (450, 50) nm, at one placement of cdac's variant r90"
    );
    assert_eq!(
        items[4].places_variant_text,
        "2 of these 5 boxes are each at one placement of a cell's variant; a box's marker is at every placement of its variant, which may be placed elsewhere too"
    );
    assert_eq!(
        items[4].places_variant_short,
        "2 of 5 boxes are each at one placement of a cell's variant"
    );

    // 5. Capped + variant together.
    assert_eq!(
        items[5].places_cap_text,
        "the data carries only the first 100 of 1,234 places"
    );
    assert_eq!(
        items[5].places_cap_short,
        "lights the first 100 of 1,234 places"
    );
    assert_eq!(
        items[5].places_variant_text,
        "2 of these 100 boxes are each at one placement of a cell's variant; a box's marker is at every placement of its variant, which may be placed elsewhere too"
    );
    assert_eq!(
        items[5].places_variant_short,
        "2 of 100 boxes are each at one placement of a cell's variant"
    );
    assert_eq!(items[5].focus.as_ref().unwrap().boxes.len(), 100);

    // 6. Role + negative coordinates.
    assert_eq!(
        items[6].places_first,
        "gate: (\u{2212}915, 950) to (\u{2212}685, 1870) nm, at one placement of cdac's variant 1"
    );

    // 7. Half-set variant fields stay plain.
    assert_eq!(items[7].places_first, "(100, 200) to (300, 400) nm");
    assert_eq!(items[7].places_variant_text, "");
    assert_eq!(items[7].places_variant_short, "");

    // JSON serialization: omitted where empty, present where non-empty.
    let json = serde_json::to_value(&model).expect("serialize");
    let j_items = json["parts"][0]["rows"][0]["items"].as_array().unwrap();
    assert!(j_items[0].get("places_variant_text").is_none());
    assert!(j_items[0].get("places_variant_short").is_none());
    assert!(j_items[7].get("places_variant_text").is_none());
    assert!(j_items[7].get("places_variant_short").is_none());
    assert_eq!(
        j_items[1]["places_variant_text"].as_str(),
        Some(items[1].places_variant_text.as_str())
    );
    assert_eq!(
        j_items[1]["places_variant_short"].as_str(),
        Some("its box is at one placement of a cell's variant")
    );
    assert_eq!(
        j_items[5]["places_cap_short"].as_str(),
        Some("lights the first 100 of 1,234 places")
    );
    assert_eq!(
        j_items[5]["places_variant_short"].as_str(),
        Some("2 of 100 boxes are each at one placement of a cell's variant")
    );
}

#[test]
fn layout_within_keeps_apart_entries_that_differ_in_variant_places_words() {
    use signoff_table_rust_proto::ledare::signoff::table::Box as BoxNm;

    let plain_box = |x: i64| Place {
        box_nm: MessageField::some(BoxNm {
            x0: x,
            y0: 0,
            x1: x + 100,
            y1: 100,
            ..BoxNm::default()
        }),
        ..Place::default()
    };
    let variant_box = |x: i64, var: &str| Place {
        box_nm: MessageField::some(BoxNm {
            x0: x,
            y0: 0,
            x1: x + 100,
            y1: 100,
            ..BoxNm::default()
        }),
        variant_cell: "CHILD".to_owned(),
        variant: var.to_owned(),
        ..Place::default()
    };
    let make = |places: Vec<Place>| Item {
        item: "M1.1".to_owned(),
        over: false,
        places,
        ..Item::default()
    };
    let line = make_line(
        "drc",
        "DRC",
        Basis::RULE,
        Rating::OK,
        vec![
            // Plain box -> no variant note.
            make(vec![plain_box(0)]),
            // Two entries with "its box is at one placement of a cell's variant" -> fold together.
            make(vec![variant_box(200, "r0")]),
            make(vec![variant_box(400, "m90")]),
            // Entry with "2 boxes are each at one placement of a cell's variant" -> stays separate.
            make(vec![variant_box(600, "r0"), variant_box(800, "m90")]),
        ],
        vec![],
    );
    let table = SignoffTable {
        block: "//blocks/demo:demo".to_owned(),
        processes: vec![ProcessTable {
            pdk: "gf180mcuD".to_owned(),
            parts: vec![Part {
                basis: Basis::RULE.into(),
                lines: vec![line],
                ..Part::default()
            }],
            ..ProcessTable::default()
        }],
        ..SignoffTable::default()
    };

    let model = build_with_layout(&table, &table.processes[0], None, true).unwrap();
    let lg = model.layout_groups.as_ref().expect("layout_groups");
    let group = &lg.within[0];
    let row = &model.parts[group.part_index].rows[group.row_index];
    assert_eq!(group.item_count, 4);
    let rows: Vec<(String, usize, usize)> = group
        .items
        .iter()
        .map(|e| {
            let it = &row.items[e.item_index];
            (
                it.places_variant_short.clone(),
                e.items.len(),
                e.members.len(),
            )
        })
        .collect();
    assert_eq!(rows.len(), 3, "{rows:?}");
    assert!(rows.contains(&(String::new(), 0, 0)), "{rows:?}");
    assert!(
        rows.contains(&(
            "its box is at one placement of a cell's variant".to_owned(),
            2,
            0
        )),
        "{rows:?}"
    );
    assert!(
        rows.contains(&(
            "2 boxes are each at one placement of a cell's variant".to_owned(),
            0,
            0
        )),
        "{rows:?}"
    );
}

#[test]
fn unimplemented_entries_map_into_page_model_and_serialize_when_present() {
    use signoff_table_rust_proto::ledare::signoff::table::UnimplementedEntry;

    let table = SignoffTable {
        target: "//blocks/demo:demo_signoff_table".to_owned(),
        block: "//blocks/demo:demo".to_owned(),
        processes: vec![ProcessTable {
            pdk: "sky130A".to_owned(),
            parts: vec![Part {
                basis: Basis::RULE.into(),
                lines: vec![],
                ..Part::default()
            }],
            unimplemented: vec![
                UnimplementedEntry {
                    key: "aging".to_owned(),
                    check: "Aging".to_owned(),
                    reason: "No `TDDB` model published".to_owned(),
                    ..UnimplementedEntry::default()
                },
                UnimplementedEntry {
                    key: "self_heating".to_owned(),
                    check: "Self-heating".to_owned(),
                    reason: "No thermal resistances".to_owned(),
                    ..UnimplementedEntry::default()
                },
            ],
            ..ProcessTable::default()
        }],
        ..SignoffTable::default()
    };

    let model = build(&table, &table.processes[0], None).unwrap();
    assert_eq!(model.unimplemented.len(), 2);
    assert_eq!(model.unimplemented[0].key, "aging");
    assert_eq!(model.unimplemented[0].check, "Aging");
    assert_eq!(model.unimplemented[0].reason.0.len(), 3);
    assert!(model.unimplemented[0].reason.0[1].code);
    assert_eq!(model.unimplemented[0].reason.0[1].text, "TDDB");
    assert_eq!(model.unimplemented[1].key, "self_heating");
    assert_eq!(model.unimplemented[1].check, "Self-heating");

    let json = serde_json::to_value(&model).expect("serialize");
    let arr = json["unimplemented"]
        .as_array()
        .expect("unimplemented serialized");
    assert_eq!(arr.len(), 2);
    assert_eq!(arr[0]["key"], "aging");
    assert_eq!(arr[0]["check"], "Aging");
}

#[test]
fn inherited_sentence_and_items_map_into_page_model_cleanly() {
    use signoff_table_rust_proto::ledare::signoff::table::{Inherited, Place};

    let inherited_line = make_line(
        "redundant_cuts",
        "Redundant cuts",
        Basis::GUIDELINE,
        Rating::NOT_FOLLOWED,
        vec![Item {
            item: "vdd: via1".to_owned(),
            held: true,
            value: 2.0,
            limit: 1.0,
            ratio: 2.0,
            over: true,
            accepted_by: "inherited".to_owned(),
            accepted: "child's pin".to_owned(),
            places: vec![Place {
                cell: "X1".to_owned(),
                child: "//blocks/inverter:inverter".to_owned(),
                ..Place::default()
            }],
            ..Item::default()
        }],
        vec![Sentence {
            words: "Inherits from [`//blocks/inverter:inverter`](../inverter/inverter_signoff.md) (X1, X2), as its own sign-off judges them: 2 findings".to_owned(),
            of: Some(sentence::Of::Inherited(Box::new(Inherited {
                target: "//blocks/inverter:inverter".to_owned(),
                instances: vec!["X1".to_owned(), "X2".to_owned()],
                count: 2,
                table: "../inverter/inverter_signoff.md".to_owned(),
                ..Inherited::default()
            }))),
            ..Sentence::default()
        }],
    );

    let table = SignoffTable {
        target: "//blocks/buffer:buffer_signoff_table".to_owned(),
        block: "//blocks/buffer:buffer".to_owned(),
        processes: vec![ProcessTable {
            pdk: "gf180mcuD".to_owned(),
            parts: vec![Part {
                basis: Basis::GUIDELINE.into(),
                lines: vec![inherited_line],
                ..Part::default()
            }],
            ..ProcessTable::default()
        }],
        ..SignoffTable::default()
    };

    let model = build(&table, &table.processes[0], None).unwrap();
    assert!(model.has_inherited);
    let row = &model.parts[0].rows[0];
    assert_eq!(row.items[0].accepted_by, "inherited");
    assert_eq!(row.items[0].accepted_label, "inherited");
    assert_eq!(
        row.items[0].places_first,
        "cell X1 (//blocks/inverter:inverter)"
    );
    assert_eq!(
        row.share.as_ref().unwrap().over_unaccepted_count,
        0,
        "inherited shortfall must not count as unaccepted"
    );
    // Clean display without raw markdown link brackets `[...](...)`.
    let note_text: String = row.notes[0].0.iter().map(|s| s.text.as_str()).collect();
    assert!(
        !note_text.contains("](") && note_text.contains("//blocks/inverter:inverter"),
        "inherited note must render clean RichText without markdown link syntax: {note_text:?}"
    );
    assert!(
        row.notes[0]
            .0
            .iter()
            .any(|s| s.code && s.text == "//blocks/inverter:inverter"),
        "child target must be code-styled: {:?}",
        row.notes[0].0
    );
}

#[test]
fn mixed_failing_line_with_inherited_sentence_shows_legend_and_links_item() {
    use signoff_table_rust_proto::ledare::signoff::table::{Failure, Inherited, Place};

    let failing_mixed = make_line(
        "redundant_cuts",
        "Redundant cuts",
        Basis::GUIDELINE,
        Rating::NOT_FOLLOWED,
        vec![Item {
            item: "d: contact".to_owned(),
            quantity: "redundant_cuts".to_owned(),
            value: 1.0,
            over: true,
            accepted_by: "inherited".to_owned(),
            acceptance: Some(1),
            places: vec![Place {
                cell: "X1".to_owned(),
                child: "//blocks/leaf:leaf".to_owned(),
                ..Place::default()
            }],
            ..Item::default()
        }],
        vec![
            Sentence {
                words: "Fails: redundant_cuts: d: contact has 1 stated single cuts, not the 2"
                    .to_owned(),
                of: Some(sentence::Of::Failure(Box::new(Failure {
                    problems: vec![
                        "redundant_cuts: d: contact has 1 stated single cuts, not the 2".to_owned(),
                    ],
                    ..Failure::default()
                }))),
                ..Sentence::default()
            },
            Sentence {
                words: "Inherits from [`//blocks/leaf:leaf`](../leaf/leaf_signoff.md) (X1), as its own sign-off judges it: 1 finding".to_owned(),
                of: Some(sentence::Of::Inherited(Box::new(Inherited {
                    target: "//blocks/leaf:leaf".to_owned(),
                    instances: vec!["X1".to_owned()],
                    count: 1,
                    table: "../leaf/leaf_signoff.md".to_owned(),
                    ..Inherited::default()
                }))),
                ..Sentence::default()
            },
        ],
    );

    let table = SignoffTable {
        target: "//blocks/mixed:mixed_signoff_table".to_owned(),
        block: "//blocks/mixed:mixed".to_owned(),
        processes: vec![ProcessTable {
            pdk: "gf180mcuD".to_owned(),
            parts: vec![Part {
                basis: Basis::GUIDELINE.into(),
                lines: vec![failing_mixed],
                ..Part::default()
            }],
            ..ProcessTable::default()
        }],
        ..SignoffTable::default()
    };

    let model = build(&table, &table.processes[0], None).unwrap();
    assert!(
        model.has_inherited,
        "mixed failing line with Inherited sentence must enable the Inherited legend"
    );
    let row = &model.parts[0].rows[0];
    assert_eq!(row.failures.len(), 1);
    assert_eq!(row.notes.len(), 1);
    assert_eq!(row.items[0].accepted_label, "inherited");
    assert!(
        row.items[0]
            .accepted_reason
            .plain()
            .contains("//blocks/leaf:leaf"),
        "inherited item must link to Inherited sentence: {:?}",
        row.items[0].accepted_reason
    );
    let html = crate::render(&table, "gf180mcuD", &crate::html::Options::default(), true)
        .expect("render html");
    assert!(
        html.contains("<dt>Inherited</dt>"),
        "HTML must render Inherited legend even when only a failing line inherits"
    );
}

#[test]
fn postlayout_subset_resting_populates_row_subset_clause_and_page_flag() {
    let table = SignoffTable {
        target: "//blocks/demo:demo_signoff_table".to_owned(),
        block: "//blocks/demo:demo".to_owned(),
        processes: vec![ProcessTable {
            pdk: "sky130A".to_owned(),
            parts: vec![Part {
                basis: Basis::RULE.into(),
                lines: vec![
                    Line {
                        key: "spec".to_owned(),
                        check: "Spec".to_owned(),
                        basis: Basis::RULE.into(),
                        rating: Rating::OK.into(),
                        result: "Passed before and after layout on the conditions checked"
                            .to_owned(),
                        joined: true,
                        resting:
                            "after layout, 2 of 15 conditions (`ac`); 30 of 100 samples (`mc`)"
                                .to_owned(),
                        rests_on: vec![Resting {
                            kind: resting::Kind::POSTLAYOUT_SUBSET.into(),
                            words:
                                "after layout, 2 of 15 conditions (`ac`); 30 of 100 samples (`mc`)"
                                    .to_owned(),
                            ..Resting::default()
                        }],
                        sentences: vec![Sentence {
                            words: "Passed before and after layout on the conditions checked"
                                .to_owned(),
                            of: Some(sentence::Of::Note(Box::default())),
                            ..Sentence::default()
                        }],
                        ..Line::default()
                    },
                    Line {
                        key: "drc".to_owned(),
                        check: "DRC".to_owned(),
                        basis: Basis::RULE.into(),
                        rating: Rating::OK.into(),
                        result: "No violations".to_owned(),
                        joined: true,
                        ..Line::default()
                    },
                ],
                ..Part::default()
            }],
            ..ProcessTable::default()
        }],
        ..SignoffTable::default()
    };

    let model = build(&table, &table.processes[0], None).unwrap();
    assert!(model.has_subsets);
    let spec_row = &model.parts[0].rows[0];
    assert_eq!(
        spec_row.subset_clause.plain(),
        "after layout, 2 of 15 conditions (ac); 30 of 100 samples (mc)"
    );
    assert!(
        spec_row
            .subset_clause
            .0
            .iter()
            .any(|r| r.code && r.text == "ac")
    );
    assert!(
        spec_row
            .subset_clause
            .0
            .iter()
            .any(|r| r.code && r.text == "mc")
    );
    assert!(model.parts[0].rows[1].subset_clause.is_empty());

    let json = serde_json::to_value(&model).expect("serialize");
    assert!(json.get("has_subsets").is_none());
    assert!(json["parts"][0]["rows"][0].get("subset_clause").is_some());
    assert!(json["parts"][0]["rows"][1].get("subset_clause").is_none());
}

#[test]
fn step_3_inherited_cell_geometry_rows_map_places_focus_and_labels() {
    use signoff_table_rust_proto::ledare::signoff::table::{Inherited, Place};

    // Inherited tap_contacts substrate item (no x_um/y_um, no devices/nets -> focuses cell X1).
    let tap_line = make_line(
        "tap_contacts",
        "Tap contacts",
        Basis::RULE,
        Rating::NOT_OK,
        vec![Item {
            item: "substrate".to_owned(),
            held: true,
            value: 2.5,
            limit: 3.0,
            ratio: 1.2,
            unit: "%".to_owned(),
            least: true,
            over: true,
            accepted_by: "inherited".to_owned(),
            places: vec![Place {
                cell: "X1".to_owned(),
                child: "//blocks/leaf:leaf".to_owned(),
                ..Place::default()
            }],
            ..Item::default()
        }],
        vec![Sentence {
            words: "Inherits from [`//blocks/leaf:leaf`](../leaf/leaf_signoff.md) (X1), as its own sign-off judges it: 1 finding".to_owned(),
            of: Some(sentence::Of::Inherited(Box::new(Inherited {
                target: "//blocks/leaf:leaf".to_owned(),
                instances: vec!["X1".to_owned()],
                count: 1,
                table: "../leaf/leaf_signoff.md".to_owned(),
                ..Inherited::default()
            }))),
            ..Sentence::default()
        }],
    );

    // Mixed contact_coverage row: own accepted run + inherited child run with point.
    let cc_line = make_line(
        "contact_coverage",
        "Contact coverage",
        Basis::GUIDELINE,
        Rating::NOT_FOLLOWED,
        vec![
            Item {
                item: "vdd: diff".to_owned(),
                held: true,
                value: 0.4,
                limit: 0.305,
                ratio: 0.4 / 0.305,
                unit: "um".to_owned(),
                over: true,
                accepted_by: "guideline_decline".to_owned(),
                accepted: "parent diffusion".to_owned(),
                places: vec![Place {
                    x_um: Some(3.1),
                    y_um: Some(0.2),
                    ..Place::default()
                }],
                ..Item::default()
            },
            Item {
                item: "vdd: diff".to_owned(),
                held: true,
                value: 0.5,
                limit: 0.305,
                ratio: 0.5 / 0.305,
                unit: "um".to_owned(),
                over: true,
                accepted_by: "inherited".to_owned(),
                places: vec![Place {
                    x_um: Some(1.1),
                    y_um: Some(0.25),
                    cell: "X1".to_owned(),
                    child: "//blocks/leaf:leaf".to_owned(),
                    ..Place::default()
                }],
                ..Item::default()
            },
        ],
        vec![Sentence {
            words: "Inherits from [`//blocks/leaf:leaf`](../leaf/leaf_signoff.md) (X1), as its own sign-off judges it: 1 finding".to_owned(),
            of: Some(sentence::Of::Inherited(Box::new(Inherited {
                target: "//blocks/leaf:leaf".to_owned(),
                instances: vec!["X1".to_owned()],
                count: 1,
                table: "../leaf/leaf_signoff.md".to_owned(),
                ..Inherited::default()
            }))),
            ..Sentence::default()
        }],
    );

    let table = SignoffTable {
        target: "//blocks/top:top_signoff_table".to_owned(),
        block: "//blocks/top:top".to_owned(),
        processes: vec![ProcessTable {
            pdk: "gf180mcuD".to_owned(),
            parts: vec![
                Part {
                    basis: Basis::RULE.into(),
                    lines: vec![tap_line],
                    ..Part::default()
                },
                Part {
                    basis: Basis::GUIDELINE.into(),
                    lines: vec![cc_line],
                    ..Part::default()
                },
            ],
            ..ProcessTable::default()
        }],
        ..SignoffTable::default()
    };

    let model = build_with_layout(&table, &table.processes[0], None, true).unwrap();
    assert!(model.has_inherited);
    let tap_row = &model.parts[0].rows[0];
    assert_eq!(tap_row.items[0].accepted_label, "inherited");
    assert_eq!(
        tap_row.items[0].places_first,
        "cell X1 (//blocks/leaf:leaf)"
    );
    assert_eq!(
        tap_row.items[0]
            .focus
            .as_ref()
            .map(|f| f.devices.as_slice()),
        Some(&["X1".to_owned()][..])
    );

    let cc_row = &model.parts[1].rows[0];
    assert_eq!(cc_row.items.len(), 2);
    // Items are sorted by share descending (inherited 0.5 um before own 0.4 um).
    assert_eq!(cc_row.items[0].accepted_label, "inherited");
    assert_eq!(cc_row.items[1].accepted_label, "declined");
    assert_eq!(cc_row.share.as_ref().unwrap().over_unaccepted_count, 0);
}

#[test]
fn step_4_inherited_pool_rows_map_places_focus_and_labels() {
    use signoff_table_rust_proto::ledare::signoff::table::{Family, Inherited, Place};

    let mut hc_line = make_line(
        "hot_carriers",
        "Hot carriers",
        Basis::GUIDELINE,
        Rating::NOT_FOLLOWED,
        vec![
            Item {
                item: "X1/MN: V_DS".to_owned(),
                role: "V_DS".to_owned(),
                held: true,
                value: 2.06,
                limit: 0.975,
                ratio: 2.11,
                unit: "V".to_owned(),
                over: true,
                accepted_by: "known_violation".to_owned(),
                accepted: "worse in parent".to_owned(),
                at_most: Some(2.12),
                bound_words: "at most 2.12".to_owned(),
                places: vec![Place {
                    devices: vec!["X1/MN".to_owned()],
                    ..Place::default()
                }],
                ..Item::default()
            },
            Item {
                item: "X1/MP: V_DS".to_owned(),
                role: "V_DS".to_owned(),
                held: true,
                value: 2.01,
                limit: 0.975,
                ratio: 2.06,
                unit: "V".to_owned(),
                over: true,
                accepted_by: "inherited".to_owned(),
                acceptance: Some(0),
                places: vec![Place {
                    devices: vec!["X1/MP".to_owned()],
                    cell: "X1".to_owned(),
                    child: "//blocks/inverter:inverter".to_owned(),
                    ..Place::default()
                }],
                ..Item::default()
            },
        ],
        vec![Sentence {
            words: "Inherits from [`//blocks/inverter:inverter`](../inverter/inverter_signoff.md) (X1), as its own sign-off judges it: 1 finding".to_owned(),
            of: Some(sentence::Of::Inherited(Box::new(Inherited {
                target: "//blocks/inverter:inverter".to_owned(),
                instances: vec!["X1".to_owned()],
                count: 1,
                table: "../inverter/inverter_signoff.md".to_owned(),
                ..Inherited::default()
            }))),
            ..Sentence::default()
        }],
    );
    hc_line.family = Family::HOT_CARRIERS.into();

    let mut em_line = make_line(
        "electromigration",
        "Electromigration",
        Basis::RULE,
        Rating::NOT_OK,
        vec![Item {
            item: "sig: m1".to_owned(),
            role: "worst".to_owned(),
            held: true,
            value: 1.5,
            limit: 1.0,
            ratio: 1.5,
            unit: "mA per um".to_owned(),
            over: true,
            accepted_by: "inherited".to_owned(),
            acceptance: Some(0),
            places: vec![Place {
                nets: vec!["sig".to_owned()],
                layer: "m1".to_owned(),
                cell: "X1".to_owned(),
                child: "//blocks/child:child".to_owned(),
                x_um: Some(1.0),
                y_um: Some(2.0),
                ..Place::default()
            }],
            ..Item::default()
        }],
        vec![Sentence {
            words: "Inherits from [`//blocks/child:child`](../child/child_signoff.md) (X1), as its own sign-off judges it: 1 finding".to_owned(),
            of: Some(sentence::Of::Inherited(Box::new(Inherited {
                target: "//blocks/child:child".to_owned(),
                instances: vec!["X1".to_owned()],
                count: 1,
                table: "../child/child_signoff.md".to_owned(),
                ..Inherited::default()
            }))),
            ..Sentence::default()
        }],
    );
    em_line.family = Family::ELECTROMIGRATION.into();

    let table = SignoffTable {
        block: "//blocks/buffer:buffer".to_owned(),
        processes: vec![ProcessTable {
            pdk: "sky130A".to_owned(),
            parts: vec![
                Part {
                    basis: Basis::RULE.into(),
                    lines: vec![em_line],
                    ..Part::default()
                },
                Part {
                    basis: Basis::GUIDELINE.into(),
                    lines: vec![hc_line],
                    ..Part::default()
                },
            ],
            ..ProcessTable::default()
        }],
        ..SignoffTable::default()
    };

    let model = build_with_layout(&table, &table.processes[0], None, true).unwrap();
    assert!(model.has_inherited);
    let em_row = &model.parts[0].rows[0];
    assert_eq!(em_row.items[0].accepted_label, "inherited");
    assert_eq!(em_row.share.as_ref().unwrap().over_unaccepted_count, 0);

    let hc_row = &model.parts[1].rows[0];
    assert_eq!(hc_row.items.len(), 2);
    assert_eq!(hc_row.items[0].accepted_label, "known violation");
    assert_eq!(hc_row.items[1].accepted_label, "inherited");
    assert_eq!(hc_row.share.as_ref().unwrap().over_unaccepted_count, 0);
}

#[test]
fn step_5_inherited_package_guideline_and_g13_rows_map_places_focus_and_labels() {
    use signoff_table_rust_proto::ledare::signoff::table::{
        Box as BoxNm, Family, Inherited, Place,
    };

    let mut pkg_line = make_line(
        "DMF.1",
        "Square bus turns",
        Basis::GUIDELINE,
        Rating::NOT_FOLLOWED,
        vec![Item {
            item: "DMF.1_Metal4".to_owned(),
            detail: "block".to_owned(),
            over: true,
            accepted_by: "inherited".to_owned(),
            acceptance: Some(0),
            places: vec![Place {
                cell: "X1".to_owned(),
                child: "//blocks/child:child".to_owned(),
                box_nm: Some(BoxNm {
                    x0: 1000,
                    y0: 2000,
                    x1: 1400,
                    y1: 2400,
                    ..BoxNm::default()
                })
                .into(),
                ..Place::default()
            }],
            ..Item::default()
        }],
        vec![Sentence {
            words: "Inherits from [`//blocks/child:child`](../child/child_signoff.md) (X1), as its own sign-off judges it: 1 finding".to_owned(),
            of: Some(sentence::Of::Inherited(Box::new(Inherited {
                target: "//blocks/child:child".to_owned(),
                instances: vec!["X1".to_owned()],
                count: 1,
                table: "../child/child_signoff.md".to_owned(),
                ..Inherited::default()
            }))),
            ..Sentence::default()
        }],
    );
    pkg_line.family = Family::PACKAGE_GUIDELINE.into();

    // 3-level inherited G13 item (no top-cell box -> focuses instance XM, never child nets).
    let mut g13_line = make_line(
        "g13",
        "Relaxed metal line width",
        Basis::GUIDELINE,
        Rating::NOT_FOLLOWED,
        vec![Item {
            item: "local_clk".to_owned(),
            quantity: "m1".to_owned(),
            held: true,
            value: 230.0,
            limit: 300.0,
            ratio: 300.0 / 230.0,
            least: true,
            over: true,
            unit: "nm".to_owned(),
            accepted_by: "inherited".to_owned(),
            acceptance: Some(0),
            places: vec![Place {
                cell: "XM".to_owned(),
                child: "//blocks/mid:mid".to_owned(),
                layer: "m1".to_owned(),
                ..Place::default()
            }],
            ..Item::default()
        }],
        vec![Sentence {
            words: "Inherits from [`//blocks/mid:mid`](../mid/mid_signoff.md) (XM), as its own sign-off judges it: 1 finding".to_owned(),
            of: Some(sentence::Of::Inherited(Box::new(Inherited {
                target: "//blocks/mid:mid".to_owned(),
                instances: vec!["XM".to_owned()],
                count: 1,
                table: "../mid/mid_signoff.md".to_owned(),
                ..Inherited::default()
            }))),
            ..Sentence::default()
        }],
    );
    g13_line.family = Family::G13.into();

    let table = SignoffTable {
        block: "//blocks/top:top".to_owned(),
        processes: vec![ProcessTable {
            pdk: "gf180mcuD".to_owned(),
            parts: vec![Part {
                basis: Basis::GUIDELINE.into(),
                lines: vec![pkg_line, g13_line],
                ..Part::default()
            }],
            ..ProcessTable::default()
        }],
        ..SignoffTable::default()
    };

    let model = build_with_layout(&table, &table.processes[0], None, true).unwrap();
    assert!(model.has_inherited);
    let pkg_row = &model.parts[0].rows[0];
    assert_eq!(pkg_row.items[0].accepted_label, "inherited");
    assert_eq!(
        pkg_row.items[0].focus.as_ref().unwrap().boxes,
        vec![[1000, 2000, 1400, 2400]]
    );
    let g13_row = &model.parts[0].rows[1];
    assert_eq!(g13_row.items[0].accepted_label, "inherited");
    let g13_focus = g13_row.items[0].focus.as_ref().unwrap();
    assert_eq!(g13_focus.devices, vec!["XM"]);
    assert!(g13_focus.nets.is_empty());
}
