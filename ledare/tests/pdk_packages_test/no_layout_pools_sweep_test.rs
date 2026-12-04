// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! End-to-end test (step 2.9) for a one-variant `ledare_sweep` on a PDK listing
//! `well_bias` and no layout pools (`pools = []`), in both layout (`layout =
//! True`) and circuit-only (`layout = False`) forms. Verifies that every entry
//! builds cleanly, `well_bias` populates `signoff`, and the unlisted pool
//! checks are carried as statuses (`unchecked: "sky130A doesn't list it"`)
//! rather than errors.

use std::fs;
use std::path::PathBuf;

use runfiles::{Runfiles, rlocation};
use sweep_rust_proto::ledare::{SweepReport, VariantReport};
use sweep_table::record;

fn load_sweep_outputs(env_var: &str) -> (SweepReport, String) {
    let rf = Runfiles::create().expect("create runfiles");
    let raw = std::env::var(env_var).unwrap_or_else(|_| panic!("missing {env_var}"));
    let mut record_path: Option<PathBuf> = None;
    let mut table_path: Option<PathBuf> = None;
    for token in raw.split_whitespace() {
        let resolved =
            rlocation!(rf, token).unwrap_or_else(|| panic!("resolve runfile path {token}"));
        if token.ends_with(".txtpb") {
            record_path = Some(resolved);
        } else if token.ends_with(".txt") {
            table_path = Some(resolved);
        }
    }
    let record_path = record_path.unwrap_or_else(|| panic!("{env_var} missing .txtpb: {raw}"));
    let table_path = table_path.unwrap_or_else(|| panic!("{env_var} missing .txt: {raw}"));
    let record_text = fs::read_to_string(&record_path).expect("read sweep record");
    let table_text = fs::read_to_string(&table_path).expect("read sweep table");
    let report: SweepReport = record::parsed(
        "ledare.SweepReport",
        &record_text,
        &record_path.display().to_string(),
    )
    .expect("parse SweepReport");
    (report, table_text)
}

fn single_variant<'a>(report: &'a SweepReport, label: &str) -> &'a VariantReport {
    assert_eq!(report.pdk, "sky130A", "{label}: pdk");
    assert_eq!(report.pdk_error, "", "{label}: pdk_error");
    assert_eq!(report.estimates_error, "", "{label}: estimates_error");
    assert_eq!(report.variants.len(), 1, "{label}: variant count");
    let variant = &report.variants[0];
    assert_eq!(variant.name, "base", "{label}: variant name");
    assert_eq!(variant.error, "", "{label}: variant error");
    assert!(
        variant.check_errors.is_empty(),
        "{label}: unexpected check_errors: {:?}",
        variant.check_errors
    );
    variant
}

fn assert_unlisted_status(pdk: &str, unchecked: &str, error: &str, label: &str) {
    assert_eq!(pdk, "sky130A", "{label}: pdk");
    assert_eq!(unchecked, "sky130A doesn't list it", "{label}: unchecked");
    assert_eq!(error, "", "{label}: error");
}

#[test]
fn layout_sweep_without_pools_builds_and_carries_unlisted_statuses() {
    let (report, table) = load_sweep_outputs("LAYOUT_SWEEP_ALL");
    let v = single_variant(&report, "layout");

    assert!(v.schematic.is_set(), "layout: schematic report set");
    assert!(
        v.schematic.errors.is_empty(),
        "layout: schematic errors: {:?}",
        v.schematic.errors
    );
    assert!(v.extracted.is_set(), "layout: extracted report set");
    assert!(
        v.extracted.errors.is_empty(),
        "layout: extracted errors: {:?}",
        v.extracted.errors
    );
    assert!(v.lvs.is_set(), "layout: lvs report set");
    assert!(v.width_um > 0.0 && v.height_um > 0.0, "layout: dimensions");

    // `well_bias` runs via `signoff_tool` and fills `signoff`; `drc` is unlisted.
    assert!(v.signoff.is_set(), "layout: signoff report set");
    assert!(
        v.signoff.errors.is_empty(),
        "layout: signoff errors: {:?}",
        v.signoff.errors
    );
    assert!(!v.drc.is_set(), "layout: drc must be unset when unlisted");

    // All nine carried pool-check fields hold `unlisted` statuses.
    assert!(v.electromigration.is_set());
    assert_unlisted_status(
        &v.electromigration.pdk,
        &v.electromigration.unchecked,
        &v.electromigration.error,
        "layout.electromigration",
    );
    assert!(v.voltages.is_set());
    assert_unlisted_status(
        &v.voltages.pdk,
        &v.voltages.unchecked,
        &v.voltages.error,
        "layout.voltages",
    );
    assert!(v.resistor_currents.is_set());
    assert_unlisted_status(
        &v.resistor_currents.pdk,
        &v.resistor_currents.unchecked,
        &v.resistor_currents.error,
        "layout.resistor_currents",
    );
    assert!(v.high_voltage_wells.is_set());
    assert_unlisted_status(
        &v.high_voltage_wells.pdk,
        &v.high_voltage_wells.unchecked,
        &v.high_voltage_wells.error,
        "layout.high_voltage_wells",
    );
    assert!(v.preferred_resistor_currents.is_set());
    assert_unlisted_status(
        &v.preferred_resistor_currents.pdk,
        &v.preferred_resistor_currents.unchecked,
        &v.preferred_resistor_currents.error,
        "layout.preferred_resistor_currents",
    );
    assert!(v.poly_currents.is_set());
    assert_unlisted_status(
        &v.poly_currents.pdk,
        &v.poly_currents.unchecked,
        &v.poly_currents.error,
        "layout.poly_currents",
    );
    assert!(v.narrow_poly.is_set());
    assert_unlisted_status(
        &v.narrow_poly.pdk,
        &v.narrow_poly.unchecked,
        &v.narrow_poly.error,
        "layout.narrow_poly",
    );
    assert!(v.hot_carriers.is_set());
    assert_unlisted_status(
        &v.hot_carriers.pdk,
        &v.hot_carriers.unchecked,
        &v.hot_carriers.error,
        "layout.hot_carriers",
    );
    assert!(v.diode_bias.is_set());
    assert_unlisted_status(
        &v.diode_bias.pdk,
        &v.diode_bias.unchecked,
        &v.diode_bias.error,
        "layout.diode_bias",
    );

    assert!(
        table.contains("base"),
        "layout table missing base row:\n{table}"
    );
}

#[test]
fn circuit_sweep_without_pools_builds_and_carries_unlisted_statuses() {
    let (report, table) = load_sweep_outputs("CIRCUIT_SWEEP_ALL");
    let v = single_variant(&report, "circuit");

    assert!(v.schematic.is_set(), "circuit: schematic report set");
    assert!(
        v.schematic.errors.is_empty(),
        "circuit: schematic errors: {:?}",
        v.schematic.errors
    );
    assert!(!v.extracted.is_set(), "circuit: extracted must be unset");
    assert!(!v.lvs.is_set(), "circuit: lvs must be unset");
    assert!(!v.drc.is_set(), "circuit: drc must be unset");
    assert_eq!(v.width_um, 0.0, "circuit: width_um");
    assert_eq!(v.height_um, 0.0, "circuit: height_um");

    // `well_bias` runs in circuit mode and fills `signoff`.
    assert!(v.signoff.is_set(), "circuit: signoff report set");
    assert!(
        v.signoff.errors.is_empty(),
        "circuit: signoff errors: {:?}",
        v.signoff.errors
    );

    // The five circuit-mode carried pool-check fields hold `unlisted` statuses.
    assert!(v.voltages.is_set());
    assert_unlisted_status(
        &v.voltages.pdk,
        &v.voltages.unchecked,
        &v.voltages.error,
        "circuit.voltages",
    );
    assert!(v.resistor_currents.is_set());
    assert_unlisted_status(
        &v.resistor_currents.pdk,
        &v.resistor_currents.unchecked,
        &v.resistor_currents.error,
        "circuit.resistor_currents",
    );
    assert!(v.preferred_resistor_currents.is_set());
    assert_unlisted_status(
        &v.preferred_resistor_currents.pdk,
        &v.preferred_resistor_currents.unchecked,
        &v.preferred_resistor_currents.error,
        "circuit.preferred_resistor_currents",
    );
    assert!(v.hot_carriers.is_set());
    assert_unlisted_status(
        &v.hot_carriers.pdk,
        &v.hot_carriers.unchecked,
        &v.hot_carriers.error,
        "circuit.hot_carriers",
    );
    assert!(v.diode_bias.is_set());
    assert_unlisted_status(
        &v.diode_bias.pdk,
        &v.diode_bias.unchecked,
        &v.diode_bias.error,
        "circuit.diode_bias",
    );

    // Layout-only pool checks are not tabulated in `layout = False` sweeps.
    assert!(
        !v.electromigration.is_set(),
        "circuit: electromigration must be unset"
    );
    assert!(
        !v.high_voltage_wells.is_set(),
        "circuit: high_voltage_wells must be unset"
    );
    assert!(
        !v.poly_currents.is_set(),
        "circuit: poly_currents must be unset"
    );
    assert!(
        !v.narrow_poly.is_set(),
        "circuit: narrow_poly must be unset"
    );

    assert!(
        table.contains("base"),
        "circuit table missing base row:\n{table}"
    );
}
