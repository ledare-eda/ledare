// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Each formatter's words, over a range of values, are its recognizer's:
//! names of the circuit's forms with dots, brackets and digits, at the top
//! and inside instances, cards that Ledare writes inside a device, numbers
//! of every magnitude, and each file; and the words that no formatter
//! writes are refused.

use super::*;

/// Nets of the circuit's form (`is_net_name`), of letters, digits, `_`,
/// dots and brackets.
const NETS: [&str; 10] = [
    "out",
    "signal[3]",
    "bus[0][1]",
    "M1.d",
    "_x",
    "d]",
    "e[",
    "f..g",
    "Out_9",
    "a.b.c",
];

/// Devices' and instances' names of the circuit's form (`is_name`).
const NAMES: [&str; 6] = ["DUT", "VIN", "x", "_1", "Stage_2", "a9"];

/// Paths through instances, of their names, outermost first, in the case
/// of ngspice's own names ([`instance`]).
fn paths() -> Vec<Vec<String>> {
    vec![
        Vec::new(),
        vec![instance("DUT")],
        vec![instance("DUT"), instance("XX1")],
        vec![instance("_1"), instance("Stage_2"), instance("a9")],
    ]
}

/// Paths to a node inside instances of a module of cards, of their cards
/// as the netlister writes them ([`instance_card`]), below ngspice's case of
/// the others.
fn card_paths() -> Vec<Vec<String>> {
    vec![
        vec![instance_card("X1")],
        vec![instance("DUT"), instance_card("X1"), instance_card("M2")],
    ]
}

#[test]
fn a_node_is_a_net_at_the_top_or_inside_instances_and_its_voltage_a_vector() {
    for path in paths().into_iter().chain(card_paths()) {
        for net in NETS {
            let node = node(&path, net);
            assert!(is_node(&node), "{node:?}");
            let vector = voltage(&node);
            assert!(is_voltage(&vector) && is_vector(&vector), "{vector:?}");
        }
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
fn a_sources_card_and_its_current_are_its_letter_and_name() {
    for name in NAMES {
        for letter in [VOLTAGE, CURRENT] {
            let card = source(letter, name);
            assert!(is_source(&card), "{card:?}");
            let vector = current(&card);
            assert!(is_current(&vector) && is_vector(&vector), "{vector:?}");
        }
    }
    for card in ["V", "VIN[3]", "Rload", "V1.a", "V a", "V\n", "V.xdut.vvin"] {
        assert!(!is_source(card), "{card:?}");
    }
}

#[test]
fn a_flat_name_is_ngspices_of_a_card_inside_instances() {
    let cards = [
        "M1".to_string(),
        "RR1".to_string(),
        "DD1".to_string(),
        "VVIN".to_string(),
        "m0".to_string(),
        "msky130_fd_pr__nfet_01v8".to_string(),
        format!("R{}", internal("S1", "control")),
    ];
    for path in paths() {
        for card in &cards {
            let flat = flat(card, &path);
            assert!(is_flat(&flat), "{flat:?}");
            for total in noise_totals(&flat) {
                assert!(is_vector(&total), "{total:?}");
            }
        }
    }
    assert_eq!(flat("VVIN", &[instance("DUT")]), "v.xdut.vvin");
    assert_eq!(flat("M0", &["xdut", "xm1"]), "m.xdut.xm1.m0");
    assert_eq!(flat("RR1", &[] as &[&str]), "rr1");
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
        "",
        "m..x",
        "m.x-0",
        "m.x 0",
        "M.X.M0",
        "m.x.",
        "rs1#",
        "m.xdut",
        "r.xdut.m0",
        "m.dut.m0",
        "mm.xdut.m0",
    ] {
        assert!(!is_flat(word), "{word:?}");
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
}

#[test]
fn a_swept_source_is_at_the_top_or_inside_instances_by_its_flat_name() {
    for name in NAMES {
        let top = swept(name);
        assert!(is_swept(&top), "{top:?}");
        for path in paths().into_iter().filter(|path| !path.is_empty()) {
            // A source inside instances, of its flat name without its letter.
            let flat = flat(&source(VOLTAGE, name), &path);
            let nested = swept(&flat[1..]);
            assert!(is_swept(&nested), "{nested:?}");
        }
    }
    assert_eq!(swept(&flat("VVIN", &[instance("DUT")])[1..]), "V.xdut.vvin");
    // ngspice folds the case of a name: a source inside instances is the
    // fixture's in the case in which it gives it, written as it gives it.
    for name in [".XDUT.VVIN", ".xDut.vVin", ".XDUT.xcore.VVIN", ".xdut.Vvin"] {
        assert_eq!(swept(name), format!("V{name}"));
        assert!(is_swept(&swept(name)), "{name:?}");
    }
    for word in [
        "V",
        "VIN[3]",
        "V.",
        "V.xdut",
        "V.dut.vvin",
        "V.DUT.VVIN",
        "V.xdut.rr1",
        "V.XDUT.RR1",
        "I.xdut.iin",
        "Vx y",
        "V.xdut.vvin\n",
        // The Kelvin sign, which Unicode folds to `k`, ngspice doesn't.
        "V.xDu\u{212A}.VvIn",
        "V.xdu\u{212A}.vvin",
    ] {
        assert!(!is_swept(word), "{word:?}");
    }
    // ngspice's fold of a name is of its ASCII letters alone.
    assert_eq!(flat("VvIn", &["xDu\u{212A}"]), "v.xdu\u{212A}.vvin");
    assert!(!is_flat(&flat("VvIn", &["xDu\u{212A}"])));
}

#[test]
fn a_noise_source_is_a_voltage_source_of_the_top_module() {
    for name in NAMES {
        let source = noise_source(name);
        assert!(is_noise_source(&source), "{source:?}");
    }
    for word in ["V", "IIN", "V.xdut.vvin", "V.XDUT.VVIN", "VIN[3]", "V\n"] {
        assert!(!is_noise_source(word), "{word:?}");
    }
    let nested = format!(
        "noise {} V.xdut.vvin dec 10 1.0 1000000.0 1",
        voltage("out")
    );
    assert!(!is_control_line(&nested), "{nested:?}");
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
    for path in [
        "minimal/libs.tech/ngspice/model notes.inc",
        "a.lib",
        "gf180mcuD/libs.tech/ngspice/sm141064.ngspice.typical.section",
    ] {
        assert!(is_model_include(&included(path)), "{path:?}");
    }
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
    let prefixes = ["".to_string(), member(0), member(3), member(12)];
    for prefix in &prefixes {
        let output = |name: String| format!("{OUTPUT}/{prefix}{name}");
        for seed in [0u32, 1, 12, 40] {
            for index in [0usize, 4, 10] {
                for path in [
                    output(plot(seed, index)),
                    output(noise_plot(seed, index)),
                    output(shunt_plot(seed, index)),
                ] {
                    assert!(is_output(&path, File::Plot), "{path:?}");
                    assert!(!is_output(&path, File::Point), "{path:?}");
                }
            }
            let path = output(point(seed));
            assert!(is_output(&path, File::Point), "{path:?}");
            assert!(!is_output(&path, File::Plot), "{path:?}");
            let path = output(listing(seed));
            assert!(is_output(&path, File::Listed), "{path:?}");
            assert!(!is_output(&path, File::Stress), "{path:?}");
            for negated in [false, true] {
                let path = output(stress(&tag(seed, negated)));
                assert!(is_output(&path, File::Stress), "{path:?}");
                assert!(!is_output(&path, File::Listed), "{path:?}");
            }
        }
    }
    for path in [
        format!("{OUTPUT}/../escape.raw"),
        format!("{OUTPUT}/one.raw"),
        format!("{OUTPUT}/3_4_noise_noise.raw"),
        format!("{OUTPUT}/3_4_shunt_shunt.raw"),
        format!("{OUTPUT}/3_4_noise_shunt.raw"),
        format!("{OUTPUT}/3_shunt.raw"),
        format!("{OUTPUT}/m_3_0.raw"),
        format!("{OUTPUT}/03_0.raw"),
        "/dev/stderr".to_string(),
        "0_0.raw".to_string(),
    ] {
        assert!(!is_output(&path, File::Plot), "{path:?}");
    }
}

/// Numbers of every magnitude that the compiler writes, as `float` writes
/// them.
const NUMBERS: [f64; 14] = [
    0.0,
    -0.0,
    1.0,
    -1.0,
    0.5,
    1e-9,
    1.25e-11,
    3e-7,
    1e6,
    1e9,
    1e20,
    -2.5e-300,
    0.674386675882,
    1.8,
];

#[test]
fn each_control_line_that_a_formatter_writes_is_recognized() {
    let mut lines: Vec<String> = FIXED.iter().map(|line| line.to_string()).collect();
    for value in NUMBERS {
        assert!(is_number(&number(value)), "{value:?}");
    }
    for seed in [0u32, 1, 17, u32::MAX] {
        assert!(is_count(&count(seed)));
        lines.push(setseed(seed));
    }
    lines.push(alterparam_sign(false));
    lines.push(alterparam_sign(true));
    for (index, value) in NUMBERS.iter().enumerate() {
        lines.push(alterparam(&mismatch_parameter(index), *value));
        for name in NAMES {
            lines.push(alter(&source(VOLTAGE, name), *value));
            lines.push(alter(&source(CURRENT, name), *value));
            lines.push(alter_ac(&source(VOLTAGE, name), *value));
            lines.push(alter_ac(&source(CURRENT, name), *value));
        }
    }
    let mut vectors: Vec<String> = Vec::new();
    for path in paths() {
        for net in NETS {
            vectors.push(voltage(&node(&path, net)));
        }
        vectors.extend(noise_totals(&flat("M1", &path)));
        vectors.extend(noise_totals(&flat("RR1", &path)));
    }
    vectors.extend(NAMES.iter().map(|name| current(&source(VOLTAGE, name))));
    vectors.extend(NOISE_VECTORS.iter().map(|vector| vector.to_string()));
    lines.push(save::<&str>(&[]));
    lines.push(save(&vectors));
    lines.extend(vectors.iter().map(|vector| save(&[vector])));
    let mut sources: Vec<String> = NAMES.iter().map(|name| name.to_string()).collect();
    for path in paths().into_iter().filter(|path| !path.is_empty()) {
        let nested = flat(&source(VOLTAGE, "VIN"), &path)[1..].to_string();
        sources.push(nested.to_uppercase());
        sources.push(nested);
    }
    for name in &sources {
        lines.push(dc(name, 0.0, 1.8, 0.01));
    }
    for name in NAMES {
        for path in paths().into_iter().chain(card_paths()) {
            for net in NETS {
                lines.push(noise(&node(&path, net), name, 10, 1.0, 1e6));
            }
        }
    }
    for points in [1u32, 10, 20] {
        lines.push(ac(points, 1.0, 1e9));
    }
    for stored in [None, Some((None, 1.25e-11)), Some((Some(2.745e-6), 2.5e-9))] {
        lines.push(tran(1e-11, 3e-7, stored));
    }
    for prefix in ["".to_string(), member(2)] {
        let output = |name: String| format!("{OUTPUT}/{prefix}{name}");
        for seed in [0u32, 12] {
            lines.push(write_plot(&output(plot(seed, 3))));
            lines.push(write_plot(&output(noise_plot(seed, 3))));
            lines.push(write_plot(&output(shunt_plot(seed, 3))));
            lines.push(set_point(&output(point(seed))));
            lines.push(set_listed(&output(listing(seed))));
            for negated in [false, true] {
                lines.push(read_back(&output(stress(&tag(seed, negated)))));
            }
        }
    }
    for line in &lines {
        assert!(is_control_line(line), "{line:?}");
    }
    assert_eq!(
        GRADIENT_STATIC_OPTIONS,
        [GRADIENT_RELTOL_OPTION, GRADIENT_VNTOL_OPTION].join("\n")
    );
    for word in ["hsa", "spice3", "a1"] {
        assert!(is_startup(&startup_behaviour(word)), "{word:?}");
        assert_eq!(behaviour_of(&startup_behaviour(word)), Some(word));
    }
    assert!(is_startup(&startup_squared_noise()));
    // Horizontal whitespace around `=`, and after `set`, as a PDK may give
    // it and the compiler writes it.
    for line in [
        "set ngbehavior = hsa",
        "set ngbehavior =hsa",
        "set ngbehavior= hsa",
        "set\tngbehavior\t=\thsa",
        "set  ngbehavior=hsa",
        "set  sqrnoise",
        "set\tsqrnoise",
    ] {
        assert!(is_startup(line), "{line:?}");
    }
    assert_eq!(behaviour_of("set ngbehavior = hsa"), Some("hsa"));
    // Horizontal whitespace at a line's edges, which ngspice reads past.
    for line in [
        "  set ngbehavior = hsa\t",
        "\tset ngbehavior=hsa",
        "set ngbehavior=hsa ",
        " set sqrnoise\t",
    ] {
        assert!(is_startup(line), "{line:?}");
    }
    assert_eq!(behaviour_of("  set ngbehavior = hsa\t"), Some("hsa"));
}

#[test]
fn a_control_line_that_no_formatter_writes_is_refused() {
    for line in [
        "",
        "op ",
        " op",
        "save",
        "save  v(a)",
        "save v(a) ",
        "setseed 01",
        "setseed -1",
        "alterparam ledare_sign=2",
        "alterparam ledare_mm_0=1e-3",
        "alterparam ledare_mm_x=1.0",
        "alterparam lost=1.0",
        "alter VVIN dc = 1e-3",
        "alter VVIN dc=1.0",
        "alter V.xdut.vvin dc = 1.0",
        "alter VVIN acmag = 1e-3",
        "alter VVIN acmag=1.0",
        "alter VVIN ac = 1.0",
        "alter VVIN acphase = 0.0",
        "alter RR1 acmag = 1.0",
        "dc VVIN 0.0 1.8",
        "dc VVIN 0 1.8 0.01",
        "dc RR1 0.0 1.8 0.01",
        "ac lin 10 1.0 10.0",
        "ac dec 1.5 1.0 10.0",
        "tran 1n 1u",
        "tran 1e-09",
        "tran 1e-09 1e-06 0",
        "tran 1e-09 1e-06 0.0 1e-10 uic",
        "noise v(out) VVIN dec 10 1.0 1000000.0",
        "noise v(out,inp) VVIN dec 10 1.0 1000000.0 1",
        "noise v(out) VVIN dec 10 1.0 1000000.0 2",
        "noise out VVIN dec 10 1.0 1000000.0 1",
        "write @LEDARE_OUTPUT@/3_op.raw all",
        "write @LEDARE_OUTPUT@/one.raw all",
        "set ledare_point = @LEDARE_OUTPUT@/3_devices.show",
        "set ledare_listed = @LEDARE_OUTPUT@/3_op.raw",
        "show m : w l sa sb nf delvto mulu0 > /tmp/stress_3.show",
        "option reltol=1e-4",
        "option gmin=1e-12",
    ] {
        assert!(!is_control_line(line), "{line:?}");
    }
    for line in [
        "set ngbehavior = HSA",
        "\nset ngbehavior=hsa",
        "set ngbehavior=hsa\r",
        "setngbehavior=hsa",
        "set ngbehaviour=hsa",
        "set ngbehavior==hsa",
        "set ngbehavior\n=hsa",
        "set sqrnoise x",
        "set ngbehavior=HSA",
        "set ngbehavior=",
        "set sqrnoise=1",
        "unset sqrnoise",
        "set num_threads=1",
    ] {
        assert!(!is_startup(line), "{line:?}");
    }
}
