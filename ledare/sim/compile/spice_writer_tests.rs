// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Unit tests for `ledare/sim/compile/spice_writer.rs` (Step 4d-1: schematic
//! path — `Names`, exact `u128` round-half-to-even diffusion geometry,
//! `SourceValue` waveforms and float spelling, exhaustive device kinds,
//! `mosfet_line`, `finger_lines`, `device_units`, `subckt_names`, and
//! `subcircuits`).

use std::collections::HashMap;

use buffa::{EnumValue, Message, MessageField};
use circuit_rust_proto::ledare::{
    self as circuit_pb, Connection, CurrentSource, Device, ExternalSpice, IdealCapacitor,
    IdealInductor, IdealResistor, Instance, Module, Mosfet, Netlist, Package, PdkCapacitor,
    PdkDiode, PdkResistor, PiecewiseLinear, Port, Pulse, Sine, SourceValue, Vccs, Vcvs,
    VoltageSource, device, module, piecewise_linear, source_value,
};
use external_spice::Spice;
use pdk_rust_proto::ledare::{Pdk, Simulation, SourceDrain, simulation};
use runfiles::Runfiles;

use crate::gradient::{Gradient, Parameter, Place, Polarity};
use crate::spice_writer::{
    Names, Sample, area, check_nets, device_line, device_units, finger_lines, length, micrometers,
    mosfet_line, round_half_to_even_i128, round_half_to_even_u128, source_drain, source_value,
    spice_name, subcircuits, subckt_names,
};

fn load_pdk(env_var: &str) -> Pdk {
    let r = Runfiles::create().expect("runfiles");
    let rloc = std::env::var(env_var).expect("PDK rlocation env var");
    let path = runfiles::rlocation!(r, rloc).expect("locate PDK descriptor");
    let bytes = std::fs::read(&path).expect("read PDK descriptor");
    Pdk::decode_from_slice(&bytes).expect("decode Pdk")
}

fn dev(name: &str, kind: device::Kind) -> Device {
    Device {
        name: name.into(),
        kind: Some(kind),
        ..Default::default()
    }
}

fn pt(time_s: f64, value: f64) -> piecewise_linear::Point {
    piecewise_linear::Point {
        time_s,
        value,
        ..Default::default()
    }
}

fn port(name: &str) -> Port {
    Port {
        name: name.into(),
        ..Default::default()
    }
}

fn inverter_module(fingers: i32, multiplier: i32, length_nm: i64) -> Module {
    let mn = Mosfet {
        d: "y".into(),
        g: "a".into(),
        s: "vss".into(),
        b: "vss".into(),
        cell: "sky130_fd_pr__nfet_01v8".into(),
        device_class: "core".into(),
        polarity: EnumValue::Known(circuit_pb::Polarity::NMOS),
        finger_width_nm: 420,
        length_nm,
        fingers,
        multiplier,
        ..Default::default()
    };
    let mp = Mosfet {
        d: "y".into(),
        g: "a".into(),
        s: "vdd".into(),
        b: "vdd".into(),
        cell: "sky130_fd_pr__pfet_01v8".into(),
        device_class: "core".into(),
        polarity: EnumValue::Known(circuit_pb::Polarity::PMOS),
        finger_width_nm: 1260,
        length_nm: 150,
        fingers: 1,
        multiplier: 1,
        ..Default::default()
    };
    Module {
        name: "inverter".into(),
        kind: EnumValue::Known(module::Kind::MANUFACTURABLE),
        ports: ["a", "y", "vdd", "vss"].into_iter().map(port).collect(),
        body: Some(module::Body::Netlist(Box::new(Netlist {
            nets: ["a", "vdd", "vss", "y"]
                .into_iter()
                .map(Into::into)
                .collect(),
            devices: vec![
                dev("MN", device::Kind::Mosfet(Box::new(mn))),
                dev("MP", device::Kind::Mosfet(Box::new(mp))),
            ],
            ..Default::default()
        }))),
        ..Default::default()
    }
}

fn inverter_pkg(fingers: i32, multiplier: i32, length_nm: i64) -> Package {
    Package {
        top: "inverter".into(),
        modules: vec![inverter_module(fingers, multiplier, length_nm)],
        ..Default::default()
    }
}

fn id_nets(names: &[&str]) -> HashMap<String, String> {
    names.iter().map(|&n| (n.into(), n.into())).collect()
}

struct RecordingSample(Vec<(String, String, Vec<usize>)>);

impl Sample for RecordingSample {
    fn params(&mut self, cell: &str, device: &str, indices: &[usize]) -> String {
        self.0.push((cell.into(), device.into(), indices.to_vec()));
        format!(" mm_vth0={{ledare_sign*ledare_mm_{}}}", self.0.len() - 1)
    }

    fn deal(
        &mut self,
        _module: &str,
        _spice: &Spice,
        _cards: &mut [Vec<String>],
        _prefix: &str,
    ) -> Result<(), String> {
        Ok(())
    }
}

#[test]
fn u128_round_half_to_even_ties_and_large_values() {
    for (num, den, want) in [
        (0, 2, 0),
        (1, 2, 0),
        (3, 2, 2),
        (5, 2, 2),
        (7, 2, 4),
        (9, 2, 4),
        (3, 6, 0),
        (9, 6, 2),
        (15, 6, 2),
        (21, 6, 4),
        (2, 5, 0),
        (3, 5, 1),
        (7, 5, 1),
        (8, 5, 2),
        (u128::MAX - 1, u128::MAX, 1),
        ((u128::MAX / 2) + 1, u128::MAX, 1),
        (u128::MAX / 2, u128::MAX, 0),
        ((u128::MAX - 1) / 2, u128::MAX - 1, 0),
    ] {
        assert_eq!(round_half_to_even_u128(num, den), want, "{num}/{den}");
    }
    let k = 1u128 << 125;
    assert_eq!(round_half_to_even_u128(k, 2 * k), 0);
    assert_eq!(round_half_to_even_u128(3 * k, 2 * k), 2);
    assert_eq!(round_half_to_even_u128(5 * k, 2 * k), 2);
    assert_eq!(round_half_to_even_u128(7 * k, 2 * k), 4);
    assert_eq!(round_half_to_even_i128(-1, 2), 0);
    assert_eq!(round_half_to_even_i128(-3, 2), -2);
    assert_eq!(round_half_to_even_i128(-5, 2), -2);
    assert_eq!(round_half_to_even_i128(-7, 2), -4);
}

#[test]
fn micrometers_length_area_and_source_drain() {
    for (nm, places, want) in [
        (0, 3, "0"),
        (420, 3, "0.42"),
        (1000, 3, "1"),
        (5, 3, "0.005"),
        (1260, 3, "1.26"),
        (-420, 3, "-0.42"),
        (71_925, 6, "0.071925"),
        (111_300, 6, "0.1113"),
        (2_000_000, 6, "2"),
    ] {
        assert_eq!(micrometers(nm, places), want, "{nm}@{places}");
    }
    let sim = |unit| Simulation {
        length_unit_m: unit,
        ..Default::default()
    };
    let (um, meter, bad) = (sim(1e-6), sim(1.0), sim(1e-9));
    assert_eq!(length(420, &um).unwrap(), "0.42");
    assert_eq!(length(420, &meter).unwrap(), "0.42u");
    assert_eq!(
        length(420, &bad).unwrap_err(),
        "unsupported length unit 1e-09 m"
    );
    assert_eq!(area(1, 2, &um).unwrap(), "0");
    assert_eq!(area(3, 2, &um).unwrap(), "0.000002");
    assert_eq!(area(5, 2, &meter).unwrap(), "0.000002p");
    assert_eq!(area(7, 2, &meter).unwrap(), "0.000004p");
    assert_eq!(
        area(1, 1, &bad).unwrap_err(),
        "unsupported length unit 1e-09 m"
    );

    // `source_drain`: closed form verified against naive row walk for 0..=20 gates.
    let geom = SourceDrain {
        shared_nm: 280,
        end_nm: 265,
        ..Default::default()
    };
    for gates in 0..=20 {
        let m = Mosfet {
            finger_width_nm: 420,
            fingers: gates,
            multiplier: 1,
            ..Default::default()
        };
        let mut counts = [[0i128; 2]; 2];
        for idx in 0..=gates {
            counts[usize::from(idx % 2 == 0)][usize::from(idx == 0 || idx == gates)] += 1;
        }
        let calc = |c: [i128; 2]| {
            (
                420 * (280 * c[0] + 265 * c[1]),
                2 * c[0] * (420 + 280) + 2 * c[1] * (420 + 265),
            )
        };
        assert_eq!(
            source_drain(&m, &geom).unwrap(),
            [("d", calc(counts[0])), ("s", calc(counts[1]))]
        );
    }
    assert_eq!(
        source_drain(
            &Mosfet {
                fingers: 1,
                multiplier: 1,
                ..Default::default()
            },
            &SourceDrain::default(),
        )
        .unwrap_err(),
        "the PDK has no source and drain geometry"
    );
}

#[test]
fn source_value_waveforms_and_float_spelling_edge_cases() {
    let pulse = SourceValue {
        dc: 0.5,
        transient: Some(source_value::Transient::Pulse(Box::new(Pulse {
            initial: 0.0,
            pulsed: 1.0,
            rise_s: 1e-9,
            width_s: 1e-6,
            ..Default::default()
        }))),
        ..Default::default()
    };
    assert_eq!(
        source_value(&pulse),
        "DC 0.5 PULSE(0.0 1.0 0.0 1e-09 0.0 1e-06 0.0)"
    );
    let sine = SourceValue {
        dc: 0.9,
        ac_magnitude: 1.0,
        ac_phase_degrees: -90.0,
        transient: Some(source_value::Transient::Sine(Box::new(Sine {
            offset: 0.9,
            amplitude: 0.1,
            frequency_hz: 1e6,
            delay_s: 1e-9,
            ..Default::default()
        }))),
        ..Default::default()
    };
    assert_eq!(
        source_value(&sine),
        "DC 0.9 AC 1.0 -90.0 SIN(0.9 0.1 1000000.0 1e-09 0.0)"
    );
    let pwl = |points: Vec<piecewise_linear::Point>, dc: f64| SourceValue {
        dc,
        transient: Some(source_value::Transient::Pwl(Box::new(PiecewiseLinear {
            points,
            ..Default::default()
        }))),
        ..Default::default()
    };
    assert_eq!(
        source_value(&pwl(vec![pt(0.0, 0.0), pt(1e-9, 1.8)], 0.0)),
        "DC 0.0 PWL(0.0 0.0 1e-09 1.8)"
    );
    assert_eq!(source_value(&pwl(vec![], 0.0)), "DC 0.0 PWL()");
    // Signed zero (`-0.0`), subnormals, and Python repr exponent boundaries.
    assert_eq!(
        source_value(&pwl(
            vec![
                pt(f64::from_bits(1), f64::MIN_POSITIVE / 2.0),
                pt(1e-5, 1e-4),
                pt(1e15, 1e16),
            ],
            -0.0
        )),
        "DC -0.0 PWL(5e-324 1.1125369292536007e-308 1e-05 0.0001 1000000000000000.0 1e+16)"
    );
    assert_eq!(
        source_value(&SourceValue {
            dc: 1.0,
            ac_magnitude: -0.0,
            ..Default::default()
        }),
        "DC 1.0"
    );
}

#[test]
fn all_device_kinds_mosfets_passives_diodes_and_refusals() {
    let sky = load_pdk("SKY130A_PDK");
    let gf = load_pdk("GF180MCUD_PDK");

    assert_eq!(
        subcircuits(&inverter_pkg(1, 1, 150), &sky).unwrap(),
        ".subckt inverter a y vdd vss\n\
         XMN y a vss vss sky130_fd_pr__nfet_01v8 w=0.42 l=0.15 nf=1 m=1 ad=0.1113 pd=1.37 as=0.1113 ps=1.37 mult=1\n\
         XMP y a vdd vdd sky130_fd_pr__pfet_01v8 w=1.26 l=0.15 nf=1 m=1 ad=0.3339 pd=3.05 as=0.3339 ps=3.05 mult=1\n\
         .ends inverter\n"
    );
    for (pdk, f, m, l, needle) in [
        (
            &gf,
            1,
            1,
            150,
            "XMN y a vss vss sky130_fd_pr__nfet_01v8 w=0.42u l=0.15u nf=1 m=1 ad=0.1848p pd=1.72u as=0.1848p ps=1.72u par=1",
        ),
        (
            &gf,
            4,
            2,
            150,
            "w=1.68u l=0.15u nf=4 m=2 ad=0.4368p pd=3.76u as=0.5124p ps=4.54u par=2",
        ),
        (
            &sky,
            4,
            2,
            150,
            "w=0.42 l=0.15 nf=1 m=8 ad=0.0588 pd=0.7 as=0.071925 ps=0.868 mult=8",
        ),
        (
            &gf,
            8,
            1,
            150,
            "nf=8 m=1 ad=0.8736p pd=7.52u as=1.0248p ps=9.08u par=1",
        ),
        (&gf, 3, 1, 300, "ad=0.4032p pd=3.6u as=0.4032p ps=3.6u"),
    ] {
        assert!(
            subcircuits(&inverter_pkg(f, m, l), pdk)
                .unwrap()
                .contains(needle)
        );
    }
    let mut gf_model = gf.clone();
    gf_model.simulation.get_or_insert_default().mosfet_form =
        EnumValue::Known(simulation::MosfetForm::MODEL);
    assert!(
        subcircuits(&inverter_pkg(1, 1, 150), &gf_model)
            .unwrap()
            .contains("MMN y a vss vss")
    );

    // PDK passives and diodes on both PDKs.
    let nets = id_nets(&["a", "b", "c", "d", "vss", "g"]);
    let pdk_res = |cell: &str, w: i64| {
        dev(
            "R",
            device::Kind::PdkResistor(Box::new(PdkResistor {
                a: "a".into(),
                b: "b".into(),
                body: "vss".into(),
                cell: cell.into(),
                width_nm: w,
                length_nm: 5000,
                multiplier: 2,
                ..Default::default()
            })),
        )
    };
    let pdk_cap = |cell: &str| {
        dev(
            "C",
            device::Kind::PdkCapacitor(Box::new(PdkCapacitor {
                a: "b".into(),
                b: "vss".into(),
                cell: cell.into(),
                width_nm: 5000,
                length_nm: 5000,
                multiplier: 2,
                ..Default::default()
            })),
        )
    };
    let gf_r = pdk_res("ppolyf_u_1k", 1000);
    let gf_c = pdk_cap("cap_mim_2f0fF");
    assert_eq!(
        device_line(&gf_r, &nets, Some(&gf)).unwrap(),
        "XR a b vss ppolyf_u_1k r_width=1u r_length=5u m=2"
    );
    assert_eq!(
        device_line(&gf_c, &nets, Some(&gf)).unwrap(),
        "XC b vss cap_mim_2f0fF c_width=5u c_length=5u m=2"
    );
    assert_eq!(
        device_line(
            &pdk_res("sky130_fd_pr__res_high_po_0p35", 350),
            &nets,
            Some(&sky)
        )
        .unwrap(),
        "XR a b vss sky130_fd_pr__res_high_po_0p35 l=5 m=2 mult=2"
    );
    assert_eq!(
        device_line(&pdk_cap("sky130_fd_pr__cap_mim_m3_1"), &nets, Some(&sky)).unwrap(),
        "XC b vss sky130_fd_pr__cap_mim_m3_1 w=5 l=5 m=2 mf=2"
    );
    for (pdk, cell, want) in [
        (
            &gf,
            "diode_nd2ps_03v3",
            "DD1 vss g diode_nd2ps_03v3 area=2p pj=6u",
        ),
        (
            &sky,
            "sky130_fd_pr__diode_pw2nd_05v5",
            "XD1 vss g sky130_fd_pr__diode_pw2nd_05v5 area=2 perim=6",
        ),
    ] {
        let d = dev(
            "D1",
            device::Kind::PdkDiode(Box::new(PdkDiode {
                a: "vss".into(),
                c: "g".into(),
                cell: cell.into(),
                width_nm: 2000,
                length_nm: 1000,
                ..Default::default()
            })),
        );
        assert_eq!(device_line(&d, &nets, Some(pdk)).unwrap(), want);
        assert_eq!(device_units(&d).unwrap(), None);
    }

    // All 7 ideal kinds + `device_units`.
    for (device, want) in [
        (
            dev(
                "1",
                device::Kind::IdealResistor(Box::new(IdealResistor {
                    a: "a".into(),
                    b: "b".into(),
                    ohms: 1e3,
                    ..Default::default()
                })),
            ),
            "R1 a b 1000.0",
        ),
        (
            dev(
                "1",
                device::Kind::IdealCapacitor(Box::new(IdealCapacitor {
                    a: "a".into(),
                    b: "b".into(),
                    farads: 1e-12,
                    ..Default::default()
                })),
            ),
            "C1 a b 1e-12",
        ),
        (
            dev(
                "1",
                device::Kind::IdealInductor(Box::new(IdealInductor {
                    a: "a".into(),
                    b: "b".into(),
                    henries: 2.5e-6,
                    ..Default::default()
                })),
            ),
            "L1 a b 2.5e-06",
        ),
        (
            dev(
                "DD",
                device::Kind::VoltageSource(Box::new(VoltageSource {
                    p: "a".into(),
                    n: "b".into(),
                    value: MessageField::some(SourceValue {
                        dc: 1.8,
                        ..Default::default()
                    }),
                    ..Default::default()
                })),
            ),
            "VDD a b DC 1.8",
        ),
        (
            dev(
                "BIAS",
                device::Kind::CurrentSource(Box::new(CurrentSource {
                    p: "a".into(),
                    n: "b".into(),
                    value: MessageField::some(SourceValue {
                        dc: 1e-5,
                        ..Default::default()
                    }),
                    ..Default::default()
                })),
            ),
            "IBIAS a b DC 1e-05",
        ),
        (
            dev(
                "1",
                device::Kind::Vcvs(Box::new(Vcvs {
                    p: "a".into(),
                    n: "b".into(),
                    cp: "c".into(),
                    cn: "d".into(),
                    gain: 2.0,
                    ..Default::default()
                })),
            ),
            "E1 a b c d 2.0",
        ),
        (
            dev(
                "1",
                device::Kind::Vccs(Box::new(Vccs {
                    p: "a".into(),
                    n: "b".into(),
                    cp: "c".into(),
                    cn: "d".into(),
                    siemens: 1e-3,
                    ..Default::default()
                })),
            ),
            "G1 a b c d 0.001",
        ),
    ] {
        assert_eq!(device_line(&device, &nets, None).unwrap(), want);
        assert_eq!(device_units(&device).unwrap(), None);
    }
    assert_eq!(
        device_units(&gf_r).unwrap(),
        Some(("ppolyf_u_1k".into(), 2))
    );
    assert_eq!(
        device_units(&gf_c).unwrap(),
        Some(("cap_mim_2f0fF".into(), 2))
    );

    // Refusals: missing kind, missing PDK, unknown cells, non-positive share.
    assert_eq!(
        spice_name(
            &Device {
                name: "BAD".into(),
                ..Default::default()
            },
            None
        )
        .unwrap_err(),
        "device 'BAD' has no kind"
    );
    assert_eq!(
        device_line(&gf_r, &nets, None).unwrap_err(),
        "device R needs a PDK"
    );
    assert_eq!(
        device_line(&pdk_res("missing_r", 1000), &nets, Some(&gf)).unwrap_err(),
        "gf180mcuD has no pdk_resistor cell missing_r"
    );
    assert_eq!(
        device_line(&pdk_cap("missing_c"), &nets, Some(&gf)).unwrap_err(),
        "gf180mcuD has no pdk_capacitor cell missing_c"
    );
    let bad_d = dev(
        "D9",
        device::Kind::PdkDiode(Box::new(PdkDiode {
            a: "a".into(),
            c: "b".into(),
            cell: "missing_d".into(),
            ..Default::default()
        })),
    );
    assert_eq!(
        spice_name(&bad_d, None).unwrap_err(),
        "diode missing_d needs a PDK"
    );
    assert_eq!(
        spice_name(&bad_d, Some(&gf)).unwrap_err(),
        "gf180mcuD has no diode cell missing_d"
    );
    assert_eq!(
        mosfet_line(
            "XM",
            "y a s b",
            &Mosfet {
                fingers: 0,
                multiplier: 1,
                ..Default::default()
            },
            &sky,
            false,
            1.0
        )
        .unwrap_err(),
        "MOSFET XM has non-positive share 0"
    );
}

#[test]
fn names_finger_lines_and_subcircuits_refusals() {
    let mut names = Names::new(["XMN_f0_gradient_gate", "xmn_f0_gradient_gate_1"]);
    assert_eq!(
        names.alloc("XMN_f0_gradient_gate"),
        "XMN_f0_gradient_gate_2"
    );
    assert_eq!(
        names.alloc("xmn_f0_gradient_gate"),
        "xmn_f0_gradient_gate_3"
    );

    let sky = load_pdk("SKY130A_PDK");
    let gf = load_pdk("GF180MCUD_PDK");
    let inv2 = inverter_module(2, 1, 150);
    let Some(module::Body::Netlist(nl)) = &inv2.body else {
        unreachable!()
    };
    let (mn, mp) = (&nl.devices[0], &nl.devices[1]);
    let nets = id_nets(&["a", "y", "vdd", "vss"]);
    let place = |d: &str, pol, x, y| Place {
        device: d.into(),
        polarity: pol,
        x,
        y,
        instance: String::new(),
    };
    let (p0, p1) = (
        place("MN", Polarity::Nmos, -2000.0, 0.0),
        place("MN", Polarity::Nmos, 3000.0, 0.0),
    );
    let grad_n = Gradient::new(Parameter::Threshold, Polarity::Nmos, 1.0, 0.0, 10.0).unwrap();
    let mut net_names = Names::new(["a", "y", "vdd", "vss", "xmn_f0_gradient_gate"]);
    let mut inst_names = Names::new(["XMN", "XMP", "xmn_f0"]);
    let mut sample = RecordingSample(Vec::new());
    let lines = finger_lines(
        mn,
        &nets,
        &sky,
        &[&p1, &p0],
        &grad_n,
        &mut net_names,
        &mut inst_names,
        Some(&mut sample),
        "dut/MN",
    )
    .unwrap();
    assert_eq!(
        lines[0],
        "XMN_f0_1 y XMN_f0_1_gradient_gate vss vss sky130_fd_pr__nfet_01v8 w=0.42 l=0.15 \
         nf=1 m=1 ad=0.0588 pd=0.7 as=0.1113 ps=1.37 mult=1 mm_vth0={ledare_sign*ledare_mm_0}"
    );
    assert_eq!(
        lines[1],
        "VXMN_f0_1_gradient a XMN_f0_1_gradient_gate DC -2e-05"
    );
    assert_eq!(lines[3], "VXMN_f1_gradient a XMN_f1_gradient_gate DC 3e-05");
    assert_eq!(sample.0.len(), 2);

    let pm_place = place("MP", Polarity::Pmos, 2e5, 5000.0);
    let grad_p = Gradient::new(Parameter::Threshold, Polarity::Pmos, 0.0, 1.0, 10.0).unwrap();
    let p_lines = finger_lines(
        mp,
        &nets,
        &gf,
        &[&pm_place],
        &grad_p,
        &mut Names::default(),
        &mut Names::default(),
        None,
        "",
    )
    .unwrap();
    assert_eq!(
        p_lines[1],
        "VXMP_f0_gradient a XMP_f0_gradient_gate DC -5e-05"
    );
    let grad_cf = Gradient::new(Parameter::CurrentFactor, Polarity::Pmos, 1.0, 0.0, 10.0).unwrap();
    let cf_lines = finger_lines(
        mp,
        &nets,
        &sky,
        &[&pm_place],
        &grad_cf,
        &mut Names::default(),
        &mut Names::default(),
        None,
        "",
    )
    .unwrap();
    assert!(
        cf_lines[0].contains("w=1.26 l=0.15 nf=1 m=0.998 ") && cf_lines[0].ends_with(" mult=1")
    );

    assert_eq!(
        finger_lines(
            mn,
            &nets,
            &sky,
            &[&p0],
            &grad_n,
            &mut Names::default(),
            &mut Names::default(),
            None,
            ""
        )
        .unwrap_err(),
        "MN has 2 fingers in the schematic, but 1 places"
    );
    assert_eq!(
        finger_lines(
            mp,
            &nets,
            &sky,
            &[&p0],
            &grad_n,
            &mut Names::default(),
            &mut Names::default(),
            None,
            ""
        )
        .unwrap_err(),
        "MP is PMOS, but not its places"
    );

    let collide = Package {
        modules: vec![
            Module {
                name: "Inv".into(),
                ..Default::default()
            },
            Module {
                name: "inv".into(),
                ..Default::default()
            },
        ],
        ..Default::default()
    };
    assert_eq!(
        subckt_names(&collide).unwrap_err(),
        "modules Inv and inv are both subcircuit 'inv', or differ only in case, which SPICE does not distinguish"
    );
    assert_eq!(
        subcircuits(
            &Package {
                modules: vec![Module {
                    name: "tb".into(),
                    kind: EnumValue::Known(module::Kind::TESTBENCH),
                    ..Default::default()
                }],
                ..Default::default()
            },
            &sky
        )
        .unwrap_err(),
        "tb cannot be manufactured"
    );
    let mut gnd_pkg = inverter_pkg(1, 1, 150);
    if let Some(module::Body::Netlist(n)) = &mut gnd_pkg.modules[0].body {
        n.nets.push("gnd".into());
    }
    assert!(
        subcircuits(&gnd_pkg, &sky)
            .unwrap_err()
            .contains("global ground")
    );
    let mut case_pkg = inverter_pkg(1, 1, 150);
    if let Some(module::Body::Netlist(n)) = &mut case_pkg.modules[0].body {
        n.nets.push("VDD".into());
    }
    assert!(
        subcircuits(&case_pkg, &sky)
            .unwrap_err()
            .contains("differ only in case")
    );

    let mut hier = inverter_pkg(1, 1, 150);
    hier.modules.push(Module {
        name: "buf".into(),
        kind: EnumValue::Known(module::Kind::MANUFACTURABLE),
        ports: ["a", "y", "vdd", "vss"].into_iter().map(port).collect(),
        body: Some(module::Body::Netlist(Box::new(Netlist {
            nets: ["a", "y", "vdd", "vss"]
                .into_iter()
                .map(Into::into)
                .collect(),
            instances: vec![Instance {
                name: "U1".into(),
                module: "inverter".into(),
                connections: ["a", "y", "vdd", "vss"]
                    .into_iter()
                    .map(|p| Connection {
                        port: p.into(),
                        net: p.into(),
                        ..Default::default()
                    })
                    .collect(),
                ..Default::default()
            }],
            ..Default::default()
        }))),
        ..Default::default()
    });
    assert!(
        subcircuits(&hier, &sky)
            .unwrap()
            .contains(".subckt buf a y vdd vss\nXU1 a y vdd vss inverter\n.ends buf\n")
    );
    let ext_pkg = Package {
        modules: vec![Module {
            name: "ext".into(),
            kind: EnumValue::Known(module::Kind::MANUFACTURABLE),
            body: Some(module::Body::ExternalSpice(Box::new(ExternalSpice {
                subckt: "ext".into(),
                spice: ".subckt ext a\n.ends\n".into(),
                ..Default::default()
            }))),
            ..Default::default()
        }],
        ..Default::default()
    };
    assert!(subcircuits(&ext_pkg, &sky).is_err());
}

#[test]
fn check_nets_and_check_subckt_refusals_exact_words() {
    let sky = load_pdk("SKY130A_PDK");
    for (bad_net, expected) in [
        (
            "temper",
            "inverter: ngspice crashes on a net named 'temper', which it reads as an expression's temperature; rename it",
        ),
        (
            "TEMPER",
            "inverter: ngspice crashes on a net named 'TEMPER', which it reads as an expression's temperature; rename it",
        ),
        (
            "Temper",
            "inverter: ngspice crashes on a net named 'Temper', which it reads as an expression's temperature; rename it",
        ),
        (
            "XMN.d",
            "inverter: the net 'XMN.d' is named as a node inside XMN, which ngspice would join it to; rename it",
        ),
        (
            "xmp.b",
            "inverter: the net 'xmp.b' is named as a node inside XMP, which ngspice would join it to; rename it",
        ),
    ] {
        let mut pkg = inverter_pkg(1, 1, 150);
        if let Some(module::Body::Netlist(n)) = &mut pkg.modules[0].body {
            n.nets.push(bad_net.into());
        }
        assert_eq!(subcircuits(&pkg, &sky).unwrap_err(), expected);
    }
    // Dotted instance prefix refusal on a subcircuit instance `Xdut`.
    let lines = vec![
        "Xdut in out vdd 0 inverter".to_string(),
        "VVIN in 0 DC 0.9".to_string(),
    ];
    for (bad_net, expected) in [
        (
            "Xdut.y",
            "tb: the net 'Xdut.y' is named as a node inside Xdut, which ngspice would join it to; rename it",
        ),
        (
            "XDUT.y",
            "tb: the net 'XDUT.y' is named as a node inside Xdut, which ngspice would join it to; rename it",
        ),
        (
            "xdut.xmn.d",
            "tb: the net 'xdut.xmn.d' is named as a node inside Xdut, which ngspice would join it to; rename it",
        ),
    ] {
        assert_eq!(check_nets("tb", [bad_net], &lines).unwrap_err(), expected);
    }
    for ok_net in [
        "temper.x", "x.temper", "tempera", "dut.y", "Xdut", "y.Xdut", "Xdut_y", "VVIN.p", "MN.d",
    ] {
        assert!(
            check_nets("tb", [ok_net], &lines).is_ok(),
            "{ok_net} should pass"
        );
    }

    for name in ["temper", "TEMPER", "gnd", "GND", "0"] {
        let mut pkg = inverter_pkg(1, 1, 150);
        pkg.modules[0].name = name.into();
        let err = subcircuits(&pkg, &sky).unwrap_err();
        assert!(
            err.starts_with(&format!("{name}: its subcircuit is named '{name}', "))
                && err.ends_with("; rename it"),
            "unexpected error for {name}: {err}"
        );
    }
    for ok_name in ["tempera", "gnd2"] {
        let mut pkg = inverter_pkg(1, 1, 150);
        pkg.modules[0].name = ok_name.into();
        assert!(
            subcircuits(&pkg, &sky)
                .unwrap()
                .contains(&format!(".subckt {ok_name} "))
        );
    }
}
