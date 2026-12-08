// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The well bias's check on circuits that the schematic API builds on
//! gf180mcuD (well_bias_fixtures.py), by its catalogue's rules, LU.9 and
//! LU.10: bodies on the supply and the ground, a source-tied PMOS, bodies on
//! ports of other roles, a resistor's and a diode's bodies, a placed block's
//! bodies, an answer that isn't the rules', and SPICE text; on the cells of
//! second rings, read as the sign-off program reads them
//! (`signoff_cells::Cells`), a block's own, a flattened subcell's and a
//! child's; and the program's reports of the inverter of the sign-off tests'
//! diagram and of circuits alone, as the Python's report tests read them.
//! The reports' part that the check writes is the golden test's
//! (testdata/well_bias_reports_golden.txtpb).

use std::collections::BTreeMap;

use pdk_rust_proto::ledare::Unchecked;
use report_rust_proto::ledare::{
    FindingPart, SignoffFinding, SignoffReport, WellBiasPart, finding_part,
};
use signoff_fixtures::{cells, circuit, circuit_report, pdk, report, signoff};
use signoff_rust_proto::ledare::{WellBias, well_bias as answer};
use well_bias::{Error, Junctions, findings};

const PACKAGE: &str = "ledare/signoff/well_bias";
const HAZARD: &str = "well_bias";

/// gf180mcuD's rules, LU.9 and LU.10, from its sign-off file.
fn rules() -> WellBias {
    signoff(PACKAGE, "gf180mcuD")
        .well_bias
        .as_option()
        .cloned()
        .expect("LU.9 and LU.10")
}

/// Each diode class's junction, by its cell, of gf180mcuD's descriptor, as
/// the program reads them.
fn junctions() -> Junctions {
    pdk(PACKAGE, "gf180mcuD")
        .diode_classes
        .iter()
        .map(|c| (c.cell.clone(), c.junction.to_i32()))
        .collect()
}

fn found_by(
    fixture: &str,
    hazard: &WellBias,
    diodes: &Junctions,
) -> Result<Vec<SignoffFinding>, Error> {
    findings(
        &circuit(PACKAGE, &format!("{fixture}_gf180mcuD")),
        hazard,
        diodes,
    )
}

/// Each finding of `fixture`'s circuit, its item's context.
fn found(fixture: &str, hazard: &WellBias) -> BTreeMap<String, String> {
    found_by(fixture, hazard, &junctions())
        .unwrap_or_else(|e| panic!("{fixture}: {e:?}"))
        .into_iter()
        .map(|f| (f.item, f.context))
        .collect()
}

fn items(found: &BTreeMap<String, String>) -> Vec<&str> {
    found.keys().map(String::as_str).collect()
}

fn words(pairs: &[(&str, &str)]) -> BTreeMap<String, String> {
    pairs
        .iter()
        .map(|(k, v)| (k.to_string(), v.to_string()))
        .collect()
}

#[test]
fn bodies_on_the_supply_and_ground_find_nothing() {
    assert_eq!(found("inverter", &rules()), BTreeMap::new());
}

/// A PMOS in a well of its own, on its source, as the folded cascode's
/// input pair is: a finding of a rule, by the device, with the descriptor's
/// source, no figure and no point, of the device and its body's net.
#[test]
fn a_source_tied_pmos_falls_short_of_the_rule() {
    let rules = rules();
    let found = found_by("tied", &rules, &junctions()).expect("the findings");
    assert_eq!(found.len(), 1);
    let finding = &found[0];
    assert_eq!(
        (
            finding.hazard.as_str(),
            finding.item.as_str(),
            finding.value,
            finding.limit
        ),
        (HAZARD, "MP", 0.0, 0.0)
    );
    assert_eq!(finding.ratio, 0.0);
    assert_eq!(finding.unit, "");
    assert!(finding.x_um.is_none() && finding.y_um.is_none());
    assert_eq!(
        (finding.devices.as_slice(), finding.nets.as_slice()),
        (&["MP".to_owned()][..], &["tail".to_owned()][..])
    );
    assert_eq!((&finding.source, finding.guideline), (&rules.source, true));
    assert_eq!(
        finding.context,
        "its body, an n-well, on tail, no port; LU.9 asks for a SUPPLY port's net"
    );
}

/// An n-well on a bias port or the ground, the substrate on the supply:
/// each falls short, saying the port's role.
#[test]
fn a_body_on_a_port_of_another_role() {
    assert_eq!(
        found("other_roles", &rules()),
        words(&[
            (
                "MN",
                "its body, the substrate, on vdd, a SUPPLY port; LU.10 asks for a GROUND port's net"
            ),
            (
                "MP",
                "its body, an n-well, on vb, a BIAS port; LU.9 asks for a SUPPLY port's net"
            ),
        ])
    );
    assert_eq!(
        items(&found("pmos_on_ground", &rules())),
        ["MP"],
        "on the ground"
    );
}

#[test]
fn a_resistors_body_is_the_substrate() {
    assert_eq!(found("divider_vss", &rules()), BTreeMap::new());
    assert_eq!(items(&found("divider_vdd", &rules())), ["R1"]);
}

/// A P+ diode's body is its n-well, its cathode, and an N+ diode's the
/// substrate, its anode: a P+ diode reverse-biased from the ground to an
/// internal 1 V bias net, its well below the supply, falls short of LU.9,
/// as does an N+ diode whose anode is on the supply, of LU.10, in a child
/// as in the block; on the supply and the ground they find nothing. A diode
/// of a cell of no class is the check's error.
#[test]
fn a_diodes_body_by_its_junction() {
    assert_eq!(
        found("diodes", &rules()),
        words(&[
            (
                "D1",
                "its body, an n-well, on vbias, no port; LU.9 asks for a SUPPLY port's net"
            ),
            (
                "D2",
                "its body, the substrate, on vdd, a SUPPLY port; LU.10 asks for a GROUND port's net"
            ),
        ])
    );
    assert_eq!(items(&found("diodes_parent", &rules())), ["X1:D1", "X1:D2"]);
    match found_by("diodes", &rules(), &Junctions::new()) {
        Err(Error::Bias(words)) => assert!(words.contains("of no diode class"), "{words}"),
        other => panic!("{other:?}"),
    }
}

/// A child's body on its own port is held where the parent joins that
/// port, and one on a net of its own wherever it is placed, each by the
/// path of its instances, through a block placed in a block too.
#[test]
fn a_placed_blocks_body_is_where_its_parent_joins_it() {
    assert_eq!(
        found("placed", &rules()),
        words(&[
            (
                "X2:MP",
                "its body, an n-well, on mid, no port; LU.9 asks for a SUPPLY port's net"
            ),
            (
                "X3:MP",
                "its body, an n-well, on tail of X3, no port of the block; LU.9 asks for a SUPPLY \
                 port's net"
            ),
        ])
    );
    assert_eq!(
        items(&found("placed_grandparent", &rules())),
        ["XP/X2:MP", "XP/X3:MP"]
    );
}

#[test]
fn a_pdk_that_doesnt_answer_by_its_rules_finds_nothing() {
    let sky130 = signoff(PACKAGE, "sky130A")
        .well_bias
        .as_option()
        .cloned()
        .unwrap_or_default();
    assert!(!matches!(sky130.answer, Some(answer::Answer::Limits(_))));
    assert_eq!(found("tied", &sky130), BTreeMap::new());
    let unchecked = WellBias {
        answer: Some(answer::Answer::Unchecked(Box::new(Unchecked {
            reason: "a test's".to_string(),
            ..Default::default()
        }))),
        ..Default::default()
    };
    assert_eq!(found("tied", &unchecked), BTreeMap::new());
}

#[test]
fn spice_text_hides_its_bodies() {
    match found_by("spice", &rules(), &junctions()) {
        Err(Error::Bias(words)) => assert!(words.contains("SPICE text"), "{words}"),
        other => panic!("{other:?}"),
    }
}

/// The second rings' findings of `fixture`'s cells, read as the program
/// reads them, by gf180mcuD's rules, and how many second rings they hold.
fn rings(fixture: &str) -> (Vec<SignoffFinding>, usize) {
    let cells = cells(PACKAGE, &format!("{fixture}_gf180mcuD"));
    let found = cells
        .well_bias_rings(&rules())
        .unwrap_or_else(|e| panic!("{fixture}: {e:?}"));
    let held = cells
        .second_rings()
        .unwrap_or_else(|e| panic!("{fixture}: {e:?}"));
    (found, held)
}

/// The whole finding of an n-well's second ring `item` around the ring
/// `around`, on `place`, its net `net`: of gf180mcuD's well bias, its
/// source, a rule's, not a guideline's, whatever LU.9's answer says, as the
/// I/O rules' second ring is, with no figure and no point, of its net and
/// no device, plus its provenance part.
#[allow(clippy::too_many_arguments)]
fn second(
    item: &str,
    around: &str,
    place: &str,
    net: &str,
    instance: &str,
    local_item: &str,
    actual_role: &str,
    port_fed: bool,
    local_net: &str,
) -> SignoffFinding {
    SignoffFinding {
        hazard: HAZARD.to_string(),
        item: item.to_string(),
        source: rules().source,
        guideline: false,
        context: format!(
            "its taps, an n-well's, a second ring around ring '{around}', on {place}; LU.9 asks \
             for a SUPPLY port's net, as the I/O latch-up rules ask a second ring's"
        ),
        nets: vec![net.to_string()],
        parts: vec![FindingPart {
            instance: instance.to_string(),
            local_item: local_item.to_string(),
            detail: Some(finding_part::Detail::WellBias(Box::new(WellBiasPart {
                n_well: true,
                second_ring: true,
                rule: "LU.9".to_string(),
                wanted_role: "SUPPLY".to_string(),
                actual_role: actual_role.to_string(),
                port_fed,
                local_net: local_net.to_string(),
                around: around.to_string(),
                ..Default::default()
            }))),
            ..Default::default()
        }],
        ..Default::default()
    }
}

/// A second ring's net, as the cells record its ring, held to a port's role
/// as a body's is: an n-well's ring on a SUPPLY port's net passes.
#[test]
fn a_second_ring_on_a_supply_port_passes() {
    assert_eq!(rings("ringed_vdd"), (Vec::new(), 1));
}

#[test]
fn a_second_ring_on_another_net_falls_short() {
    assert!(!rules().source.is_empty());
    for (net, place, role) in [
        ("g", "g, a SIGNAL port", "SIGNAL"),
        ("vss", "vss, a GROUND port", "GROUND"),
        ("mid", "mid, no port", ""),
    ] {
        assert_eq!(
            rings(&format!("ringed_{net}")),
            (
                vec![second(
                    "second", "guard", place, net, "", "second", role, false, net
                )],
                1
            ),
            "{net}"
        );
    }
}

/// A second ring of a subcell that the cell's drawing flattened, on the
/// cell's nets, is held as the cell's own is, named by the subcell's path,
/// as is the ring that it surrounds.
#[test]
fn a_flattened_subcells_second_ring_is_held_by_its_path() {
    assert_eq!(
        rings("flattened_mid"),
        (
            vec![second(
                "first/second",
                "first/guard",
                "mid, no port",
                "mid",
                "",
                "first/second",
                "",
                false,
                "mid",
            )],
            1
        )
    );
    assert_eq!(rings("flattened_vdd"), (Vec::new(), 1));
}

/// The child's ring on its own supply port, which its parent joins to a
/// signal, falls short as the parent's; joined to the parent's supply, it
/// passes.
#[test]
fn a_childs_second_ring_is_held_where_its_parent_joins_it() {
    assert_eq!(rings("child_ring_vdd"), (Vec::new(), 1));
    assert_eq!(
        rings("child_ring_a"),
        (
            vec![second(
                "X1:second",
                "guard",
                "a, a SIGNAL port",
                "a",
                "X1",
                "second",
                "SIGNAL",
                true,
                "vdd",
            )],
            1
        )
    );
}

fn hazards(found: &SignoffReport) -> Vec<&str> {
    found.findings.iter().map(|f| f.hazard.as_str()).collect()
}

fn checked(found: &SignoffReport) -> Vec<&str> {
    found.checked.iter().map(String::as_str).collect()
}

fn errs(found: &SignoffReport) -> bool {
    found.errors.iter().any(|e| e.hazard == HAZARD)
}

/// Every check of gf180mcuD's catalogue that the inverter's report runs.
const CHECKED: [&str; 13] = [
    "tap_distance",
    "well_bias",
    "tap_contacts",
    "butted_taps",
    "source_tap_distance",
    "guard_rings",
    "u_shaped_diffusion",
    "contact_coverage",
    "redundant_cuts",
    "matched_cuts",
    "device_sizes",
    "mos_capacitor_area",
    "speed_critical_fanout",
];

/// With the supply's role changed in the circuit, which the cell doesn't
/// see, the PMOS's n-well falls short, after the tap distance's finding and
/// before the tap contacts' and the contact coverage's, in the catalogue's
/// order; the inverter's sources at its rows' ends, which no tap butts, are
/// the butted taps'.
#[test]
fn its_findings_follow_the_tap_distances() {
    let found = report(PACKAGE, "role_signal_gf180mcuD");
    assert!(found.errors.is_empty(), "{:?}", found.errors);
    let pairs: Vec<(&str, &str)> = found
        .findings
        .iter()
        .map(|f| (f.hazard.as_str(), f.item.as_str()))
        .collect();
    assert_eq!(pairs[1..2], [(HAZARD, "MP")]);
    let hazards = hazards(&found);
    assert_eq!(hazards[0], "tap_distance");
    assert_eq!(hazards[2..3], ["tap_contacts"]);
    assert!(hazards.len() > 3);
    let rest: std::collections::BTreeSet<&str> = hazards[3..].iter().copied().collect();
    assert_eq!(
        rest,
        std::collections::BTreeSet::from(["butted_taps", "contact_coverage"])
    );
    assert!(!found.unchecked.iter().any(|u| u.hazard == HAZARD));
    assert_eq!(checked(&found), CHECKED);
}

/// The inverter's bodies are on its supply and ground: no finding of the
/// well bias, but the check ran, on gf180mcuD; by sky130A's answer,
/// unchecked, without Ledare's estimate of it, it didn't, nor, without
/// Ledare's estimates, did the MOS capacitors' check; the speed-critical
/// fanout's, which gf180mcuD answers by its own figure, did.
#[test]
fn a_check_that_ran_is_checked_whatever_it_found() {
    let found = report(PACKAGE, "inverter_gf180mcuD");
    assert!(!hazards(&found).contains(&HAZARD));
    assert_eq!(checked(&found), CHECKED);
    let found = report(PACKAGE, "sky130_answer_gf180mcuD");
    assert_eq!(
        checked(&found),
        [
            "tap_distance",
            "tap_contacts",
            "butted_taps",
            "source_tap_distance",
            "guard_rings",
            "u_shaped_diffusion",
            "redundant_cuts",
            "matched_cuts",
            "device_sizes",
            "speed_critical_fanout",
        ]
    );
}

#[test]
fn spice_text_is_its_error() {
    let found = report(PACKAGE, "spice_cells_gf180mcuD");
    assert!(errs(&found));
    assert!(!hazards(&found).contains(&HAZARD));
    assert!(!checked(&found).contains(&HAZARD));
}

/// The well bias of a sweep's report of the circuit alone, which has no
/// cell: a module of cards is its error where it runs.
#[test]
fn spice_text_is_its_error_where_it_runs() {
    let found = circuit_report(PACKAGE, "spice_gf180mcuD");
    assert!(errs(&found));
    assert!(!checked(&found).contains(&HAZARD));
}

/// Where the PDK answers the hazard unchecked or by its deck, the check of
/// the circuit alone walks none of its modules, so a module of cards
/// is no error of it.
#[test]
fn an_answer_that_doesnt_run_it_reads_no_spice_text() {
    for fixture in ["spice_unchecked_gf180mcuD", "spice_deck_gf180mcuD"] {
        let found = circuit_report(PACKAGE, fixture);
        assert!(!errs(&found), "{fixture}");
        assert!(!hazards(&found).contains(&HAZARD), "{fixture}");
        assert!(!checked(&found).contains(&HAZARD), "{fixture}");
    }
}

/// The action's report, of a cell, counts the circuit's bodies whatever the
/// PDK answers, so that a module of cards is its error even where the
/// answer doesn't run the check.
#[test]
fn a_cells_report_counts_its_bodies_whatever_the_answer() {
    assert!(errs(&report(PACKAGE, "spice_cells_unchecked_gf180mcuD")));
}
