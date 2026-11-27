//! Composed-data tests of `signoff_view::model` built strictly through
//! `signoff_table`'s own line functions (`voltages_lines`, `Slot::line`,
//! `process_table`, `render::introduction`) and gated by
//! `signoff_table::gate::consistent`. Test-only target: `signoff_view_library`
//! itself links no judging crate.

use listing::{Dict, Entry, TransientFigure};
use pdk_rust_proto::ledare::voltage_figures::Kind as VoltageKind;
use signoff_table::arguments::Block;
use signoff_table::gate::consistent;
use signoff_table::inputs::Listed;
use signoff_table::lines::Slot;
use signoff_table::render::introduction;
use signoff_table::symmetry::symmetry_lines;
use signoff_table::table::process_table;
use signoff_table::voltages::voltages_lines;
use signoff_table_rust_proto::ledare::signoff::table::{Line, SignoffTable, sentence};
use signoff_view::model::{PageModel, RowModel, build};
use symmetry_report_rust_proto::ledare::{GroupParasitics, ParasiticRule, SymmetryReport};
use voltages_report_rust_proto::ledare::{TimePast, VoltageFinding, VoltagesReport};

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
            format!("M{i}: V_GS").as_bytes(),
            Entry {
                why: "kickback peak".into(),
                at_most: Some(1.06),
            },
        );
    }
    let mut listed_entries: Dict<Dict<Entry>> = Dict::new();
    listed_entries.set(b"voltages", entries);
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
        b"M2: V_DS",
        Entry {
            why: "longer clock transition".into(),
            at_most: Some(1.15),
        },
    );
    entries.set(
        b"M4: forward V_DB",
        Entry {
            why: "body diode tail".into(),
            at_most: Some(1.06),
        },
    );
    let mut listed_entries: Dict<Dict<Entry>> = Dict::new();
    listed_entries.set(b"voltages", entries);
    let mut transient_figures: Dict<TransientFigure> = Dict::new();
    transient_figures.set(
        b"core",
        TransientFigure {
            peak: 1.35,
            duty: 0.05,
            why: b"1.8 V core switching transient".to_vec(),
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
                group: "M3/M4".into(),
                level: "moderate".into(),
                rules: vec![ParasiticRule {
                    rule: "same drops".into(),
                    ..ParasiticRule::default()
                }],
                ..GroupParasitics::default()
            },
            GroupParasitics {
                group: "M1/M2".into(),
                level: "precise".into(),
                rules: vec![ParasiticRule {
                    rule: "same drops".into(),
                    ..ParasiticRule::default()
                }],
                ..GroupParasitics::default()
            },
        ],
        ..SymmetryReport::default()
    };
    let mut listed_unchecked: Dict<String> = Dict::new();
    listed_unchecked.set(b"drops", "a clocked comparator".into());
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
        vec!["M3/M4 (moderate)", "M1/M2 (precise)"]
    );

    // 2. Active Drops line with non-empty `Line.by` does not duplicate its
    //    groups or state in `checked_by.chips` (whole-field `by.is_empty()`).
    let active_report = SymmetryReport {
        cell: "composed_demo".into(),
        pdk: PDK.into(),
        typical_state: "the DC state idle".into(),
        groups: vec![GroupParasitics {
            group: "M1/M2".into(),
            level: "precise".into(),
            rules: vec![ParasiticRule {
                rule: "same drops".into(),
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
