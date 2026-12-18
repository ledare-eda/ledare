// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Builds a C1 fixture `SignoffTable` composed strictly through `signoff_table`'s
//! own line functions (`drc_line`, `matching_line`, `symmetry_lines`,
//! `signoff_line`, `voltages_lines`, `resistor_currents_line`,
//! `gaps_alike_line`, `poly_currents_line`, `package_guidelines`, `Slot::line`,
//! `process_table`, `render::introduction`) and gated by
//! `signoff_table::gate::consistent`.
//! Renders three artifacts for the jsdom tests so every `x-if` branch in
//! `live()` is evaluated true at least once:
//! - `fixture_page.html`: standalone single-tab page covering `unfinishing`,
//!   `unjoined_result`, `rests_on.len() > 1`, `estimates` list, fallback
//!   `checked_by.chips` on an opted-out `Drops` line with empty `by`,
//!   package-reading purposes, counted acceptances, `at_most` and `accepted_as`
//!   via `Item.acceptance`, `Worst` `"+N"` tooltip, mixed held/unheld items,
//!   unheld-only items (including an unheld crossing item with `note_text`
//!   alone), `Item.places` coordinates/boxes/drawings, exact `int64`
//!   `Item.whole` gaps, folded deck members, and left-out-of-OK;
//! - `fixture_fragment.html`: Shadow DOM fragment for the static no-JS fallback;
//! - `fixture_two_tabs.html`: standalone two-tab page rendered via
//!   `signoff_view::html::page` covering the `tabs.length > 1` mode switcher.

use std::collections::BTreeSet;
use std::process::ExitCode;

use cell_rust_proto::ledare::{EndPadStatus, Rect, Shape};
use circuit_rust_proto::ledare::{Module, Package as CircuitPackage, Port, port::Role};
use drc_proto::drc::{
    Place as DrcPlace, Placement as DrcPlacement, Rect as DrcRect, Rule, Violation,
};
use drc_report_rust_proto::ledare::{DrcDeck, DrcReport, DrcRule, GuidelineOrigin};
use estimated_figure_rust_proto::ledare::EstimatedFigure;
use holds_rust_proto::ledare::Holds;
use judge_config_rust_proto::ledare::{DeckHazard, DrcJudgeConfig};
use listing::{Dict, Entry};
use matching_report_rust_proto::ledare::{
    MatchingCrossing, MatchingGroup, MatchingReport, MatchingRule, MatchingWaiver,
};
use measurement_rust_proto::ledare::__buffa::oneof::limit::Kind as LimitKind;
use measurement_rust_proto::ledare::{Limit, Measurement};
use pdk_rust_proto::ledare::DeckRules;
use pdk_rust_proto::ledare::voltage_figures::Kind as VoltageKind;
use poly_currents_report_rust_proto::ledare::PolyCurrentsReport;
use report_rust_proto::ledare::{
    EndPadFinding, SignoffFinding, SignoffReport, StatedGap, StatedGapsAlike, StatedSingleCuts,
};
use resistor_currents_report_rust_proto::ledare::{ResistorCurrentFinding, ResistorCurrentsReport};
use rules_rust_proto::drc::{GuidelinePurpose, PurposeAttribution, PurposeSource};
use signoff_rust_proto::ledare::{ContactCoverage, Omission, SpecHeldGuideline};
use signoff_table::arguments::{Block, Estimate};
use signoff_table::deck_guidelines::{Package, package_guidelines};
use signoff_table::drc::{deck_line, drc_line_with_omissions, drc_verdict};
use signoff_table::gate::consistent;
use signoff_table::inputs::Listed;
use signoff_table::lines::{Slot, as_guideline};
use signoff_table::matching::matching_line;
use signoff_table::poly::poly_currents_line;
use signoff_table::relaxed::gaps_alike_line;
use signoff_table::render::introduction;
use signoff_table::resistor_currents::resistor_currents_line;
use signoff_table::signoff::{Section, signoff_line};
use signoff_table::spec::spec_line;
use signoff_table::spec_held::spec_held_lines;
use signoff_table::symmetry::symmetry_lines;
use signoff_table::table::{process_table, process_table_with_unimplemented};
use signoff_table::voltages::voltages_lines;
use signoff_table_rust_proto::ledare::signoff::table::SignoffTable;
use signoff_tool_rust_proto::ledare::SignoffToolConfig;
use signoff_view::html::Options;
use simulator_facts_rust_proto::ledare::SimulatorFacts;
use spec_report_rust_proto::ledare::{PostlayoutSubset, SpecReport, spec_report::Netlist};
use symmetry_report_rust_proto::ledare::{
    GroupParasitics, MirrorComparison, ParasiticRule, SymmetryReport,
};
use voltages_report_rust_proto::ledare::{TimePast, VoltageCause, VoltageFinding, VoltagesReport};

const PDK: &str = "sky130A";
const GATE_BODY: &str = "estimated_gate_body_voltage";
const GUIDELINE_KIND: i32 = 1;
const SOURCE_GENERATED: i32 = 1;
const BIG_GAP: i64 = 1 << 53;

fn fixture_block() -> Block {
    Block {
        label: "//blocks/fixture:fixture".into(),
        estimates: vec![Estimate {
            name: GATE_BODY.into(),
            pdks: vec![PDK.into()],
            answers: "voltages".into(),
            unit: "V".into(),
        }],
        readers: vec![("voltages".into(), vec!["voltages".into()])],
        ..Block::default()
    }
}

fn fixture_listed() -> Listed {
    let mut voltage_entries: Dict<Entry> = Dict::new();
    voltage_entries.set(
        "inn: overshoot",
        Entry {
            why: "start-up transient on `vdd`".into(),
            at_most: Some(1.3),
        },
    );
    voltage_entries.set(
        "M2: V_GS",
        Entry {
            why: "bootstrap overdrive".into(),
            at_most: Some(1.2),
        },
    );
    let mut listed_entries: Dict<Dict<Entry>> = Dict::new();
    listed_entries.set("voltages", voltage_entries);

    let mut listed_unchecked: Dict<String> = Dict::new();
    listed_unchecked.set("poly_currents", "no DC state for `fixture`.".into());
    listed_unchecked.set("drops", "a clocked comparator".into());

    let mut transient_figures: Dict<listing::TransientFigure> = Dict::new();
    transient_figures.set(
        "core",
        listing::TransientFigure {
            peak: 1.2,
            duty: 0.1,
            why: "1.8 V core switching transient".into(),
        },
    );

    Listed {
        listed_entries,
        listed_unchecked,
        unfinishing: ["voltages".to_owned()].into_iter().collect::<BTreeSet<_>>(),
        figure_checks: ["contact_coverage".to_owned(), "tap_distance".to_owned()]
            .into_iter()
            .collect::<BTreeSet<_>>(),
        transient_figures,
        ..Listed::default()
    }
}

/// The fixture PDK's configurations that the lines quote: the DRC tool's
/// judge configuration, what its list says the decks leave out, and the
/// sign-off tool's configuration.
struct Fixture {
    judge: DrcJudgeConfig,
    omissions: Vec<Omission>,
    tool: SignoffToolConfig,
}

fn fixture_answers() -> Fixture {
    Fixture {
        judge: DrcJudgeConfig {
            hazards: vec![DeckHazard {
                key: "antenna".into(),
                deck: DeckRules {
                    id: "own".into(),
                    rules: vec![".met1.1".into()],
                    ..DeckRules::default()
                }
                .into(),
                source: "SkyWater antenna rules".into(),
                ..DeckHazard::default()
            }],
            ..DrcJudgeConfig::default()
        },
        omissions: vec![Omission {
            what: "Density".into(),
            reason: "isn't checked: chip-level".into(),
            ..Omission::default()
        }],
        tool: SignoffToolConfig {
            contact_coverage: ContactCoverage {
                purposes: vec![PurposeAttribution {
                    purpose: GuidelinePurpose::reliability.into(),
                    source: PurposeSource::package_reading.into(),
                    ..PurposeAttribution::default()
                }],
                ..ContactCoverage::default()
            }
            .into(),
            ..SignoffToolConfig::default()
        },
    }
}

fn fixture_drc_and_antenna_lines(
    answers: &Fixture,
    listed: &Listed,
) -> (
    signoff_table_rust_proto::ledare::signoff::table::Line,
    signoff_table_rust_proto::ledare::signoff::table::Line,
) {
    // Keep DRC clean (OK, carrying Density in left_out_ok) while the antenna
    // deck's `.met1.1` rule reports 1,234 boxed places so `deck_line` caps
    // `Item.places` to RULE_PLACES (100) and sets `Item.places_in_all = 1234`,
    // passing `gate::consistent`.
    let places: Vec<DrcPlace> = (0..1234i64)
        .map(|i| DrcPlace {
            cell: "fixture".into(),
            rect: DrcRect {
                x0: i * 100,
                y0: 0,
                x1: i * 100 + 50,
                y1: 50,
                ..DrcRect::default()
            }
            .into(),
            ..DrcPlace::default()
        })
        .collect();
    let report = DrcReport {
        cell: "fixture".into(),
        pdk: PDK.into(),
        violations: 1234,
        decks: vec![
            DrcDeck {
                kind: signoff_configs::KLAYOUT_DRC.into(),
                deck: "sky130A_mr.drc".into(),
                options: vec!["feol=true".into(), "beol=true".into()],
                ..DrcDeck::default()
            },
            DrcDeck {
                kind: signoff_configs::OWN.into(),
                deck: "own.drc".into(),
                violations: 1234,
                rules: vec![DrcRule {
                    name: ".met1.1".into(),
                    description: "met1 antenna area ratio".into(),
                    violations: 1234,
                    places,
                    ..DrcRule::default()
                }],
                ..DrcDeck::default()
            },
        ],
        ..DrcReport::default()
    };
    let decked = signoff_configs::decked(&answers.judge);
    let antenna_answer =
        signoff_configs::deck_source(&answers.judge, "antenna").expect("fixture answers antenna");
    let verdict = drc_verdict(&report, &decked, listed, &[]).expect("drc_verdict");
    let drc = drc_line_with_omissions(&report, &decked, &answers.omissions, listed, &verdict)
        .expect("drc_line");
    let antenna = deck_line(
        "antenna",
        antenna_answer,
        &report,
        &decked,
        listed,
        &verdict,
    )
    .expect("antenna");
    (drc, antenna)
}

fn fixture_matching_line(
    listed: &Listed,
    block: &Block,
) -> signoff_table_rust_proto::ledare::signoff::table::Line {
    // Composed matching line with a waived crossing item (`held: false`,
    // `whole: None`, empty `unchecked` & `detail`, `value = 27.68`, `unit = "%"`),
    // exercising the unheld `note_text`-only readout branch and `Place.drawing`.
    let report = MatchingReport {
        cell: "fixture".into(),
        pdk: PDK.into(),
        groups: vec![MatchingGroup {
            name: "M1+M2".into(),
            members: vec!["M1".into(), "M2".into()],
            level: "precise".into(),
            rules: vec![MatchingRule {
                rule: "no_unrelated_conductors".into(),
                passed: true,
                crossings: vec![MatchingCrossing {
                    drawing: "first".into(),
                    percent: 27.68,
                    ..MatchingCrossing::default()
                }],
                ..MatchingRule::default()
            }],
            waivers: vec![MatchingWaiver {
                drawing: "first".into(),
                why: "shielded return".into(),
                ..MatchingWaiver::default()
            }],
            ..MatchingGroup::default()
        }],
        ..MatchingReport::default()
    };
    matching_line(&report, listed, block, &[]).expect("matching_line")
}

fn fixture_symmetry_lines(
    listed: &Listed,
) -> (
    signoff_table_rust_proto::ledare::signoff::table::Line,
    signoff_table_rust_proto::ledare::signoff::table::Line,
) {
    // Passing Symmetry line with 16 comparisons that fold in "The rest" into
    // 10 rows, exercising every fold shape:
    // - row 0: mixed multi-place fold (3 entries across 2 places -> "show 2
    //   places", child 0 merges 2 entries at `f1/f2` with "× 2" & largest
    //   share 0.80, child 1 is 1 entry at `f1/f3` with share 0.50);
    // - row 1: one-place fold with differing shares (3 entries at `n_same/p_same`,
    //   shares 0.70, 0.42, 0.18 -> no open control, largest share shown);
    // - rows 2..7: 6 singletons (so first 8 rows stop before rows 8..9);
    // - row 8 (past first 8): multi-place fold where each member has its own
    //   place (2 entries at `tail` and `tail_b` -> "show 2 entries");
    // - row 9 (past first 8): one-place fold with identical shares (2 entries
    //   at `n_eq/p_eq`, both share 0.04 -> no open control, same-share tip);
    // alongside an opted-out Drops line (`Line.by` empty, `CheckedBy.groups`
    // non-empty) driving `entry.row.checked_by.chips.length > 0`.
    let cmp = |qty: &str,
               mirror: &str,
               value: f64,
               mirror_value: f64,
               limit: f64,
               devs: &[&str],
               nets: &[&str],
               mdevs: &[&str],
               mnets: &[&str]| MirrorComparison {
        quantity: qty.into(),
        mirror: mirror.into(),
        value,
        mirror_value,
        unit: "ohm".into(),
        limit,
        devices: devs.iter().map(|s| (*s).to_owned()).collect(),
        nets: nets.iter().map(|s| (*s).to_owned()).collect(),
        mirror_devices: mdevs.iter().map(|s| (*s).to_owned()).collect(),
        mirror_nets: mnets.iter().map(|s| (*s).to_owned()).collect(),
        ..MirrorComparison::default()
    };
    let mut comparisons = vec![
        // Row 0 (mixed fold: 3 entries across 2 places -> "show 2 places").
        cmp(
            "resistance on f1 between M1.d and M3.d",
            "resistance on f2 between M2.d and M4.d",
            1.8,
            1.0,
            1.0,
            &["M1", "M3"],
            &["f1"],
            &["M2", "M4"],
            &["f2"],
        ),
        cmp(
            "resistance on f1 between M1.d and M3.d",
            "resistance on f3 between M2.d and M6.d",
            1.5,
            1.0,
            1.0,
            &["M1", "M3"],
            &["f1"],
            &["M2", "M6"],
            &["f3"],
        ),
        cmp(
            "resistance on f1 between M1.d and M3.d",
            "resistance on f2 between M2.d and M4.d",
            1.2,
            1.0,
            1.0,
            &["M1", "M3"],
            &["f1"],
            &["M2", "M4"],
            &["f2"],
        ),
        // Row 1 (one-place fold, differing shares 0.70, 0.42, 0.18 -> not openable).
        cmp(
            "resistance on n_same between M5.d and M5.d",
            "resistance on p_same between M6.d and M6.d",
            1.70,
            1.0,
            1.0,
            &["M5"],
            &["n_same"],
            &["M6"],
            &["p_same"],
        ),
        cmp(
            "resistance on n_same between M5.d and M5.d",
            "resistance on p_same between M6.d and M6.d",
            1.42,
            1.0,
            1.0,
            &["M5"],
            &["n_same"],
            &["M6"],
            &["p_same"],
        ),
        cmp(
            "resistance on n_same between M5.d and M5.d",
            "resistance on p_same between M6.d and M6.d",
            1.18,
            1.0,
            1.0,
            &["M5"],
            &["n_same"],
            &["M6"],
            &["p_same"],
        ),
    ];
    // Rows 2..7 (6 singletons at shares 0.65 down to 0.25).
    for (idx, diff) in [0.65, 0.60, 0.55, 0.45, 0.35, 0.25].iter().enumerate() {
        let n = idx + 1;
        comparisons.push(cmp(
            &format!("resistance on n{n} between M1.g and M1.g"),
            &format!("resistance on p{n} between M2.g and M2.g"),
            1.0 + diff,
            1.0,
            1.0,
            &["M1"],
            &[&format!("n{n}")],
            &["M2"],
            &[&format!("p{n}")],
        ));
    }
    // Row 8 (past the first 8, multi-place fold × 2 at shares 0.15 and 0.05 with distinct places -> "show 2 entries").
    comparisons.push(cmp(
        "resistance on tail between M0.d and M1.s",
        "resistance on tail between M0.d and M2.s",
        1.15,
        1.0,
        1.0,
        &["M0", "M1"],
        &["tail"],
        &["M0", "M2"],
        &["tail"],
    ));
    comparisons.push(cmp(
        "resistance on tail between M0.d and M1.s",
        "resistance on tail_b between M0.d and M2.s",
        1.05,
        1.0,
        1.0,
        &["M0", "M1"],
        &["tail"],
        &["M0", "M2"],
        &["tail_b"],
    ));
    // Row 9 (past the first 8, one-place fold × 2 with identical share 0.04 -> not openable).
    comparisons.push(cmp(
        "resistance on n_eq between M7.s and M7.s",
        "resistance on p_eq between M8.s and M8.s",
        1.04,
        1.0,
        1.0,
        &["M7"],
        &["n_eq"],
        &["M8"],
        &["p_eq"],
    ));
    comparisons.push(cmp(
        "resistance on n_eq between M7.s and M7.s",
        "resistance on p_eq between M8.s and M8.s",
        1.04,
        1.0,
        1.0,
        &["M7"],
        &["n_eq"],
        &["M8"],
        &["p_eq"],
    ));
    let report = SymmetryReport {
        cell: "fixture".into(),
        pdk: PDK.into(),
        no_operating_point: "clocked".into(),
        comparisons,
        groups: vec![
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
        ],
        ..SymmetryReport::default()
    };
    symmetry_lines(&report, listed).expect("symmetry_lines")
}

fn fixture_tap_distance_line(
    listed: &Listed,
    block: &Block,
) -> signoff_table_rust_proto::ledare::signoff::table::Line {
    let report = SignoffReport {
        cell: "fixture".into(),
        pdk: PDK.into(),
        checked: vec!["tap_distance".into()],
        findings: vec![
            SignoffFinding {
                hazard: "tap_distance".into(),
                item: "M6".into(),
                x_um: Some(-0.34),
                y_um: Some(3.7),
                value: 5.28,
                limit: 6.0,
                ratio: 0.88,
                unit: "um".into(),
                ..SignoffFinding::default()
            },
            SignoffFinding {
                hazard: "tap_distance".into(),
                item: "M7".into(),
                x_um: Some(1.2),
                y_um: Some(3.7),
                value: 5.28,
                limit: 6.0,
                ratio: 0.88,
                unit: "um".into(),
                ..SignoffFinding::default()
            },
        ],
        ..SignoffReport::default()
    };
    signoff_line(
        "tap_distance",
        "SkyWater's latch-up rules",
        false,
        &|_| Section::of(false),
        &report,
        listed,
        block,
    )
    .expect("tap_distance")
}

fn fixture_voltages_lines(
    listed: &Listed,
    block: &Block,
) -> Vec<signoff_table_rust_proto::ledare::signoff::table::Line> {
    let mut terminals = Vec::new();
    // 11 gate-and-channel findings (2 accepted shortfalls + 9 passing) so both
    // the Lines detail table ("worst 8" / "all 11") and the Layout tab's
    // "The rest" section ("first 8" / "all 9") exercise truncation,
    // `Item.acceptance`, `at_most`, `accepted_as` ("inn: overshoot"),
    // `Unfinishing`, and `CheckedBy.estimates` (`estimated_gate_body_voltage`).
    terminals.push(VoltageFinding {
        item: "M1: V_GB".into(),
        device: "M1".into(),
        device_class: "core".into(),
        kind: "nmos".into(),
        quantity: "V_GB".into(),
        volts: 2.25,
        limit_v: 1.8,
        ratio: 1.25,
        over: true,
        beyond_v: 2.25,
        estimate: GATE_BODY.into(),
        state: "idle".into(),
        condition: "ff, 125 °C".into(),
        causes: vec![VoltageCause {
            node: "inn".into(),
            beyond_v: 0.45,
            volts: 2.25,
            ..VoltageCause::default()
        }],
        ..VoltageFinding::default()
    });
    for i in 2..=11 {
        // M2: V_GS is over (1.15, listed in `fixture_listed`), M3..M11 are <= 0.95
        // so all gate-and-channel shortfalls are listed -> produces Worst,
        // Acceptance (with `at_most` and `accepted_as`), and Unfinishing banner.
        let ratio = if i == 2 {
            1.15
        } else {
            0.95 - f64::from(i - 3) * 0.1
        };
        terminals.push(VoltageFinding {
            item: format!("M{i}: V_GS"),
            device: format!("M{i}"),
            device_class: "core".into(),
            kind: "nmos".into(),
            quantity: "V_GS".into(),
            volts: ratio * 1.8,
            limit_v: 1.8,
            ratio,
            over: ratio > 1.0,
            state: "idle".into(),
            condition: "ff, 125 °C".into(),
            sources: vec!["SkyWater's ranges".into()],
            ..VoltageFinding::default()
        });
    }
    // Junction finding past 1 within analysis tolerance (`over: false`).
    terminals.push(VoltageFinding {
        item: "MP: forward V_DB".into(),
        device: "MP".into(),
        device_class: "core".into(),
        kind: "pmos".into(),
        quantity: "forward V_DB".into(),
        volts: 0.1016,
        limit_v: 0.1,
        ratio: 1.016,
        over: false,
        state: "idle".into(),
        condition: "ff, 125 °C".into(),
        sources: vec!["SkyWater's ranges".into()],
        ..VoltageFinding::default()
    });

    // Two transient findings held by the block's own transient figure (one also
    // against `estimated_gate_body_voltage`, giving `rests_on.len() == 2`).
    let transients = vec![
        VoltageFinding {
            item: "MN: V_GB".into(),
            device: "MN".into(),
            device_class: "core".into(),
            kind: "nmos".into(),
            quantity: "V_GB".into(),
            volts: 2.106,
            limit_v: 1.95,
            ratio: 1.08,
            over: true,
            beyond_v: 2.106,
            estimate: GATE_BODY.into(),
            state: "cycling".into(),
            condition: "ff, 125 °C".into(),
            past: TimePast {
                fraction: 0.02,
                seconds: 2e-10,
                state: "cycling".into(),
                condition: "ff, 125 °C".into(),
                ..TimePast::default()
            }
            .into(),
            ..VoltageFinding::default()
        },
        VoltageFinding {
            item: "MP: V_GS".into(),
            device: "MP".into(),
            device_class: "core".into(),
            kind: "pmos".into(),
            quantity: "V_GS".into(),
            volts: 2.028,
            limit_v: 1.95,
            ratio: 1.04,
            over: true,
            beyond_v: 2.028,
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
    ];

    // Unlisted supply shortfall so `Voltages: supply` exercises `Failure`
    // (`.failbox`), unaccepted failing dot, and shortfall caption without
    // "(not accepted)" when no item of the line is accepted.
    let supplies = vec![VoltageFinding {
        item: "core: supply".into(),
        device: "core".into(),
        device_class: "core".into(),
        volts: 2.1,
        limit_v: 1.95,
        ratio: 2.1 / 1.95,
        over: true,
        sources: vec!["SkyWater's ranges".into()],
        ..VoltageFinding::default()
    }];

    let report = VoltagesReport {
        cell: "fixture".into(),
        pdk: PDK.into(),
        device_count: 11,
        declared: vec!["the DC state idle".into(), "the activity cycling".into()],
        kind: VoltageKind::MODEL_VALIDITY.into(),
        source: "SkyWater's ranges".into(),
        conditions: "ff, 125 °C".into(),
        supply_v: 2.1,
        states: vec!["idle".into()],
        activities: vec!["cycling".into()],
        supplies,
        terminals,
        transients,
        estimated: vec![EstimatedFigure {
            hazard: "voltages".into(),
            figure: "core: nmos".into(),
            field: "gate_body".into(),
            estimate: GATE_BODY.into(),
            firmness: "Ledare's rough estimate".into(),
            basis: "another PDK's rule".into(),
            source: "GF180MCU".into(),
            missing: "SkyWater's ranges give none".into(),
            held: 2,
            ..EstimatedFigure::default()
        }],
        ..VoltagesReport::default()
    };

    voltages_lines(&report, block, listed, None).expect("voltages_lines")
}

fn fixture_resistor_currents_line(
    listed: &Listed,
    block: &Block,
) -> signoff_table_rust_proto::ledare::signoff::table::Line {
    let report = ResistorCurrentsReport {
        cell: "fixture".into(),
        pdk: PDK.into(),
        declared: vec!["the DC state idle".into(), "the activity cycling".into()],
        kind: VoltageKind::MODEL_VALIDITY.into(),
        source: "SkyWater's res_high_po".into(),
        conditions: "ff, 125 °C".into(),
        states: vec!["idle".into()],
        activities: vec!["cycling".into()],
        transients_unchecked: "no figure holds activity peaks".into(),
        resistor_count: 1,
        resistors: vec![ResistorCurrentFinding {
            item: "RZ".into(),
            device_class: "poly_high".into(),
            width_um: 1.05,
            ma: 1.4175e-15,
            ma_per_um: 1.35e-15,
            state: "idle".into(),
            condition: "ff, 125 °C".into(),
            limit_ma_per_um: 0.5,
            ratio: 2.7e-15,
            over: false,
            ..ResistorCurrentFinding::default()
        }],
        transients: vec![ResistorCurrentFinding {
            item: "RZ".into(),
            device_class: "poly_high".into(),
            width_um: 1.05,
            ma: 0.01,
            ma_per_um: 0.0095,
            state: "cycling".into(),
            condition: "ff, 125 °C".into(),
            unchecked: "no figure holds activity peaks".into(),
            ..ResistorCurrentFinding::default()
        }],
        ..ResistorCurrentsReport::default()
    };
    resistor_currents_line(&report, block, listed, "resistor_currents").expect("resistor_currents")
}

fn fixture_gaps_alike_line() -> signoff_table_rust_proto::ledare::signoff::table::Line {
    let report = SignoffReport {
        cell: "fixture".into(),
        pdk: PDK.into(),
        stated_gaps_alike: vec![StatedGapsAlike {
            path: "X1".into(),
            why: "symmetric".into(),
            gaps: vec![
                StatedGap {
                    upper: "a".into(),
                    lower: "b".into(),
                    width: BIG_GAP,
                    ..StatedGap::default()
                },
                StatedGap {
                    upper: "c".into(),
                    lower: "d".into(),
                    width: BIG_GAP + 1,
                    ..StatedGap::default()
                },
            ],
            ..StatedGapsAlike::default()
        }],
        ..SignoffReport::default()
    };
    gaps_alike_line(&report)
}

fn fixture_poly_lines(
    listed: &Listed,
    block: &Block,
) -> (
    signoff_table_rust_proto::ledare::signoff::table::Line,
    signoff_table_rust_proto::ledare::signoff::table::Line,
) {
    // Opted-out line (`joined: false` because of trailing full stop in reason).
    let opted_out_report = PolyCurrentsReport {
        cell: "fixture".into(),
        pdk: PDK.into(),
        poly_shapes: 4,
        unchecked: "no DC state".into(),
        ..PolyCurrentsReport::default()
    };
    let poly_currents = poly_currents_line(&opted_out_report, listed, block, "poly_currents")
        .expect("poly_currents");

    // Unchecked `joined: true` line whose `sentences[0]` is a `LeftOut` sentence.
    let narrow_report = PolyCurrentsReport {
        cell: "fixture".into(),
        pdk: PDK.into(),
        poly_shapes: 4,
        declared: vec!["the activity cycling".into()],
        no_operating_point: "switching block".into(),
        source: "GF180MCU design manual".into(),
        conditions: "ff, 125 °C".into(),
        activities: vec!["cycling".into()],
        activities_unchecked: "holds DC states alone".into(),
        ..PolyCurrentsReport::default()
    };
    let narrow_poly =
        poly_currents_line(&narrow_report, listed, block, "narrow_poly").expect("narrow_poly");

    (poly_currents, narrow_poly)
}

fn fixture_contact_coverage_line(
    answers: &Fixture,
    listed: &Listed,
    block: &Block,
) -> signoff_table_rust_proto::ledare::signoff::table::Line {
    let report = SignoffReport {
        cell: "fixture".into(),
        pdk: PDK.into(),
        checked: vec!["contact_coverage".into()],
        findings: vec![SignoffFinding {
            hazard: "contact_coverage".into(),
            item: "M1".into(),
            x_um: Some(-0.2075),
            y_um: Some(0.5525),
            value: 0.4,
            limit: 1.0,
            ratio: 0.4,
            unit: "um".into(),
            ..SignoffFinding::default()
        }],
        ..SignoffReport::default()
    };
    let line = signoff_line(
        "contact_coverage",
        "SkyWater's contact rules",
        true,
        &|_| Section::of(true),
        &report,
        listed,
        block,
    )
    .expect("contact_coverage");
    as_guideline(
        &list_rust_proto::ledare::CheckEntry {
            key: "contact_coverage".into(),
            ..Default::default()
        },
        &answers.tool,
        line,
    )
    .expect("as_guideline")
}

fn fixture_redundant_cuts_line(
    answers: &Fixture,
    listed: &Listed,
    block: &Block,
) -> signoff_table_rust_proto::ledare::signoff::table::Line {
    let cut_rect = |i: i64| Rect {
        x0: 1000 + i * 500,
        y0: 2000,
        x1: 1200 + i * 500,
        y1: 2200,
        ..Rect::default()
    };
    let report = SignoffReport {
        cell: "fixture".into(),
        pdk: PDK.into(),
        checked: vec!["redundant_cuts".into()],
        stated: vec![
            StatedSingleCuts {
                item: "vss: via1".into(),
                cuts: 5,
                why: "tight bus pitch".into(),
                singles: (0..5).map(cut_rect).collect(),
                ..StatedSingleCuts::default()
            },
            StatedSingleCuts {
                item: "nb: via1".into(),
                cuts: 4,
                why: "narrow finger".into(),
                singles: (0..4).map(cut_rect).collect(),
                ..StatedSingleCuts::default()
            },
            StatedSingleCuts {
                item: "clk: via1".into(),
                cuts: 3,
                why: "clock stub".into(),
                singles: (0..3).map(cut_rect).collect(),
                ..StatedSingleCuts::default()
            },
        ],
        ..SignoffReport::default()
    };
    let line = signoff_line(
        "redundant_cuts",
        "SkyWater's periphery rules, x.18",
        true,
        &|_| Section::of(true),
        &report,
        listed,
        block,
    )
    .expect("redundant_cuts");
    as_guideline(
        &list_rust_proto::ledare::CheckEntry {
            key: "redundant_cuts".into(),
            purposes: vec![
                list_rust_proto::ledare::SpecHeldPurposeKind::SPEC_HELD_PURPOSE_MANUFACTURING_YIELD
                    .into(),
                list_rust_proto::ledare::SpecHeldPurposeKind::SPEC_HELD_PURPOSE_RELIABILITY.into(),
            ],
            ..Default::default()
        },
        &answers.tool,
        line,
    )
    .expect("as_guideline")
}

fn fixture_deck_guideline_lines() -> Vec<signoff_table_rust_proto::ledare::signoff::table::Line> {
    let drc_report = DrcReport {
        cell: "fixture".into(),
        pdk: PDK.into(),
        guideline_findings: 4,
        guidelines: vec![
            Rule {
                name: "DMF.5_Via1_Metal1".into(),
                guideline: "DMF.5".into(),
                title: "Route end pads".into(),
                kind: GUIDELINE_KIND.into(),
                purposes: vec![GuidelinePurpose::manufacturing_yield.into()],
                violations: vec![
                    Violation {
                        places: vec![DrcPlace {
                            cell: "fixture".into(),
                            value: "cut at (1.0, 2.0)".into(),
                            bounds_nm: DrcRect {
                                x0: 1000,
                                y0: 2000,
                                x1: 1260,
                                y1: 2260,
                                ..DrcRect::default()
                            }
                            .into(),
                            ..DrcPlace::default()
                        }],
                        ..Violation::default()
                    },
                    Violation {
                        places: vec![DrcPlace {
                            cell: "fixture".into(),
                            value: "cut at (3.0, 2.0)".into(),
                            bounds_nm: DrcRect {
                                x0: 3000,
                                y0: 2000,
                                x1: 3260,
                                y1: 2260,
                                ..DrcRect::default()
                            }
                            .into(),
                            ..DrcPlace::default()
                        }],
                        ..Violation::default()
                    },
                ],
                ..Rule::default()
            },
            Rule {
                name: "G1_M1".into(),
                guideline: "G1".into(),
                title: "Child metal width".into(),
                kind: GUIDELINE_KIND.into(),
                purposes: vec![GuidelinePurpose::manufacturing_yield.into()],
                violations: vec![Violation {
                    places: vec![DrcPlace {
                        cell: "CHILD".into(),
                        variant: "m90".into(),
                        value: "edge-pair in CHILD$m90".into(),
                        bounds_nm: DrcRect {
                            x0: 1000,
                            y0: 2000,
                            x1: 3000,
                            y1: 2100,
                            ..DrcRect::default()
                        }
                        .into(),
                        first_placement: DrcPlacement {
                            mirror: true,
                            angle_degrees: 180.0,
                            magnification: 1.0,
                            dx_nm: 20000,
                            dy_nm: 0,
                            ..DrcPlacement::default()
                        }
                        .into(),
                        ..DrcPlace::default()
                    }],
                    ..Violation::default()
                }],
                ..Rule::default()
            },
            // Two variants' boxes and a top-cell one in one finding, to show
            // the mixed form of the words: a real guideline deck's finding has
            // all its boxes in one cell or variant, and only a deck rule's
            // item mixes them.
            Rule {
                name: "G1_M2".into(),
                guideline: "G1".into(),
                title: "Child metal width".into(),
                kind: GUIDELINE_KIND.into(),
                purposes: vec![GuidelinePurpose::manufacturing_yield.into()],
                violations: vec![Violation {
                    places: vec![
                        DrcPlace {
                            cell: "CHILD".into(),
                            variant: "r0".into(),
                            value: "edge-pair in CHILD$r0".into(),
                            bounds_nm: DrcRect {
                                x0: 1000,
                                y0: 2000,
                                x1: 3000,
                                y1: 2100,
                                ..DrcRect::default()
                            }
                            .into(),
                            first_placement: DrcPlacement {
                                mirror: false,
                                angle_degrees: 0.0,
                                magnification: 1.0,
                                dx_nm: 0,
                                dy_nm: 0,
                                ..DrcPlacement::default()
                            }
                            .into(),
                            ..DrcPlace::default()
                        },
                        DrcPlace {
                            cell: "CHILD".into(),
                            variant: "m90".into(),
                            value: "edge-pair in CHILD$m90".into(),
                            bounds_nm: DrcRect {
                                x0: 1000,
                                y0: 2000,
                                x1: 3000,
                                y1: 2100,
                                ..DrcRect::default()
                            }
                            .into(),
                            first_placement: DrcPlacement {
                                mirror: true,
                                angle_degrees: 180.0,
                                magnification: 1.0,
                                dx_nm: 20000,
                                dy_nm: 0,
                                ..DrcPlacement::default()
                            }
                            .into(),
                            ..DrcPlace::default()
                        },
                        DrcPlace {
                            cell: "fixture".into(),
                            value: "edge-pair in top".into(),
                            bounds_nm: DrcRect {
                                x0: 5000,
                                y0: 2000,
                                x1: 6000,
                                y1: 2100,
                                ..DrcRect::default()
                            }
                            .into(),
                            ..DrcPlace::default()
                        },
                    ],
                    ..Violation::default()
                }],
                ..Rule::default()
            },
            Rule {
                name: "DF.1b".into(),
                guideline: "DF.1b".into(),
                title: "Diff spacing".into(),
                kind: GUIDELINE_KIND.into(),
                purposes: vec![GuidelinePurpose::manufacturing_yield.into()],
                ..Rule::default()
            },
            Rule {
                name: "PL.1a".into(),
                guideline: "PL.1a".into(),
                title: "Poly spacing".into(),
                kind: GUIDELINE_KIND.into(),
                purposes: vec![GuidelinePurpose::reliability.into()],
                ..Rule::default()
            },
        ],
        guideline_origins: vec![
            GuidelineOrigin {
                source: SOURCE_GENERATED.into(),
                ..GuidelineOrigin::default()
            },
            GuidelineOrigin {
                source: SOURCE_GENERATED.into(),
                ..GuidelineOrigin::default()
            },
            GuidelineOrigin {
                source: SOURCE_GENERATED.into(),
                ..GuidelineOrigin::default()
            },
            GuidelineOrigin {
                source: SOURCE_GENERATED.into(),
                ..GuidelineOrigin::default()
            },
        ],
        ..DrcReport::default()
    };

    let signoff = SignoffReport {
        cell: "fixture".into(),
        pdk: PDK.into(),
        end_pads: vec![
            EndPadFinding {
                cell: "fixture".into(),
                metal: "m1".into(),
                cut: Shape {
                    layer: "via1".into(),
                    net: "clk".into(),
                    rect: Rect {
                        x0: 1000,
                        y0: 2000,
                        x1: 1260,
                        y1: 2260,
                        ..Rect::default()
                    }
                    .into(),
                    ..Shape::default()
                }
                .into(),
                status: EndPadStatus::END_PAD_BLOCKED.into(),
                why: "poly-to-diffusion spacing".into(),
                ..EndPadFinding::default()
            },
            EndPadFinding {
                cell: "fixture".into(),
                metal: "m1".into(),
                cut: Shape {
                    layer: "via1".into(),
                    net: "clk".into(),
                    rect: Rect {
                        x0: 3000,
                        y0: 2000,
                        x1: 3260,
                        y1: 2260,
                        ..Rect::default()
                    }
                    .into(),
                    ..Shape::default()
                }
                .into(),
                status: EndPadStatus::END_PAD_BLOCKED.into(),
                why: "poly-to-diffusion spacing".into(),
                ..EndPadFinding::default()
            },
        ],
        ..SignoffReport::default()
    };

    let package = Package {
        end_pads: vec!["DMF.5".into()],
        ..Package::default()
    };
    package_guidelines(&drc_report, &[], &package, Some(&signoff)).expect("package_guidelines")
}

fn fixture_table() -> SignoffTable {
    let block = fixture_block();
    let listed = fixture_listed();
    let answers = fixture_answers();

    let (drc, antenna) = fixture_drc_and_antenna_lines(&answers, &listed);
    let (symmetry, drops) = fixture_symmetry_lines(&listed);
    let mut slots = vec![
        Slot::line(drc),
        Slot::line(antenna),
        Slot::line(fixture_matching_line(&listed, &block)),
        Slot::line(symmetry),
        Slot::line(drops),
        Slot::line(fixture_tap_distance_line(&listed, &block)),
    ];
    for line in fixture_voltages_lines(&listed, &block) {
        slots.push(Slot::line(line));
    }
    slots.push(Slot::line(fixture_resistor_currents_line(&listed, &block)));
    slots.push(Slot::line(fixture_gaps_alike_line()));
    let (poly_currents, narrow_poly) = fixture_poly_lines(&listed, &block);
    slots.push(Slot::line(poly_currents));
    slots.push(Slot::line(narrow_poly));
    slots.push(Slot::line(fixture_contact_coverage_line(
        &answers, &listed, &block,
    )));
    slots.push(Slot::line(fixture_redundant_cuts_line(
        &answers, &listed, &block,
    )));
    for line in fixture_deck_guideline_lines() {
        slots.push(Slot::line(line));
    }

    let processes = vec![process_table_with_unimplemented(
        PDK,
        &slots,
        vec![
            signoff_table_rust_proto::ledare::signoff::table::UnimplementedEntry {
                key: "aging".into(),
                check: "Aging".into(),
                reason: "SkyWater gives no figure for hot carriers, `BTI` or `TDDB`".into(),
                ..Default::default()
            },
            signoff_table_rust_proto::ledare::signoff::table::UnimplementedEntry {
                key: "self_heating".into(),
                check: "Self-heating".into(),
                reason: "SkyWater gives no thermal resistances".into(),
                ..Default::default()
            },
        ],
    )];
    let intro = introduction(&processes);
    SignoffTable {
        target: "//blocks/fixture:fixture_signoff_table".into(),
        block: block.label,
        introduction: intro,
        processes,
        ..SignoffTable::default()
    }
}

fn fixture_no_shortfalls_table() -> SignoffTable {
    let block = fixture_block();
    let listed = Listed::default();
    let answers = fixture_answers();
    let slots = vec![
        Slot::line(fixture_tap_distance_line(&listed, &block)),
        Slot::line(fixture_contact_coverage_line(&answers, &listed, &block)),
    ];
    let processes = vec![process_table(PDK, &slots)];
    let intro = introduction(&processes);
    SignoffTable {
        target: "//blocks/fixture:fixture_no_shortfalls_signoff_table".into(),
        block: block.label,
        introduction: intro,
        processes,
        ..SignoffTable::default()
    }
}

fn fixture_no_shortfalls_unplaced_table() -> SignoffTable {
    let block = fixture_block();
    let listed = Listed::default();
    let answers = fixture_answers();
    let supply_report = VoltagesReport {
        cell: "fixture".into(),
        pdk: PDK.into(),
        device_count: 1,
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
        ..VoltagesReport::default()
    };
    let mut slots = vec![Slot::line(fixture_tap_distance_line(&listed, &block))];
    for line in voltages_lines(&supply_report, &block, &listed, None).expect("voltages_lines") {
        slots.push(Slot::line(line));
    }
    slots.push(Slot::line(fixture_contact_coverage_line(
        &answers, &listed, &block,
    )));
    let processes = vec![process_table(PDK, &slots)];
    let intro = introduction(&processes);
    SignoffTable {
        target: "//blocks/fixture:fixture_no_shortfalls_unplaced_signoff_table".into(),
        block: block.label,
        introduction: intro,
        processes,
        ..SignoffTable::default()
    }
}

fn fixture_postlayout_subset_table() -> SignoffTable {
    let block = fixture_block();
    let listed = Listed::default();
    let make_report = |netlist: Netlist, subsets: Vec<PostlayoutSubset>| SpecReport {
        pdk: PDK.into(),
        block: block.label.clone(),
        module: "fixture".into(),
        netlist: netlist.into(),
        measurements: vec![Measurement {
            test: "test_drop".into(),
            label: "vdd".into(),
            holds: Holds::SUPPLY_WIRING.into(),
            value: 0.05,
            passed: true,
            relative_margin: 0.5,
            limit: buffa::MessageField::some(Limit {
                kind: Some(LimitKind::AtMost(0.1)),
                ..Limit::default()
            }),
            ..Measurement::default()
        }],
        postlayout_subsets: subsets,
        ..SpecReport::default()
    };
    let before = vec![make_report(Netlist::SCHEMATIC, Vec::new())];
    let after = vec![make_report(
        Netlist::EXTRACTED,
        vec![PostlayoutSubset {
            test: "test_drop".into(),
            full_conditions: 15,
            subset_conditions: 2,
            why: "extracted transient dominates runtime".into(),
            ..PostlayoutSubset::default()
        }],
    )];
    let circuit = CircuitPackage {
        top: "fixture".into(),
        modules: vec![Module {
            name: "fixture".into(),
            ports: vec![Port {
                name: "vdd".into(),
                role: Role::SUPPLY.into(),
                ..Port::default()
            }],
            ..Module::default()
        }],
        ..CircuitPackage::default()
    };
    let guidelines = vec![SpecHeldGuideline {
        title: "Top metal for supply and ground".into(),
        holds: Holds::SUPPLY_WIRING.into(),
        source: "SkyWater wiring guidelines".into(),
        purposes: vec![PurposeAttribution {
            purpose: GuidelinePurpose::electrical_performance.into(),
            source: PurposeSource::stated.into(),
            ..PurposeAttribution::default()
        }],
        ..SpecHeldGuideline::default()
    }];
    let mut slots = vec![Slot::line(
        spec_line(&before, &after, &listed, true).expect("spec_line"),
    )];
    for line in spec_held_lines(
        &guidelines,
        &circuit,
        &SimulatorFacts::default(),
        &before,
        &after,
        &listed,
        true,
    )
    .expect("spec_held_lines")
    {
        slots.push(Slot::line(line));
    }
    let processes = vec![process_table(PDK, &slots)];
    let intro = introduction(&processes);
    SignoffTable {
        target: "//blocks/fixture:fixture_postlayout_subset_signoff_table".into(),
        block: block.label,
        introduction: intro,
        processes,
        ..SignoffTable::default()
    }
}

fn main() -> ExitCode {
    let flag = |name: &str| {
        std::env::args()
            .skip(1)
            .find_map(|a| a.strip_prefix(name).map(str::to_owned))
    };
    let (
        Some(page_path),
        Some(frag_path),
        Some(two_tabs_path),
        Some(no_shortfalls_path),
        Some(no_shortfalls_unplaced_path),
        Some(postlayout_subset_path),
    ) = (
        flag("--page="),
        flag("--fragment="),
        flag("--two-tabs="),
        flag("--no-shortfalls="),
        flag("--no-shortfalls-unplaced="),
        flag("--postlayout-subset="),
    )
    else {
        eprintln!(
            "fixture_page: --page, --fragment, --two-tabs, --no-shortfalls, --no-shortfalls-unplaced, and --postlayout-subset are required"
        );
        return ExitCode::FAILURE;
    };
    let table = fixture_table();
    let problems = consistent(&table);
    if !problems.is_empty() {
        eprintln!(
            "fixture_page: gate::consistent failed:\n{}",
            problems.join("\n")
        );
        return ExitCode::FAILURE;
    }
    let no_shortfalls_table = fixture_no_shortfalls_table();
    let ns_problems = consistent(&no_shortfalls_table);
    if !ns_problems.is_empty() {
        eprintln!(
            "fixture_page: no_shortfalls gate::consistent failed:\n{}",
            ns_problems.join("\n")
        );
        return ExitCode::FAILURE;
    }
    let no_shortfalls_unplaced_table = fixture_no_shortfalls_unplaced_table();
    let nsu_problems = consistent(&no_shortfalls_unplaced_table);
    if !nsu_problems.is_empty() {
        eprintln!(
            "fixture_page: no_shortfalls_unplaced gate::consistent failed:\n{}",
            nsu_problems.join("\n")
        );
        return ExitCode::FAILURE;
    }
    let postlayout_subset_table = fixture_postlayout_subset_table();
    let subset_problems = consistent(&postlayout_subset_table);
    if !subset_problems.is_empty() {
        eprintln!(
            "fixture_page: postlayout_subset gate::consistent failed:\n{}",
            subset_problems.join("\n")
        );
        return ExitCode::FAILURE;
    }
    let opts = Options {
        id: Some("fixture-signoff".to_owned()),
        ..Options::default()
    };
    let page = match signoff_view::render(&table, PDK, &opts, false) {
        Ok(html) => html,
        Err(why) => {
            eprintln!("fixture_page: {why}");
            return ExitCode::FAILURE;
        }
    };
    let frag = match signoff_view::render(&table, PDK, &opts, true) {
        Ok(html) => html,
        Err(why) => {
            eprintln!("fixture_page: {why}");
            return ExitCode::FAILURE;
        }
    };
    let stub_layout_fragment = concat!(
        "<div id=\"fixture-layout\" class=\"ledare-view layout-view\" style=\"display:block;height:480px\">",
        "<template shadowrootmode=\"open\"><div class=\"shell\"><div class=\"stub-layout\">Stub layout</div></div></template>",
        "<script>(function(){",
        "var h=document.currentScript?document.currentScript.parentElement:this;",
        "if(!h||h._layoutView)return;",
        "var calls=[];",
        "var configureCalls=[];",
        "h._layoutView={",
        "calls:calls,",
        "configureCalls:configureCalls,",
        "onFocus:null,",
        "configure:function(opts){configureCalls.push(opts);return opts;},",
        "focus:function(spec){",
        "calls.push(spec);",
        "if(typeof h._layoutView.onFocus===\"function\")return h._layoutView.onFocus(spec);",
        "var shown={nets:[],devices:[],layer:null,cells:[],boxes:0,points:0,truncated:false};",
        "var missing={nets:[],devices:[],layer:null,cells:[],boxes:[],points:[]};",
        "if(!spec)return{shown:shown,missing:missing};",
        "if(Array.isArray(spec.nets))shown.nets=spec.nets.slice();",
        "if(Array.isArray(spec.devices))shown.devices=spec.devices.slice();",
        "if(typeof spec.layer===\"string\"&&spec.layer){",
        "if(shown.nets.length>0||shown.devices.length===0)shown.layer=spec.layer;",
        "else missing.layer=spec.layer;",
        "}",
        "if(Array.isArray(spec.boxes))shown.boxes+=spec.boxes.length;",
        "if(Array.isArray(spec.cellBoxes)){",
        "for(var i=0;i<spec.cellBoxes.length;i++){",
        "var cb=spec.cellBoxes[i];",
        "if(cb&&Array.isArray(cb.boxes)&&cb.boxes.length>0){",
        "if(shown.cells.indexOf(cb.cell)<0)shown.cells.push(cb.cell);",
        "shown.boxes+=cb.boxes.length;",
        "}",
        "}",
        "}",
        "if(Array.isArray(spec.points))shown.points=spec.points.length;",
        "return{shown:shown,missing:missing};",
        "},",
        "destroy:function(){delete h._layoutView;}",
        "};",
        "})();</script>",
        "</div>",
    );
    let two_tabs_opts = Options {
        id: Some("fixture-signoff".to_owned()),
        layout: Some(stub_layout_fragment.to_owned()),
        ..Options::default()
    };
    let two_tabs_page = match signoff_view::render(&table, PDK, &two_tabs_opts, false) {
        Ok(html) => html,
        Err(why) => {
            eprintln!("fixture_page: {why}");
            return ExitCode::FAILURE;
        }
    };
    let no_shortfalls_page =
        match signoff_view::render(&no_shortfalls_table, PDK, &two_tabs_opts, false) {
            Ok(html) => html,
            Err(why) => {
                eprintln!("fixture_page: {why}");
                return ExitCode::FAILURE;
            }
        };
    let no_shortfalls_unplaced_page =
        match signoff_view::render(&no_shortfalls_unplaced_table, PDK, &two_tabs_opts, false) {
            Ok(html) => html,
            Err(why) => {
                eprintln!("fixture_page: {why}");
                return ExitCode::FAILURE;
            }
        };
    let postlayout_subset_page =
        match signoff_view::render(&postlayout_subset_table, PDK, &opts, false) {
            Ok(html) => html,
            Err(why) => {
                eprintln!("fixture_page: {why}");
                return ExitCode::FAILURE;
            }
        };
    for (path, text) in [
        (&page_path, page),
        (&frag_path, frag),
        (&two_tabs_path, two_tabs_page),
        (&no_shortfalls_path, no_shortfalls_page),
        (&no_shortfalls_unplaced_path, no_shortfalls_unplaced_page),
        (&postlayout_subset_path, postlayout_subset_page),
    ] {
        if let Err(err) = std::fs::write(path, text) {
            eprintln!("fixture_page: {path}: {err}");
            return ExitCode::FAILURE;
        }
    }
    ExitCode::SUCCESS
}

#[cfg(test)]
mod tests {
    use signoff_table_rust_proto::ledare::signoff::table::Family;

    use super::*;

    #[test]
    fn fixture_table_passes_signoff_table_gate_with_every_family_set() {
        for table in [
            fixture_table(),
            fixture_no_shortfalls_table(),
            fixture_no_shortfalls_unplaced_table(),
            fixture_postlayout_subset_table(),
        ] {
            let problems = consistent(&table);
            assert!(
                problems.is_empty(),
                "fixture SignoffTable failed gate::consistent:\n{}",
                problems.join("\n")
            );
            for process in &table.processes {
                for part in &process.parts {
                    for line in &part.lines {
                        let family = line.family.as_known();
                        assert!(
                            family.is_some_and(|f| f != Family::FAMILY_UNSPECIFIED),
                            "line {:?} has unspecified family: {:?}",
                            line.check,
                            line.family
                        );
                    }
                }
            }
            signoff_table::render::render(&table).expect("fixture table renders to markdown");
        }
    }
}
