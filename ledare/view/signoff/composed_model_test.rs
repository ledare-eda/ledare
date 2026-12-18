// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Composed-data tests of `signoff_view::model` built strictly through
//! `signoff_table`'s own line functions (`voltages_lines`, `Slot::line`,
//! `process_table`, `render::introduction`) and gated by
//! `signoff_table::gate::consistent`. Test-only target: `signoff_view_library`
//! itself links no judging crate.

use cell_rust_proto::ledare::{Rect, RelaxedKind};
use electromigration_report_rust_proto::ledare::{
    ElectromigrationReport, LayerCurrent, NetCurrent, WireCurrent,
};
use listing::{Dict, Entry, TransientFigure};
use pdk_rust_proto::ledare::voltage_figures::Kind as VoltageKind;
use report_rust_proto::ledare::{
    G13LineFinding, SignoffFinding, SignoffReport, StatedGap, StatedGapsAlike, StatedSingleCuts,
};
use signoff_table::arguments::Block;
use signoff_table::electromigration::electromigration_line;
use signoff_table::gate::consistent;
use signoff_table::inputs::Listed;
use signoff_table::lines::Slot;
use signoff_table::relaxed::{g13_line, gaps_alike_line};
use signoff_table::render::introduction;
use signoff_table::signoff::{Section, signoff_line};
use signoff_table::symmetry::symmetry_lines;
use signoff_table::table::process_table;
use signoff_table::voltages::voltages_lines;
use signoff_table_rust_proto::ledare::signoff::table::{Line, SignoffTable, sentence};
use signoff_view::model::{CellBoxSpec, PageModel, RowModel, StripMark, build, build_with_layout};
use symmetry_report_rust_proto::ledare::{
    GroupParasitics, MemberComparison, ParasiticRule, SymmetryReport,
};
use voltages_report_rust_proto::ledare::{TimePast, VoltageCause, VoltageFinding, VoltagesReport};

const PDK: &str = "sky130A";

fn block() -> Block {
    Block {
        label: "//blocks/composed_demo:composed_demo".into(),
        ..Block::default()
    }
}

fn build_gated_model(lines: Vec<Line>) -> (SignoffTable, PageModel) {
    let slots: Vec<Slot> = lines.into_iter().map(Slot::line).collect();
    let processes = vec![process_table(PDK, &slots)];
    let table = SignoffTable {
        target: "//blocks/composed_demo:composed_demo_signoff_table".into(),
        block: block().label,
        introduction: introduction(&processes),
        processes,
        ..SignoffTable::default()
    };
    let problems = consistent(&table);
    assert!(
        problems.is_empty(),
        "composed SignoffTable failed gate::consistent:\n{}",
        problems.join("\n")
    );
    signoff_table::render::render(&table).expect("composed table renders to markdown");
    let model = build(&table, &table.processes[0], None).expect("build model");
    (table, model)
}

fn find_row<'a>(model: &'a PageModel, check: &str) -> &'a RowModel {
    model
        .parts
        .iter()
        .flat_map(|p| p.rows.iter())
        .find(|r| r.check == check)
        .unwrap_or_else(|| panic!("row {check:?} not found"))
}

fn find_line<'a>(table: &'a SignoffTable, check: &str) -> &'a Line {
    table.processes[0]
        .parts
        .iter()
        .flat_map(|p| p.lines.iter())
        .find(|l| l.check == check)
        .unwrap_or_else(|| panic!("line {check:?} not found"))
}

#[test]
fn worst_plus_n_comes_from_composed_worst_sentence_not_exact_share_grouping() {
    // 1. Six over findings whose 2-sig-fig ratios all round to "1.0" while
    //    their exact shares differ (1.046, 1.041, 1.032, 1.021, 1.012, 1.005).
    //    All are listed in `known_violations` so `voltages_lines` emits a
    //    `Worst` sentence naming all 6 items at table worst "1.0".
    let ratios = [1.046, 1.041, 1.032, 1.021, 1.012, 1.005];
    let mut terminals: Vec<VoltageFinding> = ratios
        .iter()
        .enumerate()
        .map(|(i, &ratio)| {
            let n = i + 1;
            VoltageFinding {
                item: format!("M{n}: V_GS"),
                device: format!("M{n}"),
                device_class: "core".into(),
                kind: "nmos".into(),
                quantity: "V_GS".into(),
                volts: ratio * 1.95,
                limit_v: 1.95,
                ratio,
                over: true,
                state: "idle".into(),
                condition: "ff, 125 °C".into(),
                sources: vec!["SkyWater's ranges".into()],
                ..VoltageFinding::default()
            }
        })
        .collect();
    terminals.push(VoltageFinding {
        item: "M7: V_GS".into(),
        device: "M7".into(),
        device_class: "core".into(),
        kind: "nmos".into(),
        quantity: "V_GS".into(),
        volts: 0.80 * 1.95,
        limit_v: 1.95,
        ratio: 0.80,
        over: false,
        state: "idle".into(),
        condition: "ff, 125 °C".into(),
        sources: vec!["SkyWater's ranges".into()],
        ..VoltageFinding::default()
    });

    let mut entries: Dict<Entry> = Dict::new();
    for i in 1..=ratios.len() {
        entries.set(
            &format!("M{i}: V_GS"),
            Entry {
                why: "kickback peak".into(),
                at_most: Some(1.06),
            },
        );
    }
    let mut listed_entries: Dict<Dict<Entry>> = Dict::new();
    listed_entries.set("voltages", entries);
    let listed = Listed {
        listed_entries,
        ..Listed::default()
    };

    // Include an unlisted failing supply row with two findings tied at the
    // exact same share (1.20) so `voltages_lines` emits a `Failure` sentence
    // and NO `Worst` sentence.
    let supplies = vec![
        VoltageFinding {
            item: "core: supply".into(),
            device: "core".into(),
            device_class: "core".into(),
            volts: 2.34,
            limit_v: 1.95,
            ratio: 1.20,
            over: true,
            sources: vec!["SkyWater's ranges".into()],
            ..VoltageFinding::default()
        },
        VoltageFinding {
            item: "io: supply".into(),
            device: "io".into(),
            device_class: "io".into(),
            volts: 2.34,
            limit_v: 1.95,
            ratio: 1.20,
            over: true,
            sources: vec!["SkyWater's ranges".into()],
            ..VoltageFinding::default()
        },
    ];

    let report = VoltagesReport {
        cell: "composed_demo".into(),
        pdk: PDK.into(),
        device_count: 7,
        declared: vec!["the DC state idle".into()],
        kind: VoltageKind::MODEL_VALIDITY.into(),
        source: "SkyWater's ranges".into(),
        conditions: "ff, 125 °C".into(),
        supply_v: 2.34,
        states: vec!["idle".into()],
        supplies,
        terminals,
        ..VoltagesReport::default()
    };

    let lines = voltages_lines(&report, &block(), &listed, None).expect("voltages_lines");
    let (table, model) = build_gated_model(lines);

    // Gate and channel: table Worst names all 6 items at "1.0"; Worst column
    // shows M1's own multi-digit share "1.05", "+5" (= Worst.items.len() - 1),
    // and tip carries table `Worst.ratio_words` ("1.0") and the other 5 items.
    let gc_line = find_line(&table, "Voltages: gate and channel");
    let table_worst = gc_line
        .sentences
        .iter()
        .find_map(|s| match &s.of {
            Some(sentence::Of::Worst(w)) => Some(w.as_ref()),
            _ => None,
        })
        .expect("gate and channel has Worst sentence");
    assert_eq!(table_worst.ratio_words, "1.0");
    assert_eq!(table_worst.items.len(), 6);

    let gc_row = find_row(&model, "Voltages: gate and channel");
    let worst = gc_row.worst.as_ref().expect("worst model");
    assert_eq!(worst.ratio_words, "1.05");
    assert_eq!(worst.first_item, "M1: V_GS");
    assert_eq!(worst.more_count, table_worst.items.len() - 1);
    assert_eq!(worst.more_text, "+5");
    assert_eq!(
        worst.more_tip,
        "5 other items at table worst 1.0: M2: V_GS, M3: V_GS, M4: V_GS, M5: V_GS, M6: V_GS"
    );
    // All 6 accepted findings share at_most=1.06 -> one mark on the row strip
    // naming the first 4 + "and 2 more", and one mark on each accepted item's strip.
    assert_eq!(
        gc_row.share.as_ref().unwrap().strip.marks,
        vec![StripMark {
            at: 1.06,
            tip: Some(
                "M1: V_GS, M2: V_GS, M3: V_GS, M4: V_GS, and 2 more: at most 1.06".to_owned()
            ),
        }]
    );
    assert_eq!(
        gc_row.items[0].strip.as_ref().unwrap().marks,
        vec![StripMark {
            at: 1.06,
            tip: Some("M1: V_GS: at most 1.06".to_owned()),
        }]
    );
    assert_eq!(gc_row.items[0].bound_words, "at most 1.06");
    let m7 = gc_row.items.iter().find(|i| i.item == "M7: V_GS").unwrap();
    assert!(m7.strip.as_ref().unwrap().marks.is_empty());
    assert_eq!(m7.bound_words, "");

    // Supply: Failure sentence alone (no Worst sentence) shows single worst
    // item and NO "+N" even though both items share exact ratio 1.20.
    let sup_line = find_line(&table, "Voltages: supply");
    assert!(
        !sup_line
            .sentences
            .iter()
            .any(|s| matches!(s.of, Some(sentence::Of::Worst(_)))),
        "failing supply row has no Worst sentence"
    );
    let sup_row = find_row(&model, "Voltages: supply");
    let sup_worst = sup_row.worst.as_ref().expect("supply worst model");
    assert_eq!(sup_worst.ratio_words, "1.2");
    assert_eq!(sup_worst.first_item, "core: supply");
    assert_eq!(sup_worst.more_count, 0);
    assert_eq!(sup_worst.more_text, "");
    assert_eq!(sup_worst.more_tip, "");
}

#[test]
fn diverging_worst_composed_through_voltages_lines() {
    // 1. `Voltages: transients`: M1 meets the block's own transient figure
    //    (over: false, accepted_by: "transient_figure") at higher share 1.30,
    //    while M2 exceeds the transient figure's duty (over: true, accepted via
    //    known_violations) at lower share 1.10.
    // 2. `Voltages: supply`: sibling Not OK line at 1.20 (between 1.10 and
    //    1.30), proving attention-first order ranks `Voltages: transients`
    //    ahead of `Voltages: supply` by all-held max (1.30 > 1.20), while
    //    Worst column, marked `.w` dot, and ShareSummary follow the table's
    //    `Worst` sentence (M2 at 1.1).
    // 3. `Voltages: junctions`: M3 meets its figure within analysis tolerance
    //    (over: false) at higher share 1.07 beside M4 falling short (over:
    //    true, listed) at lower share 1.04.
    let transients = vec![
        VoltageFinding {
            item: "M1: V_DS".into(),
            device: "M1".into(),
            device_class: "core".into(),
            kind: "nmos".into(),
            quantity: "V_DS".into(),
            volts: 2.535,
            limit_v: 1.95,
            ratio: 1.30,
            over: true,
            beyond_v: 2.535,
            state: "cycling".into(),
            condition: "ff, 125 °C".into(),
            sources: vec!["SkyWater's ranges".into()],
            past: TimePast {
                fraction: 0.01,
                seconds: 1e-10,
                state: "cycling".into(),
                condition: "ff, 125 °C".into(),
                ..TimePast::default()
            }
            .into(),
            ..VoltageFinding::default()
        },
        VoltageFinding {
            item: "M2: V_DS".into(),
            device: "M2".into(),
            device_class: "core".into(),
            kind: "nmos".into(),
            quantity: "V_DS".into(),
            volts: 2.145,
            limit_v: 1.95,
            ratio: 1.10,
            over: true,
            beyond_v: 2.145,
            state: "cycling".into(),
            condition: "ff, 125 °C".into(),
            sources: vec!["SkyWater's ranges".into()],
            past: TimePast {
                fraction: 0.20,
                seconds: 2e-9,
                state: "cycling".into(),
                condition: "ff, 125 °C".into(),
                ..TimePast::default()
            }
            .into(),
            ..VoltageFinding::default()
        },
    ];

    let terminals = vec![
        VoltageFinding {
            item: "M3: forward V_DB".into(),
            device: "M3".into(),
            device_class: "core".into(),
            kind: "nmos".into(),
            quantity: "forward V_DB".into(),
            volts: 0.107,
            limit_v: 0.1,
            ratio: 1.07,
            over: false,
            state: "idle".into(),
            condition: "ff, 125 °C".into(),
            sources: vec!["SkyWater's ranges".into()],
            ..VoltageFinding::default()
        },
        VoltageFinding {
            item: "M4: forward V_DB".into(),
            device: "M4".into(),
            device_class: "core".into(),
            kind: "nmos".into(),
            quantity: "forward V_DB".into(),
            volts: 0.104,
            limit_v: 0.1,
            ratio: 1.04,
            over: true,
            state: "idle".into(),
            condition: "ff, 125 °C".into(),
            sources: vec!["SkyWater's ranges".into()],
            ..VoltageFinding::default()
        },
    ];

    let supplies = vec![VoltageFinding {
        item: "core: supply".into(),
        device: "core".into(),
        device_class: "core".into(),
        volts: 2.34,
        limit_v: 1.95,
        ratio: 1.20,
        over: true,
        sources: vec!["SkyWater's ranges".into()],
        ..VoltageFinding::default()
    }];

    let mut entries: Dict<Entry> = Dict::new();
    entries.set(
        "M2: V_DS",
        Entry {
            why: "longer clock transition".into(),
            at_most: Some(1.15),
        },
    );
    entries.set(
        "M4: forward V_DB",
        Entry {
            why: "body diode tail".into(),
            at_most: Some(1.06),
        },
    );
    let mut listed_entries: Dict<Dict<Entry>> = Dict::new();
    listed_entries.set("voltages", entries);
    let mut transient_figures: Dict<TransientFigure> = Dict::new();
    transient_figures.set(
        "core",
        TransientFigure {
            peak: 1.35,
            duty: 0.05,
            why: "1.8 V core switching transient".into(),
        },
    );
    let listed = Listed {
        listed_entries,
        transient_figures,
        ..Listed::default()
    };

    let report = VoltagesReport {
        cell: "composed_demo".into(),
        pdk: PDK.into(),
        device_count: 4,
        declared: vec!["the DC state idle".into(), "the activity cycling".into()],
        kind: VoltageKind::MODEL_VALIDITY.into(),
        source: "SkyWater's ranges".into(),
        conditions: "ff, 125 °C".into(),
        supply_v: 2.34,
        states: vec!["idle".into()],
        activities: vec!["cycling".into()],
        supplies,
        terminals,
        transients,
        ..VoltagesReport::default()
    };

    let lines = voltages_lines(&report, &block(), &listed, None).expect("voltages_lines");
    let (table, model) = build_gated_model(lines);

    // Attention-first order ranks `Voltages: transients` (all-held max 1.30)
    // ahead of `Voltages: supply` (1.20), ahead of `Voltages: junctions` (1.07).
    let part = &model.parts[0];
    let attn_checks: Vec<&str> = part
        .attention_order
        .iter()
        .map(|&i| part.rows[i].check.as_str())
        .collect();
    assert_eq!(
        attn_checks,
        vec![
            "Voltages: transients",
            "Voltages: supply",
            "Voltages: junctions",
        ]
    );

    // Transients: table Worst names M2: V_DS at 1.1; view's Worst column,
    // marked `.w` dot, and ShareSummary all agree on M2: V_DS (1.1), while
    // M1: V_DS (1.3, met transient figure) stays past 1 and is explained.
    let tr_line = find_line(&table, "Voltages: transients");
    let tr_table_worst = tr_line
        .sentences
        .iter()
        .find_map(|s| match &s.of {
            Some(sentence::Of::Worst(w)) => Some(w.as_ref()),
            _ => None,
        })
        .expect("transients has Worst sentence");
    assert_eq!(tr_table_worst.items, vec!["M2: V_DS"]);
    assert_eq!(tr_table_worst.ratio_words, "1.1");

    let tr_row = find_row(&model, "Voltages: transients");
    let tr_share = tr_row.share.as_ref().expect("transients share");
    assert_eq!(tr_share.max_share, Some(1.10));
    assert_eq!(tr_share.max_share_text, "1.1");
    let tr_worst = tr_row.worst.as_ref().expect("transients worst");
    assert_eq!(tr_worst.ratio_words, "1.1");
    assert_eq!(tr_worst.first_item, "M2: V_DS");
    assert_eq!(tr_worst.more_count, 0);
    let tr_dot = tr_share
        .strip
        .dots
        .iter()
        .find(|d| d.worst)
        .expect("marked worst dot");
    assert_eq!(tr_row.items[tr_dot.id.unwrap()].item, "M2: V_DS");
    assert!(
        tr_share
            .caption_text
            .contains("1 past 1 (block's transient figure)"),
        "{}",
        tr_share.caption_text
    );
    assert_eq!(
        tr_share.strip.marks,
        vec![StripMark {
            at: 1.15,
            tip: Some("M2: V_DS: at most 1.15".to_owned()),
        }]
    );

    // Junctions: table Worst names M4: forward V_DB (over, 1.04) at "1.0", NOT
    // M3: forward V_DB (within tolerance, 1.07). View agrees on M4: forward V_DB.
    let j_line = find_line(&table, "Voltages: junctions");
    let j_table_worst = j_line
        .sentences
        .iter()
        .find_map(|s| match &s.of {
            Some(sentence::Of::Worst(w)) => Some(w.as_ref()),
            _ => None,
        })
        .expect("junctions has Worst sentence");
    assert_eq!(j_table_worst.items, vec!["M4: forward V_DB"]);
    assert_eq!(j_table_worst.ratio_words, "1.0");

    let j_row = find_row(&model, "Voltages: junctions");
    let j_share = j_row.share.as_ref().expect("junctions share");
    assert_eq!(j_share.max_share, Some(1.04));
    assert_eq!(j_share.max_share_text, "1.04");
    let j_worst = j_row.worst.as_ref().expect("junctions worst");
    assert_eq!(j_worst.ratio_words, "1.04");
    assert_eq!(j_worst.first_item, "M4: forward V_DB");
    assert_eq!(j_worst.more_count, 0);
    let j_dot = j_share
        .strip
        .dots
        .iter()
        .find(|d| d.worst)
        .expect("marked worst dot");
    assert_eq!(j_row.items[j_dot.id.unwrap()].item, "M4: forward V_DB");
    assert_eq!(
        j_share.strip.marks,
        vec![StripMark {
            at: 1.06,
            tip: Some("M4: forward V_DB: at most 1.06".to_owned()),
        }]
    );
}

#[test]
fn opted_out_drops_line_keeps_checked_by_group_chips_with_levels() {
    // 1. Opted-out Drops line composed through `symmetry_lines` has empty
    //    `Line.by` and non-empty `CheckedBy.groups` (as on strongarm,
    //    double_tail, and mismatched). The view must keep the groups with
    //    their levels in `checked_by.chips` so "What checked it" shows them.
    let opted_out_report = SymmetryReport {
        cell: "composed_demo".into(),
        pdk: PDK.into(),
        no_operating_point: "clocked".into(),
        groups: vec![
            GroupParasitics {
                group: "M3+M4".into(),
                members: vec!["M3".into(), "M4".into()],
                level: "moderate".into(),
                rules: vec![ParasiticRule {
                    rule: "wiring_drop_match".into(),
                    ..ParasiticRule::default()
                }],
                ..GroupParasitics::default()
            },
            GroupParasitics {
                group: "M1+M2".into(),
                members: vec!["M1".into(), "M2".into()],
                level: "precise".into(),
                rules: vec![ParasiticRule {
                    rule: "wiring_drop_match".into(),
                    ..ParasiticRule::default()
                }],
                ..GroupParasitics::default()
            },
        ],
        ..SymmetryReport::default()
    };
    let mut listed_unchecked: Dict<String> = Dict::new();
    listed_unchecked.set("drops", "a clocked comparator".into());
    let listed_opt_out = Listed {
        listed_unchecked,
        ..Listed::default()
    };
    let (_, opted_out_drops) =
        symmetry_lines(&opted_out_report, &listed_opt_out).expect("opted-out symmetry_lines");
    assert!(opted_out_drops.by.is_empty());
    let (_, model_opt_out) = build_gated_model(vec![opted_out_drops]);
    let row_opt_out = find_row(&model_opt_out, "Drops");
    assert!(row_opt_out.by.is_empty());
    assert_eq!(
        row_opt_out
            .checked_by
            .as_ref()
            .expect("checked_by present")
            .chips,
        vec!["M3+M4 (moderate)", "M1+M2 (precise)"]
    );

    // 2. Active Drops line with non-empty `Line.by` does not duplicate its
    //    groups or state in `checked_by.chips` (whole-field `by.is_empty()`).
    let active_report = SymmetryReport {
        cell: "composed_demo".into(),
        pdk: PDK.into(),
        typical_state: "the DC state idle".into(),
        groups: vec![GroupParasitics {
            group: "M1+M2".into(),
            members: vec!["M1".into(), "M2".into()],
            level: "precise".into(),
            rules: vec![ParasiticRule {
                rule: "wiring_drop_match".into(),
                compared: 1,
                ..ParasiticRule::default()
            }],
            ..GroupParasitics::default()
        }],
        ..SymmetryReport::default()
    };
    let (_, active_drops) =
        symmetry_lines(&active_report, &Listed::default()).expect("active symmetry_lines");
    assert!(!active_drops.by.is_empty());
    let (_, model_active) = build_gated_model(vec![active_drops]);
    let row_active = find_row(&model_active, "Drops");
    assert!(!row_active.by.is_empty());
    assert!(
        row_active
            .checked_by
            .as_ref()
            .expect("checked_by present")
            .chips
            .is_empty()
    );
}

#[test]
fn a_group_not_compared_shows_why_and_the_block_s_acceptance() {
    // A group of instances that the symmetry check doesn't compare, which
    // the block lists alone, by its members in the other order: the
    // Symmetry row Unsupported, its group's item with both why it isn't
    // compared and the acceptance linked to it, placed by its members.
    let report = SymmetryReport {
        cell: "composed_demo".into(),
        pdk: PDK.into(),
        typical_state: "the DC state idle".into(),
        groups: vec![GroupParasitics {
            group: "X1+X2".into(),
            members: vec!["X1".into(), "X2".into()],
            level: "moderate".into(),
            not_checked: "groups of instances aren't compared yet".into(),
            ..GroupParasitics::default()
        }],
        ..SymmetryReport::default()
    };
    let mut entries: Dict<Dict<Entry>> = Dict::new();
    entries.entry("symmetry", Dict::new).set(
        "X2+X1",
        Entry {
            why: "each instance's own block matches it".into(),
            at_most: None,
        },
    );
    let listed = Listed {
        listed_entries: entries,
        ..Listed::default()
    };
    let (symmetry, _) = symmetry_lines(&report, &listed).expect("symmetry_lines");
    let (_, model) = build_gated_model(vec![symmetry]);
    let row = find_row(&model, "Symmetry");
    assert_eq!(row.rating, "Unsupported");
    assert_eq!(row.acceptances.len(), 1);
    assert_eq!(
        row.left_out
            .iter()
            .map(|l| l.what.clone())
            .collect::<Vec<_>>(),
        [vec!["X1+X2".to_string()]]
    );
    let group = row
        .items
        .iter()
        .find(|i| i.item == "X1+X2")
        .expect("the group's item");
    assert_eq!(
        group.unchecked_text.plain(),
        "unchecked: groups of instances aren't compared yet"
    );
    assert!(group.accepted_flag);
    assert_eq!(group.accepted_as, "X2+X1");
    assert_eq!(
        group.accepted_reason.plain(),
        "each instance's own block matches it"
    );
    assert_eq!(group.places, ["devices X1, X2"]);
}

#[test]
fn a_split_bit_s_comparison_links_every_member_of_both_elements() {
    // A DAC's split bit, whose coupling compares C6 with the element of
    // C7_0 and C7_2 in parallel, short of it, which the block lists by the
    // group's rule: the comparison's item linked to every member of each
    // element, by its role, and the net that they share, never to the
    // element's label.
    let short = MemberComparison {
        net: "top".into(),
        member: "{C7_0+C7_2}".into(),
        value: 0.15,
        other: "C6".into(),
        other_value: 0.1,
        limit: 0.0306,
        unit: "fF".into(),
        member_devices: vec!["C7_0".into(), "C7_2".into()],
        other_devices: vec!["C6".into()],
        ..MemberComparison::default()
    };
    let report = SymmetryReport {
        cell: "composed_demo".into(),
        pdk: PDK.into(),
        groups: vec![GroupParasitics {
            group: "C6+C7_0+C7_2".into(),
            members: vec!["C6".into(), "C7_0".into(), "C7_2".into()],
            level: "precise".into(),
            rules: vec![ParasiticRule {
                rule: "equal_coupling_per_unit".into(),
                compared: 1,
                worst: Some(short.clone()).into(),
                shortfalls: vec![short],
                unit_spread: 0.01,
                passive: true,
                ..ParasiticRule::default()
            }],
            ..GroupParasitics::default()
        }],
        ..SymmetryReport::default()
    };
    let mut entries: Dict<Dict<Entry>> = Dict::new();
    entries.entry("symmetry", Dict::new).set(
        "C7_2+C6+C7_0: equal_coupling_per_unit",
        Entry {
            why: "the split bit's tiles are wired apart".into(),
            at_most: None,
        },
    );
    let listed = Listed {
        listed_entries: entries,
        ..Listed::default()
    };
    let (symmetry, _) = symmetry_lines(&report, &listed).expect("symmetry_lines");
    let (_, model) = build_gated_model(vec![symmetry]);
    let row = find_row(&model, "Symmetry");
    assert_eq!(row.rating, "Not OK");
    let comparison = row
        .items
        .iter()
        .find(|i| i.detail.plain().starts_with("{C7_0+C7_2}"))
        .expect("the comparison's item");
    assert!(comparison.accepted_flag);
    assert_eq!(
        comparison.places,
        [
            "element: devices C7_0, C7_2, net top",
            "other element: device C6, net top"
        ]
    );
}

#[test]
fn layout_findings_and_focus_specs_cover_every_composed_place_shape() {
    // Composes one gated `SignoffTable` whose shortfall findings cover every
    // `Place` shape produced by `signoff_table`:
    // 1. Device + net (`voltages_lines`: M1 + cause `inn`);
    // 2. Child device instance path (`voltages_lines`: `X1/M3`);
    // 3. No place (`voltages_lines`: `core: supply`);
    // 4. Net on a layer + point + instance path (`electromigration_line`);
    // 5. Top-cell point alone (`signoff_line` tap_distance);
    // 6. Instance path alone (`gaps_alike_line`, statement header excluded);
    // 7. Top-frame box + net + layer AND framed cell box (`g13_line`).
    let listed = Listed::default();
    let blk = block();

    let v_report = VoltagesReport {
        cell: "composed_demo".into(),
        pdk: PDK.into(),
        device_count: 3,
        declared: vec!["the DC state idle".into()],
        kind: VoltageKind::MODEL_VALIDITY.into(),
        source: "SkyWater's ranges".into(),
        conditions: "ff, 125 °C".into(),
        supply_v: 2.1,
        states: vec!["idle".into()],
        supplies: vec![VoltageFinding {
            item: "core: supply".into(),
            device: "core".into(),
            device_class: "core".into(),
            volts: 2.1,
            limit_v: 1.95,
            ratio: 2.1 / 1.95,
            over: true,
            sources: vec!["SkyWater's ranges".into()],
            ..VoltageFinding::default()
        }],
        terminals: vec![
            VoltageFinding {
                item: "M1: V_GS".into(),
                device: "M1".into(),
                device_class: "core".into(),
                kind: "nmos".into(),
                quantity: "V_GS".into(),
                volts: 2.2,
                limit_v: 1.8,
                ratio: 2.2 / 1.8,
                over: true,
                state: "idle".into(),
                condition: "ff, 125 °C".into(),
                sources: vec!["SkyWater's ranges".into()],
                causes: vec![VoltageCause {
                    node: "inn".into(),
                    beyond_v: 0.4,
                    volts: 2.2,
                    ..VoltageCause::default()
                }],
                ..VoltageFinding::default()
            },
            VoltageFinding {
                item: "X1/M3: V_DS".into(),
                device: "X1/M3".into(),
                device_class: "core".into(),
                kind: "nmos".into(),
                quantity: "V_DS".into(),
                volts: 2.1,
                limit_v: 1.8,
                ratio: 2.1 / 1.8,
                over: true,
                state: "idle".into(),
                condition: "ff, 125 °C".into(),
                sources: vec!["SkyWater's ranges".into()],
                ..VoltageFinding::default()
            },
            VoltageFinding {
                item: "M2: V_GS".into(),
                device: "M2".into(),
                device_class: "core".into(),
                kind: "nmos".into(),
                quantity: "V_GS".into(),
                volts: 0.9,
                limit_v: 1.8,
                ratio: 0.5,
                over: false,
                state: "idle".into(),
                condition: "ff, 125 °C".into(),
                sources: vec!["SkyWater's ranges".into()],
                ..VoltageFinding::default()
            },
        ],
        ..VoltagesReport::default()
    };

    let em_report = ElectromigrationReport {
        cell: "composed_demo".into(),
        pdk: PDK.into(),
        declared: vec!["the DC state idle".into()],
        temperature_c: 125.0,
        limits_c: 125.0,
        conditions: "ff, 125 °C".into(),
        states: vec!["idle".into()],
        nets: vec![NetCurrent {
            net: "vdd".into(),
            amperes: 1.5e-3,
            layers: vec![LayerCurrent {
                layer: "m1".into(),
                worst: WireCurrent {
                    value_ma: 1.2,
                    limit_ma: 1.0,
                    ratio: 1.2,
                    figure: "average".into(),
                    width_um: 0.23,
                    x_um: 1.5,
                    y_um: -2.25,
                    state: "idle".into(),
                    condition: "ff, 125 °C".into(),
                    resistances: "typical".into(),
                    instance: "X1".into(),
                    instance_net: "vdd".into(),
                    child: "//blocks/child:child".into(),
                    ..WireCurrent::default()
                }
                .into(),
                over: vec![WireCurrent {
                    value_ma: 1.2,
                    limit_ma: 1.0,
                    ratio: 1.2,
                    figure: "average".into(),
                    width_um: 0.23,
                    x_um: 1.5,
                    y_um: -2.25,
                    state: "idle".into(),
                    condition: "ff, 125 °C".into(),
                    resistances: "typical".into(),
                    instance: "X1".into(),
                    instance_net: "vdd".into(),
                    child: "//blocks/child:child".into(),
                    ..WireCurrent::default()
                }],
                ..LayerCurrent::default()
            }],
            ..NetCurrent::default()
        }],
        ..ElectromigrationReport::default()
    };

    let signoff_report = SignoffReport {
        cell: "composed_demo".into(),
        pdk: PDK.into(),
        checked: vec!["tap_distance".into()],
        findings: vec![SignoffFinding {
            hazard: "tap_distance".into(),
            item: "M6".into(),
            x_um: Some(-0.34),
            y_um: Some(3.7),
            value: 7.2,
            limit: 6.0,
            ratio: 1.2,
            unit: "um".into(),
            ..SignoffFinding::default()
        }],
        stated_gaps_alike: vec![StatedGapsAlike {
            path: "X1".into(),
            why: "symmetric".into(),
            gaps: vec![
                StatedGap {
                    upper: "a".into(),
                    lower: "b".into(),
                    width: 400,
                    ..StatedGap::default()
                },
                StatedGap {
                    upper: "c".into(),
                    lower: "d".into(),
                    width: 500,
                    ..StatedGap::default()
                },
            ],
            ..StatedGapsAlike::default()
        }],
        g13_lines: vec![
            G13LineFinding {
                cell: "composed_demo".into(),
                net: "out".into(),
                layer: "m1".into(),
                line: Rect {
                    x0: 1000,
                    y0: 2000,
                    x1: 1500,
                    y1: 2300,
                    ..Rect::default()
                }
                .into(),
                target_width_nm: 300,
                drawn_width_nm: 230,
                kind: RelaxedKind::RELAXED_WIDTH.into(),
                ..G13LineFinding::default()
            },
            G13LineFinding {
                cell: "subcell".into(),
                net: "clk".into(),
                layer: "m2".into(),
                line: Rect {
                    x0: 100,
                    y0: 200,
                    x1: 400,
                    y1: 500,
                    ..Rect::default()
                }
                .into(),
                target_width_nm: 320,
                drawn_width_nm: 260,
                kind: RelaxedKind::RELAXED_WIDTH.into(),
                ..G13LineFinding::default()
            },
        ],
        ..SignoffReport::default()
    };

    let mut lines = voltages_lines(&v_report, &blk, &listed, None).expect("voltages_lines");
    lines.push(
        electromigration_line(&em_report, "SkyWater's EM limits", false, &listed, &blk)
            .expect("electromigration_line"),
    );
    lines.push(
        signoff_line(
            "tap_distance",
            "SkyWater's latch-up rules",
            false,
            &|_| Section::of(false),
            &signoff_report,
            &listed,
            &blk,
        )
        .expect("signoff_line"),
    );
    lines.push(gaps_alike_line(&signoff_report));
    lines.push(
        g13_line(
            &signoff_report,
            &[],
            20,
            "SkyWater's G13",
            RelaxedKind::RELAXED_WIDTH,
        )
        .expect("g13_line"),
    );

    let slots: Vec<Slot> = lines.into_iter().map(Slot::line).collect();
    let processes = vec![process_table(PDK, &slots)];
    let table = SignoffTable {
        target: "//blocks/composed_demo:composed_demo_signoff_table".into(),
        block: blk.label,
        introduction: introduction(&processes),
        processes,
        ..SignoffTable::default()
    };
    let problems = consistent(&table);
    assert!(
        problems.is_empty(),
        "composed SignoffTable failed gate::consistent:\n{}",
        problems.join("\n")
    );

    let model = build_with_layout(&table, &table.processes[0], None, true).expect("build model");
    assert!(model.has_layout);
    assert_eq!(model.tabs.len(), 2);
    assert_eq!(model.tabs[1].label, "On the layout");

    let lg = model.layout_groups.as_ref().expect("layout_groups present");
    let row_of =
        |g: &signoff_view::model::LayoutGroupModel| &model.parts[g.part_index].rows[g.row_index];
    let shortfall_group = |check: &str| {
        lg.shortfalls
            .iter()
            .find(|g| row_of(g).check == check)
            .unwrap_or_else(|| panic!("shortfall layout group {check:?} not found"))
    };
    let within_group = |check: &str| {
        lg.within
            .iter()
            .find(|g| row_of(g).check == check)
            .unwrap_or_else(|| panic!("within layout group {check:?} not found"))
    };

    // 1. No place (`core: supply`) has no group in either section and is
    //    reported once in `layout_unplaced`.
    assert!(
        lg.shortfalls
            .iter()
            .chain(lg.within.iter())
            .all(|g| row_of(g).check != "Voltages: supply"),
        "line with no placed item must have no layout group"
    );
    let unplaced = model
        .layout_unplaced
        .as_ref()
        .expect("unplaced core: supply recorded in layout_unplaced");
    assert_eq!(unplaced.total, 1);
    assert_eq!(unplaced.heading, "1 finding has no place in the data");
    assert_eq!(unplaced.lines.len(), 1);
    let u0 = &model.parts[unplaced.lines[0].part_index].rows[unplaced.lines[0].row_index];
    assert_eq!(u0.check, "Voltages: supply");
    assert_eq!(unplaced.lines[0].count, 1);

    // 2. Device + net (`M1: V_GS`) and child device path (`X1/M3: V_DS`) in
    //    `shortfalls`, while passing `M2: V_GS` of the same line sits in `within`.
    let gc_short = shortfall_group("Voltages: gate and channel");
    let gc_row = row_of(gc_short);
    assert_eq!(gc_short.items.len(), 2);
    assert_eq!(gc_short.over_count, 2);
    assert_eq!(gc_short.over_unaccepted_count, 2);
    assert_eq!(gc_short.shortfall_text, "2 of 3 fall short");
    assert_eq!(gc_short.shortfall_class, "bad");
    let gc0 = &gc_row.items[gc_short.items[0].item_index];
    let gc1 = &gc_row.items[gc_short.items[1].item_index];
    assert!(gc0.over);
    assert_eq!(gc0.focus.as_ref().unwrap().devices, vec!["M1"]);
    assert_eq!(gc0.focus.as_ref().unwrap().nets, vec!["inn"]);
    assert!(gc0.focus.as_ref().unwrap().reveal);
    assert!(gc1.over);
    assert_eq!(gc1.focus.as_ref().unwrap().devices, vec!["X1/M3"]);
    assert!(gc1.focus.as_ref().unwrap().nets.is_empty());

    let gc_within = within_group("Voltages: gate and channel");
    assert_eq!(gc_within.items.len(), 1);
    assert_eq!(gc_within.over_count, 0);
    assert_eq!(gc_within.shortfall_text, "");
    let gc2 = &row_of(gc_within).items[gc_within.items[0].item_index];
    assert_eq!(gc2.item, "M2: V_GS");
    assert!(!gc2.over);
    assert_eq!(gc2.focus.as_ref().unwrap().devices, vec!["M2"]);

    // 3. Electromigration: net + layer + top-cell point; `cell: "X1"` is NOT
    //    sent as a device because the place already gives net + point.
    let em = shortfall_group("Electromigration");
    let em_row = row_of(em);
    assert_eq!(em.items.len(), 1);
    let em_focus = em_row.items[em.items[0].item_index]
        .focus
        .as_ref()
        .expect("EM focus");
    assert_eq!(em_focus.nets, vec!["vdd"]);
    assert_eq!(em_focus.layer.as_deref(), Some("m1"));
    assert!(
        em_focus.devices.is_empty(),
        "Place.cell must not tint the whole instance when net/point are present"
    );
    assert_eq!(em_focus.points, vec![[1500.0, -2250.0]]);
    assert!(em_focus.reveal);

    // 4. Tap distance: point in top-cell nm.
    let tap = shortfall_group("Tap distance");
    let tap_row = row_of(tap);
    assert_eq!(tap.items.len(), 1);
    let tap_focus = tap_row.items[tap.items[0].item_index]
        .focus
        .as_ref()
        .expect("tap focus");
    assert_eq!(tap_focus.points, vec![[-340.0, 3700.0]]);
    assert!(tap_focus.devices.is_empty());
    assert!(tap_focus.nets.is_empty());

    // 5. Gaps held equal (gaps stand apart -> shortfalls): standalone `cell: "X1"` (nothing else on place) -> `devices: ["X1"]`.
    let gaps = shortfall_group("Gaps held equal");
    let gaps_row = row_of(gaps);
    assert_eq!(gaps.items.len(), 2);
    assert_eq!(
        gaps_row.items[gaps.items[0].item_index]
            .focus
            .as_ref()
            .unwrap()
            .devices,
        vec!["X1"]
    );
    assert_eq!(
        gaps_row.items[gaps.items[1].item_index]
            .focus
            .as_ref()
            .unwrap()
            .devices,
        vec!["X1"]
    );

    // 6. Relaxed metal line width (G13): top-frame box AND framed `cellBoxes`.
    let g13 = shortfall_group("Relaxed metal line width");
    let g13_row = row_of(g13);
    assert_eq!(g13.items.len(), 2);
    let top_box_focus = g13_row.items[g13.items[0].item_index]
        .focus
        .as_ref()
        .expect("top box focus");
    assert_eq!(top_box_focus.nets, vec!["out"]);
    assert_eq!(top_box_focus.layer.as_deref(), Some("m1"));
    assert_eq!(top_box_focus.boxes, vec![[1000, 2000, 1500, 2300]]);
    assert!(top_box_focus.cell_boxes.is_empty());

    let framed_focus = g13_row.items[g13.items[1].item_index]
        .focus
        .as_ref()
        .expect("framed box focus");
    // The framed finding's net is its cell's own, so it isn't sent as a top-cell net.
    assert!(framed_focus.nets.is_empty());
    assert_eq!(framed_focus.layer, None);
    assert!(framed_focus.boxes.is_empty());
    assert_eq!(
        framed_focus.cell_boxes,
        vec![CellBoxSpec {
            cell: "subcell".to_owned(),
            boxes: vec![[100, 200, 400, 500]],
        }]
    );

    // Rules precede Guidelines in `shortfalls`.
    let g13_pos = lg
        .shortfalls
        .iter()
        .position(|g| row_of(g).check == "Relaxed metal line width")
        .unwrap();
    let rule_max_pos = lg
        .shortfalls
        .iter()
        .enumerate()
        .filter(|(_, g)| row_of(g).basis == "rule")
        .map(|(i, _)| i)
        .max()
        .unwrap();
    assert!(rule_max_pos < g13_pos);
}

#[test]
fn composed_ratio_least_and_count_bounds_through_signoff_line() {
    // Composes gated signoff_table lines for:
    // 1. A `least` RATIO check (`contact_coverage`, `at_least: true`, `at_most: 1.12`):
    //    strip mark sits at 1.12 unconverted while `bound_words` reads
    //    "at least 0.89 of the figure", agreeing with `acceptances`.
    // 2. A worded COUNT check (`u_shaped_diffusion`, `at_most: 2.0`):
    //    no strip, `bound = "count"`, `counts = "U"`, `bound_words = "2 Us"`.
    // 3. An unworded COUNT check (`redundant_cuts`, `at_most: 2.0`):
    //    no strip, `bound = "count"`, `counts = "stated single cut"`, `bound_words = ""`.
    let mut cc_entries: Dict<Entry> = Dict::new();
    cc_entries.set(
        "M1",
        Entry {
            why: "narrow source".into(),
            at_most: Some(1.12),
        },
    );
    let mut u_entries: Dict<Entry> = Dict::new();
    u_entries.set(
        "M7+MD7",
        Entry {
            why: "shallow Us".into(),
            at_most: Some(2.0),
        },
    );
    let mut rc_entries: Dict<Entry> = Dict::new();
    rc_entries.set(
        "vdd: via1",
        Entry {
            why: "tight landing".into(),
            at_most: Some(2.0),
        },
    );
    let mut listed_entries: Dict<Dict<Entry>> = Dict::new();
    listed_entries.set("contact_coverage", cc_entries);
    listed_entries.set("u_shaped_diffusion", u_entries);
    listed_entries.set("redundant_cuts", rc_entries);
    let listed = Listed {
        listed_entries,
        figure_checks: ["contact_coverage".to_owned()].into_iter().collect(),
        diagram: true,
        ..Listed::default()
    };

    let cc_report = SignoffReport {
        cell: "composed_demo".into(),
        pdk: PDK.into(),
        checked: vec!["contact_coverage".into()],
        findings: vec![SignoffFinding {
            hazard: "contact_coverage".into(),
            item: "M1".into(),
            value: 2.7,
            limit: 3.0,
            ratio: 3.0 / 2.7,
            unit: "%".into(),
            at_least: true,
            ..SignoffFinding::default()
        }],
        ..SignoffReport::default()
    };
    let u_report = SignoffReport {
        cell: "composed_demo".into(),
        pdk: "gf180mcuD".into(),
        checked: vec!["u_shaped_diffusion".into()],
        findings: vec![SignoffFinding {
            hazard: "u_shaped_diffusion".into(),
            item: "M7+MD7".into(),
            value: 2.0,
            ..SignoffFinding::default()
        }],
        ..SignoffReport::default()
    };
    let rc_report = SignoffReport {
        cell: "composed_demo".into(),
        pdk: PDK.into(),
        checked: vec!["redundant_cuts".into()],
        stated: vec![StatedSingleCuts {
            item: "vdd: via1".into(),
            cuts: 2,
            why: "tight landing".into(),
            singles: [0, 1000]
                .map(|x0| cell_rust_proto::ledare::Rect {
                    x0,
                    y0: 0,
                    x1: x0 + 260,
                    y1: 260,
                    ..Default::default()
                })
                .to_vec(),
            ..StatedSingleCuts::default()
        }],
        ..SignoffReport::default()
    };

    let blk = block();
    let lines = vec![
        signoff_line(
            "contact_coverage",
            "SkyWater's contact rules",
            true,
            &|_| Section::of(true),
            &cc_report,
            &listed,
            &blk,
        )
        .expect("contact_coverage"),
        signoff_line(
            "u_shaped_diffusion",
            "GF180MCU SH.6",
            true,
            &|_| Section::of(true),
            &u_report,
            &listed,
            &blk,
        )
        .expect("u_shaped_diffusion"),
        signoff_line(
            "redundant_cuts",
            "SkyWater's via rules",
            true,
            &|_| Section::of(true),
            &rc_report,
            &listed,
            &blk,
        )
        .expect("redundant_cuts"),
    ];
    let (_, model) = build_gated_model(lines);

    let cc_row = find_row(&model, "Contact coverage");
    let expected_cc_mark = vec![StripMark {
        at: 1.12,
        tip: Some("M1: at least 0.89 of the figure".to_owned()),
    }];
    assert_eq!(cc_row.share.as_ref().unwrap().strip.marks, expected_cc_mark);
    assert_eq!(
        cc_row.items[0].strip.as_ref().unwrap().marks,
        expected_cc_mark
    );
    assert_eq!(cc_row.items[0].bound, "ratio");
    assert_eq!(cc_row.items[0].at_most, Some(1.12));
    assert_eq!(cc_row.items[0].bound_words, "at least 0.89 of the figure");
    assert_eq!(
        cc_row.items[0].bound_words,
        cc_row.acceptances[0].items[0].bound_words
    );

    let u_row = find_row(&model, "U-shaped diffusion");
    assert!(u_row.share.is_none());
    assert_eq!(u_row.items[0].bound, "count");
    assert_eq!(u_row.items[0].at_most, Some(2.0));
    assert_eq!(u_row.items[0].counts, "U");
    assert_eq!(u_row.items[0].bound_words, "2 Us");
    assert_eq!(
        u_row.items[0].bound_words,
        u_row.acceptances[0].items[0].bound_words
    );
    assert!(u_row.items[0].accepted_tip.contains("2 Us"));

    // A guideline's items, which its exceptions file's `guideline_declines`
    // lists with their bounds, are accepted by their declines, and read so.
    for row in [cc_row, u_row] {
        assert_eq!(row.items[0].accepted_by, "guideline_decline");
        assert_eq!(row.items[0].accepted_label, "declined");
        assert_eq!(row.acceptances[0].statement, "declined");
    }

    let rc_row = find_row(&model, "Redundant cuts");
    assert!(rc_row.share.is_none());
    assert_eq!(rc_row.items[0].bound, "count");
    assert_eq!(rc_row.items[0].at_most, Some(2.0));
    assert_eq!(rc_row.items[0].counts, "stated single cut");
    assert_eq!(rc_row.items[0].bound_words, "");
}
