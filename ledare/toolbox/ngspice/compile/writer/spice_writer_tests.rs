// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Unit tests for `ledare/toolbox/ngspice/compile/spice_writer.rs` (Steps 4d-1 and 4d-2:
//! schematic and extracted SPICE writing — `Names`, exact `u128`
//! round-half-to-even diffusion geometry, `SourceValue` waveforms and float
//! spelling, exhaustive device kinds, `mosfet_line`, `finger_lines`,
//! `device_units`, `SpiceCache`, `body_of`, `check_subckt`, `check_nets`,
//! `shift_cards`, `module_lines`, `subckt_names`, and `subcircuits`).

use std::collections::HashMap;
use std::sync::Arc;

use crate::body::Body;
use buffa::{EnumValue, Message, MessageField};
use card_format_rust_proto::ledare::toolbox::spice::{CardFormat, card_format};
use circuit_rust_proto::ledare::{
    self as circuit_pb, Connection, CurrentSource, Device, IdealCapacitor, IdealInductor,
    IdealResistor, Instance, Module, Mosfet, Netlist, Package, PdkCapacitor, PdkDiode, PdkResistor,
    PiecewiseLinear, Port, Pulse, Sine, SourceValue, Switch, Vccs, Vcvs, VoltageSource, device,
    module, piecewise_linear, port, source_value,
};
use pdk_rust_proto::ledare::{FlaredSourceDrain, Pdk, SourceDrain};
use runfiles::Runfiles;
use simulation_rust_proto::ledare::toolbox::ngspice::Simulation;

use crate::gradient::{Gradient, Parameter, Place, Polarity};
use crate::process::Process;
use crate::spice_writer::{
    ModuleLinesContext, Names, Sample, SpiceCache, SwitchCards, SwitchControl, UNSAVED_NETS, area,
    body_of, check_nets, device_line, device_units, finger_lines, kept, length, micrometers,
    module_lines, mosfet_line, round_half_to_even_i128, round_half_to_even_u128, saved_nets,
    shift_cards, source_drain, source_value, spice_name, split_threshold, subcircuits,
    subckt_names, switch_band, switch_bands, switch_cards, switch_control, switch_least_width,
};
use crate::stress::{Mosfets, Stressed};

/// The PDK whose descriptor the variable `env_var` names, `<PDK>_PDK`,
/// with its simulator's configuration, which `<PDK>_SIMULATION` names, and
/// its cards' facts, which `<PDK>_SPICE_CARD_FORMAT` names.
fn load_pdk(env_var: &str) -> Process {
    let simulation = env_var.replace("_PDK", "_SIMULATION");
    let cards = env_var.replace("_PDK", "_SPICE_CARD_FORMAT");
    Process::new(
        load_descriptor(env_var),
        crate::process::cards_of(&cards),
        load_simulation(&simulation).stress_subcircuits.is_set(),
    )
}

fn load_simulation(env_var: &str) -> Simulation {
    let r = runfiles::Runfiles::create().expect("runfiles");
    let path = runfiles::rlocation!(r, std::env::var(env_var).expect("env")).expect("path");
    Simulation::decode_from_slice(&std::fs::read(path).expect("read simulation"))
        .expect("decode simulation")
}

fn load_descriptor(env_var: &str) -> Pdk {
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

struct RecordingSample(Vec<(String, String, Vec<i32>)>);

impl Sample for RecordingSample {
    fn params(&mut self, cell: &str, device: &str, indices: &[i32]) -> Result<String, String> {
        self.0.push((cell.into(), device.into(), indices.to_vec()));
        Ok(format!(
            " mm_vth0={{ledare_sign*ledare_mm_{}}}",
            self.0.len() - 1
        ))
    }

    fn deal(
        &mut self,
        _module: &str,
        _body: &Body,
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
    let sim = |unit| CardFormat {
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
            source_drain(&m, &geom, None).unwrap(),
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
            None,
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
        subcircuits(&inverter_pkg(1, 1, 150), &sky, None).unwrap(),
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
            subcircuits(&inverter_pkg(f, m, l), pdk, None)
                .unwrap()
                .contains(needle)
        );
    }
    let mut gf_model = gf.clone();
    gf_model.cards.mosfet_form = EnumValue::Known(card_format::MosfetForm::MODEL);
    assert!(
        subcircuits(&inverter_pkg(1, 1, 150), &gf_model, None)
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

    // A switch is the behavioural source of its law, with no units, so no
    // mismatch, and its control's resistor and source, which hold a node of
    // its own at v(cp, cn); no one card, which its module writes of names
    // that it allocates.
    let switch = |on: f64, off: f64, threshold: f64, width: f64| {
        dev(
            "1",
            device::Kind::Switch(Box::new(Switch {
                a: "a".into(),
                b: "b".into(),
                cp: "c".into(),
                cn: "d".into(),
                on,
                off,
                threshold,
                width,
                ..Default::default()
            })),
        )
    };
    let cards = |device: &Device| {
        let Some(device::Kind::Switch(s)) = &device.kind else {
            unreachable!()
        };
        switch_cards(
            &device.name,
            "B1",
            s,
            ["a", "b", "c", "d"],
            &switch_control("1"),
        )
    };
    let typical = switch(1e3, 1e12, 0.5, 0.1);
    assert_eq!(spice_name(&typical, None).unwrap(), "B1");
    assert_eq!(device_units(&typical).unwrap(), None);
    assert_eq!(
        device_line(&typical, &nets, None).unwrap_err(),
        "switch '1' is three cards, its own and its control's resistor and source, which its \
         module writes (switch_cards)"
    );
    let place = "min(max(0.5 + (v(1#control) - 0.5) / 0.1, 0), 1)";
    assert_eq!(
        cards(&typical).unwrap(),
        SwitchCards {
            resistor: "R1#control 1#control 0 1.0 noisy=0".to_string(),
            source: "G1#control 0 1#control c d 1.0".to_string(),
            switch: format!(
                "B1 a b I = v(a,b) * exp(-27.631021116 + (27.631021116 - 6.907755279) * \
                 {place} * {place} * (3 - 2 * {place}))"
            ),
        }
    );
    // A threshold of many digits in two numbers, of negative logarithms,
    // each sign after an operator folded into it; a threshold of 0 none.
    let place = "min(max(0.5 + (v(1#control) + 999999.1234 + 5.6789e-05) / 0.2, 0), 1)";
    assert_eq!(
        cards(&switch(1e-6, 0.5, -999999.123456789, 0.2))
            .unwrap()
            .switch,
        format!(
            "B1 a b I = v(a,b) * exp(0.69314718056 + (-0.69314718056 + 13.815510558) * \
             {place} * {place} * (3 - 2 * {place}))"
        )
    );
    let place = "min(max(0.5 + v(1#control) / 1e-09, 0), 1)";
    assert_eq!(
        cards(&switch(0.5, 1.0, 0.0, 1e-9)).unwrap().switch,
        format!(
            "B1 a b I = v(a,b) * exp(0.0 + (0.0 + 0.69314718056) * \
             {place} * {place} * (3 - 2 * {place}))"
        )
    );
    // Values outside their bounds are refused, naming the switch, in the
    // validators' words: the deck compiler validates no circuit else.
    assert_eq!(
        cards(&switch(1e3, 1e12, 0.5, 2e6)).unwrap_err(),
        "switch '1': width must be from 1e-9 V to 1e6 V, got 2000000.0"
    );
    assert_eq!(
        cards(&switch(0.0, f64::NAN, 0.5, 0.1)).unwrap_err(),
        "switch '1': off resistance must be finite, got nan"
    );
    assert_eq!(
        cards(&switch(1e3, 1.5e3, 2e6, 1e-3)).unwrap_err(),
        "switch '1': off resistance must be at least twice the on resistance, got 1500.0 \
         and 1000.0; switch '1': threshold must be within 1e6 V of 0, got 2000000.0; \
         switch '1': width must be at least 1e-9 of the threshold's magnitude, got 0.001 \
         for a threshold of 2000000.0"
    );
    // A band that the circuit's bounds take is written whatever its
    // width; a deck refuses one too narrow for its tolerance
    // (`switch_bands`).
    assert!(cards(&switch(1e3, 1e12, -3.3, 3.3e-9)).is_ok());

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
    // The used names and the allocated ones fold alike, ASCII alone: a
    // Kelvin sign is no `k`, so a used `XK` is taken again as `XK_1`.
    let mut kelvin = Names::new(["X\u{212A}"]);
    assert_eq!(kelvin.alloc("X\u{212A}"), "X\u{212A}_1");
    assert_eq!(kelvin.alloc("Xk"), "Xk");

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
    // A PMOS's gate is raised, as an NMOS's is lowered: its finger takes
    // the gate of its own source (netlister.py's words of it, on main).
    assert!(
        p_lines[0].starts_with("XMP_f0 y XMP_f0_gradient_gate vdd vdd "),
        "{}",
        p_lines[0]
    );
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
            &sky,
            None,
        )
        .unwrap_err(),
        "tb cannot be manufactured"
    );
    let mut gnd_pkg = inverter_pkg(1, 1, 150);
    if let Some(module::Body::Netlist(n)) = &mut gnd_pkg.modules[0].body {
        n.nets.push("gnd".into());
    }
    assert!(
        subcircuits(&gnd_pkg, &sky, None)
            .unwrap_err()
            .contains("global ground")
    );
    let mut case_pkg = inverter_pkg(1, 1, 150);
    if let Some(module::Body::Netlist(n)) = &mut case_pkg.modules[0].body {
        n.nets.push("VDD".into());
    }
    assert!(
        subcircuits(&case_pkg, &sky, None)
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
        subcircuits(&hier, &sky, None)
            .unwrap()
            .contains(".subckt buf a y vdd vss\nXU1 a y vdd vss inverter\n.ends buf\n")
    );
    let ext_pkg = Package {
        modules: vec![Module {
            name: "ext".into(),
            kind: EnumValue::Known(module::Kind::MANUFACTURABLE),
            ports: vec![port("a")],
            body: Some(module::Body::Cards(Box::new(circuit_cards_testing::cards(
                "",
            )))),
            ..Default::default()
        }],
        ..Default::default()
    };
    let mut cache = SpiceCache::new();
    assert_eq!(
        subcircuits(&ext_pkg, &sky, Some(&mut cache)).unwrap(),
        ".subckt ext a\n.ends\n"
    );
    assert_eq!(cache.misses(), 1);
    assert_eq!(
        subcircuits(&ext_pkg, &sky, Some(&mut cache)).unwrap(),
        ".subckt ext a\n.ends\n"
    );
    assert_eq!(cache.hits(), 1);
}

/// Replaces `ledare/sim/compile/compare_test.py::test_subcircuits_compares_pre_and_post_layout_fixtures_and_catches_diffs`
/// (line 2305): `spice_writer::subcircuits` on a mixed 3-level hierarchy
/// (`grandparent_dut` schematic -> `parent_dut` schematic -> `inv_extracted`
/// extracted child) emits exact subcircuit text preserving referenced names in
/// module order.
#[test]
fn subcircuits_mixed_hierarchy_with_extracted_child() {
    let sky = load_pdk("SKY130A_PDK");
    let cell = sky
        .device_classes
        .iter()
        .find(|c| c.name == "core")
        .expect("core class")
        .nmos
        .cell
        .clone();
    let ext_spice =
        format!(".subckt inv_extracted a y vss\nX0 y a vss vss {cell} w=0.42 l=0.15\n.ends\n");
    let inv_extracted = Module {
        name: "inv_extracted".into(),
        kind: EnumValue::Known(module::Kind::MANUFACTURABLE),
        ports: ["a", "y", "vss"].into_iter().map(port).collect(),
        body: Some(module::Body::Cards(Box::new(circuit_cards_testing::cards(
            &ext_spice,
        )))),
        ..Default::default()
    };
    let wire_conns = |names: &[&str]| {
        names
            .iter()
            .map(|p| Connection {
                port: (*p).into(),
                net: (*p).into(),
                ..Default::default()
            })
            .collect()
    };
    let parent_dut = Module {
        name: "parent_dut".into(),
        kind: EnumValue::Known(module::Kind::MANUFACTURABLE),
        ports: ["a", "y", "vss"].into_iter().map(port).collect(),
        body: Some(module::Body::Netlist(Box::new(Netlist {
            nets: ["a", "y", "vss"].into_iter().map(Into::into).collect(),
            instances: vec![Instance {
                name: "XCHILD".into(),
                module: "inv_extracted".into(),
                connections: wire_conns(&["a", "y", "vss"]),
                ..Default::default()
            }],
            ..Default::default()
        }))),
        ..Default::default()
    };
    let grandparent_dut = Module {
        name: "grandparent_dut".into(),
        kind: EnumValue::Known(module::Kind::MANUFACTURABLE),
        ports: ["a", "y", "vss"].into_iter().map(port).collect(),
        body: Some(module::Body::Netlist(Box::new(Netlist {
            nets: ["a", "y", "vss"].into_iter().map(Into::into).collect(),
            instances: vec![Instance {
                name: "XP".into(),
                module: "parent_dut".into(),
                connections: wire_conns(&["a", "y", "vss"]),
                ..Default::default()
            }],
            ..Default::default()
        }))),
        ..Default::default()
    };
    let pkg = Package {
        top: "grandparent_dut".into(),
        modules: vec![inv_extracted, parent_dut, grandparent_dut],
        ..Default::default()
    };
    let expected = format!(
        ".subckt inv_extracted a y vss\n\
         X0 y a vss vss {cell} w=0.42 l=0.15\n\
         .ends\n\
         \n\
         .subckt parent_dut a y vss\n\
         XXCHILD a y vss inv_extracted\n\
         .ends parent_dut\n\
         \n\
         .subckt grandparent_dut a y vss\n\
         XXP a y vss parent_dut\n\
         .ends grandparent_dut\n"
    );

    let mut cache = SpiceCache::new();
    assert_eq!(subcircuits(&pkg, &sky, Some(&mut cache)).unwrap(), expected);
    assert_eq!(cache.misses(), 1);
    assert_eq!(subcircuits(&pkg, &sky, Some(&mut cache)).unwrap(), expected);
    assert_eq!(cache.hits(), 1);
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
        assert_eq!(subcircuits(&pkg, &sky, None).unwrap_err(), expected);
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
        let err = subcircuits(&pkg, &sky, None).unwrap_err();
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
            subcircuits(&pkg, &sky, None)
                .unwrap()
                .contains(&format!(".subckt {ok_name} "))
        );
    }
}

struct FixedSample;

impl Sample for FixedSample {
    fn params(&mut self, _cell: &str, _device: &str, _indices: &[i32]) -> Result<String, String> {
        Ok(String::new())
    }

    fn deal(
        &mut self,
        module: &str,
        written: &Body,
        cards: &mut [Vec<String>],
        prefix: &str,
    ) -> Result<(), String> {
        for (card, words) in written.cards().zip(cards.iter_mut()) {
            if card.name() == Some("X0") {
                words.push(format!("mm_dealt={prefix}{module}"));
            }
        }
        Ok(())
    }
}

fn mk_place(device: &str, polarity: Polarity, x: f64, y: f64) -> Place {
    Place {
        device: device.into(),
        polarity,
        x,
        y,
        instance: String::new(),
    }
}

/// A module of cards, `name`, of the card lines of `text`, its ports `a`,
/// `y`, `vdd` and `vss`.
fn ext_module(name: &str, text: &str) -> Module {
    ext_module_of(name, &["a", "y", "vdd", "vss"], text)
}

/// A module of cards, `name`, of the card lines of `text` and of `ports`.
fn ext_module_of(name: &str, ports: &[&str], text: &str) -> Module {
    Module {
        name: name.into(),
        kind: EnumValue::Known(module::Kind::MANUFACTURABLE),
        ports: ports.iter().copied().map(port).collect(),
        body: Some(module::Body::Cards(Box::new(circuit_cards_testing::cards(
            text,
        )))),
        ..Default::default()
    }
}

#[test]
fn spice_cache_hits_misses_lru_eviction_and_never_caches_errors() {
    let gf = load_pdk("GF180MCUD_PDK");
    let sky = load_pdk("SKY130A_PDK");
    let text = "X0 y a vss vss nfet_03v3 w=1e-6 l=2.8e-7";
    let inverter = ext_module("inverter", text);
    let other = ext_module("other", text);

    let mut cache = SpiceCache::with_capacity(2);
    assert!(cache.is_empty());

    let first = cache.body(&inverter, Some(&gf)).unwrap();
    assert_eq!((cache.hits(), cache.misses(), cache.len()), (0, 1, 1));
    let second = cache.body(&inverter, Some(&gf)).unwrap();
    assert!(Arc::ptr_eq(&first, &second));
    assert_eq!((cache.hits(), cache.misses(), cache.len()), (1, 1, 1));

    // Different module name misses.
    let found = cache.body(&other, Some(&gf)).unwrap();
    assert!(!Arc::ptr_eq(&first, &found));
    assert_eq!((cache.hits(), cache.misses(), cache.len()), (1, 2, 2));

    // Touch `inverter` so `other` becomes LRU, then insert a third module:
    // `other` is evicted while `inverter` remains cached.
    let touched = cache.body(&inverter, Some(&gf)).unwrap();
    assert!(Arc::ptr_eq(&first, &touched));
    let sky_module = ext_module(
        "inv_sky",
        "X0 y a vss vss sky130_fd_pr__nfet_01v8 w=0.42 l=0.15",
    );
    let _third = cache.body(&sky_module, Some(&sky)).unwrap();
    assert_eq!(cache.len(), 2);
    assert!(Arc::ptr_eq(
        &first,
        &cache.body(&inverter, Some(&gf)).unwrap()
    ));
    let misses_before = cache.misses();
    let _reloaded = cache.body(&other, Some(&gf)).unwrap();
    assert_eq!(cache.misses(), misses_before + 1);

    // Different PDK vocabulary misses and refuses GF180 cell under SKY130A;
    // refusals are never cached.
    let mut err_cache = SpiceCache::new();
    let refused = ext_module("inverter", &format!("{text}\nR0 a y 1k"));
    for _ in 0..2 {
        assert!(err_cache.body(&refused, Some(&gf)).is_err());
        assert!(err_cache.body(&inverter, Some(&sky)).is_err());
    }
    assert!(err_cache.is_empty());
    assert_eq!(err_cache.hits(), 0);
    assert_eq!(err_cache.misses(), 4);
    // A cell's card of no module of cards is refused.
    assert_eq!(
        body_of(&inverter_pkg(1, 1, 150).modules[0], Some(&sky), None).unwrap_err(),
        "inverter isn't a module of cards"
    );
}

#[test]
fn module_lines_golden_sky130_and_top_refusals() {
    let sky = load_pdk("SKY130A_PDK");
    let inv = inverter_pkg(1, 1, 150).modules.remove(0);
    let tb = Module {
        name: "inverter_tb".into(),
        kind: EnumValue::Known(module::Kind::TESTBENCH),
        ports: vec![Port {
            name: "gnd".into(),
            role: EnumValue::Known(port::Role::GROUND),
            ..Default::default()
        }],
        body: Some(module::Body::Netlist(Box::new(Netlist {
            nets: ["in", "out", "vdd", "gnd"]
                .into_iter()
                .map(Into::into)
                .collect(),
            instances: vec![Instance {
                name: "dut".into(),
                module: "inverter".into(),
                connections: [("a", "in"), ("y", "out"), ("vdd", "vdd"), ("vss", "gnd")]
                    .into_iter()
                    .map(|(p, n)| Connection {
                        port: p.into(),
                        net: n.into(),
                        ..Default::default()
                    })
                    .collect(),
                ..Default::default()
            }],
            devices: vec![
                Device {
                    name: "VDD".into(),
                    kind: Some(device::Kind::VoltageSource(Box::new(VoltageSource {
                        p: "vdd".into(),
                        n: "gnd".into(),
                        value: MessageField::some(SourceValue {
                            dc: 1.8,
                            ..Default::default()
                        }),
                        ..Default::default()
                    }))),
                    ..Default::default()
                },
                Device {
                    name: "VIN".into(),
                    kind: Some(device::Kind::VoltageSource(Box::new(VoltageSource {
                        p: "in".into(),
                        n: "gnd".into(),
                        value: MessageField::some(SourceValue {
                            dc: 0.0,
                            ac_magnitude: 1.0,
                            ..Default::default()
                        }),
                        ..Default::default()
                    }))),
                    ..Default::default()
                },
            ],
            ..Default::default()
        }))),
        ..Default::default()
    };
    let pkg = Package {
        top: "inverter_tb".into(),
        modules: vec![inv.clone(), tb.clone()],
        ..Default::default()
    };
    let ports: HashMap<String, Vec<String>> = pkg
        .modules
        .iter()
        .map(|m| {
            (
                m.name.clone(),
                m.ports.iter().map(|p| p.name.clone()).collect(),
            )
        })
        .collect();
    let subckts = subckt_names(&pkg).unwrap();

    let mut counted = HashMap::new();
    let mut ctx = ModuleLinesContext {
        counted: Some(&mut counted),
        ..Default::default()
    };
    let sub_lines = module_lines(&inv, Some(&sky), &ports, &subckts, false, &mut ctx).unwrap();
    let top_lines = module_lines(&tb, Some(&sky), &ports, &subckts, true, &mut ctx).unwrap();
    let full = format!("{}\n\n{}\n", sub_lines.join("\n"), top_lines.join("\n"));
    assert_eq!(
        full,
        ".subckt inverter a y vdd vss\n\
         XMN y a vss vss sky130_fd_pr__nfet_01v8 w=0.42 l=0.15 nf=1 m=1 ad=0.1113 pd=1.37 as=0.1113 ps=1.37 mult=1\n\
         XMP y a vdd vdd sky130_fd_pr__pfet_01v8 w=1.26 l=0.15 nf=1 m=1 ad=0.3339 pd=3.05 as=0.3339 ps=3.05 mult=1\n\
         .ends inverter\n\n\
         * testbench inverter_tb\n\
         Xdut in out vdd 0 inverter\n\
         VVDD vdd 0 DC 1.8\n\
         VVIN in 0 DC 0.0 AC 1.0 0.0\n"
    );
    assert_eq!(
        counted["inverter"],
        Mosfets {
            instances: 2,
            fingers: 0
        }
    );
    assert_eq!(
        counted["inverter_tb"],
        Mosfets {
            instances: 0,
            fingers: 0
        }
    );

    // Top module refusals.
    let mut empty_ctx = ModuleLinesContext::default();
    assert_eq!(
        module_lines(&inv, Some(&sky), &ports, &subckts, true, &mut empty_ctx).unwrap_err(),
        "top module inverter is not a testbench"
    );
    let mut no_gnd = tb.clone();
    no_gnd.ports.clear();
    assert_eq!(
        module_lines(&no_gnd, Some(&sky), &ports, &subckts, true, &mut empty_ctx).unwrap_err(),
        "inverter_tb: SPICE treats a net named 'gnd' as global ground; rename it (e.g. vss)"
    );
    let no_gnd_clean = Module {
        name: "tb_clean".into(),
        kind: EnumValue::Known(module::Kind::TESTBENCH),
        ..Default::default()
    };
    assert_eq!(
        module_lines(
            &no_gnd_clean,
            Some(&sky),
            &ports,
            &subckts,
            true,
            &mut empty_ctx
        )
        .unwrap_err(),
        "testbench tb_clean must have one GROUND port"
    );
    let ext = ext_module("inverter", "");
    assert_eq!(
        module_lines(&ext, Some(&sky), &ports, &subckts, true, &mut empty_ctx).unwrap_err(),
        "the top module cannot be a module of cards"
    );

    // Schematic gradient with unknown MOSFET place is refused.
    let grad = Gradient::new(Parameter::Threshold, Polarity::Nmos, 1.0, 0.0, 10.0).unwrap();
    let bad_places = [
        mk_place("MN", Polarity::Nmos, 0.0, 0.0),
        mk_place("MP", Polarity::Pmos, 0.0, 0.0),
        mk_place("M9", Polarity::Nmos, 0.0, 0.0),
    ];
    let mut gctx = ModuleLinesContext {
        fingers: Some(&bad_places),
        gradient: Some(&grad),
        ..Default::default()
    };
    assert_eq!(
        module_lines(&inv, Some(&sky), &ports, &subckts, false, &mut gctx).unwrap_err(),
        "inverter has no MOSFET M9, which have places"
    );
}

#[test]
fn module_lines_cards_stress_gradient_sample_and_all_refusals() {
    let gf = load_pdk("GF180MCUD_PDK");
    let sky = load_pdk("SKY130A_PDK");
    let ports = HashMap::new();
    let subckts = HashMap::new();

    let finger = "X0 y a vss vss nfet_03v3 w=1e-6 l=2.8e-7 sa=3e-7 sb=4.4e-7";
    let diode = "D1 vss y diode_nd2ps_03v3 pj=4u area=1p";
    let run_gf = |body: &[&str], pins: &[&str], scale: Option<f64>| {
        let m = ext_module_of("inverter", pins, &body.join("\n"));
        let mut stressed = Vec::new();
        let mut counted = HashMap::new();
        let mut ctx = ModuleLinesContext {
            stress_scale: scale,
            stressed: Some(&mut stressed),
            counted: Some(&mut counted),
            ..Default::default()
        };
        module_lines(&m, Some(&gf), &ports, &subckts, false, &mut ctx)
            .map(|out| (out, stressed, counted))
    };
    let pins = ["a", "y", "vdd", "vss"];

    // Valid extracted GF180MCU with stress applied, diode preserved.
    let (out, stressed, counted) =
        run_gf(&[finger, diode, "C0 y vss 1f"], &pins, Some(0.5)).unwrap();
    let joined = out.join("\n");
    assert_eq!(
        joined,
        format!(
            ".subckt inverter a y vdd vss\n{finger} ledare_stress=0.5\n{diode}\nC0 y vss 1f\n.ends"
        )
    );
    assert_eq!(
        stressed,
        vec![Stressed {
            module: "inverter".into(),
            instances: 1,
            scaled: 1,
            scales: vec![0.5],
        }]
    );
    assert_eq!(
        counted["inverter"],
        Mosfets {
            instances: 1,
            fingers: 1
        }
    );

    // Missing stress scale on GF180MCU is refused (and via `subcircuits` too).
    let no_scale_err = run_gf(&[finger], &pins, None).unwrap_err();
    assert!(
        no_scale_err.starts_with("inverter: X0 is an instance ")
            && no_scale_err.contains("without a scale"),
        "unexpected error: {no_scale_err}"
    );
    let gf_ext_pkg = Package {
        modules: vec![ext_module("inverter", finger)],
        ..Default::default()
    };
    assert_eq!(
        subcircuits(&gf_ext_pkg, &gf, None).unwrap_err(),
        no_scale_err
    );

    // A module of cards named as a MOSFET class's cell.
    let cell_subckt = ext_module("nfet_03v3", finger);
    assert!(
        module_lines(
            &cell_subckt,
            Some(&gf),
            &ports,
            &subckts,
            false,
            &mut ModuleLinesContext {
                stress_scale: Some(1.0),
                ..Default::default()
            }
        )
        .unwrap_err()
        .contains("define nfet_03v3")
    );
    // Stress scale on SKY130A (no `stress_subcircuits`) is refused.
    let sky_ext = ext_module(
        "inverter",
        "X0 y a vss vss sky130_fd_pr__nfet_01v8 w=1 l=0.15",
    );
    assert!(
        module_lines(
            &sky_ext,
            Some(&sky),
            &ports,
            &subckts,
            false,
            &mut ModuleLinesContext {
                stress_scale: Some(1.0),
                ..Default::default()
            }
        )
        .unwrap_err()
        .contains("take none")
    );

    // Every refusal of a card that ngspice would read otherwise, from
    // `cards_ngspice_test.py`'s.
    let too_many_digits = format!("C0 y vss {}f", "1".repeat(22));
    let double_stress = format!("{finger} ledare_stress=1 LEDARE_STRESS=0");
    let own_stress = format!("{finger} ledare_stress=0.5");
    let stress_on = format!("{finger} ledare_stress_on=0");
    let stress_dvth0 = format!("{finger} ledare_stress_dvth0=0");
    let stress_mulu0 = format!("{finger} ledare_stress_mulu0=1");
    let nf_one = format!("{finger} nf=1");
    let m_two = format!("{finger} m=2");
    let par_two = format!("{finger} par=2");
    let res_card = "X0 a y vss ppolyf_u_1k r_width=1u r_length=10u";
    for (lines, needle) in [
        (vec![double_stress.as_str()], "netlister's own"),
        (vec![own_stress.as_str()], "netlister's own"),
        (vec![stress_on.as_str()], "netlister's own"),
        (vec![stress_dvth0.as_str()], "netlister's own"),
        (vec![stress_mulu0.as_str()], "netlister's own"),
        (vec![nf_one.as_str()], "gives nf"),
        (vec![m_two.as_str()], "gives m"),
        (vec!["X0 y a vss vss nfet w=1e-6"], "one of the PDK's cells"),
        (vec![par_two.as_str()], "gives par"),
        (vec!["X0 y vss ppolyf_u_1k r_w=1e-6"], "gives r_w"),
        (vec!["D1 vss y diode area=1p"], "diodes' models"),
        (vec!["D1 vss y diode_nd2ps_03v3 m=2"], "gives m"),
        (vec![finger, "R0 x0.d y 1000"], "inside X0"),
        (vec![finger, "R0 X0.d y 1000"], "inside X0"),
        (vec![res_card, "R0 x0.11 y 1000"], "inside X0"),
        (vec!["R0 a temper 1000"], "temperature"),
        (vec!["R0 a TEMPER 1000"], "temperature"),
        (vec!["C0 y vss 0e309"], "isn't a number"),
        (vec!["C0 y vss 100e-310"], "isn't a number"),
        (vec!["C0 y vss 1e-100f"], "isn't a number"),
        (vec![too_many_digits.as_str()], "isn't a number"),
        (vec!["C0 y vss 1.5E-3f"], "isn't a number"),
        (vec!["C0 y vss 1k"], "isn't a number"),
        (vec!["R0 a y 1k"], "isn't a number"),
        (vec!["R0 a y 1f"], "suffix"),
        (vec!["R0 a y 0.0001"], "resistance below"),
        (vec!["R0 a y$ 1000"], "outside the grammar"),
    ] {
        let err = run_gf(&lines, &pins, Some(1.0)).unwrap_err();
        assert!(
            err.starts_with("inverter: ") && err.contains(needle),
            "expected {needle:?} in {err:?} for {lines:?}"
        );
    }
    assert!(
        run_gf(&["R0 a y 1000"], &["a", "y", "vdd", "temper"], Some(1.0))
            .unwrap_err()
            .contains("temperature")
    );
    for reserved in ["temper", "TEMPER", "gnd", "GND"] {
        let bad = ext_module(reserved, "R0 a y 1000");
        let err = module_lines(
            &bad,
            Some(&sky),
            &ports,
            &subckts,
            false,
            &mut ModuleLinesContext::default(),
        )
        .unwrap_err();
        assert!(
            err.starts_with(&format!("{reserved}: its subcircuit is named '{reserved}'")),
            "unexpected reserved subcircuit error for {reserved}: {err}"
        );
    }

    // `shift_cards`: threshold + collision avoidance + current factor + Sample::deal.
    let ext_shift = ext_module(
        "inverter",
        "X0 x0_gradient_gate a vss vss sky130_fd_pr__nfet_01v8 w=0.42 l=0.15\n\
         X1 vdd.t2 a.t0 y.t1 vdd.t1 sky130_fd_pr__pfet_01v8 w=1.26 l=0.15\n\
         R0 x0_gradient_gate y 1.0\n\
         C0 X0_gradient_gate_1 vss 1f\n\
         R1 vX0_gradient vss 1.8",
    );
    let places = [
        Place {
            device: "MN".into(),
            polarity: Polarity::Nmos,
            x: 1000.0,
            y: 0.0,
            instance: "X0".into(),
        },
        Place {
            device: "MP".into(),
            polarity: Polarity::Pmos,
            x: -1e5,
            y: 0.0,
            instance: "X1".into(),
        },
    ];
    let grad_vth = Gradient::new(Parameter::Threshold, Polarity::Nmos, 1.0, 0.0, 10.0).unwrap();
    let mut sample = FixedSample;
    let shifted_out = module_lines(
        &ext_shift,
        Some(&sky),
        &ports,
        &subckts,
        false,
        &mut ModuleLinesContext {
            fingers: Some(&places),
            gradient: Some(&grad_vth),
            mismatch: Some(&mut sample),
            path: "dut",
            ..Default::default()
        },
    )
    .unwrap()
    .join("\n");
    assert!(shifted_out.contains(
        "X0 x0_gradient_gate X0_gradient_gate_2 vss vss sky130_fd_pr__nfet_01v8 w=0.42 l=0.15 mm_dealt=dut/inverter\n\
         VX0_gradient_1 a X0_gradient_gate_2 DC 1e-05\n"
    ));
    let grad_cf = Gradient::new(Parameter::CurrentFactor, Polarity::Pmos, 1.0, 0.0, 10.0).unwrap();
    let cf_out = module_lines(
        &ext_shift,
        Some(&sky),
        &ports,
        &subckts,
        false,
        &mut ModuleLinesContext {
            fingers: Some(&places),
            gradient: Some(&grad_cf),
            ..Default::default()
        },
    )
    .unwrap()
    .join("\n");
    assert!(
        cf_out.contains("X1 vdd.t2 a.t0 y.t1 vdd.t1 sky130_fd_pr__pfet_01v8 w=1.26 l=0.15 m=1.001")
    );

    // `shift_cards` refusals: missing device and non-MOSFET card.
    let written = body_of(&ext_module("inverter", "R0 a y 1000"), Some(&sky), None).unwrap();
    let mut cards: Vec<Vec<String>> = written.cards().map(|c| c.words.clone()).collect();
    let mut after = HashMap::new();
    let bad_dev = [Place {
        device: "MN".into(),
        polarity: Polarity::Nmos,
        x: 0.0,
        y: 0.0,
        instance: "X7".into(),
    }];
    assert_eq!(
        shift_cards(
            "inverter", &written, &mut cards, &mut after, &bad_dev, &grad_vth
        )
        .unwrap_err(),
        "inverter has no device X7, which have places"
    );
    let non_mos = [Place {
        device: "R0".into(),
        polarity: Polarity::Nmos,
        x: 0.0,
        y: 0.0,
        instance: "R0".into(),
    }];
    assert_eq!(
        shift_cards(
            "inverter", &written, &mut cards, &mut after, &non_mos, &grad_vth
        )
        .unwrap_err(),
        "inverter: R0 is no MOSFET's instance"
    );
}

#[test]
fn a_switchs_threshold_is_its_literal_in_two_numbers_that_ngspice_keeps() {
    // Its first ten significant digits, and the rest, each a number that
    // ngspice's eleven digits keep; none of a literal of ten or fewer.
    for (threshold, high, low) in [
        (0.0, "0.0", "0.0"),
        (-0.0, "0.0", "0.0"),
        (0.5, "0.5", "0.0"),
        (-3.3, "-3.3", "0.0"),
        (1e6, "1000000.0", "0.0"),
        (-1e6, "-1000000.0", "0.0"),
        (std::f64::consts::PI, "3.141592653", "5.89793e-10"),
        (1.0 / 3.0, "0.3333333333", "3.33333e-11"),
        (-13.123567987675, "-13.12356798", "-7.675e-09"),
        (-999999.123456789, "-999999.1234", "-5.6789e-05"),
        (1.0000000000000002, "1.0", "2e-16"),
        (1234567890.5, "1234567890.0", "0.5"),
        (1.2345678901234e-300, "1.23456789e-300", "1.234e-310"),
    ] {
        let (h, l) = split_threshold(threshold);
        assert_eq!(
            (ledare_literals::float(h), ledare_literals::float(l)),
            (high.to_string(), low.to_string()),
            "{threshold}"
        );
    }
    // Both numbers' digits are the literal's own, ten at most and seven at
    // most, of one sign: across magnitudes and digits, of every length.
    let mut state = 0x9e37_79b9_7f4a_7c15u64;
    for _ in 0..20_000 {
        state ^= state << 13;
        state ^= state >> 7;
        state ^= state << 17;
        let threshold = f64::from_bits(state);
        if !threshold.is_finite() {
            continue;
        }
        let (high, low) = split_threshold(threshold);
        let digits = |x: f64| {
            let written = format!("{x:e}");
            let (mantissa, _) = written.split_once('e').unwrap();
            mantissa.chars().filter(char::is_ascii_digit).count()
        };
        assert!(digits(high) <= 10, "{threshold}: {high}");
        assert!(digits(low) <= 7, "{threshold}: {low}");
        assert!(low == 0.0 || low.signum() == high.signum(), "{threshold}");
        assert!(low.abs() < 1e-9 * high.abs(), "{threshold}: {high} {low}");
        // Their sum in doubles is the threshold within a last place, as
        // each is the nearest double to its digits.
        let sum = high + low;
        assert!(
            [sum, sum.next_up(), sum.next_down()].contains(&threshold),
            "{threshold}: {high} {low}"
        );
    }
}

#[test]
fn a_switchs_logarithms_are_written_to_the_digits_that_ngspice_keeps() {
    assert_eq!(ledare_literals::float(kept(1e12f64.ln())), "27.631021116");
    assert_eq!(ledare_literals::float(kept(1e3f64.ln())), "6.907755279");
    assert_eq!(ledare_literals::float(kept(1e-6f64.ln())), "-13.815510558");
    assert_eq!(ledare_literals::float(kept(1e15f64.ln())), "34.538776395");
    assert_eq!(ledare_literals::float(kept(0.0)), "0.0");
}

#[test]
fn a_switchs_control_is_named_with_a_hash_that_no_net_or_card_of_the_circuit_holds() {
    assert_eq!(
        switch_control("S1"),
        SwitchControl {
            node: "S1#control".to_string(),
            resistor: "RS1#control".to_string(),
            source: "GS1#control".to_string(),
        }
    );
    // A net and a vcvs of the names that a control's node and source would
    // take without the `#` stay theirs.
    let device = |name: &str, kind: device::Kind| Device {
        name: name.into(),
        kind: Some(kind),
        ..Default::default()
    };
    let tb = Module {
        name: "bench".into(),
        kind: EnumValue::Known(module::Kind::TESTBENCH),
        ports: vec![Port {
            name: "gnd".into(),
            role: EnumValue::Known(port::Role::GROUND),
            ..Default::default()
        }],
        body: Some(module::Body::Netlist(Box::new(Netlist {
            nets: ["S1_control", "a", "c", "gnd"]
                .into_iter()
                .map(Into::into)
                .collect(),
            devices: vec![
                device(
                    "S1",
                    device::Kind::Switch(Box::new(Switch {
                        a: "a".into(),
                        b: "gnd".into(),
                        cp: "c".into(),
                        cn: "gnd".into(),
                        on: 1e3,
                        off: 1e12,
                        threshold: 0.5,
                        width: 0.1,
                        ..Default::default()
                    })),
                ),
                device(
                    "S1_control",
                    device::Kind::Vcvs(Box::new(Vcvs {
                        p: "S1_control".into(),
                        n: "gnd".into(),
                        cp: "a".into(),
                        cn: "gnd".into(),
                        gain: 2.0,
                        ..Default::default()
                    })),
                ),
            ],
            ..Default::default()
        }))),
        ..Default::default()
    };
    let ports = HashMap::from([("bench".to_string(), vec!["gnd".to_string()])]);
    let subckts = HashMap::from([("bench".to_string(), "bench".to_string())]);
    let lines = module_lines(
        &tb,
        None,
        &ports,
        &subckts,
        true,
        &mut ModuleLinesContext::default(),
    )
    .unwrap();
    let place = "min(max(0.5 + (v(S1#control) - 0.5) / 0.1, 0), 1)";
    assert_eq!(
        lines,
        [
            "* testbench bench".to_string(),
            "RS1#control S1#control 0 1.0 noisy=0".to_string(),
            "GS1#control 0 S1#control c 0 1.0".to_string(),
            format!(
                "BS1 a 0 I = v(a,0) * exp(-27.631021116 + (27.631021116 - 6.907755279) * \
                 {place} * {place} * (3 - 2 * {place}))"
            ),
            "ES1_control S1_control 0 a 0 2.0".to_string(),
        ]
    );
}

#[test]
fn a_modules_switch_controls_come_before_its_other_cards_every_resistor_first() {
    // Each switch's control's resistor, then each one's source, in the
    // order of the switches, before the module's instances and devices,
    // each switch's own card in its place among them: in a testbench after
    // its comment, and in a subcircuit after its `.subckt` card, whose
    // ports a control may read. ngspice numbers the controls' nodes first,
    // and the nodes that they read next (decisions.md, "A switch is a
    // behavioural current source of its law, ...").
    let switch = |name: &str, nets: [&str; 4]| Device {
        name: name.into(),
        kind: Some(device::Kind::Switch(Box::new(Switch {
            a: nets[0].into(),
            b: nets[1].into(),
            cp: nets[2].into(),
            cn: nets[3].into(),
            on: 1e3,
            off: 1e12,
            threshold: 0.0,
            width: 0.1,
            ..Default::default()
        }))),
        ..Default::default()
    };
    let source = |name: &str, p: &str| Device {
        name: name.into(),
        kind: Some(device::Kind::VoltageSource(Box::new(VoltageSource {
            p: p.into(),
            n: "gnd".into(),
            value: MessageField::some(SourceValue {
                dc: 1.0,
                ..Default::default()
            }),
            ..Default::default()
        }))),
        ..Default::default()
    };
    let inner = Module {
        name: "inner".into(),
        ports: ["p", "q"]
            .into_iter()
            .map(|name| Port {
                name: name.into(),
                ..Default::default()
            })
            .collect(),
        body: Some(module::Body::Netlist(Box::new(Netlist {
            nets: ["p", "q", "r"].into_iter().map(Into::into).collect(),
            devices: vec![switch("S3", ["p", "r", "p", "q"])],
            ..Default::default()
        }))),
        ..Default::default()
    };
    let tb = Module {
        name: "bench".into(),
        kind: EnumValue::Known(module::Kind::TESTBENCH),
        ports: vec![Port {
            name: "gnd".into(),
            role: EnumValue::Known(port::Role::GROUND),
            ..Default::default()
        }],
        body: Some(module::Body::Netlist(Box::new(Netlist {
            nets: ["a", "b", "c", "d", "gnd"]
                .into_iter()
                .map(Into::into)
                .collect(),
            instances: vec![Instance {
                name: "1".into(),
                module: "inner".into(),
                connections: [("p", "a"), ("q", "b")]
                    .into_iter()
                    .map(|(p, n)| Connection {
                        port: p.into(),
                        net: n.into(),
                        ..Default::default()
                    })
                    .collect(),
                ..Default::default()
            }],
            devices: vec![
                source("C", "c"),
                switch("S1", ["a", "gnd", "c", "gnd"]),
                source("D", "d"),
                switch("S2", ["a", "b", "c", "d"]),
            ],
            ..Default::default()
        }))),
        ..Default::default()
    };
    let ports = HashMap::from([
        ("bench".to_string(), vec!["gnd".to_string()]),
        ("inner".to_string(), vec!["p".to_string(), "q".to_string()]),
    ]);
    let subckts = HashMap::from([
        ("bench".to_string(), "bench".to_string()),
        ("inner".to_string(), "inner".to_string()),
    ]);
    let law = |node: &str| {
        let place = format!("min(max(0.5 + v({node}) / 0.1, 0), 1)");
        format!(
            "exp(-27.631021116 + (27.631021116 - 6.907755279) * {place} * {place} * (3 - 2 * {place}))"
        )
    };
    let lines = |module: &Module, top: bool| {
        module_lines(
            module,
            None,
            &ports,
            &subckts,
            top,
            &mut ModuleLinesContext::default(),
        )
        .unwrap()
    };
    assert_eq!(
        lines(&tb, true),
        [
            "* testbench bench".to_string(),
            "RS1#control S1#control 0 1.0 noisy=0".to_string(),
            "RS2#control S2#control 0 1.0 noisy=0".to_string(),
            "GS1#control 0 S1#control c 0 1.0".to_string(),
            "GS2#control 0 S2#control c d 1.0".to_string(),
            "X1 a b inner".to_string(),
            "VC c 0 DC 1.0".to_string(),
            format!("BS1 a 0 I = v(a,0) * {}", law("S1#control")),
            "VD d 0 DC 1.0".to_string(),
            format!("BS2 a b I = v(a,b) * {}", law("S2#control")),
        ]
    );
    assert_eq!(
        lines(&inner, false),
        [
            ".subckt inner p q".to_string(),
            "RS3#control S3#control 0 1.0 noisy=0".to_string(),
            "GS3#control 0 S3#control p q 1.0".to_string(),
            format!("BS3 p r I = v(p,r) * {}", law("S3#control")),
            ".ends inner".to_string(),
        ]
    );
}

#[test]
fn a_switchs_band_holds_four_last_places_of_its_control_within_the_decks_tolerance() {
    let switch = |on: f64, off: f64, threshold: f64, width: f64| Switch {
        on,
        off,
        threshold,
        width,
        ..Default::default()
    };
    // 6 ln(off/on) 2^-52 |threshold| / (reltol - 3 ln(off/on) 2^-52), of
    // the switch's own ratio.
    for (on, off, threshold, reltol) in [
        (1e-6_f64, 1e15_f64, 3.3_f64, 1e-6_f64),
        (1e-6, 1e15, 3.3, 1e-9),
        (1e3, 1e12, -13.123567987675, 1e-6),
        (0.017315011620630892, 4501408.558850699, 3.3, 1e-9),
        // A factor of 2 needs a band within the circuit's bounds, at least
        // 1e-9 of its threshold, under a gradient alone.
        (1e3, 2e3, 1e6, 1e-9),
    ] {
        let places = 6.0 * (off / on).ln() * f64::EPSILON;
        let least = places * f64::abs(threshold) / (reltol - places / 2.0);
        let at = switch(on, off, threshold, least);
        assert_eq!(switch_least_width(&at, reltol), least);
        // At the least width a band is taken, a last place below it not.
        assert!(switch_band("bench", "S1", &at, reltol).is_ok());
        let below = switch(on, off, threshold, least.next_down());
        assert!(switch_band("bench", "S1", &below, reltol).is_err());
        // Four last places of |threshold| + width/2 move ln G by reltol.
        let moved = places * (threshold.abs() + least / 2.0) / least;
        assert!((moved / reltol - 1.0).abs() < 1e-12, "{moved}");
    }
    // The widest switch at an operating point: 6.4e-8 of the threshold, and
    // 1000 times that under a gradient; a band at the circuit's least, 1e-9
    // of the threshold, is taken by a transient's 1e-3 alone.
    let widest = switch(1e-6, 1e15, 3.3, 3.3e-9);
    assert!((switch_least_width(&widest, 1e-6) / 3.3 / 6.44e-8 - 1.0).abs() < 1e-3);
    assert!((switch_least_width(&widest, 1e-9) / 3.3 / 6.44e-5 - 1.0).abs() < 1e-3);
    assert!(switch_band("bench", "S1", &widest, 1e-3).is_ok());
    assert!(switch_band("bench", "S1", &widest, 1e-6).is_err());
    // A threshold of 0 needs no width: its node holds values of the band.
    assert_eq!(
        switch_least_width(&switch(1e-6, 1e15, 0.0, 1e-9), 1e-9),
        0.0
    );
    // The review's S960 at a gradient's tolerance, named with the width
    // that it needs.
    let s960 = switch(
        0.017315011620630892,
        4501408.558850699,
        3.3,
        3.8778669601325563e-07,
    );
    assert!(switch_band("bench", "S960", &s960, 1e-6).is_ok());
    let least = switch_least_width(&s960, 1e-9);
    assert_eq!(
        switch_band("bench", "S960", &s960, 1e-9).unwrap_err(),
        format!(
            "bench: switch 'S960': its band of 3.8778669601325563e-07 V is narrower than the \
             {} V that an operating point solved to reltol 1e-09 needs of its off and on at a \
             threshold of 3.3 V: its current would move by more than that tolerance with four \
             last places of its control, so that Newton's iteration may not settle",
            ledare_literals::float(least)
        )
    );
    assert!((least / 8.5188e-5 - 1.0).abs() < 1e-4, "{least}");
}

#[test]
fn a_switch_outside_its_bounds_is_refused_for_its_values_not_its_band() {
    // An on resistance of 0 makes the least width NaN, which no band is
    // narrower than: the refusal names the resistance, not the band.
    let zero_on = Switch {
        on: 0.0,
        off: 1e12,
        threshold: 1.65,
        width: 0.1,
        ..Default::default()
    };
    let refusal = switch_band("bench", "S1", &zero_on, 1e-6).unwrap_err();
    assert_eq!(
        refusal,
        "bench: switch 'S1': on resistance must be from 1e-6 ohm to 1e15 ohm, got 0.0"
    );
    assert!(
        !refusal.contains("NaN") && !refusal.contains("narrower"),
        "{refusal}"
    );
    // A value that isn't finite is refused alike, each problem named.
    let infinite = Switch {
        on: 1e3,
        off: f64::INFINITY,
        threshold: f64::NAN,
        width: 0.1,
        ..Default::default()
    };
    let refusal = switch_band("bench", "S1", &infinite, 1e-6).unwrap_err();
    assert!(
        refusal.contains("off resistance must be finite") && refusal.contains("threshold must be"),
        "{refusal}"
    );
    // A deck's check of its package refuses the same.
    let package = Package {
        top: "bench".into(),
        modules: vec![Module {
            name: "bench".into(),
            kind: EnumValue::Known(module::Kind::TESTBENCH),
            body: Some(module::Body::Netlist(Box::new(Netlist {
                devices: vec![dev("S1", device::Kind::Switch(Box::new(zero_on)))],
                ..Default::default()
            }))),
            ..Default::default()
        }],
        ..Default::default()
    };
    assert_eq!(
        switch_bands(&package, 1e-6).unwrap_err(),
        "bench: switch 'S1': on resistance must be from 1e-6 ohm to 1e15 ohm, got 0.0"
    );
}

/// A deck refuses a saved node whose whole spelling is a word that ngspice's
/// `save` reads as a keyword, in any case, naming the net and the testbench:
/// a top-level net's; a node inside an instance, saved by its path
/// (`v(xdut.all)`, `v(xDUT.XX1.all)` of an extracted block), and a name
/// that `save` reads as a net's, `ally` among them, it takes
/// (ledare/toolbox/ngspice/docs/decisions.md, "A deck saves no net of a
/// name that ngspice's `save` reads as a word of its own, ...").
#[test]
fn a_saved_node_that_ngspices_save_reads_as_a_keyword_is_refused() {
    let vectors =
        |names: &[&str]| -> Vec<String> { names.iter().map(|n| (*n).to_string()).collect() };
    assert_eq!(
        UNSAVED_NETS.map(|(word, _)| word),
        ["all", "allv", "alli", "nosub", "nointernals"]
    );
    for (word, reading) in UNSAVED_NETS {
        for spelling in [word.to_string(), word.to_ascii_uppercase()] {
            let saved = vectors(&["v(in)", &format!("v({spelling})"), "i(VVIN)"]);
            assert_eq!(
                saved_nets("bench", &saved).unwrap_err(),
                format!(
                    "bench: net '{spelling}': ngspice can't save a net of that name, which its \
                     `save` reads as other than the net's: `save v({spelling})` {reading}; \
                     rename it"
                )
            );
        }
    }
    // Nodes inside instances, by their paths, currents and noise vectors, and
    // names that `save` reads as nets.
    let saved = vectors(&[
        "v(xdut.all)",
        "v(xDUT.XX1.all)",
        "v(xchild.NoSub)",
        "i(Vall)",
        "onoise_total",
        "v(ally)",
        "v(alle)",
        "v(none)",
        "v(all_x)",
        "v(allvv)",
    ]);
    assert_eq!(saved_nets("bench", &saved), Ok(()));
}

#[test]
fn flared_source_drain_exact_geometry_and_class_scoping() {
    let gf = load_pdk("GF180MCUD_PDK");
    let sky = load_pdk("SKY130A_PDK");
    let gf_geom = &*gf.source_drain;
    let gf_flared = FlaredSourceDrain {
        width_nm: 360,
        neck_nm: 110,
        end_nm: 470,
        shared_nm: 580,
        ..Default::default()
    };
    let tight_flared = FlaredSourceDrain {
        width_nm: 360,
        neck_nm: 100,
        end_nm: 460,
        shared_nm: 560,
        ..Default::default()
    };

    // Closed form verified against naive row walk for 0..=20 gates with flare.
    for gates in 0..=20 {
        let m = Mosfet {
            finger_width_nm: 220,
            fingers: gates,
            multiplier: 1,
            ..Default::default()
        };
        let mut counts = [[0i128; 2]; 2];
        for idx in 0..=gates {
            counts[usize::from(idx % 2 == 0)][usize::from(idx == 0 || idx == gates)] += 1;
        }
        let shared_area = 580i128 * 360 - 2 * 110 * (360 - 220);
        let end_area = 470i128 * 360 - 110 * (360 - 220);
        let shared_perim = 2 * (580i128 + 360);
        let end_perim = 2 * (470i128 + 360);
        let calc = |c: [i128; 2]| {
            (
                c[0] * shared_area + c[1] * end_area,
                c[0] * shared_perim + c[1] * end_perim,
            )
        };
        assert_eq!(
            source_drain(&m, gf_geom, Some(&gf_flared)).unwrap(),
            [("d", calc(counts[0])), ("s", calc(counts[1]))],
            "gates={gates}"
        );
    }

    // Step 0 analytical table entries (exact nm² and nm).
    let mos = |cell: &str, w: i64, l: i64, f: i32, mult: i32, pol: circuit_pb::Polarity| Mosfet {
        d: "d".into(),
        g: "g".into(),
        s: "s".into(),
        b: "b".into(),
        cell: cell.into(),
        device_class: "core".into(),
        polarity: EnumValue::Known(pol),
        finger_width_nm: w,
        length_nm: l,
        fingers: f,
        multiplier: mult,
        ..Default::default()
    };
    let n220_f1 = mos("nfet_03v3", 220, 280, 1, 1, circuit_pb::Polarity::NMOS);
    let n220_f2 = mos("nfet_03v3", 220, 280, 2, 1, circuit_pb::Polarity::NMOS);
    let n220_f3 = mos("nfet_03v3", 220, 280, 3, 1, circuit_pb::Polarity::NMOS);
    let n355_f2 = mos("nfet_03v3", 355, 280, 2, 1, circuit_pb::Polarity::NMOS);
    let n360_f2 = mos("nfet_03v3", 360, 280, 2, 1, circuit_pb::Polarity::NMOS);
    let p220_f2 = mos("pfet_03v3", 220, 280, 2, 1, circuit_pb::Polarity::PMOS);

    assert_eq!(
        source_drain(&n220_f1, gf_geom, Some(&gf_flared)).unwrap(),
        [("d", (153_800, 1_660)), ("s", (153_800, 1_660))]
    );
    assert_eq!(
        source_drain(&n220_f2, gf_geom, Some(&gf_flared)).unwrap(),
        [("d", (178_000, 1_880)), ("s", (307_600, 3_320))]
    );
    assert_eq!(
        source_drain(&n220_f3, gf_geom, Some(&gf_flared)).unwrap(),
        [("d", (331_800, 3_540)), ("s", (331_800, 3_540))]
    );
    assert_eq!(
        source_drain(&n220_f2, gf_geom, Some(&tight_flared)).unwrap(),
        [("d", (173_600, 1_840)), ("s", (303_200, 3_280))]
    );
    assert_eq!(
        source_drain(&n355_f2, gf_geom, Some(&gf_flared)).unwrap(),
        [("d", (207_700, 1_880)), ("s", (337_300, 3_320))]
    );

    // `gates == 0` and `gates < 0` preserve allocation semantics with flare.
    let zero_gates = mos("nfet_03v3", 220, 280, 0, 1, circuit_pb::Polarity::NMOS);
    assert_eq!(
        source_drain(&zero_gates, gf_geom, Some(&gf_flared)).unwrap(),
        [("d", (0, 0)), ("s", (153_800, 1_660))]
    );
    let neg_gates = mos("nfet_03v3", 220, 280, -1, 1, circuit_pb::Polarity::NMOS);
    assert_eq!(
        source_drain(&neg_gates, gf_geom, Some(&gf_flared)).unwrap(),
        [("d", (0, 0)), ("s", (0, 0))]
    );

    // Straight boundary (`width == 360 nm`) and all-zero `FlaredSourceDrain`
    // match the straight formula bit-for-bit.
    assert_eq!(
        source_drain(&n360_f2, gf_geom, Some(&gf_flared)).unwrap(),
        source_drain(&n360_f2, gf_geom, None).unwrap()
    );
    assert_eq!(
        source_drain(&n360_f2, gf_geom, Some(&gf_flared)).unwrap(),
        [("d", (187_200, 1_760)), ("s", (316_800, 3_200))]
    );
    assert_eq!(
        source_drain(&n220_f2, gf_geom, Some(&FlaredSourceDrain::default())).unwrap(),
        source_drain(&n220_f2, gf_geom, None).unwrap()
    );

    // `mosfet_line` resolves `m.cell` against `pdk.device_classes` for core
    // NMOS and PMOS, including multiplier share normalization and straight
    // boundary at 360 nm.
    assert_eq!(
        mosfet_line("XMN", "d g s b", &n220_f1, &gf, false, 1.0).unwrap(),
        "XMN d g s b nfet_03v3 w=0.22u l=0.28u nf=1 m=1 ad=0.1538p pd=1.66u as=0.1538p ps=1.66u par=1"
    );
    assert_eq!(
        mosfet_line("XMN", "d g s b", &n220_f2, &gf, false, 1.0).unwrap(),
        "XMN d g s b nfet_03v3 w=0.44u l=0.28u nf=2 m=1 ad=0.178p pd=1.88u as=0.3076p ps=3.32u par=1"
    );
    assert_eq!(
        mosfet_line("XMP", "d g s b", &p220_f2, &gf, false, 1.0).unwrap(),
        "XMP d g s b pfet_03v3 w=0.44u l=0.28u nf=2 m=1 ad=0.178p pd=1.88u as=0.3076p ps=3.32u par=1"
    );
    assert_eq!(
        mosfet_line("XMN", "d g s b", &n220_f3, &gf, false, 1.0).unwrap(),
        "XMN d g s b nfet_03v3 w=0.66u l=0.28u nf=3 m=1 ad=0.3318p pd=3.54u as=0.3318p ps=3.54u par=1"
    );
    assert_eq!(
        mosfet_line("XMN", "d g s b", &n355_f2, &gf, false, 1.0).unwrap(),
        "XMN d g s b nfet_03v3 w=0.71u l=0.28u nf=2 m=1 ad=0.2077p pd=1.88u as=0.3373p ps=3.32u par=1"
    );
    assert_eq!(
        mosfet_line("XMN", "d g s b", &n360_f2, &gf, false, 1.0).unwrap(),
        "XMN d g s b nfet_03v3 w=0.72u l=0.28u nf=2 m=1 ad=0.1872p pd=1.76u as=0.3168p ps=3.2u par=1"
    );

    // Multiplier > 1: `gates = 2 * 2 = 4`, `share = 2`.
    // Total d: 2 shared = (356_000, 3_760) -> per m: (178_000, 1_880).
    // Total s: 1 shared + 2 ends = (485_600, 5_200) -> per m: (242_800, 2_600).
    let n220_f2_m2 = mos("nfet_03v3", 220, 280, 2, 2, circuit_pb::Polarity::NMOS);
    assert_eq!(
        mosfet_line("XMN", "d g s b", &n220_f2_m2, &gf, false, 1.0).unwrap(),
        "XMN d g s b nfet_03v3 w=0.44u l=0.28u nf=2 m=2 ad=0.178p pd=1.88u as=0.2428p ps=2.6u par=2"
    );

    // Non-positive share is still rejected for flared devices.
    assert!(
        mosfet_line("XMN", "d g s b", &zero_gates, &gf, true, 1.0)
            .unwrap_err()
            .contains("non-positive share")
    );

    // `finger_lines` splits flared junctions across `fingers * multiplier` shares.
    let device = dev("MN", device::Kind::Mosfet(Box::new(n220_f2.clone())));
    let nets = id_nets(&["d", "g", "s", "b"]);
    let p0 = Place {
        device: "MN".into(),
        x: 0.0,
        y: 0.0,
        polarity: Polarity::Nmos,
        instance: String::new(),
    };
    let p1 = Place {
        device: "MN".into(),
        x: 1.0,
        y: 0.0,
        polarity: Polarity::Nmos,
        instance: String::new(),
    };
    let gradient = Gradient::new(Parameter::CurrentFactor, Polarity::Pmos, 1.0, 0.0, 10.0).unwrap();
    let mut net_names = Names::new(["d", "g", "s", "b"]);
    let mut inst_names = Names::default();
    let lines = finger_lines(
        &device,
        &nets,
        &gf,
        &[&p0, &p1],
        &gradient,
        &mut net_names,
        &mut inst_names,
        None,
        "MN",
    )
    .unwrap();
    assert_eq!(
        lines,
        vec![
            "XMN_f0 d g s b nfet_03v3 w=0.22u l=0.28u nf=1 m=1 ad=0.089p pd=0.94u as=0.1538p ps=1.66u par=1",
            "XMN_f1 d g s b nfet_03v3 w=0.22u l=0.28u nf=1 m=1 ad=0.089p pd=0.94u as=0.1538p ps=1.66u par=1",
        ]
    );

    // Narrow 300 nm `thick_oxide` devices (`nfet_06v0` and `pfet_06v0`) take
    // their own class's `flared_source_drain` on `gf180mcuD`, Dualgate's
    // 330 nm neck (360 / 330 / 690 / 1020 nm), not core's: the drain shared,
    // 1020 * 360 - 2 * 330 * 60 = 327_600 nm^2, 2 * (360 + 1020) nm around;
    // the sources two ends, 2 * (690 * 360 - 330 * 60) = 457_200 nm^2,
    // 4 * (360 + 690) nm around. One end's 228_600 nm^2 and 2.1 um are what
    // Magic extracts of the rows' 300 nm thick-oxide fingers.
    let n300_hv = Mosfet {
        device_class: "thick_oxide".into(),
        ..mos("nfet_06v0", 300, 700, 2, 1, circuit_pb::Polarity::NMOS)
    };
    let p300_hv = Mosfet {
        device_class: "thick_oxide".into(),
        ..mos("pfet_06v0", 300, 550, 2, 1, circuit_pb::Polarity::PMOS)
    };
    assert_eq!(
        mosfet_line("XMN", "d g s b", &n300_hv, &gf, false, 1.0).unwrap(),
        "XMN d g s b nfet_06v0 w=0.6u l=0.7u nf=2 m=1 ad=0.3276p pd=2.76u as=0.4572p ps=4.2u par=1"
    );
    assert_eq!(
        mosfet_line("XMP", "d g s b", &p300_hv, &gf, false, 1.0).unwrap(),
        "XMP d g s b pfet_06v0 w=0.6u l=0.55u nf=2 m=1 ad=0.3276p pd=2.76u as=0.4572p ps=4.2u par=1"
    );

    // `sky130A` straight 420 nm regression (core NMOS and PMOS stay straight).
    let sky_n420 = mos(
        "sky130_fd_pr__nfet_01v8",
        420,
        150,
        2,
        1,
        circuit_pb::Polarity::NMOS,
    );
    let sky_p420 = mos(
        "sky130_fd_pr__pfet_01v8",
        420,
        150,
        2,
        1,
        circuit_pb::Polarity::PMOS,
    );
    assert_eq!(
        mosfet_line("XMN", "d g s b", &sky_n420, &sky, false, 1.0).unwrap(),
        "XMN d g s b sky130_fd_pr__nfet_01v8 w=0.42 l=0.15 nf=1 m=2 ad=0.0588 pd=0.7 as=0.1113 ps=1.37 mult=2"
    );
    assert_eq!(
        mosfet_line("XMP", "d g s b", &sky_p420, &sky, false, 1.0).unwrap(),
        "XMP d g s b sky130_fd_pr__pfet_01v8 w=0.42 l=0.15 nf=1 m=2 ad=0.0588 pd=0.7 as=0.1113 ps=1.37 mult=2"
    );
}

#[test]
fn flared_source_drain_rejects_partial_and_inconsistent_geometry() {
    let gf = load_pdk("GF180MCUD_PDK");
    let gf_geom = &*gf.source_drain;
    let m = Mosfet {
        cell: "nfet_03v3".into(),
        finger_width_nm: 220,
        length_nm: 280,
        fingers: 2,
        multiplier: 1,
        ..Default::default()
    };
    let wide = Mosfet {
        finger_width_nm: 500,
        ..m.clone()
    };

    let bad_cases = [
        // Partial (missing fields).
        (
            FlaredSourceDrain {
                width_nm: 360,
                ..Default::default()
            },
            "all four fields must be 0 or all four positive",
        ),
        (
            FlaredSourceDrain {
                width_nm: 360,
                neck_nm: 110,
                end_nm: 470,
                shared_nm: 0,
                ..Default::default()
            },
            "all four fields must be 0 or all four positive",
        ),
        (
            FlaredSourceDrain {
                width_nm: 0,
                neck_nm: 110,
                end_nm: 470,
                shared_nm: 580,
                ..Default::default()
            },
            "all four fields must be 0 or all four positive",
        ),
        // Negative fields.
        (
            FlaredSourceDrain {
                width_nm: -360,
                neck_nm: 110,
                end_nm: 470,
                shared_nm: 580,
                ..Default::default()
            },
            "all four fields must be 0 or all four positive",
        ),
        (
            FlaredSourceDrain {
                width_nm: 360,
                neck_nm: -10,
                end_nm: 470,
                shared_nm: 580,
                ..Default::default()
            },
            "all four fields must be 0 or all four positive",
        ),
        // Geometrically inconsistent `end_nm <= neck_nm`.
        (
            FlaredSourceDrain {
                width_nm: 360,
                neck_nm: 110,
                end_nm: 110,
                shared_nm: 580,
                ..Default::default()
            },
            "end_nm (110) must be greater than neck_nm (110)",
        ),
        (
            FlaredSourceDrain {
                width_nm: 360,
                neck_nm: 110,
                end_nm: 100,
                shared_nm: 580,
                ..Default::default()
            },
            "end_nm (100) must be greater than neck_nm (110)",
        ),
        // Geometrically inconsistent `shared_nm <= 2 * neck_nm`.
        (
            FlaredSourceDrain {
                width_nm: 360,
                neck_nm: 110,
                end_nm: 470,
                shared_nm: 220,
                ..Default::default()
            },
            "shared_nm (220) must be greater than 2 * neck_nm (220)",
        ),
        (
            FlaredSourceDrain {
                width_nm: 360,
                neck_nm: 110,
                end_nm: 470,
                shared_nm: 200,
                ..Default::default()
            },
            "shared_nm (200) must be greater than 2 * neck_nm (220)",
        ),
    ];

    for (bad, want) in bad_cases {
        for subject in [&m, &wide] {
            let err = source_drain(subject, gf_geom, Some(&bad)).unwrap_err();
            assert!(
                err.contains(want),
                "w={}: expected {want:?} in {err:?}",
                subject.finger_width_nm
            );
        }
        let mut bad_pdk = gf.clone();
        bad_pdk
            .descriptor
            .device_classes
            .iter_mut()
            .find(|c| c.name == "core")
            .unwrap()
            .flared_source_drain = MessageField::some(bad);
        let err = mosfet_line("XMN", "d g s b", &wide, &bad_pdk, false, 1.0).unwrap_err();
        assert!(
            err.contains(want),
            "mosfet_line: expected {want:?} in {err:?}"
        );
    }
}
