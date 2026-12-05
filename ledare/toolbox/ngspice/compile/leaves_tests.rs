// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Unit tests for `ledare/toolbox/ngspice/compile`'s leaf modules (`gradient`, `stress`,
//! `readback`), covering `stress_test.py`, the read-back's commands, tags
//! and sources, `spice_writer`'s `_stress`/`_counted`, and Python float
//! spelling edge cases (`-0.0`, subnormals, exponent boundaries, ties).

use std::collections::HashSet;

use buffa::MessageField;
use compile_rust_proto::ledare::sim as compile;
use pdk_rust_proto::ledare::{DeviceClass, MosfetCell, Pdk};
use quantity_rust_proto::ledare::Quantity;
use session_buffa_proto::ledare::sim::Output;
use simulation_rust_proto::ledare::{Simulation, StressSubcircuits};

use crate::gradient::{self, Gradient, Parameter, Place, Polarity, Shifted};
use crate::process::Process;
use crate::readback::{self, NEGATED, PARAMETERS, Source, Written};
use crate::stress::{self, Coefficients, MOBILITY, Mosfets, PARAMETER, Stressed, THRESHOLD};

// SKY130's nfet_01v8 and pfet_01v8 coefficients against a 0.44 um reference
// (stress_test.py's `_N` and `_P`).
const SKY_N: Coefficients = Coefficients {
    kvth0: 9.8e-9,
    ku0: -2.7e-8,
    wkvth0: 2.0e-7,
    wku0: 0.0,
    reference: 4.4e-7,
};

const SKY_P: Coefficients = Coefficients {
    kvth0: 3.29e-8,
    ku0: 4.5e-8,
    wkvth0: 2.0e-7,
    wku0: 2.5e-7,
    reference: 4.4e-7,
};

fn quantity(value: f64, unit: &str) -> Quantity {
    Quantity {
        value: Some(value),
        unit: Some(unit.to_string()),
        ..Default::default()
    }
}

fn gf180_pdk(with_stress_subcircuits: bool) -> Process {
    let mut simulation = Simulation {
        mosfet_parameters: vec![
            "w".into(),
            "l".into(),
            "sa".into(),
            "sb".into(),
            "ad".into(),
            "as".into(),
            "pd".into(),
            "ps".into(),
        ],
        ..Default::default()
    };
    if with_stress_subcircuits {
        simulation.stress_subcircuits = MessageField::some(StressSubcircuits::default());
    }
    let descriptor = Pdk {
        name: "gf180mcuD".into(),
        device_classes: vec![
            DeviceClass {
                name: "core".into(),
                nmos: MessageField::some(MosfetCell {
                    cell: "nfet_03v3".into(),
                    ..Default::default()
                }),
                pmos: MessageField::some(MosfetCell {
                    cell: "pfet_03v3".into(),
                    ..Default::default()
                }),
                ..Default::default()
            },
            DeviceClass {
                name: "hv".into(),
                nmos: MessageField::some(MosfetCell {
                    cell: "nfet_06v0".into(),
                    ..Default::default()
                }),
                pmos: MessageField::some(MosfetCell {
                    cell: "pfet_06v0".into(),
                    ..Default::default()
                }),
                ..Default::default()
            },
        ],
        ..Default::default()
    };
    Process::new(descriptor, simulation)
}

fn parse_gf180(text: &str) -> external_spice::Spice {
    let pdk = gf180_pdk(true);
    let vocab = external_spice::vocabulary(Some(pdk.parts())).expect("valid vocabulary");
    external_spice::parse("c", text, &vocab, false).expect("valid external spice")
}

#[test]
fn gradient_direction_validation_and_polarity_parsing() {
    assert_eq!(Polarity::parse("nmos").unwrap(), Polarity::Nmos);
    assert_eq!(Polarity::parse("pmos").unwrap(), Polarity::Pmos);
    assert_eq!(
        Polarity::parse("bjt").unwrap_err(),
        "a polarity of 'bjt', neither nmos nor pmos"
    );
    assert_eq!(
        Polarity::parse("").unwrap_err(),
        "a polarity of '', neither nmos nor pmos"
    );

    // Valid unit directions, including diagonal and within 1e-9.
    assert!(Gradient::new(Parameter::Threshold, Polarity::Nmos, 1.0, 0.0, 10.0).is_ok());
    assert!(Gradient::new(Parameter::CurrentFactor, Polarity::Pmos, 0.6, -0.8, -5.0).is_ok());
    assert!(Gradient::new(Parameter::Threshold, Polarity::Nmos, 1.0 + 5e-10, 0.0, 10.0).is_ok());

    // Non-unit and infinite directions refused in Python's exact words; NaN
    // with a finite partner passes Python's `abs(math.hypot(dx, dy) - 1) > 1e-9`.
    assert_eq!(
        Gradient::new(Parameter::Threshold, Polarity::Nmos, 0.0, 0.0, 10.0).unwrap_err(),
        "a gradient's direction is a unit vector, not (0.0, 0.0)"
    );
    assert_eq!(
        Gradient::new(Parameter::Threshold, Polarity::Nmos, 1.0, 1.0, 10.0).unwrap_err(),
        "a gradient's direction is a unit vector, not (1.0, 1.0)"
    );
    // Boundary pair where glibc `hypot` under-estimates by 1 ULP (< 1 + 1e-9)
    // while Python's compensated `math.hypot` rounds up to 1.000000001 (> 1 + 1e-9).
    assert_eq!(
        Gradient::new(
            Parameter::Threshold,
            Polarity::Nmos,
            0.7511774325505798,
            0.6601003460283286,
            10.0,
        )
        .unwrap_err(),
        "a gradient's direction is a unit vector, not (0.7511774325505798, 0.6601003460283286)"
    );
    assert!(Gradient::new(Parameter::Threshold, Polarity::Nmos, f64::NAN, 1.0, 10.0).is_ok());
    assert!(Gradient::new(Parameter::Threshold, Polarity::Nmos, 1.0, f64::NAN, 10.0).is_ok());
    assert_eq!(
        Gradient::new(
            Parameter::Threshold,
            Polarity::Nmos,
            f64::INFINITY,
            f64::NAN,
            10.0,
        )
        .unwrap_err(),
        "a gradient's direction is a unit vector, not (inf, nan)"
    );
    assert_eq!(
        Gradient::new(
            Parameter::Threshold,
            Polarity::Nmos,
            f64::INFINITY,
            0.0,
            10.0
        )
        .unwrap_err(),
        "a gradient's direction is a unit vector, not (inf, 0.0)"
    );
}

#[test]
fn gradient_and_place_from_proto_convert_units() {
    let proto_place = compile::Place {
        device: "MN".into(),
        polarity: "nmos".into(),
        x: MessageField::some(quantity(2.5, "um")),
        y: MessageField::some(quantity(-500.0, "nm")),
        instance: "X0".into(),
        ..Default::default()
    };
    let place = Place::from_proto(&proto_place).unwrap();
    assert_eq!(place.device, "MN");
    assert_eq!(place.polarity, Polarity::Nmos);
    assert_eq!(place.x, 2500.0);
    assert_eq!(place.y, -500.0);
    assert_eq!(place.instance, "X0");

    let proto_grad_vth = compile::Gradient {
        polarity: "nmos".into(),
        dx: 1.0,
        dy: 0.0,
        size: Some(compile::gradient::Size::Threshold(Box::new(quantity(
            10.0, "mV/mm",
        )))),
        ..Default::default()
    };
    let grad = Gradient::from_proto(&proto_grad_vth).unwrap();
    assert_eq!(grad.parameter, Parameter::Threshold);
    assert_eq!(grad.polarity, Polarity::Nmos);
    assert!((grad.size - 10.0).abs() < 1e-12);
    assert_eq!(
        grad.describe(),
        "NMOS threshold gradient 10 V/m along (1, 0)"
    );

    let proto_grad_cf = compile::Gradient {
        polarity: "pmos".into(),
        dx: 0.0,
        dy: 1.0,
        size: Some(compile::gradient::Size::CurrentFactor(Box::new(quantity(
            1.0, "1/m",
        )))),
        ..Default::default()
    };
    let grad_cf = Gradient::from_proto(&proto_grad_cf).unwrap();
    assert_eq!(grad_cf.parameter, Parameter::CurrentFactor);
    assert_eq!(
        grad_cf.describe(),
        "PMOS current factor gradient 1 /m along (0, 1)"
    );

    let missing_size = compile::Gradient {
        polarity: "nmos".into(),
        dx: 1.0,
        dy: 0.0,
        size: None,
        ..Default::default()
    };
    assert_eq!(
        Gradient::from_proto(&missing_size).unwrap_err(),
        "a gradient without its size"
    );
}

#[test]
fn gradient_shifted_threshold_current_factor_and_polarity() {
    let nmos_place = Place {
        device: "MN".into(),
        polarity: Polarity::Nmos,
        x: -2000.0,
        y: 5000.0,
        instance: String::new(),
    };
    let pmos_place = Place {
        device: "MP".into(),
        polarity: Polarity::Pmos,
        x: 0.0,
        y: 5000.0,
        instance: String::new(),
    };
    let nodes = ["y", "a", "vss", "vss"];

    // Threshold NMOS: positive shift lowers gate voltage via V source +shift.
    let g_n = Gradient::new(Parameter::Threshold, Polarity::Nmos, 1.0, 0.0, 10.0).unwrap();
    assert_eq!(
        gradient::shifted(&g_n, &nmos_place, "XMN_f0", nodes, None, None),
        Shifted {
            nodes: [
                "y".into(),
                "XMN_f0_gradient_gate".into(),
                "vss".into(),
                "vss".into()
            ],
            scale: 1.0,
            lines: vec!["VXMN_f0_gradient a XMN_f0_gradient_gate DC -2e-05".into()],
        }
    );

    // Opposite polarity left completely unchanged.
    assert_eq!(
        gradient::shifted(&g_n, &pmos_place, "XMP_f0", nodes, None, None),
        Shifted {
            nodes: nodes.map(str::to_string),
            scale: 1.0,
            lines: Vec::new(),
        }
    );
    assert_eq!(g_n.shift(&pmos_place), 0.0);

    // Threshold PMOS: sign is -1.0, plus custom gate/source override names.
    let g_p = Gradient::new(Parameter::Threshold, Polarity::Pmos, 0.0, 1.0, 10.0).unwrap();
    assert_eq!(
        gradient::shifted(
            &g_p,
            &pmos_place,
            "XMP_f0",
            ["y", "a", "vdd", "vdd"],
            Some("XMP_f0_gradient_gate_2"),
            Some("VXMP_f0_gradient_1"),
        ),
        Shifted {
            nodes: [
                "y".into(),
                "XMP_f0_gradient_gate_2".into(),
                "vdd".into(),
                "vdd".into()
            ],
            scale: 1.0,
            lines: vec!["VXMP_f0_gradient_1 a XMP_f0_gradient_gate_2 DC -5e-05".into()],
        }
    );

    // Current factor scales m by 1 - shift with no extra lines.
    let g_cf = Gradient::new(Parameter::CurrentFactor, Polarity::Pmos, 0.0, 1.0, 10.0).unwrap();
    let shifted_cf = gradient::shifted(&g_cf, &pmos_place, "XMP_f0", nodes, None, None);
    assert_eq!(shifted_cf.nodes, nodes.map(str::to_string));
    assert_eq!(shifted_cf.scale, 1.0 - 5e-5);
    assert!(shifted_cf.lines.is_empty());
}

#[test]
fn float_spelling_edge_cases_negative_zero_subnormals_boundaries_and_ties() {
    // 1. Signed zero (-0.0 vs +0.0) in gradient::shifted:
    //    PMOS at origin has shift = +0.0, sign = -1.0 -> sign * shift = -0.0.
    let origin_n = Place {
        device: "MN".into(),
        polarity: Polarity::Nmos,
        x: 0.0,
        y: 0.0,
        instance: "X0".into(),
    };
    let origin_p = Place {
        device: "MP".into(),
        polarity: Polarity::Pmos,
        x: 0.0,
        y: 0.0,
        instance: "X1".into(),
    };
    let g_n = Gradient::new(Parameter::Threshold, Polarity::Nmos, 1.0, 0.0, 10.0).unwrap();
    let g_p = Gradient::new(Parameter::Threshold, Polarity::Pmos, 1.0, 0.0, 10.0).unwrap();
    let g_n_neg = Gradient::new(Parameter::Threshold, Polarity::Nmos, 1.0, 0.0, -10.0).unwrap();
    let g_p_neg = Gradient::new(Parameter::Threshold, Polarity::Pmos, 1.0, 0.0, -10.0).unwrap();
    let nodes = ["d", "g", "s", "b"];

    assert_eq!(
        gradient::shifted(&g_n, &origin_n, "X0", nodes, None, None).lines,
        vec!["VX0_gradient g X0_gradient_gate DC 0.0"]
    );
    assert_eq!(
        gradient::shifted(&g_p, &origin_p, "X1", nodes, None, None).lines,
        vec!["VX1_gradient g X1_gradient_gate DC -0.0"]
    );
    assert_eq!(
        gradient::shifted(&g_n_neg, &origin_n, "X0", nodes, None, None).lines,
        vec!["VX0_gradient g X0_gradient_gate DC -0.0"]
    );
    assert_eq!(
        gradient::shifted(&g_p_neg, &origin_p, "X1", nodes, None, None).lines,
        vec!["VX1_gradient g X1_gradient_gate DC 0.0"]
    );

    // 2. Subnormals in gradient::shifted and stress::written.
    let min_subnormal = f64::from_bits(1); // 5e-324
    let half_min_normal = f64::MIN_POSITIVE / 2.0; // 1.1125369292536007e-308
    assert_eq!(stress::written(0.0).unwrap(), "(0.0)");
    assert_eq!(stress::written(-0.0).unwrap(), "(-0.0)");
    assert_eq!(stress::written(min_subnormal).unwrap(), "(5e-324)");
    assert_eq!(stress::written(-min_subnormal).unwrap(), "(-5e-324)");
    assert_eq!(
        stress::written(half_min_normal).unwrap(),
        "(1.1125369292536007e-308)"
    );
    assert_eq!(
        stress::written(f64::NAN).unwrap_err(),
        "not a finite number: nan"
    );
    assert_eq!(
        stress::written(f64::INFINITY).unwrap_err(),
        "not a finite number: inf"
    );
    assert_eq!(
        stress::written(f64::NEG_INFINITY).unwrap_err(),
        "not a finite number: -inf"
    );

    // Subnormal gradient shift: size = 1e-305, x = 1e-9 nm -> ~1e-323 subnormal.
    let sub_place = Place {
        device: "MN".into(),
        polarity: Polarity::Nmos,
        x: 1.0,
        y: 0.0,
        instance: "X0".into(),
    };
    let g_sub = Gradient::new(Parameter::Threshold, Polarity::Nmos, 1.0, 0.0, 1e-314).unwrap();
    let expected_sub = 1e-314_f64 * 1.0 * 1e-9;
    assert!(expected_sub.is_subnormal());
    assert_eq!(
        gradient::shifted(&g_sub, &sub_place, "X0", nodes, None, None).lines,
        vec![format!(
            "VX0_gradient g X0_gradient_gate DC {}",
            ledare_literals::float(expected_sub)
        )]
    );

    // 3. Scientific/fixed exponent boundaries of Python float repr (point <= -4
    //    or point > 16) and half-to-even ties.
    for (value, expected) in [
        (1e-5, "(1e-05)"),
        (9.999999999999999e-5, "(9.999999999999999e-05)"),
        (1e-4, "(0.0001)"),
        (1e6, "(1000000.0)"),
        (1e12, "(1000000000000.0)"),
        (1e15, "(1000000000000000.0)"),
        (9.999999999999998e15, "(9999999999999998.0)"),
        (1e16, "(1e+16)"),
        // Half-to-even tie: 8908770121232665 / 4 = 2227192530308166.25 -> ...166.2,
        // not Rust's shortest ...166.3.
        (2_227_192_530_308_166.0 + 0.25, "(2227192530308166.2)"),
    ] {
        assert_eq!(stress::written(value).unwrap(), expected, "{value:?}");
    }

    // 4. Exponent boundaries of Gradient::describe (`:g`: [-4, 6)).
    let g_e_minus_5 = Gradient::new(Parameter::Threshold, Polarity::Nmos, 1.0, 0.0, 1e-5).unwrap();
    assert_eq!(
        g_e_minus_5.describe(),
        "NMOS threshold gradient 1e-05 V/m along (1, 0)"
    );
    let g_e_minus_4 = Gradient::new(Parameter::Threshold, Polarity::Nmos, 1.0, 0.0, 1e-4).unwrap();
    assert_eq!(
        g_e_minus_4.describe(),
        "NMOS threshold gradient 0.0001 V/m along (1, 0)"
    );
    let g_e6 = Gradient::new(Parameter::Threshold, Polarity::Nmos, 1.0, 0.0, 1e6).unwrap();
    assert_eq!(
        g_e6.describe(),
        "NMOS threshold gradient 1e+06 V/m along (1, 0)"
    );
    let g_neg_zero = Gradient::new(Parameter::Threshold, Polarity::Nmos, -0.0, 1.0, -0.0).unwrap();
    assert_eq!(
        g_neg_zero.describe(),
        "NMOS threshold gradient -0 V/m along (-0, 1)"
    );
}

#[test]
fn stress_shift_matches_bsim4_form_and_reference() {
    for c in [SKY_N, SKY_P] {
        let (vth, mobility) = stress::shift(&c, 1e-6, 2.8e-7, 4.4e-7, 4.4e-7, 1.0);
        assert!(vth.abs() < 1e-15, "vth={vth}");
        assert!((mobility - 1.0).abs() < 1e-15, "mobility={mobility}");
    }

    let (w, l) = (1e-6, 2.8e-7);
    let od = 1.0 / (2.7e-7 + 1.4e-7) + 1.0 / (4.4e-7 + 1.4e-7);
    let reference = 2.0 / (4.4e-7 + 1.4e-7);
    let (vth_n, mob_n) = stress::shift(&SKY_N, w, l, 2.7e-7, 4.4e-7, 1.0);
    assert!((vth_n - 9.8e-9 / 1.2 * (od - reference)).abs() < 1e-12);
    assert!((mob_n - (1.0 - 2.7e-8 * od) / (1.0 - 2.7e-8 * reference)).abs() < 1e-12);
    assert!(vth_n > 0.0);
    assert!(mob_n < 1.0);

    let (_, mob_p) = stress::shift(&SKY_P, w, l, 2.7e-7, 4.4e-7, 1.0);
    assert!((mob_p - (1.0 + 4.5e-8 / 1.25 * od) / (1.0 + 4.5e-8 / 1.25 * reference)).abs() < 1e-12);
    assert!(mob_p > 1.0);

    // Scale linearly scales coefficients; scale 0.0 gives (0.0, 1.0).
    let whole = stress::shift(&SKY_N, 1e-6, 2.8e-7, 2.7e-7, 2.7e-7, 1.0);
    let half = stress::shift(&SKY_N, 1e-6, 2.8e-7, 2.7e-7, 2.7e-7, 0.5);
    assert!((half.0 - whole.0 / 2.0).abs() < 1e-15);
    assert_eq!(
        stress::shift(&SKY_N, 1e-6, 2.8e-7, 2.7e-7, 2.7e-7, 0.0),
        (0.0, 1.0)
    );
}

#[test]
fn stress_lines_match_python_exact_param_text_and_netlister_prefix() {
    assert!(PARAMETER.starts_with(external_spice::NETLISTER));
    assert!(THRESHOLD.starts_with(external_spice::NETLISTER));
    assert!(MOBILITY.starts_with(external_spice::NETLISTER));

    let emitted = stress::lines(&SKY_N, 1.0).unwrap();
    for line in &emitted {
        let name = line
            .strip_prefix(".param ")
            .expect(".param prefix")
            .split_once('=')
            .expect("=")
            .0;
        assert!(name.starts_with(external_spice::NETLISTER), "{name}");
    }
    assert_eq!(
        emitted,
        vec![
            ".param ledare_stress_on='((sa>0)&&(sb>0)&&(nf==1))?ledare_stress:0'",
            ".param ledare_stress_od='1/(sa+l/2)+1/(sb+l/2)'",
            ".param ledare_stress_odref='2/((4.4e-07)+l/2)'",
            ".param ledare_stress_dvth0='ledare_stress_on*(9.8e-09)/(1+(2e-07)/w)*(ledare_stress_od-ledare_stress_odref)'",
            ".param ledare_stress_ku0='ledare_stress_on*(-2.7e-08)/(1+(0.0)/w)'",
            ".param ledare_stress_mulu0='(1+ledare_stress_ku0*ledare_stress_od)/(1+ledare_stress_ku0*ledare_stress_odref)'",
        ]
    );

    // Length unit 1e-6 scales the written constants by 1e6.
    let emitted_um = stress::lines(&SKY_P, 1e-6).unwrap();
    assert_eq!(
        emitted_um[2],
        format!(
            ".param ledare_stress_odref='2/({}+l/2)'",
            stress::written(SKY_P.reference / 1e-6).unwrap()
        )
    );

    // Zero length_unit_m produces non-finite division -> refused cleanly.
    assert!(stress::lines(&SKY_N, 0.0).is_err());
}

/// Evaluates the exact arithmetic expressions emitted by `stress::lines`
/// (mirroring `stress_test.py`'s `_evaluated`), checking every `(unit,
/// coefficients, scale, nf)` and zero `sa`/`sb` case against `stress::shift`.
#[test]
fn stress_lines_evaluate_to_shift_across_units_scales_nf_and_zero_diffusion() {
    fn eval_expr(expr: &str, vars: &std::collections::HashMap<String, f64>) -> f64 {
        let s = expr.trim();
        if let Some((cond, rest)) = s.split_once('?') {
            let (then_br, else_br) = rest.split_once(':').expect("ternary ':'");
            let cond_ok = cond
                .trim()
                .strip_prefix('(')
                .and_then(|c| c.strip_suffix(')'))
                .unwrap_or(cond)
                .split("&&")
                .all(|part| {
                    let p = part
                        .trim()
                        .strip_prefix('(')
                        .and_then(|c| c.strip_suffix(')'))
                        .unwrap_or(part.trim());
                    if let Some((lhs, rhs)) = p.split_once("==") {
                        eval_expr(lhs, vars) == eval_expr(rhs, vars)
                    } else if let Some((lhs, rhs)) = p.split_once('>') {
                        eval_expr(lhs, vars) > eval_expr(rhs, vars)
                    } else {
                        panic!("unexpected condition: {p}");
                    }
                });
            return eval_expr(if cond_ok { then_br } else { else_br }, vars);
        }
        // Recursive-descent parser for +, -, *, /, unary -, parentheses, numbers, vars.
        let bytes = s.as_bytes();
        fn parse_add(
            b: &[u8],
            pos: &mut usize,
            vars: &std::collections::HashMap<String, f64>,
        ) -> f64 {
            let mut val = parse_mul(b, pos, vars);
            while *pos < b.len() {
                match b[*pos] {
                    b'+' => {
                        *pos += 1;
                        val += parse_mul(b, pos, vars);
                    }
                    b'-' => {
                        *pos += 1;
                        val -= parse_mul(b, pos, vars);
                    }
                    _ => break,
                }
            }
            val
        }
        fn parse_mul(
            b: &[u8],
            pos: &mut usize,
            vars: &std::collections::HashMap<String, f64>,
        ) -> f64 {
            let mut val = parse_unary(b, pos, vars);
            while *pos < b.len() {
                match b[*pos] {
                    b'*' => {
                        *pos += 1;
                        val *= parse_unary(b, pos, vars);
                    }
                    b'/' => {
                        *pos += 1;
                        val /= parse_unary(b, pos, vars);
                    }
                    _ => break,
                }
            }
            val
        }
        fn parse_unary(
            b: &[u8],
            pos: &mut usize,
            vars: &std::collections::HashMap<String, f64>,
        ) -> f64 {
            if *pos < b.len() && b[*pos] == b'-' {
                *pos += 1;
                return -parse_unary(b, pos, vars);
            }
            parse_atom(b, pos, vars)
        }
        fn parse_atom(
            b: &[u8],
            pos: &mut usize,
            vars: &std::collections::HashMap<String, f64>,
        ) -> f64 {
            if b[*pos] == b'(' {
                *pos += 1;
                let val = parse_add(b, pos, vars);
                assert_eq!(b[*pos], b')');
                *pos += 1;
                return val;
            }
            let start = *pos;
            if b[*pos].is_ascii_digit() || b[*pos] == b'.' {
                while *pos < b.len() && (b[*pos].is_ascii_digit() || b[*pos] == b'.') {
                    *pos += 1;
                }
                if *pos < b.len() && (b[*pos] == b'e' || b[*pos] == b'E') {
                    *pos += 1;
                    if *pos < b.len() && (b[*pos] == b'+' || b[*pos] == b'-') {
                        *pos += 1;
                    }
                    while *pos < b.len() && b[*pos].is_ascii_digit() {
                        *pos += 1;
                    }
                }
                return std::str::from_utf8(&b[start..*pos])
                    .unwrap()
                    .parse::<f64>()
                    .unwrap();
            }
            while *pos < b.len() && (b[*pos].is_ascii_alphanumeric() || b[*pos] == b'_') {
                *pos += 1;
            }
            let ident = std::str::from_utf8(&b[start..*pos]).unwrap();
            *vars
                .get(ident)
                .unwrap_or_else(|| panic!("unknown variable {ident:?}"))
        }
        let mut pos = 0;
        let result = parse_add(bytes, &mut pos, vars);
        assert_eq!(pos, bytes.len(), "trailing text in {s:?}");
        result
    }

    fn eval_lines(
        lines: &[String],
        given: &[(&str, f64)],
    ) -> std::collections::HashMap<String, f64> {
        let mut names: std::collections::HashMap<String, f64> =
            given.iter().map(|(k, v)| ((*k).to_string(), *v)).collect();
        let mut assigned = std::collections::HashMap::new();
        for line in lines {
            let (name, rhs) = line
                .strip_prefix(".param ")
                .expect(".param")
                .split_once('=')
                .expect("=");
            let expr = rhs.trim_matches('\'');
            let val = eval_expr(expr, &names);
            names.insert(name.to_string(), val);
            assigned.insert(name.to_string(), val);
        }
        assigned
    }

    for (unit, (w, l, sa, sb)) in [
        (1.0, (1e-6, 2.8e-7, 2.7e-7, 4.4e-7)),
        (1e-6, (1.0, 0.28, 0.27, 0.44)),
    ] {
        for c in [SKY_N, SKY_P] {
            let param_lines = stress::lines(&c, unit).unwrap();
            for (scale, nf) in [(1.0, 1.0), (0.5, 1.0), (0.0, 1.0), (1.0, 2.0)] {
                let values = eval_lines(
                    &param_lines,
                    &[
                        ("w", w),
                        ("l", l),
                        ("sa", sa),
                        ("sb", sb),
                        ("nf", nf),
                        (PARAMETER, scale),
                    ],
                );
                let eff_scale = if nf == 1.0 { scale } else { 0.0 };
                let (vth, mobility) =
                    stress::shift(&c, w * unit, l * unit, sa * unit, sb * unit, eff_scale);
                let got_vth = values[THRESHOLD];
                let got_mob = values[MOBILITY];
                assert!(
                    (got_vth - vth).abs() <= 1e-12 * vth.abs().max(1.0) || vth.abs() < 1e-15,
                    "vth mismatch: got={got_vth}, want={vth}"
                );
                assert!(
                    (got_mob - mobility).abs() <= 1e-12 * mobility.abs().max(1.0),
                    "mobility mismatch: got={got_mob}, want={mobility}"
                );
                assert!(values.keys().all(|k| k.starts_with(PARAMETER)));
            }
        }
    }

    // Zero sa or sb disables stress cleanly (vth = 0.0, mobility = 1.0).
    let param_lines = stress::lines(&SKY_N, 1.0).unwrap();
    for (sa, sb) in [(0.0, 4.4e-7), (4.4e-7, 0.0)] {
        let values = eval_lines(
            &param_lines,
            &[
                ("w", 1e-6),
                ("l", 2.8e-7),
                ("sa", sa),
                ("sb", sb),
                ("nf", 1.0),
                (PARAMETER, 1.0),
            ],
        );
        assert_eq!(values[THRESHOLD], 0.0);
        assert_eq!(values[MOBILITY], 1.0);
    }
}

#[test]
fn stress_fingers_counts_eligible_and_refuses_missing_sa_sb() {
    let spice = parse_gf180(
        ".subckt c d g s b\n\
         X0 d g s b nfet_03v3 w=1u l=0.28u sa=1u sb=1u\n\
         X1 d g s b pfet_03v3 w=1u l=0.28u sa=1u sb=0.5u\n\
         X2 d g s b nfet_03v3 w=1u l=0.28u sa=0 sb=0\n\
         X3 d g s b nfet_06v0 w=1u l=1u sa=1u sb=1u\n\
         R0 d g 1\n\
         .ends\n",
    );
    let cells: HashSet<String> = ["nfet_03v3", "pfet_03v3"]
        .into_iter()
        .map(str::to_string)
        .collect();
    assert_eq!(stress::fingers(&spice, &cells).unwrap(), 2);
    assert_eq!(stress::fingers(&spice, &HashSet::new()).unwrap(), 0);

    let missing_sa = parse_gf180(
        ".subckt c d g s b\n\
         X0 d g s b nfet_03v3 w=1u l=0.28u\n\
         .ends\n",
    );
    let nfet: HashSet<String> = ["nfet_03v3".to_string()].into_iter().collect();
    assert_eq!(
        stress::fingers(&missing_sa, &nfet).unwrap_err(),
        "c: line 2: X0 has no 'sa'"
    );

    let missing_sb = parse_gf180(
        ".subckt c d g s b\n\
         X0 d g s b nfet_03v3 w=1u l=0.28u sa=1u\n\
         .ends\n",
    );
    assert_eq!(
        stress::fingers(&missing_sb, &nfet).unwrap_err(),
        "c: line 2: X0 has no 'sb'"
    );
}

#[test]
fn apply_stress_and_count_mosfets_match_spice_writer() {
    let pdk = gf180_pdk(true);
    let no_stress_pdk = gf180_pdk(false);
    let text = ".subckt inverter a y vdd vss\n\
                X0 y a vss vss nfet_03v3 w=1e-6 l=2.8e-7 sa=3e-7 sb=4.4e-7\n\
                X1 y a vdd vdd pfet_03v3 w=2e-6 l=2.8e-7 sa=0 sb=4.4e-7\n\
                R0 a y 2.0\n\
                .ends inverter\n";
    let vocab = external_spice::vocabulary(Some(pdk.parts())).unwrap();
    let spice = external_spice::parse("inverter", text, &vocab, false).unwrap();

    // count_mosfets: 2 MOSFET X cards, only X0 has sa > 0 && sb > 0 && nf == 1.
    assert_eq!(
        stress::count_mosfets(&spice, Some(&pdk)).unwrap(),
        Mosfets {
            instances: 2,
            fingers: 1
        }
    );
    assert_eq!(
        stress::count_mosfets(&spice, None).unwrap(),
        Mosfets {
            instances: 0,
            fingers: 0
        }
    );

    // count_mosfets excludes nf != 1 from eligible fingers while counting it in instances.
    let multi_nf_spice = external_spice::Spice {
        head: Vec::new(),
        subckt: "multi".into(),
        pins: vec!["d".into(), "g".into(), "s".into(), "b".into()],
        widths: vec![4],
        body: vec![
            external_spice::Item::Card(external_spice::Card {
                words: vec![
                    "X0".into(),
                    "d".into(),
                    "g".into(),
                    "s".into(),
                    "b".into(),
                    "nfet_03v3".into(),
                    "w=1u".into(),
                    "l=0.28u".into(),
                    "sa=1u".into(),
                    "sb=1u".into(),
                    "nf=2".into(),
                ],
                line: 2,
                comment: String::new(),
            }),
            external_spice::Item::Card(external_spice::Card {
                words: vec![
                    "X1".into(),
                    "d".into(),
                    "g".into(),
                    "s".into(),
                    "b".into(),
                    "nfet_03v3".into(),
                    "w=1u".into(),
                    "l=0.28u".into(),
                    "sa=1u".into(),
                    "sb=1u".into(),
                    "nf=1".into(),
                ],
                line: 3,
                comment: String::new(),
            }),
        ],
        ends: vec![".ends".into()],
        tail: Vec::new(),
    };
    assert_eq!(
        stress::count_mosfets(&multi_nf_spice, Some(&pdk)).unwrap(),
        Mosfets {
            instances: 2,
            fingers: 1
        }
    );

    // apply_stress on a module with zero MOSFETs leaves `written` empty.
    let resistor_only = external_spice::parse(
        "res_only",
        ".subckt res_only a b\nR0 a b 10\n.ends\n",
        &vocab,
        false,
    )
    .unwrap();
    let mut res_cards: Vec<Vec<String>> = resistor_only.cards().map(|c| c.words.clone()).collect();
    let mut res_written = Vec::new();
    stress::apply_stress(
        "res_only",
        &resistor_only,
        &mut res_cards,
        Some(&pdk),
        Some(1.0),
        Some(&mut res_written),
    )
    .unwrap();
    assert!(res_written.is_empty());

    // apply_stress with scale 0.5 appends ledare_stress=0.5 to X0 and X1, not R0.
    let mut cards: Vec<Vec<String>> = spice.cards().map(|c| c.words.clone()).collect();
    let mut written = Vec::new();
    stress::apply_stress(
        "inverter",
        &spice,
        &mut cards,
        Some(&pdk),
        Some(0.5),
        Some(&mut written),
    )
    .unwrap();
    assert_eq!(
        cards[0].last().map(String::as_str),
        Some("ledare_stress=0.5")
    );
    assert_eq!(
        cards[1].last().map(String::as_str),
        Some("ledare_stress=0.5")
    );
    assert_eq!(cards[2], vec!["R0", "a", "y", "2.0"]);
    assert_eq!(
        written,
        vec![Stressed {
            module: "inverter".into(),
            instances: 2,
            scaled: 2,
            scales: vec![0.5],
        }]
    );

    // apply_stress with -0.0 preserves signed zero in ledare_literals::float.
    let mut cards_neg0: Vec<Vec<String>> = spice.cards().map(|c| c.words.clone()).collect();
    stress::apply_stress(
        "inverter",
        &spice,
        &mut cards_neg0,
        Some(&pdk),
        Some(-0.0),
        None,
    )
    .unwrap();
    assert_eq!(
        cards_neg0[0].last().map(String::as_str),
        Some("ledare_stress=-0.0")
    );

    // Missing scale on PDK with stress_subcircuits -> refused naming line & card.
    let mut cards_err: Vec<Vec<String>> = spice.cards().map(|c| c.words.clone()).collect();
    let err = stress::apply_stress("inverter", &spice, &mut cards_err, Some(&pdk), None, None)
        .unwrap_err();
    assert!(
        err.contains(
            "inverter: line 2: X0 is an instance of a MOSFET of the PDK's classes without a scale"
        ),
        "unexpected error: {err}"
    );

    // Scale provided on PDK without stress_subcircuits -> refused.
    let mut cards_nostress: Vec<Vec<String>> = spice.cards().map(|c| c.words.clone()).collect();
    let err = stress::apply_stress(
        "inverter",
        &spice,
        &mut cards_nostress,
        Some(&no_stress_pdk),
        Some(1.0),
        None,
    )
    .unwrap_err();
    assert!(err.contains("take none"), "unexpected error: {err}");

    // None scale on PDK without stress_subcircuits -> untouched no-op.
    stress::apply_stress(
        "inverter",
        &spice,
        &mut cards_nostress,
        Some(&no_stress_pdk),
        None,
        None,
    )
    .unwrap();
    assert_eq!(
        cards_nostress[0].last().map(String::as_str),
        Some("sb=4.4e-7")
    );

    // Subcircuit named after a PDK MOSFET cell -> refused.
    let shadowed = external_spice::parse(
        "inverter",
        ".subckt nfet_03v3 a y vdd vss\n\
         X0 y a vss vss nfet_03v3 w=1e-6 l=2.8e-7 sa=3e-7 sb=4.4e-7\n\
         .ends\n",
        &vocab,
        false,
    )
    .unwrap();
    let mut shadowed_cards: Vec<Vec<String>> = shadowed.cards().map(|c| c.words.clone()).collect();
    let err = stress::apply_stress(
        "inverter",
        &shadowed,
        &mut shadowed_cards,
        Some(&pdk),
        Some(1.0),
        None,
    )
    .unwrap_err();
    assert!(err.contains("defines nfet_03v3"), "unexpected error: {err}");
}

/// Replaces `ledare/sim/compile/compare_test.py::test_stress_dedup_distinguishes_positive_and_negative_zero_scale`:
/// `+0.0` and `-0.0` `stress_scale` values keep their distinct sign bits and
/// exact `ledare_stress=...` text in `apply_stress`, and never collapse into one.
#[test]
fn stress_apply_distinguishes_positive_and_negative_zero_scale() {
    let pdk = gf180_pdk(true);
    let text = ".subckt dut a y\n\
                X0 y a a a nfet_03v3 w=1e-6 l=2.8e-7 sa=3e-7 sb=4.4e-7\n\
                .ends dut\n";
    let vocab = external_spice::vocabulary(Some(pdk.parts())).unwrap();
    let spice = external_spice::parse("dut", text, &vocab, false).unwrap();

    for (scale, expected_param, expected_bits) in [
        (0.0_f64, "ledare_stress=0.0", 0.0_f64.to_bits()),
        (-0.0_f64, "ledare_stress=-0.0", (-0.0_f64).to_bits()),
    ] {
        let mut cards: Vec<Vec<String>> = spice.cards().map(|c| c.words.clone()).collect();
        let mut written = Vec::new();
        stress::apply_stress(
            "dut",
            &spice,
            &mut cards,
            Some(&pdk),
            Some(scale),
            Some(&mut written),
        )
        .expect("apply stress");
        assert_eq!(
            cards,
            vec![vec![
                "X0",
                "y",
                "a",
                "a",
                "a",
                "nfet_03v3",
                "w=1e-6",
                "l=2.8e-7",
                "sa=3e-7",
                "sb=4.4e-7",
                expected_param,
            ]]
        );
        assert_eq!(
            written,
            vec![Stressed {
                module: "dut".to_string(),
                instances: 1,
                scaled: 1,
                scales: vec![scale],
            }]
        );
        assert_eq!(written[0].scales[0].to_bits(), expected_bits);
    }
}

#[test]
fn readback_commands_tags_and_named_refusals() {
    assert_eq!(PARAMETERS, ["w", "l", "sa", "sb", "nf", "delvto", "mulu0"]);
    assert_eq!(NEGATED, "n");

    // Tags for nominal (seed 0) and Monte Carlo (seed > 0), negated or not.
    assert_eq!(readback::tags(0, false), vec!["0"]);
    assert_eq!(readback::tags(0, true), vec!["0"]);
    assert_eq!(readback::tags(3, false), vec!["3"]);
    assert_eq!(readback::tags(3, true), vec!["3", "3n"]);

    // Known source lookup and refusals (`named`).
    let source = readback::named("show").unwrap();
    assert_eq!(source, Source::Shown);
    assert_eq!(source.name(), "show");
    assert_eq!(
        readback::named("other").unwrap_err(),
        "unknown read-back source 'other' (known: 'show')"
    );
    assert_eq!(
        readback::named("").unwrap_err(),
        "unknown read-back source '' (known: 'show')"
    );
    assert_eq!(
        readback::named("Show").unwrap_err(),
        "unknown read-back source 'Show' (known: 'show')"
    );
    assert_eq!(
        readback::named("it's").unwrap_err(),
        "unknown read-back source 'it\\'s' (known: 'show')"
    );

    // `Shown`'s written commands and outputs.
    assert_eq!(
        source.written("3n", "@LEDARE_OUTPUT@"),
        Written {
            commands: vec![
                "set show_exact".into(),
                "show m : w l sa sb nf delvto mulu0 > @LEDARE_OUTPUT@/stress_3n.show".into(),
            ],
            outputs: vec![Output {
                name: "stress_3n.show".into(),
                text: true,
                ..Default::default()
            }],
        }
    );

    // Path joining edge cases matching pathlib.PurePosixPath(directory) / output.
    for (dir, expected) in [
        ("@LEDARE_OUTPUT@/", "@LEDARE_OUTPUT@/stress_0.show"),
        ("@LEDARE_OUTPUT@//.", "@LEDARE_OUTPUT@/stress_0.show"),
        (".", "stress_0.show"),
        ("./", "stress_0.show"),
        (".//.", "stress_0.show"),
        ("", "stress_0.show"),
        ("/", "/stress_0.show"),
        ("//", "//stress_0.show"),
        ("///", "/stress_0.show"),
        ("//a/b", "//a/b/stress_0.show"),
        ("//./a", "//a/stress_0.show"),
        ("///a/b", "/a/b/stress_0.show"),
        ("/a//b/./c/", "/a/b/c/stress_0.show"),
        ("run//./out", "run/out/stress_0.show"),
        ("./run/./out/.", "run/out/stress_0.show"),
        ("run/../out", "run/../out/stress_0.show"),
        ("/../out", "/../out/stress_0.show"),
        ("dir/.hidden/out", "dir/.hidden/out/stress_0.show"),
    ] {
        assert_eq!(
            source.written("0", dir).commands[1],
            format!("show m : w l sa sb nf delvto mulu0 > {expected}"),
            "directory={dir:?}"
        );
    }
}
