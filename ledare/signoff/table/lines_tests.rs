// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The table's lines in table.py's order, and the lines that MR 2 ports:
//! Layout, LVS, Spec without a spec and a hazard that the descriptor
//! doesn't answer; their order read on each PDK's real list and the
//! configurations that its lines quote; and what `Slot::line` does to a
//! family's line, as table.py's `lines` does.

use lvs_report_rust_proto::ledare::{ExtractionWarning, LvsReport};
use signoff_tool_rust_proto::ledare::SignoffToolConfig;
use spec_report_rust_proto::ledare::{SpecReport, spec_report::Netlist};

use super::*;
use crate::inputs::ProcessInputs;
use crate::pool_shared::testing::{configured, pdk_list};

/// A process's inputs on `pdk`, its list and the configurations of its
/// build, its every report there.
fn inputs(pdk: &str) -> ProcessInputs {
    let mut found = configured(
        pdk,
        ProcessInputs {
            pdk: "pdk".to_string(),
            list: pdk_list(pdk),
            ..Default::default()
        },
    );
    let reports = &mut found.reports;
    reports.drc = Some(Default::default());
    reports.lvs = Some(LvsReport {
        netlists_match: true,
        properties_match: true,
        ..Default::default()
    });
    reports.signoff = Some(Default::default());
    reports.matching = Some(Default::default());
    reports.symmetry = Some(Default::default());
    reports.electromigration = Some(Default::default());
    reports.voltages = Some(Default::default());
    reports.resistor_currents = Some(Default::default());
    reports.preferred_resistor_currents = Some(Default::default());
    reports.high_voltage_wells = Some(Default::default());
    reports.poly_currents = Some(Default::default());
    reports.narrow_poly = Some(Default::default());
    reports.hot_carriers = Some(Default::default());
    reports.diode_bias = Some(Default::default());
    reports.circuit = Some(circuit_rust_proto::ledare::Package {
        modules: vec![circuit_rust_proto::ledare::Module {
            name: "top".to_string(),
            ..Default::default()
        }],
        top: "top".to_string(),
        ..Default::default()
    });
    reports.spec = vec![spec_report(Netlist::SCHEMATIC)];
    reports.postlayout = vec![spec_report(Netlist::EXTRACTED)];
    found
}

/// A spec check's report of `netlist`, of one expectation, met.
fn spec_report(netlist: Netlist) -> SpecReport {
    SpecReport {
        netlist: netlist.into(),
        measurements: vec![measurement_rust_proto::ledare::Measurement {
            test: "test_delay".to_string(),
            label: "delay".to_string(),
            passed: true,
            ..Default::default()
        }],
        ..Default::default()
    }
}

fn block(layout: bool, spec: bool) -> Block {
    Block {
        layout,
        spec,
        ..Default::default()
    }
}

/// The words of each slot: a listed line's check, "(listed)" after it, or
/// an Unlisted one's.
fn named(slots: &[Slot]) -> Vec<String> {
    slots
        .iter()
        .map(|slot| match &slot.composed {
            Composed::Listed(line) => format!("{} (listed)", line.check),
            Composed::Unlisted => slot.check.clone(),
        })
        .collect()
}

/// A block with a layout and a spec: DRC, LVS, matching's two, symmetry,
/// the drops, the gaps held equal, the hazards in the catalogue's order,
/// the voltages' five rows in their place, the spec, the guideline deck's
/// outputs, G13's and the rows' lines where the descriptor states their
/// figures, and the spec-held guidelines; the ported ones' families below.
#[test]
fn a_blocks_lines_in_order() {
    let mut on = inputs("sky130A");
    on.descriptor.layout = buffa::MessageField::some(pdk_rust_proto::ledare::LayoutRules {
        relaxed_line_width_percent: Some(10),
        relaxed_step_percent: Some(10),
        ..Default::default()
    });
    let found = slots(&block(true, true), &on).expect("slots");
    let names = named(&found);
    assert_eq!(
        names[..8],
        [
            "DRC (listed)",
            "LVS (listed)",
            "Matching (listed)",
            "Matched pair size (listed)",
            "Symmetry (listed)",
            "Drops (listed)",
            "Gaps held equal",
            names[7].as_str(),
        ]
    );
    let at = |name: &str| {
        names
            .iter()
            .position(|n| n == name)
            .unwrap_or_else(|| panic!("{name}"))
    };
    let voltages = at("Voltages: supply");
    assert_eq!(
        names[voltages..voltages + 5],
        [
            "Voltages: supply",
            "Voltages: gate and channel",
            "Voltages: junctions",
            "Voltages: passives",
            "Voltages: transients",
        ]
    );
    let spec = at("Spec (listed)");
    assert!(at("Tap distance (listed)") < spec && at("Electromigration (listed)") < spec);
    assert_eq!(
        names[at("Spec (listed)")..],
        [
            "Spec (listed)",
            "Relaxed metal line width (listed)",
            "Relaxed step gate end (listed)"
        ]
    );
    let well_bias = &found[at("Well bias (listed)")];
    assert_eq!(
        (well_bias.family, well_bias.basis),
        (Family::SIGNOFF, Basis::GUIDELINE)
    );
    assert_eq!(
        found[at("Electromigration (listed)")].family,
        Family::ELECTROMIGRATION
    );
    assert_eq!(found[at("Antenna (listed)")].family, Family::DECK);
    // Every family's lines: LVS, DRC, the deck's, the gaps', the fill's, G13's and the
    // rows', the sign-off report's hazards and those that the PDK answers
    // unchecked, a guideline's through `as_guideline`, the matching lines,
    // symmetry and the drops, the spec, the voltage rows, Unlisted of an
    // empty report, the checks of the pool, electromigration and poly.
    assert!(found.iter().all(|s| {
        [
            Family::LVS,
            Family::MATCHING,
            Family::DRC,
            Family::DECK,
            Family::GAPS_ALIKE,
            Family::FILL_REMOVED,
            Family::FILL_MIRRORED,
            Family::G13,
            Family::ROWS,
            Family::SIGNOFF,
            Family::UNANSWERED,
            Family::SPEC,
            Family::SYMMETRY,
            Family::DROPS,
            Family::COUPLING_PLACEMENT,
            Family::VOLTAGES,
            Family::ELECTROMIGRATION,
            Family::POLY_CURRENTS,
            Family::RESISTOR_CURRENTS,
            Family::HIGH_VOLTAGE_WELLS,
            Family::HOT_CARRIERS,
            Family::DIODE_BIAS,
        ]
        .contains(&s.family)
    }));
    assert!(
        well_bias
            .listed()
            .is_some_and(|line| line.basis.as_known() == Some(Basis::GUIDELINE))
    );
}

/// A sign-off hazard's failure names the part of the exceptions file that
/// the list gives each item, as the exceptions' validation reads it: on
/// gf180mcuD, whose list gives the well bias a guideline's basis, an item of
/// its own in `guideline_declines`, and one that the list gives a rule's
/// basis (`item_basis`) in `known_violations`.
#[test]
fn a_signoff_line_names_each_item_s_part_by_the_list() {
    let mut on = inputs("gf180mcuD");
    let well_bias = on
        .list
        .checks
        .iter_mut()
        .find(|entry| entry.key == "well_bias")
        .expect("gf180mcuD lists the well bias");
    assert_eq!(
        well_bias.basis.as_known(),
        Some(CheckBasis::CHECK_BASIS_GUIDELINE)
    );
    well_bias
        .item_basis
        .insert("M5".into(), CheckBasis::CHECK_BASIS_RULE.into());
    let breaks = |item: &str| report_rust_proto::ledare::SignoffFinding {
        hazard: "well_bias".into(),
        item: item.into(),
        ..Default::default()
    };
    on.reports.signoff = Some(report_rust_proto::ledare::SignoffReport {
        pdk: "gf180mcuD".into(),
        checked: vec!["well_bias".into()],
        findings: vec![breaks("M4"), breaks("M5")],
        ..Default::default()
    });
    let found = slots(&block(true, false), &on).expect("slots");
    let line = found
        .iter()
        .filter_map(Slot::listed)
        .find(|line| line.key == "well_bias")
        .expect("the well bias's line");
    assert!(
        line.result.contains(
            "well_bias: M4: breaks the rule, which guideline_declines doesn't list on gf180mcuD"
        ),
        "{}",
        line.result
    );
    assert!(
        line.result.contains(
            "well_bias: M5: breaks the rule, which known_violations doesn't list on gf180mcuD"
        ),
        "{}",
        line.result
    );
}

/// gf180mcuD's spec-held guidelines follow its rows' lines, each by its
/// title, keyed by what holds it, of a block with a resistor and a supply.
#[test]
fn the_spec_held_guidelines_last() {
    use circuit_rust_proto::ledare::__buffa::oneof::{device::Kind, module::Body};
    use circuit_rust_proto::ledare::{Device, Module, Netlist, Package, PdkResistor, Port, port};
    let mut on = inputs("gf180mcuD");
    on.reports.circuit = Some(Package {
        modules: vec![Module {
            name: "top".to_string(),
            ports: vec![Port {
                name: "vdd".to_string(),
                role: port::Role::SUPPLY.into(),
                ..Default::default()
            }],
            body: Some(Body::Netlist(Box::new(Netlist {
                devices: vec![Device {
                    kind: Some(Kind::PdkResistor(Box::new(PdkResistor {
                        device_class: "poly_high".to_string(),
                        cell: "ppolyf_u_1k".to_string(),
                        ..Default::default()
                    }))),
                    ..Default::default()
                }],
                ..Default::default()
            }))),
            ..Default::default()
        }],
        top: "top".to_string(),
        ..Default::default()
    });
    let found = slots(&block(true, true), &on).expect("slots");
    let held: Vec<&Slot> = found
        .iter()
        .filter(|s| s.family == Family::SPEC_HELD)
        .collect();
    assert_eq!(
        held.len(),
        on.list
            .checks
            .iter()
            .filter(|entry| matches!(entry.kind, Some(CheckKind::SpecHeld(_))))
            .count()
    );
    assert!(held.iter().any(|s| s.key == "RESISTOR_SIZE"));
    assert_eq!(found.last().map(|s| s.family), Some(Family::SPEC_HELD));
}

/// A block without a layout: the Layout line, the hazards that the PDK
/// answers unchecked, which table.py lists only where their tests fail,
/// Unlisted here, and the Spec line of a block without a spec, all ported.
#[test]
fn a_block_without_a_layout_or_a_spec() {
    let on = inputs("sky130A");
    let found = slots(&block(false, false), &on).expect("slots");
    assert_eq!(
        found
            .first()
            .and_then(Slot::listed)
            .map(|l| l.check.as_str()),
        Some("Layout")
    );
    assert_eq!(
        found
            .last()
            .and_then(Slot::listed)
            .map(|l| l.check.as_str()),
        Some("Spec")
    );
    assert!(
        found[1..found.len() - 1]
            .iter()
            .all(|slot| slot.family == Family::UNANSWERED && slot.composed == Composed::Unlisted)
    );
}

/// table.py's refusal of a report that the block has but its arguments
/// don't name, at its place.
#[test]
fn a_report_that_the_block_has_must_be_there() {
    let mut on = inputs("sky130A");
    on.reports.lvs = None;
    assert_eq!(
        slots(&block(true, true), &on),
        Err("no report of lvs".to_string())
    );
    on.reports.drc = None;
    assert_eq!(
        slots(&block(true, true), &on),
        Err("no report of drc".to_string())
    );
    let mut on = inputs("sky130A");
    on.reports.hot_carriers = None;
    assert_eq!(
        slots(&block(true, true), &on),
        Err("no report of hot_carriers".to_string())
    );
    assert!(slots(&block(false, true), &on).is_ok());
}

#[test]
fn the_ported_lines() {
    let layout = layout_line();
    assert_eq!(
        (
            layout.check.as_str(),
            layout.rating.as_known(),
            layout.result.as_str()
        ),
        (
            "Layout",
            Some(Rating::UNCHECKED),
            "None, so DRC, LVS and every check of a layout don't apply"
        )
    );
    let spec = no_spec_line();
    assert_eq!(
        spec.result,
        "None: nothing judges the block, so no other block can use it"
    );
    let unanswered = unanswered_by_descriptor("speed_critical_fanout").expect("a key");
    assert_eq!(
        (unanswered.check.as_str(), unanswered.rating.as_known()),
        ("Speed-critical fanout", Some(Rating::UNSUPPORTED))
    );
    for line in [&layout, &spec, &unanswered] {
        assert!(line.joined && line.by.is_empty() && line.resting.is_empty());
    }
}

/// LVS: what its test holds, and of a failing one, the test's words, each
/// size that differs an item.
#[test]
fn lvs() {
    let matched = lvs_line(&LvsReport {
        netlists_match: true,
        properties_match: true,
        ..Default::default()
    });
    assert_eq!(
        (
            matched.rating.as_known(),
            matched.result.as_str(),
            matched.by.as_str()
        ),
        (
            Some(Rating::OK),
            "Devices, sizes, connections and bodies match",
            "Magic's extraction, compared with the schematic by netgen"
        )
    );
    let failed = lvs_line(&LvsReport {
        netlists_match: true,
        properties_match: false,
        result: "Netlists match uniquely with property errors.".to_string(),
        unlike_sizes: vec!["M1: W 1 vs 2".to_string()],
        ..Default::default()
    });
    assert_eq!(failed.rating.as_known(), Some(Rating::NOT_OK));
    assert_eq!(
        failed.result,
        "Fails: Netlists match uniquely with property errors.; device sizes differ; M1: W 1 vs 2"
    );
    assert!(failed.joined);
    assert_eq!(failed.items.len(), 1);
    let warned = lvs_line(&LvsReport {
        properties_match: true,
        result: "Circuits match uniquely".to_string(),
        warnings: vec![ExtractionWarning {
            text: "device missing 1 terminal".to_string(),
            x1_nm: 150,
            y1_nm: 2000,
            ..Default::default()
        }],
        ..Default::default()
    });
    assert_eq!(warned.rating.as_known(), Some(Rating::NOT_OK));
    let warning = "the extraction warns of device missing 1 terminal, at (0, 0) to (0.15, 2) um";
    assert_eq!(
        warned.result,
        format!("Fails: Circuits match uniquely; {warning}")
    );
    assert_eq!(warned.items.len(), 1);
    assert!(warned.items[0].over && warned.items[0].item == warning);
    // A result that ends with a full stop keeps it, which `_join` would
    // strip: its sentence's words aren't joined to it.
    let unmatched = lvs_line(&LvsReport {
        properties_match: true,
        result: "Netlists do not match.".to_string(),
        ..Default::default()
    });
    assert_eq!(unmatched.result, "Fails: Netlists do not match.");
    assert!(!unmatched.joined);
}

/// A guideline's Not OK is Not followed; a rule's stays Not OK.
#[test]
fn a_guidelines_not_ok() {
    let mut line = no_spec_line();
    line.rating = Rating::NOT_OK.into();
    line.basis = Basis::GUIDELINE.into();
    let slot = Slot::line(line.clone());
    assert_eq!(
        slot.listed().map(|l| l.rating.as_known()),
        Some(Some(Rating::NOT_FOLLOWED))
    );
    line.basis = Basis::RULE.into();
    assert_eq!(
        Slot::line(line).listed().map(|l| l.rating.as_known()),
        Some(Some(Rating::NOT_OK))
    );
}

/// `Slot::line` sets the flags that the heading reads from what a line's
/// rating rests on, whatever its family set, and holds a line rated
/// Unlisted as one, which has no row, by its check.
#[test]
fn a_slots_line_marked_or_unlisted() {
    let mut line = no_spec_line();
    line.resting = "V_GB against the PDK package's rough estimate".into();
    line.own_transients = true;
    let slot = Slot::line(line.clone());
    let marked = slot.listed().expect("listed");
    assert_eq!(
        (
            marked.against_estimate,
            marked.own_transients,
            marked.rests_on_figure
        ),
        (true, false, true)
    );
    line.rating = crate::words::UNLISTED.into();
    let unlisted = Slot::line(line);
    assert_eq!(unlisted.composed, Composed::Unlisted);
    assert!(unlisted.listed().is_none());
    assert_eq!(unlisted.check, "Spec");
}

/// A hazard whose answer is a guideline's is in the Guidelines part, its
/// purposes after its "What checked it", whichever family made its line:
/// here the line of a hazard that the descriptor doesn't answer, as the
/// review ran table.py on well bias, a guideline of no answer, of a block
/// without a layout: "For reliability", Unsupported, in Guidelines.
#[test]
fn an_unanswered_guidelines_line() {
    use list_rust_proto::ledare::CheckEntry;
    let list = PdkList {
        name: "pdk".to_string(),
        checks: vec![
            CheckEntry {
                key: "well_bias".to_string(),
                title: "Well bias".to_string(),
                basis: CheckBasis::CHECK_BASIS_GUIDELINE.into(),
                purposes: vec![SpecHeldPurposeKind::SPEC_HELD_PURPOSE_RELIABILITY.into()],
                ..Default::default()
            },
            CheckEntry {
                key: "tap_distance".to_string(),
                title: "Tap distance".to_string(),
                basis: CheckBasis::CHECK_BASIS_RULE.into(),
                ..Default::default()
            },
        ],
        ..Default::default()
    };
    let on = ProcessInputs {
        list,
        ..Default::default()
    };
    let found = slots(&block(false, false), &on).expect("slots");
    let slot = found
        .iter()
        .find(|slot| slot.key == "well_bias")
        .expect("a slot");
    let line = slot.listed().expect("listed");
    assert_eq!(
        (
            slot.basis,
            line.basis.as_known(),
            line.by.as_str(),
            line.rating.as_known()
        ),
        (
            Basis::GUIDELINE,
            Some(Basis::GUIDELINE),
            "For reliability",
            Some(Rating::UNSUPPORTED)
        )
    );
    assert_eq!(
        line.checked_by
            .purposes
            .iter()
            .map(|p| p.words.as_str())
            .collect::<Vec<_>>(),
        ["reliability"]
    );
    // A hazard that isn't a guideline stays a rule's, its "What checked
    // it" empty.
    let tap = found
        .iter()
        .find(|slot| slot.key == "tap_distance")
        .and_then(Slot::listed)
        .expect("listed");
    assert_eq!(
        (tap.basis.as_known(), tap.by.as_str()),
        (Some(Basis::RULE), "")
    );
}

/// `lines`' guideline step: purposes after a "What checked it" that says
/// something, the map's several joined; contact coverage's own purposes,
/// marked as the DRC package's reading and capitalized as Python's
/// `str.capitalize` does, "drc" in lower case; and a hazard of no purpose
/// in Guidelines alone. A Not OK one is Not followed in its slot.
#[test]
fn the_guideline_step() {
    let mut line = no_spec_line();
    line.by = "Its report".into();
    line.rating = Rating::NOT_OK.into();
    let preferred = as_guideline(
        &crate::pool_shared::testing::entry("sky130A", "preferred_resistor_currents"),
        &SignoffToolConfig::default(),
        line.clone(),
    )
    .expect("a guideline");
    assert_eq!(
        preferred.by,
        "Its report; for reliability and electrical performance"
    );
    assert_eq!(
        Slot::line(preferred).listed().map(|l| l.rating.as_known()),
        Some(Some(Rating::NOT_FOLLOWED))
    );
    // A custom PDK guideline check declaring `purposes` on its `CheckEntry`
    // renders them in declaration order without any hardcoded table.
    let custom_entry = CheckEntry {
        key: "custom_guideline".into(),
        purposes: vec![
            SpecHeldPurposeKind::SPEC_HELD_PURPOSE_RF_NOISE.into(),
            SpecHeldPurposeKind::SPEC_HELD_PURPOSE_RELIABILITY.into(),
        ],
        ..Default::default()
    };
    let custom = as_guideline(&custom_entry, &SignoffToolConfig::default(), line.clone())
        .expect("custom guideline");
    assert_eq!(custom.by, "Its report; for rf noise and reliability");
    let coverage = SignoffToolConfig {
        contact_coverage: buffa::MessageField::some(signoff_rust_proto::ledare::ContactCoverage {
            guideline: true,
            purposes: vec![rules_rust_proto::drc::PurposeAttribution {
                purpose: rules_rust_proto::drc::GuidelinePurpose::electrical_performance.into(),
                source: rules_rust_proto::drc::PurposeSource::package_reading.into(),
                ..Default::default()
            }],
            ..Default::default()
        }),
        ..Default::default()
    };
    let cc_entry = CheckEntry {
        key: "contact_coverage".into(),
        ..Default::default()
    };
    let mut unsaid = no_spec_line();
    unsaid.by = String::new();
    let covered = as_guideline(&cc_entry, &coverage, unsaid.clone()).expect("a guideline");
    assert_eq!(
        covered.by,
        "For electrical performance (the drc package's reading)"
    );
    assert!(covered.checked_by.purposes[0].package_reading);
    let none = as_guideline(&cc_entry, &SignoffToolConfig::default(), unsaid).expect("a guideline");
    assert_eq!(
        (none.basis.as_known(), none.by.as_str()),
        (Some(Basis::GUIDELINE), "")
    );
}

/// The table lists the gaps held equal on a line of their own after the
/// drops, where a cell states them, and none where none does
/// (table_test.py's `test_gaps_held_equal_follow_the_drops_where_a_cell_
/// states_them`).
#[test]
fn gaps_held_equal_follow_the_drops_where_a_cell_states_them() {
    let mut on = inputs("sky130A");
    let gaps = |on: &ProcessInputs| {
        let found = slots(&block(true, true), on).expect("slots");
        let drops = found
            .iter()
            .position(|slot| slot.family == Family::DROPS)
            .expect("the drops");
        found[drops + 1].clone()
    };
    assert_eq!(gaps(&on).composed, Composed::Unlisted);
    on.reports.signoff = Some(report_rust_proto::ledare::SignoffReport {
        stated_gaps_alike: vec![report_rust_proto::ledare::StatedGapsAlike {
            path: "X1".into(),
            why: "images".into(),
            gaps: ["a", "c"]
                .iter()
                .map(|upper| report_rust_proto::ledare::StatedGap {
                    upper: upper.to_string(),
                    lower: "b".into(),
                    width: 600,
                    ..Default::default()
                })
                .collect(),
            ..Default::default()
        }],
        ..Default::default()
    });
    let held = gaps(&on);
    let line = held.listed().expect("listed");
    assert_eq!(
        (line.check.as_str(), line.rating.as_known()),
        ("Gaps held equal", Some(Rating::OK))
    );
}

/// Leaving a hazard out of `PdkList` drops its line even when the catalogue
/// answers it; dropping every DRC-shaped entry drops the DRC line and does
/// not require a DRC report.
#[test]
fn a_list_omitting_hazards_drops_their_lines() {
    let mut on = inputs("sky130A");
    on.list
        .checks
        .retain(|e| !matches!(e.key.as_str(), "tap_distance" | "routing_over_resistors"));
    let found = slots(&block(true, true), &on).expect("slots");
    assert!(!found.iter().any(|s| s.key == "tap_distance"));
    assert!(!found.iter().any(|s| s.key == "routing_over_resistors"));
    assert!(found.iter().any(|s| s.key == "drc"));
    assert!(found.iter().any(|s| s.key == "lvs"));
    assert!(found.iter().any(|s| s.key == "electromigration"));

    // Dropping every DRC-shaped check (drc and decked hazards) removes the
    // DRC line and allows composing without a DRC report.
    on.list.checks.retain(|e| {
        !matches!(
            &e.kind,
            Some(CheckKind::Tool(tool))
                if tool.shape.as_known() == Some(CheckToolShape::CHECK_TOOL_SHAPE_DRC)
        )
    });
    on.reports.drc = None;
    let without_drc = slots(&block(true, true), &on).expect("slots without drc");
    assert!(!without_drc.iter().any(|s| s.key == "drc"));
    assert!(without_drc.iter().any(|s| s.key == "lvs"));
    assert!(without_drc.iter().any(|s| s.key == "spec"));
}

/// `PdkList` controls check order, titles, and DRC/matching omissions
/// independently of the catalogue.
#[test]
fn list_controls_order_title_and_omissions() {
    use list_rust_proto::ledare::{CheckOmission, InvariantOmissions};
    use matching_report_rust_proto::ledare::{MatchingGroup, MatchingReport, MatchingRule};

    let mut on = inputs("sky130A");
    // Swap tap_distance and device_sizes and customize tap_distance's title.
    let tap_idx = on
        .list
        .checks
        .iter()
        .position(|e| e.key == "tap_distance")
        .expect("tap_distance");
    let dev_idx = on
        .list
        .checks
        .iter()
        .position(|e| e.key == "device_sizes")
        .expect("device_sizes");
    on.list.checks[tap_idx].title = "Custom tap rule".to_string();
    on.list.checks.swap(tap_idx, dev_idx);

    // Override DRC and matching omissions in PdkList (leaving catalogue untouched).
    let drc_entry = on
        .list
        .checks
        .iter_mut()
        .find(|e| e.key == "drc")
        .expect("drc");
    drc_entry.left_out = vec![CheckOmission {
        what: "Custom DRC omission".to_string(),
        reason: "from list".to_string(),
        guideline: false,
        ..Default::default()
    }];
    on.list.invariant_left_out = vec![InvariantOmissions {
        key: "matching".to_string(),
        left_out: vec![CheckOmission {
            what: "Custom matching omission".to_string(),
            reason: "from list".to_string(),
            guideline: false,
            ..Default::default()
        }],
        ..Default::default()
    }];
    on.reports.matching = Some(MatchingReport {
        cell: "toy".to_string(),
        pdk: "sky130A".to_string(),
        groups: vec![MatchingGroup {
            name: "M1+M2".to_string(),
            members: vec!["M1".to_string(), "M2".to_string()],
            level: "precise".to_string(),
            rules: vec![MatchingRule {
                rule: "end_dummies".to_string(),
                passed: true,
                ..Default::default()
            }],
            ..Default::default()
        }],
        ..Default::default()
    });

    let found = slots(&block(true, true), &on).expect("slots");
    let pos = |key: &str| {
        found
            .iter()
            .position(|s| s.key == key)
            .unwrap_or_else(|| panic!("missing {key}"))
    };
    assert!(pos("device_sizes") < pos("tap_distance"));
    let tap = found[pos("tap_distance")].listed().expect("listed");
    assert_eq!(tap.check, "Custom tap rule");
    let drc = found[pos("drc")].listed().expect("listed");
    assert!(
        drc.result.contains("Custom DRC omission from list"),
        "{}",
        drc.result
    );
    assert!(!drc.result.contains("Density"), "{}", drc.result);
    let matching = found[pos("matching")].listed().expect("listed");
    assert!(
        matching
            .result
            .contains("Custom matching omission from list"),
        "{}",
        matching.result
    );

    // DRC's `Line.bound` follows `entry.shortfall_uses_figure` identically
    // whether `drc` comes first or later in `PdkList.checks`.
    on.list
        .checks
        .iter_mut()
        .find(|e| e.key == "drc")
        .expect("drc")
        .shortfall_uses_figure = true;
    let first = slots(&block(true, true), &on).expect("slots with drc first");
    let drc_first_bound = first
        .iter()
        .find(|s| s.key == "drc")
        .and_then(|s| s.listed())
        .expect("drc first")
        .bound
        .as_known();
    assert_eq!(
        drc_first_bound,
        Some(signoff_table_rust_proto::ledare::signoff::table::Bound::RATIO)
    );
    on.list.checks.swap(0, 1);
    let later = slots(&block(true, true), &on).expect("slots with drc later");
    let drc_later_bound = later
        .iter()
        .find(|s| s.key == "drc")
        .and_then(|s| s.listed())
        .expect("drc later")
        .bound
        .as_known();
    assert_eq!(drc_later_bound, drc_first_bound);
}

/// Finding 1: omitting a decked hazard (`antenna`) from `PdkList` keeps its
/// rule ownership through DRC classification so an antenna violation in the
/// report drops with the omitted check rather than failing the `DRC` row.
#[test]
fn omitting_antenna_does_not_fail_drc() {
    use drc_report_rust_proto::ledare::{DrcDeck, DrcReport, DrcRule};

    let mut on = inputs("sky130A");
    on.reports.drc = Some(DrcReport {
        cell: "toy".to_string(),
        pdk: "sky130A".to_string(),
        violations: 1,
        decks: vec![
            DrcDeck {
                kind: signoff_configs::KLAYOUT_DRC.into(),
                deck: "sky130A_mr.drc".to_string(),
                ..Default::default()
            },
            DrcDeck {
                kind: signoff_configs::OWN.into(),
                deck: "own.drc".to_string(),
                violations: 1,
                rules: vec![DrcRule {
                    name: ".met1.1".to_string(),
                    description: "Antenna ratio on met1".to_string(),
                    violations: 1,
                    ..Default::default()
                }],
                ..Default::default()
            },
        ],
        ..Default::default()
    });

    // With `antenna` listed, DRC is OK and Antenna fails.
    let with_antenna = slots(&block(true, true), &on).expect("slots with antenna");
    let drc_with = with_antenna
        .iter()
        .find(|s| s.key == "drc")
        .and_then(Slot::listed)
        .expect("drc");
    let ant_with = with_antenna
        .iter()
        .find(|s| s.key == "antenna")
        .and_then(Slot::listed)
        .expect("antenna");
    assert_eq!(drc_with.rating.as_known(), Some(Rating::OK));
    assert_eq!(ant_with.rating.as_known(), Some(Rating::NOT_OK));

    // Removing `antenna` from `PdkList` drops the Antenna row and leaves DRC OK.
    on.list.checks.retain(|e| e.key != "antenna");
    let without_antenna = slots(&block(true, true), &on).expect("slots without antenna");
    assert!(!without_antenna.iter().any(|s| s.key == "antenna"));
    let drc_without = without_antenna
        .iter()
        .find(|s| s.key == "drc")
        .and_then(Slot::listed)
        .expect("drc");
    assert_eq!(drc_without.rating.as_known(), Some(Rating::OK));
    assert!(drc_without.items.is_empty());
    assert!(
        drc_without.result.starts_with("No violations"),
        "{}",
        drc_without.result
    );
}

/// Decision 27: no unimplemented check on `PdkList` — whether or not it has a
/// counterpart in today's catalogue — renders as a row among findings. Instead,
/// `unimplemented_entries` carries every applicable unimplemented entry (both
/// legacy-catalogue ones like `aging` and non-catalogue ones like `drc` or
/// `esd_clamps`) into `ProcessTable.unimplemented`, rendered only in the closed
/// `<details>` section at the bottom of the Markdown table.
#[test]
fn unimplemented_entries_go_to_folded_section_never_among_findings() {
    use list_rust_proto::ledare::{CheckEntry, UnimplementedCheck};
    use signoff_table_rust_proto::ledare::signoff::table::SignoffTable;

    let mut on = inputs("sky130A");
    on.pdk = "sky130A".to_string();
    let drc = on
        .list
        .checks
        .iter_mut()
        .find(|e| e.key == "drc")
        .expect("drc");
    drc.kind = Some(CheckKind::Unimplemented(Box::new(UnimplementedCheck {
        reason: "No foundry DRC deck is configured yet".to_string(),
        ..Default::default()
    })));
    on.list.checks.push(CheckEntry {
        key: "esd_clamps".to_string(),
        title: "ESD clamps".to_string(),
        reads_layout: false,
        basis: CheckBasis::CHECK_BASIS_RULE.into(),
        kind: Some(CheckKind::Unimplemented(Box::new(UnimplementedCheck {
            reason: "Checked at chip pad-ring assembly".to_string(),
            ..Default::default()
        }))),
        ..Default::default()
    });
    // Also drop `antenna` so no DRC tool is listed and no DRC report is needed.
    on.list.checks.retain(|e| e.key != "antenna");
    on.reports.drc = None;

    let with_layout = block(true, true);
    let found = slots(&with_layout, &on).expect("slots");
    // Neither non-catalogue unimplemented entries (`drc`, `esd_clamps`) nor
    // catalogue unimplemented hazards (`aging`) appear as listed rows.
    assert!(
        found
            .iter()
            .find(|s| s.key == "drc")
            .and_then(Slot::listed)
            .is_none(),
        "unimplemented `drc` must not be a row among findings"
    );
    assert!(
        found
            .iter()
            .find(|s| s.key == "esd_clamps")
            .and_then(Slot::listed)
            .is_none(),
        "unimplemented `esd_clamps` must not be a row among findings"
    );
    let aging_slot = found.iter().find(|s| s.key == "aging").expect("aging slot");
    assert_eq!(aging_slot.composed, Composed::Unlisted);

    let unimpl = unimplemented_entries(&with_layout, &on).expect("unimplemented");
    let unimpl_keys: Vec<&str> = unimpl.iter().map(|e| e.key.as_str()).collect();
    assert!(unimpl_keys.contains(&"drc"), "{unimpl_keys:?}");
    assert!(unimpl_keys.contains(&"aging"), "{unimpl_keys:?}");
    assert!(unimpl_keys.contains(&"esd_clamps"), "{unimpl_keys:?}");
    assert_eq!(unimpl[0].key, "drc");
    assert_eq!(unimpl[0].check, "DRC");
    assert_eq!(unimpl[0].reason, "No foundry DRC deck is configured yet");
    let esd = unimpl.iter().find(|e| e.key == "esd_clamps").expect("esd");
    assert_eq!(esd.check, "ESD clamps");
    assert_eq!(esd.reason, "Checked at chip pad-ring assembly");

    // The composed SignoffTable passes gate::consistent, keeps findings rows
    // free of unimplemented entries, and renders them in the closed <details>.
    let processes = vec![crate::table::process_table_with_unimplemented(
        "sky130A", &found, unimpl,
    )];
    let table = SignoffTable {
        target: "//blocks/toy:toy_signoff_table".to_string(),
        block: "//blocks/toy:toy".to_string(),
        introduction: crate::render::introduction(&processes),
        processes,
        ..Default::default()
    };
    assert_eq!(crate::gate::consistent(&table), Vec::<String>::new());
    let md = crate::render::render(&table).expect("render");
    assert!(!md.contains("| DRC:"), "{md}");
    assert!(!md.contains("| ESD clamps:"), "{md}");
    assert!(!md.contains("| Aging:"), "{md}");
    assert!(
        md.contains(
            "\n<details>\n<summary>Unchecked by the PDK</summary>\n\n### sky130A\n\n\
             - **DRC**: No foundry DRC deck is configured yet\n"
        ),
        "{md}"
    );
    assert!(
        md.contains("- **ESD clamps**: Checked at chip pad-ring assembly\n\n</details>\n"),
        "{md}"
    );

    // On a block without a layout, `reads_layout: true` unimplemented checks
    // (`drc`) are skipped while `reads_layout: false` (`esd_clamps`) stays in
    // `unimplemented_entries` (still never as a row among findings).
    let no_layout = block(false, false);
    let unlaid = slots(&no_layout, &on).expect("slots without layout");
    assert!(!unlaid.iter().any(|s| s.key == "drc"));
    assert!(
        unlaid
            .iter()
            .find(|s| s.key == "esd_clamps")
            .and_then(Slot::listed)
            .is_none()
    );
    let unlaid_unimpl = unimplemented_entries(&no_layout, &on).expect("unlaid unimpl");
    assert_eq!(
        unlaid_unimpl
            .iter()
            .map(|e| e.key.as_str())
            .collect::<Vec<_>>(),
        vec!["esd_clamps"]
    );
}

/// Finding 3: omitting only `drc` while retaining `antenna` and `matched_cuts`
/// keeps published deck-guideline rows (`package_guidelines`) and attaches the
/// deck's intent-scope explanation to `matched_cuts`.
#[test]
fn omitting_drc_retains_deck_guidelines_and_matched_cuts_scope() {
    use drc_proto::drc::Rule;
    use drc_report_rust_proto::ledare::DrcReport;
    use report_rust_proto::ledare::SignoffReport;

    let mut on = inputs("gf180mcuD");
    on.pdk = "gf180mcuD".to_string();
    on.list.checks.retain(|e| e.key != "drc");
    on.reports.drc = Some(DrcReport {
        cell: "toy".to_string(),
        pdk: "gf180mcuD".to_string(),
        guidelines: vec![
            Rule {
                name: "DFM.2_Metal1".to_string(),
                guideline: "DFM.2".to_string(),
                kind: 1.into(),
                title: "Double via".to_string(),
                purposes: vec![rules_rust_proto::drc::GuidelinePurpose::manufacturing_yield.into()],
                ..Default::default()
            },
            Rule {
                name: "CO.6iii_out".to_string(),
                guideline: "CO.6iii".to_string(),
                kind: 1.into(),
                title: "Matched cut enclosure".to_string(),
                purposes: vec![rules_rust_proto::drc::GuidelinePurpose::matching_variation.into()],
                ..Default::default()
            },
        ],
        ..Default::default()
    });
    on.reports.signoff = Some(SignoffReport {
        cell: "toy".to_string(),
        pdk: "gf180mcuD".to_string(),
        checked: vec!["matched_cuts".to_string()],
        ..Default::default()
    });

    let found = slots(&block(true, true), &on).expect("slots");
    assert!(!found.iter().any(|s| s.key == "drc"));
    assert!(
        found
            .iter()
            .any(|s| s.family == Family::PACKAGE_GUIDELINE && s.key == "DFM.2"),
        "expected published deck-guideline row DFM.2 to be retained"
    );
    let matched = found
        .iter()
        .find(|s| s.key == "matched_cuts")
        .and_then(Slot::listed)
        .expect("matched_cuts row");
    assert!(
        matched.result.contains("Intent scope: matched devices'"),
        "{}",
        matched.result
    );
    assert!(matched.result.contains("CO.6iii 0"), "{}", matched.result);
}

/// Decision 27 on the DRC guideline deck's path: a deck output whose
/// guideline ID is the key of an unimplemented entry gives no findings row,
/// not even a clean output's "No findings" row, while the deck's other
/// guidelines keep theirs.
#[test]
fn deck_guideline_keyed_by_an_unimplemented_entry_emits_no_findings_row() {
    use drc_proto::drc::Rule;
    use drc_report_rust_proto::ledare::DrcReport;
    use list_rust_proto::ledare::UnimplementedCheck;

    let mut on = inputs("gf180mcuD");
    on.pdk = "gf180mcuD".to_string();
    let aging = on
        .list
        .checks
        .iter_mut()
        .find(|entry| entry.key == "aging")
        .expect("gf180mcuD lists aging");
    aging.kind = Some(CheckKind::Unimplemented(Box::new(UnimplementedCheck {
        reason: "No aging model".into(),
        ..Default::default()
    })));
    let output = |guideline: &str, title: &str| Rule {
        name: format!("{guideline}_out"),
        guideline: guideline.to_string(),
        kind: 1.into(),
        title: title.to_string(),
        purposes: vec![rules_rust_proto::drc::GuidelinePurpose::manufacturing_yield.into()],
        ..Default::default()
    };
    on.reports.drc = Some(DrcReport {
        cell: "toy".to_string(),
        pdk: "gf180mcuD".to_string(),
        guidelines: vec![output("aging", "Aging"), output("DFM.2", "Double via")],
        ..Default::default()
    });

    let with_layout = block(true, true);
    let found = slots(&with_layout, &on).expect("slots");
    assert!(
        found
            .iter()
            .filter(|s| s.key == "aging")
            .all(|s| s.listed().is_none()),
        "{:?}",
        found
            .iter()
            .filter(|s| s.key == "aging")
            .collect::<Vec<_>>()
    );
    assert!(
        found.iter().any(|s| s.family == Family::PACKAGE_GUIDELINE
            && s.key == "DFM.2"
            && s.listed().is_some()),
        "the deck's other guidelines keep their rows"
    );
    let unimpl = unimplemented_entries(&with_layout, &on).expect("unimplemented");
    assert!(unimpl.iter().any(|e| e.key == "aging"), "{unimpl:?}");
}

/// Finding 4: `PdkList`'s titles and order apply consistently to `voltages`
/// rows, renamed `matched_cuts` (preserving intent scope), and moved `drc`.
#[test]
fn list_titles_and_order_apply_to_voltages_matched_cuts_and_drc() {
    use drc_proto::drc::Rule;
    use drc_report_rust_proto::ledare::DrcReport;
    use report_rust_proto::ledare::SignoffReport;
    use signoff_table_rust_proto::ledare::signoff::table::SignoffTable;
    use voltages_report_rust_proto::ledare::{VoltageFinding, VoltagesReport};

    let mut on = inputs("gf180mcuD");
    on.pdk = "gf180mcuD".to_string();

    // 1. Rename `voltages` and populate a supply finding so a row is listed.
    on.list
        .checks
        .iter_mut()
        .find(|e| e.key == "voltages")
        .expect("voltages")
        .title = "Device voltages".to_string();
    on.reports.voltages = Some(VoltagesReport {
        cell: "toy".to_string(),
        pdk: "gf180mcuD".to_string(),
        device_count: 1,
        declared: vec!["midway".to_string()],
        no_activity: "DC only".to_string(),
        source: "GF180MCU limits".to_string(),
        conditions: "tt, 90 °C".to_string(),
        supply_v: 3.3,
        states: vec!["midway".to_string()],
        supplies: vec![VoltageFinding {
            item: "core: supply".to_string(),
            sources: vec!["GF180MCU limits".to_string()],
            volts: 3.3,
            limit_v: 3.63,
            ratio: 3.3 / 3.63,
            ..Default::default()
        }],
        ..Default::default()
    });

    // 2. Rename `matched_cuts` and supply a CO.6iii deck guideline output.
    on.list
        .checks
        .iter_mut()
        .find(|e| e.key == "matched_cuts")
        .expect("matched_cuts")
        .title = "Matched device cuts".to_string();
    on.reports.drc = Some(DrcReport {
        cell: "toy".to_string(),
        pdk: "gf180mcuD".to_string(),
        guidelines: vec![Rule {
            name: "CO.6iii_out".to_string(),
            guideline: "CO.6iii".to_string(),
            kind: 1.into(),
            title: "Matched cut enclosure".to_string(),
            purposes: vec![rules_rust_proto::drc::GuidelinePurpose::matching_variation.into()],
            ..Default::default()
        }],
        ..Default::default()
    });
    on.reports.signoff = Some(SignoffReport {
        cell: "toy".to_string(),
        pdk: "gf180mcuD".to_string(),
        checked: vec!["matched_cuts".to_string()],
        ..Default::default()
    });

    // 3. Move `drc` after `tap_distance` in `PdkList.checks`.
    let drc_entry = on.list.checks.remove(
        on.list
            .checks
            .iter()
            .position(|e| e.key == "drc")
            .expect("drc"),
    );
    let tap_idx = on
        .list
        .checks
        .iter()
        .position(|e| e.key == "tap_distance")
        .expect("tap_distance");
    on.list.checks.insert(tap_idx + 1, drc_entry);

    let found = slots(&block(true, true), &on).expect("slots");

    // Verify `voltages` rows use the custom title and pass `gate::consistent`.
    let voltage_slots: Vec<&Slot> = found.iter().filter(|s| s.key == "voltages").collect();
    assert_eq!(voltage_slots.len(), 5);
    assert!(
        voltage_slots
            .iter()
            .all(|s| s.check.starts_with("Device voltages: ")),
        "{:?}",
        voltage_slots.iter().map(|s| &s.check).collect::<Vec<_>>()
    );
    let supply = voltage_slots[0].listed().expect("supply row listed");
    assert_eq!(supply.check, "Device voltages: supply");

    // Verify renamed `matched_cuts` still carries its intent-scope sentence.
    let matched = found
        .iter()
        .find(|s| s.key == "matched_cuts")
        .and_then(Slot::listed)
        .expect("matched_cuts");
    assert_eq!(matched.check, "Matched device cuts");
    assert!(
        matched.result.contains("Intent scope: matched devices'"),
        "{}",
        matched.result
    );

    // Verify moved `drc` follows `tap_distance`.
    let pos = |key: &str| {
        found
            .iter()
            .position(|s| s.key == key)
            .unwrap_or_else(|| panic!("missing {key}"))
    };
    assert!(pos("lvs") < pos("tap_distance"));
    assert!(pos("tap_distance") < pos("drc"));

    // Whole composed table passes `gate::consistent`.
    let processes = vec![crate::table::process_table("gf180mcuD", &found)];
    let table = SignoffTable {
        target: "//blocks/toy:toy_signoff_table".to_string(),
        block: "//blocks/toy:toy".to_string(),
        introduction: crate::render::introduction(&processes),
        processes,
        ..Default::default()
    };
    assert_eq!(crate::gate::consistent(&table), Vec::<String>::new());
}

/// Finding 5: `PdkList.guideline_matching_rules` drives whether a matching
/// rule is classified on `Matching` (Rules) or `Matching guidance`
/// (Guidelines), independently of `MatchingFigures.guideline_rules`.
#[test]
fn list_guideline_matching_rules_drives_matching_split() {
    use listing::{Dict, Entry};
    use matching_report_rust_proto::ledare::{MatchingGroup, MatchingReport, MatchingRule};
    use signoff_table_rust_proto::ledare::signoff::table::SignoffTable;

    // 1. sky130A's matching figures have no `guideline_rules`; adding
    // `"same_well"` to `PdkList.guideline_matching_rules` moves `"same_well"`
    // onto `Matching guidance` (`Basis::GUIDELINE`, `Rating::NOT_FOLLOWED`).
    let mut on = inputs("sky130A");
    on.pdk = "sky130A".to_string();
    on.matching.sizes.get_or_insert_default().guideline = false;
    on.list.guideline_matching_rules = vec!["same_well".to_string()];
    on.reports.matching = Some(MatchingReport {
        cell: "toy".to_string(),
        pdk: "sky130A".to_string(),
        groups: vec![MatchingGroup {
            name: "M1+M2".to_string(),
            members: vec!["M1".to_string(), "M2".to_string()],
            level: "precise".to_string(),
            rules: vec![
                MatchingRule {
                    rule: "end_dummies".to_string(),
                    passed: true,
                    ..Default::default()
                },
                MatchingRule {
                    rule: "same_well".to_string(),
                    passed: false,
                    ..Default::default()
                },
            ],
            ..Default::default()
        }],
        ..Default::default()
    });
    let mut entries = Dict::new();
    entries.set(
        "M1+M2: same_well",
        Entry {
            why: "split wells by design".to_string(),
            at_most: None,
        },
    );
    on.listed.listed_entries.set("matching", entries);

    let found = slots(&block(true, true), &on).expect("slots");
    let rule_line = found
        .iter()
        .find(|s| s.key == "matching")
        .and_then(Slot::listed)
        .expect("matching");
    let guide_line = found
        .iter()
        .find(|s| s.key == "matching_guidance")
        .and_then(Slot::listed)
        .expect("matching_guidance");
    assert_eq!(rule_line.basis.as_known(), Some(Basis::RULE));
    assert_eq!(rule_line.rating.as_known(), Some(Rating::OK));
    assert_eq!(guide_line.check, "Matching guidance");
    assert_eq!(guide_line.basis.as_known(), Some(Basis::GUIDELINE));
    assert_eq!(guide_line.rating.as_known(), Some(Rating::NOT_FOLLOWED));
    assert_eq!(
        guide_line.by,
        "The matched groups' intents; for matching variation"
    );

    let processes = vec![crate::table::process_table("sky130A", &found)];
    let table = SignoffTable {
        target: "//blocks/toy:toy_signoff_table".to_string(),
        block: "//blocks/toy:toy".to_string(),
        introduction: crate::render::introduction(&processes),
        processes,
        ..Default::default()
    };
    assert_eq!(crate::gate::consistent(&table), Vec::<String>::new());

    // 2. gf180mcuD's matching figures list `"same_well"` in `guideline_rules`;
    // clearing `PdkList.guideline_matching_rules` (and non-minimum size /
    // matching guideline omissions) keeps `"same_well"` on `Matching` (Rules).
    let mut gf = inputs("gf180mcuD");
    gf.pdk = "gf180mcuD".to_string();
    gf.list.guideline_matching_rules.clear();
    gf.list.invariant_left_out.clear();
    gf.matching.sizes.get_or_insert_default().guideline = false;
    gf.reports.matching = Some(MatchingReport {
        cell: "toy".to_string(),
        pdk: "gf180mcuD".to_string(),
        groups: vec![MatchingGroup {
            name: "M1+M2".to_string(),
            members: vec!["M1".to_string(), "M2".to_string()],
            level: "precise".to_string(),
            rules: vec![MatchingRule {
                rule: "same_well".to_string(),
                passed: false,
                ..Default::default()
            }],
            ..Default::default()
        }],
        ..Default::default()
    });
    let mut gf_entries = Dict::new();
    gf_entries.set(
        "M1+M2: same_well",
        Entry {
            why: "rule violation accepted".to_string(),
            at_most: None,
        },
    );
    gf.listed.listed_entries.set("matching", gf_entries);
    let gf_found = slots(&block(true, true), &gf).expect("gf slots");
    assert!(!gf_found.iter().any(|s| s.key == "matching_guidance"));
    let gf_rule = gf_found
        .iter()
        .find(|s| s.key == "matching")
        .and_then(Slot::listed)
        .expect("gf matching");
    assert_eq!(gf_rule.basis.as_known(), Some(Basis::RULE));
    assert_eq!(gf_rule.rating.as_known(), Some(Rating::NOT_OK));
}

/// An accepted voltage shortfall on a PDK that declares `voltages` a guideline
/// renders `Not followed` and passes `voltages::inconsistent` /
/// `gate::consistent`, while a rule shortfall still requires `Not OK`.
#[test]
fn accepted_voltage_guideline_shortfall_is_consistent() {
    use listing::{Dict, Entry};
    use signoff_table_rust_proto::ledare::signoff::table::SignoffTable;
    use voltages_report_rust_proto::ledare::{VoltageFinding, VoltagesReport};

    let make = |basis: CheckBasis| -> ProcessInputs {
        let mut on = inputs("gf180mcuD");
        on.pdk = "gf180mcuD".to_string();
        on.list
            .checks
            .iter_mut()
            .find(|e| e.key == "voltages")
            .expect("voltages")
            .basis = basis.into();
        on.reports.voltages = Some(VoltagesReport {
            cell: "toy".to_string(),
            pdk: "gf180mcuD".to_string(),
            device_count: 1,
            declared: vec!["midway".to_string()],
            no_activity: "DC only".to_string(),
            source: "GF180MCU limits".to_string(),
            conditions: "tt, 90 °C".to_string(),
            supply_v: 3.3,
            states: vec!["midway".to_string()],
            supplies: vec![VoltageFinding {
                item: "core: supply".to_string(),
                sources: vec!["GF180MCU limits".to_string()],
                volts: 3.3,
                limit_v: 3.0,
                ratio: 3.3 / 3.0,
                over: true,
                ..Default::default()
            }],
            ..Default::default()
        });
        let mut entries = Dict::new();
        entries.set(
            "core: supply",
            Entry {
                why: "short pulse over nominal".to_string(),
                at_most: Some(1.2),
            },
        );
        on.listed.listed_entries.set("voltages", entries);
        on
    };

    // Guideline basis: accepted shortfall renders `Not followed` and passes consistency.
    let guide_inputs = make(CheckBasis::CHECK_BASIS_GUIDELINE);
    let guide_slots = slots(&block(true, true), &guide_inputs).expect("guideline slots");
    let supply = guide_slots
        .iter()
        .find(|s| s.key == "voltages" && s.check == "Voltages: supply")
        .and_then(Slot::listed)
        .expect("guideline supply row");
    assert_eq!(supply.basis.as_known(), Some(Basis::GUIDELINE));
    assert_eq!(supply.rating.as_known(), Some(Rating::NOT_FOLLOWED));
    let processes = vec![crate::table::process_table("gf180mcuD", &guide_slots)];
    let table = SignoffTable {
        target: "//blocks/toy:toy_signoff_table".to_string(),
        block: "//blocks/toy:toy".to_string(),
        introduction: crate::render::introduction(&processes),
        processes,
        ..Default::default()
    };
    assert_eq!(crate::gate::consistent(&table), Vec::<String>::new());

    // Mutating the guideline shortfall to `OK` or `Unchecked` is rejected.
    let mut wrong_rating = supply.clone();
    wrong_rating.rating = Rating::OK.into();
    assert!(!crate::voltages::inconsistent(&wrong_rating).is_empty());
    wrong_rating.rating = Rating::UNCHECKED.into();
    assert!(!crate::voltages::inconsistent(&wrong_rating).is_empty());

    // Rule basis: the same fixture renders `Not OK`, passes consistency, and rejects `OK`.
    let rule_inputs = make(CheckBasis::CHECK_BASIS_RULE);
    let rule_slots = slots(&block(true, true), &rule_inputs).expect("rule slots");
    let rule_supply = rule_slots
        .iter()
        .find(|s| s.key == "voltages" && s.check == "Voltages: supply")
        .and_then(Slot::listed)
        .expect("rule supply row");
    assert_eq!(rule_supply.basis.as_known(), Some(Basis::RULE));
    assert_eq!(rule_supply.rating.as_known(), Some(Rating::NOT_OK));
    let rule_processes = vec![crate::table::process_table("gf180mcuD", &rule_slots)];
    let rule_table = SignoffTable {
        target: "//blocks/toy:toy_signoff_table".to_string(),
        block: "//blocks/toy:toy".to_string(),
        introduction: crate::render::introduction(&rule_processes),
        processes: rule_processes,
        ..Default::default()
    };
    assert_eq!(crate::gate::consistent(&rule_table), Vec::<String>::new());
    let mut wrong_rule = rule_supply.clone();
    wrong_rule.rating = Rating::OK.into();
    assert!(!crate::voltages::inconsistent(&wrong_rule).is_empty());
}

/// Decision 27 is absolute: a check the PDK lists as unimplemented gets no row
/// among findings even when legacy report wiring supplies a failing voltage or
/// pool report or the block lists an exception for it.
#[test]
fn unimplemented_entries_never_emit_findings_rows_even_with_failing_reports_or_exceptions() {
    use electromigration_report_rust_proto::ledare::ElectromigrationReport;
    use list_rust_proto::ledare::UnimplementedCheck;
    use listing::{Dict, Entry};
    use signoff_table_rust_proto::ledare::signoff::table::SignoffTable;
    use voltages_report_rust_proto::ledare::VoltagesReport;

    let mut on = inputs("sky130A");
    for entry in &mut on.list.checks {
        if entry.key == "voltages" {
            entry.kind = Some(CheckKind::Unimplemented(Box::new(UnimplementedCheck {
                reason: "No voltage limits published on this downstream PDK".into(),
                ..Default::default()
            })));
        } else if entry.key == "electromigration" {
            entry.kind = Some(CheckKind::Unimplemented(Box::new(UnimplementedCheck {
                reason: "No electromigration limits published on this downstream PDK".into(),
                ..Default::default()
            })));
        }
    }
    // Supply failing legacy reports for both unimplemented checks and an
    // exception entry for an unimplemented catalogue hazard (`aging`).
    on.reports.voltages = Some(VoltagesReport {
        error: "the simulation pool failed".into(),
        ..Default::default()
    });
    on.reports.electromigration = Some(ElectromigrationReport {
        error: "the simulation pool failed".into(),
        ..Default::default()
    });
    let mut aging_entries = Dict::new();
    aging_entries.set(
        "M1",
        Entry {
            why: "legacy exception".into(),
            at_most: None,
        },
    );
    on.listed.listed_entries.set("aging", aging_entries);

    let with_layout = block(true, true);
    let found = slots(&with_layout, &on).expect("slots");
    for key in ["voltages", "electromigration", "aging"] {
        assert!(
            found
                .iter()
                .filter(|s| s.key == key)
                .all(|s| s.listed().is_none()),
            "unimplemented `{key}` must never produce a findings row"
        );
    }

    let unimpl = unimplemented_entries(&with_layout, &on).expect("unimplemented");
    for key in ["voltages", "electromigration", "aging"] {
        assert!(
            unimpl.iter().any(|e| e.key == key),
            "expected `{key}` in unimplemented_entries"
        );
    }

    let processes = vec![crate::table::process_table_with_unimplemented(
        "sky130A", &found, unimpl,
    )];
    let table = SignoffTable {
        target: "//blocks/toy:toy_signoff_table".to_string(),
        block: "//blocks/toy:toy".to_string(),
        introduction: crate::render::introduction(&processes),
        processes,
        ..Default::default()
    };
    assert_eq!(crate::gate::consistent(&table), Vec::<String>::new());
    let md = crate::render::render(&table).expect("render");
    assert!(!md.contains("| Voltages"), "{md}");
    assert!(!md.contains("| Electromigration"), "{md}");
    assert!(!md.contains("| Aging"), "{md}");
    assert!(
        md.contains("- **Voltages**: No voltage limits published on this downstream PDK\n"),
        "{md}"
    );
    assert!(
        md.contains(
            "- **Electromigration**: No electromigration limits published on this downstream PDK\n"
        ),
        "{md}"
    );
}

/// Finding 1: a mixed failing line (parent over-pins its own cut count while
/// also inheriting cuts from a verified direct child) keeps its inheritance
/// sentence alongside `Fails: ...`, links `Item.acceptance` on every inherited
/// item, emits `INHERITED_INTRO`, and passes `gate::consistent`.
#[test]
fn mixed_failing_signoff_line_keeps_inheritance_sentence_and_links() {
    use buffa::MessageField;
    use cell_rust_proto::ledare::Rect;
    use exceptions_rust_proto::ledare::EffectiveInputs;
    use listing::{Dict, Entry};
    use report_rust_proto::ledare::{
        CellTransform, SignoffReport, StatedCutPart, StatedSingleCuts, TestedChild,
    };
    use signoff_table_rust_proto::ledare::signoff::table::{SignoffTable, sentence::Of as Says};

    let child_cut = Rect {
        x0: 0,
        y0: 0,
        x1: 260,
        y1: 260,
        ..Rect::default()
    };
    let parent_cut = Rect {
        x0: 1000,
        y0: 0,
        x1: 1260,
        y1: 260,
        ..Rect::default()
    };
    let child_report = SignoffReport {
        cell: "leaf".into(),
        pdk: "gf180mcuD".into(),
        checked: vec!["redundant_cuts".into()],
        stated: vec![StatedSingleCuts {
            item: "d: contact".into(),
            cuts: 1,
            why: "narrow finger".into(),
            singles: vec![child_cut.clone()],
            parts: vec![StatedCutPart {
                local_item: "d: contact".into(),
                layer: "contact".into(),
                cuts: vec![child_cut.clone()],
                ..StatedCutPart::default()
            }],
            ..StatedSingleCuts::default()
        }],
        ..SignoffReport::default()
    };
    let parent_report = SignoffReport {
        cell: "mixed".into(),
        pdk: "gf180mcuD".into(),
        checked: vec!["redundant_cuts".into()],
        tested_children: vec![TestedChild {
            instance: "X1".into(),
            field: "leaf".into(),
            target: "//blocks/leaf:leaf".into(),
            ..TestedChild::default()
        }],
        stated: vec![StatedSingleCuts {
            item: "d: contact".into(),
            cuts: 2,
            why: "narrow finger".into(),
            singles: vec![child_cut.clone(), parent_cut.clone()],
            parts: vec![
                StatedCutPart {
                    instance: "X1".into(),
                    field: "leaf".into(),
                    child: "//blocks/leaf:leaf".into(),
                    local_item: "d: contact".into(),
                    layer: "contact".into(),
                    cuts: vec![child_cut],
                    transform: MessageField::some(CellTransform::default()),
                    ..StatedCutPart::default()
                },
                StatedCutPart {
                    local_item: "d: contact".into(),
                    layer: "contact".into(),
                    cuts: vec![parent_cut],
                    ..StatedCutPart::default()
                },
            ],
            ..StatedSingleCuts::default()
        }],
        ..SignoffReport::default()
    };

    let mut on = inputs("gf180mcuD");
    on.reports.signoff = Some(parent_report);
    on.self_inputs = Some(EffectiveInputs::default());
    on.child_baselines = vec![crate::inputs::ChildBaselineInputs {
        field: "leaf".into(),
        target: "//blocks/leaf:leaf".into(),
        inputs: EffectiveInputs::default(),
        signoff: Some(child_report),
        ..Default::default()
    }];
    // Over-pin `d: contact` to 2 instead of parent's residual 1.
    let mut rc = Dict::new();
    rc.set(
        "d: contact",
        Entry {
            why: "over-pinned mixed".into(),
            at_most: Some(2.0),
        },
    );
    on.listed.listed_entries.set("redundant_cuts", rc);

    let mut blk = block(true, false);
    blk.label = "//blocks/mixed:mixed".into();
    let found = slots(&blk, &on).expect("slots");
    let rc_line = found
        .iter()
        .filter_map(Slot::listed)
        .find(|l| l.key == "redundant_cuts")
        .expect("redundant_cuts row");
    assert!(
        rc_line
            .sentences
            .iter()
            .any(|s| matches!(s.of, Some(Says::Failure(_)))),
        "expected Failure sentence: {:?}",
        rc_line.sentences
    );
    assert!(
        rc_line
            .sentences
            .iter()
            .any(|s| matches!(s.of, Some(Says::Inherited(_)))),
        "expected Inherited sentence alongside Failure: {:?}",
        rc_line.sentences
    );
    assert!(
        rc_line
            .result
            .contains("Fails: redundant_cuts: d: contact has 1 stated single cut, not the 2"),
        "{}",
        rc_line.result
    );
    assert!(
        rc_line
            .result
            .contains("Inherits from [`//blocks/leaf:leaf`]"),
        "{}",
        rc_line.result
    );
    let inh_items: Vec<_> = rc_line
        .items
        .iter()
        .filter(|i| i.accepted_by == "inherited")
        .collect();
    assert_eq!(inh_items.len(), 1);
    assert!(
        inh_items[0].acceptance.is_some(),
        "inherited item on failing line must link to its Inherited sentence"
    );

    let processes = vec![crate::table::process_table("gf180mcuD", &found)];
    let intro = crate::render::introduction(&processes);
    assert!(
        intro.iter().any(|p| p == crate::render::INHERITED_INTRO),
        "table introduction must include INHERITED_INTRO on failing inherited line"
    );
    let table = SignoffTable {
        target: "//blocks/mixed:mixed_signoff_table".into(),
        block: "//blocks/mixed:mixed".into(),
        introduction: intro,
        processes,
        ..Default::default()
    };
    assert_eq!(crate::gate::consistent(&table), Vec::<String>::new());
}

/// Finding 2: `PdkList.item_basis` applies symmetrically in both directions
/// through `slots()` and rule basis (`Not OK`) always beats guideline basis
/// (`Not followed`), whether inherited alone or combined with guideline items.
#[test]
fn signoff_item_basis_applies_symmetrically_through_slots() {
    use exceptions_rust_proto::ledare::EffectiveInputs;
    use report_rust_proto::ledare::{
        FindingPart, SignoffFinding, SignoffReport, TestedChild, WellBiasPart, finding_part::Detail,
    };
    use signoff_table_rust_proto::ledare::signoff::table::{SignoffTable, sentence::Of as Says};

    let wb_part = |inst: &str, field: &str, child: &str, local: &str, net: &str| FindingPart {
        instance: inst.into(),
        field: field.into(),
        child: child.into(),
        local_item: local.into(),
        detail: Some(Detail::WellBias(Box::new(WellBiasPart {
            n_well: true,
            rule: "LU.9".into(),
            wanted_role: "SUPPLY".into(),
            local_net: net.into(),
            port_fed: false,
            ..WellBiasPart::default()
        }))),
        ..FindingPart::default()
    };
    let wb_finding = |item: &str, net: &str, part: FindingPart| SignoffFinding {
        hazard: "well_bias".into(),
        item: item.into(),
        guideline: true,
        devices: vec![item.into()],
        nets: vec![net.into()],
        parts: vec![part],
        ..SignoffFinding::default()
    };

    let run_case = |check_basis: CheckBasis,
                    item_overrides: &[(&str, CheckBasis)],
                    child_findings: Vec<SignoffFinding>,
                    parent_findings: Vec<SignoffFinding>| {
        let mut on = inputs("gf180mcuD");
        let wb = on
            .list
            .checks
            .iter_mut()
            .find(|e| e.key == "well_bias")
            .expect("well_bias entry");
        wb.basis = check_basis.into();
        wb.item_basis.clear();
        for (item, basis) in item_overrides {
            wb.item_basis.insert((*item).into(), (*basis).into());
        }
        let child_report = SignoffReport {
            cell: "child".into(),
            pdk: "gf180mcuD".into(),
            checked: vec!["well_bias".into()],
            findings: child_findings,
            ..SignoffReport::default()
        };
        let parent_report = SignoffReport {
            cell: "parent".into(),
            pdk: "gf180mcuD".into(),
            checked: vec!["well_bias".into()],
            tested_children: vec![TestedChild {
                instance: "X1".into(),
                field: "c".into(),
                target: "//blocks/child:child".into(),
                ..TestedChild::default()
            }],
            findings: parent_findings,
            ..SignoffReport::default()
        };
        on.reports.signoff = Some(parent_report);
        on.self_inputs = Some(EffectiveInputs::default());
        on.child_baselines = vec![crate::inputs::ChildBaselineInputs {
            field: "c".into(),
            target: "//blocks/child:child".into(),
            inputs: EffectiveInputs::default(),
            signoff: Some(child_report),
            ..Default::default()
        }];
        let found = slots(&block(true, false), &on).expect("slots");
        let processes = vec![crate::table::process_table("gf180mcuD", &found)];
        let table = SignoffTable {
            target: "//blocks/parent:parent_signoff_table".into(),
            block: "//blocks/parent:parent".into(),
            introduction: crate::render::introduction(&processes),
            processes,
            ..Default::default()
        };
        assert_eq!(crate::gate::consistent(&table), Vec::<String>::new());
        let line = found
            .iter()
            .filter_map(Slot::listed)
            .find(|l| l.key == "well_bias")
            .expect("well_bias line")
            .clone();
        (line, table)
    };

    let child_m_rule = wb_finding("M_RULE", "int_r", wb_part("", "", "", "M_RULE", "int_r"));
    let parent_x1_rule = wb_finding(
        "X1/M_RULE",
        "X1/int_r",
        wb_part("X1", "c", "//blocks/child:child", "M_RULE", "int_r"),
    );
    let own_guideline = wb_finding("M_OWN", "int_o", wb_part("", "", "", "M_OWN", "int_o"));

    // 1. Guideline check with rule-basis inherited item alone -> Not OK!
    let (line1, table1) = run_case(
        CheckBasis::CHECK_BASIS_GUIDELINE,
        &[("X1/M_RULE", CheckBasis::CHECK_BASIS_RULE)],
        vec![child_m_rule.clone()],
        vec![parent_x1_rule.clone()],
    );
    assert_eq!(line1.basis.as_known(), Some(Basis::GUIDELINE));
    assert_eq!(line1.rating.as_known(), Some(Rating::NOT_OK));
    let md1 = crate::render::render(&table1).expect("render");
    assert!(md1.contains("| Well bias: Not OK |"), "{md1}");
    assert!(md1.contains("1 Not OK"), "{md1}");

    // 2. Guideline check with rule-basis inherited item + owned guideline failure -> Not OK
    //    with BOTH Failure and Inherited sentences!
    let (line2, _) = run_case(
        CheckBasis::CHECK_BASIS_GUIDELINE,
        &[("X1/M_RULE", CheckBasis::CHECK_BASIS_RULE)],
        vec![child_m_rule.clone()],
        vec![parent_x1_rule.clone(), own_guideline.clone()],
    );
    assert_eq!(line2.basis.as_known(), Some(Basis::GUIDELINE));
    assert_eq!(line2.rating.as_known(), Some(Rating::NOT_OK));
    assert!(
        line2
            .sentences
            .iter()
            .any(|s| matches!(s.of, Some(Says::Failure(_))))
    );
    assert!(
        line2
            .sentences
            .iter()
            .any(|s| matches!(s.of, Some(Says::Inherited(_))))
    );

    // 3. Rule check with guideline-basis inherited item alone -> Not followed!
    let child_m_guide = wb_finding("M_GUIDE", "int_g", wb_part("", "", "", "M_GUIDE", "int_g"));
    let parent_x1_guide = wb_finding(
        "X1/M_GUIDE",
        "X1/int_g",
        wb_part("X1", "c", "//blocks/child:child", "M_GUIDE", "int_g"),
    );
    let (line3, _) = run_case(
        CheckBasis::CHECK_BASIS_RULE,
        &[("X1/M_GUIDE", CheckBasis::CHECK_BASIS_GUIDELINE)],
        vec![child_m_guide.clone()],
        vec![parent_x1_guide.clone()],
    );
    assert_eq!(line3.basis.as_known(), Some(Basis::RULE));
    assert_eq!(line3.rating.as_known(), Some(Rating::NOT_FOLLOWED));

    // 4. Rule check with rule-basis inherited item + guideline-basis inherited item -> Not OK!
    let (line4, _) = run_case(
        CheckBasis::CHECK_BASIS_RULE,
        &[("X1/M_GUIDE", CheckBasis::CHECK_BASIS_GUIDELINE)],
        vec![child_m_rule, child_m_guide],
        vec![parent_x1_rule, parent_x1_guide],
    );
    assert_eq!(line4.basis.as_known(), Some(Basis::RULE));
    assert_eq!(line4.rating.as_known(), Some(Rating::NOT_OK));
}

/// Finding 4: shared-cut deck/Ledare disagreements from `guidelines::scope`
/// surface in `slots()` and pass `gate::consistent` when `drc` is first,
/// when `drc` is moved later in `PdkList`, and when `drc` is omitted from
/// `PdkList` while `matched_cuts` is listed.
#[test]
fn matched_cut_deck_disagreements_surface_with_and_without_drc_in_list() {
    use cell_rust_proto::ledare::Rect;
    use drc_proto::drc::Rule;
    use drc_report_rust_proto::ledare::{DrcDeck, DrcReport};
    use report_rust_proto::ledare::{MatchedCutJudgement, SignoffReport};
    use signoff_table_rust_proto::ledare::signoff::table::{SignoffTable, sentence::Of as Says};

    let make_inputs = || {
        let mut on = inputs("gf180mcuD");
        on.reports.drc = Some(DrcReport {
            cell: "toy".into(),
            pdk: "gf180mcuD".into(),
            decks: vec![DrcDeck {
                kind: signoff_configs::KLAYOUT_DRC.into(),
                deck: "gf180mcu.drc".into(),
                ..DrcDeck::default()
            }],
            guidelines: vec![Rule {
                name: "V1.4iii".into(),
                guideline: "V1.4iii".into(),
                kind: 1.into(),
                ..Rule::default()
            }],
            ..DrcReport::default()
        });
        on.reports.signoff = Some(SignoffReport {
            cell: "toy".into(),
            pdk: "gf180mcuD".into(),
            checked: vec!["matched_cuts".into()],
            matched_cut_guidelines: vec![MatchedCutJudgement {
                output: "V1.4iii".into(),
                cut: Some(Rect {
                    x0: 100,
                    y0: 200,
                    x1: 360,
                    y1: 460,
                    ..Rect::default()
                })
                .into(),
                enclosure_nm: 80,
                required_nm: 120,
                ..MatchedCutJudgement::default()
            }],
            ..SignoffReport::default()
        });
        on
    };

    // Case 1: `drc` first (default gf180mcuD list) -> DRC row fails with disagreement.
    let on_first = make_inputs();
    let slots_first = slots(&block(true, false), &on_first).expect("slots drc_first");
    let drc_line = slots_first
        .iter()
        .filter_map(Slot::listed)
        .find(|l| l.key == "drc")
        .expect("drc row");
    assert_eq!(drc_line.rating.as_known(), Some(Rating::NOT_OK));
    assert!(drc_line.result.contains("disagree"), "{}", drc_line.result);
    let p1 = vec![crate::table::process_table("gf180mcuD", &slots_first)];
    let t1 = SignoffTable {
        target: "//b:t_signoff_table".into(),
        block: "//b:t".into(),
        introduction: crate::render::introduction(&p1),
        processes: p1,
        ..Default::default()
    };
    assert_eq!(crate::gate::consistent(&t1), Vec::<String>::new());

    // Case 2: `drc` moved away from index 0 -> DRC row still fails with disagreement.
    let mut on_moved = make_inputs();
    let drc_entry = on_moved.list.checks.remove(0);
    assert_eq!(drc_entry.key, "drc");
    on_moved.list.checks.push(drc_entry);
    let slots_moved = slots(&block(true, false), &on_moved).expect("slots moved drc");
    let drc_moved = slots_moved
        .iter()
        .filter_map(Slot::listed)
        .find(|l| l.key == "drc")
        .expect("moved drc row");
    assert_eq!(drc_moved.rating.as_known(), Some(Rating::NOT_OK));
    assert!(
        drc_moved.result.contains("disagree"),
        "{}",
        drc_moved.result
    );
    let p2 = vec![crate::table::process_table("gf180mcuD", &slots_moved)];
    let t2 = SignoffTable {
        target: "//b:t_signoff_table".into(),
        block: "//b:t".into(),
        introduction: crate::render::introduction(&p2),
        processes: p2,
        ..Default::default()
    };
    assert_eq!(crate::gate::consistent(&t2), Vec::<String>::new());

    // Case 3: `drc` omitted from `PdkList` while `matched_cuts` is listed ->
    // disagreement surfaces on the `matched_cuts` row and passes `gate::consistent`.
    let mut on_no_drc = make_inputs();
    on_no_drc.list.checks.retain(|e| e.key != "drc");
    let slots_no_drc = slots(&block(true, false), &on_no_drc).expect("slots no drc");
    let mc_line = slots_no_drc
        .iter()
        .filter_map(Slot::listed)
        .find(|l| l.key == "matched_cuts")
        .expect("matched_cuts row");
    assert!(
        mc_line
            .sentences
            .iter()
            .any(|s| matches!(s.of, Some(Says::Failure(_)))),
        "expected Failure on matched_cuts when drc is omitted: {:?}",
        mc_line.sentences
    );
    assert!(mc_line.result.contains("disagree"), "{}", mc_line.result);
    let p3 = vec![crate::table::process_table("gf180mcuD", &slots_no_drc)];
    let t3 = SignoffTable {
        target: "//b:t_signoff_table".into(),
        block: "//b:t".into(),
        introduction: crate::render::introduction(&p3),
        processes: p3,
        ..Default::default()
    };
    assert_eq!(crate::gate::consistent(&t3), Vec::<String>::new());
}

#[test]
fn step_3_inherited_tap_contacts_with_pruned_fill_is_consistent_in_full_table() {
    use buffa::MessageField;
    use cell_rust_proto::ledare::Rect;
    use exceptions_rust_proto::ledare::EffectiveInputs;
    use report_rust_proto::ledare::{
        CellTransform, FindingPart, RemovedFill, RemovedLayer, SignoffFinding, SignoffReport,
        TapContactsPart, TestedChild, finding_part::Detail,
    };
    use signoff_table_rust_proto::ledare::signoff::table::SignoffTable;

    let mut on = inputs("gf180mcuD");
    let contact = Rect {
        x0: 10,
        y0: 20,
        x1: 230,
        y1: 240,
        ..Rect::default()
    };
    let child_report = SignoffReport {
        cell: "child".into(),
        pdk: "gf180mcuD".into(),
        checked: vec!["tap_contacts".into()],
        findings: vec![SignoffFinding {
            hazard: "tap_contacts".into(),
            item: "n-well of MP1".into(),
            value: 2.5,
            limit: 3.0,
            ratio: 3.0 / 2.5,
            unit: "%".into(),
            at_least: true,
            x_um: Some(1.0),
            y_um: Some(2.0),
            parts: vec![FindingPart {
                local_item: "n-well of MP1".into(),
                detail: Some(Detail::TapContacts(Box::new(TapContactsPart {
                    devices: vec!["MP1".into()],
                    contacts: vec![contact.clone()],
                    tap_contact_area_nm2: "250".into(),
                    channel_area_nm2: "10000".into(),
                    ..Default::default()
                }))),
                ..Default::default()
            }],
            ..Default::default()
        }],
        ..Default::default()
    };
    let parent_report = SignoffReport {
        cell: "parent".into(),
        pdk: "gf180mcuD".into(),
        checked: vec!["tap_contacts".into()],
        tested_children: vec![TestedChild {
            instance: "X1".into(),
            field: "c".into(),
            target: "//blocks/child:child".into(),
            ..Default::default()
        }],
        removed_fill: vec![RemovedFill {
            path: "X1".into(),
            layers: vec![RemovedLayer {
                layer: "m2".into(),
                polygons: 5,
                ..Default::default()
            }],
            ..Default::default()
        }],
        findings: vec![SignoffFinding {
            hazard: "tap_contacts".into(),
            item: "n-well of X1/MP1".into(),
            value: 2.5,
            limit: 3.0,
            ratio: 3.0 / 2.5,
            unit: "%".into(),
            at_least: true,
            x_um: Some(11.0),
            y_um: Some(2.0),
            parts: vec![FindingPart {
                instance: "X1".into(),
                field: "c".into(),
                child: "//blocks/child:child".into(),
                local_item: "n-well of MP1".into(),
                transform: MessageField::some(CellTransform {
                    x: 10_000,
                    ..Default::default()
                }),
                detail: Some(Detail::TapContacts(Box::new(TapContactsPart {
                    devices: vec!["MP1".into()],
                    contacts: vec![contact],
                    tap_contact_area_nm2: "250".into(),
                    channel_area_nm2: "10000".into(),
                    ..Default::default()
                }))),
                ..Default::default()
            }],
            ..Default::default()
        }],
        ..Default::default()
    };
    on.reports.signoff = Some(parent_report);
    on.self_inputs = Some(EffectiveInputs::default());
    on.child_baselines = vec![crate::inputs::ChildBaselineInputs {
        field: "c".into(),
        target: "//blocks/child:child".into(),
        inputs: EffectiveInputs::default(),
        signoff: Some(child_report),
        ..Default::default()
    }];
    let found = slots(&block(true, false), &on).expect("slots");
    let processes = vec![crate::table::process_table("gf180mcuD", &found)];
    let table = SignoffTable {
        target: "//blocks/parent:parent_signoff_table".into(),
        block: "//blocks/parent:parent".into(),
        introduction: crate::render::introduction(&processes),
        processes,
        ..Default::default()
    };
    assert_eq!(crate::gate::consistent(&table), Vec::<String>::new());
    let tap = found
        .iter()
        .filter_map(Slot::listed)
        .find(|l| l.key == "tap_contacts")
        .expect("tap_contacts line");
    assert_eq!(tap.rating.as_known(), Some(Rating::NOT_FOLLOWED));
    assert!(tap.result.contains("Inherits from"), "{}", tap.result);
}

#[test]
fn step_4_all_eight_pool_checks_and_mixed_failing_lines_are_consistent_in_table() {
    use buffa::MessageField;
    use cell_rust_proto::ledare::Rect;
    use electromigration_report_rust_proto::ledare::{
        CrossSectionSpan, ElectromigrationReport, LayerCurrent, NetCurrent, WireCurrent,
    };
    use exceptions_rust_proto::ledare::EffectiveInputs;
    use high_voltage_well_rule_rust_proto::ledare::HighVoltageWellRule;
    use high_voltage_wells_report_rust_proto::ledare::{
        HighVoltageWellsReport, WellFinding, WellPart,
    };
    use hot_carriers_report_rust_proto::ledare::{
        HotCarrierDevice, HotCarrierFinding, HotCarriersReport,
    };
    use listing::{Dict, Entry};
    use poly_currents_report_rust_proto::ledare::{PolyCurrentsReport, PolyNet, PolyRun};
    use quantity_rust_proto::ledare::Quantity;
    use report_rust_proto::ledare::{SignoffReport, TestedChild};
    use resistor_currents_report_rust_proto::ledare::{
        ResistorCurrentFinding, ResistorCurrentsReport,
    };
    use signoff_table_rust_proto::ledare::signoff::table::{SignoffTable, sentence::Of as Says};
    use voltages_report_rust_proto::ledare::{VoltageFinding, VoltagesReport};

    let rect = |x0: i64, y0: i64, x1: i64, y1: i64| Rect {
        x0,
        y0,
        x1,
        y1,
        ..Rect::default()
    };
    let span = |floor: i64| CrossSectionSpan {
        axis: "x".into(),
        at_nm: floor as f64,
        at_floor_nm: floor,
        at_rem: 0,
        at_den: 1,
        low_nm: 0,
        high_nm: 1000,
        ..Default::default()
    };
    let em_wire = |val: f64,
                   inst: &str,
                   field: &str,
                   child: &str,
                   inner: &str,
                   x_um: f64,
                   r: Rect,
                   sp: CrossSectionSpan| WireCurrent {
        figure: "rms".into(),
        value_ma: val,
        limit_ma: 1.0,
        ratio: val,
        state: "dc".into(),
        condition: "tt, 125 C".into(),
        x_um,
        y_um: 0.5,
        instance: inst.into(),
        field: field.into(),
        child: child.into(),
        instance_net: inner.into(),
        local_shapes: vec![r],
        local_span: MessageField::some(sp),
        ..Default::default()
    };

    // Child reports on gf180mcuD for all 8 participating pool checks.
    let child_em_w = em_wire(1.6, "", "", "", "", 0.1, rect(0, 0, 200, 1000), span(100));
    let child_em_tied_w = em_wire(1.4, "", "", "", "", 0.2, rect(500, 0, 700, 1000), span(600));
    let child_em = ElectromigrationReport {
        cell: "child".into(),
        pdk: "gf180mcuD".into(),
        declared: vec!["the DC state dc".into()],
        states: vec!["dc".into()],
        conditions: "tt, 125 C".into(),
        temperature_c: 125.0,
        limits_c: 125.0,
        nets: vec![
            NetCurrent {
                net: "in".into(),
                layers: vec![LayerCurrent {
                    layer: "m1".into(),
                    worst: MessageField::some(child_em_w.clone()),
                    over: vec![child_em_w],
                    ..Default::default()
                }],
                ..Default::default()
            },
            NetCurrent {
                net: "tied".into(),
                layers: vec![LayerCurrent {
                    layer: "m2".into(),
                    worst: MessageField::some(child_em_tied_w.clone()),
                    over: vec![child_em_tied_w],
                    ..Default::default()
                }],
                ..Default::default()
            },
        ],
        ..Default::default()
    };
    let child_v = VoltagesReport {
        cell: "child".into(),
        pdk: "gf180mcuD".into(),
        declared: vec!["the DC state dc".into()],
        device_count: 1,
        states: vec!["dc".into()],
        conditions: "tt, 125 C".into(),
        terminals: vec![VoltageFinding {
            item: "MN: V_DS".into(),
            device: "MN".into(),
            kind: "nmos".into(),
            device_class: "core".into(),
            quantity: "V_DS".into(),
            volts: 4.0,
            limit_v: 3.63,
            ratio: 4.0 / 3.63,
            beyond_v: 3.998,
            over: true,
            state: "dc".into(),
            condition: "tt, 125 C".into(),
            sources: vec!["GF180MCU manual".into()],
            ..Default::default()
        }],
        ..Default::default()
    };
    let child_hc = HotCarriersReport {
        cell: "child".into(),
        pdk: "gf180mcuD".into(),
        declared: vec!["the DC state dc".into()],
        source: "GF180MCU design manual".into(),
        guideline: true,
        mosfets: 1,
        fraction: 0.5,
        na_per_square: 100.0,
        states: vec!["dc".into()],
        conditions: "tt, 125 C".into(),
        devices: vec![HotCarrierDevice {
            device: "MN".into(),
            device_class: "core".into(),
            kind: "nmos".into(),
            drain: MessageField::some(HotCarrierFinding {
                item: "MN: V_DS".into(),
                value: 3.7,
                limit: 1.815,
                ratio: 3.7 / 1.815,
                beyond_v: 3.7 - 1.815,
                over: true,
                state: "dc".into(),
                condition: "tt, 125 C".into(),
                ..Default::default()
            }),
            ..Default::default()
        }],
        ..Default::default()
    };
    let child_rc = ResistorCurrentsReport {
        cell: "child".into(),
        pdk: "gf180mcuD".into(),
        declared: vec!["the DC state dc".into()],
        source: "GF180MCU manual".into(),
        resistor_count: 1,
        states: vec!["dc".into()],
        conditions: "tt, 125 C".into(),
        resistors: vec![ResistorCurrentFinding {
            item: "R1".into(),
            device_class: "poly".into(),
            width_um: 1.0,
            ma_per_um: 0.7,
            limit_ma_per_um: 0.5,
            ratio: 1.4,
            beyond_ma_per_um: 0.2,
            over: true,
            state: "dc".into(),
            condition: "tt, 125 C".into(),
            ..Default::default()
        }],
        ..Default::default()
    };
    let child_poly = PolyCurrentsReport {
        cell: "child".into(),
        pdk: "gf180mcuD".into(),
        declared: vec!["the DC state dc".into()],
        source: "GF180MCU manual".into(),
        poly_shapes: 1,
        states: vec!["dc".into()],
        conditions: "tt, 125 C".into(),
        least_um: 0.18,
        drop_limit_mv: 50.0,
        nets: vec![PolyNet {
            item: "g".into(),
            limit: 0.5,
            ratio: 1.6,
            over: true,
            runs: vec![PolyRun {
                ma_per_um: 0.8,
                narrowest_um: 0.2,
                drop_mv: 60.0,
                critical: true,
                ratio: 1.6,
                over: true,
                state: "dc".into(),
                condition: "tt, 125 C".into(),
                x_um: 1.0,
                y_um: 2.0,
                local_shapes: vec![rect(0, 0, 200, 1000)],
                ..Default::default()
            }],
            ..Default::default()
        }],
        ..Default::default()
    };
    let hv_rule = HighVoltageWellRule {
        well: "nwell".into(),
        marker: "hv".into(),
        above: MessageField::some(Quantity {
            value: Some(1.8),
            unit: Some("V".into()),
            ..Default::default()
        }),
        ..Default::default()
    };
    let child_hvw = HighVoltageWellsReport {
        cell: "child".into(),
        pdk: "gf180mcuD".into(),
        declared: vec!["the DC state dc".into()],
        source: "GF180MCU manual".into(),
        well_count: 1,
        states: vec!["dc".into()],
        conditions: "tt, 125 C".into(),
        rule: MessageField::some(hv_rule.clone()),
        wells: vec![WellFinding {
            item: "vdd".into(),
            volts: 3.3,
            above_v: 1.8,
            beyond_v: 1.5,
            high: true,
            wells: 1,
            marked: 0,
            falls_short: true,
            x_um: 0.0,
            y_um: 0.0,
            parts: vec![WellPart {
                local_net: "vdd".into(),
                rects: vec![rect(0, 0, 1000, 1000)],
                marked: false,
                ..Default::default()
            }],
            ..Default::default()
        }],
        ..Default::default()
    };

    // Parent reports: mixed electromigration layer (WORST inherited + OVER own accepted)
    // plus tied-place worst (`own == None`) whose only OVER wire is inherited;
    // mixed poly net (1 inherited run + 1 parent-owned run accepted);
    // mixed high_voltage_wells net (1 inherited WellPart + 1 own WellPart accepted);
    // inherited hot_carriers, voltages, resistor_currents, preferred_resistor_currents.
    let parent_em_inh = em_wire(
        1.5,
        "X1",
        "c",
        "//blocks/child:child",
        "in",
        10.1,
        rect(0, 0, 200, 1000),
        span(100),
    );
    let parent_em_own = em_wire(
        1.2,
        "",
        "",
        "",
        "",
        20.0,
        rect(2000, 0, 2200, 1000),
        span(2100),
    );
    let parent_em_tied_worst =
        em_wire(1.3, "X1 and X2", "", "", "", 0.0, rect(0, 0, 0, 0), span(0));
    let parent_em_tied_over = em_wire(
        1.3,
        "X1",
        "c",
        "//blocks/child:child",
        "tied",
        10.2,
        rect(500, 0, 700, 1000),
        span(600),
    );
    let parent_em = ElectromigrationReport {
        cell: "parent".into(),
        pdk: "gf180mcuD".into(),
        declared: vec!["the DC state dc".into()],
        states: vec!["dc".into()],
        conditions: "tt, 125 C".into(),
        temperature_c: 125.0,
        limits_c: 125.0,
        nets: vec![
            NetCurrent {
                net: "sig".into(),
                layers: vec![LayerCurrent {
                    layer: "m1".into(),
                    worst: MessageField::some(parent_em_inh.clone()),
                    over: vec![parent_em_inh, parent_em_own],
                    ..Default::default()
                }],
                ..Default::default()
            },
            NetCurrent {
                net: "tied_top".into(),
                layers: vec![LayerCurrent {
                    layer: "m2".into(),
                    worst: MessageField::some(parent_em_tied_worst),
                    over: vec![parent_em_tied_over],
                    ..Default::default()
                }],
                ..Default::default()
            },
        ],
        ..Default::default()
    };
    let parent_v = VoltagesReport {
        cell: "parent".into(),
        pdk: "gf180mcuD".into(),
        declared: vec!["the DC state dc".into()],
        device_count: 1,
        states: vec!["dc".into()],
        conditions: "tt, 125 C".into(),
        terminals: vec![VoltageFinding {
            item: "X1/MN: V_DS".into(),
            device: "X1/MN".into(),
            kind: "nmos".into(),
            device_class: "core".into(),
            quantity: "V_DS".into(),
            volts: 3.9,
            limit_v: 3.63,
            ratio: 3.9 / 3.63,
            beyond_v: 3.898,
            over: true,
            state: "dc".into(),
            condition: "tt, 125 C".into(),
            sources: vec!["GF180MCU manual".into()],
            instance: "X1".into(),
            field: "c".into(),
            child: "//blocks/child:child".into(),
            local_device: "MN".into(),
            local_item: "MN: V_DS".into(),
            ..Default::default()
        }],
        ..Default::default()
    };
    let parent_hc = HotCarriersReport {
        cell: "parent".into(),
        pdk: "gf180mcuD".into(),
        declared: vec!["the DC state dc".into()],
        source: "GF180MCU design manual".into(),
        guideline: true,
        mosfets: 1,
        fraction: 0.5,
        na_per_square: 100.0,
        states: vec!["dc".into()],
        conditions: "tt, 125 C".into(),
        devices: vec![HotCarrierDevice {
            device: "X1/MN".into(),
            device_class: "core".into(),
            kind: "nmos".into(),
            instance: "X1".into(),
            field: "c".into(),
            child: "//blocks/child:child".into(),
            local_device: "MN".into(),
            drain: MessageField::some(HotCarrierFinding {
                item: "X1/MN: V_DS".into(),
                value: 3.65,
                limit: 1.815,
                ratio: 3.65 / 1.815,
                beyond_v: 3.65 - 1.815,
                over: true,
                state: "dc".into(),
                condition: "tt, 125 C".into(),
                ..Default::default()
            }),
            ..Default::default()
        }],
        ..Default::default()
    };
    let parent_rc = ResistorCurrentsReport {
        cell: "parent".into(),
        pdk: "gf180mcuD".into(),
        declared: vec!["the DC state dc".into()],
        source: "GF180MCU manual".into(),
        resistor_count: 1,
        states: vec!["dc".into()],
        conditions: "tt, 125 C".into(),
        resistors: vec![ResistorCurrentFinding {
            item: "X1/R1".into(),
            device_class: "poly".into(),
            width_um: 1.0,
            ma_per_um: 0.65,
            limit_ma_per_um: 0.5,
            ratio: 1.3,
            beyond_ma_per_um: 0.15,
            over: true,
            state: "dc".into(),
            condition: "tt, 125 C".into(),
            instance: "X1".into(),
            field: "c".into(),
            child: "//blocks/child:child".into(),
            local_item: "R1".into(),
            ..Default::default()
        }],
        ..Default::default()
    };
    let parent_poly = PolyCurrentsReport {
        cell: "parent".into(),
        pdk: "gf180mcuD".into(),
        declared: vec!["the DC state dc".into()],
        source: "GF180MCU manual".into(),
        poly_shapes: 2,
        states: vec!["dc".into()],
        conditions: "tt, 125 C".into(),
        least_um: 0.18,
        drop_limit_mv: 50.0,
        nets: vec![PolyNet {
            item: "sig".into(),
            limit: 0.5,
            ratio: 1.5,
            over: true,
            runs: vec![
                PolyRun {
                    ma_per_um: 0.75,
                    narrowest_um: 0.22,
                    drop_mv: 58.0,
                    critical: true,
                    ratio: 1.5,
                    over: true,
                    state: "dc".into(),
                    condition: "tt, 125 C".into(),
                    x_um: 11.0,
                    y_um: 2.0,
                    instance: "X1".into(),
                    field: "c".into(),
                    child: "//blocks/child:child".into(),
                    instance_net: "g".into(),
                    local_shapes: vec![rect(0, 0, 200, 1000)],
                    ..Default::default()
                },
                PolyRun {
                    ma_per_um: 0.6,
                    narrowest_um: 0.25,
                    drop_mv: 52.0,
                    critical: true,
                    ratio: 1.2,
                    over: true,
                    state: "dc".into(),
                    condition: "tt, 125 C".into(),
                    x_um: 20.0,
                    y_um: 2.0,
                    local_shapes: vec![rect(20000, 0, 20250, 1000)],
                    ..Default::default()
                },
            ],
            ..Default::default()
        }],
        ..Default::default()
    };
    let parent_hvw = HighVoltageWellsReport {
        cell: "parent".into(),
        pdk: "gf180mcuD".into(),
        declared: vec!["the DC state dc".into()],
        source: "GF180MCU manual".into(),
        well_count: 2,
        states: vec!["dc".into()],
        conditions: "tt, 125 C".into(),
        rule: MessageField::some(hv_rule),
        wells: vec![WellFinding {
            item: "vdd_top".into(),
            volts: 3.2,
            above_v: 1.8,
            beyond_v: 1.4,
            high: true,
            wells: 2,
            marked: 0,
            falls_short: true,
            x_um: 0.0,
            y_um: 0.0,
            parts: vec![
                WellPart {
                    instance: "X1".into(),
                    field: "c".into(),
                    child: "//blocks/child:child".into(),
                    local_net: "vdd".into(),
                    rects: vec![rect(0, 0, 1000, 1000)],
                    marked: false,
                    ..Default::default()
                },
                WellPart {
                    local_net: "vdd_top".into(),
                    rects: vec![rect(5000, 5000, 6000, 6000)],
                    marked: false,
                    ..Default::default()
                },
            ],
            ..Default::default()
        }],
        ..Default::default()
    };

    let make_inputs = |list_own_mixed: bool| {
        let mut on = inputs("gf180mcuD");
        for entry in &mut on.list.checks {
            if matches!(
                entry.key.as_str(),
                "preferred_resistor_currents" | "high_voltage_wells"
            ) {
                entry.kind = Some(CheckKind::Tool(Box::new(
                    list_rust_proto::ledare::CheckTool {
                        shape: CheckToolShape::CHECK_TOOL_SHAPE_POOL_CHECK.into(),
                        ..Default::default()
                    },
                )));
            }
        }
        on.reports.signoff = Some(SignoffReport {
            cell: "parent".into(),
            pdk: "gf180mcuD".into(),
            tested_children: vec![TestedChild {
                instance: "X1".into(),
                field: "c".into(),
                target: "//blocks/child:child".into(),
                ..Default::default()
            }],
            ..Default::default()
        });
        on.reports.electromigration = Some(parent_em.clone());
        on.reports.voltages = Some(parent_v.clone());
        on.reports.hot_carriers = Some(parent_hc.clone());
        on.reports.resistor_currents = Some(parent_rc.clone());
        on.reports.preferred_resistor_currents = Some(parent_rc.clone());
        on.reports.poly_currents = Some(parent_poly.clone());
        on.reports.narrow_poly = Some(parent_poly.clone());
        on.reports.high_voltage_wells = Some(parent_hvw.clone());
        on.self_inputs = Some(EffectiveInputs::default());
        on.child_baselines = vec![crate::inputs::ChildBaselineInputs {
            field: "c".into(),
            target: "//blocks/child:child".into(),
            inputs: EffectiveInputs::default(),
            electromigration: Some(child_em.clone()),
            voltages: Some(child_v.clone()),
            hot_carriers: Some(child_hc.clone()),
            resistor_currents: Some(child_rc.clone()),
            preferred_resistor_currents: Some(child_rc.clone()),
            poly_currents: Some(child_poly.clone()),
            narrow_poly: Some(child_poly.clone()),
            high_voltage_wells: Some(child_hvw.clone()),
            ..Default::default()
        }];
        if list_own_mixed {
            let mut em_e = Dict::new();
            em_e.set(
                "sig: m1",
                Entry {
                    why: "top-level feeder".into(),
                    at_most: Some(1.3),
                },
            );
            on.listed.listed_entries.set("electromigration", em_e);
            for key in ["poly_currents", "narrow_poly"] {
                let mut pe = Dict::new();
                pe.set(
                    "sig",
                    Entry {
                        why: "top-level poly run".into(),
                        at_most: Some(1.3),
                    },
                );
                on.listed.listed_entries.set(key, pe);
            }
            let mut hvw_e = Dict::new();
            hvw_e.set(
                "vdd_top",
                Entry {
                    why: "top-level unmarked well".into(),
                    at_most: None,
                },
            );
            on.listed.listed_entries.set("high_voltage_wells", hvw_e);
        }
        on
    };

    // Passing case: all 8 pool checks pass (mixed own items accepted, child items inherited).
    let on_pass = make_inputs(true);
    let found_pass = slots(&block(true, false), &on_pass).expect("passing slots");
    let processes_pass = vec![crate::table::process_table("gf180mcuD", &found_pass)];
    let table_pass = SignoffTable {
        target: "//blocks/parent:parent_signoff_table".into(),
        block: "//blocks/parent:parent".into(),
        introduction: crate::render::introduction(&processes_pass),
        processes: processes_pass,
        ..Default::default()
    };
    assert_eq!(crate::gate::consistent(&table_pass), Vec::<String>::new());
    assert!(
        table_pass
            .introduction
            .iter()
            .any(|s| s == crate::render::INHERITED_INTRO),
        "expected INHERITED_INTRO"
    );
    for key in [
        "electromigration",
        "voltages",
        "hot_carriers",
        "resistor_currents",
        "preferred_resistor_currents",
        "poly_currents",
        "narrow_poly",
        "high_voltage_wells",
    ] {
        let matching: Vec<&Line> = found_pass
            .iter()
            .filter_map(Slot::listed)
            .filter(|l| l.key == key && l.result.contains("Inherits from"))
            .collect();
        assert_eq!(
            matching.len(),
            1,
            "expected exactly one inheriting row for {key}, got {matching:?}"
        );
        let line = matching[0];
        assert!(
            matches!(
                line.rating.as_known(),
                Some(Rating::NOT_OK | Rating::NOT_FOLLOWED)
            ),
            "{key}: expected Not OK / Not followed, got {:?}",
            line.rating
        );
        assert!(
            line.items
                .iter()
                .any(|i| i.accepted_by == crate::accepts::INHERITED && i.acceptance.is_some()),
            "{key}: expected linked inherited item"
        );
    }

    // Mixed failing case: omitting parent-owned entries fails electromigration, poly_currents,
    // narrow_poly, and high_voltage_wells while keeping Says::Inherited linked and passing gate::consistent!
    let on_fail = make_inputs(false);
    let found_fail = slots(&block(true, false), &on_fail).expect("mixed failing slots");
    let processes_fail = vec![crate::table::process_table("gf180mcuD", &found_fail)];
    let table_fail = SignoffTable {
        target: "//blocks/parent:parent_signoff_table".into(),
        block: "//blocks/parent:parent".into(),
        introduction: crate::render::introduction(&processes_fail),
        processes: processes_fail,
        ..Default::default()
    };
    assert_eq!(crate::gate::consistent(&table_fail), Vec::<String>::new());
    for key in [
        "electromigration",
        "poly_currents",
        "narrow_poly",
        "high_voltage_wells",
    ] {
        let line = found_fail
            .iter()
            .filter_map(Slot::listed)
            .find(|l| l.key == key)
            .unwrap_or_else(|| panic!("missing failing {key} line"));
        assert!(
            line.sentences
                .iter()
                .any(|s| matches!(s.of, Some(Says::Failure(_)))),
            "{key}: expected Failure sentence"
        );
        assert!(
            line.sentences
                .iter()
                .any(|s| matches!(s.of, Some(Says::Inherited(_)))),
            "{key}: expected Inherited sentence alongside Failure"
        );
    }

    // Gate mutation checks: corrupting an inherited pool item's acceptance or
    // place must be rejected by `gate::consistent` on every pool family.
    for key in [
        "electromigration",
        "voltages",
        "hot_carriers",
        "resistor_currents",
        "poly_currents",
        "high_voltage_wells",
    ] {
        let mut bad_table = table_pass.clone();
        let target_line = bad_table.processes[0]
            .parts
            .iter_mut()
            .flat_map(|p| &mut p.lines)
            .find(|l| {
                l.key == key
                    && l.items
                        .iter()
                        .any(|i| i.accepted_by == crate::accepts::INHERITED)
            })
            .unwrap_or_else(|| panic!("expected inheriting line for {key}"));
        let inh_item = target_line
            .items
            .iter_mut()
            .find(|i| i.accepted_by == crate::accepts::INHERITED)
            .expect("inherited item");
        inh_item.accepted = "bogus own reason".into();
        let probs = crate::gate::consistent(&bad_table);
        assert!(
            !probs.is_empty(),
            "{key}: gate must reject inherited item carrying own accepted reason"
        );

        let mut no_cell = table_pass.clone();
        let target_line = no_cell.processes[0]
            .parts
            .iter_mut()
            .flat_map(|p| &mut p.lines)
            .find(|l| {
                l.key == key
                    && l.items
                        .iter()
                        .any(|i| i.accepted_by == crate::accepts::INHERITED)
            })
            .expect("inheriting line");
        let inh_item = target_line
            .items
            .iter_mut()
            .find(|i| i.accepted_by == crate::accepts::INHERITED)
            .expect("inherited item");
        inh_item.places[0].cell.clear();
        let probs = crate::gate::consistent(&no_cell);
        assert!(
            !probs.is_empty(),
            "{key}: gate must reject inherited item without place.cell"
        );
    }
}

/// Round-1 review regressions for table composition and gate consistency:
/// - Finding 3: `high_voltage_wells` emits parent-frame `(x_um, y_um)` on both
///   inherited items and mixed residual non-inherited child items.
/// - Finding 4: `PdkList.item_basis` applies symmetrically in both directions
///   across pool checks (including `voltages` rows and `accepted_as` aliases)
///   and passes `gate::consistent`.
/// - Finding 5: a stale `voltages` node-cause entry (`"out: overshoot"`) that
///   covered only an inherited `transients` finding routes to the `transients`
///   row (alongside `Says::Inherited`), not `gate and channel`.
#[test]
fn pool_table_parent_frame_well_origins_item_basis_and_stale_transient_node_routing() {
    use buffa::MessageField;
    use cell_rust_proto::ledare::Rect;
    use exceptions_rust_proto::ledare::EffectiveInputs;
    use high_voltage_well_rule_rust_proto::ledare::HighVoltageWellRule;
    use high_voltage_wells_report_rust_proto::ledare::{
        HighVoltageWellsReport, WellFinding, WellPart,
    };
    use hot_carriers_report_rust_proto::ledare::{
        HotCarrierDevice, HotCarrierFinding, HotCarriersReport,
    };
    use listing::{Dict, Entry};
    use placement_transform_rust_proto::ledare::PlacementTransform;
    use quantity_rust_proto::ledare::Quantity;
    use report_rust_proto::ledare::{SignoffReport, TestedChild};
    use resistor_currents_report_rust_proto::ledare::{
        ResistorCurrentFinding, ResistorCurrentsReport,
    };
    use signoff_table_rust_proto::ledare::signoff::table::{SignoffTable, sentence::Of as Says};
    use voltages_report_rust_proto::ledare::{
        LocalVoltageCause, VoltageCause, VoltageFinding, VoltagesReport,
    };

    let check_table = |found: &[Slot]| {
        let processes = vec![crate::table::process_table("gf180mcuD", found)];
        let table = SignoffTable {
            target: "//blocks/parent:parent_signoff_table".into(),
            block: "//blocks/parent:parent".into(),
            introduction: crate::render::introduction(&processes),
            processes,
            ..Default::default()
        };
        assert_eq!(crate::gate::consistent(&table), Vec::<String>::new());
    };

    // --- Finding 3: parent-frame (x_um, y_um) for inherited & mixed residual high_voltage_wells ---
    {
        let rule = HighVoltageWellRule {
            well: "nwell".into(),
            marker: "dualgate".into(),
            above: MessageField::some(Quantity {
                value: Some(3.63),
                unit: Some("V".into()),
                ..Default::default()
            }),
            ..Default::default()
        };
        let child_rect = Rect {
            x0: 0,
            y0: 0,
            x1: 2000,
            y1: 1000,
            ..Default::default()
        };
        // X1 placed at (20_000, 10_000) rotated 90°: (0,0)-(2000,1000) -> (19_000, 10_000)-(20_000, 12_000)
        // Parent-frame origin = (19.0, 10.0) um!
        let part_x1 = WellPart {
            instance: "X1".into(),
            field: "c1".into(),
            child: "//blocks/child:child".into(),
            local_net: "vdd".into(),
            marked: false,
            rects: vec![child_rect.clone()],
            transform: MessageField::some(PlacementTransform {
                x: 20_000,
                y: 10_000,
                rotation: 90,
                mirror: false,
                ..Default::default()
            }),
            ..Default::default()
        };
        // X2 non-inherited child placed at (50_000, 60_000): (1000, 2000) -> (51.0, 62.0) um!
        let part_x2 = WellPart {
            instance: "X2".into(),
            field: "c2".into(),
            child: "//blocks/other:other".into(),
            local_net: "vdd".into(),
            marked: false,
            rects: vec![Rect {
                x0: 1000,
                y0: 2000,
                x1: 3000,
                y1: 4000,
                ..Default::default()
            }],
            transform: MessageField::some(PlacementTransform {
                x: 50_000,
                y: 60_000,
                rotation: 0,
                mirror: false,
                ..Default::default()
            }),
            ..Default::default()
        };
        let mut on = inputs("gf180mcuD");
        if let Some(hvw_entry) = on
            .list
            .checks
            .iter_mut()
            .find(|e| e.key == "high_voltage_wells")
        {
            hvw_entry.kind = Some(CheckKind::Tool(Box::new(
                list_rust_proto::ledare::CheckTool {
                    shape: CheckToolShape::CHECK_TOOL_SHAPE_POOL_CHECK.into(),
                    ..Default::default()
                },
            )));
        }
        on.self_inputs = Some(EffectiveInputs::default());
        on.reports.signoff = Some(SignoffReport {
            cell: "parent".into(),
            pdk: "gf180mcuD".into(),
            tested_children: vec![
                TestedChild {
                    instance: "X1".into(),
                    field: "c1".into(),
                    target: "//blocks/child:child".into(),
                    ..Default::default()
                },
                TestedChild {
                    instance: "X2".into(),
                    field: "c2".into(),
                    target: "//blocks/other:other".into(),
                    ..Default::default()
                },
            ],
            ..Default::default()
        });
        on.reports.high_voltage_wells = Some(HighVoltageWellsReport {
            cell: "parent".into(),
            pdk: "gf180mcuD".into(),
            declared: vec!["the DC state dc".into()],
            source: "GF180MCU manual".into(),
            conditions: "tt, 125 C".into(),
            states: vec!["dc".into()],
            rule: MessageField::some(rule.clone()),
            well_count: 2,
            wells: vec![WellFinding {
                item: "vdd_hv".into(),
                wells: 2,
                marked: 0,
                volts: 4.9,
                beyond_v: 4.899,
                above_v: 3.63,
                high: true,
                falls_short: true,
                x_um: 19.0,
                y_um: 10.0,
                state: "dc".into(),
                condition: "tt, 125 C".into(),
                parts: vec![part_x1, part_x2],
                ..Default::default()
            }],
            ..Default::default()
        });
        on.child_baselines = vec![crate::inputs::ChildBaselineInputs {
            field: "c1".into(),
            target: "//blocks/child:child".into(),
            inputs: EffectiveInputs::default(),
            high_voltage_wells: Some(HighVoltageWellsReport {
                cell: "child".into(),
                pdk: "gf180mcuD".into(),
                declared: vec!["the DC state dc".into()],
                source: "GF180MCU manual".into(),
                conditions: "tt, 125 C".into(),
                states: vec!["dc".into()],
                rule: MessageField::some(rule),
                well_count: 1,
                wells: vec![WellFinding {
                    item: "vdd".into(),
                    wells: 1,
                    marked: 0,
                    volts: 5.0,
                    beyond_v: 4.999,
                    above_v: 3.63,
                    high: true,
                    falls_short: true,
                    x_um: 0.0,
                    y_um: 0.0,
                    state: "dc".into(),
                    condition: "tt, 125 C".into(),
                    parts: vec![WellPart {
                        marked: false,
                        rects: vec![child_rect],
                        ..Default::default()
                    }],
                    ..Default::default()
                }],
                ..Default::default()
            }),
            ..Default::default()
        }];
        let mut hvw_e = Dict::new();
        hvw_e.set(
            "vdd_hv",
            Entry {
                why: "remaining child well".into(),
                at_most: None,
            },
        );
        on.listed.listed_entries.set("high_voltage_wells", hvw_e);

        let found = slots(&block(true, false), &on).expect("hvw slots");
        check_table(&found);
        let hvw_line = found
            .iter()
            .filter_map(Slot::listed)
            .find(|l| l.key == "high_voltage_wells")
            .expect("hvw line");
        let own_item = hvw_line
            .items
            .iter()
            .find(|i| i.accepted_by == crate::accepts::KNOWN_VIOLATION)
            .expect("residual item");
        assert_eq!(own_item.places[0].x_um, Some(51.0));
        assert_eq!(own_item.places[0].y_um, Some(62.0));
        let inh_item = hvw_line
            .items
            .iter()
            .find(|i| i.accepted_by == crate::accepts::INHERITED)
            .expect("inherited item");
        assert_eq!(inh_item.places[0].x_um, Some(19.0));
        assert_eq!(inh_item.places[0].y_um, Some(10.0));
    }

    // --- Finding 4: symmetric `PdkList.item_basis` on pool checks + voltages rows ---
    {
        // Case A: Guideline check (`preferred_resistor_currents`, `voltages`) with a
        // rule-basis `item_basis` override -> keeps `Rating::NOT_OK` (and passes gate).
        let mut on = inputs("gf180mcuD");
        let prc = on
            .list
            .checks
            .iter_mut()
            .find(|e| e.key == "preferred_resistor_currents")
            .expect("preferred_resistor_currents");
        prc.kind = Some(CheckKind::Tool(Box::new(
            list_rust_proto::ledare::CheckTool {
                shape: CheckToolShape::CHECK_TOOL_SHAPE_POOL_CHECK.into(),
                ..Default::default()
            },
        )));
        prc.basis = CheckBasis::CHECK_BASIS_GUIDELINE.into();
        prc.item_basis
            .insert("R_RULE".into(), CheckBasis::CHECK_BASIS_RULE.into());
        let volt = on
            .list
            .checks
            .iter_mut()
            .find(|e| e.key == "voltages")
            .expect("voltages");
        volt.basis = CheckBasis::CHECK_BASIS_GUIDELINE.into();
        volt.item_basis
            .insert("core: supply".into(), CheckBasis::CHECK_BASIS_RULE.into());

        on.reports.preferred_resistor_currents = Some(ResistorCurrentsReport {
            cell: "toy".into(),
            pdk: "gf180mcuD".into(),
            declared: vec!["the DC state dc".into()],
            source: "GF180MCU manual".into(),
            guideline: true,
            resistor_count: 1,
            states: vec!["dc".into()],
            conditions: "tt, 125 C".into(),
            resistors: vec![ResistorCurrentFinding {
                item: "R_RULE".into(),
                device_class: "poly".into(),
                width_um: 1.0,
                ma_per_um: 0.2,
                limit_ma_per_um: 0.1,
                ratio: 2.0,
                beyond_ma_per_um: 0.199,
                over: true,
                state: "dc".into(),
                condition: "tt, 125 C".into(),
                ..Default::default()
            }],
            ..Default::default()
        });
        on.reports.voltages = Some(VoltagesReport {
            cell: "toy".into(),
            pdk: "gf180mcuD".into(),
            device_count: 1,
            declared: vec!["dc".into()],
            no_activity: "DC only".into(),
            source: "GF180MCU limits".into(),
            conditions: "tt, 90 °C".into(),
            supply_v: 3.3,
            states: vec!["dc".into()],
            supplies: vec![VoltageFinding {
                item: "core: supply".into(),
                sources: vec!["GF180MCU limits".into()],
                volts: 3.3,
                limit_v: 3.0,
                ratio: 3.3 / 3.0,
                over: true,
                ..Default::default()
            }],
            ..Default::default()
        });
        let mut prc_e = Dict::new();
        prc_e.set(
            "R_RULE",
            Entry {
                why: "accepted rule item on guideline check".into(),
                at_most: Some(2.5),
            },
        );
        on.listed
            .listed_entries
            .set("preferred_resistor_currents", prc_e);
        let mut volt_e = Dict::new();
        volt_e.set(
            "core: supply",
            Entry {
                why: "accepted rule supply on guideline voltages".into(),
                at_most: Some(1.2),
            },
        );
        on.listed.listed_entries.set("voltages", volt_e);

        let found_a = slots(&block(true, false), &on).expect("guideline+rule item slots");
        check_table(&found_a);
        let prc_line = found_a
            .iter()
            .filter_map(Slot::listed)
            .find(|l| l.key == "preferred_resistor_currents")
            .expect("prc line");
        assert_eq!(prc_line.basis.as_known(), Some(Basis::GUIDELINE));
        assert_eq!(prc_line.rating.as_known(), Some(Rating::NOT_OK));
        let v_supply = found_a
            .iter()
            .filter_map(Slot::listed)
            .find(|l| l.key == "voltages" && l.part == "supply")
            .expect("voltage supply line");
        assert_eq!(v_supply.basis.as_known(), Some(Basis::GUIDELINE));
        assert_eq!(v_supply.rating.as_known(), Some(Rating::NOT_OK));

        // Even when the rule item fails (`Says::Failure`), guideline check + rule item_basis
        // stays `Rating::NOT_OK` and passes `gate::consistent`!
        let mut on_failing = on.clone();
        on_failing
            .listed
            .listed_entries
            .set("preferred_resistor_currents", Dict::new());
        let found_fail = slots(&block(true, false), &on_failing).expect("failing slots");
        check_table(&found_fail);
        let prc_fail = found_fail
            .iter()
            .filter_map(Slot::listed)
            .find(|l| l.key == "preferred_resistor_currents")
            .expect("failing prc line");
        assert_eq!(prc_fail.basis.as_known(), Some(Basis::GUIDELINE));
        assert_eq!(prc_fail.rating.as_known(), Some(Rating::NOT_OK));

        // Case B: Rule check (`hot_carriers`, `voltages` via node-cause alias `accepted_as`)
        // where EVERY over item has guideline basis -> becomes `Rating::NOT_FOLLOWED`!
        let mut on_b = inputs("gf180mcuD");
        let hc = on_b
            .list
            .checks
            .iter_mut()
            .find(|e| e.key == "hot_carriers")
            .expect("hot_carriers");
        hc.basis = CheckBasis::CHECK_BASIS_RULE.into();
        hc.item_basis
            .insert("MN: V_DS".into(), CheckBasis::CHECK_BASIS_GUIDELINE.into());
        let vb = on_b
            .list
            .checks
            .iter_mut()
            .find(|e| e.key == "voltages")
            .expect("voltages");
        vb.basis = CheckBasis::CHECK_BASIS_RULE.into();
        vb.item_basis.insert(
            "out: overshoot".into(),
            CheckBasis::CHECK_BASIS_GUIDELINE.into(),
        );
        on_b.reports.hot_carriers = Some(HotCarriersReport {
            cell: "toy".into(),
            pdk: "gf180mcuD".into(),
            declared: vec!["the DC state dc".into()],
            source: "GF180MCU design manual".into(),
            guideline: true,
            mosfets: 1,
            fraction: 0.5,
            na_per_square: 100.0,
            states: vec!["dc".into()],
            conditions: "tt, 125 C".into(),
            devices: vec![HotCarrierDevice {
                device: "MN".into(),
                device_class: "core".into(),
                kind: "nmos".into(),
                drain: MessageField::some(HotCarrierFinding {
                    item: "MN: V_DS".into(),
                    value: 3.65,
                    limit: 1.815,
                    ratio: 3.65 / 1.815,
                    beyond_v: 3.65 - 1.815,
                    over: true,
                    state: "dc".into(),
                    condition: "tt, 125 C".into(),
                    ..Default::default()
                }),
                ..Default::default()
            }],
            ..Default::default()
        });
        on_b.reports.voltages = Some(VoltagesReport {
            cell: "toy".into(),
            pdk: "gf180mcuD".into(),
            device_count: 1,
            declared: vec!["the DC state dc".into()],
            no_activity: "DC only".into(),
            source: "GF180MCU limits".into(),
            conditions: "tt, 90 °C".into(),
            supply_v: 3.3,
            states: vec!["dc".into()],
            terminals: vec![VoltageFinding {
                item: "MN: V_GS".into(),
                device: "MN".into(),
                kind: "nmos".into(),
                device_class: "core".into(),
                quantity: "V_GS".into(),
                volts: 3.8,
                limit_v: 3.63,
                ratio: 3.8 / 3.63,
                beyond_v: 3.799,
                over: true,
                state: "dc".into(),
                condition: "tt, 90 °C".into(),
                sources: vec!["GF180MCU limits".into()],
                causes: vec![VoltageCause {
                    node: "out".into(),
                    ..Default::default()
                }],
                ..Default::default()
            }],
            ..Default::default()
        });
        let mut hc_e = Dict::new();
        hc_e.set(
            "MN: V_DS",
            Entry {
                why: "guideline item on rule check".into(),
                at_most: Some(2.5),
            },
        );
        on_b.listed.listed_entries.set("hot_carriers", hc_e);
        let mut vb_e = Dict::new();
        vb_e.set(
            "out: overshoot",
            Entry {
                why: "guideline node alias on rule voltages".into(),
                at_most: Some(1.2),
            },
        );
        on_b.listed.listed_entries.set("voltages", vb_e);

        let found_b = slots(&block(true, false), &on_b).expect("rule+guideline item slots");
        check_table(&found_b);
        let hc_line = found_b
            .iter()
            .filter_map(Slot::listed)
            .find(|l| l.key == "hot_carriers")
            .expect("hc line");
        assert_eq!(hc_line.basis.as_known(), Some(Basis::RULE));
        assert_eq!(hc_line.rating.as_known(), Some(Rating::NOT_FOLLOWED));
        let v_gate = found_b
            .iter()
            .filter_map(Slot::listed)
            .find(|l| l.key == "voltages" && l.part == "gate and channel")
            .expect("voltage gate line");
        assert_eq!(v_gate.basis.as_known(), Some(Basis::RULE));
        assert_eq!(v_gate.rating.as_known(), Some(Rating::NOT_FOLLOWED));
    }

    // --- Finding 5: stale inherited `out: overshoot` routes to `transients`, NOT `gate and channel` ---
    {
        use exceptions_rust_proto::ledare::EffectiveTransientFigure;
        use voltages_report_rust_proto::ledare::TimePast;

        let eff_tf = EffectiveInputs {
            transient_figures: vec![EffectiveTransientFigure {
                device_class: "core".into(),
                peak: 3.8,
                duty: 0.01,
                ..Default::default()
            }],
            ..Default::default()
        };
        let mut on = inputs("gf180mcuD");
        on.self_inputs = Some(eff_tf.clone());
        on.listed.transient_figures.set(
            "core",
            listing::TransientFigure {
                peak: 3.8,
                duty: 0.01,
                why: "brief switching spike".into(),
            },
        );
        on.reports.signoff = Some(SignoffReport {
            cell: "parent".into(),
            pdk: "gf180mcuD".into(),
            tested_children: vec![TestedChild {
                instance: "X1".into(),
                field: "c".into(),
                target: "//blocks/child:child".into(),
                ..Default::default()
            }],
            ..Default::default()
        });
        let make_tr = |item: &str,
                       inst: &str,
                       local_item: &str,
                       volts: f64,
                       past_frac: f64,
                       node: &str,
                       local_node: &str| VoltageFinding {
            item: item.into(),
            device: if inst.is_empty() {
                "MN".into()
            } else {
                format!("{inst}/MN")
            },
            kind: "nmos".into(),
            device_class: "core".into(),
            quantity: "V_GS".into(),
            volts,
            limit_v: 3.63,
            ratio: volts / 3.63,
            beyond_v: volts - 0.001,
            over: true,
            past: MessageField::some(TimePast {
                fraction: past_frac,
                seconds: past_frac * 1e-7,
                ..Default::default()
            }),
            state: "cycling".into(),
            condition: "tt, 125 C".into(),
            sources: vec!["GF180MCU manual".into()],
            causes: vec![VoltageCause {
                node: node.into(),
                local_causes: if local_node.is_empty() {
                    Vec::new()
                } else {
                    vec![LocalVoltageCause {
                        node: local_node.into(),
                        ..Default::default()
                    }]
                },
                ..Default::default()
            }],
            instance: inst.into(),
            field: if inst.is_empty() {
                String::new()
            } else {
                "c".into()
            },
            child: if inst.is_empty() {
                String::new()
            } else {
                "//blocks/child:child".into()
            },
            local_device: if inst.is_empty() {
                String::new()
            } else {
                "MN".into()
            },
            local_item: local_item.into(),
            ..Default::default()
        };
        on.reports.voltages = Some(VoltagesReport {
            cell: "parent".into(),
            pdk: "gf180mcuD".into(),
            device_count: 1,
            declared: vec!["the activity cycling".into()],
            no_operating_point: "activity only".into(),
            source: "GF180MCU manual".into(),
            conditions: "tt, 125 C".into(),
            activities: vec!["cycling".into()],
            transients: vec![make_tr(
                "X1/MN: V_GS",
                "X1",
                "MN: V_GS",
                3.9,
                0.02,
                "out",
                "mid",
            )],
            ..Default::default()
        });
        on.child_baselines = vec![crate::inputs::ChildBaselineInputs {
            field: "c".into(),
            target: "//blocks/child:child".into(),
            inputs: eff_tf,
            voltages: Some(VoltagesReport {
                cell: "child".into(),
                pdk: "gf180mcuD".into(),
                device_count: 1,
                declared: vec!["the activity cycling".into()],
                no_operating_point: "activity only".into(),
                source: "GF180MCU manual".into(),
                conditions: "tt, 125 C".into(),
                activities: vec!["cycling".into()],
                transients: vec![make_tr("MN: V_GS", "", "", 4.0, 0.03, "mid", "")],
                ..Default::default()
            }),
            ..Default::default()
        }];
        // Parent still has a stale listing `"out: overshoot"` covering only the inherited
        // transient finding.
        let mut volt_e = Dict::new();
        volt_e.set(
            "out: overshoot",
            Entry {
                why: "stale parent listing of inherited transient".into(),
                at_most: Some(1.2),
            },
        );
        on.listed.listed_entries.set("voltages", volt_e);

        let found = slots(&block(true, false), &on).expect("stale transient node slots");
        check_table(&found);
        let transients = found
            .iter()
            .filter_map(Slot::listed)
            .find(|l| l.key == "voltages" && l.part == "transients")
            .expect("transients row");
        assert!(
            transients
                .sentences
                .iter()
                .any(|s| matches!(s.of, Some(Says::Failure(_)))
                    && s.words.contains("out: overshoot")),
            "expected stale out: overshoot failure on transients row: {}",
            transients.result
        );
        assert!(
            transients
                .sentences
                .iter()
                .any(|s| matches!(s.of, Some(Says::Inherited(_)))),
            "expected Says::Inherited alongside Failure on transients row: {}",
            transients.result
        );
        // Gate and channel row must NOT receive the stale transient listing!
        let gate_row = found
            .iter()
            .filter_map(Slot::listed)
            .find(|l| l.key == "voltages" && l.part == "gate and channel");
        if let Some(row) = gate_row {
            assert!(
                !row.sentences
                    .iter()
                    .any(|s| matches!(s.of, Some(Says::Failure(_)))),
                "gate and channel row must not fail for inherited transient node: {}",
                row.result
            );
        }

        // Round-2: add a residual over-limit DC `V_GS` finding on the SAME item
        // (`X1/MN: V_GS`, 3.7 V, caused by `dc_node`) alongside the higher
        // inherited transient `V_GS` (3.9 V, caused by `out`).
        let dc_finding = VoltageFinding {
            item: "X1/MN: V_GS".into(),
            device: "X1/MN".into(),
            kind: "nmos".into(),
            device_class: "core".into(),
            quantity: "V_GS".into(),
            volts: 3.7,
            limit_v: 3.63,
            ratio: 3.7 / 3.63,
            beyond_v: 3.699,
            over: true,
            state: "dc".into(),
            condition: "tt, 125 C".into(),
            sources: vec!["GF180MCU manual".into()],
            causes: vec![VoltageCause {
                node: "dc_node".into(),
                ..Default::default()
            }],
            instance: "X1".into(),
            field: "c".into(),
            child: "//blocks/child:child".into(),
            local_device: "MN".into(),
            local_item: "MN: V_GS".into(),
            ..Default::default()
        };
        let parent_v = on.reports.voltages.as_mut().expect("parent voltages");
        parent_v.declared.push("the DC state dc".into());
        parent_v.no_operating_point.clear();
        parent_v.states = vec!["dc".into()];
        parent_v.terminals = vec![dc_finding];

        // Case 1: live `"dc_node: overshoot"` accepts DC `Gate and channel`;
        // stale `"out: overshoot"` fails ONLY `Transients` (never `Gate and channel`).
        let mut both_e = Dict::new();
        both_e.set(
            "dc_node: overshoot",
            Entry {
                why: "live DC acceptance".into(),
                at_most: Some(1.1),
            },
        );
        both_e.set(
            "out: overshoot",
            Entry {
                why: "stale parent listing of inherited transient".into(),
                at_most: Some(1.2),
            },
        );
        on.listed.listed_entries.set("voltages", both_e);
        let found_both = slots(&block(true, false), &on).expect("dc + inherited transient slots");
        check_table(&found_both);
        let gate_both = found_both
            .iter()
            .filter_map(Slot::listed)
            .find(|l| l.key == "voltages" && l.part == "gate and channel")
            .expect("gate and channel row");
        assert!(
            !gate_both
                .sentences
                .iter()
                .any(|s| matches!(s.of, Some(Says::Failure(_)))),
            "gate and channel must be accepted by dc_node: overshoot with no failure: {}",
            gate_both.result
        );
        assert!(
            gate_both
                .items
                .iter()
                .any(|i| i.accepted_as == "dc_node: overshoot"),
            "expected dc_node: overshoot acceptance on gate and channel: {:?}",
            gate_both.items
        );
        let tr_both = found_both
            .iter()
            .filter_map(Slot::listed)
            .find(|l| l.key == "voltages" && l.part == "transients")
            .expect("transients row");
        assert!(
            tr_both
                .sentences
                .iter()
                .any(|s| matches!(s.of, Some(Says::Failure(_)))
                    && s.words.contains("out: overshoot")),
            "expected stale out: overshoot failure on transients row: {}",
            tr_both.result
        );
        assert!(
            tr_both
                .sentences
                .iter()
                .any(|s| matches!(s.of, Some(Says::Inherited(_)))),
            "expected Says::Inherited on transients row: {}",
            tr_both.result
        );

        // Case 2: omitting `"dc_node: overshoot"` leaves DC unaccepted on `Gate and channel`
        // (without spilling `"out: overshoot"` there), while `Transients` fails ONLY for
        // stale `"out: overshoot"` (without spilling DC's unaccepted `"X1/MN: V_GS"` failure).
        let mut only_stale = Dict::new();
        only_stale.set(
            "out: overshoot",
            Entry {
                why: "stale parent listing of inherited transient".into(),
                at_most: Some(1.2),
            },
        );
        on.listed.listed_entries.set("voltages", only_stale);
        let found_split = slots(&block(true, false), &on).expect("split failure slots");
        check_table(&found_split);
        let gate_split = found_split
            .iter()
            .filter_map(Slot::listed)
            .find(|l| l.key == "voltages" && l.part == "gate and channel")
            .expect("gate and channel row");
        assert!(
            gate_split
                .sentences
                .iter()
                .any(|s| matches!(s.of, Some(Says::Failure(_))) && s.words.contains("X1/MN: V_GS")),
            "expected unaccepted DC failure on gate and channel: {}",
            gate_split.result
        );
        assert!(
            !gate_split.result.contains("out: overshoot"),
            "gate and channel must not mention stale transient node out: overshoot: {}",
            gate_split.result
        );
        let tr_split = found_split
            .iter()
            .filter_map(Slot::listed)
            .find(|l| l.key == "voltages" && l.part == "transients")
            .expect("transients row");
        assert!(
            tr_split
                .sentences
                .iter()
                .any(|s| matches!(s.of, Some(Says::Failure(_)))
                    && s.words.contains("out: overshoot")),
            "expected stale out: overshoot failure on transients: {}",
            tr_split.result
        );
        assert!(
            !tr_split
                .sentences
                .iter()
                .any(|s| matches!(s.of, Some(Says::Failure(_))) && s.words.contains("X1/MN: V_GS")),
            "transients row must not receive DC's unaccepted X1/MN: V_GS failure: {}",
            tr_split.result
        );

        // Round-3: passing DC `X1/MN: V_GS` (3.629 V < 3.63 V, `over == false`)
        // with a larger cause excursion on `dc_node` alongside an inherited
        // over-limit transient (3.635 V failing duty, cause `out`): `coverage(&held)`
        // selects `dc_node` to cover the inherited transient, so stale
        // `"dc_node: overshoot"` MUST route to `Transients` (not `Gate and channel`).
        let mut on_pass_dc = on.clone();
        let pv = on_pass_dc
            .reports
            .voltages
            .as_mut()
            .expect("parent voltages");
        pv.supply_v = 3.3;
        pv.terminals = vec![VoltageFinding {
            item: "X1/MN: V_GS".into(),
            device: "X1/MN".into(),
            kind: "nmos".into(),
            device_class: "core".into(),
            quantity: "V_GS".into(),
            volts: 3.629,
            limit_v: 3.63,
            ratio: 3.629 / 3.63,
            beyond_v: 3.628,
            over: false,
            state: "dc".into(),
            condition: "tt, 125 C".into(),
            sources: vec!["GF180MCU manual".into()],
            causes: vec![VoltageCause {
                node: "dc_node".into(),
                volts: 3.629,
                beyond_v: 0.9,
                ..Default::default()
            }],
            instance: "X1".into(),
            field: "c".into(),
            child: "//blocks/child:child".into(),
            local_device: "MN".into(),
            local_item: "MN: V_GS".into(),
            ..Default::default()
        }];
        let mut tr_duty = make_tr("X1/MN: V_GS", "X1", "MN: V_GS", 3.635, 0.02, "out", "mid");
        tr_duty.time_s = Some(5e-9);
        tr_duty.causes[0].volts = 3.635;
        tr_duty.causes[0].beyond_v = 0.2;
        pv.transients = vec![tr_duty];
        let mut child_tr = make_tr("MN: V_GS", "", "", 3.65, 0.03, "mid", "");
        child_tr.time_s = Some(5e-9);
        child_tr.causes[0].volts = 3.65;
        child_tr.causes[0].beyond_v = 0.2;
        on_pass_dc.child_baselines[0]
            .voltages
            .as_mut()
            .expect("child voltages")
            .transients = vec![child_tr];
        let mut stale_dc_node = Dict::new();
        stale_dc_node.set(
            "dc_node: overshoot",
            Entry {
                why: "stale listing whose node came from passing DC on same item".into(),
                at_most: Some(1.2),
            },
        );
        on_pass_dc
            .listed
            .listed_entries
            .set("voltages", stale_dc_node);

        let found_pass_dc =
            slots(&block(true, false), &on_pass_dc).expect("passing DC + inherited transient");
        check_table(&found_pass_dc);
        let tr_pass_dc = found_pass_dc
            .iter()
            .filter_map(Slot::listed)
            .find(|l| l.key == "voltages" && l.part == "transients")
            .expect("transients row");
        assert!(
            tr_pass_dc
                .sentences
                .iter()
                .any(|s| matches!(s.of, Some(Says::Failure(_)))
                    && s.words.contains("dc_node: overshoot")
                    && s.words.contains("//blocks/child:child")),
            "expected stale dc_node: overshoot failure on transients row: {}",
            tr_pass_dc.result
        );
        assert!(
            tr_pass_dc
                .sentences
                .iter()
                .any(|s| matches!(s.of, Some(Says::Inherited(_)))),
            "expected Says::Inherited on transients row: {}",
            tr_pass_dc.result
        );
        let gate_pass_dc = found_pass_dc
            .iter()
            .filter_map(Slot::listed)
            .find(|l| l.key == "voltages" && l.part == "gate and channel")
            .expect("gate and channel row");
        assert_eq!(gate_pass_dc.rating.as_known(), Some(Rating::OK));
        assert!(
            !gate_pass_dc
                .sentences
                .iter()
                .any(|s| matches!(s.of, Some(Says::Failure(_)))),
            "passing gate and channel row must not receive stale dc_node: overshoot: {}",
            gate_pass_dc.result
        );
    }
}

/// Round-2 review regression: `pool_shared::rating_matches` only allows
/// cross-basis ratings (`Basis::RULE + Rating::NOT_FOLLOWED` or
/// `Basis::GUIDELINE + Rating::NOT_OK`) when `finish_listed_slot` can actually
/// justify them via `PdkList.item_basis` on an `over` item. Mutating a
/// report-error, `Failure`, or `STALE_FORWARD_BIAS` line across bases without
/// justification is rejected by `gate::consistent`.
#[test]
fn pool_rating_gate_rejects_unjustified_cross_basis_mutations() {
    use buffa::MessageField;
    use electromigration_report_rust_proto::ledare::ElectromigrationReport;
    use hot_carriers_report_rust_proto::ledare::{
        HotCarrierDevice, HotCarrierFinding, HotCarriersReport,
    };
    use listing::{Dict, Entry};
    use poly_currents_report_rust_proto::ledare::PolyCurrentsReport;
    use signoff_table_rust_proto::ledare::signoff::table::SignoffTable;
    use voltages_report_rust_proto::ledare::{
        ForwardBiasStatement, VoltageFinding, VoltagesReport,
    };

    let build_table = |found: &[Slot]| {
        let processes = vec![crate::table::process_table("gf180mcuD", found)];
        SignoffTable {
            target: "//blocks/toy:toy_signoff_table".into(),
            block: "//blocks/toy:toy".into(),
            introduction: crate::render::introduction(&processes),
            processes,
            ..Default::default()
        }
    };
    let assert_mutation_rejected =
        |found: &[Slot], key: &str, part: Option<&str>, mutated_rating: Rating, label: &str| {
            let clean = build_table(found);
            assert_eq!(
                crate::gate::consistent(&clean),
                Vec::<String>::new(),
                "{label}: clean table must pass gate"
            );
            let mut mutated_slots = found.to_vec();
            let mut touched = false;
            for slot in &mut mutated_slots {
                if let Composed::Listed(line) = &mut slot.composed
                    && line.key == key
                    && part.is_none_or(|p| line.part == p)
                {
                    line.rating = mutated_rating.into();
                    touched = true;
                }
            }
            assert!(touched, "{label}: did not find target slot {key}/{part:?}");
            let bad = build_table(&mutated_slots);
            let problems = crate::gate::consistent(&bad);
            assert!(
                !problems.is_empty(),
                "{label}: gate must reject mutating {key} ({part:?}) to {mutated_rating:?}"
            );
        };

    // 1. Rule `hot_carriers`, `electromigration`, `poly_currents`, and `voltages`
    //    report errors (no `over` items, `Says::Failure`): mutating `NOT_OK` ->
    //    `NOT_FOLLOWED` must be rejected!
    {
        let mut on = inputs("gf180mcuD");
        for key in [
            "hot_carriers",
            "electromigration",
            "poly_currents",
            "voltages",
        ] {
            on.list
                .checks
                .iter_mut()
                .find(|e| e.key == key)
                .expect("entry")
                .basis = CheckBasis::CHECK_BASIS_RULE.into();
        }
        on.reports.hot_carriers = Some(HotCarriersReport {
            cell: "toy".into(),
            pdk: "gf180mcuD".into(),
            source: "GF180MCU design manual".into(),
            error: "synthetic hot-carriers report error".into(),
            ..Default::default()
        });
        on.reports.electromigration = Some(ElectromigrationReport {
            cell: "toy".into(),
            pdk: "gf180mcuD".into(),
            error: "synthetic EM report error".into(),
            ..Default::default()
        });
        on.reports.poly_currents = Some(PolyCurrentsReport {
            cell: "toy".into(),
            pdk: "gf180mcuD".into(),
            source: "GF180MCU manual".into(),
            poly_shapes: 1,
            error: "synthetic poly report error".into(),
            ..Default::default()
        });
        on.reports.voltages = Some(VoltagesReport {
            cell: "toy".into(),
            pdk: "gf180mcuD".into(),
            device_count: 1,
            source: "GF180MCU limits".into(),
            error: "synthetic voltage report error".into(),
            ..Default::default()
        });
        let found = slots(&block(true, false), &on).expect("report-error slots");
        assert_mutation_rejected(
            &found,
            "hot_carriers",
            None,
            Rating::NOT_FOLLOWED,
            "rule hot_carriers report error",
        );
        assert_mutation_rejected(
            &found,
            "electromigration",
            None,
            Rating::NOT_FOLLOWED,
            "rule electromigration report error",
        );
        assert_mutation_rejected(
            &found,
            "poly_currents",
            None,
            Rating::NOT_FOLLOWED,
            "rule poly_currents report error",
        );
        assert_mutation_rejected(
            &found,
            "voltages",
            Some("supply"),
            Rating::NOT_FOLLOWED,
            "rule voltages report error",
        );
    }

    // 2. Guideline `hot_carriers` report error (no `over` items, `Says::Failure`):
    //    mutating `NOT_FOLLOWED` -> `NOT_OK` must be rejected!
    {
        let mut on = inputs("gf180mcuD");
        on.list
            .checks
            .iter_mut()
            .find(|e| e.key == "hot_carriers")
            .expect("hot_carriers")
            .basis = CheckBasis::CHECK_BASIS_GUIDELINE.into();
        on.reports.hot_carriers = Some(HotCarriersReport {
            cell: "toy".into(),
            pdk: "gf180mcuD".into(),
            source: "GF180MCU design manual".into(),
            error: "synthetic guideline report error".into(),
            ..Default::default()
        });
        let found = slots(&block(true, false), &on).expect("guideline error slots");
        assert_mutation_rejected(
            &found,
            "hot_carriers",
            None,
            Rating::NOT_OK,
            "guideline hot_carriers report error",
        );
    }

    // 3. Rule `hot_carriers` with an unaccepted over item (`Says::Failure` + `over` item):
    //    mutating `NOT_OK` -> `NOT_FOLLOWED` must be rejected because `Failure` is present!
    {
        let mut on = inputs("gf180mcuD");
        on.list
            .checks
            .iter_mut()
            .find(|e| e.key == "hot_carriers")
            .expect("hot_carriers")
            .basis = CheckBasis::CHECK_BASIS_RULE.into();
        on.reports.hot_carriers = Some(HotCarriersReport {
            cell: "toy".into(),
            pdk: "gf180mcuD".into(),
            declared: vec!["the DC state dc".into()],
            source: "GF180MCU design manual".into(),
            guideline: true,
            mosfets: 1,
            fraction: 0.5,
            na_per_square: 100.0,
            states: vec!["dc".into()],
            conditions: "tt, 125 C".into(),
            devices: vec![HotCarrierDevice {
                device: "MN".into(),
                device_class: "core".into(),
                kind: "nmos".into(),
                drain: MessageField::some(HotCarrierFinding {
                    item: "MN: V_DS".into(),
                    value: 3.65,
                    limit: 1.815,
                    ratio: 3.65 / 1.815,
                    beyond_v: 3.65 - 1.815,
                    over: true,
                    state: "dc".into(),
                    condition: "tt, 125 C".into(),
                    ..Default::default()
                }),
                ..Default::default()
            }],
            ..Default::default()
        });
        let found = slots(&block(true, false), &on).expect("failing rule hc slots");
        assert_mutation_rejected(
            &found,
            "hot_carriers",
            None,
            Rating::NOT_FOLLOWED,
            "rule hot_carriers failing over item",
        );
    }

    // 4. `voltages` `STALE_FORWARD_BIAS` (accepted in `known_violations`, so no `Failure`):
    //    - Rule basis (alone OR alongside an accepted over item): mutating `NOT_OK` -> `NOT_FOLLOWED` rejected!
    //    - Guideline basis (alone, no `over` item): mutating `NOT_FOLLOWED` -> `NOT_OK` rejected!
    for (basis, with_over, mutated, label) in [
        (
            CheckBasis::CHECK_BASIS_RULE,
            false,
            Rating::NOT_FOLLOWED,
            "rule voltages stale forward bias alone",
        ),
        (
            CheckBasis::CHECK_BASIS_RULE,
            true,
            Rating::NOT_FOLLOWED,
            "rule voltages stale forward bias with over item",
        ),
        (
            CheckBasis::CHECK_BASIS_GUIDELINE,
            false,
            Rating::NOT_OK,
            "guideline voltages stale forward bias alone",
        ),
    ] {
        let mut on = inputs("gf180mcuD");
        on.list
            .checks
            .iter_mut()
            .find(|e| e.key == "voltages")
            .expect("voltages")
            .basis = basis.into();
        let terminals = if with_over {
            vec![VoltageFinding {
                item: "M1: forward V_DB".into(),
                device: "M1".into(),
                kind: "nmos".into(),
                device_class: "core".into(),
                quantity: "forward V_DB".into(),
                volts: 0.7,
                limit_v: 0.5,
                ratio: 1.4,
                beyond_v: 0.699,
                over: true,
                state: "dc".into(),
                condition: "tt, 125 C".into(),
                sources: vec!["GF180MCU limits".into()],
                ..Default::default()
            }]
        } else {
            Vec::new()
        };
        on.reports.voltages = Some(VoltagesReport {
            cell: "toy".into(),
            pdk: "gf180mcuD".into(),
            device_count: 1,
            declared: vec!["the DC state dc".into()],
            no_activity: "DC only".into(),
            source: "GF180MCU limits".into(),
            conditions: "tt, 125 C".into(),
            states: vec!["dc".into()],
            terminals,
            stale_forward_bias: vec![ForwardBiasStatement {
                item: "M2: forward V_DB".into(),
                why: "bench lacks corner".into(),
                ..Default::default()
            }],
            ..Default::default()
        });
        let mut ve = Dict::new();
        ve.set(
            "M2: forward V_DB",
            Entry {
                why: "bench lacks worst forward-bias corner".into(),
                at_most: None,
            },
        );
        if with_over {
            ve.set(
                "M1: forward V_DB",
                Entry {
                    why: "accepted junction overshoot".into(),
                    at_most: Some(1.5),
                },
            );
        }
        on.listed.listed_entries.set("voltages", ve);
        let found = slots(&block(true, false), &on).expect("stale forward bias slots");
        assert_mutation_rejected(&found, "voltages", Some("junctions"), mutated, label);
    }
}

/// Sign-off table failure lines for matching guidelines (`same_well` on
/// gf180mcuD) and pool guideline checks (`preferred_resistor_currents` on
/// sky130A, `narrow_poly` on gf180mcuD) name `guideline_declines` and omit
/// pasteable decline entries.
#[test]
fn table_pool_and_matching_failures_name_pdk_list_section_without_paste() {
    // 1. gf180mcuD: matching `same_well` guideline + `narrow_poly`.
    let mut gf = inputs("gf180mcuD");
    let matching = gf.reports.matching.as_mut().expect("matching report");
    matching.pdk = "gf180mcuD".into();
    matching
        .groups
        .push(matching_report_rust_proto::ledare::MatchingGroup {
            name: "M1+M2".into(),
            members: vec!["M1".into(), "M2".into()],
            level: "precise".into(),
            rules: vec![matching_report_rust_proto::ledare::MatchingRule {
                rule: "same_well".into(),
                value: 1.0,
                limit: 0.0,
                passed: false,
                detail: "in 2 wells".into(),
                ..Default::default()
            }],
            ..Default::default()
        });
    gf.reports.narrow_poly = Some(
        poly_currents_report_rust_proto::ledare::PolyCurrentsReport {
            cell: "toy".into(),
            pdk: "gf180mcuD".into(),
            source: "GF180MCU design manual".into(),
            guideline: true,
            declared: vec!["the DC state typical".into()],
            states: vec!["typical".into()],
            conditions: "tt".into(),
            poly_shapes: 1,
            least_um: 0.18,
            drop_limit_mv: 1.0,
            nets: vec![poly_currents_report_rust_proto::ledare::PolyNet {
                item: "gate_bias".into(),
                limit: 0.36,
                ratio: 2.0,
                over: true,
                runs: vec![poly_currents_report_rust_proto::ledare::PolyRun {
                    narrowest_um: 0.18,
                    width_um: 0.18,
                    ma: 0.1,
                    ma_per_um: 0.5,
                    drop_mv: 2.0,
                    ratio: 2.0,
                    critical: true,
                    over: true,
                    state: "typical".into(),
                    condition: "tt".into(),
                    ..Default::default()
                }],
                ..Default::default()
            }],
            ..Default::default()
        },
    );
    let gf_slots = slots(&block(true, false), &gf).expect("gf slots");
    let guidance = gf_slots
        .iter()
        .find_map(|s| match &s.composed {
            Composed::Listed(line) if s.key == "matching_guidance" => Some(line),
            _ => None,
        })
        .expect("matching_guidance line");
    assert!(
        guidance.result.contains(
            "same_well falls short, which guideline_declines doesn't list for matching on \
             gf180mcuD"
        ),
        "{}",
        guidance.result
    );
    assert!(
        !guidance.result.contains("guideline_decline {"),
        "{}",
        guidance.result
    );
    let narrow = gf_slots
        .iter()
        .find_map(|s| match &s.composed {
            Composed::Listed(line) if s.key == "narrow_poly" => Some(line),
            _ => None,
        })
        .expect("narrow_poly line");
    assert!(
        narrow
            .result
            .contains("which guideline_declines doesn't list on gf180mcuD"),
        "{}",
        narrow.result
    );
    assert!(
        !narrow.result.contains("guideline_decline {"),
        "{}",
        narrow.result
    );

    // 2. sky130A: `preferred_resistor_currents` guideline.
    let mut sky = inputs("sky130A");
    sky.reports.preferred_resistor_currents = Some(
        resistor_currents_report_rust_proto::ledare::ResistorCurrentsReport {
            cell: "toy".into(),
            pdk: "sky130A".into(),
            source: "SkyWater device details".into(),
            guideline: true,
            declared: vec!["the DC state typical".into()],
            states: vec!["typical".into()],
            conditions: "tt".into(),
            resistor_count: 1,
            resistors: vec![
                resistor_currents_report_rust_proto::ledare::ResistorCurrentFinding {
                    item: "R1".into(),
                    width_um: 0.7,
                    ma: 0.406,
                    ma_per_um: 0.58,
                    limit_ma_per_um: 0.5,
                    ratio: 1.16,
                    over: true,
                    state: "typical".into(),
                    condition: "tt".into(),
                    ..Default::default()
                },
            ],
            ..Default::default()
        },
    );
    let sky_slots = slots(&block(true, false), &sky).expect("sky slots");
    let pref = sky_slots
        .iter()
        .find_map(|s| match &s.composed {
            Composed::Listed(line) if s.key == "preferred_resistor_currents" => Some(line),
            _ => None,
        })
        .expect("preferred_resistor_currents line");
    assert!(
        pref.result
            .contains("R1 is over its figure, which guideline_declines doesn't list on sky130A"),
        "{}",
        pref.result
    );
    assert!(
        !pref.result.contains("guideline_decline {"),
        "{}",
        pref.result
    );
}
