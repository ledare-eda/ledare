// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Intervening-row checks in `draw_finishing::checked` on real placed rows
//! (moved from `ledare/layout/intervening_rows_test.py`'s `FinishTest`,
//! `docs/proposals/done/layout_in_rust.md` step 17):
//!
//! - an NMOS input near an 85 um MIM capacitor, turned either way (`sd="up"`,
//!   `sd="down"`) and mirrored (`MN | MN`), is refused with `(DCF.11b)` naming
//!   row `'input'` and `state tap("vss") between them` without a tap row of
//!   `vss` between them, and produces no `(DCF.11b)` problem with one;
//! - a guard ring of `vss` around the input (`ring = ringtop`) answers it;
//! - a 77 x 85 um MIM capacitor (whose fill exclusion is <= 80 um wide) needs
//!   no intervening row;
//! - two 82 x 41 um MIM capacitors in one stated fill-excluded area
//!   (`fill_exclusions`) require a tie outside the area (`inside` and `two`
//!   refuse with `(DCF.11b)`, `outside` does not; without the statement,
//!   `two` needs none).

use std::path::PathBuf;
use std::sync::Arc;

use buffa::{EnumValue, Message, MessageField};
use buffa_descriptor::DescriptorPool;
use buffa_descriptor::generated::descriptor::{
    DescriptorProto, FileDescriptorProto, FileDescriptorSet,
};
use buffa_descriptor::reflect::DynamicMessage;
use child_cells::Children;
use circuit_rust_proto::ledare::{
    Device, Module, Mosfet, Netlist, Package, PdkCapacitor, Polarity, Port, device, module, port,
};
use draw_inputs::{Inputs, Source};
use draw_rows::{Drawing, FillExclusion};
use pdk_rust_proto::ledare::Pdk;
use placement_rust_proto::ledare::rows::{
    Capacitors, Declarations, DeclaredFrame, DeclaredRow, Names, Taps, Transistors, Value,
    declared_row, value,
};
use statements_rust_proto::ledare::Statements;
use tech::Tech;

fn gf180_tech() -> Tech {
    let runfiles = runfiles::Runfiles::create().expect("the test's runfiles");
    let path = std::env::var("GF180MCUD").expect("GF180MCUD rlocation path");
    let file = runfiles
        .rlocation(&path)
        .unwrap_or_else(|| panic!("{path} is not in the runfiles"));
    let bytes = std::fs::read(file).expect("read gf180mcuD descriptor");
    let pdk = Pdk::decode_from_slice(&bytes).expect("decode gf180mcuD descriptor");
    Tech::new(pdk).expect("gf180mcuD tech")
}

fn empty_parameters() -> DynamicMessage {
    let file = FileDescriptorProto {
        name: Some("empty.proto".into()),
        message_type: vec![DescriptorProto {
            name: Some("Empty".into()),
            ..Default::default()
        }],
        ..Default::default()
    };
    let pool = DescriptorPool::new(FileDescriptorSet {
        file: vec![file],
        ..Default::default()
    })
    .expect("descriptor pool");
    DynamicMessage::new_by_name(Arc::new(pool), "Empty").expect("Empty message")
}

fn str_value(text: &str) -> MessageField<Value, buffa::Inline<Value>> {
    MessageField::some(Value {
        value: Some(value::Value::Str(text.into())),
        ..Default::default()
    })
}

fn port_msg(name: &str, role: port::Role) -> Port {
    Port {
        name: name.into(),
        direction: EnumValue::from(port::Direction::INOUT),
        role: EnumValue::from(role),
        ..Default::default()
    }
}

/// An NMOS MN of two fingers, 1 um each (2 um total) at min length, from out
/// to vss, gate g, plus MIM capacitors CC1, ... of `sides` (um), each from
/// `c{k}` to `out`.
fn near_package(tech: &Tech, sides: &[(i64, i64)]) -> Package {
    let core = tech
        .pdk()
        .device_classes
        .iter()
        .find(|c| c.name == "core")
        .expect("gf180mcuD core class");
    let mim = tech
        .pdk()
        .capacitor_classes
        .iter()
        .find(|c| c.name == "mim")
        .expect("gf180mcuD mim class");
    let nmos = core.nmos.as_option().expect("gf180mcuD core nmos");
    let mn = Mosfet {
        d: "out".into(),
        g: "g".into(),
        s: "vss".into(),
        b: "vss".into(),
        cell: nmos.cell.clone(),
        device_class: core.name.clone(),
        polarity: EnumValue::from(Polarity::NMOS),
        finger_width_nm: 1_000,
        length_nm: nmos.min_length_nm,
        fingers: 2,
        multiplier: 1,
        ..Default::default()
    };
    let mut nets = vec!["out".to_string(), "g".to_string()];
    let mut devices = vec![Device {
        name: "MN".into(),
        kind: Some(device::Kind::Mosfet(Box::new(mn))),
        ..Default::default()
    }];
    let mut ports = vec![
        port_msg("out", port::Role::SIGNAL),
        port_msg("g", port::Role::SIGNAL),
    ];
    for (k, &(w_um, l_um)) in sides.iter().enumerate() {
        let cap_name = format!("CC{}", k + 1);
        let net = format!("c{}", k + 1);
        let cap = PdkCapacitor {
            a: net.clone(),
            b: "out".into(),
            cell: mim.cell.clone(),
            device_class: mim.name.clone(),
            width_nm: w_um * 1_000,
            length_nm: l_um * 1_000,
            multiplier: 1,
            ..Default::default()
        };
        devices.push(Device {
            name: cap_name,
            kind: Some(device::Kind::PdkCapacitor(Box::new(cap))),
            ..Default::default()
        });
        nets.push(net.clone());
        ports.push(port_msg(&net, port::Role::SIGNAL));
    }
    nets.push("vss".into());
    ports.push(port_msg("vss", port::Role::GROUND));
    Package {
        top: "near".into(),
        modules: vec![Module {
            name: "near".into(),
            kind: EnumValue::from(module::Kind::MANUFACTURABLE),
            ports,
            body: Some(module::Body::Netlist(Box::new(Netlist {
                nets,
                devices,
                ..Default::default()
            }))),
            ..Default::default()
        }],
        ..Default::default()
    }
}

fn cap_row(name: &str, device: &str) -> DeclaredRow {
    DeclaredRow {
        row: Some(declared_row::Row::Capacitors(Box::new(Capacitors {
            names: vec![device.into()],
            name: str_value(name),
            contacts: str_value("left"),
            ..Default::default()
        }))),
        ..Default::default()
    }
}

fn tap_row(name: &str, ring: &str) -> DeclaredRow {
    DeclaredRow {
        row: Some(declared_row::Row::Taps(Box::new(Taps {
            name: name.into(),
            net: "vss".into(),
            ring: ring.into(),
            ..Default::default()
        }))),
        ..Default::default()
    }
}

fn input_row(mirrored: bool, down: bool) -> DeclaredRow {
    DeclaredRow {
        row: Some(declared_row::Row::Transistors(Box::new(Transistors {
            name: "input".into(),
            left: vec!["MN".into()],
            right: if mirrored {
                MessageField::some(Names {
                    names: vec!["MN".into()],
                    ..Default::default()
                })
            } else {
                MessageField::none()
            },
            sd: str_value(if down { "down" } else { "up" }),
            ..Default::default()
        }))),
        ..Default::default()
    }
}

/// The cell that the drawing program draws of `near_package`'s circuit on
/// gf180mcuD, `rows` placed through `rows_placing::placement` ->
/// `draw_rows::placed`, before any fill exclusion is attached and before
/// `finish`: the drawing and its inputs.
fn drawn(tag: &str, sides: &[(i64, i64)], rows: Vec<DeclaredRow>) -> (Drawing, Inputs) {
    let tech = gf180_tech();
    let package = near_package(&tech, sides);
    let declarations = Declarations {
        frames: vec![DeclaredFrame {
            rows,
            ..Default::default()
        }],
        ..Default::default()
    };
    let mut inputs = Inputs {
        source: Source::Diagram(PathBuf::from(format!("{tag}.stk"))),
        part: None,
        message: "Empty".into(),
        parameters: empty_parameters(),
        tech,
        package,
        bindings: None,
        children: Children::new([]),
        subcells: Vec::new(),
        declarations,
        statements: Statements::default(),
    };
    let placed_rows = rows_placing::placement(
        &rows_placing::Inputs {
            block: tag,
            parameters: &inputs.parameters,
            package: &inputs.package,
            tech: &inputs.tech,
            declarations: &inputs.declarations,
            statements: &inputs.statements,
            part: None,
            form: rows_placing::Form::Diagram,
        },
        rows_placing::Carried::default(),
    )
    .expect("place real rows");
    let rows_msg = placed_rows
        .placed
        .rows
        .as_option()
        .expect("placed rows message");
    let rows_file = std::env::temp_dir().join(format!(
        "finishing_intervening_rows_{}_{}.binpb",
        std::process::id(),
        tag,
    ));
    std::fs::write(&rows_file, rows_msg.encode_to_vec()).expect("write placed rows");
    let drawing: Drawing = draw_rows::placed(tag, rows_file.as_os_str(), &mut inputs)
        .expect("build Drawing from real placed rows");
    let _ = std::fs::remove_file(&rows_file);
    (drawing, inputs)
}

fn intervening_refusals(
    tag: &str,
    sides: &[(i64, i64)],
    rows: Vec<DeclaredRow>,
    fill_exclusions: Vec<FillExclusion>,
) -> Vec<String> {
    let (mut drawing, mut inputs) = drawn(tag, sides, rows);
    drawing.fill_exclusions = fill_exclusions;

    let (checked, failure) = draw_finishing::checked(&mut drawing, &mut inputs);
    assert!(failure.is_none(), "{tag}: unexpected failure: {failure:?}");
    assert_eq!(checked.terminal, "refuse", "{tag}: expected refusal");
    let refusal = checked
        .refusal
        .as_deref()
        .unwrap_or_else(|| panic!("{tag}: expected refusal text"));
    let refusal_dcf: Vec<String> = refusal
        .lines()
        .filter(|line| line.contains("(DCF.11b)"))
        .map(|line| line.trim().to_string())
        .collect();
    let step_problems = checked
        .steps
        .iter()
        .find(|(step, _)| *step == "intervening")
        .map(|(_, problems)| problems.clone())
        .unwrap_or_else(|| panic!("{tag}: missing intervening step in {:?}", checked.steps));
    assert_eq!(
        step_problems, refusal_dcf,
        "{tag}: step vs refusal mismatch"
    );
    step_problems
}

/// Expected `(DCF.11b)` diagnostic line for `near_package`.
///
/// Parity with the former Python `intervening_rows_test.py`'s `FinishTest` is
/// exact after two prefix normalizations: Python `Netlist.build("near", ...)`
/// appended the circuit's 12-hex-char content hash to the module name (e.g.
/// `near_a1fdffe18257:`), whereas `near_package` constructs module `"near"`
/// directly; and `Layout.finish`'s multi-problem refusal indented each problem
/// line by two spaces, which `intervening_refusals` trims when comparing
/// `checked.refusal` against `checked.steps["intervening"]`.
fn dcf_line(channel: &str, distance: &str, marker: &str, size: &str) -> String {
    format!(
        "near: the channel at {channel} um, in row 'input', is {distance} um from the ndmy at \
         {marker} um, {size} um, with no contacted substrate tie across the space between them, \
         along the channel's side and 3 um past each end, with gaps of 3 um at most (DCF.11b): \
         state tap(\"vss\") between them, or keep the channel's diffusion 20 um from the marker"
    )
}

#[test]
fn turned_and_mirrored_rows_need_a_tie_and_take_one() {
    let up_expected = vec![
        dcf_line(
            "(-0.54, 1.045)-(-0.26, 2.045)",
            "0.22",
            "(-43.56, 2.265)-(43.1, 88.465)",
            "86.66 x 86.2",
        ),
        dcf_line(
            "(0.26, 1.045)-(0.54, 2.045)",
            "0.22",
            "(-43.56, 2.265)-(43.1, 88.465)",
            "86.66 x 86.2",
        ),
    ];
    let down_expected = vec![
        dcf_line(
            "(-0.54, 0.75)-(-0.26, 1.75)",
            "0.47",
            "(-43.56, 2.22)-(43.1, 88.42)",
            "86.66 x 86.2",
        ),
        dcf_line(
            "(0.26, 0.75)-(0.54, 1.75)",
            "0.47",
            "(-43.56, 2.22)-(43.1, 88.42)",
            "86.66 x 86.2",
        ),
    ];
    let cases = [
        ("up", false, false, &up_expected),
        ("down", false, true, &down_expected),
        ("mirrored", true, false, &up_expected),
    ];
    for (label, mirrored, down, expected) in cases {
        let bare = intervening_refusals(
            &format!("bare_{label}"),
            &[(85, 85)],
            vec![
                cap_row("cc", "CC1"),
                input_row(mirrored, down),
                tap_row("ground", ""),
            ],
            Vec::new(),
        );
        assert_eq!(bare, *expected, "bare_{label}");

        let tied = intervening_refusals(
            &format!("tied_{label}"),
            &[(85, 85)],
            vec![
                cap_row("cc", "CC1"),
                tap_row("tie", ""),
                input_row(mirrored, down),
                tap_row("ground", ""),
            ],
            Vec::new(),
        );
        assert_eq!(tied, Vec::<String>::new(), "tied_{label}");
    }
}

#[test]
fn a_guard_ring_is_a_tie() {
    let ringed = intervening_refusals(
        "ringed",
        &[(85, 85)],
        vec![
            cap_row("cc", "CC1"),
            tap_row("ringtop", "ringtop"),
            input_row(false, false),
            tap_row("ringbottom", "ringtop"),
        ],
        Vec::new(),
    );
    assert_eq!(ringed, Vec::<String>::new());
}

#[test]
fn a_fill_exclusion_within_80_um_one_way_needs_none() {
    // The fill exclusion over a capacitor 77 um wide, its bottom plate's, is
    // 78.66 um wide.
    let small = intervening_refusals(
        "small_cap",
        &[(77, 85)],
        vec![
            cap_row("cc", "CC1"),
            input_row(false, false),
            tap_row("ground", ""),
        ],
        Vec::new(),
    );
    assert_eq!(small, Vec::<String>::new());
}

#[test]
fn a_stated_fill_excluded_area() {
    let sides = [(82, 41), (82, 41)];
    let exclude = vec![FillExclusion {
        members: Vec::new(),
        rows: vec!["cc1".to_string(), "cc2".to_string()],
        why: "a test of a stated area's tie".to_string(),
    }];

    // The statement reaches `finish` alone (`fill_exclusions`), not the
    // rows' placement's groups, so the two capacitors keep NDMY's 20 um
    // (DE.4) across the tie, as they do as neighbours below: a passive row
    // keeps its rules from the rows beyond its neighbour
    // (rows/stacking.rs's `beyond_passives`), where the tie alone stood
    // their bottom plates 0.38 um apart, under MIMTM.1's 1.2 um.
    let inside = intervening_refusals(
        "inside",
        &sides,
        vec![
            cap_row("cc1", "CC1"),
            tap_row("tie", ""),
            cap_row("cc2", "CC2"),
            input_row(false, false),
            tap_row("ground", ""),
        ],
        exclude.clone(),
    );
    assert_eq!(
        inside,
        vec![
            dcf_line(
                "(-0.54, 1.045)-(-0.26, 2.045)",
                "0.22",
                "(-42.06, 2.265)-(41.6, 106.665)",
                "83.66 x 104.4",
            ),
            dcf_line(
                "(0.26, 1.045)-(0.54, 2.045)",
                "0.22",
                "(-42.06, 2.265)-(41.6, 106.665)",
                "83.66 x 104.4",
            ),
        ],
    );

    let outside = intervening_refusals(
        "outside",
        &sides,
        vec![
            cap_row("cc1", "CC1"),
            cap_row("cc2", "CC2"),
            tap_row("tie", ""),
            input_row(false, false),
            tap_row("ground", ""),
        ],
        exclude.clone(),
    );
    assert_eq!(outside, Vec::<String>::new());

    let two_excluded = intervening_refusals(
        "two_excluded",
        &sides,
        vec![
            cap_row("cc1", "CC1"),
            cap_row("cc2", "CC2"),
            input_row(false, false),
            tap_row("ground", ""),
        ],
        exclude,
    );
    assert_eq!(
        two_excluded,
        vec![
            dcf_line(
                "(-0.54, 1.045)-(-0.26, 2.045)",
                "0.22",
                "(-42.06, 2.265)-(41.6, 106.665)",
                "83.66 x 104.4",
            ),
            dcf_line(
                "(0.26, 1.045)-(0.54, 2.045)",
                "0.22",
                "(-42.06, 2.265)-(41.6, 106.665)",
                "83.66 x 104.4",
            ),
        ],
    );

    // Without the statement, neither capacitor's own needs one.
    let two_plain = intervening_refusals(
        "two_plain",
        &sides,
        vec![
            cap_row("cc1", "CC1"),
            cap_row("cc2", "CC2"),
            input_row(false, false),
            tap_row("ground", ""),
        ],
        Vec::new(),
    );
    assert_eq!(two_plain, Vec::<String>::new());
}

#[test]
fn a_fill_exclusion_past_32_bits_is_refused_as_klayout_refuses_its_box() {
    // fill_exclusion_test.py's case of `crowded`: an NDMY rectangle whose
    // right edge, 2^31 nm, is past the 32 bits that KLayout's `Box` takes,
    // where the fill exclusion's space is read as the decks read it:
    // refused in KLayout's words.
    let (mut drawing, mut inputs) = drawn(
        "wide_ndmy",
        &[(77, 85)],
        vec![
            cap_row("cc", "CC1"),
            input_row(false, false),
            tap_row("ground", ""),
        ],
    );
    drawing.cell.shapes.push(cell_rust_proto::ledare::Shape {
        layer: "ndmy".into(),
        rect: MessageField::some(cell_rust_proto::ledare::Rect {
            x0: 0,
            y0: 0,
            x1: 1 << 31,
            y1: 1,
            ..Default::default()
        }),
        source: cell_rust_proto::ledare::shape::Source::BLOCK.into(),
        ..Default::default()
    });
    let (_, failure) = draw_finishing::checked(&mut drawing, &mut inputs);
    let said = format!("{failure:?}");
    assert!(
        said.contains(
            "Value out of range: 2147483648, max value is 2147483647 for argument #3 \
             ('right') in Box.__init__"
        ),
        "{said}"
    );
}
