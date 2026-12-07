// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Tests for `ngspice_convert`: plot table renaming, captured device listing
//! conversion, and stress read-back checking and `Record` construction.

use std::collections::BTreeMap;

use buffa::{EnumValue, MessageField};
use ngspice_convert::{
    Checked, Coefficients, CompiledTable, DeviceTable, Instance, NO_LISTING, RenamedPlot,
    RenamedVector, cell, check, convert_listing, convert_read_backs, parse_listing,
    rename_output_plot, seed_record, shift, shown, tags,
};
use quantity_rust_proto::ledare::Quantity;
use request_rust_proto::ledare::toolbox::ngspice::{
    Coefficients as ProtoCoefficients, ListedDevice, Named, Output, ReadBack as ProtoReadBack,
    Table, output,
};
use result_rust_proto::ledare::sim::{Count, Device, DeviceValue, Devices, Record, Values};
use sim_label::Role;
use vector_rust_proto::ledare::sim::Vector;

fn named(ngspice: &str, quantity: &str, path: &[&str], kind: &str, unit: &str) -> Named {
    Named {
        ngspice: ngspice.to_string(),
        vector: MessageField::some(Vector {
            quantity: quantity.to_string(),
            path: path.iter().map(|s| (*s).to_string()).collect(),
            kind: kind.to_string(),
            unit: unit.to_string(),
            ..Default::default()
        }),
        ..Default::default()
    }
}

fn listed(ngspice: &str, card: &[&str], piece: &str, device_class: &str) -> ListedDevice {
    ListedDevice {
        ngspice: ngspice.to_string(),
        card: card.iter().map(|s| (*s).to_string()).collect(),
        piece: piece.to_string(),
        device_class: device_class.to_string(),
        ..Default::default()
    }
}

// ---------------------------------------------------------------------------
// Plot renaming
// ---------------------------------------------------------------------------

#[test]
fn renames_real_and_complex_plots_preserving_order_and_duplicates() {
    let table = Table {
        vectors: vec![
            named("frequency", "frequency", &[], "frequency", "Hz"),
            named("v(out)", "voltage", &["out"], "voltage", "V"),
            named(
                "v(xdut.xx1.mid)",
                "voltage",
                &["DUT", "XX1.mid"],
                "voltage",
                "V",
            ),
            named("v(dut.mid)", "voltage", &["DUT.mid"], "voltage", "V"),
            named("i(vvdd)", "current", &["VDD"], "current", "A"),
            named(
                "i(@m.xmetered3.m0[id])",
                "channel_current",
                &["METERED3"],
                "current",
                "A",
            ),
            named(
                "i(@m.xdut.xm1.m0[igidl])",
                "saved_igidl",
                &["DUT", "M1"],
                "current",
                "A",
            ),
        ],
        ..Default::default()
    };
    let output = Output {
        name: "0_0.raw".to_string(),
        kind: EnumValue::from(output::Kind::PLOT),
        plot_prefix: "ac analysis".to_string(),
        role: "ac".to_string(),
        table: 0,
        result: "0_0.arrow".to_string(),
        ..Default::default()
    };

    let renamed = rename_output_plot(
        &[table],
        &output,
        "AC Analysis",
        true,
        [
            "frequency",
            "v(out)",
            "v(xdut.xx1.mid)",
            "v(out)", // repeated vector kept in place
            "v(dut.mid)",
            "i(vvdd)",
            "i(@m.xmetered3.m0[id])",
            "i(@m.xdut.xm1.m0[igidl])",
        ],
    )
    .expect("renames");

    assert_eq!(renamed.name(), "ac");
    assert_eq!(
        renamed,
        RenamedPlot {
            role: Role::Ac,
            complex: true,
            vectors: vec![
                RenamedVector {
                    label: "frequency".to_string(),
                    kind: "frequency".to_string(),
                    unit: "Hz".to_string(),
                },
                RenamedVector {
                    label: "v(out)".to_string(),
                    kind: "voltage".to_string(),
                    unit: "V".to_string(),
                },
                RenamedVector {
                    label: "v(DUT.XX1\\.mid)".to_string(),
                    kind: "voltage".to_string(),
                    unit: "V".to_string(),
                },
                RenamedVector {
                    label: "v(out)".to_string(),
                    kind: "voltage".to_string(),
                    unit: "V".to_string(),
                },
                RenamedVector {
                    label: "v(DUT\\.mid)".to_string(),
                    kind: "voltage".to_string(),
                    unit: "V".to_string(),
                },
                RenamedVector {
                    label: "i(VDD)".to_string(),
                    kind: "current".to_string(),
                    unit: "A".to_string(),
                },
                RenamedVector {
                    label: "METERED3[channel_current]".to_string(),
                    kind: "current".to_string(),
                    unit: "A".to_string(),
                },
                RenamedVector {
                    label: "DUT.M1[saved_igidl]".to_string(),
                    kind: "current".to_string(),
                    unit: "A".to_string(),
                },
            ],
        }
    );
}

#[test]
fn same_ngspice_name_maps_differently_across_roles() {
    let op_table = Table {
        vectors: vec![named(
            "v(onoise_total)",
            "voltage",
            &["onoise_total"],
            "voltage",
            "V",
        )],
        ..Default::default()
    };
    let totals_table = Table {
        vectors: vec![
            named("v(onoise_total)", "output_noise_total", &[], "voltage", "V"),
            named("v(inoise_total)", "input_noise_total", &[], "voltage", "V"),
            named(
                "v(onoise_total.m.xdut.xm1.m0)",
                "noise_total",
                &["DUT", "M1"],
                "voltage",
                "V",
            ),
            named(
                "v(onoise_total.m.xdut.xm1.m0.id)",
                "thermal_noise_total",
                &["DUT", "M1"],
                "voltage",
                "V",
            ),
            named(
                "v(onoise_total.m.xdut.xm1.m0.1overf)",
                "flicker_noise_total",
                &["DUT", "M1"],
                "voltage",
                "V",
            ),
        ],
        ..Default::default()
    };

    let op = CompiledTable::from_proto("op", &op_table).expect("op table");
    let totals = CompiledTable::from_proto("noise_totals", &totals_table).expect("totals table");

    let op_renamed = op
        .rename_plot("Operating Point", false, ["v(onoise_total)"])
        .expect("op rename");
    assert_eq!(op_renamed.vectors[0].label, "v(onoise_total)");

    let totals_renamed = totals
        .rename_plot(
            "Integrated Noise",
            false,
            [
                "v(onoise_total)",
                "v(inoise_total)",
                "v(onoise_total.m.xdut.xm1.m0)",
                "v(onoise_total.m.xdut.xm1.m0.id)",
                "v(onoise_total.m.xdut.xm1.m0.1overf)",
            ],
        )
        .expect("totals rename");
    let labels: Vec<&str> = totals_renamed
        .vectors
        .iter()
        .map(|v| v.label.as_str())
        .collect();
    assert_eq!(
        labels,
        vec![
            "output_noise_total",
            "input_noise_total",
            "DUT.M1[noise_total]",
            "DUT.M1[thermal_noise_total]",
            "DUT.M1[flicker_noise_total]",
        ]
    );
}

/// A plot's vectors are its table's exactly, in both directions: a vector
/// of the table that the plot lacks fails it, repeated vectors are kept, and
/// a capture is its table but the mark of no operating point, or the mark
/// alone.
#[test]
fn a_plot_is_its_tables_vectors_in_both_directions() {
    let table = Table {
        vectors: vec![
            named("time", "time", &[], "time", "s"),
            named("v(out)", "voltage", &["out"], "voltage", "V"),
            named("v(ghost)", "voltage", &["ghost"], "voltage", "V"),
        ],
        ..Default::default()
    };
    let compiled = CompiledTable::from_proto("tran", &table).expect("table");
    let err = compiled
        .rename_plot("Transient Analysis", false, ["time", "v(out)"])
        .expect_err("a vector of the table that the plot lacks");
    assert_eq!(
        err.0,
        "plot \"Transient Analysis\" (tran): the request's table's vector \"v(ghost)\" is not in the plot"
    );
    let renamed = compiled
        .rename_plot(
            "Transient Analysis",
            false,
            ["time", "v(out)", "v(ghost)", "v(out)"],
        )
        .expect("each of the table's, one twice");
    assert_eq!(renamed.vectors.len(), 4);
    assert_eq!(renamed.vectors[1], renamed.vectors[3]);

    // A device's noise total that ngspice didn't write, as of a PDK cell's
    // piece written `noisy=0`, which the compile program holds noisy: the
    // words name the plot's role and the missing total by its name, which
    // holds its device's.
    let totals = Table {
        vectors: vec![
            named("v(onoise_total)", "output_noise_total", &[], "voltage", "V"),
            named("v(inoise_total)", "input_noise_total", &[], "voltage", "V"),
            named(
                "v(onoise_total.r.xdut.xr1.r0)",
                "noise_total",
                &["DUT", "R1"],
                "voltage",
                "V",
            ),
        ],
        ..Default::default()
    };
    let compiled = CompiledTable::from_proto("noise_totals", &totals).expect("totals' table");
    let err = compiled
        .rename_plot(
            "Integrated Noise",
            false,
            ["v(onoise_total)", "v(inoise_total)"],
        )
        .expect_err("a device's total missing");
    assert_eq!(
        err.0,
        "plot \"Integrated Noise\" (noise_totals): the request's table's vector \
         \"v(onoise_total.r.xdut.xr1.r0)\" is not in the plot"
    );

    let capture = Table {
        vectors: vec![
            named(
                "no_operating_point",
                "no_operating_point",
                &[],
                "none",
                "1",
            ),
            named("v(out)", "voltage", &["out"], "voltage", "V"),
            named("v(in)", "voltage", &["in"], "voltage", "V"),
        ],
        ..Default::default()
    };
    let compiled = CompiledTable::from_proto("capture", &capture).expect("capture table");
    compiled
        .rename_plot("Operating Point", false, ["v(in)", "v(out)"])
        .expect("an operating point");
    compiled
        .rename_plot("Operating Point", false, ["no_operating_point"])
        .expect("no operating point");
    let err = compiled
        .rename_plot("Operating Point", false, ["v(out)"])
        .expect_err("a saved vector missing");
    assert!(err.0.contains("\"v(in)\" is not in the plot"), "{err}");
    let err = compiled
        .rename_plot("Operating Point", false, ["no_operating_point", "v(out)"])
        .expect_err("the mark beside a saved vector");
    assert!(
        err.0.contains("\"v(out)\" is not in the plot that the table names"),
        "{err}"
    );
}

#[test]
fn unmapped_vector_fails_naming_vector_and_plot() {
    let table = Table {
        vectors: vec![named("time", "time", &[], "time", "s")],
        ..Default::default()
    };
    let compiled = CompiledTable::from_proto("tran", &table).expect("table");
    let err = compiled
        .rename_plot("Transient Analysis", false, ["time", "v(surprise)"])
        .expect_err("unmapped vector must fail");
    assert!(err.0.contains("v(surprise)"), "missing vector name: {err}");
    assert!(
        err.0.contains("Transient Analysis"),
        "missing plot name: {err}"
    );
}

#[test]
fn invalid_tables_and_outputs_are_refused() {
    // Unknown role
    assert!(CompiledTable::from_proto("bogus", &Table::default()).is_err());

    // Duplicate ngspice name
    let dup_ngspice = Table {
        vectors: vec![
            named("v(a)", "voltage", &["a"], "voltage", "V"),
            named("v(a)", "voltage", &["b"], "voltage", "V"),
        ],
        ..Default::default()
    };
    assert!(CompiledTable::from_proto("op", &dup_ngspice).is_err());

    // Duplicate Ledare identity (two ngspice names -> one vector)
    let dup_identity = Table {
        vectors: vec![
            named("v(a)", "voltage", &["a"], "voltage", "V"),
            named("v(b)", "voltage", &["a"], "voltage", "V"),
        ],
        ..Default::default()
    };
    assert!(CompiledTable::from_proto("op", &dup_identity).is_err());

    // Upper-case ngspice name
    let upper = Table {
        vectors: vec![named("V(a)", "voltage", &["a"], "voltage", "V")],
        ..Default::default()
    };
    assert!(CompiledTable::from_proto("op", &upper).is_err());

    // Wrong unit for kind
    let bad_unit = Table {
        vectors: vec![named("time", "time", &[], "time", "ms")],
        ..Default::default()
    };
    assert!(CompiledTable::from_proto("tran", &bad_unit).is_err());

    // Wrong kind for standard quantity
    let bad_kind = Table {
        vectors: vec![named("v(a)", "voltage", &["a"], "current", "A")],
        ..Default::default()
    };
    assert!(CompiledTable::from_proto("op", &bad_kind).is_err());

    // Bad sweep kind (must be voltage or current)
    let bad_sweep = Table {
        vectors: vec![named("v(v-sweep)", "sweep", &[], "time", "s")],
        ..Default::default()
    };
    assert!(CompiledTable::from_proto("dc", &bad_sweep).is_err());

    // Valid sweep kinds (voltage and current)
    let v_sweep = Table {
        vectors: vec![named("v(v-sweep)", "sweep", &[], "voltage", "V")],
        ..Default::default()
    };
    assert!(CompiledTable::from_proto("dc", &v_sweep).is_ok());
    let i_sweep = Table {
        vectors: vec![named("i(i-sweep)", "sweep", &[], "current", "A")],
        ..Default::default()
    };
    assert!(CompiledTable::from_proto("dc", &i_sweep).is_ok());

    // Empty `saved_` suffix or unknown quantity refused regardless of Kind
    for (qty, kind, unit) in [
        ("saved_", "current", "A"),
        ("saved_", "voltage", "V"),
        ("bogus_qty", "voltage", "V"),
    ] {
        let bad = Table {
            vectors: vec![named("i(@r1[i])", qty, &["R1"], kind, unit)],
            ..Default::default()
        };
        assert!(
            CompiledTable::from_proto("op", &bad).is_err(),
            "must refuse quantity {qty:?} with kind {kind:?}"
        );
    }

    // Non-PLOT output or out-of-bounds table index
    let listing_out = Output {
        name: "0_devices.show".to_string(),
        kind: EnumValue::from(output::Kind::LISTING),
        result: "0_devices".to_string(),
        ..Default::default()
    };
    assert!(rename_output_plot(&[], &listing_out, "Operating Point", false, ["time"]).is_err());

    let oob_out = Output {
        name: "0_0.raw".to_string(),
        kind: EnumValue::from(output::Kind::PLOT),
        role: "op".to_string(),
        table: 2,
        result: "0_0.arrow".to_string(),
        ..Default::default()
    };
    assert!(rename_output_plot(&[], &oob_out, "Operating Point", false, ["v(a)"]).is_err());
}

// ---------------------------------------------------------------------------
// Device listing conversion
// ---------------------------------------------------------------------------

#[test]
fn converts_device_listing_with_pieces_unset_values_and_no_operating_point() {
    let listing = concat!(
        " BSIM4v5: Berkeley Short Channel IGFET Model-4\n",
        "     device   m.xdut.xm1.m0  m.xdut.xm2.m0\n",
        "      model       nmos_cell      pmos_cell\n",
        "         id      1.2500e-05    -1.2500e-05\n",
        "        vgs      6.5000e-01     ?????????\n",
        "\n",
        " ASRC: Arbitrary Source\n",
        "     device   b.xdut.xr1.brend  b.xdut.xr1.bbody\n",
        "          i        5.0000e-06        5.0000e-06\n",
        "\n",
        " Vsource: Independent voltage source\n",
        "     device            vvdd\n",
        "         dc      1.8000e+00\n",
        "          i     -1.7500e-05\n",
    );
    let entries = vec![
        listed("m.xdut.xm1.m0", &["DUT", "M1"], "", "mosfet"),
        listed("m.xdut.xm2.m0", &["DUT", "M2"], "", "mosfet"),
        listed("b.xdut.xr1.brend", &["DUT", "R1"], "brend", "resistor"),
        listed("b.xdut.xr1.bbody", &["DUT", "R1"], "bbody", "resistor"),
        listed("vvdd", &["VDD"], "", "source"),
    ];

    let converted = convert_listing("0_devices", listing, &entries).expect("converts");
    assert_eq!(converted.name, "0_devices");
    assert!(converted.solved);
    assert_eq!(converted.devices.len(), 5);

    assert_eq!(
        converted.devices[0],
        Device {
            card: vec!["DUT".to_string(), "M1".to_string()],
            piece: String::new(),
            device_class: "mosfet".to_string(),
            kind: "BSIM4v5".to_string(),
            model: "nmos_cell".to_string(),
            values: vec![
                DeviceValue {
                    quantity: "id".to_string(),
                    value: Some(1.25e-5),
                    ..Default::default()
                },
                DeviceValue {
                    quantity: "vgs".to_string(),
                    value: Some(0.65),
                    ..Default::default()
                },
            ],
            ..Default::default()
        }
    );
    // `?????????` becomes unset optional double.
    assert_eq!(converted.devices[1].values[1].quantity, "vgs");
    assert_eq!(converted.devices[1].values[1].value, None);
    // Two pieces of one resistor card share `card` and differ in `piece`.
    assert_eq!(converted.devices[2].card, vec!["DUT", "R1"]);
    assert_eq!(converted.devices[2].piece, "brend");
    assert_eq!(converted.devices[3].card, vec!["DUT", "R1"]);
    assert_eq!(converted.devices[3].piece, "bbody");
    // Voltage source has no model row -> empty model string.
    assert_eq!(converted.devices[4].card, vec!["VDD"]);
    assert_eq!(converted.devices[4].model, "");

    // Failed capture -> solved = false, no devices.
    let failed = convert_listing("0_devices", &format!("  {NO_LISTING}\n"), &entries)
        .expect("no operating point");
    assert_eq!(
        failed,
        Devices {
            name: "0_devices".to_string(),
            solved: false,
            devices: Vec::new(),
            ..Default::default()
        }
    );

    // Empty listing -> solved = true, no devices.
    let empty = convert_listing("0_devices", "", &entries).expect("empty listing");
    assert!(empty.solved);
    assert!(empty.devices.is_empty());
}

#[test]
fn listing_refuses_unlisted_devices_bad_tables_and_malformed_text() {
    let entries = vec![listed("vvdd", &["VDD"], "", "source")];
    let listing = concat!(
        " Vsource: Independent voltage source\n",
        "     device  vvdd  vvss\n",
        "         dc   1.8   0.0\n",
    );
    let err = convert_listing("0_devices", listing, &entries).expect_err("unlisted vvss");
    assert!(err.0.contains("vvss"), "{err}");
    assert!(err.0.contains("0_devices"), "{err}");

    // Malformed listing lines match op_point.rs error format.
    assert!(parse_listing("no leading space: bad\n").is_err());
    assert!(parse_listing(" Vsource: ok\n     dc 1.8\n").is_err());
    assert!(parse_listing(" Vsource: ok\n     device vvdd\n     dc not_a_num\n").is_err());
    assert!(parse_listing(" Vsource: ok\n     device vvdd\n     dc 1.8 2.0\n").is_err());
    assert!(parse_listing(" Vsource: ok\n\n").is_err());
    // Duplicate device row in one block does not panic.
    assert!(
        parse_listing(" Vsource: ok\n     device vvdd\n     dc 1.8\n     device vvdd vvss\n")
            .is_err()
    );

    // Bad ListedDevice tables.
    assert!(DeviceTable::from_proto(&[listed("VVDD", &["VDD"], "", "source")]).is_err());
    assert!(DeviceTable::from_proto(&[listed("vvdd", &[], "", "source")]).is_err());
    assert!(DeviceTable::from_proto(&[listed("vvdd", &["VDD"], "", "bogus")]).is_err());
    assert!(
        DeviceTable::from_proto(&[
            listed("vvdd", &["VDD"], "", "source"),
            listed("vvdd", &["VSS"], "", "source"),
        ])
        .is_err()
    );
    assert!(
        DeviceTable::from_proto(&[
            listed("vvdd", &["VDD"], "", "source"),
            listed("vvss", &["VDD"], "", "source"),
        ])
        .is_err()
    );
}

// ---------------------------------------------------------------------------
// Stress read-back checking & Record conversion
// ---------------------------------------------------------------------------

fn sample_coeff() -> Coefficients {
    Coefficients {
        kvth0: -6.733e-9,
        ku0: -4.228e-8,
        wkvth0: -3.279e-7,
        wku0: -3.656e-7,
        reference: 1.0e-6,
    }
}

fn sample_proto_spec(scales: Vec<f64>, mosfets: u32, fingers: u32) -> ProtoReadBack {
    let c = sample_coeff();
    ProtoReadBack {
        scales,
        cells: vec![ProtoCoefficients {
            cell: "nmos_cell".to_string(),
            kvth0: c.kvth0,
            ku0: c.ku0,
            wkvth0: c.wkvth0,
            wku0: c.wku0,
            reference: c.reference,
            ..Default::default()
        }],
        mosfets,
        fingers,
        whole: "read_back".to_string(),
        ..Default::default()
    }
}

fn format_show_f64(v: f64) -> String {
    let raw = format!("{v:.16e}");
    let (mantissa, exp) = raw.split_once('e').expect("scientific format");
    let exp_val: i32 = exp.parse().expect("exponent");
    format!("{mantissa}e{exp_val:+03}")
}

fn format_show_block(instances: &[Instance]) -> String {
    let mut out = String::new();
    for inst in instances {
        out.push_str(&format!(" {}: test model\n", inst.device));
        out.push_str(&format!("     device {}\n", inst.name));
        out.push_str(&format!("      model {}\n", inst.model));
        out.push_str(&format!("          w {}\n", format_show_f64(inst.w)));
        out.push_str(&format!("          l {}\n", format_show_f64(inst.l)));
        out.push_str(&format!("         sa {}\n", format_show_f64(inst.sa)));
        out.push_str(&format!("         sb {}\n", format_show_f64(inst.sb)));
        out.push_str(&format!("         nf {}\n", format_show_f64(inst.nf)));
        out.push_str(&format!("     delvto {}\n", format_show_f64(inst.delvto)));
        out.push_str(&format!("      mulu0 {}\n", format_show_f64(inst.mulu0)));
        out.push('\n');
    }
    out
}

fn stressed_instance(name: &str, scale: f64, delta_vth: f64, delta_u0: f64) -> Instance {
    let c = sample_coeff();
    let (w, l, sa, sb) = (2.0e-6, 0.28e-6, 0.48e-6, 0.48e-6);
    let (vth, mob) = shift(&c, w, l, sa, sb, scale);
    Instance {
        name: name.to_string(),
        device: "BSIM4v5".to_string(),
        model: "nmos_cell.1".to_string(),
        w,
        l,
        sa,
        sb,
        nf: 1.0,
        delvto: vth + delta_vth,
        mulu0: mob + delta_u0,
    }
}

#[test]
fn readback_passes_for_nominal_and_negated_monte_carlo_seeds() {
    let spec = sample_proto_spec(vec![1.0], 2, 1);
    let finger_own = stressed_instance("m.xdut.m1", 1.0, 0.003, -0.02);
    let finger_neg = stressed_instance("m.xdut.m1", 1.0, -0.003, 0.02);
    let plain_own = Instance {
        name: "m.xdut.m2".to_string(),
        device: "BSIM4v5".to_string(),
        model: "nmos_cell.2".to_string(),
        w: 1.0e-6,
        l: 0.28e-6,
        sa: 0.0,
        sb: 0.0,
        nf: 1.0,
        delvto: 0.001,
        mulu0: 1.01,
    };
    let plain_neg = Instance {
        delvto: -0.001,
        mulu0: 0.99,
        ..plain_own.clone()
    };

    let own_text = format_show_block(&[finger_own, plain_own]);
    let neg_text = format_show_block(&[finger_neg, plain_neg]);

    let outputs = vec![
        Output {
            name: "stress_1.show".to_string(),
            kind: EnumValue::from(output::Kind::READ_BACK),
            seed: 1,
            negated: false,
            result: "read_back_1".to_string(),
            ..Default::default()
        },
        Output {
            name: "stress_1n.show".to_string(),
            kind: EnumValue::from(output::Kind::READ_BACK),
            seed: 1,
            negated: true,
            result: "read_back_1".to_string(),
            ..Default::default()
        },
    ];
    let texts = BTreeMap::from([
        ("stress_1.show".to_string(), own_text.as_str()),
        ("stress_1n.show".to_string(), neg_text.as_str()),
    ]);

    let records = convert_read_backs(Some(&spec), &outputs, &texts).expect("converts");
    assert_eq!(records.len(), 2);
    assert_eq!(
        records[0],
        Record {
            name: "read_back".to_string(),
            ..Default::default()
        }
    );
    assert_eq!(
        records[1],
        Record {
            name: "read_back_1".to_string(),
            problems: Vec::new(),
            counts: vec![
                Count {
                    name: "fingers".to_string(),
                    count: 1,
                    ..Default::default()
                },
                Count {
                    name: "instances".to_string(),
                    count: 2,
                    ..Default::default()
                },
            ],
            values: vec![Values {
                name: "scale".to_string(),
                values: vec![Quantity {
                    value: Some(1.0),
                    unit: Some("1".to_string()),
                    ..Default::default()
                }],
                ..Default::default()
            }],
            unread: String::new(),
            ..Default::default()
        }
    );
}

#[test]
fn readback_multi_scale_whole_problem_leaves_valid_seed_empty_but_keeps_unread() {
    let spec = sample_proto_spec(vec![1.0, 0.5], 1, 1);
    let good_text = format_show_block(&[stressed_instance("m.xdut.m1", 1.0, 0.0, 0.0)]);
    let bad_text = "not a show block\n";

    let outputs = vec![
        Output {
            name: "m0_stress_0.show".to_string(),
            kind: EnumValue::from(output::Kind::READ_BACK),
            seed: 0,
            negated: false,
            result: "m0_read_back_0".to_string(),
            ..Default::default()
        },
        Output {
            name: "m1_stress_0.show".to_string(),
            kind: EnumValue::from(output::Kind::READ_BACK),
            seed: 0,
            negated: false,
            result: "m1_read_back_0".to_string(),
            ..Default::default()
        },
    ];
    let texts = BTreeMap::from([
        ("m0_stress_0.show".to_string(), good_text.as_str()),
        ("m1_stress_0.show".to_string(), bad_text),
    ]);

    let records = convert_read_backs(Some(&spec), &outputs, &texts).expect("converts");
    assert_eq!(records.len(), 3);
    assert_eq!(records[0].name, "read_back");
    assert_eq!(
        records[0].problems,
        vec![
            "its netlist carries the estimate's scales 0.5 and 1, which the read-back can't tell apart: one a session"
        ]
    );

    // Valid text + whole problem -> empty record with only `name`.
    assert_eq!(
        records[1],
        Record {
            name: "m0_read_back_0".to_string(),
            ..Default::default()
        }
    );

    // Unreadable text still reports `unread` (using `stress_0.show`, matching held.rs).
    assert_eq!(
        records[2],
        Record {
            name: "m1_read_back_0".to_string(),
            unread: "stress_0.show: line 1: not a block's header: 'not a show block'".to_string(),
            ..Default::default()
        }
    );
}

#[test]
fn readback_reports_wrong_scale_wrong_counts_and_unknown_model_in_exact_words() {
    let spec = sample_proto_spec(vec![1.0], 2, 2);
    let wrong_scale = stressed_instance("m.xdut.m1", 0.5, 0.0, 0.0);
    let unknown_model = Instance {
        name: "m.xdut.m2".to_string(),
        device: "BSIM4v5".to_string(),
        model: "other_cell.0".to_string(),
        w: 2.0e-6,
        l: 0.28e-6,
        sa: 0.0,
        sb: 0.0,
        nf: 1.0,
        delvto: 0.0,
        mulu0: 1.0,
    };
    let text = format_show_block(&[wrong_scale, unknown_model]);
    let outputs = vec![Output {
        name: "stress_0.show".to_string(),
        kind: EnumValue::from(output::Kind::READ_BACK),
        seed: 0,
        negated: false,
        result: "read_back_0".to_string(),
        ..Default::default()
    }];
    let texts = BTreeMap::from([("stress_0.show".to_string(), text.as_str())]);

    let records = convert_read_backs(Some(&spec), &outputs, &texts).expect("converts");
    assert_eq!(records[0].problems, Vec::<String>::new());
    let seed_rec = &records[1];
    assert_eq!(seed_rec.counts[0].name, "fingers");
    assert_eq!(seed_rec.counts[0].count, 1);
    assert_eq!(seed_rec.counts[1].name, "instances");
    assert_eq!(seed_rec.counts[1].count, 2);
    assert_eq!(seed_rec.values.len(), 1);
    assert_eq!(seed_rec.values[0].name, "scale");
    assert_eq!(seed_rec.values[0].values[0].value, Some(0.5));
    assert!(
        seed_rec.problems.iter().any(|p| p.contains(
            "seed 0: the stress applies to 1 of ngspice's instances, by their sa, sb and nf, where the netlist writes 2 such fingers"
        )),
        "problems: {:?}",
        seed_rec.problems
    );
    assert!(
        seed_rec
            .problems
            .iter()
            .any(|p| p.contains("seed 0: m.xdut.m1 (nmos_cell.1): delvto")),
        "problems: {:?}",
        seed_rec.problems
    );
    assert!(
        seed_rec.problems.iter().any(|p| p
            == "seed 0: m.xdut.m2 (other_cell.0): its model is no MOSFET class's cell's"),
        "problems: {:?}",
        seed_rec.problems
    );
}

#[test]
fn readback_helpers_and_validation_edge_cases() {
    assert_eq!(cell("nmos_cell.12"), "nmos_cell");
    assert_eq!(cell("nmos_cell.bin"), "nmos_cell.bin");
    assert_eq!(cell("nmos_cell."), "nmos_cell.");
    assert_eq!(tags(0, true), vec!["0"]);
    assert_eq!(tags(3, false), vec!["3"]);
    assert_eq!(tags(3, true), vec!["3", "3n"]);

    // Empty read-back when spec is None succeeds.
    assert_eq!(
        convert_read_backs(None, &[], &BTreeMap::new()).expect("empty"),
        Vec::new()
    );

    // READ_BACK output without spec fails.
    let rb_out = Output {
        name: "stress_0.show".to_string(),
        kind: EnumValue::from(output::Kind::READ_BACK),
        seed: 0,
        result: "read_back_0".to_string(),
        ..Default::default()
    };
    assert!(convert_read_backs(None, std::slice::from_ref(&rb_out), &BTreeMap::new()).is_err());

    // Missing text for declared READ_BACK fails (session error, not unread).
    let spec = sample_proto_spec(vec![1.0], 0, 0);
    assert!(convert_read_backs(Some(&spec), &[rb_out], &BTreeMap::new()).is_err());

    // Negated output on seed 0 refused.
    let bad_neg0 = Output {
        name: "stress_0n.show".to_string(),
        kind: EnumValue::from(output::Kind::READ_BACK),
        seed: 0,
        negated: true,
        result: "read_back_0".to_string(),
        ..Default::default()
    };
    assert!(convert_read_backs(Some(&spec), &[bad_neg0], &BTreeMap::new()).is_err());

    // Non-BSIM4 device and non-finite value check via `check`.
    let non_bsim = Instance {
        device: "Vsource".to_string(),
        ..stressed_instance("vvdd", 1.0, 0.0, 0.0)
    };
    let mut read = BTreeMap::new();
    read.insert("0".to_string(), vec![non_bsim]);
    let cells = BTreeMap::from([("nmos_cell".to_string(), sample_coeff())]);
    let checked = check(&read, &[0], false, &[1.0], &cells, Some(0), Some(0));
    assert_eq!(
        checked,
        Checked {
            instances: 1,
            fingers: 0,
            scales: Vec::new(),
            problems: vec![
                "seed 0: vvdd (nmos_cell.1) is a Vsource instance, not BSIM4's".to_string()
            ],
        }
    );

    // shown rejects missing blank terminator and non-number parameter.
    assert!(shown(" BSIM4v5: test\n     device m1\n", "stress_0.show").is_err());

    // Request with read_back expectations and no READ_BACK outputs is refused.
    let err = convert_read_backs(Some(&spec), &[], &BTreeMap::new())
        .expect_err("read_back spec with no READ_BACK outputs must fail");
    assert!(err.0.contains("no READ_BACK output"), "{err}");

    // seed_record refuses negated text on seed 0 rather than ignoring it.
    let err = seed_record("read_back_0", 0, "", Some(""), &spec, &cells, false)
        .expect_err("seed 0 with negated read-back must fail");
    assert!(err.0.contains("seed 0"), "{err}");
}

#[test]
fn listing_parser_refuses_malformed_row_orders_without_panicking_and_handles_wide_blocks() {
    // Regression checks for row ordering / empty rows that previously panicked
    // when indexing `models` or `rows` after an empty row preceded `device`.
    for (label, text) in [
        (
            "empty model row before device",
            " BSIM4v5: test\n      model\n     device m0\n         id 1.0\n",
        ),
        (
            "empty quantity row before device",
            " BSIM4v5: test\n         id\n     device m0\n",
        ),
        (
            "empty device row",
            " BSIM4v5: test\n     device\n         id 1.0\n",
        ),
        (
            "model row with value before device",
            " BSIM4v5: test\n      model nmod\n     device m0\n",
        ),
        (
            "duplicate device row in one block",
            " BSIM4v5: test\n     device m0\n     device m1\n         id 1.0\n",
        ),
        (
            "duplicate model row in one block",
            " BSIM4v5: test\n     device m0\n      model n1\n      model n2\n         id 1.0\n",
        ),
    ] {
        assert!(
            parse_listing(text).is_err(),
            "case {label:?} must return Err, not Ok or panic"
        );
    }

    // Wide multi-block listing matching pinned ngspice-47's 3-device blocks.
    let wide = concat!(
        " Vsource: Independent voltage source\n",
        "     device v6 v5 v4\n",
        "          i 1e-3 2e-3 3e-3\n",
        "\n",
        " Vsource: Independent voltage source\n",
        "     device v3 v2 v1\n",
        "          i 4e-3 5e-3 6e-3\n",
        "\n",
        " Vsource: Independent voltage source\n",
        "     device v0\n",
        "          i 7e-3\n",
    );
    let parsed = parse_listing(wide).expect("wide parse").expect("solved");
    let got_names: Vec<&str> = parsed.iter().map(|d| d.name.as_str()).collect();
    assert_eq!(got_names, vec!["v6", "v5", "v4", "v3", "v2", "v1", "v0"]);
}
