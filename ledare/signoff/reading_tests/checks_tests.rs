//! The checks that the program judges, as reading.py judged them.

use std::path::PathBuf;

use super::*;

/// A new directory of the test's own, in Bazel's TEST_TMPDIR.
fn directory(name: &str) -> PathBuf {
    let root = std::env::var_os("TEST_TMPDIR").map_or_else(std::env::temp_dir, PathBuf::from);
    let made = root.join(name);
    let _ = std::fs::remove_dir_all(&made);
    std::fs::create_dir_all(&made).unwrap();
    made
}

/// The hot carrier test of a report whose findings are over their figure
/// and listed nowhere: its problems after a blank line, then what the
/// target would list, scoped to the target's own name, of its label.
#[test]
fn a_failing_hot_carrier_test_says_what_to_list() {
    use buffa::Message;
    use estimated_figure_rust_proto::ledare::EstimatedFigure;
    use hot_carriers_report_rust_proto::ledare::{
        HotCarrierDevice, HotCarrierFinding, HotCarrierPoint,
    };
    let found = |item: &str, value: f64| HotCarrierFinding {
        item: item.into(),
        value,
        beyond_v: value - 0.003,
        limit: 1.815,
        ratio: value / 1.815,
        over: true,
        current_ua: 50.0,
        estimates: vec!["estimated_hot_carriers".into()],
        ..Default::default()
    };
    let mut device = HotCarrierDevice {
        device: "M1".into(),
        device_class: "core".into(),
        kind: "nmos".into(),
        length_um: 0.28,
        width_um: 1.0,
        forward: vec![HotCarrierPoint {
            current_ua: 50.0,
            volts: 3.0,
            beyond_v: 2.997,
            state: "cycling".into(),
            ..Default::default()
        }],
        ..Default::default()
    };
    *device.drain.get_or_insert_default() = found("M1: V_DS", 3.0);
    let report = HotCarriersReport {
        cell: "toy".into(),
        pdk: "gf180mcuD".into(),
        declared: vec!["the activity cycling".into()],
        guideline: true,
        activities: vec!["cycling".into()],
        fraction: 0.5,
        na_per_square: 100.0,
        mosfets: 1,
        devices: vec![device],
        estimated: vec![EstimatedFigure {
            hazard: "hot_carriers".into(),
            field: "drain".into(),
            estimate: "estimated_hot_carriers".into(),
            held: 1,
            ..Default::default()
        }],
        ..Default::default()
    };
    let at = directory("hot_carriers");
    let path = at.join("report.binpb");
    std::fs::write(&path, report.encode_to_vec()).unwrap();
    let args = tests_program::command::parse(
        "reading",
        tests_program::command::READING,
        &[
            "hot_carriers".to_string(),
            format!("--report={}", path.display()),
            "--block=//blocks/toy:target".to_string(),
        ],
    )
    .expect("parsed");
    let mut out = Vec::new();
    assert_eq!(hot_carriers(&args, &at, &mut out), Ok(false));
    let said = String::from_utf8(out).unwrap();
    assert!(
        said.contains("\n\nThe hot carrier check fails:\n  "),
        "{said}"
    );
    assert!(said.contains("target: \"target\""), "{said}");
    assert!(!said.contains("//blocks/toy"), "{said}");
}
