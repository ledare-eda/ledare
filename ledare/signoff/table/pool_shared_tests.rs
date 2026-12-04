// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! What the four families' lines share, ported from table_test.py's cases
//! that read them together, and their places in the dispatcher.

use buffa::Message;
use diode_bias_report_rust_proto::ledare::DiodeBiasReport;
use high_voltage_well_rule_rust_proto::ledare::HighVoltageWellRule;
use high_voltage_wells_report_rust_proto::ledare::HighVoltageWellsReport;
use hot_carriers_report_rust_proto::ledare::HotCarriersReport;
use listing::Taken;
use quantity_rust_proto::ledare::Quantity;
use resistor_currents_report_rust_proto::ledare::ResistorCurrentsReport;
use signoff_rust_proto::ledare::Signoff;
use signoff_table_rust_proto::ledare::signoff::table::{Family, Rating};

use super::testing::{block, catalogue_bytes, listed};
use super::*;
use crate::arguments::Block;
use crate::diode_bias::diode_bias_line;
use crate::high_voltage_wells::high_voltage_wells_line;
use crate::hot_carriers::hot_carriers_line;
use crate::inputs::ProcessInputs;
use crate::lines::{Composed, slots};
use crate::resistor_currents::resistor_currents_line;

/// A block without what a check holds, as a block of capacitors without a
/// spec, its line OK, as nothing is at risk, saying so, by the count that
/// found it, not the hazard's source, whose figure held nothing; and so
/// where its exceptions file names the check in `unchecked`, whose reason
/// the extraction gives the file of each check that follows the
/// electromigration check's opt-out, which changes nothing there
/// (`LinesTest.test_a_check_with_nothing_that_it_holds`, its four checks
/// of MR 12; the poly currents' and the voltages' are their MRs').
#[test]
fn a_check_with_nothing_that_it_holds() {
    let checks = [
        "hot_carriers",
        "resistor_currents",
        "high_voltage_wells",
        "poly_currents",
        "voltages",
        "diode_bias",
    ];
    let lines = |why: &str| {
        let unchecked: Vec<String> = if why.is_empty() {
            Vec::new()
        } else {
            checks.iter().map(|c| format!("{c}|{why}")).collect()
        };
        let unchecked: Vec<&str> = unchecked.iter().map(String::as_str).collect();
        let found = listed(&[], &unchecked, Taken::default());
        let (cell, pdk, source) = ("toy", "sky130A", "a source");
        let toy = block();
        let rule = HighVoltageWellRule {
            well: "nwell".into(),
            above: Quantity {
                value: Some(1.8),
                unit: Some("V".into()),
                ..Quantity::default()
            }
            .into(),
            marker: "hvi".into(),
            ..HighVoltageWellRule::default()
        };
        [
            hot_carriers_line(
                &HotCarriersReport {
                    cell: cell.into(),
                    pdk: pdk.into(),
                    source: source.into(),
                    ..HotCarriersReport::default()
                },
                &toy,
                &found,
            ),
            resistor_currents_line(
                &ResistorCurrentsReport {
                    cell: cell.into(),
                    pdk: pdk.into(),
                    source: source.into(),
                    ..ResistorCurrentsReport::default()
                },
                &toy,
                &found,
                resistor_currents_reading::CHECK,
            ),
            high_voltage_wells_line(
                &HighVoltageWellsReport {
                    cell: cell.into(),
                    pdk: pdk.into(),
                    source: source.into(),
                    rule: rule.into(),
                    ..HighVoltageWellsReport::default()
                },
                &toy,
                &found,
            ),
            diode_bias_line(
                &DiodeBiasReport {
                    cell: cell.into(),
                    pdk: pdk.into(),
                    source: source.into(),
                    ..DiodeBiasReport::default()
                },
                &toy,
                &found,
            ),
        ]
        .map(|line| {
            let line = line.expect("a line");
            assert_eq!(problems(&line), Vec::<String>::new(), "{line:?}");
            (line.result, line.rating.as_known(), line.by)
        })
    };
    let ok = Some(Rating::OK);
    assert_eq!(
        lines(""),
        [
            (
                "No MOSFET".into(),
                ok,
                "Circuit inventory: no MOSFET".into()
            ),
            (
                "No resistors".into(),
                ok,
                "Circuit inventory: no resistor".into()
            ),
            (
                "No `nwell`".into(),
                ok,
                "Flattened layout: no `nwell`".into()
            ),
            ("No diode".into(), ok, "Circuit inventory: no diode".into()),
        ]
    );
    assert_eq!(lines("capacitors only"), lines(""));
}

/// Of a process of every report, as the dispatcher takes the four
/// families' hazards: each answered hazard's line its family's, and one
/// that the PDK answers unchecked Unlisted where its own line doesn't fail
/// and the block lists nothing of it, whatever its `unchecked` says
/// (`LinesTest.test_a_line_unchecked_through_the_block_and_the_pdk`, its
/// high-voltage wells).
#[test]
fn the_families_slots() {
    for pdk in ["gf180mcuD", "sky130A"] {
        let bytes = catalogue_bytes(pdk);
        let list_var = match pdk {
            "gf180mcuD" => "GF180MCUD_LIST",
            _ => "SKY130A_LIST",
        };
        let mut on = ProcessInputs {
            pdk: pdk.into(),
            list: crate::lines::whole_table_tests::pdk_list(list_var),
            answers: Signoff::decode_from_slice(&bytes).expect("decoded"),
            answers_bytes: bytes,
            listed: listed(&[], &["high_voltage_wells|no spec yet"], Taken::default()),
            ..ProcessInputs::default()
        };
        let reports = &mut on.reports;
        reports.drc = Some(Default::default());
        reports.lvs = Some(Default::default());
        reports.matching = Some(Default::default());
        reports.symmetry = Some(Default::default());
        reports.signoff = Some(Default::default());
        reports.voltages = Some(Default::default());
        reports.high_voltage_wells = Some(HighVoltageWellsReport {
            pdk: pdk.into(),
            well_count: 1,
            no_operating_point: "none".into(),
            no_activity: "none".into(),
            ..HighVoltageWellsReport::default()
        });
        reports.electromigration = Some(Default::default());
        reports.resistor_currents = Some(Default::default());
        reports.preferred_resistor_currents = Some(Default::default());
        reports.poly_currents = Some(Default::default());
        reports.narrow_poly = Some(Default::default());
        reports.hot_carriers = Some(Default::default());
        reports.diode_bias = Some(Default::default());
        // A circuit of an empty top, which has nothing that a spec-held
        // guideline is of (MR 9's lines read it).
        reports.circuit = Some(circuit_rust_proto::ledare::Package {
            modules: vec![circuit_rust_proto::ledare::Module {
                name: "top".into(),
                ..Default::default()
            }],
            top: "top".into(),
            ..Default::default()
        });
        let found = slots(
            // Without a spec, whose line reads the spec's reports.
            &Block {
                layout: true,
                spec: false,
                ..block()
            },
            &on,
        )
        .expect("slots");
        let slot = |key: &str| {
            found
                .iter()
                .find(|slot| slot.key == key)
                .unwrap_or_else(|| panic!("{key}"))
        };
        for (key, family) in [
            ("resistor_currents", Family::RESISTOR_CURRENTS),
            ("preferred_resistor_currents", Family::RESISTOR_CURRENTS),
            ("high_voltage_wells", Family::HIGH_VOLTAGE_WELLS),
            ("hot_carriers", Family::HOT_CARRIERS),
            ("diode_bias", Family::DIODE_BIAS),
        ] {
            let (how, _, _) = super::testing::answer(pdk, key);
            let slot = slot(key);
            if how == "unchecked" {
                // The PDK's reason alone, which the table doesn't list.
                assert_eq!(slot.composed, Composed::Unlisted, "{pdk} {key}");
            } else if let Some(line) = slot.listed() {
                assert_eq!(line.family.as_known(), Some(family), "{pdk} {key}");
            }
        }
    }
}
