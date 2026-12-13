// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Tests for `sim_names` (every row of the card-rule and label tables in
//! `docs/proposals/done/pdk_packages.md`, plus the vocabulary-free probe walk
//! and buffa round-trips of the new step-6 protos).

use std::collections::HashSet;

use buffa::{EnumValue, Message, MessageField};
use circuit_rust_proto::ledare::{
    Device as CircuitDevice, Instance, Module, Mosfet, Netlist, Package, PdkDiode, Port, device,
    module, port,
};
use compile_rust_proto::ledare::sim::{Analysis, Condition, Fixture, Simulation, analysis};
use index_rust_proto::ledare::sim::{
    Bindings, Bound, Compiled, Covered, Located, Member, Outputs, Vectors,
};
use kept_rust_proto::ledare::sim::Kept;
use quantity_rust_proto::ledare::Quantity;
use request_rust_proto::ledare::toolbox::ngspice::{
    Coefficients, ListedDevice, Named, Output, ReadBack, SessionRequest, Table, output,
};
use result_rust_proto::ledare::sim::{Count, Device, DeviceValue, Devices, Record, Values};
use sim_names::{
    Card, CardBody, CardNames, CellDevicePath, Identity, InstanceStep, Kind, NameError, Part, Role,
    card_components, cell_device_paths, escape_component, field_name, format_path, is_ledare_name,
    is_quantity, kind_of_quantity, label, probed, probed_with, quantities, saved_quantity,
    stripped_card_name,
};
use simulations_rust_proto::ledare::sim::{StageSimulation, StageSimulations, TakenEstimate};
use vector_rust_proto::ledare::sim::Vector;

// ---------------------------------------------------------------------------
// Test data representing both PDKs' cell vocabularies (passed as test data;
// `sim_names` itself reads no PDK vocabulary).
// ---------------------------------------------------------------------------

#[derive(Clone, Copy)]
struct PdkTestVocab {
    mosfet_subcircuit: bool,
    diode_subcircuit: bool,
    nmos_cell: &'static str,
    diode_cell: &'static str,
    mosfet_cell_devices: &'static [&'static str],
    resistor_cell_devices: &'static [&'static str],
    capacitor_cell_devices: &'static [&'static str],
    diode_cell_devices: &'static [&'static str],
}

const SKY130A_TEST_VOCAB: PdkTestVocab = PdkTestVocab {
    mosfet_subcircuit: true,
    diode_subcircuit: true,
    nmos_cell: "sky130_fd_pr__nfet_01v8",
    diode_cell: "sky130_fd_pr__diode_pw2nd_05v5",
    mosfet_cell_devices: &["msky130_fd_pr__nfet_01v8"],
    resistor_cell_devices: &["brend", "brhrpoly_0p35", "c1", "c2"],
    capacitor_cell_devices: &["c1", "rs1", "rs2"],
    diode_cell_devices: &["d0"],
};

const GF180MCUD_TEST_VOCAB: PdkTestVocab = PdkTestVocab {
    mosfet_subcircuit: true,
    diode_subcircuit: false,
    nmos_cell: "nfet_03v3",
    diode_cell: "diode_nd2ps_03v3",
    mosfet_cell_devices: &["m0"],
    resistor_cell_devices: &["rt1", "c1", "brb", "rt2", "c2"],
    capacitor_cell_devices: &["c_cap", "r_leak"],
    diode_cell_devices: &[],
};

/// Lowering helper for test netlist modules: maps each instance to `X<name>`
/// and each device to `<letter><name>` according to `vocab`.
fn lower_module_cards(netlist: &Netlist, vocab: PdkTestVocab) -> Vec<String> {
    let mut cards = Vec::new();
    for inst in &netlist.instances {
        cards.push(format!("X{}", inst.name));
    }
    for dev in &netlist.devices {
        let prefix = match &dev.kind {
            Some(device::Kind::Mosfet(_)) => {
                if vocab.mosfet_subcircuit {
                    "X"
                } else {
                    "M"
                }
            }
            Some(device::Kind::PdkDiode(_)) => {
                if vocab.diode_subcircuit {
                    "X"
                } else {
                    "D"
                }
            }
            Some(device::Kind::PdkResistor(_) | device::Kind::PdkCapacitor(_)) => "X",
            Some(device::Kind::IdealResistor(_)) => "R",
            Some(device::Kind::IdealCapacitor(_)) => "C",
            Some(device::Kind::IdealInductor(_)) => "L",
            Some(device::Kind::VoltageSource(_)) => "V",
            Some(device::Kind::CurrentSource(_)) => "I",
            Some(device::Kind::Vcvs(_)) => "E",
            Some(device::Kind::Vccs(_)) => "G",
            Some(device::Kind::Switch(_)) => "B",
            None => panic!("device {} has no kind", dev.name),
        };
        cards.push(format!("{prefix}{}", dev.name));
    }
    cards
}

fn port(name: &str, role: port::Role) -> Port {
    Port {
        name: name.to_string(),
        role: EnumValue::Known(role),
        ..Default::default()
    }
}

fn netlist_module(
    name: &str,
    kind: module::Kind,
    ports: Vec<Port>,
    nets: &[&str],
    instances: Vec<(&str, &str)>,
    devices: Vec<CircuitDevice>,
) -> Module {
    Module {
        name: name.to_string(),
        kind: EnumValue::Known(kind),
        ports,
        body: Some(module::Body::Netlist(Box::new(Netlist {
            nets: nets.iter().map(|s| (*s).to_string()).collect(),
            instances: instances
                .into_iter()
                .map(|(inst_name, module_name)| Instance {
                    name: inst_name.to_string(),
                    module: module_name.to_string(),
                    ..Default::default()
                })
                .collect(),
            devices,
            ..Default::default()
        }))),
        ..Default::default()
    }
}

/// A module of `ports` whose body is the typed cards of `body`.
fn typed_body_module(name: &str, ports: Vec<Port>, body: &CardBody) -> Module {
    Module {
        name: name.to_string(),
        kind: EnumValue::Known(module::Kind::MANUFACTURABLE),
        ports,
        body: Some(module::Body::Cards(Box::new(body.typed()))),
        ..Default::default()
    }
}

// ---------------------------------------------------------------------------
// 1. Plot roles, kinds, units, quantities, and every row of the vector table
// ---------------------------------------------------------------------------

#[test]
fn roles_and_kinds_round_trip_and_units_match_registry() {
    let expected_roles = [
        (Role::Op, "op"),
        (Role::Dc, "dc"),
        (Role::Ac, "ac"),
        (Role::Tran, "tran"),
        (Role::Noise, "noise"),
        (Role::Capture, "capture"),
        (Role::NoiseTotals, "noise_totals"),
    ];
    assert_eq!(Role::ALL.len(), expected_roles.len());
    for (role, text) in expected_roles {
        assert_eq!(role.as_str(), text);
        assert_eq!(role.to_string(), text);
        assert_eq!(Role::parse(text), Some(role));
    }
    assert_eq!(Role::parse("unknown"), None);
    assert_eq!(Role::parse("OP"), None);

    let expected_kinds = [
        (Kind::Time, "time", "s"),
        (Kind::Frequency, "frequency", "Hz"),
        (Kind::Voltage, "voltage", "V"),
        (Kind::Current, "current", "A"),
        (Kind::VoltageDensity, "voltage_density", "V/Hz^(1/2)"),
        (Kind::None, "none", "1"),
    ];
    assert_eq!(Kind::ALL.len(), expected_kinds.len());
    for (kind, text, unit) in expected_kinds {
        assert_eq!(kind.as_str(), text);
        assert_eq!(kind.to_string(), text);
        assert_eq!(kind.unit(), unit);
        assert_eq!(Kind::parse(text), Some(kind));
        quantity::check_unit(unit)
            .unwrap_or_else(|err| panic!("unit {unit:?} for kind {text} not in registry: {err}"));
    }
    assert_eq!(Kind::parse("resistance"), None);
}

#[test]
fn every_row_of_the_design_vector_table() {
    let saved_igidl = saved_quantity("igidl").expect("valid saved current word");
    assert_eq!(saved_igidl, "saved_igidl");

    type VectorRow<'a> = (Role, &'a str, Vec<&'a str>, &'a str, Kind, &'a str);
    let rows: Vec<VectorRow<'_>> = vec![
        // Transient time
        (
            Role::Tran,
            quantities::TIME,
            vec![],
            "time",
            Kind::Time,
            "s",
        ),
        // AC / noise frequency
        (
            Role::Ac,
            quantities::FREQUENCY,
            vec![],
            "frequency",
            Kind::Frequency,
            "Hz",
        ),
        (
            Role::Noise,
            quantities::FREQUENCY,
            vec![],
            "frequency",
            Kind::Frequency,
            "Hz",
        ),
        // DC sweep (voltage or current source)
        (
            Role::Dc,
            quantities::SWEEP,
            vec![],
            "sweep",
            Kind::Voltage,
            "V",
        ),
        (
            Role::Dc,
            quantities::SWEEP,
            vec![],
            "sweep",
            Kind::Current,
            "A",
        ),
        // Net's voltage
        (
            Role::Op,
            quantities::VOLTAGE,
            vec!["DUT", "X1", "mid"],
            "v(DUT/X1/mid)",
            Kind::Voltage,
            "V",
        ),
        // Testbench's voltage source current
        (
            Role::Op,
            quantities::CURRENT,
            vec!["VDD"],
            "i(VDD)",
            Kind::Current,
            "A",
        ),
        // MOSFET's static drain current
        (
            Role::Tran,
            quantities::CHANNEL_CURRENT,
            vec!["METERED3"],
            "METERED3[channel_current]",
            Kind::Current,
            "A",
        ),
        // Additional BSIM4 current saved by savecurrents_bsim4
        (
            Role::Tran,
            &saved_igidl,
            vec!["DUT", "M1"],
            "DUT/M1[saved_igidl]",
            Kind::Current,
            "A",
        ),
        // Noise spectra
        (
            Role::Noise,
            quantities::OUTPUT_NOISE_SPECTRUM,
            vec![],
            "output_noise_spectrum",
            Kind::VoltageDensity,
            "V/Hz^(1/2)",
        ),
        (
            Role::Noise,
            quantities::INPUT_NOISE_SPECTRUM,
            vec![],
            "input_noise_spectrum",
            Kind::VoltageDensity,
            "V/Hz^(1/2)",
        ),
        // Noise totals
        (
            Role::NoiseTotals,
            quantities::OUTPUT_NOISE_TOTAL,
            vec![],
            "output_noise_total",
            Kind::Voltage,
            "V",
        ),
        (
            Role::NoiseTotals,
            quantities::INPUT_NOISE_TOTAL,
            vec![],
            "input_noise_total",
            Kind::Voltage,
            "V",
        ),
        // Device shares of noise totals
        (
            Role::NoiseTotals,
            quantities::NOISE_TOTAL,
            vec!["DUT", "M1"],
            "DUT/M1[noise_total]",
            Kind::Voltage,
            "V",
        ),
        (
            Role::NoiseTotals,
            quantities::THERMAL_NOISE_TOTAL,
            vec!["DUT", "M1"],
            "DUT/M1[thermal_noise_total]",
            Kind::Voltage,
            "V",
        ),
        (
            Role::NoiseTotals,
            quantities::FLICKER_NOISE_TOTAL,
            vec!["DUT", "M1"],
            "DUT/M1[flicker_noise_total]",
            Kind::Voltage,
            "V",
        ),
        // Capture of a solve that failed
        (
            Role::Capture,
            quantities::NO_OPERATING_POINT,
            vec![],
            "no_operating_point",
            Kind::None,
            "1",
        ),
    ];

    for (role, quantity, path, expected_label, expected_kind, expected_unit) in rows {
        let id = Identity::new(role, quantity, path.iter().copied()).expect("valid identity");
        assert_eq!(id.label().unwrap(), expected_label);
        assert_eq!(label(quantity, &path).unwrap(), expected_label);
        assert_eq!(expected_kind.unit(), expected_unit);
        if quantity == quantities::SWEEP {
            assert_eq!(kind_of_quantity(quantity), None);
        } else {
            assert_eq!(kind_of_quantity(quantity), Some(expected_kind));
        }
    }
}

/// A label's path is a reference's: its parts joined by the references'
/// "inside", which `sim_label` states rather than links, so that the
/// solver's kernel doesn't link the references' crate
/// (proposals/done/names_and_terminals.md, "Vector labels").
#[test]
fn a_labels_separator_is_the_references_inside() {
    assert_eq!(sim_names::label::SEPARATOR, circuit_references::INSIDE);
    assert_eq!(
        label("voltage", &["DUT", "X1", "M1.d"]).unwrap(),
        format!("v({})", circuit_references::join(["DUT", "X1", "M1.d"]))
    );
}

#[test]
fn label_four_forms_and_future_quantities() {
    // Form 1: any quantity without a path -> its name.
    assert_eq!(label("time", &[] as &[&str]).unwrap(), "time");
    assert_eq!(
        label("output_noise_total", &[] as &[&str]).unwrap(),
        "output_noise_total"
    );
    assert_eq!(
        label("phase_margin", &[] as &[&str]).unwrap(),
        "phase_margin"
    );

    // Form 2: voltage with path -> v(<path>).
    assert_eq!(label("voltage", &["out"]).unwrap(), "v(out)");

    // Form 3: current with path -> i(<path>).
    assert_eq!(label("current", &["VDD"]).unwrap(), "i(VDD)");

    // Form 4: any other quantity with path -> <path>[<quantity>].
    assert_eq!(
        label("channel_current", &["METERED3"]).unwrap(),
        "METERED3[channel_current]"
    );
    assert_eq!(
        label("saved_igs", &["DUT", "M1"]).unwrap(),
        "DUT/M1[saved_igs]"
    );
    assert_eq!(
        label("gate_charge", &["DUT", "M1"]).unwrap(),
        "DUT/M1[gate_charge]"
    );
}

#[test]
fn label_escaping_and_dut_mid_vs_mid_of_dut_and_xx1_mid() {
    // DUT.mid (top-level net) beside mid of DUT (nested net).
    let top_dut_mid = Identity::voltage(Role::Op, ["DUT.mid"]).unwrap();
    let nested_mid = Identity::voltage(Role::Op, ["DUT", "mid"]).unwrap();
    assert_ne!(top_dut_mid, nested_mid);
    assert_eq!(top_dut_mid.label().unwrap(), "v(DUT.mid)");
    assert_eq!(nested_mid.label().unwrap(), "v(DUT/mid)");
    assert_ne!(top_dut_mid.label().unwrap(), nested_mid.label().unwrap());

    // Extracted node XX1.mid inside DUT (user's decision 26): one whole component.
    let extracted_xx1 = Identity::voltage(Role::Capture, ["DUT", "XX1.mid"]).unwrap();
    let schematic_x1 = Identity::voltage(Role::Capture, ["DUT", "X1", "mid"]).unwrap();
    assert_eq!(extracted_xx1.label().unwrap(), "v(DUT/XX1.mid)");
    assert_eq!(schematic_x1.label().unwrap(), "v(DUT/X1/mid)");
    assert_ne!(
        extracted_xx1.label().unwrap(),
        schematic_x1.label().unwrap()
    );

    // All six escaped characters: \, /, (, ), [, ]; a dot is a part's own.
    assert_eq!(
        escape_component(r"a\b/c(d)e[f]g.h"),
        r"a\\b\/c\(d\)e\[f\]g.h"
    );
    assert_eq!(format_path(&["DUT", "d[3]"]), r"DUT/d\[3\]");
    // A part's slash is escaped, so it is no separator.
    assert_eq!(label("voltage", &["a/b"]).unwrap(), r"v(a\/b)");
    assert_eq!(label("voltage", &["a", "b"]).unwrap(), "v(a/b)");
    assert_eq!(
        label("voltage", &["DUT", "d[3]"]).unwrap(),
        r"v(DUT/d\[3\])"
    );
    assert_eq!(label("voltage", &["DUT", "M1.d"]).unwrap(), "v(DUT/M1.d)");
    assert_eq!(label("voltage", &["DUT.M1.d"]).unwrap(), "v(DUT.M1.d)");

    // Trailing backslash before component boundary stays unambiguous.
    let a = label("voltage", &[r"a\", "b"]).unwrap();
    let b = label("voltage", &[r"a\.b"]).unwrap();
    assert_eq!(a, r"v(a\\/b)");
    assert_eq!(b, r"v(a\\.b)");
    assert_ne!(a, b);

    // Brackets inside component cannot collide with `<path>[<quantity>]`.
    let bracketed_path = label("noise_total", &["a[b]"]).unwrap();
    assert_eq!(bracketed_path, r"a\[b\][noise_total]");
}

#[test]
fn complex_vector_parts() {
    assert_eq!(Part::Real.as_str(), "real");
    assert_eq!(Part::Imaginary.as_str(), "imaginary");
    assert_eq!(Part::parse("real"), Some(Part::Real));
    assert_eq!(Part::parse("imaginary"), Some(Part::Imaginary));
    assert_eq!(Part::parse("imag"), None);

    let v_nested = Identity::voltage(Role::Ac, ["DUT", "mid"]).unwrap();
    assert_eq!(v_nested.field_name(None).unwrap(), "v(DUT/mid)");
    assert_eq!(
        v_nested.field_name(Some(Part::Real)).unwrap(),
        "real(v(DUT/mid))"
    );
    assert_eq!(
        v_nested.field_name(Some(Part::Imaginary)).unwrap(),
        "imag(v(DUT/mid))"
    );

    let v_dotted = Identity::voltage(Role::Ac, ["DUT.mid"]).unwrap();
    assert_eq!(
        v_dotted.field_name(Some(Part::Real)).unwrap(),
        "real(v(DUT.mid))"
    );
    assert_eq!(
        v_dotted.field_name(Some(Part::Imaginary)).unwrap(),
        "imag(v(DUT.mid))"
    );
    assert_ne!(
        v_nested.field_name(Some(Part::Real)).unwrap(),
        v_dotted.field_name(Some(Part::Real)).unwrap()
    );

    let freq = Identity::whole(Role::Ac, quantities::FREQUENCY).unwrap();
    assert_eq!(
        freq.field_name(Some(Part::Real)).unwrap(),
        "real(frequency)"
    );
    assert_eq!(
        freq.field_name(Some(Part::Imaginary)).unwrap(),
        "imag(frequency)"
    );

    let ch = Identity::new(Role::Ac, quantities::CHANNEL_CURRENT, ["DUT", "M1"]).unwrap();
    assert_eq!(
        field_name(&ch.label().unwrap(), Some(Part::Real)),
        "real(DUT/M1[channel_current])"
    );
    assert_eq!(
        field_name(&ch.label().unwrap(), Some(Part::Imaginary)),
        "imag(DUT/M1[channel_current])"
    );
}

#[test]
fn onoise_total_two_roles() {
    // A fixture's net named `onoise_total` in analyses and capture plots.
    let net_in_noise = Identity::voltage(Role::Noise, ["onoise_total"]).unwrap();
    let net_in_op = Identity::voltage(Role::Op, ["onoise_total"]).unwrap();
    let net_in_capture = Identity::voltage(Role::Capture, ["onoise_total"]).unwrap();

    // The noise analysis's integrated total output noise in `noise_totals`.
    let total_noise = Identity::whole(Role::NoiseTotals, quantities::OUTPUT_NOISE_TOTAL).unwrap();

    // Distinct identities across roles.
    assert_ne!(net_in_noise, total_noise);
    assert_ne!(net_in_noise, net_in_op);
    assert_ne!(net_in_op, net_in_capture);

    // Distinct labels between the net and the total output noise, even though
    // ngspice calls both `v(onoise_total)`.
    assert_eq!(net_in_noise.label().unwrap(), "v(onoise_total)");
    assert_eq!(net_in_op.label().unwrap(), "v(onoise_total)");
    assert_eq!(net_in_capture.label().unwrap(), "v(onoise_total)");
    assert_eq!(total_noise.label().unwrap(), "output_noise_total");
    assert_ne!(net_in_noise.label().unwrap(), total_noise.label().unwrap());
}

#[test]
fn invalid_quantities_and_empty_components_refused() {
    for bad in ["", "Voltage", "v(out)", "a.b", "a-b", "a[0]"] {
        assert!(!is_quantity(bad), "{bad:?} should be rejected");
        assert!(label(bad, &["x"]).is_err(), "{bad:?} should fail label");
        assert!(
            Identity::whole(Role::Op, bad).is_err(),
            "{bad:?} should fail Identity::whole"
        );
    }
    // `"saved_"` satisfies the syntactic character-set check (`is_quantity`),
    // but has an empty saved-current suffix so `kind_of_quantity` returns
    // `None` and `saved_quantity("")` refuses it.
    assert!(is_quantity("saved_"));
    assert_eq!(kind_of_quantity("saved_"), None);
    assert!(saved_quantity("").is_err());
    assert!(saved_quantity("ID").is_err());
    assert!(saved_quantity("id.0").is_err());

    assert!(label("voltage", &[""]).is_err());
    assert!(label("voltage", &["DUT", ""]).is_err());

    // `voltage` and `current` require a non-empty path everywhere:
    // `Identity::voltage`/`current`, `Identity::new`, `Identity::whole`,
    // `Identity::validate`, `Identity::label`, and `label`.
    for q in [quantities::VOLTAGE, quantities::CURRENT] {
        assert!(
            Identity::new(Role::Op, q, std::iter::empty::<&str>()).is_err(),
            "Identity::new should refuse empty path for {q}"
        );
        assert!(
            Identity::whole(Role::Op, q).is_err(),
            "Identity::whole should refuse {q}"
        );
        let manual = Identity {
            role: Role::Op,
            quantity: q.to_string(),
            path: vec![],
        };
        assert!(
            manual.validate().is_err(),
            "Identity::validate should refuse empty path for {q}"
        );
        assert!(
            manual.label().is_err(),
            "Identity::label should refuse empty path for {q}"
        );
        assert!(
            manual.field_name(None).is_err(),
            "Identity::field_name should refuse empty path for {q}"
        );
        assert!(
            label(q, &[] as &[&str]).is_err(),
            "label should refuse empty path for {q}"
        );
    }
    assert!(Identity::voltage(Role::Op, std::iter::empty::<&str>()).is_err());
    assert!(Identity::current(Role::Op, std::iter::empty::<&str>()).is_err());
}

#[test]
fn non_ascii_names_pinned() {
    // Quantities are strictly ASCII lower-case letters, digits and `_`, so
    // non-ASCII quantities are refused everywhere.
    for bad in ["Ω", "μ", "völ", "id_μ"] {
        assert!(!is_quantity(bad), "{bad:?} should be rejected");
        assert!(label(bad, &["DUT"]).is_err());
        assert!(Identity::whole(Role::Op, bad).is_err());
        assert!(saved_quantity(bad).is_err());
    }

    // Card names: `is_ledare_name` is ASCII-only, and `stripped_card_name`
    // checks byte 0 is an ASCII letter before slicing `&card[1..]`, so a
    // leading multi-byte UTF-8 character (`Ω1`, `μ1`) returns `None` cleanly
    // without panicking, and an ASCII letter followed by non-ASCII (`RΩ`,
    // `Xμ1`) also returns `None` and stays whole under the card rule.
    for non_ascii in ["Ω1", "ω1", "RΩ", "Xμ1", "mü", "R_μ"] {
        assert!(!is_ledare_name(non_ascii));
        assert_eq!(stripped_card_name(non_ascii), None);
    }
    assert_eq!(
        card_components(&["Ω1", "ω1", "RΩ", "Xμ1", "Rμ1", "XΩ1"]).unwrap(),
        vec!["Ω1", "ω1", "RΩ", "Xμ1", "Rμ1", "XΩ1"]
    );
    // ASCII case-folding still catches `RΩ` vs `rΩ`, while non-ASCII case
    // pairs (`Ω1` vs `ω1`) are not folded.
    assert!(card_components(&["RΩ", "rΩ"]).is_err());

    // Path escaping and labels iterate UTF-8 `chars()`, preserving non-ASCII
    // characters untouched while escaping only ASCII `\`, `/`, `(`, `)`, `[`, `]`.
    assert_eq!(escape_component("R_μ/a(b)[c]"), r"R_μ\/a\(b\)\[c\]");
    assert_eq!(escape_component("Ω1"), "Ω1");
    assert_eq!(format_path(&["DUT", "v_μ.1"]), "DUT/v_μ.1");
    assert_eq!(
        label(quantities::VOLTAGE, &["DUT", "v_μ.1"]).unwrap(),
        "v(DUT/v_μ.1)"
    );
    assert_eq!(
        label(quantities::NOISE_TOTAL, &["DUT", "Ω1"]).unwrap(),
        "DUT/Ω1[noise_total]"
    );
    let id = Identity::voltage(Role::Ac, ["DUT", "Ω1"]).unwrap();
    assert_eq!(id.label().unwrap(), "v(DUT/Ω1)");
    assert_eq!(id.field_name(Some(Part::Real)).unwrap(), "real(v(DUT/Ω1))");
    assert_eq!(
        id.field_name(Some(Part::Imaginary)).unwrap(),
        "imag(v(DUT/Ω1))"
    );
}

// ---------------------------------------------------------------------------
// 2. The card rule, with neighbours' letters, on a module's typed CardBody
// ---------------------------------------------------------------------------

#[test]
fn ledare_name_and_stripping_rules() {
    assert!(is_ledare_name("DUT"));
    assert!(is_ledare_name("X1"));
    assert!(is_ledare_name("M1"));
    assert!(is_ledare_name("_1"));
    assert!(is_ledare_name("X0_gradient"));

    assert!(!is_ledare_name(""));
    assert!(!is_ledare_name("0"));
    assert!(!is_ledare_name("1a"));
    assert!(!is_ledare_name("M1.d"));
    // Strictly rejects trailing newline, unlike `ledare/circuit/names.rs`.
    assert!(!is_ledare_name("M1\n"));

    assert_eq!(stripped_card_name("XDUT"), Some("DUT"));
    assert_eq!(stripped_card_name("XX1"), Some("X1"));
    assert_eq!(stripped_card_name("VVDD"), Some("VDD"));
    assert_eq!(stripped_card_name("XM1"), Some("M1"));
    assert_eq!(stripped_card_name("MM1"), Some("M1"));
    assert_eq!(stripped_card_name("DD1"), Some("D1"));
    assert_eq!(stripped_card_name("M_1"), Some("_1"));
    assert_eq!(stripped_card_name("X0"), None);
    assert_eq!(stripped_card_name("C0"), None);
    assert_eq!(stripped_card_name("R0"), None);
    assert_eq!(stripped_card_name("X"), None);
    assert_eq!(stripped_card_name("_foo"), None);
    assert_eq!(stripped_card_name(""), None);
}

#[test]
fn standard_schematic_cards_drop_element_letter() {
    // Subcircuit MOSFET PDK vs model MOSFET PDK both give `M1`.
    let subckt_pdk = CardNames::from_names(&["XDUT", "XX1", "VVDD", "XM1"]).unwrap();
    assert_eq!(subckt_pdk.get("XDUT"), Some("DUT"));
    assert_eq!(subckt_pdk.get("xdut"), Some("DUT"));
    assert_eq!(subckt_pdk.get("XX1"), Some("X1"));
    assert_eq!(subckt_pdk.get("VVDD"), Some("VDD"));
    assert_eq!(subckt_pdk.get("XM1"), Some("M1"));

    let model_pdk = CardNames::from_names(&["XDUT", "XX1", "VVDD", "MM1"]).unwrap();
    assert_eq!(model_pdk.get("MM1"), Some("M1"));
}

#[test]
fn dd1_beside_d1_on_both_pdks_cell_vocabularies() {
    // Block DUT contains instance `DD1` (of child holding net `mid`) beside
    // diode `D1` and MOSFET `M1`.
    let make_package = |vocab: PdkTestVocab| -> Package {
        let child = netlist_module(
            "child_mod",
            module::Kind::MANUFACTURABLE,
            vec![port("a", port::Role::SIGNAL)],
            &["a", "mid"],
            vec![],
            vec![],
        );
        let dut = netlist_module(
            "dut_mod",
            module::Kind::MANUFACTURABLE,
            vec![
                port("a", port::Role::SIGNAL),
                port("vss", port::Role::GROUND),
            ],
            &["a", "vss"],
            vec![("DD1", "child_mod")],
            vec![
                CircuitDevice {
                    name: "D1".to_string(),
                    kind: Some(device::Kind::PdkDiode(Box::new(PdkDiode {
                        a: "vss".to_string(),
                        c: "a".to_string(),
                        cell: vocab.diode_cell.to_string(),
                        ..Default::default()
                    }))),
                    ..Default::default()
                },
                CircuitDevice {
                    name: "M1".to_string(),
                    kind: Some(device::Kind::Mosfet(Box::new(Mosfet {
                        d: "a".to_string(),
                        g: "a".to_string(),
                        s: "vss".to_string(),
                        b: "vss".to_string(),
                        cell: vocab.nmos_cell.to_string(),
                        ..Default::default()
                    }))),
                    ..Default::default()
                },
            ],
        );
        let top = netlist_module(
            "tb",
            module::Kind::TESTBENCH,
            vec![port("vss", port::Role::GROUND)],
            &["a", "vss"],
            vec![("DUT", "dut_mod")],
            vec![],
        );
        Package {
            top: "tb".to_string(),
            modules: vec![top, dut, child],
            ..Default::default()
        }
    };

    // On gf180mcuD's vocabulary: diode D1 lowers to `DD1`, colliding with
    // `XDD1`'s stripped name `DD1`, so `XDD1` stays `XDD1` and `DD1` becomes `D1`.
    let gf_pkg = make_package(GF180MCUD_TEST_VOCAB);
    let gf_top_cards = CardNames::from_names(&lower_module_cards(
        match gf_pkg.modules[0].body.as_ref().unwrap() {
            module::Body::Netlist(n) => n,
            _ => unreachable!(),
        },
        GF180MCUD_TEST_VOCAB,
    ))
    .unwrap();
    let gf_dut_cards = CardNames::from_names(&lower_module_cards(
        match gf_pkg.modules[1].body.as_ref().unwrap() {
            module::Body::Netlist(n) => n,
            _ => unreachable!(),
        },
        GF180MCUD_TEST_VOCAB,
    ))
    .unwrap();
    assert_eq!(gf_dut_cards.get("XDD1"), Some("XDD1"));
    assert_eq!(gf_dut_cards.get("DD1"), Some("D1"));
    assert_eq!(gf_dut_cards.get("XM1"), Some("M1"));

    let gf_probed = probed_with(&gf_pkg, "DUT/DD1/mid", |_| unreachable!()).unwrap();
    let gf_card = |module: &str, instance: &str| {
        let table = match module {
            "tb" => &gf_top_cards,
            "dut_mod" => &gf_dut_cards,
            other => return Err(NameError(format!("unknown module {other}"))),
        };
        let spice = format!("X{instance}");
        table
            .get(&spice)
            .map(str::to_string)
            .ok_or_else(|| NameError(format!("missing card {spice}")))
    };
    let gf_path = gf_probed.path_with(gf_card).unwrap();
    assert_eq!(gf_path, vec!["DUT", "XDD1", "mid"]);
    assert_eq!(
        gf_probed
            .identity_with(Role::Op, gf_card)
            .unwrap()
            .label()
            .unwrap(),
        "v(DUT/XDD1/mid)"
    );

    // On sky130A's vocabulary: diode D1 lowers to `XD1`, so `XDD1` strips to
    // `DD1` and `XD1` strips to `D1`.
    let sky_pkg = make_package(SKY130A_TEST_VOCAB);
    let sky_top_cards = CardNames::from_names(&lower_module_cards(
        match sky_pkg.modules[0].body.as_ref().unwrap() {
            module::Body::Netlist(n) => n,
            _ => unreachable!(),
        },
        SKY130A_TEST_VOCAB,
    ))
    .unwrap();
    let sky_dut_cards = CardNames::from_names(&lower_module_cards(
        match sky_pkg.modules[1].body.as_ref().unwrap() {
            module::Body::Netlist(n) => n,
            _ => unreachable!(),
        },
        SKY130A_TEST_VOCAB,
    ))
    .unwrap();
    assert_eq!(sky_dut_cards.get("XDD1"), Some("DD1"));
    assert_eq!(sky_dut_cards.get("XD1"), Some("D1"));
    assert_eq!(sky_dut_cards.get("XM1"), Some("M1"));

    let sky_probed = probed_with(&sky_pkg, "DUT/DD1/mid", |_| unreachable!()).unwrap();
    let sky_card = |module: &str, instance: &str| {
        let table = match module {
            "tb" => &sky_top_cards,
            "dut_mod" => &sky_dut_cards,
            other => return Err(NameError(format!("unknown module {other}"))),
        };
        let spice = format!("X{instance}");
        table
            .get(&spice)
            .map(str::to_string)
            .ok_or_else(|| NameError(format!("missing card {spice}")))
    };
    let sky_path = sky_probed.path_with(sky_card).unwrap();
    assert_eq!(sky_path, vec!["DUT", "DD1", "mid"]);
    assert_eq!(
        sky_probed
            .identity_with(Role::Op, sky_card)
            .unwrap()
            .label()
            .unwrap(),
        "v(DUT/DD1/mid)"
    );

    // In a typed card body representing an extracted child with diode card
    // `DD1` (no `XDD1` neighbour), `DD1` also gives `D1`, matching a schematic
    // diode `D1` on either PDK.
    let gf_body = CardBody {
        cards: vec![Card::device(
            "DD1",
            GF180MCUD_TEST_VOCAB.diode_cell,
            ["vss", "a"],
            [("area", "1p"), ("pj", "4u")],
        )],
    };
    let sky_body = CardBody {
        cards: vec![Card::device(
            "XD1",
            SKY130A_TEST_VOCAB.diode_cell,
            ["vss", "a"],
            [("area", "1"), ("pj", "4")],
        )],
    };
    assert_eq!(
        CardNames::from_cards(&gf_body.cards).unwrap().get("DD1"),
        Some("D1")
    );
    assert_eq!(
        CardNames::from_cards(&sky_body.cards).unwrap().get("XD1"),
        Some("D1")
    );

    // Typed body with both `XDD1` and `DD1` (gf180mcuD) vs `XDD1` and `XD1` (sky130A).
    let gf_both = CardBody {
        cards: vec![
            Card::device("XDD1", "child_mod", ["a"], Vec::<(&str, &str)>::new()),
            Card::device(
                "DD1",
                GF180MCUD_TEST_VOCAB.diode_cell,
                ["vss", "a"],
                [("area", "1p")],
            ),
        ],
    };
    let gf_both_names = CardNames::from_cards(&gf_both.cards).unwrap();
    assert_eq!(gf_both_names.get("XDD1"), Some("XDD1"));
    assert_eq!(gf_both_names.get("DD1"), Some("D1"));

    let sky_both = CardBody {
        cards: vec![
            Card::device("XDD1", "child_mod", ["a"], Vec::<(&str, &str)>::new()),
            Card::device(
                "XD1",
                SKY130A_TEST_VOCAB.diode_cell,
                ["vss", "a"],
                [("area", "1")],
            ),
        ],
    };
    let sky_both_names = CardNames::from_cards(&sky_both.cards).unwrap();
    assert_eq!(sky_both_names.get("XDD1"), Some("DD1"));
    assert_eq!(sky_both_names.get("XD1"), Some("D1"));
}

#[test]
fn ckeep_beside_rkeep_stays_whole() {
    let body = CardBody {
        cards: vec![
            Card::capacitor("Ckeep", ["outn", "outp"], "8f"),
            Card::resistor("Rkeep", ["outn", "outn.n0"], "12"),
        ],
    };
    let names = CardNames::from_cards(&body.cards).unwrap();
    assert_eq!(names.get("Ckeep"), Some("Ckeep"));
    assert_eq!(names.get("Rkeep"), Some("Rkeep"));

    // Case-folded collision behaves identically.
    let mixed = CardNames::from_names(&["Ckeep", "rKEEP"]).unwrap();
    assert_eq!(mixed.get("Ckeep"), Some("Ckeep"));
    assert_eq!(mixed.get("rKEEP"), Some("rKEEP"));

    // Without the neighbour, a single `Rkeep` drops its letter to `keep`.
    let alone = CardNames::from_names(&["Rkeep"]).unwrap();
    assert_eq!(alone.get("Rkeep"), Some("keep"));
}

#[test]
fn x0_c0_and_r0_stay_whole() {
    let body = CardBody {
        cards: vec![
            Card::device(
                "X0",
                GF180MCUD_TEST_VOCAB.nmos_cell,
                ["d", "g", "s", "b"],
                [("w", "1u"), ("l", "0.28u")],
            ),
            Card::capacitor("C0", ["d", "s"], "1.2f"),
            Card::resistor("R0", ["d", "d.n0"], "4.5"),
        ],
    };
    let names = CardNames::from_cards(&body.cards).unwrap();
    assert_eq!(names.get("X0"), Some("X0"));
    assert_eq!(names.get("C0"), Some("C0"));
    assert_eq!(names.get("R0"), Some("R0"));
}

#[test]
fn vx0_gradient_beside_rx0_gradient_leaves_both_whole() {
    let body = CardBody {
        cards: vec![
            Card::device(
                "X0",
                SKY130A_TEST_VOCAB.nmos_cell,
                ["d", "X0_gradient_gate", "s", "b"],
                [("w", "1"), ("l", "0.15")],
            ),
            Card::resistor("RX0_gradient", ["g", "g.n0"], "3.2"),
        ],
    };
    // Lowering adds the gradient's voltage source `VX0_gradient`.
    let names = CardNames::from_cards_with_added(&body.cards, &["VX0_gradient"]).unwrap();
    assert_eq!(names.get("X0"), Some("X0"));
    assert_eq!(names.get("RX0_gradient"), Some("RX0_gradient"));
    assert_eq!(names.get("VX0_gradient"), Some("VX0_gradient"));

    // Without `RX0_gradient`, `VX0_gradient` drops its element letter.
    let without_r = CardNames::from_names(&["X0", "VX0_gradient"]).unwrap();
    assert_eq!(without_r.get("VX0_gradient"), Some("X0_gradient"));
}

#[test]
fn card_rule_chain_and_collision_freedom_and_refusals() {
    // Chain XXA -> XXA (collides with XA whole), XA -> XA (collides with RA stripped), RA -> RA.
    assert_eq!(
        card_components(&["XXA", "XA", "RA"]).unwrap(),
        vec!["XXA", "XA", "RA"]
    );
    // Two-step chain XXA -> XXA (sees XA whole), XA -> A (no conflict).
    assert_eq!(card_components(&["XXA", "XA"]).unwrap(), vec!["XXA", "A"]);

    // Case-folded whole-name collision with stripped name: `Xdd1` beside `DD1`.
    assert_eq!(
        card_components(&["Xdd1", "DD1"]).unwrap(),
        vec!["Xdd1", "D1"]
    );

    // Stripped name colliding with an unstrippable whole name (`XM1` beside `M1`),
    // and two cards stripping to the same name (`XM1` beside `MM1`).
    assert_eq!(card_components(&["XM1", "M1"]).unwrap(), vec!["XM1", "M1"]);
    assert_eq!(
        card_components(&["XM1", "MM1"]).unwrap(),
        vec!["XM1", "MM1"]
    );

    // Order independence: reversing card order gives each card the same component.
    let fwd = CardNames::from_names(&["XDD1", "DD1", "Ckeep", "Rkeep", "X0"]).unwrap();
    let rev = CardNames::from_names(&["X0", "Rkeep", "Ckeep", "DD1", "XDD1"]).unwrap();
    for card in ["XDD1", "DD1", "Ckeep", "Rkeep", "X0"] {
        assert_eq!(fwd.get(card), rev.get(card), "order changed {card}");
    }

    // Every resolved set of distinct case-folded SPICE names stays pairwise
    // distinct (case-folded).
    let sets: &[&[&str]] = &[
        &["XDD1", "DD1", "XD1", "D1", "R1", "C1", "M1"],
        &["XXA", "XA", "RA", "CA", "MA", "A"],
        &["X0", "C0", "R0", "D0", "Ckeep", "Rkeep", "M_1", "X_1"],
        &[
            "VX0_gradient",
            "RX0_gradient",
            "XX0_gradient",
            "X0_gradient",
        ],
    ];
    for set in sets {
        let resolved = card_components(set).unwrap();
        let folded: HashSet<String> = resolved.iter().map(|s| s.to_ascii_lowercase()).collect();
        assert_eq!(
            folded.len(),
            set.len(),
            "collision in {set:?} -> {resolved:?}"
        );
    }

    // Empty and duplicate (case-folded) card names are refused.
    assert!(card_components(&[""]).is_err());
    assert!(card_components(&["R1", "r1"]).is_err());
    assert!(CardNames::from_names(&["XDD1", "xdd1"]).is_err());
}

#[test]
fn cell_device_paths_for_both_pdks_vocabularies() {
    // Single-device cells: path stays card path, piece is None.
    assert_eq!(
        cell_device_paths(&["DUT", "M1"], SKY130A_TEST_VOCAB.mosfet_cell_devices).unwrap(),
        vec![CellDevicePath {
            device: "msky130_fd_pr__nfet_01v8".to_string(),
            path: vec!["DUT".to_string(), "M1".to_string()],
            piece: None,
        }]
    );
    assert_eq!(
        cell_device_paths(&["DUT", "M1"], GF180MCUD_TEST_VOCAB.mosfet_cell_devices).unwrap(),
        vec![CellDevicePath {
            device: "m0".to_string(),
            path: vec!["DUT".to_string(), "M1".to_string()],
            piece: None,
        }]
    );
    assert_eq!(
        cell_device_paths(&["DUT", "D1"], SKY130A_TEST_VOCAB.diode_cell_devices).unwrap(),
        vec![CellDevicePath {
            device: "d0".to_string(),
            path: vec!["DUT".to_string(), "D1".to_string()],
            piece: None,
        }]
    );

    // Multi-device cells: path appends device name, piece is Some(device).
    let sky_res =
        cell_device_paths(&["DUT", "R1"], SKY130A_TEST_VOCAB.resistor_cell_devices).unwrap();
    assert_eq!(sky_res.len(), 4);
    assert_eq!(sky_res[0].path, vec!["DUT", "R1", "brend"]);
    assert_eq!(sky_res[0].piece.as_deref(), Some("brend"));
    assert_eq!(
        label(quantities::NOISE_TOTAL, &sky_res[1].path).unwrap(),
        "DUT/R1/brhrpoly_0p35[noise_total]"
    );

    let gf_res =
        cell_device_paths(&["DUT", "R1"], GF180MCUD_TEST_VOCAB.resistor_cell_devices).unwrap();
    assert_eq!(gf_res.len(), 5);
    assert_eq!(gf_res[2].path, vec!["DUT", "R1", "brb"]);
    assert_eq!(gf_res[2].piece.as_deref(), Some("brb"));

    let gf_cap =
        cell_device_paths(&["DUT", "C1"], GF180MCUD_TEST_VOCAB.capacitor_cell_devices).unwrap();
    assert_eq!(gf_cap.len(), 2);
    assert_eq!(gf_cap[0].path, vec!["DUT", "C1", "c_cap"]);
    assert_eq!(gf_cap[1].path, vec!["DUT", "C1", "r_leak"]);

    let sky_cap =
        cell_device_paths(&["DUT", "C1"], SKY130A_TEST_VOCAB.capacitor_cell_devices).unwrap();
    assert_eq!(sky_cap.len(), 3);
    assert_eq!(sky_cap[2].path, vec!["DUT", "C1", "rs2"]);

    // Primitive diode (no subcircuit devices): empty slice -> empty list.
    assert!(
        cell_device_paths(&["DUT", "D1"], GF180MCUD_TEST_VOCAB.diode_cell_devices)
            .unwrap()
            .is_empty()
    );

    // Validation errors.
    assert!(cell_device_paths(&[] as &[&str], &["m0"]).is_err());
    assert!(cell_device_paths(&["DUT", ""], &["m0"]).is_err());
    assert!(cell_device_paths(&["DUT", "M1"], &[""]).is_err());
    assert!(cell_device_paths(&["DUT", "M1"], &["c1", "C1"]).is_err());
}

// ---------------------------------------------------------------------------
// 3. The vocabulary-free probe walk (schematic and typed CardBody)
// ---------------------------------------------------------------------------

/// Test-only card lookup for fixtures with no neighbour-letter collisions
/// (production callers always look up `X<instance>` in each module's
/// `CardNames`, as `dd1_beside_d1_on_both_pdks_cell_vocabularies` does).
fn uncontested_card(_module: &str, instance: &str) -> Result<String, NameError> {
    Ok(instance.to_string())
}

#[test]
fn probe_walk_extracted_xx1_mid_and_deeper_nodes() {
    let top = netlist_module(
        "tb",
        module::Kind::TESTBENCH,
        vec![port("vss", port::Role::GROUND)],
        &["a", "y", "vss", "DUT.mid"],
        vec![("DUT", "dut_ext")],
        vec![],
    );
    let body = CardBody {
        cards: vec![
            Card::resistor("R0", ["a", "XX1.mid"], "10"),
            Card::capacitor("C0", ["XX1.mid", "vss"], "2f"),
            Card::resistor("R1", ["XX1.mid", "XX1.XY.tail"], "5"),
            Card::resistor("R2", ["XX1.XY.tail", "y"], "5"),
        ],
    };
    // The circuit's message of the body reads back as it is.
    assert_eq!(CardBody::of(&body.typed()).unwrap(), body);
    let dut = typed_body_module(
        "dut_ext",
        vec![
            port("a", port::Role::SIGNAL),
            port("y", port::Role::SIGNAL),
            port("vss", port::Role::GROUND),
        ],
        &body,
    );
    let pkg = Package {
        top: "tb".to_string(),
        modules: vec![top, dut],
        ..Default::default()
    };

    // Both `DUT/X1/mid` and `DUT/XX1.mid` resolve to node `XX1.mid` inside
    // `DUT`, giving the same identity `[DUT, XX1.mid]` (`v(DUT/XX1.mid)`)
    // while keeping each caller's own `inside` and `net`.
    let by_schematic_path = probed(&pkg, "DUT/X1/mid").unwrap();
    assert_eq!(by_schematic_path.inside, vec!["DUT", "X1"]);
    assert_eq!(by_schematic_path.net, "mid");
    assert_eq!(
        by_schematic_path.steps,
        vec![InstanceStep {
            module: "tb".to_string(),
            instance: "DUT".to_string(),
        }]
    );
    assert_eq!(by_schematic_path.node, "XX1.mid");
    assert_eq!(
        by_schematic_path.path_with(uncontested_card).unwrap(),
        vec!["DUT", "XX1.mid"]
    );
    assert_eq!(
        by_schematic_path
            .identity_with(Role::Op, uncontested_card)
            .unwrap()
            .label()
            .unwrap(),
        "v(DUT/XX1.mid)"
    );

    let by_extracted_node = probed(&pkg, "DUT/XX1.mid").unwrap();
    assert_eq!(by_extracted_node.inside, vec!["DUT"]);
    assert_eq!(by_extracted_node.net, "XX1.mid");
    assert_eq!(by_extracted_node.steps, by_schematic_path.steps);
    assert_eq!(by_extracted_node.node, "XX1.mid");
    assert_eq!(
        by_extracted_node.path_with(uncontested_card).unwrap(),
        vec!["DUT", "XX1.mid"]
    );
    assert_eq!(
        by_extracted_node
            .identity_with(Role::Op, uncontested_card)
            .unwrap()
            .label()
            .unwrap(),
        "v(DUT/XX1.mid)"
    );

    // Deeper nested extracted node `XX1.XY.tail`.
    let deeper = probed(&pkg, "DUT/X1/Y/tail").unwrap();
    assert_eq!(deeper.inside, vec!["DUT", "X1", "Y"]);
    assert_eq!(deeper.net, "tail");
    assert_eq!(deeper.instances(), vec!["DUT"]);
    assert_eq!(deeper.node, "XX1.XY.tail");
    assert_eq!(
        deeper
            .identity_with(Role::Op, uncontested_card)
            .unwrap()
            .label()
            .unwrap(),
        "v(DUT/XX1.XY.tail)"
    );

    // Top-level net `DUT.mid` is refused as a probe (it is already saved as
    // `v(DUT.mid)`): a path of a dot alone names a net of the testbench.
    let err = probed(&pkg, "DUT.mid").unwrap_err();
    assert!(err.contains("is not inside an instance"), "{err}");

    // Port inside extracted DUT is refused.
    let err = probed(&pkg, "DUT/y").unwrap_err();
    assert!(err.contains("'y' is a port of dut_ext"), "{err}");

    // Missing net inside extracted DUT is refused.
    let err = probed(&pkg, "DUT/missing").unwrap_err();
    assert!(err.contains("dut_ext has no net 'missing'"), "{err}");
}

#[test]
fn probe_walk_schematic_nested_dotted_bus_and_refusals() {
    let leaf = netlist_module(
        "leaf",
        module::Kind::MANUFACTURABLE,
        vec![port("p", port::Role::SIGNAL)],
        &["p", "mid", "M1.d", "d[3]"],
        vec![],
        vec![],
    );
    let dut = netlist_module(
        "dut",
        module::Kind::MANUFACTURABLE,
        vec![
            port("in", port::Role::SIGNAL),
            port("y", port::Role::SIGNAL),
        ],
        &["in", "y", "mid"],
        vec![("X1", "leaf")],
        vec![],
    );
    let top = netlist_module(
        "tb",
        module::Kind::TESTBENCH,
        vec![port("vss", port::Role::GROUND)],
        &["out", "vss"],
        vec![("DUT", "dut")],
        vec![],
    );
    let pkg = Package {
        top: "tb".to_string(),
        modules: vec![top, dut, leaf],
        ..Default::default()
    };

    // Single level: `DUT/mid` -> `[DUT, mid]` -> `v(DUT/mid)`.
    let p1 = probed_with(&pkg, "DUT/mid", |_| unreachable!()).unwrap();
    assert_eq!(p1.inside, vec!["DUT"]);
    assert_eq!(p1.net, "mid");
    assert_eq!(p1.path_with(uncontested_card).unwrap(), vec!["DUT", "mid"]);
    assert_eq!(
        p1.identity_with(Role::Op, uncontested_card)
            .unwrap()
            .label()
            .unwrap(),
        "v(DUT/mid)"
    );

    // Nested: `DUT/X1/mid` -> `[DUT, X1, mid]` -> `v(DUT/X1/mid)`.
    let p2 = probed_with(&pkg, "DUT/X1/mid", |_| unreachable!()).unwrap();
    assert_eq!(p2.inside, vec!["DUT", "X1"]);
    assert_eq!(p2.net, "mid");
    assert_eq!(
        p2.path_with(uncontested_card).unwrap(),
        vec!["DUT", "X1", "mid"]
    );
    assert_eq!(
        p2.identity_with(Role::Op, uncontested_card)
            .unwrap()
            .label()
            .unwrap(),
        "v(DUT/X1/mid)"
    );

    // Dotted schematic net: `DUT/X1/M1.d` -> `[DUT, X1, M1.d]` -> `v(DUT/X1/M1.d)`.
    let p3 = probed_with(&pkg, "DUT/X1/M1.d", |_| unreachable!()).unwrap();
    assert_eq!(p3.inside, vec!["DUT", "X1"]);
    assert_eq!(p3.net, "M1.d");
    assert_eq!(p3.node, "M1.d");
    assert_eq!(
        p3.identity_with(Role::Op, uncontested_card)
            .unwrap()
            .label()
            .unwrap(),
        "v(DUT/X1/M1.d)"
    );

    // Bus net: `DUT/X1/d[3]` -> `[DUT, X1, d[3]]` -> `v(DUT/X1/d\[3\])`.
    let p4 = probed_with(&pkg, "DUT/X1/d[3]", |_| unreachable!()).unwrap();
    assert_eq!(
        p4.identity_with(Role::Op, uncontested_card)
            .unwrap()
            .label()
            .unwrap(),
        r"v(DUT/X1/d\[3\])"
    );

    // A module's own dotted net `X1.mid` is `DUT/X1.mid`, and instance `X1`'s
    // net `mid` beside it `DUT/X1/mid` (matching `probed.rs`).
    let shadowed = Package {
        top: "tb".to_string(),
        modules: vec![
            netlist_module(
                "tb",
                module::Kind::TESTBENCH,
                vec![port("vss", port::Role::GROUND)],
                &["vss"],
                vec![("DUT", "dut")],
                vec![],
            ),
            netlist_module(
                "dut",
                module::Kind::MANUFACTURABLE,
                vec![],
                &["X1.mid"],
                vec![("X1", "leaf")],
                vec![],
            ),
            netlist_module(
                "leaf",
                module::Kind::MANUFACTURABLE,
                vec![],
                &["mid"],
                vec![],
                vec![],
            ),
        ],
        ..Default::default()
    };
    let p5 = probed_with(&shadowed, "DUT/X1.mid", |_| unreachable!()).unwrap();
    assert_eq!(p5.inside, vec!["DUT"]);
    assert_eq!(p5.net, "X1.mid");
    assert_eq!(
        p5.path_with(uncontested_card).unwrap(),
        vec!["DUT", "X1.mid"]
    );
    assert_eq!(
        p5.identity_with(Role::Op, uncontested_card)
            .unwrap()
            .label()
            .unwrap(),
        "v(DUT/X1.mid)"
    );
    let p6 = probed_with(&shadowed, "DUT/X1/mid", |_| unreachable!()).unwrap();
    assert_eq!(p6.inside, vec!["DUT", "X1"]);
    assert_eq!(p6.net, "mid");
    assert_eq!(
        p6.path_with(uncontested_card).unwrap(),
        vec!["DUT", "X1", "mid"]
    );

    // Refusals match `probed.rs`.
    assert!(
        probed_with(&pkg, "out", |_| unreachable!())
            .unwrap_err()
            .contains("is not inside an instance")
    );
    assert!(
        probed_with(&pkg, "DUT/y", |_| unreachable!())
            .unwrap_err()
            .contains("'y' is a port of dut")
    );
    assert!(
        probed_with(&pkg, "DUT", |_| unreachable!())
            .unwrap_err()
            .contains("is an instance, not a net")
    );
    assert!(
        probed_with(&pkg, "NOPE/mid", |_| unreachable!())
            .unwrap_err()
            .ends_with("tb has no instance 'NOPE'")
    );
    // A dotted path names a net of the testbench, which it hasn't.
    assert!(
        probed_with(&pkg, "DUT.mid", |_| unreachable!())
            .unwrap_err()
            .contains("tb has no instance 'DUT.mid' or net 'DUT.mid'")
    );
    // A module of no cards has its ports alone.
    assert!(
        probed(
            &Package {
                top: "tb".to_string(),
                modules: vec![
                    netlist_module(
                        "tb",
                        module::Kind::TESTBENCH,
                        vec![],
                        &[],
                        vec![("DUT", "ext")],
                        vec![],
                    ),
                    typed_body_module("ext", vec![], &CardBody::default()),
                ],
                ..Default::default()
            },
            "DUT/mid",
        )
        .unwrap_err()
        .contains("ext has no net 'mid'")
    );

    // A module of cards resolves through its cards, while a body-less
    // primitive leaf is refused with `has no instance ... or net ...`.
    let card_mod = CardBody {
        cards: vec![Card::resistor("R0", ["a", "XX1.mid"], "10")],
    };
    let bodyless_pkg = Package {
        top: "tb".to_string(),
        modules: vec![
            netlist_module(
                "tb",
                module::Kind::TESTBENCH,
                vec![],
                &[],
                vec![("DUT", "card_mod"), ("LEAF", "prim_leaf")],
                vec![],
            ),
            typed_body_module("card_mod", vec![port("a", port::Role::SIGNAL)], &card_mod),
            Module {
                name: "prim_leaf".to_string(),
                kind: EnumValue::Known(module::Kind::MANUFACTURABLE),
                ports: vec![],
                body: None,
                ..Default::default()
            },
        ],
        ..Default::default()
    };
    let bodyless_hit = probed(&bodyless_pkg, "DUT/X1/mid").unwrap();
    assert_eq!(bodyless_hit.node, "XX1.mid");
    assert_eq!(
        bodyless_hit
            .identity_with(Role::Op, uncontested_card)
            .unwrap()
            .label()
            .unwrap(),
        "v(DUT/XX1.mid)"
    );
    assert!(
        probed(&bodyless_pkg, "LEAF/foo")
            .unwrap_err()
            .contains("prim_leaf has no instance 'foo' or net 'foo'")
    );
}

// ---------------------------------------------------------------------------
// 4. New step-6 proto formats round-trip cleanly via buffa
// ---------------------------------------------------------------------------

#[test]
fn new_step6_protos_round_trip_with_buffa() {
    let vector = Vector {
        quantity: quantities::CHANNEL_CURRENT.to_string(),
        path: vec!["METERED3".to_string()],
        kind: Kind::Current.as_str().to_string(),
        unit: Kind::Current.unit().to_string(),
        ..Default::default()
    };
    assert_eq!(
        Vector::decode_from_slice(&vector.encode_to_vec()).unwrap(),
        vector
    );

    let kept = Kept {
        device: vec!["METERED3".to_string()],
        quantity: quantities::CHANNEL_CURRENT.to_string(),
        ..Default::default()
    };
    assert_eq!(
        Kept::decode_from_slice(&kept.encode_to_vec()).unwrap(),
        kept
    );

    let stage_sims = StageSimulations {
        fixtures: vec![Fixture::default()],
        simulations: vec![StageSimulation {
            invocation: "dc_offset".to_string(),
            position: 0,
            fixture: 0,
            condition: MessageField::some(Condition {
                corner: "tt".to_string(),
                passive_corner: "tt".to_string(),
                ..Default::default()
            }),
            simulation: MessageField::some(Simulation {
                analyses: vec![Analysis {
                    kind: Some(analysis::Kind::Op(Box::default())),
                    ..Default::default()
                }],
                ..Default::default()
            }),
            estimates: vec![0],
            ..Default::default()
        }],
        estimates: vec![TakenEstimate {
            name: "cap_mismatch".to_string(),
            declined: false,
            figure: MessageField::some(Quantity {
                value: Some(1.0),
                unit: Some("%*um".to_string()),
                ..Default::default()
            }),
            ..Default::default()
        }],
        ..Default::default()
    };
    assert_eq!(
        StageSimulations::decode_from_slice(&stage_sims.encode_to_vec()).unwrap(),
        stage_sims
    );

    let devices = Devices {
        name: "0_devices".to_string(),
        solved: true,
        devices: vec![Device {
            card: vec!["DUT".to_string(), "M1".to_string()],
            piece: String::new(),
            device_class: "mosfet".to_string(),
            kind: "BSIM4v5".to_string(),
            model: "nfet_03v3".to_string(),
            values: vec![
                DeviceValue {
                    quantity: "id".to_string(),
                    value: Some(1.2e-5),
                    ..Default::default()
                },
                DeviceValue {
                    quantity: "vth".to_string(),
                    value: None,
                    ..Default::default()
                },
            ],
            ..Default::default()
        }],
        ..Default::default()
    };
    assert_eq!(
        Devices::decode_from_slice(&devices.encode_to_vec()).unwrap(),
        devices
    );

    let record = Record {
        name: "read_back_0".to_string(),
        problems: vec![],
        counts: vec![
            Count {
                name: "fingers".to_string(),
                count: 4,
                ..Default::default()
            },
            Count {
                name: "instances".to_string(),
                count: 4,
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
    };
    assert_eq!(
        Record::decode_from_slice(&record.encode_to_vec()).unwrap(),
        record
    );

    let compiled = Compiled {
        stage: 0,
        members: vec![Member {
            key: "a".repeat(64),
            set: "ordinary".to_string(),
            stage: 0,
            session: "b".repeat(64),
            seeds: vec![0],
            netlisted: MessageField::some(record.clone()),
            whole: MessageField::some(Covered {
                record: "read_back".to_string(),
                seed: 0,
                shared: true,
                ..Default::default()
            }),
            records: vec![Covered {
                record: "read_back_0".to_string(),
                seed: 0,
                shared: false,
                ..Default::default()
            }],
            ..Default::default()
        }],
        simulations: vec![Located {
            member: 0,
            seed: 0,
            outputs: MessageField::some(Outputs {
                analyses: vec!["0_0.arrow".to_string()],
                noise_totals: vec![String::new()],
                capture: "0_op.arrow".to_string(),
                devices: "0_devices".to_string(),
                ..Default::default()
            }),
            estimates: vec!["cap_mismatch".to_string()],
            added: vec!["cap_mim_2f0fF".to_string()],
            bindings: 0,
            ..Default::default()
        }],
        bindings: vec![Bindings {
            probes: vec![Bound {
                name: vec!["DUT.X1.mid".to_string()],
                path: vec!["DUT".to_string(), "XX1.mid".to_string()],
                ..Default::default()
            }],
            nets: vec![Bound {
                name: vec!["out".to_string()],
                path: vec!["out".to_string()],
                ..Default::default()
            }],
            sources: vec![Bound {
                name: vec!["VDD".to_string()],
                path: vec!["VDD".to_string()],
                ..Default::default()
            }],
            kept: vec![Vectors {
                vectors: vec![vector.clone()],
                ..Default::default()
            }],
            parts: vec![Bound {
                name: vec!["DUT".to_string(), "M1".to_string()],
                path: vec!["DUT".to_string(), "M1".to_string()],
                ..Default::default()
            }],
            part_nets: vec![Bound {
                name: vec!["DUT".to_string(), "X1".to_string(), "mid".to_string()],
                path: vec!["DUT".to_string(), "XX1.mid".to_string()],
                ..Default::default()
            }],
            ..Default::default()
        }],
        ..Default::default()
    };
    assert_eq!(
        Compiled::decode_from_slice(&compiled.encode_to_vec()).unwrap(),
        compiled
    );

    let request = SessionRequest {
        deck: "* deck\n.end\n".to_string(),
        spiceinit: vec!["set ngbehavior=hsa".to_string()],
        outputs: vec![
            Output {
                name: "0_0.raw".to_string(),
                kind: EnumValue::Known(output::Kind::PLOT),
                plot_prefix: "operating point".to_string(),
                role: Role::Op.as_str().to_string(),
                table: 0,
                seed: 0,
                negated: false,
                result: "0_0.arrow".to_string(),
                ..Default::default()
            },
            Output {
                name: "0_devices.show".to_string(),
                kind: EnumValue::Known(output::Kind::LISTING),
                result: "0_devices".to_string(),
                ..Default::default()
            },
            Output {
                name: "stress_0.show".to_string(),
                kind: EnumValue::Known(output::Kind::READ_BACK),
                seed: 0,
                negated: false,
                result: "read_back_0".to_string(),
                ..Default::default()
            },
        ],
        tables: vec![Table {
            vectors: vec![Named {
                ngspice: "i(@m.xmetered3.m0[id])".to_string(),
                vector: MessageField::some(vector),
                ..Default::default()
            }],
            ..Default::default()
        }],
        devices: vec![ListedDevice {
            ngspice: "m.xdut.xm1.m0".to_string(),
            card: vec!["DUT".to_string(), "M1".to_string()],
            piece: String::new(),
            device_class: "mosfet".to_string(),
            ..Default::default()
        }],
        read_back: MessageField::some(ReadBack {
            scales: vec![1.0],
            cells: vec![Coefficients {
                cell: "nfet_03v3".to_string(),
                kvth0: 9.8e-9,
                ku0: -2.7e-8,
                wkvth0: 2.0e-7,
                wku0: 0.0,
                reference: 4.4e-7,
                ..Default::default()
            }],
            mosfets: 4,
            fingers: 4,
            whole: "read_back".to_string(),
            ..Default::default()
        }),
        ..Default::default()
    };
    assert_eq!(
        SessionRequest::decode_from_slice(&request.encode_to_vec()).unwrap(),
        request
    );
}

/// A card of no element, and an ideal resistor or capacitor of other than
/// two nets, which no deck writes, are refused rather than left out.
#[test]
fn a_card_that_no_deck_writes_is_refused() {
    use circuit_rust_proto::ledare::Cards;
    use circuit_rust_proto::ledare::cards::{Card as Typed, Ideal, card};
    let of = |card: Typed| {
        CardBody::of(&Cards {
            cards: vec![card],
            ..Default::default()
        })
    };
    assert_eq!(
        of(Typed {
            name: "R0".to_string(),
            ..Default::default()
        })
        .unwrap_err(),
        "card 'R0': has no element"
    );
    for element in [card::Element::Resistor, card::Element::Capacitor] {
        let three = Ideal {
            nets: vec!["a".to_string(), "b".to_string(), "c".to_string()],
            value: "1".to_string(),
            ..Default::default()
        };
        assert_eq!(
            of(Typed {
                name: "R0".to_string(),
                element: Some(element(Box::new(three))),
                ..Default::default()
            })
            .unwrap_err(),
            "card 'R0': is an ideal resistor or capacitor of other than two nets"
        );
    }
}
