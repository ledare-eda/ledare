//! The table's lines in table.py's order, and the lines that MR 2 ports:
//! Layout, LVS, Spec without a spec and a hazard that the descriptor
//! doesn't answer; their order read on each PDK's real catalogue, the
//! answers of the table's set; and what `Slot::line` does to a family's
//! line, as table.py's `lines` does.

use std::path::PathBuf;

use buffa::Message;
use lvs_report_rust_proto::ledare::LvsReport;
use signoff_rust_proto::ledare::Signoff;
use spec_report_rust_proto::ledare::{SpecReport, spec_report::Netlist};

use super::*;
use crate::inputs::ProcessInputs;

/// A PDK's answers of the table's set, its catalogue's bytes and the
/// catalogue.
fn answers(variable: &str) -> (Vec<u8>, Signoff) {
    let rlocation = std::env::var(variable).expect("set");
    let path: PathBuf = runfiles::Runfiles::create()
        .expect("the test's runfiles")
        .rlocation(&rlocation)
        .expect("in the runfiles");
    let filled = signoff_answers_rust_proto::ledare::SignoffAnswers::decode_from_slice(
        &std::fs::read(path).expect("read"),
    )
    .expect("decoded");
    let catalogue = filled.answers.as_option().cloned().expect("a catalogue");
    (catalogue.encode_to_vec(), catalogue)
}

/// A process's inputs on `variable`'s PDK, its every report there.
fn inputs(variable: &str) -> ProcessInputs {
    let (answers_bytes, answers) = answers(variable);
    let mut found = ProcessInputs {
        pdk: "pdk".to_string(),
        answers,
        answers_bytes,
        ..Default::default()
    };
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
    reports.circuit = Some(Default::default());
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

/// The words of each slot: the ported line's check, or an unported one's
/// first check, or its "What checked it"'s start.
fn named(slots: &[Slot]) -> Vec<String> {
    slots
        .iter()
        .map(
            |slot| match (&slot.composed, slot.checks.first(), &slot.by_prefix) {
                (Composed::Listed(line), _, _) => format!("{} (ported)", line.check),
                (_, Some(check), _) => check.clone(),
                (_, None, Some(by)) => by.clone(),
                (_, None, None) => String::new(),
            },
        )
        .collect()
}

/// A block with a layout and a spec: DRC, LVS, matching's two, symmetry,
/// the drops, the gaps held equal, the hazards in the catalogue's order,
/// the voltages' five rows in their place, the spec, the guideline deck's
/// outputs, G13's and the rows' lines where the descriptor states their
/// figures, and the spec-held guidelines; the ported ones' families below.
#[test]
fn a_blocks_lines_in_order() {
    let mut on = inputs("SKY130A_ANSWERS");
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
            "DRC (ported)",
            "LVS (ported)",
            "Matching (ported)",
            "Matched pair size (ported)",
            "Symmetry (ported)",
            "Drops (ported)",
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
    let spec = at("Spec (ported)");
    assert!(at("Tap distance (ported)") < spec && at("Electromigration (ported)") < spec);
    assert_eq!(
        names[at("Spec (ported)")..],
        [
            "Spec (ported)",
            "Relaxed metal line width (ported)",
            "Relaxed step gate end (ported)"
        ]
    );
    let well_bias = &found[at("Well bias (ported)")];
    assert_eq!(
        (well_bias.family, well_bias.basis),
        (Family::SIGNOFF, Basis::GUIDELINE)
    );
    assert_eq!(
        found[at("Electromigration (ported)")].family,
        Family::ELECTROMIGRATION
    );
    assert_eq!(found[at("Antenna (ported)")].family, Family::DECK);
    // Every slot ported: LVS, MR 4's DRC, deck, gaps, G13's and the rows'
    // lines, MR 5's sign-off report's hazards and those that the PDK
    // answers unchecked but the pool checks', a guideline's through
    // `as_guideline`, MR 6's matching lines, MR 7's symmetry and drops, MR
    // 8's spec, MR 11's voltage rows, Unlisted of an empty report, MR 12's
    // checks of the pool and MR 13's electromigration and poly lines.
    assert!(found.iter().all(|s| s.ported()));
    assert!(found.iter().all(|s| {
        [
            Family::LVS,
            Family::MATCHING,
            Family::DRC,
            Family::DECK,
            Family::GAPS_ALIKE,
            Family::G13,
            Family::ROWS,
            Family::SIGNOFF,
            Family::UNANSWERED,
            Family::SPEC,
            Family::SYMMETRY,
            Family::DROPS,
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

/// gf180mcuD's spec-held guidelines follow its rows' lines, each by its
/// title, keyed by what holds it, of a block with a resistor and a supply.
#[test]
fn the_spec_held_guidelines_last() {
    use circuit_rust_proto::ledare::__buffa::oneof::{device::Kind, module::Body};
    use circuit_rust_proto::ledare::{Device, Module, Netlist, Package, PdkResistor, Port, port};
    let mut on = inputs("GF180MCUD_ANSWERS");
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
    assert_eq!(held.len(), on.answers.spec_held_guidelines.len());
    assert!(held.iter().any(|s| s.key == "RESISTOR_SIZE"));
    assert_eq!(found.last().map(|s| s.family), Some(Family::SPEC_HELD));
}

/// A block without a layout: the Layout line, the hazards that the PDK
/// answers unchecked, which table.py lists only where their tests fail,
/// Unlisted here, and the Spec line of a block without a spec, all ported.
#[test]
fn a_block_without_a_layout_or_a_spec() {
    let on = inputs("SKY130A_ANSWERS");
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
    let mut on = inputs("SKY130A_ANSWERS");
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
    let mut on = inputs("SKY130A_ANSWERS");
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
    line.resting = "V_GB against Ledare's rough estimate".into();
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
    assert!(unlisted.ported() && unlisted.listed().is_none());
    assert_eq!(unlisted.checks, ["Spec"]);
}

/// A hazard whose answer is a guideline's is in the Guidelines part, its
/// purposes after its "What checked it", whichever family made its line:
/// here the line of a hazard that the descriptor doesn't answer, as the
/// review ran table.py on well bias, a guideline of no answer, of a block
/// without a layout: "For reliability", Unsupported, in Guidelines.
#[test]
fn an_unanswered_guidelines_line() {
    let answers = Signoff {
        well_bias: buffa::MessageField::some(signoff_rust_proto::ledare::WellBias {
            guideline: true,
            ..Default::default()
        }),
        ..Default::default()
    };
    let on = ProcessInputs {
        answers_bytes: answers.encode_to_vec(),
        answers,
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
        "preferred_resistor_currents",
        &Signoff::default(),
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
    let coverage = Signoff {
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
    let mut unsaid = no_spec_line();
    unsaid.by = String::new();
    let covered = as_guideline("contact_coverage", &coverage, unsaid.clone()).expect("a guideline");
    assert_eq!(
        covered.by,
        "For electrical performance (the drc package's reading)"
    );
    assert!(covered.checked_by.purposes[0].package_reading);
    let none = as_guideline("contact_coverage", &Signoff::default(), unsaid).expect("a guideline");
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
    let mut on = inputs("SKY130A_ANSWERS");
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
