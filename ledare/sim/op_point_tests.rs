// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Tests of the operating point's readers, on a session's real outputs, the
//! OTA's noise fixture before layout (testdata/ota_noise_0_*), and on
//! hand-made ones, each plot written as the kernel writes it.

use super::*;

use session_testing::plot;

const SHOW: &str = include_str!("testdata/ota_noise_0_devices.show");
const OP: &[u8] = include_bytes!("testdata/ota_noise_0_op.raw");
const NOISE: &[u8] = include_bytes!("testdata/ota_noise_0_0_noise.raw");

/// A plot of the raw format of one point, its real vectors `values`.
fn raw(plot: &str, values: &[(&str, f64)]) -> Vec<u8> {
    let mut out = format!(
        "Title: * a test\nPlotname: {plot}\nFlags: real\nNo. Variables: {}\nNo. Points: 1\nVariables:\n",
        values.len()
    );
    for (i, (name, _)) in values.iter().enumerate() {
        out.push_str(&format!("\t{i}\t{name}\tvoltage\n"));
    }
    out.push_str("Binary:\n");
    let mut bytes = out.into_bytes();
    for (_, value) in values {
        bytes.extend_from_slice(&value.to_le_bytes());
    }
    bytes
}

#[test]
fn a_real_listing_reads_each_device_and_its_quantities() {
    let Captured::Values(found) = devices(SHOW).unwrap() else {
        panic!("a listing of devices")
    };
    let names: Vec<&str> = found.iter().map(|d| d.name.as_str()).collect();
    assert_eq!(
        names,
        [
            "m.xdut.xm6.msky130_fd_pr__nfet_01v8",
            "m.xdut.xm5.msky130_fd_pr__nfet_01v8",
            "m.xdut.xm4.msky130_fd_pr__pfet_01v8",
            "m.xdut.xm3.msky130_fd_pr__pfet_01v8",
            "m.xdut.xm2.msky130_fd_pr__nfet_01v8",
            "m.xdut.xm1.msky130_fd_pr__nfet_01v8",
            "vvin",
            "vvfb",
            "vvdd",
            "iibias",
        ]
    );
    let m6 = &found[0];
    assert_eq!(m6.kind, "BSIM4v5");
    assert_eq!(
        m6.model.as_deref(),
        Some("xdut.xm6:sky130_fd_pr__nfet_01v8__model.31")
    );
    assert_eq!(m6.get("id"), Some(9.999_998_426_977_076e-6));
    assert_eq!(m6.get("vdsat"), Some(0.111_770_460_732_922_36));
    let quantities: Vec<&str> = m6.values.iter().map(|(q, _)| q.as_str()).collect();
    assert_eq!(
        quantities,
        [
            "id", "vgs", "vds", "vbs", "vth", "vdsat", "gm", "gds", "gmbs", "cgg", "cgs", "cgd"
        ]
    );
    // A voltage source's current into its positive terminal, a current
    // source's voltage.
    let vdd = found.iter().find(|d| d.name == "vvdd").unwrap();
    assert_eq!((vdd.kind.as_str(), vdd.model.as_deref()), ("Vsource", None));
    assert!(vdd.get("i").unwrap() < 0.0);
    assert!(
        found
            .iter()
            .any(|d| d.name == "iibias" && d.get("v").is_some())
    );
}

#[test]
fn a_listing_reads_a_kind_that_lacks_a_quantity_and_refuses_what_isnt_one() {
    let text = " Diode: Junction Diode model\n     device d.xdut.d1 d.xdut.d2\n      model dn dn\n         id 1e-9 2e-9\n         vd ????????? 0.5\n\n";
    let Captured::Values(found) = devices(text).unwrap() else {
        panic!("devices")
    };
    assert_eq!(found[0].get("vd"), None);
    assert_eq!(found[1].get("vd"), Some(0.5));
    assert_eq!(devices("").unwrap(), Captured::Values(vec![]));
    assert_eq!(
        devices("no operating point\n").unwrap(),
        Captured::NoOperatingPoint
    );
    assert!(devices("not a header\n").is_err());
    assert!(devices(" Diode: x\n device a b\n id 1 two\n\n").is_err());
    assert!(devices(" Diode: x\n device a b\n id 1\n\n").is_err());
}

#[test]
fn a_real_operating_point_reads_each_net_and_source() {
    let Captured::Values(found) = op_plot(Some(&plot(OP))).unwrap() else {
        panic!("values")
    };
    for name in ["v(out)", "v(vdd)", "v(xdut.tail)", "v(xdut.x)", "i(vvdd)"] {
        assert!(found.contains_key(name), "{name}");
    }
    // The listing's current of VDD is the plot's.
    let Captured::Values(listed) = devices(SHOW).unwrap() else {
        panic!("devices")
    };
    let vdd = listed.iter().find(|d| d.name == "vvdd").unwrap();
    assert_eq!(vdd.get("i"), Some(found["i(vvdd)"]));
}

#[test]
fn a_failed_solves_plot_is_its_marker() {
    let marked = raw("Operating Point", &[(NO_OPERATING_POINT, 1.0)]);
    assert_eq!(
        op_plot(Some(&plot(&marked))).unwrap(),
        Captured::NoOperatingPoint
    );
    let plain = raw("Operating Point", &[("v(a)", 0.5), ("i(vvdd)", -1e-6)]);
    let Captured::Values(found) = op_plot(Some(&plot(&plain))).unwrap() else {
        panic!("values")
    };
    assert_eq!(found["v(a)"], 0.5);
}

#[test]
fn real_noise_totals_hold_each_devices_share_which_sum_to_the_total() {
    let totals = noise_totals(Some(&plot(NOISE))).unwrap();
    assert_eq!(totals.devices.len(), 6);
    let m1 = &totals.devices["m.xdut.xm1.msky130_fd_pr__nfet_01v8"];
    assert!(m1.thermal.is_some() && m1.flicker.is_some());
    // Of a MOSFET, its thermal and flicker powers make nearly its whole:
    // the rest, about 2e-5 of it here, are its other sources, which ngspice
    // doesn't write apart.
    let parts = (m1.thermal.unwrap().powi(2) + m1.flicker.unwrap().powi(2)) / m1.total.powi(2);
    assert!(parts <= 1.0 && parts > 0.999, "{parts}");
    // Before layout the devices' powers make the total's.
    let ratio = totals.device_power() / totals.output.powi(2);
    assert!((ratio - 1.0).abs() < 1e-6, "{ratio}");
    // A resistor's by its own name.
    let made = raw(
        "Integrated Noise",
        &[
            ("v(onoise_total)", 2.0),
            ("v(inoise_total)", 1.0),
            ("v(onoise_total_r.xdut.r1)", 1.0),
        ],
    );
    let read = noise_totals(Some(&plot(&made))).unwrap();
    assert_eq!(read.devices["r.xdut.r1"].total, 1.0);
}

#[test]
fn a_plot_of_more_than_one_point_is_refused() {
    let err = |r: Result<Captured<BTreeMap<String, f64>>, OpError>| r.unwrap_err().0;
    let mut swept = b"Plotname: Operating Point\nFlags: real\nNo. Variables: 1\nNo. Points: 2\nVariables:\n\t0\tv(a)\tvoltage\nBinary:\n".to_vec();
    for value in [0.5f64, 0.25] {
        swept.extend_from_slice(&value.to_le_bytes());
    }
    assert_eq!(
        err(op_plot(Some(&plot(&swept)))),
        "2 points, where an operating point is one"
    );
}

#[test]
fn a_name_that_a_plot_repeats_is_its_first_vectors() {
    let repeated = raw(
        "Integrated Noise",
        &[
            ("v(onoise_total)", 2.0),
            ("v(inoise_total)", 1.0),
            ("v(onoise_total)", 3.0),
        ],
    );
    assert_eq!(noise_totals(Some(&plot(&repeated))).unwrap().output, 2.0);
    let Captured::Values(found) = op_plot(Some(&plot(&repeated))).unwrap() else {
        panic!("values")
    };
    assert_eq!(found["v(onoise_total)"], 2.0);
}

#[test]
fn noise_totals_without_their_output_or_input_are_refused() {
    let err = |r: Result<NoiseTotals, OpError>| r.unwrap_err().0;
    let input_only = raw("Integrated Noise", &[("v(inoise_total)", 1e-6)]);
    assert_eq!(
        err(noise_totals(Some(&plot(&input_only)))),
        "no v(onoise_total)"
    );
    let output_only = raw("Integrated Noise", &[("v(onoise_total)", 1e-6)]);
    assert_eq!(
        err(noise_totals(Some(&plot(&output_only)))),
        "no v(inoise_total)"
    );
}

#[test]
fn a_file_of_no_plot_is_refused_as_a_raw_file_of_none_was() {
    // A plot's file of no bytes, as a raw file of no bytes, holds no plot.
    assert_eq!(
        noise_totals(None).unwrap_err().0,
        "0 plots, where the totals are one"
    );
    assert_eq!(
        op_plot(None).unwrap_err().0,
        "0 plots, where an operating point is one"
    );
}
