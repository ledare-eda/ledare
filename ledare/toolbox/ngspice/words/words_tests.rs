// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

use super::*;

#[test]
fn a_node_is_a_nets_name_or_a_path_to_one() {
    for node in [
        "out",
        "signal[3]",
        "bus[0][1]",
        "M1.d",
        "_x",
        "xdut.fn",
        "xdut.XX1.mid",
        "XDUT.d[3]",
    ] {
        assert!(is_node(node), "{node:?}");
        assert!(is_vector(&format!("v({node})")), "{node:?}");
    }
    for node in [
        "",
        "1out",
        "a b",
        "a,b",
        "a)",
        "a(",
        "s1#control",
        "a\n",
        "a;b",
        "$a",
        "a>b",
        "é",
    ] {
        assert!(!is_node(node), "{node:?}");
        assert!(!is_vector(&format!("v({node})")), "{node:?}");
    }
}

#[test]
fn a_source_is_v_or_i_and_a_devices_name() {
    for source in ["VVIN", "Vcontrol", "IIBIAS", "V_1"] {
        assert!(is_source(source), "{source:?}");
        assert!(is_vector(&format!("i({source})")), "{source:?}");
    }
    for source in ["V", "VIN[3]", "Rload", "V1.a", "V a", "V\n"] {
        assert!(!is_source(source), "{source:?}");
    }
}

#[test]
fn a_devices_noise_totals_are_the_vectors_that_a_deck_saves() {
    for device in [
        "m.xdut.m0",
        "m.xdut.xm1.msky130_fd_pr__nfet_01v8",
        "rr1",
        "r.xdut.rr1",
        "dd1",
        &internal("rs1", "control"),
    ] {
        assert!(is_device(device), "{device:?}");
        for total in noise_totals(device) {
            assert!(is_vector(&total), "{total:?}");
        }
    }
    assert_eq!(
        noise_totals("m.x.m0"),
        [
            "onoise_total.m.x.m0",
            "onoise_total.m.x.m0.id",
            "onoise_total.m.x.m0.1overf"
        ]
    );
    assert_eq!(noise_totals("rr1"), ["onoise_total_rr1"]);
    assert_eq!(noise_totals("vvin"), Vec::<String>::new());
    for vector in NOISE_VECTORS {
        assert!(is_vector(vector), "{vector:?}");
    }
    for word in [
        "onoise_total_",
        "onoise_total.",
        "onoise_totals",
        "onoise_total_vvin",
        "onoise_total.r1",
        "onoise_total_RR1",
        "onoise_total_r..x",
        "onoise_total_r#",
        "all",
        "rr1",
        "@m.xdut.m0[id]",
    ] {
        assert!(!is_vector(word), "{word:?}");
    }
    for device in ["", "m..x", "m.x-0", "m.x 0", "M.X.M0", "m.x.", "rs1#"] {
        assert!(!is_device(device), "{device:?}");
    }
}

#[test]
fn a_model_file_is_under_the_model_root_on_one_line() {
    for path in [
        "gf180mcuD/libs.tech/ngspice/design.ngspice",
        "minimal/libs.tech/ngspice/model notes.inc",
        "a/./b.lib",
        "a//b.lib",
        "sky130A/libs.tech/combined/continuous/models_typical.spice",
    ] {
        assert!(is_model_path(path), "{path:?}");
    }
    for path in [
        "",
        "/etc/models.lib",
        "../escape.lib",
        "a/../../escape.lib",
        "a\"b.lib",
        "a\nb.lib",
        "a\tb.lib",
    ] {
        assert!(!is_model_path(path), "{path:?}");
    }
    let included = |path: &str| include(&format!("{MODELS}/{path}"));
    assert!(is_model_include(&included(
        "minimal/libs.tech/ngspice/model notes.inc"
    )));
    assert!(is_model_include(&included("a.lib")));
    for line in [
        included("../escape.lib"),
        included("a/../../escape.lib"),
        included("a//b.lib"),
        included("./a.lib"),
        included("a\"b.lib"),
        include("/etc/models.lib"),
        include("fixture.lib"),
        format!(".include {MODELS}/a.lib"),
        format!(".include  \"{MODELS}/a.lib\""),
        format!(".lib \"{MODELS}/a.lib\" typical"),
    ] {
        assert!(!is_model_include(&line), "{line:?}");
    }
}

#[test]
fn each_file_that_a_deck_writes_is_its_commands() {
    let output = |name: String| format!("{OUTPUT}/{name}");
    let member = |name: String| format!("{OUTPUT}/{}{name}", super::member(3));
    for path in [
        output(plot(12, 0)),
        member(plot(0, 4)),
        output(noise_plot(1, 2)),
    ] {
        assert!(is_output(&path, File::Plot), "{path:?}");
        assert!(!is_output(&path, File::Point), "{path:?}");
    }
    for path in [output(point(12)), member(point(0))] {
        assert!(is_output(&path, File::Point), "{path:?}");
        assert!(!is_output(&path, File::Plot), "{path:?}");
    }
    for path in [output(listing(12)), member(listing(0))] {
        assert!(is_output(&path, File::Listed), "{path:?}");
        assert!(!is_output(&path, File::Stress), "{path:?}");
    }
    for path in [
        output(stress("3")),
        output(stress("3n")),
        member(stress("0")),
    ] {
        assert!(is_output(&path, File::Stress), "{path:?}");
        assert!(!is_output(&path, File::Listed), "{path:?}");
    }
    for path in [
        format!("{OUTPUT}/../escape.raw"),
        format!("{OUTPUT}/one.raw"),
        format!("{OUTPUT}/3_4_noise_noise.raw"),
        format!("{OUTPUT}/m_3_0.raw"),
        "/dev/stderr".to_string(),
        "0_0.raw".to_string(),
    ] {
        assert!(!is_output(&path, File::Plot), "{path:?}");
    }
}
