// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Unit and integration tests of `DrawingBindings` provenance recording,
//! `DeviceTerminalMatcher`-backed terminal attribution, finishing provenance,
//! multi-level subcell flattening, repeated/variant child placements, and
//! forwarded copies with index integrity validated by
//! `physical_interface::validate_drawing_bindings`.

use std::path::PathBuf;
use std::sync::Arc;

use buffa::{EnumValue, Message, MessageField};
use buffa_descriptor::DescriptorPool;
use buffa_descriptor::generated::descriptor::FileDescriptorSet;
use buffa_descriptor::reflect::DynamicMessage;
use cell_rust_proto::ledare::{
    Cell, Geometry, Library, Pin, Placement, Rect as ProtoRect, Shape, cell, shape,
};
use cell_tree::Tree;
use child_cells::{Child, ChildBinding, Children};
use circuit_rust_proto::ledare::{
    Connection, Device, Instance, Module, Mosfet, Netlist, Package, Port, device, module,
};
use declarations_rust_proto::ledare::procedural::{InstanceBinding, SchematicBindings};
use draw_inputs::{Inputs, Source};
use draw_rows::Drawing;
use draw_rows::provenance::transform_site_point;
use expansion_rust_proto::ledare::stick::{
    ColumnIndex, Expanded, FrameIndex, Origin, PassedPin, TrackIndex, WireIndex,
};
use geometry::{Rect, Transform};
use lowering_rust_proto::ledare::lowering::{
    Drawn, NetShape, Owned, Result as LoweredResult, Run, result,
};
use part_rust_proto::ledare::stick::Part;
use pdk_rust_proto::ledare::Pdk;
use physical_interface::drawing_bindings::merge_drawing_bindings;
use physical_interface::{
    FORMAT_VERSION, Region, SEMANTICS_VERSION, expected_identity_of, interface_digest,
    validate_drawing_bindings,
};
use physical_interface_rust_proto::ledare::{
    Axis, ConnectForm, ConnectRequirement, ContributionKind, DrawingBindings, FinishingKind,
    InterfaceIdentity, InterfacePort, PhysicalInterface, Requirement, RequirementOrigin, Site,
    SitePoint, SourceHandle, requirement, requirement_origin,
};
use placed_rust_proto::ledare::rows::{Contact, Pin as RowPin, Row, Rows, contact};
use placement_rust_proto::ledare::rows::{Declarations, Placed, PlacedRow, Subcell};
use statements_rust_proto::ledare::Statements;
use tech::Tech;

fn load_pdk_bytes(env_var: &str) -> Vec<u8> {
    let rf = runfiles::Runfiles::create().expect("runfiles");
    let rloc = std::env::var(env_var).unwrap_or_else(|_| panic!("missing env {env_var}"));
    let path = runfiles::rlocation!(rf, rloc).expect("rlocation");
    std::fs::read(path).expect("read pdk descriptor")
}

fn load_tech(env_var: &str) -> (Tech, String) {
    let bytes = load_pdk_bytes(env_var);
    let pdk: Pdk = build_decode::decode(&bytes).expect("decode pdk");
    let digest =
        physical_interface::validate_pdk_descriptor(&bytes, &pdk.name).expect("pdk digest");
    let tech = Tech::new(pdk).expect("tech");
    (tech, digest)
}

fn empty_dynamic_message() -> DynamicMessage {
    let pool = Arc::new(DescriptorPool::new(FileDescriptorSet::default()).expect("pool"));
    // Build a minimal one-message FileDescriptorSet so DynamicMessage can be instantiated.
    use buffa_descriptor::generated::descriptor::{DescriptorProto, FileDescriptorProto};
    let fds = FileDescriptorSet {
        file: vec![FileDescriptorProto {
            name: Some("empty.proto".to_string()),
            package: Some("test".to_string()),
            message_type: vec![DescriptorProto {
                name: Some("Empty".to_string()),
                ..Default::default()
            }],
            ..Default::default()
        }],
        ..Default::default()
    };
    let _ = pool;
    let pool = Arc::new(DescriptorPool::new(fds).expect("pool"));
    DynamicMessage::new_by_name(pool, "test.Empty").expect("dynamic message")
}

fn rect_msg(
    x0: i64,
    y0: i64,
    x1: i64,
    y1: i64,
) -> MessageField<ProtoRect, buffa::Inline<ProtoRect>> {
    MessageField::some(ProtoRect {
        x0,
        y0,
        x1,
        y1,
        ..Default::default()
    })
}

fn make_shape(layer: &str, net: &str, x0: i64, y0: i64, x1: i64, y1: i64, scope: &str) -> Shape {
    Shape {
        layer: layer.to_string(),
        net: net.to_string(),
        rect: rect_msg(x0, y0, x1, y1),
        source: shape::Source::GENERATED.into(),
        scope: scope.to_string(),
        ..Default::default()
    }
}

fn make_pin(layer: &str, net: &str, x0: i64, y0: i64, x1: i64, y1: i64, scope: &str) -> Pin {
    Pin {
        layer: layer.to_string(),
        net: net.to_string(),
        rect: rect_msg(x0, y0, x1, y1),
        scope: scope.to_string(),
        ..Default::default()
    }
}

fn make_inputs(
    tech: Tech,
    package: Package,
    bindings: Option<SchematicBindings>,
    children: Children,
    subcells: Vec<Subcell>,
    part: Option<Part>,
) -> Inputs {
    Inputs {
        source: Source::Diagram(PathBuf::from("test.stk")),
        part,
        message: "test.Empty".to_string(),
        parameters: empty_dynamic_message(),
        tech,
        package,
        bindings,
        children,
        subcells,
        declarations: Declarations::default(),
        statements: Statements::default(),
    }
}

fn extract_written_raw_cells_and_bindings(
    checked: &draw_finishing::Checked,
) -> (Tree, DrawingBindings) {
    let written = checked.written.as_ref().expect("finish must write files");
    let cells_bytes = written
        .files
        .iter()
        .find(|(flag, _)| *flag == "--cells")
        .map(|(_, bytes)| bytes.clone())
        .expect("--cells written");
    let bindings_bytes = written
        .files
        .iter()
        .find(|(flag, _)| *flag == "--drawing-bindings")
        .map(|(_, bytes)| bytes.as_slice())
        .expect("--drawing-bindings written");
    let tree = Tree::read(cells_bytes).expect("decode tree");
    let bindings: DrawingBindings = build_decode::decode(bindings_bytes).expect("decode bindings");
    (tree, bindings)
}

fn extract_written_cells_and_bindings(
    checked: &draw_finishing::Checked,
) -> (Tree, DrawingBindings) {
    let (tree, bindings) = extract_written_raw_cells_and_bindings(checked);
    validate_drawing_bindings(&bindings, &tree)
        .expect("emitted DrawingBindings must pass validate_drawing_bindings");
    (tree, bindings)
}

#[test]
fn overlapping_identical_coordinates_and_via_cuts_vs_pads_stay_distinct() {
    let (tech, _) = load_tech("SKY130A");
    let module = Module {
        name: "overlap_cell".to_string(),
        ports: vec![Port {
            name: "a".to_string(),
            ..Default::default()
        }],
        body: Some(module::Body::Netlist(Box::new(Netlist {
            nets: vec!["a".to_string()],
            ..Default::default()
        }))),
        ..Default::default()
    };
    let package = Package {
        top: "overlap_cell".to_string(),
        modules: vec![module],
        ..Default::default()
    };
    let mut inputs = make_inputs(tech, package, None, Children::new([]), vec![], None);
    let mut drawing = Drawing::default();

    // Two overlapping wire segments and one via pad share identical m1 coordinates,
    // plus a via1 cut and m2 pad belonging to via "v0".
    let drawn = Drawn {
        runs: vec![
            Run {
                name: "run_horiz".to_string(),
                segments: vec!["seg_a".to_string()],
                ..Default::default()
            },
            Run {
                name: "run_overlap".to_string(),
                segments: vec!["seg_b".to_string()],
                ..Default::default()
            },
        ],
        shapes: vec![
            Owned {
                owner: "seg_a".to_string(),
                shape: MessageField::some(make_shape("m1", "a", 0, 0, 500, 300, "")),
                ..Default::default()
            },
            Owned {
                owner: "seg_b".to_string(),
                shape: MessageField::some(make_shape("m1", "a", 0, 0, 500, 300, "")),
                ..Default::default()
            },
            Owned {
                owner: "v0".to_string(),
                shape: MessageField::some(make_shape("m1", "a", 0, 0, 500, 300, "")),
                ..Default::default()
            },
            Owned {
                owner: "v0".to_string(),
                shape: MessageField::some(make_shape("via1", "a", 150, 75, 300, 225, "")),
                ..Default::default()
            },
            Owned {
                owner: "v0".to_string(),
                shape: MessageField::some(make_shape("m2", "a", 0, 0, 500, 300, "")),
                ..Default::default()
            },
        ],
        pins: vec![NetShape {
            net: "a".to_string(),
            shape: MessageField::some(make_shape("m1", "a", 0, 0, 500, 300, "")),
            ..Default::default()
        }],
        ..Default::default()
    };
    let outcome = LoweredResult {
        result: Some(result::Result::Drawn(Box::new(drawn))),
        ..Default::default()
    };
    let outcome_bytes = outcome.encode_to_vec();
    let choices = lowering_rust_proto::ledare::lowering::Choices::default();
    assert!(
        draw_lowering::applied::applied(&mut drawing, &inputs, &outcome_bytes, None, &choices)
            .is_ok(),
        "apply lowered shapes"
    );

    let (checked, failure) = draw_finishing::checked(&mut drawing, &mut inputs);
    assert!(failure.is_none(), "{failure:?}");
    assert!(checked.refusal.is_none(), "{:?}", checked.refusal);
    let (_tree, bindings) = extract_written_cells_and_bindings(&checked);

    // Three overlapping m1 contributions at identical coordinates stay completely distinct.
    let m1_contribs: Vec<_> = bindings
        .run_contributions
        .iter()
        .filter(|c| c.layer == "m1")
        .collect();
    assert_eq!(m1_contribs.len(), 3, "{m1_contribs:?}");
    let m1_ids: std::collections::HashSet<&str> = m1_contribs
        .iter()
        .map(|c| c.contribution_id.as_str())
        .collect();
    let m1_indices: std::collections::HashSet<u32> =
        m1_contribs.iter().map(|c| c.shape_index).collect();
    assert_eq!(m1_ids.len(), 3);
    assert_eq!(m1_indices.len(), 3);
    assert_eq!(
        m1_contribs
            .iter()
            .filter(|c| c.kind == EnumValue::from(ContributionKind::CONTRIBUTION_WIRE))
            .count(),
        2
    );
    assert_eq!(
        m1_contribs
            .iter()
            .filter(|c| c.kind == EnumValue::from(ContributionKind::CONTRIBUTION_VIA_PAD))
            .count(),
        1
    );

    // Via cut vs via pad separation in both run_contributions and layer_ownership.
    let via_cuts: Vec<_> = bindings
        .layer_ownership
        .iter()
        .filter(|o| o.is_via_cut)
        .collect();
    assert_eq!(via_cuts.len(), 1);
    assert_eq!(via_cuts[0].layer, "via1");
    assert_eq!(via_cuts[0].via_name, "v0");
    assert!(!via_cuts[0].is_via_pad);

    let via_pads: Vec<_> = bindings
        .layer_ownership
        .iter()
        .filter(|o| o.is_via_pad)
        .collect();
    assert_eq!(via_pads.len(), 2);
    assert!(via_pads.iter().all(|o| !o.is_via_cut && o.via_name == "v0"));

    // SiteBacking preserves all 3 overlapping m1 contributions and extraction midpoint.
    assert_eq!(bindings.site_backings.len(), 1);
    let backing = &bindings.site_backings[0];
    assert_eq!(backing.port, "a");
    assert_eq!(backing.pin_indices, vec![0]);
    assert_eq!(backing.shape_indices.len(), 3);
    assert_eq!(backing.contribution_ids.len(), 3);
    assert_eq!(backing.representative_points.len(), 1);
    assert_eq!(backing.representative_points[0].layer, "m1");
    assert_eq!(backing.representative_points[0].x_nm, 250);
    assert_eq!(backing.representative_points[0].y_nm, 150);

    // Pin-overlapped routing metal is NOT classified as a device terminal.
    assert!(bindings.terminal_pieces.is_empty());
}

#[test]
fn terminal_pieces_use_device_terminal_matcher_and_exclude_pinned_routing_metal() {
    let (tech, _) = load_tech("SKY130A");
    let layout = &tech.pdk().layout;
    let resistor_body = layout.resistors[0].body.clone();
    let resistor_head = layout.resistors[0].head.clone();
    let cap_plate = layout.capacitors[0].plate.clone();
    let cap_bottom = layout.capacitors[0].bottom.clone();

    let module = Module {
        name: "term_cell".to_string(),
        ports: vec![Port {
            name: "sig".to_string(),
            ..Default::default()
        }],
        body: Some(module::Body::Netlist(Box::new(Netlist {
            nets: vec!["sig".to_string()],
            ..Default::default()
        }))),
        ..Default::default()
    };
    let package = Package {
        top: "term_cell".to_string(),
        modules: vec![module],
        ..Default::default()
    };
    let mut inputs = make_inputs(tech, package, None, Children::new([]), vec![], None);
    let mut drawing = Drawing {
        cell: Geometry {
            shapes: vec![
                // 0: diff source/drain (terminal)
                make_shape("diff", "sig", 0, 0, 500, 400, "row_priv"),
                // 1: netless channel
                make_shape("diff", "", 500, 0, 700, 400, ""),
                // 2: gate poly over channel (terminal)
                make_shape("poly", "sig", 500, -100, 700, 500, "row_priv"),
                // 3: tap (terminal)
                make_shape("tap", "sig", 0, 1000, 400, 1400, ""),
                // 4: resistor body (netless mark)
                make_shape(&resistor_body, "", 0, 3000, 400, 5000, ""),
                // 5: resistor head touching body (terminal)
                make_shape(&resistor_head, "sig", 0, 5000, 400, 6000, ""),
                // 6: cap bottom under top plate (terminal)
                make_shape(&cap_bottom, "sig", -500, 7500, 2500, 10500, ""),
                // 7: cap top plate over bottom (terminal)
                make_shape(&cap_plate, "sig", 0, 8000, 2000, 10000, ""),
                // 8: routing metal overlapped by pin (NOT a device terminal!)
                make_shape("m1", "sig", 5000, 0, 6000, 400, ""),
            ],
            pins: vec![make_pin("m1", "sig", 5000, 0, 6000, 400, "")],
            ..Default::default()
        },
        ..Default::default()
    };

    // Call record_own_rows_and_instances via flatten/write by putting shapes on connected pieces
    // or directly verify via a clean minimal checked cell without connectivity errors.
    // To keep connectivity clean, tie everything with cuts/metal or use a valid single-net block:
    // Actually let's connect the pieces cleanly or verify on a cell with one net per terminal
    // each pinned so connectivity passes with zero opens!
    drawing.cell.shapes = vec![
        // 0: diff source/drain (terminal)
        make_shape("diff", "d", 0, 0, 500, 400, "priv_row"),
        // 1: netless diff channel
        make_shape("diff", "", 500, 0, 700, 400, ""),
        // 2: poly gate over channel (terminal)
        make_shape("poly", "g", 500, -130, 700, 530, "priv_row"),
        // 3: tap (terminal)
        make_shape("tap", "vss", 0, 2000, 400, 2400, ""),
        // 4: resistor body (netless)
        make_shape(&resistor_body, "", 0, 4000, 400, 6000, ""),
        // 5: resistor head touching body (terminal)
        make_shape(&resistor_head, "r", 0, 6000, 400, 7000, ""),
        // 6: cap bottom under top plate (terminal)
        make_shape(&cap_bottom, "cb", 0, 9000, 3000, 12000, ""),
        // 7: cap top plate over bottom (terminal)
        make_shape(&cap_plate, "ct", 500, 9500, 2500, 11500, ""),
        // 8: routing m1 overlapped by pin (NOT a device terminal!)
        make_shape("m1", "out", 5000, 0, 6000, 400, ""),
    ];
    drawing.cell.pins = vec![make_pin("m1", "out", 5000, 0, 6000, 400, "")];
    inputs.package = Package {
        top: "term_cell".to_string(),
        modules: vec![Module {
            name: "term_cell".to_string(),
            ports: vec![Port {
                name: "out".to_string(),
                ..Default::default()
            }],
            body: Some(module::Body::Netlist(Box::new(Netlist {
                nets: vec![
                    "d".to_string(),
                    "g".to_string(),
                    "vss".to_string(),
                    "r".to_string(),
                    "cb".to_string(),
                    "ct".to_string(),
                    "out".to_string(),
                ],
                ..Default::default()
            }))),
            ..Default::default()
        }],
        ..Default::default()
    };

    let (checked, failure) = draw_finishing::checked(&mut drawing, &mut inputs);
    assert!(failure.is_none(), "{failure:?}");
    assert!(checked.refusal.is_none(), "{:?}", checked.refusal);
    let (_tree, bindings) = extract_written_cells_and_bindings(&checked);

    let terminals: Vec<(&str, u32, &str)> = bindings
        .terminal_pieces
        .iter()
        .map(|t| (t.terminal.as_str(), t.shape_index, t.scope.as_str()))
        .collect();
    assert_eq!(
        terminals,
        vec![
            ("diff", 0, "priv_row"),
            ("gate", 2, "priv_row"),
            ("tap", 3, ""),
            ("resistor_head", 5, ""),
            ("capacitor_bottom_plate", 6, ""),
            ("capacitor_top_plate", 7, ""),
        ],
        "expected exactly the 6 DeviceTerminalMatcher terminal kinds, excluding pinned m1"
    );
    // All 6 terminal pieces also have CONTRIBUTION_TERMINAL records.
    let term_contribs: Vec<u32> = bindings
        .run_contributions
        .iter()
        .filter(|c| c.kind == EnumValue::from(ContributionKind::CONTRIBUTION_TERMINAL))
        .map(|c| c.shape_index)
        .collect();
    assert_eq!(term_contribs, vec![0, 2, 3, 5, 6, 7]);
}

#[test]
fn finishing_provenance_records_relaxed_strips_end_pads_and_notch_fills() {
    let (tech, _) = load_tech("GF180MCUD");
    // On GF180MCU:
    // - m1 min width is 230 nm, relaxed width (+15%) widens narrow m1 lines -> FINISHING_RELAXED_STRIP
    // - via1 cut (260x260) at the end of a narrow m1/m2 line gets end pads / relaxed enclosures
    //   -> FINISHING_END_PAD (and notch fill where an adjacent same-net bar forms a sub-spacing gap
    //   -> FINISHING_NOTCH_FILL)
    // - poly gate over netless diff channel gets gate end cap -> FINISHING_RELAXED_STRIP (gate_end_cap)
    let module = Module {
        name: "fin_cell".to_string(),
        ports: vec![Port {
            name: "a".to_string(),
            ..Default::default()
        }],
        body: Some(module::Body::Netlist(Box::new(Netlist {
            nets: vec!["a".to_string()],
            devices: vec![Device {
                name: "M1".to_string(),
                kind: Some(device::Kind::Mosfet(Box::new(Mosfet {
                    d: "a".to_string(),
                    g: "a".to_string(),
                    s: "a".to_string(),
                    b: "a".to_string(),
                    cell: "nfet_03v3".to_string(),
                    finger_width_nm: 600,
                    length_nm: 280,
                    fingers: 1,
                    multiplier: 1,
                    ..Default::default()
                }))),
                ..Default::default()
            }],
            ..Default::default()
        }))),
        ..Default::default()
    };
    let package = Package {
        top: "fin_cell".to_string(),
        modules: vec![module],
        ..Default::default()
    };
    let mut inputs = make_inputs(tech, package, None, Children::new([]), vec![], None);
    let mut drawing = Drawing {
        cell: Geometry {
            shapes: vec![
                // Minimal transistor finger so gate end caps fire cleanly.
                make_shape("diff", "a", 0, 0, 500, 600, ""),
                make_shape("diff", "", 500, 0, 780, 600, ""),
                make_shape("diff", "a", 780, 0, 1280, 600, ""),
                make_shape("poly", "a", 500, -220, 780, 820, ""),
                // Contacts on source diff, gate poly, and drain diff up to m1.
                make_shape("contact", "a", 140, 190, 360, 410, ""),
                make_shape("contact", "a", 530, 190, 750, 410, ""),
                make_shape("contact", "a", 920, 190, 1140, 410, ""),
                // Narrow m1 line (230 nm wide) running right to via1 -> widened + end pad.
                make_shape("m1", "a", 80, 185, 2500, 415, ""),
                // via1 at end of narrow m1 line -> relaxed enclosure / end pad.
                make_shape("via1", "a", 2180, 170, 2440, 430, ""),
                // m2 over via1 extending up + adjacent same-net m2 bar standing exactly 280 nm
                // away (m2 min space, so zero pre-existing notch) — expanding the via1 end pad
                // narrows the gap below 280 nm, triggering FINISHING_NOTCH_FILL cleanly.
                make_shape("m2", "a", 2170, 160, 2450, 2000, ""),
                make_shape("m2", "a", 2730, 160, 3200, 2000, ""),
                make_shape("m2", "a", 2170, 1600, 3200, 2000, ""),
                // Export pin on the m2 bar.
            ],
            pins: vec![make_pin("m2", "a", 2730, 1600, 3200, 2000, "")],
            ..Default::default()
        },
        ..Default::default()
    };
    drawing.own.add_drawn("M1".to_string(), 1).unwrap();

    let (checked, failure) = draw_finishing::checked(&mut drawing, &mut inputs);
    assert!(failure.is_none(), "{failure:?}");
    assert!(checked.refusal.is_none(), "{:?}", checked.refusal);
    let (tree, bindings) = extract_written_cells_and_bindings(&checked);

    let Some(cell::Body::Geometry(top_geom)) = &tree.message(0).body else {
        panic!("expected geometry");
    };
    assert!(
        !bindings.finishing_provenance.is_empty(),
        "expected finishing_provenance entries"
    );
    assert!(
        bindings
            .finishing_provenance
            .iter()
            .any(|f| f.kind == EnumValue::from(FinishingKind::FINISHING_RELAXED_STRIP)),
        "expected FINISHING_RELAXED_STRIP in {:?}",
        bindings.finishing_provenance
    );
    assert!(
        bindings
            .finishing_provenance
            .iter()
            .any(|f| f.kind == EnumValue::from(FinishingKind::FINISHING_END_PAD)),
        "expected FINISHING_END_PAD in {:?}",
        bindings.finishing_provenance
    );
    assert!(
        bindings
            .finishing_provenance
            .iter()
            .any(|f| f.kind == EnumValue::from(FinishingKind::FINISHING_NOTCH_FILL)),
        "expected FINISHING_NOTCH_FILL in {:?}",
        bindings.finishing_provenance
    );
    // Every finishing_provenance shape index points to a real relaxed_strip shape in the cell,
    // and every native-conductor finishing strip resolves its origin contribution ID after
    // native provenance is recorded.
    let contrib_by_shape: std::collections::HashMap<u32, &str> = bindings
        .run_contributions
        .iter()
        .map(|c| (c.shape_index, c.contribution_id.as_str()))
        .collect();
    for fp in &bindings.finishing_provenance {
        assert!(
            top_geom.shapes[fp.shape_index as usize].relaxed_strip,
            "finishing shape {} must have relaxed_strip=true",
            fp.shape_index
        );
        let orig_idx = fp
            .origin_shape_index
            .expect("finishing strip must record origin_shape_index");
        if let Some(&expected_cid) = contrib_by_shape.get(&orig_idx) {
            assert_eq!(
                fp.origin_contribution_id, expected_cid,
                "finishing shape {} must resolve native origin contribution ID",
                fp.shape_index
            );
        }
    }
}

#[test]
fn finishing_provenance_resolves_mirrored_same_net_notch_fills_to_local_partner() {
    use circuit_rust_proto::ledare::{Intent, SymmetryPair, intent};

    let (tech, _) = load_tech("GF180MCUD");
    // Symmetric two-transistor module pairing M1 and M2 so shared net "a" is
    // its own mirror image about x = 0, causing relaxed_pads to propose
    // mirrored left/right end pads sharing `proposal.fills` across both sides.
    let make_fet = |name: &str| Device {
        name: name.to_string(),
        kind: Some(device::Kind::Mosfet(Box::new(Mosfet {
            d: "a".to_string(),
            g: "a".to_string(),
            s: "a".to_string(),
            b: "a".to_string(),
            cell: "nfet_03v3".to_string(),
            finger_width_nm: 600,
            length_nm: 280,
            fingers: 1,
            multiplier: 1,
            ..Default::default()
        }))),
        ..Default::default()
    };
    let module = Module {
        name: "mirrored_fin_cell".to_string(),
        ports: vec![Port {
            name: "a".to_string(),
            ..Default::default()
        }],
        body: Some(module::Body::Netlist(Box::new(Netlist {
            nets: vec!["a".to_string()],
            devices: vec![make_fet("M1"), make_fet("M2")],
            intents: vec![Intent {
                kind: Some(intent::Kind::Symmetry(Box::new(SymmetryPair {
                    a: "M1".to_string(),
                    b: "M2".to_string(),
                    ..Default::default()
                }))),
                ..Default::default()
            }],
            ..Default::default()
        }))),
        ..Default::default()
    };
    let package = Package {
        top: "mirrored_fin_cell".to_string(),
        modules: vec![module],
        ..Default::default()
    };
    let mut inputs = make_inputs(tech, package, None, Children::new([]), vec![], None);

    // Mirror pair of via1 + m2 + adjacent m2 bars on net "a" reflected about x = 0:
    // Left side: via1 at (-2440, 170, -2180, 430), m2 over via at (-2450, 160, -2170, 2000),
    // adjacent m2 bar at (-3200, 160, -2730, 2000) -> notch fill at x in [-2730, -2450].
    // Right side: exact mirror at positive x -> notch fill at x in [2450, 2730].
    let shapes = vec![
        // Left transistor (M1) at negative x.
        make_shape("diff", "a", -1280, 0, -780, 600, ""),
        make_shape("diff", "", -780, 0, -500, 600, ""),
        make_shape("diff", "a", -500, 0, 0, 600, ""),
        make_shape("poly", "a", -780, -220, -500, 820, ""),
        make_shape("contact", "a", -1140, 190, -920, 410, ""),
        make_shape("contact", "a", -750, 190, -530, 410, ""),
        make_shape("contact", "a", -360, 190, -140, 410, ""),
        // Right transistor (M2) at positive x.
        make_shape("diff", "a", 0, 0, 500, 600, ""),
        make_shape("diff", "", 500, 0, 780, 600, ""),
        make_shape("diff", "a", 780, 0, 1280, 600, ""),
        make_shape("poly", "a", 500, -220, 780, 820, ""),
        make_shape("contact", "a", 140, 190, 360, 410, ""),
        make_shape("contact", "a", 530, 190, 750, 410, ""),
        make_shape("contact", "a", 920, 190, 1140, 410, ""),
        // Symmetric m1 connecting both sides to left and right via1 cuts.
        make_shape("m1", "a", -2500, 185, 2500, 415, ""),
        // Left via1 (index 15) + m2 over via (index 16) + adjacent m2 bar (index 17, 18).
        make_shape("via1", "a", -2440, 170, -2180, 430, ""),
        make_shape("m2", "a", -2450, 160, -2170, 2000, ""),
        make_shape("m2", "a", -3200, 160, -2730, 2000, ""),
        make_shape("m2", "a", -3200, 1600, -2170, 2000, ""),
        // Right via1 (index 19) + m2 over via (index 20) + adjacent m2 bar (index 21, 22).
        make_shape("via1", "a", 2180, 170, 2440, 430, ""),
        make_shape("m2", "a", 2170, 160, 2450, 2000, ""),
        make_shape("m2", "a", 2730, 160, 3200, 2000, ""),
        make_shape("m2", "a", 2170, 1600, 3200, 2000, ""),
    ];
    let mut drawing = Drawing {
        cell: Geometry {
            shapes: shapes.clone(),
            pins: vec![
                make_pin("m2", "a", -3200, 1600, -2170, 2000, ""),
                make_pin("m2", "a", 2170, 1600, 3200, 2000, ""),
            ],
            ..Default::default()
        },
        ..Default::default()
    };
    drawing.own.add_drawn("M1".to_string(), 1).unwrap();
    drawing.own.add_drawn("M2".to_string(), 1).unwrap();
    // Give the left and right via1/m2 shapes distinct lowered owners so any
    // cross-mirror attribution is caught immediately by both coordinates and owner_id.
    drawing
        .provenance
        .record_lowered_shape(15, &shapes[15], "left_via", None, &[], true, true);
    drawing.provenance.record_lowered_shape(
        16,
        &shapes[16],
        "left_via",
        Some("left_m2"),
        &[],
        false,
        false,
    );
    drawing
        .provenance
        .record_lowered_shape(19, &shapes[19], "right_via", None, &[], true, true);
    drawing.provenance.record_lowered_shape(
        20,
        &shapes[20],
        "right_via",
        Some("right_m2"),
        &[],
        false,
        false,
    );

    let (checked, failure) = draw_finishing::checked(&mut drawing, &mut inputs);
    assert!(failure.is_none(), "{failure:?}");
    assert!(checked.refusal.is_none(), "{:?}", checked.refusal);
    let (tree, bindings) = extract_written_cells_and_bindings(&checked);

    let Some(cell::Body::Geometry(top_geom)) = &tree.message(0).body else {
        panic!("expected geometry");
    };
    let notch_fills: Vec<_> = bindings
        .finishing_provenance
        .iter()
        .filter(|fp| fp.kind == EnumValue::from(FinishingKind::FINISHING_NOTCH_FILL))
        .collect();
    assert!(
        notch_fills.len() >= 2,
        "expected mirrored left and right notch fills, got {notch_fills:?}"
    );
    let mut saw_left = false;
    let mut saw_right = false;
    for fp in notch_fills {
        let fill_rect = cell_tree::rect(top_geom.shapes[fp.shape_index as usize].rect.as_option());
        let orig_idx = fp
            .origin_shape_index
            .expect("notch fill must record origin_shape_index");
        let orig_rect = cell_tree::rect(top_geom.shapes[orig_idx as usize].rect.as_option());
        if fill_rect.x1 <= 0 {
            saw_left = true;
            assert!(
                orig_rect.x1 <= 0,
                "left notch fill {:?} must reference left conductor, got orig_idx {orig_idx} {:?}",
                fill_rect,
                orig_rect
            );
            assert!(
                fp.owner_id == "left_m2" || fp.owner_id == "left_via",
                "left notch fill owner must be left side, got {:?}",
                fp.owner_id
            );
        } else if fill_rect.x0 >= 0 {
            saw_right = true;
            assert!(
                orig_rect.x0 >= 0,
                "right notch fill {:?} must reference right conductor, got orig_idx {orig_idx} {:?}",
                fill_rect,
                orig_rect
            );
            assert!(
                fp.owner_id == "right_m2" || fp.owner_id == "right_via",
                "right notch fill owner must be right side, got {:?}",
                fp.owner_id
            );
        }
    }
    assert!(
        saw_left && saw_right,
        "expected both left and right notch fills"
    );
}

#[test]
fn terminal_pieces_preserve_distinct_and_shared_logical_endpoints() {
    let (tech, _) = load_tech("GF180MCUD");
    // Differential pair M1 (inp -> outp, tail) and M2 (inn -> outn, tail), with:
    // - M1 having two separate fingers whose source diffusions sit on `tail`:
    //   outer source island (M1.s only) and shared middle island touching both
    //   M1 and M2 channels (["M1.s", "M2.s"]);
    // - M2 having an outer source island on `tail` (M2.s only);
    // - Two touching tap pieces forming one subdivided physical tap (same
    //   logical endpoint) plus a second disconnected tap (distinct endpoint).
    let module = Module {
        name: "pair_endpoints".to_string(),
        ports: ["inp", "inn", "outp", "outn", "tail", "vss"]
            .into_iter()
            .map(|n| Port {
                name: n.to_string(),
                ..Default::default()
            })
            .collect(),
        body: Some(module::Body::Netlist(Box::new(Netlist {
            nets: ["inp", "inn", "outp", "outn", "tail", "vss"]
                .into_iter()
                .map(str::to_string)
                .collect(),
            devices: vec![
                Device {
                    name: "M1".to_string(),
                    kind: Some(device::Kind::Mosfet(Box::new(Mosfet {
                        d: "outp".to_string(),
                        g: "inp".to_string(),
                        s: "tail".to_string(),
                        b: "vss".to_string(),
                        cell: "nfet_03v3".to_string(),
                        finger_width_nm: 600,
                        length_nm: 280,
                        fingers: 2,
                        multiplier: 1,
                        ..Default::default()
                    }))),
                    ..Default::default()
                },
                Device {
                    name: "M2".to_string(),
                    kind: Some(device::Kind::Mosfet(Box::new(Mosfet {
                        d: "outn".to_string(),
                        g: "inn".to_string(),
                        s: "tail".to_string(),
                        b: "vss".to_string(),
                        cell: "nfet_03v3".to_string(),
                        finger_width_nm: 600,
                        length_nm: 280,
                        fingers: 2,
                        multiplier: 1,
                        ..Default::default()
                    }))),
                    ..Default::default()
                },
            ],
            ..Default::default()
        }))),
        ..Default::default()
    };
    let package = Package {
        top: "pair_endpoints".to_string(),
        modules: vec![module],
        ..Default::default()
    };
    let mut inputs = make_inputs(tech, package, None, Children::new([]), vec![], None);

    // Row layout left to right (y = 0..600):
    // 0: diff tail (0..500)        -> M1.s only
    // 1: diff ""   (500..780)      -> M1 finger 1 channel
    // 2: diff outp (780..1280)     -> M1.d
    // 3: diff ""   (1280..1560)    -> M1 finger 2 channel
    // 4: diff tail (1560..2060)    -> SHARED between M1 and M2 -> ["M1.s", "M2.s"]
    // 5: diff ""   (2060..2340)    -> M2 finger 1 channel
    // 6: diff outn (2340..2840)    -> M2.d
    // 7: diff ""   (2840..3120)    -> M2 finger 2 channel
    // 8: diff tail (3120..3620)    -> M2.s only
    // 9..12: poly gates for M1 (inp) and M2 (inn)
    // 13, 14: two touching tap pieces on vss (-1000..-640) -> ONE tap endpoint
    // 15: disconnected tap piece on vss (1500..1860) -> SECOND tap endpoint
    let shapes = vec![
        make_shape("diff", "tail", 0, 0, 500, 600, ""),
        make_shape("diff", "", 500, 0, 780, 600, ""),
        make_shape("diff", "outp", 780, 0, 1280, 600, ""),
        make_shape("diff", "", 1280, 0, 1560, 600, ""),
        make_shape("diff", "tail", 1560, 0, 2060, 600, ""),
        make_shape("diff", "", 2060, 0, 2340, 600, ""),
        make_shape("diff", "outn", 2340, 0, 2840, 600, ""),
        make_shape("diff", "", 2840, 0, 3120, 600, ""),
        make_shape("diff", "tail", 3120, 0, 3620, 600, ""),
        make_shape("poly", "inp", 500, -220, 780, 820, ""),
        make_shape("poly", "inp", 1280, -220, 1560, 820, ""),
        make_shape("poly", "inn", 2060, -220, 2340, 820, ""),
        make_shape("poly", "inn", 2840, -220, 3120, 820, ""),
        make_shape("tap", "vss", 0, -1000, 1800, -640, ""),
        make_shape("tap", "vss", 1800, -1000, 3620, -640, ""),
        make_shape("tap", "vss", 0, 1500, 3620, 1860, ""),
        // nplus implant over the NMOS channels so `fingers` identifies polarity.
        make_shape("nplus", "", -200, -200, 3820, 800, ""),
        // Minimal contacts/pins so check passes.
        make_shape("contact", "tail", 140, 190, 360, 410, ""),
        make_shape("contact", "outp", 920, 190, 1140, 410, ""),
        make_shape("contact", "tail", 1700, 190, 1920, 410, ""),
        make_shape("contact", "outn", 2480, 190, 2700, 410, ""),
        make_shape("contact", "tail", 3260, 190, 3480, 410, ""),
        make_shape("contact", "inp", 530, 190, 750, 410, ""),
        make_shape("contact", "inp", 1310, 190, 1530, 410, ""),
        make_shape("contact", "inn", 2090, 190, 2310, 410, ""),
        make_shape("contact", "inn", 2870, 190, 3090, 410, ""),
        make_shape("contact", "vss", 200, -930, 420, -710, ""),
        make_shape("contact", "vss", 200, 1570, 420, 1790, ""),
        make_shape("m1", "tail", 80, -480, 3540, -240, ""),
        make_shape("m1", "tail", 80, -240, 420, 470, ""),
        make_shape("m1", "tail", 1640, -240, 1980, 470, ""),
        make_shape("m1", "tail", 3200, -240, 3540, 470, ""),
        make_shape("m1", "outp", 860, 50, 1200, 500, ""),
        make_shape("m1", "outn", 2420, 50, 2760, 500, ""),
        make_shape("m1", "inp", 470, 600, 1590, 900, ""),
        make_shape("m1", "inp", 470, 130, 810, 600, ""),
        make_shape("m1", "inp", 1250, 130, 1590, 600, ""),
        make_shape("m1", "inn", 2030, 600, 3150, 900, ""),
        make_shape("m1", "inn", 2030, 130, 2370, 600, ""),
        make_shape("m1", "inn", 2810, 130, 3150, 600, ""),
        // Connect the two physically separate `vss` tap islands via m1 routing
        // on the left so the net is electrically connected while the `tap`
        // shapes themselves stay in two disconnected physical tap islands.
        make_shape("m1", "vss", -600, -990, -260, 1850, ""),
        make_shape("m1", "vss", -260, -990, 480, -650, ""),
        make_shape("m1", "vss", -260, 1510, 480, 1850, ""),
    ];
    let mut drawing = Drawing {
        cell: Geometry {
            shapes,
            pins: vec![
                make_pin("m1", "tail", 80, -480, 3540, -240, ""),
                make_pin("m1", "outp", 860, 50, 1200, 500, ""),
                make_pin("m1", "outn", 2420, 50, 2760, 500, ""),
                make_pin("m1", "inp", 470, 600, 1590, 900, ""),
                make_pin("m1", "inn", 2030, 600, 3150, 900, ""),
                make_pin("m1", "vss", -600, -990, -260, 1850, ""),
            ],
            ..Default::default()
        },
        ..Default::default()
    };
    drawing.own.add_drawn("M1".to_string(), 2).unwrap();
    drawing.own.add_drawn("M2".to_string(), 2).unwrap();

    let (checked, failure) = draw_finishing::checked(&mut drawing, &mut inputs);
    assert!(failure.is_none(), "{failure:?}");
    assert!(checked.refusal.is_none(), "{:?}", checked.refusal);
    let (_, bindings) = extract_written_cells_and_bindings(&checked);

    let by_shape: std::collections::HashMap<u32, &[String]> = bindings
        .terminal_pieces
        .iter()
        .map(|tp| (tp.shape_index, tp.endpoints.as_slice()))
        .collect();
    assert_eq!(by_shape[&0], ["M1.s"]);
    assert_eq!(by_shape[&2], ["M1.d"]);
    assert_eq!(by_shape[&4], ["M1.s", "M2.s"]);
    assert_eq!(by_shape[&6], ["M2.d"]);
    assert_eq!(by_shape[&8], ["M2.s"]);
    assert_eq!(by_shape[&9], ["M1.g"]);
    assert_eq!(by_shape[&10], ["M1.g"]);
    assert_eq!(by_shape[&11], ["M2.g"]);
    assert_eq!(by_shape[&12], ["M2.g"]);
    // Touching tap subdivisions (shapes 13 and 14) share one logical tap endpoint;
    // disconnected tap (shape 15) gets a distinct logical tap endpoint.
    assert_eq!(by_shape[&13].len(), 1);
    assert!(by_shape[&13][0].starts_with("tap:"));
    assert_eq!(by_shape[&13], by_shape[&14]);
    assert_ne!(by_shape[&13], by_shape[&15]);
    assert!(by_shape[&15][0].starts_with("tap:"));
}

#[test]
fn tied_mosfet_terminals_follow_finger_side_convention_and_junction_covers_omit_segments() {
    let (tech, _) = load_tech("GF180MCUD");
    // Two tied-SD MOSFETs (d == s == "vss"):
    // - MD: vertical gate (2 fingers sharing a middle diffusion):
    //   left outer diff -> ["MD.s"], shared middle diff -> ["MD.d", "MD.s"],
    //   right outer diff -> ["MD.d"].
    // - MR: horizontal gate (1 finger, 90-degree turned):
    //   bottom diff -> ["MR.s"], top diff -> ["MR.d"].
    // Plus a non-run junction copper-group cover (`a_reach.turn`) recorded via
    // `record_lowered_shape` with `run_id = None`, verifying junction ownership
    // stays in `layer_ownership` while `run_id` and `segment_handles` stay empty.
    let module = Module {
        name: "tied_and_cover".to_string(),
        ports: ["vss", "g1", "g2"]
            .into_iter()
            .map(|n| Port {
                name: n.to_string(),
                ..Default::default()
            })
            .collect(),
        body: Some(module::Body::Netlist(Box::new(Netlist {
            nets: ["vss", "g1", "g2"]
                .into_iter()
                .map(str::to_string)
                .collect(),
            devices: vec![
                Device {
                    name: "MD".to_string(),
                    kind: Some(device::Kind::Mosfet(Box::new(Mosfet {
                        d: "vss".to_string(),
                        g: "g1".to_string(),
                        s: "vss".to_string(),
                        b: "vss".to_string(),
                        cell: "nfet_03v3".to_string(),
                        finger_width_nm: 600,
                        length_nm: 280,
                        fingers: 2,
                        multiplier: 1,
                        ..Default::default()
                    }))),
                    ..Default::default()
                },
                Device {
                    name: "MR".to_string(),
                    kind: Some(device::Kind::Mosfet(Box::new(Mosfet {
                        d: "vss".to_string(),
                        g: "g2".to_string(),
                        s: "vss".to_string(),
                        b: "vss".to_string(),
                        cell: "nfet_03v3".to_string(),
                        finger_width_nm: 600,
                        length_nm: 280,
                        fingers: 1,
                        multiplier: 1,
                        ..Default::default()
                    }))),
                    ..Default::default()
                },
            ],
            ..Default::default()
        }))),
        ..Default::default()
    };
    let package = Package {
        top: "tied_and_cover".to_string(),
        modules: vec![module],
        ..Default::default()
    };
    let mut inputs = make_inputs(tech, package, None, Children::new([]), vec![], None);

    // 0: MD left outer diff (0..500, 0..600) -> ["MD.s"]
    // 1: MD finger 1 channel (500..780, 0..600)
    // 2: MD shared middle diff (780..1280, 0..600) -> ["MD.d", "MD.s"]
    // 3: MD finger 2 channel (1280..1560, 0..600)
    // 4: MD right outer diff (1560..2060, 0..600) -> ["MD.d"]
    // 5, 6: MD vertical poly gates (g1)
    // 7: MR bottom diff (3000..3600, 0..500) -> ["MR.s"]
    // 8: MR channel (3000..3600, 500..780)
    // 9: MR top diff (3000..3600, 780..1280) -> ["MR.d"]
    // 10: MR horizontal poly gate (g2)
    // 11: nplus implant
    // 12..: contacts + m1 + junction cover shape (index 19)
    let shapes = vec![
        make_shape("diff", "vss", 0, 0, 500, 600, ""),
        make_shape("diff", "", 500, 0, 780, 600, ""),
        make_shape("diff", "vss", 780, 0, 1280, 600, ""),
        make_shape("diff", "", 1280, 0, 1560, 600, ""),
        make_shape("diff", "vss", 1560, 0, 2060, 600, ""),
        make_shape("poly", "g1", 500, -220, 780, 1050, ""),
        make_shape("poly", "g1", 1280, -220, 1560, 1050, ""),
        make_shape("diff", "vss", 3000, 0, 3600, 500, ""),
        make_shape("diff", "", 3000, 500, 3600, 780, ""),
        make_shape("diff", "vss", 3000, 780, 3600, 1280, ""),
        make_shape("poly", "g2", 2780, 500, 3820, 780, ""),
        make_shape("nplus", "", -200, -200, 4000, 1500, ""),
        make_shape("contact", "vss", 140, 190, 360, 410, ""),
        make_shape("contact", "vss", 920, 190, 1140, 410, ""),
        make_shape("contact", "vss", 1700, 190, 1920, 410, ""),
        make_shape("contact", "g1", 530, 700, 750, 920, ""),
        make_shape("contact", "g1", 1310, 700, 1530, 920, ""),
        make_shape("contact", "vss", 3190, 140, 3410, 360, ""),
        make_shape("contact", "vss", 3190, 920, 3410, 1140, ""),
        make_shape("contact", "g2", 2820, 530, 3040, 750, ""),
        // Index 20: lowered junction copper-group cover (owner = "a_reach.turn").
        make_shape("m1", "g1", 470, 640, 1590, 980, ""),
        make_shape("m1", "g2", 2760, 470, 3100, 920, ""),
        make_shape("m1", "vss", 80, -480, 3470, -240, ""),
        make_shape("m1", "vss", 80, -240, 420, 470, ""),
        make_shape("m1", "vss", 860, -240, 1200, 470, ""),
        make_shape("m1", "vss", 1640, -240, 1980, 470, ""),
        make_shape("m1", "vss", 3130, -240, 3470, 420, ""),
        make_shape("m1", "vss", 3470, 80, 3900, 1200, ""),
        make_shape("m1", "vss", 3130, 860, 3900, 1200, ""),
    ];
    let mut drawing = Drawing {
        cell: Geometry {
            shapes: shapes.clone(),
            pins: vec![
                make_pin("m1", "vss", 80, -480, 3470, -240, ""),
                make_pin("m1", "g1", 470, 640, 1590, 980, ""),
                make_pin("m1", "g2", 2760, 470, 3100, 920, ""),
            ],
            ..Default::default()
        },
        ..Default::default()
    };
    drawing.own.add_drawn("MD".to_string(), 2).unwrap();
    drawing.own.add_drawn("MR".to_string(), 1).unwrap();
    // Record index 20 as a lowered junction copper-group cover (not in `Drawn.runs`).
    drawing.provenance.record_lowered_shape(
        20,
        &shapes[20],
        "a_reach.turn",
        None,
        &[],
        false,
        false,
    );

    let (checked, failure) = draw_finishing::checked(&mut drawing, &mut inputs);
    assert!(failure.is_none(), "{failure:?}");
    assert!(checked.refusal.is_none(), "{:?}", checked.refusal);
    let (_, bindings) = extract_written_cells_and_bindings(&checked);

    let by_shape: std::collections::HashMap<u32, &[String]> = bindings
        .terminal_pieces
        .iter()
        .map(|tp| (tp.shape_index, tp.endpoints.as_slice()))
        .collect();
    // Vertical-gate tied MOSFET MD: left=s, shared middle=[d, s], right=d.
    assert_eq!(by_shape[&0], ["MD.s"]);
    assert_eq!(by_shape[&2], ["MD.d", "MD.s"]);
    assert_eq!(by_shape[&4], ["MD.d"]);
    // Horizontal-gate tied MOSFET MR: bottom=s, top=d.
    assert_eq!(by_shape[&7], ["MR.s"]);
    assert_eq!(by_shape[&9], ["MR.d"]);

    // Junction copper cover shape 20 keeps ownership in layer_ownership
    // without fabricating a run_id or segment handle.
    let cover_rc = bindings
        .run_contributions
        .iter()
        .find(|c| c.shape_index == 20)
        .expect("cover contribution");
    assert_eq!(cover_rc.run_id, "");
    assert!(
        cover_rc.segment_handles.is_empty(),
        "junction cover must not fabricate segment_handles: {:?}",
        cover_rc.segment_handles
    );
    let cover_lo = bindings
        .layer_ownership
        .iter()
        .find(|o| o.shape_index == 20)
        .expect("cover layer ownership");
    assert_eq!(cover_lo.owner_id, "a_reach.turn");
}

fn build_checked_child(
    cell_name: &str,
    target_label: &str,
    field: &str,
    pdk: &str,
    pdk_rules_digest: &str,
    named_site_key: Option<&str>,
) -> (Library, Vec<u8>, Child, String) {
    let pin_rect = Rect::new(0, 0, 400, 400);
    let lib = Library {
        top: cell_name.to_string(),
        pdk: pdk.to_string(),
        cells: vec![Cell {
            name: cell_name.to_string(),
            body: Some(cell::Body::Geometry(Box::new(Geometry {
                shapes: vec![make_shape("m1", "a", 0, 0, 400, 400, "")],
                pins: vec![make_pin("m1", "a", 0, 0, 400, 400, "")],
                ..Default::default()
            }))),
            ..Default::default()
        }],
        ..Default::default()
    };
    let bytes = lib.encode_to_vec();
    let tree = Tree::read(bytes.clone()).expect("child tree");
    let cell_fp = physical_interface::tree_fingerprints(&tree).unwrap()[0].clone();
    let region = Region::from_rects([pin_rect]).unwrap().to_proto();
    let site_key = named_site_key.unwrap_or("").to_string();
    let iface = PhysicalInterface {
        format_version: FORMAT_VERSION,
        semantics_version: SEMANTICS_VERSION,
        identity: MessageField::some(InterfaceIdentity {
            target_label: target_label.to_string(),
            pdk: pdk.to_string(),
            pdk_rules_digest: pdk_rules_digest.to_string(),
            top_cell: cell_name.to_string(),
            cell_fingerprint: cell_fp,
            ..Default::default()
        }),
        outline: MessageField::some(physical_interface::proto_rect(pin_rect)),
        ports: vec![InterfacePort {
            name: "a".to_string(),
            single_unnamed_site: site_key.is_empty(),
            sites: vec![Site {
                key: site_key,
                layer: "m1".to_string(),
                region: MessageField::some(region),
                ..Default::default()
            }],
            ..Default::default()
        }],
        ..Default::default()
    };
    let expected = expected_identity_of(&iface).expect("expected identity");
    let digest = interface_digest(&iface);
    let child = Child::with_binding(
        lib.clone(),
        bytes.clone(),
        format!("{target_label}'s layout"),
        ChildBinding {
            field: field.to_string(),
            target_label: target_label.to_string(),
            interface: Some(iface),
            expected: Some(expected),
        },
    );
    (lib, bytes, child, digest)
}

#[test]
fn multi_level_subcell_flattening_transforms_rects_scopes_ids_and_placements() {
    let (tech, pdk_digest) = load_tech("SKY130A");
    let (_leaf_lib, _leaf_bytes, leaf_child, leaf_digest) = build_checked_child(
        "leaf",
        "@@//pkg:leaf",
        "leaf_field",
        "sky130A",
        &pdk_digest,
        None,
    );

    let top_mod = Module {
        name: "top_block".to_string(),
        ports: vec![Port {
            name: "a".to_string(),
            ..Default::default()
        }],
        body: Some(module::Body::Netlist(Box::new(Netlist {
            nets: vec!["a".to_string()],
            instances: vec![Instance {
                name: "X1".to_string(),
                module: "leaf".to_string(),
                connections: vec![Connection {
                    port: "a".to_string(),
                    net: "a".to_string(),
                    ..Default::default()
                }],
                ..Default::default()
            }],
            ..Default::default()
        }))),
        ..Default::default()
    };
    let leaf_mod = Module {
        name: "leaf".to_string(),
        ports: vec![Port {
            name: "a".to_string(),
            ..Default::default()
        }],
        ..Default::default()
    };
    let package = Package {
        top: "top_block".to_string(),
        modules: vec![top_mod, leaf_mod],
        ..Default::default()
    };
    let sb = SchematicBindings {
        module: "top_block".to_string(),
        instances: vec![InstanceBinding {
            name: "X1".to_string(),
            child_field: "leaf_field".to_string(),
            ..Default::default()
        }],
        ..Default::default()
    };

    // Level 2: `inner` subcell placing `X1` at (100, 200, rot=90, mirror=false)
    let x1_tf = Transform::checked(100, 200, 90, false).unwrap();
    let inner_part = Part {
        name: "inner".to_string(),
        instances: vec!["X1".to_string()],
        ports: vec!["a".to_string()],
        ..Default::default()
    };
    let mut inner_children = Children::new([leaf_child]);
    inner_children.set_pdk_rules_digest(pdk_digest.clone());
    let mut inner_inputs = make_inputs(
        tech.clone(),
        package.clone(),
        Some(sb.clone()),
        inner_children,
        vec![],
        Some(inner_part.clone()),
    );
    let mut inner_drawing = Drawing {
        cell: Geometry {
            subcell: true,
            shapes: vec![
                // Wire touching X1's rotated pin: leaf pin (0,0)-(400,400) rotated 90 at (100,200) -> (-300,200)-(100,600)
                make_shape("m1", "a", -300, 200, 100, 600, ""),
                make_shape("diff", "a", 500, 200, 900, 600, ""),
                make_shape("m1", "a", 100, 200, 900, 600, ""),
                make_shape("contact", "a", 600, 300, 770, 470, ""),
                make_shape("li", "a", 500, 200, 900, 600, ""),
                make_shape("mcon", "a", 600, 300, 770, 470, ""),
            ],
            placements: vec![Placement {
                name: "X1".to_string(),
                cell: "leaf".to_string(),
                x: x1_tf.x,
                y: x1_tf.y,
                rotation: x1_tf.rotation,
                mirror: x1_tf.mirror,
                ..Default::default()
            }],
            pins: vec![make_pin("m1", "a", -300, 200, 100, 600, "")],
            ..Default::default()
        },
        ..Default::default()
    };
    inner_drawing.provenance.source_handles.push(SourceHandle {
        handle: "inner_wire".to_string(),
        kind: "wire".to_string(),
        scope: String::new(),
        along_handle: "t0".to_string(),
        orientation: EnumValue::from(Axis::AXIS_HORIZONTAL),
        ..Default::default()
    });
    let (inner_checked, inner_fail) =
        draw_finishing::checked(&mut inner_drawing, &mut inner_inputs);
    assert!(inner_fail.is_none(), "{inner_fail:?}");
    assert!(
        inner_checked.refusal.is_none(),
        "{:?}",
        inner_checked.refusal
    );
    let (inner_tree, inner_bindings) = extract_written_cells_and_bindings(&inner_checked);
    let inner_lib: Library = build_decode::decode(
        &inner_checked
            .written
            .as_ref()
            .unwrap()
            .files
            .iter()
            .find(|(f, _)| *f == "--cells")
            .unwrap()
            .1,
    )
    .unwrap();
    let _ = inner_tree;

    // Level 1: `outer` subcell placing `inner` at (1000, 2000, rot=90, mirror=true)
    let inner_tf = Transform::checked(1000, 2000, 90, true).unwrap();
    let outer_part = Part {
        name: "outer".to_string(),
        instances: vec!["X1".to_string()],
        subcells: vec!["inner".to_string()],
        ports: vec!["a".to_string()],
        ..Default::default()
    };
    let (_, _, leaf_child2, _) = build_checked_child(
        "leaf",
        "@@//pkg:leaf",
        "leaf_field",
        "sky130A",
        &pdk_digest,
        None,
    );
    let mut outer_children = Children::new([leaf_child2]);
    outer_children.set_pdk_rules_digest(pdk_digest.clone());
    let mut outer_inputs = make_inputs(
        tech.clone(),
        package.clone(),
        Some(sb.clone()),
        outer_children,
        vec![Subcell {
            part: MessageField::some(inner_part),
            cells: MessageField::some(inner_lib),
            ..Default::default()
        }],
        Some(outer_part.clone()),
    );
    let inner_pin_in_outer = inner_tf.rect(&Rect::new(-300, 200, 100, 600));
    let mut outer_drawing = Drawing {
        cell: Geometry {
            subcell: true,
            shapes: vec![make_shape(
                "m1",
                "a",
                inner_pin_in_outer.x0,
                inner_pin_in_outer.y0,
                inner_pin_in_outer.x1,
                inner_pin_in_outer.y1,
                "",
            )],
            placements: vec![Placement {
                name: "inner".to_string(),
                cell: "inner".to_string(),
                x: inner_tf.x,
                y: inner_tf.y,
                rotation: inner_tf.rotation,
                mirror: inner_tf.mirror,
                ..Default::default()
            }],
            pins: vec![make_pin(
                "m1",
                "a",
                inner_pin_in_outer.x0,
                inner_pin_in_outer.y0,
                inner_pin_in_outer.x1,
                inner_pin_in_outer.y1,
                "",
            )],
            ..Default::default()
        },
        ..Default::default()
    };
    // Outer draws completely without reading inner_bindings; it records pure
    // geometry-only FlattenedSubcell metadata to be merged post-draw.
    let (outer_checked, outer_fail) =
        draw_finishing::checked(&mut outer_drawing, &mut outer_inputs);
    assert!(outer_fail.is_none(), "{outer_fail:?}");
    assert!(
        outer_checked.refusal.is_none(),
        "{:?}",
        outer_checked.refusal
    );
    let (outer_tree, outer_local_bindings) = extract_written_raw_cells_and_bindings(&outer_checked);
    assert_eq!(outer_local_bindings.flattened_subcells.len(), 1);
    assert_eq!(outer_local_bindings.flattened_subcells[0].instance, "inner");
    assert!(
        validate_drawing_bindings(&outer_local_bindings, &outer_tree).is_err(),
        "unmerged local DrawingBindings with flattened_subcells must be rejected"
    );
    let outer_lib: Library = build_decode::decode(
        &outer_checked
            .written
            .as_ref()
            .unwrap()
            .files
            .iter()
            .find(|(f, _)| *f == "--cells")
            .unwrap()
            .1,
    )
    .unwrap();

    // Level 0: `top_block` placing `outer` at (5000, -1000, rot=270, mirror=false)
    let outer_tf = Transform::checked(5000, -1000, 270, false).unwrap();
    let (_, _, leaf_child3, _) = build_checked_child(
        "leaf",
        "@@//pkg:leaf",
        "leaf_field",
        "sky130A",
        &pdk_digest,
        None,
    );
    let mut top_children = Children::new([leaf_child3]);
    top_children.set_pdk_rules_digest(pdk_digest.clone());
    let mut top_inputs = make_inputs(
        tech,
        package,
        Some(sb),
        top_children,
        vec![Subcell {
            part: MessageField::some(outer_part),
            cells: MessageField::some(outer_lib),
            ..Default::default()
        }],
        None,
    );
    let outer_pin_in_top = outer_tf.rect(&inner_pin_in_outer);
    let mut top_drawing = Drawing {
        cell: Geometry {
            shapes: vec![make_shape(
                "m1",
                "a",
                outer_pin_in_top.x0,
                outer_pin_in_top.y0,
                outer_pin_in_top.x1,
                outer_pin_in_top.y1,
                "",
            )],
            placements: vec![Placement {
                name: "outer".to_string(),
                cell: "outer".to_string(),
                x: outer_tf.x,
                y: outer_tf.y,
                rotation: outer_tf.rotation,
                mirror: outer_tf.mirror,
                ..Default::default()
            }],
            pins: vec![make_pin(
                "m1",
                "a",
                outer_pin_in_top.x0,
                outer_pin_in_top.y0,
                outer_pin_in_top.x1,
                outer_pin_in_top.y1,
                "",
            )],
            ..Default::default()
        },
        ..Default::default()
    };
    // Top also draws completely without reading outer_bindings.
    let (top_checked, top_fail) = draw_finishing::checked(&mut top_drawing, &mut top_inputs);
    assert!(top_fail.is_none(), "{top_fail:?}");
    assert!(top_checked.refusal.is_none(), "{:?}", top_checked.refusal);
    let (top_tree, top_local_bindings) = extract_written_raw_cells_and_bindings(&top_checked);
    assert_eq!(top_local_bindings.flattened_subcells.len(), 1);
    assert_eq!(top_local_bindings.flattened_subcells[0].instance, "outer");
    assert!(
        validate_drawing_bindings(&top_local_bindings, &top_tree).is_err(),
        "unmerged top DrawingBindings with flattened_subcells must be rejected"
    );

    let top_bindings = merge_drawing_bindings(
        &top_local_bindings,
        top_tree.geometry(0),
        &|depth, subcell_name| match (depth, subcell_name) {
            (0, "outer") => Ok(outer_local_bindings.clone()),
            (1, "inner") => Ok(inner_bindings.clone()),
            other => Err(format!("unexpected lookup {other:?}")),
        },
    )
    .expect("merge nested subcell bindings");
    validate_drawing_bindings(&top_bindings, &top_tree)
        .expect("merged nested DrawingBindings must pass validate_drawing_bindings");

    // Composed placement transform for X1 across 2 nested subcells.
    let expected_x1_tf = x1_tf.then(&inner_tf).then(&outer_tf);
    assert_eq!(top_bindings.instances.len(), 1);
    let inst = &top_bindings.instances[0];
    assert_eq!(inst.instance, "X1");
    assert_eq!(inst.scope, "outer/inner");
    assert_eq!(inst.child_field, "leaf_field");
    assert_eq!(inst.child_target_label, "@@//pkg:leaf");
    assert_eq!(inst.child_top_cell, "leaf");
    assert_eq!(inst.child_interface_digest, leaf_digest);
    assert_eq!(
        (inst.x, inst.y, inst.rotation, inst.mirror),
        (
            expected_x1_tf.x,
            expected_x1_tf.y,
            expected_x1_tf.rotation,
            expected_x1_tf.mirror
        )
    );

    // Flattened inner diff terminal has scope "outer/inner", namespaced ID, and transformed rect.
    let expected_diff_rect = inner_tf
        .then(&outer_tf)
        .rect(&Rect::new(500, 200, 900, 600));
    let diff_piece = top_bindings
        .terminal_pieces
        .iter()
        .find(|t| t.layer == "diff")
        .expect("flattened diff terminal piece");
    assert_eq!(diff_piece.scope, "outer/inner");
    assert!(
        diff_piece.piece_id.starts_with("outer/inner/"),
        "expected namespaced piece_id, got {}",
        diff_piece.piece_id
    );
    assert_eq!(
        cell_tree::rect(diff_piece.rect.as_option()),
        expected_diff_rect
    );

    // Flattened SourceHandle preserved scope and rotated orientation cleanly (90 + 270 = 360 -> HORIZONTAL).
    let inner_handle = top_bindings
        .source_handles
        .iter()
        .find(|h| h.handle == "inner_wire")
        .expect("flattened source handle");
    assert_eq!(inner_handle.scope, "outer/inner");
    assert_eq!(
        inner_handle.orientation,
        EnumValue::from(Axis::AXIS_HORIZONTAL)
    );

    // Verify SitePoint transformation helper directly under rotation + mirror + translation.
    let pt = SitePoint {
        layer: "m1".to_string(),
        x_nm: 100,
        y_nm: 250,
        ..Default::default()
    };
    let moved_pt = transform_site_point(&inner_tf, &pt).expect("transformed point");
    let (ex, ey) = inner_tf.point(100, 250);
    assert_eq!((moved_pt.x_nm, moved_pt.y_nm), (ex, ey));
    assert_eq!(moved_pt.layer, "m1");
}

#[test]
fn repeated_placements_distinct_variants_and_forwarded_named_site_copy() {
    let (tech, pdk_digest) = load_tech("SKY130A");
    let (_, _, child_a, digest_a) = build_checked_child(
        "stage",
        "@@//pkg:stage_a",
        "stage_a",
        "sky130A",
        &pdk_digest,
        Some("west"),
    );
    let (_, _, child_b, digest_b) = build_checked_child(
        "stage",
        "@@//pkg:stage_b",
        "stage_b",
        "sky130A",
        &pdk_digest,
        Some("east"),
    );
    assert_ne!(digest_a, digest_b);

    let parent_mod = Module {
        name: "parent_block".to_string(),
        ports: vec![Port {
            name: "in_a".to_string(),
            ..Default::default()
        }],
        body: Some(module::Body::Netlist(Box::new(Netlist {
            nets: vec!["in_a".to_string()],
            instances: vec![
                Instance {
                    name: "X1".to_string(),
                    module: "stage".to_string(),
                    connections: vec![Connection {
                        port: "a".to_string(),
                        net: "in_a".to_string(),
                        ..Default::default()
                    }],
                    ..Default::default()
                },
                Instance {
                    name: "X2".to_string(),
                    module: "stage".to_string(),
                    connections: vec![Connection {
                        port: "a".to_string(),
                        net: "in_a".to_string(),
                        ..Default::default()
                    }],
                    ..Default::default()
                },
                Instance {
                    name: "X3".to_string(),
                    module: "stage".to_string(),
                    connections: vec![Connection {
                        port: "a".to_string(),
                        net: "in_a".to_string(),
                        ..Default::default()
                    }],
                    ..Default::default()
                },
            ],
            ..Default::default()
        }))),
        ..Default::default()
    };
    let stage_mod = Module {
        name: "stage".to_string(),
        ports: vec![Port {
            name: "a".to_string(),
            ..Default::default()
        }],
        ..Default::default()
    };
    let package = Package {
        top: "parent_block".to_string(),
        modules: vec![parent_mod, stage_mod],
        ..Default::default()
    };
    let sb = SchematicBindings {
        module: "parent_block".to_string(),
        instances: vec![
            InstanceBinding {
                name: "X1".to_string(),
                child_field: "stage_a".to_string(),
                ..Default::default()
            },
            InstanceBinding {
                name: "X2".to_string(),
                child_field: "stage_b".to_string(),
                ..Default::default()
            },
            InstanceBinding {
                name: "X3".to_string(),
                child_field: "stage_a".to_string(),
                ..Default::default()
            },
        ],
        ..Default::default()
    };
    let mut children = Children::new([child_a, child_b]);
    children.set_pdk_rules_digest(pdk_digest);
    let mut inputs = make_inputs(tech, package, Some(sb), children, vec![], None);

    // Place X1, X2, X3 horizontally and connect their `a` pins together with one m1 wire.
    let placed_rows = Placed {
        rows: MessageField::some(Rows {
            rows: vec![Row {
                name: "cells".to_string(),
                contacts: vec![Contact {
                    name: "cells.X1.a".to_string(),
                    shape: MessageField::some(make_shape("m1", "in_a", 0, 0, 400, 400, "")),
                    kind: EnumValue::from(contact::Kind::TERMINAL),
                    device: "X1".to_string(),
                    terminal: "a".to_string(),
                    ..Default::default()
                }],
                ..Default::default()
            }],
            pins: vec![RowPin {
                name: "cells.X1.a".to_string(),
                shape: MessageField::some(make_shape("m1", "in_a", 0, 0, 400, 400, "")),
                ..Default::default()
            }],
            ..Default::default()
        }),
        placed_rows: vec![PlacedRow {
            placements: vec![
                Placement {
                    name: "X1".to_string(),
                    cell: "stage".to_string(),
                    x: 0,
                    y: 0,
                    ..Default::default()
                },
                Placement {
                    name: "X2".to_string(),
                    cell: "stage".to_string(),
                    x: 1000,
                    y: 0,
                    ..Default::default()
                },
                Placement {
                    name: "X3".to_string(),
                    cell: "stage".to_string(),
                    x: 2000,
                    y: 0,
                    ..Default::default()
                },
            ],
            ..Default::default()
        }],
        ..Default::default()
    };

    let mut drawing = Drawing {
        cell: Geometry {
            shapes: vec![make_shape("m1", "in_a", 0, 0, 2400, 400, "")],
            placements: vec![
                Placement {
                    name: "X1".to_string(),
                    cell: "stage".to_string(),
                    x: 0,
                    y: 0,
                    ..Default::default()
                },
                Placement {
                    name: "X2".to_string(),
                    cell: "stage".to_string(),
                    x: 1000,
                    y: 0,
                    ..Default::default()
                },
                Placement {
                    name: "X3".to_string(),
                    cell: "stage".to_string(),
                    x: 2000,
                    y: 0,
                    ..Default::default()
                },
            ],
            ..Default::default()
        },
        ..Default::default()
    };
    drawing.rows.native = Some(draw_state::Native {
        rows: draw_rows::Object::Rows(Box::default()),
        placed: Some(placed_rows.encode_to_vec().into()),
    });

    // Forward X1's pin `a` (named site "west") as parent port `in_a` via `applied::said`,
    // alongside SourceHandles in `Expanded`.
    let expanded = Expanded {
        frames: vec![FrameIndex {
            name: "main".to_string(),
            tracks: vec![TrackIndex {
                label: "t_top".to_string(),
                wires: vec![WireIndex {
                    name: "w_in".to_string(),
                    net: "in_a".to_string(),
                    layer: "m1".to_string(),
                    ..Default::default()
                }],
                ..Default::default()
            }],
            columns: vec![ColumnIndex {
                label: "c_left".to_string(),
                net: "in_a".to_string(),
                layer: "m2".to_string(),
                ..Default::default()
            }],
            ..Default::default()
        }],
        provenance: vec![Origin {
            name: "c_left".to_string(),
            ..Default::default()
        }],
        passed: vec![PassedPin {
            port: "in_a".to_string(),
            contacts: vec!["cells.X1.a".to_string()],
            ..Default::default()
        }],
        ..Default::default()
    };
    let said_ctx = draw_lowering::Said {
        block: "//pkg:parent_block",
        name: "test.stk",
        path: std::ffi::OsStr::new("test.stk"),
        script: false,
    };
    assert!(
        draw_lowering::applied::said(&mut drawing, &inputs, &expanded, &said_ctx).is_ok(),
        "applied::said"
    );

    let (checked, failure) = draw_finishing::checked(&mut drawing, &mut inputs);
    assert!(failure.is_none(), "{failure:?}");
    assert!(checked.refusal.is_none(), "{:?}", checked.refusal);
    let (_tree, bindings) = extract_written_cells_and_bindings(&checked);

    // Distinct child variants (X1 vs X2) AND repeated placements (X1 and X3 both bound to stage_a).
    assert_eq!(bindings.instances.len(), 3);
    let by_inst: std::collections::HashMap<&str, _> = bindings
        .instances
        .iter()
        .map(|i| (i.instance.as_str(), i))
        .collect();
    assert_eq!(by_inst["X1"].child_field, "stage_a");
    assert_eq!(by_inst["X1"].child_target_label, "@@//pkg:stage_a");
    assert_eq!(by_inst["X1"].child_interface_digest, digest_a);
    assert_eq!(by_inst["X1"].x, 0);

    assert_eq!(by_inst["X2"].child_field, "stage_b");
    assert_eq!(by_inst["X2"].child_target_label, "@@//pkg:stage_b");
    assert_eq!(by_inst["X2"].child_interface_digest, digest_b);
    assert_eq!(by_inst["X2"].x, 1000);

    assert_eq!(by_inst["X3"].child_field, "stage_a");
    assert_eq!(by_inst["X3"].child_target_label, "@@//pkg:stage_a");
    assert_eq!(by_inst["X3"].child_interface_digest, digest_a);
    assert_eq!(by_inst["X3"].x, 2000);

    // ForwardedCopy preserves scope, instance, child_port, named child_site_key, and exact pin_index.
    assert_eq!(bindings.forwarded_copies.len(), 1);
    let fwd = &bindings.forwarded_copies[0];
    assert_eq!(fwd.scope, "X1");
    assert_eq!(fwd.instance, "X1");
    assert_eq!(fwd.child_port, "a");
    assert_eq!(fwd.child_site_key, "west");
    assert_eq!(fwd.parent_port, "in_a");
    assert_eq!(fwd.pin_index, 0);

    // SiteBacking preserves the unambiguous forwarded site key `"west"`.
    assert_eq!(bindings.site_backings.len(), 1);
    assert_eq!(bindings.site_backings[0].port, "in_a");
    assert_eq!(bindings.site_backings[0].site_key, "west");

    // SourceHandles recorded horizontal wire with along_handle and vertical column.
    assert!(bindings.source_handles.iter().any(|h| {
        h.handle == "w_in"
            && h.kind == "wire"
            && h.along_handle == "t_top"
            && h.orientation == EnumValue::from(Axis::AXIS_HORIZONTAL)
    }));
    assert!(bindings.source_handles.iter().any(|h| {
        h.handle == "c_left"
            && h.kind == "column"
            && h.orientation == EnumValue::from(Axis::AXIS_VERTICAL)
    }));
}

#[test]
fn forwarded_pin_covering_multiple_named_sites_is_order_independent_and_splits_site_backings() {
    let (tech, pdk_digest) = load_tech("SKY130A");
    let full_pin = Rect::new(0, 0, 400, 1000);
    let south_rect = Rect::new(0, 0, 400, 300);
    let north_rect = Rect::new(0, 700, 400, 1000);

    let run_with_order = |sites: Vec<(&str, Rect)>| -> DrawingBindings {
        let lib = Library {
            top: "two_site_child".to_string(),
            pdk: "sky130A".to_string(),
            cells: vec![Cell {
                name: "two_site_child".to_string(),
                body: Some(cell::Body::Geometry(Box::new(Geometry {
                    shapes: vec![make_shape("m1", "vss", 0, 0, 400, 1000, "")],
                    pins: vec![make_pin("m1", "vss", 0, 0, 400, 1000, "")],
                    ..Default::default()
                }))),
                ..Default::default()
            }],
            ..Default::default()
        };
        let bytes = lib.encode_to_vec();
        let tree = Tree::read(bytes.clone()).expect("child tree");
        let cell_fp = physical_interface::tree_fingerprints(&tree).unwrap()[0].clone();
        let site_keys: Vec<String> = sites.iter().map(|(k, _)| (*k).to_string()).collect();
        let requirements = if site_keys.len() > 1 {
            vec![Requirement {
                port: "vss".to_string(),
                origin: MessageField::some(RequirementOrigin {
                    source: Some(requirement_origin::Source::Own(Box::default())),
                    ..Default::default()
                }),
                kind: Some(requirement::Kind::Connect(Box::new(ConnectRequirement {
                    form: EnumValue::from(ConnectForm::CONNECT_FORM_ANY_OF),
                    site_keys,
                    ..Default::default()
                }))),
                ..Default::default()
            }]
        } else {
            Vec::new()
        };
        let iface = PhysicalInterface {
            format_version: FORMAT_VERSION,
            semantics_version: SEMANTICS_VERSION,
            identity: MessageField::some(InterfaceIdentity {
                target_label: "@@//pkg:two_site_child".to_string(),
                pdk: "sky130A".to_string(),
                pdk_rules_digest: pdk_digest.clone(),
                top_cell: "two_site_child".to_string(),
                cell_fingerprint: cell_fp,
                ..Default::default()
            }),
            outline: MessageField::some(physical_interface::proto_rect(full_pin)),
            ports: vec![InterfacePort {
                name: "vss".to_string(),
                single_unnamed_site: false,
                sites: sites
                    .into_iter()
                    .map(|(key, rect)| Site {
                        key: key.to_string(),
                        layer: "m1".to_string(),
                        region: MessageField::some(Region::from_rects([rect]).unwrap().to_proto()),
                        ..Default::default()
                    })
                    .collect(),
                ..Default::default()
            }],
            requirements,
            ..Default::default()
        };
        let expected = expected_identity_of(&iface).expect("expected identity");
        let child = Child::with_binding(
            lib,
            bytes,
            "@@//pkg:two_site_child's layout".to_string(),
            ChildBinding {
                field: "sub".to_string(),
                target_label: "@@//pkg:two_site_child".to_string(),
                interface: Some(iface),
                expected: Some(expected),
            },
        );
        let parent_mod = Module {
            name: "top_two_site".to_string(),
            ports: vec![Port {
                name: "vss".to_string(),
                ..Default::default()
            }],
            body: Some(module::Body::Netlist(Box::new(Netlist {
                nets: vec!["vss".to_string()],
                instances: vec![Instance {
                    name: "X1".to_string(),
                    module: "two_site_child".to_string(),
                    connections: vec![Connection {
                        port: "vss".to_string(),
                        net: "vss".to_string(),
                        ..Default::default()
                    }],
                    ..Default::default()
                }],
                ..Default::default()
            }))),
            ..Default::default()
        };
        let child_mod = Module {
            name: "two_site_child".to_string(),
            ports: vec![Port {
                name: "vss".to_string(),
                ..Default::default()
            }],
            ..Default::default()
        };
        let package = Package {
            top: "top_two_site".to_string(),
            modules: vec![parent_mod, child_mod],
            ..Default::default()
        };
        let sb = SchematicBindings {
            module: "top_two_site".to_string(),
            instances: vec![InstanceBinding {
                name: "X1".to_string(),
                child_field: "sub".to_string(),
                ..Default::default()
            }],
            ..Default::default()
        };
        let mut children = Children::new([child]);
        children.set_pdk_rules_digest(pdk_digest.clone());
        let mut inputs = make_inputs(tech.clone(), package, Some(sb), children, vec![], None);

        let placed_rows = Placed {
            rows: MessageField::some(Rows {
                rows: vec![Row {
                    name: "cells".to_string(),
                    contacts: vec![Contact {
                        name: "cells.X1.vss".to_string(),
                        shape: MessageField::some(make_shape("m1", "vss", 0, 0, 400, 1000, "")),
                        kind: EnumValue::from(contact::Kind::TERMINAL),
                        device: "X1".to_string(),
                        terminal: "vss".to_string(),
                        ..Default::default()
                    }],
                    ..Default::default()
                }],
                pins: vec![RowPin {
                    name: "cells.X1.vss".to_string(),
                    shape: MessageField::some(make_shape("m1", "vss", 0, 0, 400, 1000, "")),
                    ..Default::default()
                }],
                ..Default::default()
            }),
            placed_rows: vec![PlacedRow {
                placements: vec![Placement {
                    name: "X1".to_string(),
                    cell: "two_site_child".to_string(),
                    x: 0,
                    y: 0,
                    ..Default::default()
                }],
                ..Default::default()
            }],
            ..Default::default()
        };
        let mut drawing = Drawing {
            cell: Geometry {
                // Separate side wires overlapping ONLY south vs ONLY north verify per-site
                // shape and contribution attribution stays strictly scoped.
                shapes: vec![
                    make_shape("m1", "vss", -300, 0, 100, 300, ""),
                    make_shape("m1", "vss", 300, 700, 700, 1000, ""),
                ],
                placements: vec![Placement {
                    name: "X1".to_string(),
                    cell: "two_site_child".to_string(),
                    x: 0,
                    y: 0,
                    ..Default::default()
                }],
                ..Default::default()
            },
            ..Default::default()
        };
        drawing.rows.native = Some(draw_state::Native {
            rows: draw_rows::Object::Rows(Box::default()),
            placed: Some(placed_rows.encode_to_vec().into()),
        });
        let expanded = Expanded {
            passed: vec![PassedPin {
                port: "vss".to_string(),
                contacts: vec!["cells.X1.vss".to_string()],
                ..Default::default()
            }],
            ..Default::default()
        };
        let said_ctx = draw_lowering::Said {
            block: "//pkg:top_two_site",
            name: "test.stk",
            path: std::ffi::OsStr::new("test.stk"),
            script: false,
        };
        assert!(
            draw_lowering::applied::said(&mut drawing, &inputs, &expanded, &said_ctx).is_ok(),
            "applied::said"
        );
        let (checked, failure) = draw_finishing::checked(&mut drawing, &mut inputs);
        assert!(failure.is_none(), "{failure:?}");
        assert!(checked.refusal.is_none(), "{:?}", checked.refusal);
        let (_tree, bindings) = extract_written_cells_and_bindings(&checked);
        bindings
    };

    let bindings_sn = run_with_order(vec![("south", south_rect), ("north", north_rect)]);
    let bindings_ns = run_with_order(vec![("north", north_rect), ("south", south_rect)]);

    // Both declaration orders produce the exact same forwarded copies and site backings.
    assert_eq!(bindings_sn.forwarded_copies, bindings_ns.forwarded_copies);
    assert_eq!(bindings_sn.site_backings, bindings_ns.site_backings);

    assert_eq!(bindings_sn.forwarded_copies.len(), 2);
    assert_eq!(bindings_sn.forwarded_copies[0].child_site_key, "north");
    assert_eq!(
        cell_tree::rect(bindings_sn.forwarded_copies[0].rect.as_option()),
        north_rect
    );
    assert_eq!(bindings_sn.forwarded_copies[0].pin_index, 0);
    assert_eq!(bindings_sn.forwarded_copies[1].child_site_key, "south");
    assert_eq!(
        cell_tree::rect(bindings_sn.forwarded_copies[1].rect.as_option()),
        south_rect
    );
    assert_eq!(bindings_sn.forwarded_copies[1].pin_index, 0);

    assert_eq!(bindings_sn.site_backings.len(), 2);
    let north_sb = &bindings_sn.site_backings[0];
    let south_sb = &bindings_sn.site_backings[1];
    assert_eq!(
        (north_sb.port.as_str(), north_sb.site_key.as_str()),
        ("vss", "north")
    );
    assert_eq!(
        (south_sb.port.as_str(), south_sb.site_key.as_str()),
        ("vss", "south")
    );
    assert_eq!(north_sb.pin_indices, vec![0]);
    assert_eq!(south_sb.pin_indices, vec![0]);
    // Side shape 0 touches only south; side shape 1 touches only north.
    assert!(south_sb.shape_indices.contains(&0));
    assert!(!south_sb.shape_indices.contains(&1));
    assert!(north_sb.shape_indices.contains(&1));
    assert!(!north_sb.shape_indices.contains(&0));
    assert_eq!(north_sb.representative_points[0].x_nm, 200);
    assert_eq!(north_sb.representative_points[0].y_nm, 850);
    assert_eq!(south_sb.representative_points[0].x_nm, 200);
    assert_eq!(south_sb.representative_points[0].y_nm, 150);

    // Partial single-site coverage clips ForwardedCopy.rect strictly to the covered site.
    let partial = run_with_order(vec![("south", south_rect)]);
    assert_eq!(partial.forwarded_copies.len(), 1);
    assert_eq!(partial.forwarded_copies[0].child_site_key, "south");
    assert_eq!(
        cell_tree::rect(partial.forwarded_copies[0].rect.as_option()),
        south_rect
    );
}

#[test]
fn flattened_subcell_transforms_odd_height_extraction_point_without_midpoint_recomputation() {
    let (tech, _) = load_tech("SKY130A");
    let module = Module {
        name: "top_odd".to_string(),
        ports: vec![Port {
            name: "outn".to_string(),
            ..Default::default()
        }],
        body: Some(module::Body::Netlist(Box::new(Netlist {
            nets: vec!["outn".to_string()],
            ..Default::default()
        }))),
        ..Default::default()
    };
    let package = Package {
        top: "top_odd".to_string(),
        modules: vec![module],
        ..Default::default()
    };

    // Subcell with odd-height pin (-2540, -160)-(-2260, 1335): height = 1495,
    // so local midpoint is (-2400, 587).
    let sub_part = Part {
        name: "pair".to_string(),
        ports: vec!["outn".to_string()],
        ..Default::default()
    };
    let mut sub_inputs = make_inputs(
        tech.clone(),
        package.clone(),
        None,
        Children::new([]),
        vec![],
        Some(sub_part.clone()),
    );
    let mut sub_drawing = Drawing {
        cell: Geometry {
            subcell: true,
            shapes: vec![make_shape("m3", "outn", -2540, -160, -2260, 1335, "")],
            pins: vec![make_pin("m3", "outn", -2540, -160, -2260, 1335, "")],
            ..Default::default()
        },
        ..Default::default()
    };
    let (sub_checked, sub_fail) = draw_finishing::checked(&mut sub_drawing, &mut sub_inputs);
    assert!(sub_fail.is_none(), "{sub_fail:?}");
    assert!(sub_checked.refusal.is_none(), "{:?}", sub_checked.refusal);
    let (_sub_tree, sub_bindings) = extract_written_cells_and_bindings(&sub_checked);
    assert_eq!(
        sub_bindings.site_backings[0].representative_points[0].x_nm,
        -2400
    );
    assert_eq!(
        sub_bindings.site_backings[0].representative_points[0].y_nm,
        587
    );
    let sub_lib: Library = build_decode::decode(
        &sub_checked
            .written
            .as_ref()
            .unwrap()
            .files
            .iter()
            .find(|(f, _)| *f == "--cells")
            .unwrap()
            .1,
    )
    .unwrap();

    // Parent flattens `pair` rotated 180 deg + translated (0, 3645) without `pass_pin`:
    // transformed rect is (2260, 2310)-(2540, 3805); recomputed midpoint is (2400, 3057),
    // while transformed extraction point is (2400, 3058).
    let tf = Transform::checked(0, 3645, 180, false).unwrap();
    let moved_rect = tf.rect(&Rect::new(-2540, -160, -2260, 1335));
    assert_eq!(moved_rect, Rect::new(2260, 2310, 2540, 3805));

    let mut top_inputs = make_inputs(
        tech,
        package,
        None,
        Children::new([]),
        vec![Subcell {
            part: MessageField::some(sub_part),
            cells: MessageField::some(sub_lib),
            ..Default::default()
        }],
        None,
    );
    let mut top_drawing = Drawing {
        cell: Geometry {
            shapes: vec![make_shape(
                "m3",
                "outn",
                moved_rect.x0,
                moved_rect.y0,
                moved_rect.x1,
                moved_rect.y1,
                "pair",
            )],
            placements: vec![Placement {
                name: "pair".to_string(),
                cell: "pair".to_string(),
                x: tf.x,
                y: tf.y,
                rotation: tf.rotation,
                mirror: tf.mirror,
                ..Default::default()
            }],
            pins: vec![make_pin(
                "m3",
                "outn",
                moved_rect.x0,
                moved_rect.y0,
                moved_rect.x1,
                moved_rect.y1,
                "pair",
            )],
            ..Default::default()
        },
        ..Default::default()
    };
    top_drawing.provenance.record_forwarded_copy(
        0,
        0,
        "pair",
        "pair",
        "outn",
        "outn",
        "m3",
        &moved_rect,
        &[draw_rows::provenance::ForwardedSite {
            child_site_key: String::new(),
            rect: moved_rect,
            region: Region::from_rects([moved_rect]).ok(),
            representative_points: Vec::new(),
            child_pin_index: Some(0),
        }],
    );
    let (top_checked, top_fail) = draw_finishing::checked(&mut top_drawing, &mut top_inputs);
    assert!(top_fail.is_none(), "{top_fail:?}");
    assert!(top_checked.refusal.is_none(), "{:?}", top_checked.refusal);
    let (top_tree, top_local_bindings) = extract_written_raw_cells_and_bindings(&top_checked);
    let top_bindings = merge_drawing_bindings(
        &top_local_bindings,
        top_tree.geometry(0),
        &|depth, subcell_name| match (depth, subcell_name) {
            (0, "pair") => Ok(sub_bindings.clone()),
            other => Err(format!("unexpected lookup {other:?}")),
        },
    )
    .expect("merge odd-height subcell bindings");
    validate_drawing_bindings(&top_bindings, &top_tree)
        .expect("merged odd-height DrawingBindings must pass validate_drawing_bindings");
    assert_eq!(top_bindings.site_backings.len(), 1);
    let ep = &top_bindings.site_backings[0].representative_points[0];
    assert_eq!(ep.layer, "m3");
    assert_eq!((ep.x_nm, ep.y_nm), (2400, 3058));
}

#[test]
fn l_shaped_site_forwarding_preserves_exact_region_and_excludes_notch_shapes_and_points() {
    let (tech, pdk_digest) = load_tech("GF180MCUD");
    let full_pin = Rect::new(3915, 40, 4195, 3645);
    let l_region = Region::from_rects([
        Rect::new(3915, 40, 4000, 3645),
        Rect::new(4000, 40, 4195, 500),
    ])
    .unwrap();
    let child_lib = Library {
        top: "l_child".to_string(),
        pdk: "gf180mcuD".to_string(),
        cells: vec![Cell {
            name: "l_child".to_string(),
            body: Some(cell::Body::Geometry(Box::new(Geometry {
                shapes: vec![make_shape("m3", "vss", 3915, 40, 4195, 3645, "")],
                pins: vec![make_pin("m3", "vss", 3915, 40, 4195, 3645, "")],
                ..Default::default()
            }))),
            ..Default::default()
        }],
        ..Default::default()
    };
    let child_bytes = child_lib.encode_to_vec();
    let child_tree = Tree::read(child_bytes.clone()).unwrap();
    let cell_fp = physical_interface::top_cell_fingerprint(&child_tree).unwrap();
    let iface = PhysicalInterface {
        format_version: FORMAT_VERSION,
        semantics_version: SEMANTICS_VERSION,
        identity: MessageField::some(InterfaceIdentity {
            target_label: "@@//pkg:l_child".to_string(),
            pdk: "gf180mcuD".to_string(),
            pdk_rules_digest: pdk_digest.clone(),
            top_cell: "l_child".to_string(),
            cell_fingerprint: cell_fp,
            ..Default::default()
        }),
        outline: MessageField::some(physical_interface::proto_rect(full_pin)),
        ports: vec![InterfacePort {
            name: "vss".to_string(),
            single_unnamed_site: true,
            sites: vec![Site {
                key: String::new(),
                layer: "m3".to_string(),
                region: MessageField::some(l_region.to_proto()),
                ..Default::default()
            }],
            ..Default::default()
        }],
        ..Default::default()
    };
    let expected = expected_identity_of(&iface).unwrap();
    let child = Child::with_binding(
        child_lib,
        child_bytes,
        "@@//pkg:l_child's layout".to_string(),
        ChildBinding {
            field: "sub".to_string(),
            target_label: "@@//pkg:l_child".to_string(),
            interface: Some(iface),
            expected: Some(expected),
        },
    );
    let parent_mod = Module {
        name: "top_l".to_string(),
        ports: vec![Port {
            name: "vss".to_string(),
            ..Default::default()
        }],
        body: Some(module::Body::Netlist(Box::new(Netlist {
            nets: vec!["vss".to_string()],
            instances: vec![Instance {
                name: "X1".to_string(),
                module: "l_child".to_string(),
                connections: vec![Connection {
                    port: "vss".to_string(),
                    net: "vss".to_string(),
                    ..Default::default()
                }],
                ..Default::default()
            }],
            ..Default::default()
        }))),
        ..Default::default()
    };
    let child_mod = Module {
        name: "l_child".to_string(),
        ports: vec![Port {
            name: "vss".to_string(),
            ..Default::default()
        }],
        ..Default::default()
    };
    let package = Package {
        top: "top_l".to_string(),
        modules: vec![parent_mod, child_mod],
        ..Default::default()
    };
    let sb = SchematicBindings {
        module: "top_l".to_string(),
        instances: vec![InstanceBinding {
            name: "X1".to_string(),
            child_field: "sub".to_string(),
            ..Default::default()
        }],
        ..Default::default()
    };
    let mut children = Children::new([child]);
    children.set_pdk_rules_digest(pdk_digest);
    let mut inputs = make_inputs(tech, package, Some(sb), children, vec![], None);

    let placed_rows = Placed {
        rows: MessageField::some(Rows {
            rows: vec![Row {
                name: "cells".to_string(),
                contacts: vec![Contact {
                    name: "cells.X1.vss".to_string(),
                    shape: MessageField::some(make_shape("m3", "vss", 3915, 40, 4195, 3645, "")),
                    kind: EnumValue::from(contact::Kind::TERMINAL),
                    device: "X1".to_string(),
                    terminal: "vss".to_string(),
                    ..Default::default()
                }],
                ..Default::default()
            }],
            pins: vec![RowPin {
                name: "cells.X1.vss".to_string(),
                shape: MessageField::some(make_shape("m3", "vss", 3915, 40, 4195, 3645, "")),
                ..Default::default()
            }],
            ..Default::default()
        }),
        placed_rows: vec![PlacedRow {
            placements: vec![Placement {
                name: "X1".to_string(),
                cell: "l_child".to_string(),
                ..Default::default()
            }],
            ..Default::default()
        }],
        ..Default::default()
    };
    let mut drawing = Drawing {
        cell: Geometry {
            shapes: vec![
                // Shape 0 sits strictly inside the empty notch (4000, 500)-(4195, 3645):
                // must NOT be attributed to the L-shaped site backing!
                make_shape("m3", "vss", 4020, 1000, 4180, 2000, ""),
                // Shape 1 overlaps the vertical leg (3915, 40)-(4000, 3645): MUST be attributed.
                make_shape("m3", "vss", 3800, 1000, 3960, 2000, ""),
            ],
            placements: vec![Placement {
                name: "X1".to_string(),
                cell: "l_child".to_string(),
                ..Default::default()
            }],
            ..Default::default()
        },
        ..Default::default()
    };
    drawing.rows.native = Some(draw_state::Native {
        rows: draw_rows::Object::Rows(Box::default()),
        placed: Some(placed_rows.encode_to_vec().into()),
    });
    let expanded = Expanded {
        passed: vec![PassedPin {
            port: "vss".to_string(),
            contacts: vec!["cells.X1.vss".to_string()],
            ..Default::default()
        }],
        ..Default::default()
    };
    let said_ctx = draw_lowering::Said {
        block: "//pkg:top_l",
        name: "test.stk",
        path: std::ffi::OsStr::new("test.stk"),
        script: false,
    };
    assert!(draw_lowering::applied::said(&mut drawing, &inputs, &expanded, &said_ctx).is_ok());
    let (checked, failure) = draw_finishing::checked(&mut drawing, &mut inputs);
    assert!(failure.is_none(), "{failure:?}");
    assert!(checked.refusal.is_none(), "{:?}", checked.refusal);
    let (tree, bindings) = extract_written_cells_and_bindings(&checked);

    assert_eq!(bindings.forwarded_copies.len(), 1);
    let fwd_reg =
        Region::from_proto_strict(bindings.forwarded_copies[0].region.as_option().unwrap())
            .unwrap();
    assert_eq!(fwd_reg, l_region);
    assert_eq!(fwd_reg.slabs().len(), 2);

    assert_eq!(bindings.site_backings.len(), 1);
    let sb_out = &bindings.site_backings[0];
    let sb_reg = Region::from_proto_strict(sb_out.region.as_option().unwrap()).unwrap();
    assert_eq!(sb_reg, l_region);
    assert!(
        !sb_out.shape_indices.contains(&0),
        "notch shape 0 must not be attributed"
    );
    assert!(
        sb_out.shape_indices.contains(&1),
        "leg shape 1 must be attributed"
    );
    let ep = &sb_out.representative_points[0];
    assert!(sb_reg.contains_point(ep.x_nm, ep.y_nm));
    assert_ne!((ep.x_nm, ep.y_nm), (4055, 1842));

    // Corrupting extraction point into the empty notch is rejected by validate_drawing_bindings.
    let mut bad = bindings;
    bad.site_backings[0].representative_points[0].x_nm = 4055;
    bad.site_backings[0].representative_points[0].y_nm = 1842;
    assert!(validate_drawing_bindings(&bad, &tree).is_err());
}

#[test]
fn authored_pin_1_site_key_never_collides_with_unnamed_second_pin_on_same_port() {
    let (tech, pdk_digest) = load_tech("GF180MCUD");
    let outn_rect = Rect::new(-2540, -360, -2260, 1335);
    let outp_rect = Rect::new(2260, -360, 2540, 1335);
    let child_lib = Library {
        top: "abut_child".to_string(),
        pdk: "gf180mcuD".to_string(),
        cells: vec![Cell {
            name: "abut_child".to_string(),
            body: Some(cell::Body::Geometry(Box::new(Geometry {
                shapes: vec![
                    make_shape("m3", "outn", -2540, -360, -2260, 1335, ""),
                    make_shape("m3", "outp", 2260, -360, 2540, 1335, ""),
                ],
                pins: vec![
                    make_pin("m3", "outn", -2540, -360, -2260, 1335, ""),
                    make_pin("m3", "outp", 2260, -360, 2540, 1335, ""),
                ],
                ..Default::default()
            }))),
            ..Default::default()
        }],
        ..Default::default()
    };
    let child_bytes = child_lib.encode_to_vec();
    let child_tree = Tree::read(child_bytes.clone()).unwrap();
    let cell_fp = physical_interface::top_cell_fingerprint(&child_tree).unwrap();
    let iface = PhysicalInterface {
        format_version: FORMAT_VERSION,
        semantics_version: SEMANTICS_VERSION,
        identity: MessageField::some(InterfaceIdentity {
            target_label: "@@//pkg:abut_child".to_string(),
            pdk: "gf180mcuD".to_string(),
            pdk_rules_digest: pdk_digest.clone(),
            top_cell: "abut_child".to_string(),
            cell_fingerprint: cell_fp,
            ..Default::default()
        }),
        outline: MessageField::some(physical_interface::proto_rect(Rect::new(
            -2540, -360, 2540, 1335,
        ))),
        ports: vec![
            InterfacePort {
                name: "outn".to_string(),
                single_unnamed_site: false,
                sites: vec![Site {
                    key: "pin_1".to_string(),
                    layer: "m3".to_string(),
                    region: MessageField::some(Region::from_rects([outn_rect]).unwrap().to_proto()),
                    ..Default::default()
                }],
                ..Default::default()
            },
            InterfacePort {
                name: "outp".to_string(),
                single_unnamed_site: true,
                sites: vec![Site {
                    key: String::new(),
                    layer: "m3".to_string(),
                    region: MessageField::some(Region::from_rects([outp_rect]).unwrap().to_proto()),
                    ..Default::default()
                }],
                ..Default::default()
            },
        ],
        ..Default::default()
    };
    let expected = expected_identity_of(&iface).unwrap();
    let child = Child::with_binding(
        child_lib,
        child_bytes,
        "@@//pkg:abut_child's layout".to_string(),
        ChildBinding {
            field: "sub".to_string(),
            target_label: "@@//pkg:abut_child".to_string(),
            interface: Some(iface),
            expected: Some(expected),
        },
    );
    let parent_mod = Module {
        name: "top_collision".to_string(),
        ports: vec![Port {
            name: "q".to_string(),
            ..Default::default()
        }],
        body: Some(module::Body::Netlist(Box::new(Netlist {
            nets: vec!["q".to_string()],
            instances: vec![Instance {
                name: "X1".to_string(),
                module: "abut_child".to_string(),
                connections: vec![
                    Connection {
                        port: "outn".to_string(),
                        net: "q".to_string(),
                        ..Default::default()
                    },
                    Connection {
                        port: "outp".to_string(),
                        net: "q".to_string(),
                        ..Default::default()
                    },
                ],
                ..Default::default()
            }],
            ..Default::default()
        }))),
        ..Default::default()
    };
    let child_mod = Module {
        name: "abut_child".to_string(),
        ports: vec![
            Port {
                name: "outn".to_string(),
                ..Default::default()
            },
            Port {
                name: "outp".to_string(),
                ..Default::default()
            },
        ],
        ..Default::default()
    };
    let package = Package {
        top: "top_collision".to_string(),
        modules: vec![parent_mod, child_mod],
        ..Default::default()
    };
    let sb = SchematicBindings {
        module: "top_collision".to_string(),
        instances: vec![InstanceBinding {
            name: "X1".to_string(),
            child_field: "sub".to_string(),
            ..Default::default()
        }],
        ..Default::default()
    };
    let mut children = Children::new([child]);
    children.set_pdk_rules_digest(pdk_digest);
    let mut inputs = make_inputs(tech, package, Some(sb), children, vec![], None);

    let placed_rows = Placed {
        rows: MessageField::some(Rows {
            rows: vec![Row {
                name: "cells".to_string(),
                contacts: vec![
                    Contact {
                        name: "cells.X1.outn".to_string(),
                        shape: MessageField::some(make_shape(
                            "m3", "q", -2540, -360, -2260, 1335, "",
                        )),
                        kind: EnumValue::from(contact::Kind::TERMINAL),
                        device: "X1".to_string(),
                        terminal: "outn".to_string(),
                        ..Default::default()
                    },
                    Contact {
                        name: "cells.X1.outp".to_string(),
                        shape: MessageField::some(make_shape(
                            "m3", "q", 2260, -360, 2540, 1335, "",
                        )),
                        kind: EnumValue::from(contact::Kind::TERMINAL),
                        device: "X1".to_string(),
                        terminal: "outp".to_string(),
                        ..Default::default()
                    },
                ],
                ..Default::default()
            }],
            pins: vec![
                RowPin {
                    name: "cells.X1.outn".to_string(),
                    shape: MessageField::some(make_shape("m3", "q", -2540, -360, -2260, 1335, "")),
                    ..Default::default()
                },
                RowPin {
                    name: "cells.X1.outp".to_string(),
                    shape: MessageField::some(make_shape("m3", "q", 2260, -360, 2540, 1335, "")),
                    ..Default::default()
                },
            ],
            ..Default::default()
        }),
        placed_rows: vec![PlacedRow {
            placements: vec![Placement {
                name: "X1".to_string(),
                cell: "abut_child".to_string(),
                ..Default::default()
            }],
            ..Default::default()
        }],
        ..Default::default()
    };
    let mut drawing = Drawing {
        cell: Geometry {
            shapes: vec![
                // Bridge the two forwarded m3 pins on m4 so net `q` is
                // electrically connected in finish while keeping both m3 pins
                // distinct.
                make_shape("via3", "q", -2530, 200, -2270, 460, ""),
                make_shape("via3", "q", 2270, 200, 2530, 460, ""),
                make_shape("m4", "q", -2540, 150, 2540, 510, ""),
            ],
            placements: vec![Placement {
                name: "X1".to_string(),
                cell: "abut_child".to_string(),
                ..Default::default()
            }],
            ..Default::default()
        },
        ..Default::default()
    };
    drawing.rows.native = Some(draw_state::Native {
        rows: draw_rows::Object::Rows(Box::default()),
        placed: Some(placed_rows.encode_to_vec().into()),
    });
    let expanded = Expanded {
        passed: vec![PassedPin {
            port: "q".to_string(),
            contacts: vec!["cells.X1.outn".to_string(), "cells.X1.outp".to_string()],
            ..Default::default()
        }],
        ..Default::default()
    };
    let said_ctx = draw_lowering::Said {
        block: "//pkg:top_collision",
        name: "test.stk",
        path: std::ffi::OsStr::new("test.stk"),
        script: false,
    };
    assert!(draw_lowering::applied::said(&mut drawing, &inputs, &expanded, &said_ctx).is_ok());
    let (checked, failure) = draw_finishing::checked(&mut drawing, &mut inputs);
    assert!(failure.is_none(), "{failure:?}");
    assert!(checked.refusal.is_none(), "{:?}", checked.refusal);
    let (_tree, bindings) = extract_written_cells_and_bindings(&checked);

    assert_eq!(bindings.site_backings.len(), 2);
    assert_eq!(bindings.site_backings[0].site_key, "pin_1");
    assert_eq!(bindings.site_backings[0].pin_indices, vec![0]);
    assert_eq!(bindings.site_backings[1].site_key, "pin_1_0");
    assert_eq!(bindings.site_backings[1].pin_indices, vec![1]);
}

#[test]
fn native_via_pad_classification_distinguishes_enclosure_pads_from_wires() {
    let (tech, _) = load_tech("GF180MCUD");
    let module = Module {
        name: "native_pad_cell".to_string(),
        ports: vec![Port {
            name: "b".to_string(),
            ..Default::default()
        }],
        body: Some(module::Body::Netlist(Box::new(Netlist {
            nets: vec!["b".to_string()],
            ..Default::default()
        }))),
        ..Default::default()
    };
    let package = Package {
        top: "native_pad_cell".to_string(),
        modules: vec![module],
        ..Default::default()
    };
    let mut inputs = make_inputs(tech, package, None, Children::new([]), vec![], None);
    let mut drawing = Drawing {
        cell: Geometry {
            shapes: vec![
                // 0-2: native via4 cuts on net b (260x260)
                make_shape("via4", "b", 2900, 940, 3160, 1200, ""),
                make_shape("via4", "b", 2900, 1460, 3160, 1720, ""),
                make_shape("via4", "b", 2900, 1980, 3160, 2240, ""),
                // 3: tight m5 enclosure pad (440 nm min width, 60 nm end enclosure) -> VIA_PAD
                make_shape("m5", "b", 2810, 880, 3250, 2300, ""),
                // 4: long m4 routing wire extending far past the cuts -> WIRE (not VIA_PAD)
                make_shape("m4", "b", 0, 880, 3560, 2300, ""),
            ],
            pins: vec![make_pin("m5", "b", 2810, 880, 3250, 2300, "")],
            ..Default::default()
        },
        ..Default::default()
    };

    let (checked, failure) = draw_finishing::checked(&mut drawing, &mut inputs);
    assert!(failure.is_none(), "{failure:?}");
    assert!(checked.refusal.is_none(), "{:?}", checked.refusal);
    let (_tree, bindings) = extract_written_cells_and_bindings(&checked);

    let contrib = |idx: u32| {
        bindings
            .run_contributions
            .iter()
            .find(|c| c.shape_index == idx)
            .expect("contribution")
    };
    let owner = |idx: u32| {
        bindings
            .layer_ownership
            .iter()
            .find(|o| o.shape_index == idx)
            .expect("ownership")
    };
    assert_eq!(
        contrib(0).kind,
        EnumValue::from(ContributionKind::CONTRIBUTION_VIA_CUT)
    );
    assert_eq!(
        contrib(1).kind,
        EnumValue::from(ContributionKind::CONTRIBUTION_VIA_CUT)
    );
    assert_eq!(
        contrib(2).kind,
        EnumValue::from(ContributionKind::CONTRIBUTION_VIA_CUT)
    );
    assert_eq!(
        contrib(3).kind,
        EnumValue::from(ContributionKind::CONTRIBUTION_VIA_PAD)
    );
    assert!(owner(3).is_via_pad);
    assert!(!owner(3).is_via_cut);
    assert!(!owner(3).via_name.is_empty());
    assert_eq!(owner(3).via_name, owner(0).via_name);

    assert_eq!(
        contrib(4).kind,
        EnumValue::from(ContributionKind::CONTRIBUTION_WIRE)
    );
    assert!(!owner(4).is_via_pad);
    assert!(owner(4).via_name.is_empty());
}

#[test]
fn column_source_handles_resolve_explicit_and_origin_spans() {
    use graph_rust_proto::ledare::routing::{Boundary, Graph, Node, Segment, Via, node};

    let dir = std::env::temp_dir().join(format!("ledare_col_span_test_{}", std::process::id()));
    std::fs::create_dir_all(&dir).expect("mkdir");
    let src_path = dir.join("sample.stk");
    let text = concat!(
        "layout(\n",                         // line 1
        "    columns = [\n",                 // line 2
        "        a_col := column(\"a\"),\n", // line 3, col 9
        "        b_col := column(\"b\"),\n", // line 4, col 9
        "    ],\n",                          // line 5
        "    track = wire(\"b\", b_col),\n", // line 6
        ")\n",                               // line 7
    );
    std::fs::write(&src_path, text).expect("write");
    let a_start = text.find("a_col := column(\"a\")").unwrap() as u32;
    let a_end = a_start + "a_col := column(\"a\")".len() as u32;
    let b_start = text.find("b_col := column(\"b\")").unwrap() as u32;
    let b_end = b_start + "b_col := column(\"b\")".len() as u32;
    let join_start = text.rfind("b_col").unwrap() as u32;
    let join_end = join_start + "b_col".len() as u32;

    let expanded = Expanded {
        graph: MessageField::some(Graph {
            nodes: vec![
                Node {
                    kind: Some(node::Kind::Via(Box::new(Via {
                        name: "b_col@t".to_string(),
                        ..Default::default()
                    }))),
                    ..Default::default()
                },
                Node {
                    kind: Some(node::Kind::Boundary(Box::new(Boundary {
                        name: "b_col.bottom".to_string(),
                        ..Default::default()
                    }))),
                    ..Default::default()
                },
            ],
            segments: vec![Segment {
                name: "b_col/bottom-t".to_string(),
                ..Default::default()
            }],
            ..Default::default()
        }),
        frames: vec![FrameIndex {
            name: "main".to_string(),
            columns: vec![
                // Explicit ColumnIndex start/end
                ColumnIndex {
                    label: "a_col".to_string(),
                    net: "a".to_string(),
                    layer: "m3".to_string(),
                    start: a_start,
                    end: a_end,
                    ..Default::default()
                },
                // Zero start/end: must prefer boundary/segment origin (line 4)
                // over the track join via origin (line 6).
                ColumnIndex {
                    label: "b_col".to_string(),
                    net: "b".to_string(),
                    layer: "m3".to_string(),
                    nodes: vec!["b_col@t".to_string(), "b_col.bottom".to_string()],
                    ..Default::default()
                },
            ],
            ..Default::default()
        }],
        provenance: vec![
            Origin {
                name: "b_col@t".to_string(),
                start: join_start,
                end: join_end,
                ..Default::default()
            },
            Origin {
                name: "b_col.bottom".to_string(),
                start: b_start,
                end: b_end,
                ..Default::default()
            },
            Origin {
                name: "b_col/bottom-t".to_string(),
                start: b_start,
                end: b_end,
                ..Default::default()
            },
        ],
        ..Default::default()
    };

    let mut prov = draw_rows::provenance::DrawingProvenance::default();
    prov.record_source_handles_from_expanded(&expanded, &src_path);
    let _ = std::fs::remove_dir_all(&dir);

    let a_handle = prov
        .source_handles
        .iter()
        .find(|h| h.kind == "column" && h.handle == "a_col")
        .expect("a_col handle");
    let a_loc = a_handle.location.as_option().expect("a_col location");
    assert_eq!((a_loc.line, a_loc.column), (3, 9));

    let b_handle = prov
        .source_handles
        .iter()
        .find(|h| h.kind == "column" && h.handle == "b_col")
        .expect("b_col handle");
    let b_loc = b_handle.location.as_option().expect("b_col location");
    assert_eq!((b_loc.line, b_loc.column), (4, 9));
}

#[test]
fn overlapping_subcell_pins_preserve_originating_pin_identity_across_nested_merges() {
    use buffa::MessageField;
    use cell_rust_proto::ledare::Library;
    use physical_interface::Region;
    use physical_interface::drawing_bindings::merge_drawing_bindings;
    use physical_interface_rust_proto::ledare::{
        DrawingBindings, FlattenedSubcell, ForwardedCopy, SiteBacking, SitePoint,
    };

    // Inner subcell exports two adjoining `vss` pins on `m3` whose ends overlap
    // over y in [400, 480], indexed 4 and 5 (mirroring a column split at an m3
    // junction inside a nested procedural subcell).
    let pin4_rect = Rect::new(-4200, 0, -3910, 480);
    let pin5_rect = Rect::new(-4200, 400, -3910, 1000);
    let inner_bindings = DrawingBindings {
        format_version: 1,
        site_backings: vec![
            SiteBacking {
                port: "vss".to_string(),
                site_key: "pin_0".to_string(),
                pin_indices: vec![4],
                pin_shape_ordinals: vec![0],
                layer: "m3".to_string(),
                region: MessageField::some(Region::from_rects([pin4_rect]).unwrap().to_proto()),
                representative_points: vec![SitePoint {
                    layer: "m3".to_string(),
                    x_nm: -4055,
                    y_nm: 240,
                    ..Default::default()
                }],
                ..Default::default()
            },
            SiteBacking {
                port: "vss".to_string(),
                site_key: "pin_1".to_string(),
                pin_indices: vec![5],
                pin_shape_ordinals: vec![1],
                layer: "m3".to_string(),
                region: MessageField::some(Region::from_rects([pin5_rect]).unwrap().to_proto()),
                representative_points: vec![SitePoint {
                    layer: "m3".to_string(),
                    x_nm: -4055,
                    y_nm: 700,
                    ..Default::default()
                }],
                ..Default::default()
            },
        ],
        ..Default::default()
    };

    let make_placeholder = |instance: &str, pin_idx: u32, rect: Rect| ForwardedCopy {
        scope: String::new(),
        instance: instance.to_string(),
        child_port: "vss".to_string(),
        child_site_key: String::new(),
        parent_port: "vss".to_string(),
        parent_site_key: String::new(),
        layer: "m3".to_string(),
        rect: MessageField::some(cell_rust_proto::ledare::Rect {
            x0: rect.x0,
            y0: rect.y0,
            x1: rect.x1,
            y1: rect.y1,
            ..Default::default()
        }),
        region: MessageField::some(Region::from_rects([rect]).unwrap().to_proto()),
        pin_index: pin_idx,
        child_pin_index: Some(pin_idx),
        ..Default::default()
    };

    let outer_local = DrawingBindings {
        format_version: 1,
        flattened_subcells: vec![FlattenedSubcell {
            instance: "pair(side=left)".to_string(),
            subcell_name: "pair(side=left)".to_string(),
            ..Default::default()
        }],
        forwarded_copies: vec![
            make_placeholder("pair(side=left)", 4, pin4_rect),
            make_placeholder("pair(side=left)", 5, pin5_rect),
        ],
        ..Default::default()
    };

    let top_local = DrawingBindings {
        format_version: 1,
        identity: MessageField::some(physical_interface_rust_proto::ledare::InterfaceIdentity {
            pdk: "gf180mcuD".to_string(),
            top_cell: "top".to_string(),
            ..Default::default()
        }),
        flattened_subcells: vec![FlattenedSubcell {
            instance: "outer".to_string(),
            subcell_name: "outer".to_string(),
            ..Default::default()
        }],
        forwarded_copies: vec![
            make_placeholder("outer", 4, pin4_rect),
            make_placeholder("outer", 5, pin5_rect),
        ],
        ..Default::default()
    };

    let mut top_pins = vec![
        make_pin("m3", "a", 0, 0, 200, 200, ""),
        make_pin("m3", "b", 300, 0, 500, 200, ""),
        make_pin("m3", "c", 600, 0, 800, 200, ""),
        make_pin("m3", "d", 900, 0, 1100, 200, ""),
        make_pin(
            "m3",
            "vss",
            pin4_rect.x0,
            pin4_rect.y0,
            pin4_rect.x1,
            pin4_rect.y1,
            "",
        ),
        make_pin(
            "m3",
            "vss",
            pin5_rect.x0,
            pin5_rect.y0,
            pin5_rect.x1,
            pin5_rect.y1,
            "",
        ),
    ];
    let top_geom = Geometry {
        shapes: vec![
            make_shape(
                "m3",
                "vss",
                pin4_rect.x0,
                pin4_rect.y0,
                pin4_rect.x1,
                pin4_rect.y1,
                "",
            ),
            make_shape(
                "m3",
                "vss",
                pin5_rect.x0,
                pin5_rect.y0,
                pin5_rect.x1,
                pin5_rect.y1,
                "",
            ),
        ],
        pins: std::mem::take(&mut top_pins),
        ..Default::default()
    };
    let top_lib = Library {
        top: "top".to_string(),
        pdk: "gf180mcuD".to_string(),
        cells: vec![Cell {
            name: "top".to_string(),
            body: Some(cell::Body::Geometry(Box::new(top_geom))),
            ..Default::default()
        }],
        ..Default::default()
    };
    let top_bytes = top_lib.encode_to_vec();
    let top_tree = cell_tree::Tree::of(top_lib, top_bytes).expect("top tree");
    let merged = merge_drawing_bindings(&top_local, top_tree.geometry(0), &|level, name| match (
        level, name,
    ) {
        (0, "outer") => Ok(outer_local.clone()),
        (1, "pair(side=left)") => Ok(inner_bindings.clone()),
        _ => Err(format!("unexpected lookup level={level} name={name}")),
    })
    .expect("merge overlapping subcell pins");

    validate_drawing_bindings(&merged, &top_tree)
        .expect("merged overlapping subcell pins must validate");

    let vss_backings: Vec<_> = merged
        .site_backings
        .iter()
        .filter(|sb| sb.port == "vss")
        .collect();
    assert_eq!(
        vss_backings.len(),
        2,
        "overlapping subcell pins must not multiply SiteBackings: {vss_backings:?}"
    );
    let mut by_pin: std::collections::HashMap<u32, (i64, i64)> = std::collections::HashMap::new();
    for sb in &vss_backings {
        assert_eq!(sb.pin_indices.len(), 1);
        assert_eq!(sb.representative_points.len(), 1);
        let ep = &sb.representative_points[0];
        assert_ne!(
            (ep.x_nm, ep.y_nm),
            (-4055, 440),
            "must not synthesize overlap extraction point"
        );
        by_pin.insert(sb.pin_indices[0], (ep.x_nm, ep.y_nm));
    }
    assert_eq!(by_pin.get(&4), Some(&(-4055, 240)));
    assert_eq!(by_pin.get(&5), Some(&(-4055, 700)));
}

#[test]
fn native_stacked_via_pads_and_cuts_share_stack_specific_via_name() {
    let (tech, _) = load_tech("SKY130A");
    let module = Module {
        name: "native_stacked_via_cell".to_string(),
        ports: vec![Port {
            name: "outn".to_string(),
            ..Default::default()
        }],
        body: Some(module::Body::Netlist(Box::new(Netlist {
            nets: vec!["outn".to_string()],
            ..Default::default()
        }))),
        ..Default::default()
    };
    let package = Package {
        top: "native_stacked_via_cell".to_string(),
        modules: vec![module],
        ..Default::default()
    };
    let mut inputs = make_inputs(tech, package, None, Children::new([]), vec![], None);
    // Two separate stacked native vias (contact + li pad + mcon) on the same
    // `(net, scope)` inside a row.
    let mut drawing = Drawing {
        cell: Geometry {
            shapes: vec![
                // Stack 0: contact cut (0), li pad (1), mcon cut (2)
                make_shape("contact", "outn", 100, 100, 270, 270, "pair"),
                make_shape("li", "outn", 20, 20, 350, 350, "pair"),
                make_shape("mcon", "outn", 100, 100, 270, 270, "pair"),
                // Stack 1: spatially separated contact cut (3), li pad (4), mcon cut (5)
                make_shape("contact", "outn", 1100, 100, 1270, 270, "pair"),
                make_shape("li", "outn", 1020, 20, 1350, 350, "pair"),
                make_shape("mcon", "outn", 1100, 100, 1270, 270, "pair"),
                // Spanning m1 routing wire carrying the pin (6) and underlying diff contacts (7, 8)
                make_shape("m1", "outn", 0, 0, 1400, 400, "pair"),
                make_shape("diff", "outn", 0, 0, 370, 370, "pair"),
                make_shape("diff", "outn", 1000, 0, 1370, 370, "pair"),
            ],
            pins: vec![make_pin("m1", "outn", 0, 0, 1400, 400, "pair")],
            ..Default::default()
        },
        ..Default::default()
    };

    let (checked, failure) = draw_finishing::checked(&mut drawing, &mut inputs);
    assert!(failure.is_none(), "{failure:?}");
    assert!(checked.refusal.is_none(), "{:?}", checked.refusal);
    let (_tree, bindings) = extract_written_cells_and_bindings(&checked);

    let owner = |idx: u32| {
        bindings
            .layer_ownership
            .iter()
            .find(|o| o.shape_index == idx)
            .expect("ownership")
    };
    // Stack 0: contact (0), li pad (1), and mcon (2) share one exact via_name.
    assert!(owner(0).is_via_cut);
    assert!(owner(1).is_via_pad);
    assert!(owner(2).is_via_cut);
    assert!(!owner(1).via_name.is_empty());
    assert_eq!(owner(0).via_name, owner(1).via_name);
    assert_eq!(owner(2).via_name, owner(1).via_name);

    // Stack 1: contact (3), li pad (4), and mcon (5) share one exact via_name,
    // distinct from Stack 0 on the same row and net.
    assert!(owner(3).is_via_cut);
    assert!(owner(4).is_via_pad);
    assert!(owner(5).is_via_cut);
    assert_eq!(owner(3).via_name, owner(4).via_name);
    assert_eq!(owner(5).via_name, owner(4).via_name);
    assert_ne!(owner(1).via_name, owner(4).via_name);
}

#[test]
fn independently_routed_parent_pin_preserves_its_own_extraction_point_after_flattening() {
    use buffa::MessageField;
    use cell_rust_proto::ledare::Library;
    use physical_interface::drawing_bindings::merge_drawing_bindings;
    use physical_interface_rust_proto::ledare::{
        DrawingBindings, FlattenedSubcell, InterfaceIdentity, SiteBacking, SitePoint,
    };

    // Private subcell exports a shorter `outn` pin with extraction point (2400, 747).
    let sub_rect = Rect::new(2260, 0, 2540, 1495);
    let sub_bindings = DrawingBindings {
        format_version: 1,
        site_backings: vec![SiteBacking {
            port: "outn".to_string(),
            site_key: String::new(),
            pin_indices: vec![0],
            pin_shape_ordinals: vec![0],
            layer: "m3".to_string(),
            region: MessageField::some(Region::from_rects([sub_rect]).unwrap().to_proto()),
            representative_points: vec![SitePoint {
                layer: "m3".to_string(),
                x_nm: 2400,
                y_nm: 747,
                ..Default::default()
            }],
            ..Default::default()
        }],
        ..Default::default()
    };

    // Parent independently routes an upward `m3` segment from (2260, 0) to
    // (2540, 3805) (NO ForwardedCopy!) whose own midpoint is (2400, 1902).
    let parent_rect = Rect::new(2260, 0, 2540, 3805);
    let top_local = DrawingBindings {
        format_version: 1,
        identity: MessageField::some(InterfaceIdentity {
            pdk: "gf180mcuD".to_string(),
            top_cell: "top".to_string(),
            ..Default::default()
        }),
        flattened_subcells: vec![FlattenedSubcell {
            instance: "inner".to_string(),
            subcell_name: "inner".to_string(),
            ..Default::default()
        }],
        ..Default::default()
    };

    let top_lib = Library {
        top: "top".to_string(),
        pdk: "gf180mcuD".to_string(),
        cells: vec![Cell {
            name: "top".to_string(),
            body: Some(cell::Body::Geometry(Box::new(Geometry {
                shapes: vec![make_shape(
                    "m3",
                    "outn",
                    parent_rect.x0,
                    parent_rect.y0,
                    parent_rect.x1,
                    parent_rect.y1,
                    "",
                )],
                pins: vec![make_pin(
                    "m3",
                    "outn",
                    parent_rect.x0,
                    parent_rect.y0,
                    parent_rect.x1,
                    parent_rect.y1,
                    "",
                )],
                ..Default::default()
            }))),
            ..Default::default()
        }],
        ..Default::default()
    };
    let top_bytes = top_lib.encode_to_vec();
    let top_tree = cell_tree::Tree::of(top_lib, top_bytes).expect("top tree");

    let merged = merge_drawing_bindings(&top_local, top_tree.geometry(0), &|level, name| match (
        level, name,
    ) {
        (0, "inner") => Ok(sub_bindings.clone()),
        _ => Err(format!("unexpected lookup level={level} name={name}")),
    })
    .expect("merge with independently routed parent pin");
    validate_drawing_bindings(&merged, &top_tree).expect("merged bindings must validate");

    assert_eq!(merged.site_backings.len(), 1);
    let ep = &merged.site_backings[0].representative_points[0];
    assert_eq!(
        (ep.x_nm, ep.y_nm),
        (2400, 1902),
        "independently routed parent pin must retain its own extraction point rather than \
         inheriting the shorter private subcell pin's point"
    );
}

#[test]
fn private_subcell_flattening_preserves_schematic_child_port_and_site_origin() {
    use buffa::MessageField;
    use cell_rust_proto::ledare::Library;
    use physical_interface::drawing_bindings::merge_drawing_bindings;
    use physical_interface_rust_proto::ledare::{
        DrawingBindings, FlattenedSubcell, ForwardedCopy, InterfaceIdentity, SiteBacking, SitePoint,
    };

    // Private `inner` wraps schematic child `X1` forwarding `(X1, outn, pin_1)`
    // on pin 0 and `(X1, outp, "")` on pin 1 onto `inner`'s crossing port `q`.
    let r_outn = Rect::new(0, 0, 280, 1000);
    let r_outp = Rect::new(600, 0, 880, 1000);
    let proto_r = |r: Rect| {
        MessageField::some(cell_rust_proto::ledare::Rect {
            x0: r.x0,
            y0: r.y0,
            x1: r.x1,
            y1: r.y1,
            ..Default::default()
        })
    };
    let inner_bindings = DrawingBindings {
        format_version: 1,
        forwarded_copies: vec![
            ForwardedCopy {
                scope: "X1".to_string(),
                instance: "X1".to_string(),
                child_port: "outn".to_string(),
                child_site_key: "pin_1".to_string(),
                parent_port: "q".to_string(),
                layer: "m3".to_string(),
                rect: proto_r(r_outn),
                region: MessageField::some(Region::from_rects([r_outn]).unwrap().to_proto()),
                pin_index: 0,
                ..Default::default()
            },
            ForwardedCopy {
                scope: "X1".to_string(),
                instance: "X1".to_string(),
                child_port: "outp".to_string(),
                child_site_key: String::new(),
                parent_port: "q".to_string(),
                layer: "m3".to_string(),
                rect: proto_r(r_outp),
                region: MessageField::some(Region::from_rects([r_outp]).unwrap().to_proto()),
                pin_index: 1,
                ..Default::default()
            },
        ],
        site_backings: vec![
            SiteBacking {
                port: "q".to_string(),
                site_key: "pin_1".to_string(),
                pin_indices: vec![0],
                pin_shape_ordinals: vec![0],
                layer: "m3".to_string(),
                region: MessageField::some(Region::from_rects([r_outn]).unwrap().to_proto()),
                representative_points: vec![SitePoint {
                    layer: "m3".to_string(),
                    x_nm: 140,
                    y_nm: 500,
                    ..Default::default()
                }],
                ..Default::default()
            },
            SiteBacking {
                port: "q".to_string(),
                site_key: "pin_1_0".to_string(),
                pin_indices: vec![1],
                pin_shape_ordinals: vec![1],
                layer: "m3".to_string(),
                region: MessageField::some(Region::from_rects([r_outp]).unwrap().to_proto()),
                representative_points: vec![SitePoint {
                    layer: "m3".to_string(),
                    x_nm: 740,
                    y_nm: 500,
                    ..Default::default()
                }],
                ..Default::default()
            },
        ],
        ..Default::default()
    };

    let top_local = DrawingBindings {
        format_version: 1,
        identity: MessageField::some(InterfaceIdentity {
            pdk: "gf180mcuD".to_string(),
            top_cell: "top".to_string(),
            ..Default::default()
        }),
        flattened_subcells: vec![FlattenedSubcell {
            instance: "inner".to_string(),
            subcell_name: "inner".to_string(),
            block_instances: vec!["X1".to_string()],
            ..Default::default()
        }],
        forwarded_copies: vec![
            ForwardedCopy {
                scope: "X1".to_string(),
                instance: "inner".to_string(),
                child_port: "q".to_string(),
                parent_port: "q".to_string(),
                layer: "m3".to_string(),
                rect: proto_r(r_outn),
                region: MessageField::some(Region::from_rects([r_outn]).unwrap().to_proto()),
                pin_index: 0,
                child_pin_index: Some(0),
                ..Default::default()
            },
            ForwardedCopy {
                scope: "X1".to_string(),
                instance: "inner".to_string(),
                child_port: "q".to_string(),
                parent_port: "q".to_string(),
                layer: "m3".to_string(),
                rect: proto_r(r_outp),
                region: MessageField::some(Region::from_rects([r_outp]).unwrap().to_proto()),
                pin_index: 1,
                child_pin_index: Some(1),
                ..Default::default()
            },
        ],
        ..Default::default()
    };

    let top_lib = Library {
        top: "top".to_string(),
        pdk: "gf180mcuD".to_string(),
        cells: vec![Cell {
            name: "top".to_string(),
            body: Some(cell::Body::Geometry(Box::new(Geometry {
                shapes: vec![
                    make_shape("m3", "q", r_outn.x0, r_outn.y0, r_outn.x1, r_outn.y1, "X1"),
                    make_shape("m3", "q", r_outp.x0, r_outp.y0, r_outp.x1, r_outp.y1, "X1"),
                ],
                pins: vec![
                    make_pin("m3", "q", r_outn.x0, r_outn.y0, r_outn.x1, r_outn.y1, "X1"),
                    make_pin("m3", "q", r_outp.x0, r_outp.y0, r_outp.x1, r_outp.y1, "X1"),
                ],
                ..Default::default()
            }))),
            ..Default::default()
        }],
        ..Default::default()
    };
    let top_bytes = top_lib.encode_to_vec();
    let top_tree = cell_tree::Tree::of(top_lib, top_bytes).expect("top tree");

    let merged = merge_drawing_bindings(&top_local, top_tree.geometry(0), &|level, name| match (
        level, name,
    ) {
        (0, "inner") => Ok(inner_bindings.clone()),
        _ => Err(format!("unexpected lookup level={level} name={name}")),
    })
    .expect("merge wrapped schematic child forwards");
    validate_drawing_bindings(&merged, &top_tree).expect("merged bindings must validate");

    let origins: Vec<(u32, &str, &str, &str)> = merged
        .forwarded_copies
        .iter()
        .map(|fc| {
            (
                fc.pin_index,
                fc.instance.as_str(),
                fc.child_port.as_str(),
                fc.child_site_key.as_str(),
            )
        })
        .collect();
    assert_eq!(
        origins,
        vec![(0, "X1", "outn", "pin_1"), (1, "X1", "outp", "")],
        "flattening must preserve direct schematic child instance, port, and site key"
    );

    let q_backings: Vec<_> = merged
        .site_backings
        .iter()
        .filter(|sb| sb.port == "q")
        .collect();
    assert_eq!(q_backings.len(), 2);
    let pin1 = q_backings
        .iter()
        .find(|sb| sb.site_key == "pin_1")
        .expect("authored pin_1 preserved");
    assert_eq!(pin1.pin_indices, vec![0]);
    let other = q_backings
        .iter()
        .find(|sb| sb.site_key != "pin_1")
        .expect("collision-free second backing");
    assert_eq!(other.pin_indices, vec![1]);
}

#[test]
fn forwarding_wide_l_shaped_leaf_matches_leaf_extraction_point_under_translation_and_mirror() {
    use buffa::MessageField;
    use cell_rust_proto::ledare::Library;
    use physical_interface::drawing_bindings::{
        bind_authored_sites_to_drawing_bindings, transform_site_point,
    };
    use physical_interface_rust_proto::ledare::{
        DrawingBindings, InterfaceIdentity, InterfacePort, PhysicalInterface, Site, SiteBacking,
        SitePoint,
    };

    // Wide L-shape (slab boundary at 4100 nm) contains the raw pin midpoint
    // (4055, 1842) of full pin (3915, 40)-(4195, 3645).
    let (tech, pdk_digest) = load_tech("GF180MCUD");
    let full_pin = Rect::new(3915, 40, 4195, 3645);
    let wide_l = Region::from_rects([
        Rect::new(3915, 40, 4100, 3645),
        Rect::new(4100, 40, 4195, 500),
    ])
    .unwrap();
    assert!(wide_l.contains_point(4055, 1842));

    let child_lib = Library {
        top: "wide_l_leaf".to_string(),
        pdk: "gf180mcuD".to_string(),
        cells: vec![Cell {
            name: "wide_l_leaf".to_string(),
            body: Some(cell::Body::Geometry(Box::new(Geometry {
                shapes: vec![make_shape("m3", "vss", 3915, 40, 4195, 3645, "")],
                pins: vec![make_pin("m3", "vss", 3915, 40, 4195, 3645, "")],
                ..Default::default()
            }))),
            ..Default::default()
        }],
        ..Default::default()
    };
    let child_bytes = child_lib.encode_to_vec();
    let child_tree = cell_tree::Tree::of(child_lib.clone(), child_bytes.clone()).expect("leaf");

    let leaf_iface = PhysicalInterface {
        format_version: physical_interface::FORMAT_VERSION,
        semantics_version: physical_interface::SEMANTICS_VERSION,
        identity: MessageField::some(InterfaceIdentity {
            target_label: "@@//test:wide_l_leaf".to_string(),
            pdk: "gf180mcuD".to_string(),
            pdk_rules_digest: pdk_digest.clone(),
            top_cell: "wide_l_leaf".to_string(),
            cell_fingerprint: physical_interface::top_cell_fingerprint(&child_tree).unwrap(),
            ..Default::default()
        }),
        outline: MessageField::some(physical_interface::proto_rect(full_pin)),
        ports: vec![InterfacePort {
            name: "vss".to_string(),
            single_unnamed_site: true,
            sites: vec![Site {
                key: String::new(),
                layer: "m3".to_string(),
                region: MessageField::some(wide_l.to_proto()),
                ..Default::default()
            }],
            ..Default::default()
        }],
        ..Default::default()
    };
    let leaf_iface = physical_interface::normalize(&leaf_iface).expect("normalize");
    let expected_identity = expected_identity_of(&leaf_iface).expect("expected identity");

    // Leaf bound drawing_bindings preserves raw pin midpoint (4055, 1842).
    let leaf_raw_db = DrawingBindings {
        format_version: 1,
        identity: MessageField::some(InterfaceIdentity {
            top_cell: "wide_l_leaf".to_string(),
            pdk: "gf180mcuD".to_string(),
            ..Default::default()
        }),
        site_backings: vec![SiteBacking {
            port: "vss".to_string(),
            site_key: String::new(),
            pin_indices: vec![0],
            pin_shape_ordinals: vec![0],
            shape_indices: vec![0],
            layer: "m3".to_string(),
            region: MessageField::some(Region::from_rects([full_pin]).unwrap().to_proto()),
            representative_points: vec![SitePoint {
                layer: "m3".to_string(),
                x_nm: 4055,
                y_nm: 1842,
                ..Default::default()
            }],
            ..Default::default()
        }],
        ..Default::default()
    };
    let leaf_bound_db =
        bind_authored_sites_to_drawing_bindings(&leaf_raw_db, &leaf_iface, &child_tree);
    let leaf_ep = &leaf_bound_db.site_backings[0].representative_points[0];
    assert_eq!((leaf_ep.x_nm, leaf_ep.y_nm), (4055, 1842));

    // Parent forwards X1 (horizontally mirrored at x=-3810, y=160) on `vss_l`
    // and X2 (unmirrored at x=3810, y=160) on `vss_r`.
    let tf_x1 = Transform {
        x: -3810,
        y: 160,
        rotation: 180,
        mirror: true,
    };
    let tf_x2 = Transform {
        x: 3810,
        y: 160,
        rotation: 0,
        mirror: false,
    };
    let pin_x1 = tf_x1.checked_rect(&full_pin).expect("x1 rect");
    let pin_x2 = tf_x2.checked_rect(&full_pin).expect("x2 rect");

    let parent_module = Module {
        name: "wide_l_parent".to_string(),
        ports: vec![
            Port {
                name: "vss_l".to_string(),
                ..Default::default()
            },
            Port {
                name: "vss_r".to_string(),
                ..Default::default()
            },
        ],
        body: Some(module::Body::Netlist(Box::new(Netlist {
            nets: vec!["vss_l".to_string(), "vss_r".to_string()],
            instances: vec![
                Instance {
                    name: "X1".to_string(),
                    module: "wide_l_leaf".to_string(),
                    connections: vec![Connection {
                        port: "vss".to_string(),
                        net: "vss_l".to_string(),
                        ..Default::default()
                    }],
                    ..Default::default()
                },
                Instance {
                    name: "X2".to_string(),
                    module: "wide_l_leaf".to_string(),
                    connections: vec![Connection {
                        port: "vss".to_string(),
                        net: "vss_r".to_string(),
                        ..Default::default()
                    }],
                    ..Default::default()
                },
            ],
            ..Default::default()
        }))),
        ..Default::default()
    };
    let child_module = Module {
        name: "wide_l_leaf".to_string(),
        ports: vec![Port {
            name: "vss".to_string(),
            ..Default::default()
        }],
        ..Default::default()
    };
    let parent_package = Package {
        top: "wide_l_parent".to_string(),
        modules: vec![parent_module, child_module],
        ..Default::default()
    };
    let child_entry = Child::with_binding(
        child_lib,
        child_bytes,
        "@@//test:wide_l_leaf's layout".to_string(),
        ChildBinding {
            field: "leaf".to_string(),
            target_label: "@@//test:wide_l_leaf".to_string(),
            interface: Some(leaf_iface),
            expected: Some(expected_identity),
        },
    );
    let mut children = Children::new([child_entry]);
    children.set_pdk_rules_digest(pdk_digest);
    let bindings = SchematicBindings {
        module: "wide_l_parent".to_string(),
        instances: vec![
            InstanceBinding {
                name: "X1".to_string(),
                child_field: "leaf".to_string(),
                ..Default::default()
            },
            InstanceBinding {
                name: "X2".to_string(),
                child_field: "leaf".to_string(),
                ..Default::default()
            },
        ],
        ..Default::default()
    };

    let placed_rows = Placed {
        rows: MessageField::some(Rows {
            rows: vec![Row {
                name: "r".to_string(),
                contacts: vec![
                    Contact {
                        name: "r.X1.vss".to_string(),
                        shape: MessageField::some(make_shape(
                            "m3", "vss_l", pin_x1.x0, pin_x1.y0, pin_x1.x1, pin_x1.y1, "",
                        )),
                        kind: EnumValue::from(contact::Kind::TERMINAL),
                        device: "X1".to_string(),
                        terminal: "vss".to_string(),
                        ..Default::default()
                    },
                    Contact {
                        name: "r.X2.vss".to_string(),
                        shape: MessageField::some(make_shape(
                            "m3", "vss_r", pin_x2.x0, pin_x2.y0, pin_x2.x1, pin_x2.y1, "",
                        )),
                        kind: EnumValue::from(contact::Kind::TERMINAL),
                        device: "X2".to_string(),
                        terminal: "vss".to_string(),
                        ..Default::default()
                    },
                ],
                ..Default::default()
            }],
            pins: vec![
                RowPin {
                    name: "r.X1.vss".to_string(),
                    shape: MessageField::some(make_shape(
                        "m3", "vss_l", pin_x1.x0, pin_x1.y0, pin_x1.x1, pin_x1.y1, "",
                    )),
                    ..Default::default()
                },
                RowPin {
                    name: "r.X2.vss".to_string(),
                    shape: MessageField::some(make_shape(
                        "m3", "vss_r", pin_x2.x0, pin_x2.y0, pin_x2.x1, pin_x2.y1, "",
                    )),
                    ..Default::default()
                },
            ],
            ..Default::default()
        }),
        placed_rows: vec![PlacedRow {
            placements: vec![
                Placement {
                    name: "X1".to_string(),
                    cell: "wide_l_leaf".to_string(),
                    x: tf_x1.x,
                    y: tf_x1.y,
                    rotation: tf_x1.rotation,
                    mirror: tf_x1.mirror,
                    ..Default::default()
                },
                Placement {
                    name: "X2".to_string(),
                    cell: "wide_l_leaf".to_string(),
                    x: tf_x2.x,
                    y: tf_x2.y,
                    rotation: tf_x2.rotation,
                    mirror: tf_x2.mirror,
                    ..Default::default()
                },
            ],
            ..Default::default()
        }],
        ..Default::default()
    };

    let mut parent_drawing = Drawing {
        cell: Geometry {
            placements: vec![
                Placement {
                    name: "X1".to_string(),
                    cell: "wide_l_leaf".to_string(),
                    x: tf_x1.x,
                    y: tf_x1.y,
                    rotation: tf_x1.rotation,
                    mirror: tf_x1.mirror,
                    ..Default::default()
                },
                Placement {
                    name: "X2".to_string(),
                    cell: "wide_l_leaf".to_string(),
                    x: tf_x2.x,
                    y: tf_x2.y,
                    rotation: tf_x2.rotation,
                    mirror: tf_x2.mirror,
                    ..Default::default()
                },
            ],
            ..Default::default()
        },
        ..Default::default()
    };
    parent_drawing.rows.native = Some(draw_state::Native {
        rows: draw_rows::Object::Rows(Box::default()),
        placed: Some(placed_rows.encode_to_vec().into()),
    });
    let expanded = Expanded {
        passed: vec![
            PassedPin {
                port: "vss_l".to_string(),
                contacts: vec!["r.X1.vss".to_string()],
                ..Default::default()
            },
            PassedPin {
                port: "vss_r".to_string(),
                contacts: vec!["r.X2.vss".to_string()],
                ..Default::default()
            },
        ],
        ..Default::default()
    };
    let mut parent_inputs =
        make_inputs(tech, parent_package, Some(bindings), children, vec![], None);
    let said_ctx = draw_lowering::Said {
        block: "//test:wide_l_parent",
        name: "test.stk",
        path: std::ffi::OsStr::new("test.stk"),
        script: false,
    };
    assert!(
        draw_lowering::applied::said(&mut parent_drawing, &parent_inputs, &expanded, &said_ctx)
            .is_ok()
    );

    let (checked, failure) = draw_finishing::checked(&mut parent_drawing, &mut parent_inputs);
    assert!(failure.is_none(), "{failure:?}");
    assert!(checked.refusal.is_none(), "{:?}", checked.refusal);
    let (parent_tree, parent_bindings) = extract_written_cells_and_bindings(&checked);
    validate_drawing_bindings(&parent_bindings, &parent_tree)
        .expect("parent bindings must validate");

    let expected_x1 = transform_site_point(&tf_x1, leaf_ep).expect("x1 ep");
    let expected_x2 = transform_site_point(&tf_x2, leaf_ep).expect("x2 ep");
    assert_eq!((expected_x1.x_nm, expected_x1.y_nm), (-7865, 2002));
    assert_eq!((expected_x2.x_nm, expected_x2.y_nm), (7865, 2002));

    let x1_sb = parent_bindings
        .site_backings
        .iter()
        .find(|sb| sb.port == "vss_l")
        .expect("vss_l backing");
    let x2_sb = parent_bindings
        .site_backings
        .iter()
        .find(|sb| sb.port == "vss_r")
        .expect("vss_r backing");
    assert_eq!(
        (
            x1_sb.representative_points[0].x_nm,
            x1_sb.representative_points[0].y_nm
        ),
        (expected_x1.x_nm, expected_x1.y_nm),
        "mirrored X1 forwarding must match transformed leaf extraction point with 0 nm discrepancy"
    );
    assert_eq!(
        (
            x2_sb.representative_points[0].x_nm,
            x2_sb.representative_points[0].y_nm
        ),
        (expected_x2.x_nm, expected_x2.y_nm),
        "unmirrored X2 forwarding must match transformed leaf extraction point with 0 nm discrepancy"
    );
}

#[test]
fn successive_checked_wrappers_preserve_mirrored_u_and_narrow_l_representative_points() {
    use buffa::MessageField;
    use cell_rust_proto::ledare::Library;
    use physical_interface::drawing_bindings::{
        bind_authored_sites_to_drawing_bindings, transform_site_point,
    };
    use physical_interface_rust_proto::ledare::{
        DrawingBindings, InterfaceIdentity, InterfacePort, PhysicalInterface, Site, SiteBacking,
        SiteOrigin, SitePoint,
    };

    let full_pin = Rect::new(3915, 40, 4195, 3645);
    let u_region = Region::from_rects([
        Rect::new(3915, 40, 3995, 3645),
        Rect::new(3995, 40, 4115, 500),
        Rect::new(4115, 40, 4195, 3645),
    ])
    .unwrap();
    let narrow_l_region = Region::from_rects([
        Rect::new(3915, 40, 4000, 3645),
        Rect::new(4000, 40, 4195, 500),
    ])
    .unwrap();

    // Exercise both the symmetric U-shape (where reflection flips the left/right
    // equal-area legs by 200 nm) and the narrow L-shape (odd 85 nm leg width,
    // where recomputation shifts by 1 nm) through Leaf -> Wrapper 1 (mirrored
    // X1 + unmirrored X2) -> Wrapper 2 (identity placement).
    let cases = [
        ("u_leaf", &u_region, (3955, 1842), (-7765, 2002)),
        (
            "narrow_l_leaf",
            &narrow_l_region,
            (3957, 1842),
            (-7767, 2002),
        ),
    ];

    for (leaf_name, leaf_region, expected_leaf_pt, expected_w1_left_pt) in cases {
        let (tech, pdk_digest) = load_tech("GF180MCUD");
        let leaf_lib = Library {
            top: leaf_name.to_string(),
            pdk: "gf180mcuD".to_string(),
            cells: vec![Cell {
                name: leaf_name.to_string(),
                body: Some(cell::Body::Geometry(Box::new(Geometry {
                    shapes: vec![make_shape("m3", "vss", 3915, 40, 4195, 3645, "")],
                    pins: vec![make_pin("m3", "vss", 3915, 40, 4195, 3645, "")],
                    ..Default::default()
                }))),
                ..Default::default()
            }],
            ..Default::default()
        };
        let leaf_bytes = leaf_lib.encode_to_vec();
        let leaf_tree = Tree::of(leaf_lib.clone(), leaf_bytes.clone()).expect("leaf tree");
        let leaf_iface = physical_interface::normalize(&PhysicalInterface {
            format_version: FORMAT_VERSION,
            semantics_version: SEMANTICS_VERSION,
            identity: MessageField::some(InterfaceIdentity {
                target_label: format!("@@//test:{leaf_name}"),
                pdk: "gf180mcuD".to_string(),
                pdk_rules_digest: pdk_digest.clone(),
                top_cell: leaf_name.to_string(),
                cell_fingerprint: physical_interface::top_cell_fingerprint(&leaf_tree).unwrap(),
                ..Default::default()
            }),
            outline: MessageField::some(physical_interface::proto_rect(full_pin)),
            ports: vec![InterfacePort {
                name: "vss".to_string(),
                single_unnamed_site: true,
                sites: vec![Site {
                    key: String::new(),
                    layer: "m3".to_string(),
                    region: MessageField::some(leaf_region.to_proto()),
                    ..Default::default()
                }],
                ..Default::default()
            }],
            ..Default::default()
        })
        .expect("normalize leaf");
        let leaf_expected = expected_identity_of(&leaf_iface).expect("leaf expected");

        // Verify leaf's own bound extraction point.
        let leaf_raw_db = DrawingBindings {
            format_version: 1,
            identity: MessageField::some(InterfaceIdentity {
                top_cell: leaf_name.to_string(),
                pdk: "gf180mcuD".to_string(),
                ..Default::default()
            }),
            site_backings: vec![SiteBacking {
                port: "vss".to_string(),
                site_key: String::new(),
                pin_indices: vec![0],
                pin_shape_ordinals: vec![0],
                shape_indices: vec![0],
                layer: "m3".to_string(),
                region: MessageField::some(Region::from_rects([full_pin]).unwrap().to_proto()),
                representative_points: vec![SitePoint {
                    layer: "m3".to_string(),
                    x_nm: 4055,
                    y_nm: 1842,
                    ..Default::default()
                }],
                ..Default::default()
            }],
            ..Default::default()
        };
        let leaf_bound_db =
            bind_authored_sites_to_drawing_bindings(&leaf_raw_db, &leaf_iface, &leaf_tree);
        let leaf_ep = &leaf_bound_db.site_backings[0].representative_points[0];
        assert_eq!(
            (leaf_ep.x_nm, leaf_ep.y_nm),
            expected_leaf_pt,
            "{leaf_name}"
        );

        // Wrapper 1: places horizontally mirrored X1 at (-3810, 160) on `left`
        // and unmirrored X2 at (3810, 160) on `right` (connected across vss_l/vss_r).
        let tf_x1 = Transform {
            x: -3810,
            y: 160,
            rotation: 180,
            mirror: true,
        };
        let tf_x2 = Transform {
            x: 3810,
            y: 160,
            rotation: 0,
            mirror: false,
        };
        let pin_x1 = tf_x1.checked_rect(&full_pin).expect("x1 rect");
        let pin_x2 = tf_x2.checked_rect(&full_pin).expect("x2 rect");
        let left_reg = leaf_region.transform(&tf_x1).expect("x1 reg");
        let right_reg = leaf_region.transform(&tf_x2).expect("x2 reg");

        let w1_name = format!("{leaf_name}_w1");
        let w1_module = Module {
            name: w1_name.clone(),
            ports: vec![
                Port {
                    name: "vss_l".to_string(),
                    ..Default::default()
                },
                Port {
                    name: "vss_r".to_string(),
                    ..Default::default()
                },
            ],
            body: Some(module::Body::Netlist(Box::new(Netlist {
                nets: vec!["vss_l".to_string(), "vss_r".to_string()],
                instances: vec![
                    Instance {
                        name: "X1".to_string(),
                        module: leaf_name.to_string(),
                        connections: vec![Connection {
                            port: "vss".to_string(),
                            net: "vss_l".to_string(),
                            ..Default::default()
                        }],
                        ..Default::default()
                    },
                    Instance {
                        name: "X2".to_string(),
                        module: leaf_name.to_string(),
                        connections: vec![Connection {
                            port: "vss".to_string(),
                            net: "vss_r".to_string(),
                            ..Default::default()
                        }],
                        ..Default::default()
                    },
                ],
                ..Default::default()
            }))),
            ..Default::default()
        };
        let leaf_mod = Module {
            name: leaf_name.to_string(),
            ports: vec![Port {
                name: "vss".to_string(),
                ..Default::default()
            }],
            ..Default::default()
        };
        let w1_pkg = Package {
            top: w1_name.clone(),
            modules: vec![w1_module.clone(), leaf_mod.clone()],
            ..Default::default()
        };
        let mut w1_children = Children::new([Child::with_binding(
            leaf_lib.clone(),
            leaf_bytes.clone(),
            format!("@@//test:{leaf_name}'s layout"),
            ChildBinding {
                field: "leaf".to_string(),
                target_label: format!("@@//test:{leaf_name}"),
                interface: Some(leaf_iface.clone()),
                expected: Some(leaf_expected.clone()),
            },
        )]);
        w1_children.set_pdk_rules_digest(pdk_digest.clone());
        let w1_sb = SchematicBindings {
            module: w1_name.clone(),
            instances: vec![
                InstanceBinding {
                    name: "X1".to_string(),
                    child_field: "leaf".to_string(),
                    ..Default::default()
                },
                InstanceBinding {
                    name: "X2".to_string(),
                    child_field: "leaf".to_string(),
                    ..Default::default()
                },
            ],
            ..Default::default()
        };
        let w1_placed = Placed {
            rows: MessageField::some(Rows {
                rows: vec![Row {
                    name: "r".to_string(),
                    contacts: vec![
                        Contact {
                            name: "r.X1.vss".to_string(),
                            shape: MessageField::some(make_shape(
                                "m3", "vss_l", pin_x1.x0, pin_x1.y0, pin_x1.x1, pin_x1.y1, "",
                            )),
                            kind: EnumValue::from(contact::Kind::TERMINAL),
                            device: "X1".to_string(),
                            terminal: "vss".to_string(),
                            ..Default::default()
                        },
                        Contact {
                            name: "r.X2.vss".to_string(),
                            shape: MessageField::some(make_shape(
                                "m3", "vss_r", pin_x2.x0, pin_x2.y0, pin_x2.x1, pin_x2.y1, "",
                            )),
                            kind: EnumValue::from(contact::Kind::TERMINAL),
                            device: "X2".to_string(),
                            terminal: "vss".to_string(),
                            ..Default::default()
                        },
                    ],
                    ..Default::default()
                }],
                pins: vec![
                    RowPin {
                        name: "r.X1.vss".to_string(),
                        shape: MessageField::some(make_shape(
                            "m3", "vss_l", pin_x1.x0, pin_x1.y0, pin_x1.x1, pin_x1.y1, "",
                        )),
                        ..Default::default()
                    },
                    RowPin {
                        name: "r.X2.vss".to_string(),
                        shape: MessageField::some(make_shape(
                            "m3", "vss_r", pin_x2.x0, pin_x2.y0, pin_x2.x1, pin_x2.y1, "",
                        )),
                        ..Default::default()
                    },
                ],
                ..Default::default()
            }),
            placed_rows: vec![PlacedRow {
                placements: vec![
                    Placement {
                        name: "X1".to_string(),
                        cell: leaf_name.to_string(),
                        x: tf_x1.x,
                        y: tf_x1.y,
                        rotation: tf_x1.rotation,
                        mirror: tf_x1.mirror,
                        ..Default::default()
                    },
                    Placement {
                        name: "X2".to_string(),
                        cell: leaf_name.to_string(),
                        x: tf_x2.x,
                        y: tf_x2.y,
                        rotation: tf_x2.rotation,
                        mirror: tf_x2.mirror,
                        ..Default::default()
                    },
                ],
                ..Default::default()
            }],
            ..Default::default()
        };
        let mut w1_drawing = Drawing {
            cell: Geometry {
                placements: vec![
                    Placement {
                        name: "X1".to_string(),
                        cell: leaf_name.to_string(),
                        x: tf_x1.x,
                        y: tf_x1.y,
                        rotation: tf_x1.rotation,
                        mirror: tf_x1.mirror,
                        ..Default::default()
                    },
                    Placement {
                        name: "X2".to_string(),
                        cell: leaf_name.to_string(),
                        x: tf_x2.x,
                        y: tf_x2.y,
                        rotation: tf_x2.rotation,
                        mirror: tf_x2.mirror,
                        ..Default::default()
                    },
                ],
                ..Default::default()
            },
            ..Default::default()
        };
        w1_drawing.rows.native = Some(draw_state::Native {
            rows: draw_rows::Object::Rows(Box::default()),
            placed: Some(w1_placed.encode_to_vec().into()),
        });
        let w1_expanded = Expanded {
            passed: vec![
                PassedPin {
                    port: "vss_l".to_string(),
                    contacts: vec!["r.X1.vss".to_string()],
                    ..Default::default()
                },
                PassedPin {
                    port: "vss_r".to_string(),
                    contacts: vec!["r.X2.vss".to_string()],
                    ..Default::default()
                },
            ],
            ..Default::default()
        };
        let mut w1_inputs = make_inputs(tech, w1_pkg, Some(w1_sb), w1_children, vec![], None);
        let w1_said = draw_lowering::Said {
            block: "//test:w1",
            name: "w1.stk",
            path: std::ffi::OsStr::new("w1.stk"),
            script: false,
        };
        assert!(
            draw_lowering::applied::said(&mut w1_drawing, &w1_inputs, &w1_expanded, &w1_said)
                .is_ok()
        );
        let (w1_checked, w1_fail) = draw_finishing::checked(&mut w1_drawing, &mut w1_inputs);
        assert!(w1_fail.is_none(), "{w1_fail:?}");
        assert!(w1_checked.refusal.is_none(), "{:?}", w1_checked.refusal);
        let (w1_tree, w1_raw_bindings) = extract_written_cells_and_bindings(&w1_checked);
        let w1_outline = Rect::bounding([pin_x1, pin_x2]).unwrap();
        let w1_iface = physical_interface::normalize(&PhysicalInterface {
            format_version: FORMAT_VERSION,
            semantics_version: SEMANTICS_VERSION,
            identity: MessageField::some(InterfaceIdentity {
                target_label: format!("@@//test:{w1_name}"),
                pdk: "gf180mcuD".to_string(),
                pdk_rules_digest: pdk_digest.clone(),
                top_cell: w1_name.clone(),
                cell_fingerprint: physical_interface::top_cell_fingerprint(&w1_tree).unwrap(),
                ..Default::default()
            }),
            outline: MessageField::some(physical_interface::proto_rect(w1_outline)),
            ports: vec![
                InterfacePort {
                    name: "vss_l".to_string(),
                    sites: vec![Site {
                        key: "left".to_string(),
                        layer: "m3".to_string(),
                        region: MessageField::some(left_reg.to_proto()),
                        origins: vec![SiteOrigin {
                            instance: "X1".to_string(),
                            port: "vss".to_string(),
                            site_key: String::new(),
                            ..Default::default()
                        }],
                        ..Default::default()
                    }],
                    ..Default::default()
                },
                InterfacePort {
                    name: "vss_r".to_string(),
                    sites: vec![Site {
                        key: "right".to_string(),
                        layer: "m3".to_string(),
                        region: MessageField::some(right_reg.to_proto()),
                        origins: vec![SiteOrigin {
                            instance: "X2".to_string(),
                            port: "vss".to_string(),
                            site_key: String::new(),
                            ..Default::default()
                        }],
                        ..Default::default()
                    }],
                    ..Default::default()
                },
            ],
            ..Default::default()
        })
        .expect("normalize w1");
        let w1_expected = expected_identity_of(&w1_iface).expect("w1 expected");
        let w1_bound =
            bind_authored_sites_to_drawing_bindings(&w1_raw_bindings, &w1_iface, &w1_tree);
        validate_drawing_bindings(&w1_bound, &w1_tree).expect("w1 bound must validate");
        let w1_left_ep = &w1_bound
            .site_backings
            .iter()
            .find(|sb| sb.port == "vss_l" && sb.site_key == "left")
            .expect("w1 left")
            .representative_points[0];
        let w1_right_ep = &w1_bound
            .site_backings
            .iter()
            .find(|sb| sb.port == "vss_r" && sb.site_key == "right")
            .expect("w1 right")
            .representative_points[0];
        assert_eq!(
            (w1_left_ep.x_nm, w1_left_ep.y_nm),
            expected_w1_left_pt,
            "{leaf_name} w1 left"
        );
        let expected_w1_right = transform_site_point(&tf_x2, leaf_ep).unwrap();
        assert_eq!(
            (w1_right_ep.x_nm, w1_right_ep.y_nm),
            (expected_w1_right.x_nm, expected_w1_right.y_nm),
            "{leaf_name} w1 right"
        );

        // Wrapper 2: places checked Wrapper 1 (`W1`) at identity (using ONLY
        // Wrapper 1's public `(cells, PhysicalInterface)`, NEVER Wrapper 1's
        // private `DrawingBindings`!) and forwards both pins again.
        let (tech2, _) = load_tech("GF180MCUD");
        let w2_name = format!("{leaf_name}_w2");
        let w2_module = Module {
            name: w2_name.clone(),
            ports: vec![
                Port {
                    name: "vss_l".to_string(),
                    ..Default::default()
                },
                Port {
                    name: "vss_r".to_string(),
                    ..Default::default()
                },
            ],
            body: Some(module::Body::Netlist(Box::new(Netlist {
                nets: vec!["vss_l".to_string(), "vss_r".to_string()],
                instances: vec![Instance {
                    name: "W1".to_string(),
                    module: w1_name.clone(),
                    connections: vec![
                        Connection {
                            port: "vss_l".to_string(),
                            net: "vss_l".to_string(),
                            ..Default::default()
                        },
                        Connection {
                            port: "vss_r".to_string(),
                            net: "vss_r".to_string(),
                            ..Default::default()
                        },
                    ],
                    ..Default::default()
                }],
                ..Default::default()
            }))),
            ..Default::default()
        };
        let w2_pkg = Package {
            top: w2_name.clone(),
            modules: vec![w2_module, w1_module, leaf_mod],
            ..Default::default()
        };
        let w1_lib = w1_tree.library().clone();
        let w1_lib_bytes = w1_lib.encode_to_vec();
        let mut w2_children = Children::new([Child::with_binding(
            w1_lib,
            w1_lib_bytes,
            format!("@@//test:{w1_name}'s layout"),
            ChildBinding {
                field: "wrap".to_string(),
                target_label: format!("@@//test:{w1_name}"),
                interface: Some(w1_iface),
                expected: Some(w1_expected),
            },
        )]);
        w2_children.set_pdk_rules_digest(pdk_digest.clone());
        let w2_sb = SchematicBindings {
            module: w2_name.clone(),
            instances: vec![InstanceBinding {
                name: "W1".to_string(),
                child_field: "wrap".to_string(),
                ..Default::default()
            }],
            ..Default::default()
        };
        let w1_geom = w1_tree.geometry(0);
        let w1_pin_l = w1_geom.pins.iter().find(|p| p.net == "vss_l").unwrap();
        let w1_pin_r = w1_geom.pins.iter().find(|p| p.net == "vss_r").unwrap();
        assert_eq!(w1_pin_l.scope, "X1");
        assert_eq!(w1_pin_r.scope, "X2");
        let w2_placed = Placed {
            rows: MessageField::some(Rows {
                rows: vec![Row {
                    name: "r".to_string(),
                    contacts: vec![
                        Contact {
                            name: "r.W1.vss_l".to_string(),
                            shape: MessageField::some(make_shape(
                                "m3", "vss_l", pin_x1.x0, pin_x1.y0, pin_x1.x1, pin_x1.y1, "",
                            )),
                            kind: EnumValue::from(contact::Kind::TERMINAL),
                            device: "W1".to_string(),
                            terminal: "vss_l".to_string(),
                            scope: w1_pin_l.scope.clone(),
                            ..Default::default()
                        },
                        Contact {
                            name: "r.W1.vss_r".to_string(),
                            shape: MessageField::some(make_shape(
                                "m3", "vss_r", pin_x2.x0, pin_x2.y0, pin_x2.x1, pin_x2.y1, "",
                            )),
                            kind: EnumValue::from(contact::Kind::TERMINAL),
                            device: "W1".to_string(),
                            terminal: "vss_r".to_string(),
                            scope: w1_pin_r.scope.clone(),
                            ..Default::default()
                        },
                    ],
                    ..Default::default()
                }],
                pins: vec![
                    RowPin {
                        name: "r.W1.vss_l".to_string(),
                        shape: MessageField::some(make_shape(
                            "m3", "vss_l", pin_x1.x0, pin_x1.y0, pin_x1.x1, pin_x1.y1, "",
                        )),
                        ..Default::default()
                    },
                    RowPin {
                        name: "r.W1.vss_r".to_string(),
                        shape: MessageField::some(make_shape(
                            "m3", "vss_r", pin_x2.x0, pin_x2.y0, pin_x2.x1, pin_x2.y1, "",
                        )),
                        ..Default::default()
                    },
                ],
                ..Default::default()
            }),
            placed_rows: vec![PlacedRow {
                placements: vec![Placement {
                    name: "W1".to_string(),
                    cell: w1_name.clone(),
                    ..Default::default()
                }],
                ..Default::default()
            }],
            ..Default::default()
        };
        let mut w2_drawing = Drawing {
            cell: Geometry {
                placements: vec![Placement {
                    name: "W1".to_string(),
                    cell: w1_name.clone(),
                    ..Default::default()
                }],
                ..Default::default()
            },
            ..Default::default()
        };
        w2_drawing.rows.native = Some(draw_state::Native {
            rows: draw_rows::Object::Rows(Box::default()),
            placed: Some(w2_placed.encode_to_vec().into()),
        });
        let w2_expanded = Expanded {
            passed: vec![
                PassedPin {
                    port: "vss_l".to_string(),
                    contacts: vec!["r.W1.vss_l".to_string()],
                    ..Default::default()
                },
                PassedPin {
                    port: "vss_r".to_string(),
                    contacts: vec!["r.W1.vss_r".to_string()],
                    ..Default::default()
                },
            ],
            ..Default::default()
        };
        let mut w2_inputs = make_inputs(tech2, w2_pkg, Some(w2_sb), w2_children, vec![], None);
        let w2_said = draw_lowering::Said {
            block: "//test:w2",
            name: "w2.stk",
            path: std::ffi::OsStr::new("w2.stk"),
            script: false,
        };
        assert!(
            draw_lowering::applied::said(&mut w2_drawing, &w2_inputs, &w2_expanded, &w2_said)
                .is_ok()
        );
        let (w2_checked, w2_fail) = draw_finishing::checked(&mut w2_drawing, &mut w2_inputs);
        assert!(w2_fail.is_none(), "{w2_fail:?}");
        assert!(w2_checked.refusal.is_none(), "{:?}", w2_checked.refusal);
        let (w2_tree, w2_bindings) = extract_written_cells_and_bindings(&w2_checked);
        validate_drawing_bindings(&w2_bindings, &w2_tree).expect("w2 bindings must validate");

        let w2_left_ep = &w2_bindings
            .site_backings
            .iter()
            .find(|sb| sb.port == "vss_l" && sb.site_key == "left")
            .expect("w2 left")
            .representative_points[0];
        let w2_right_ep = &w2_bindings
            .site_backings
            .iter()
            .find(|sb| sb.port == "vss_r" && sb.site_key == "right")
            .expect("w2 right")
            .representative_points[0];
        assert_eq!(
            (w2_left_ep.x_nm, w2_left_ep.y_nm),
            expected_w1_left_pt,
            "{leaf_name} w2 left must preserve mirrored extraction point with 0 nm drift"
        );
        assert_eq!(
            (w2_right_ep.x_nm, w2_right_ep.y_nm),
            (expected_w1_right.x_nm, expected_w1_right.y_nm),
            "{leaf_name} w2 right must preserve unmirrored extraction point with 0 nm drift"
        );
    }
}

#[test]
fn multi_pin_site_preserves_representative_points_across_checked_wrappers() {
    use buffa::EnumValue;
    use cell_rust_proto::ledare::Library;
    use circuit_rust_proto::ledare::{Connection, Instance, Netlist, module};
    use physical_interface::drawing_bindings::bind_authored_sites_to_drawing_bindings;
    use physical_interface_rust_proto::ledare::{
        DrawingBindings, InterfaceIdentity, InterfacePort, PhysicalInterface, Site, SiteOrigin,
    };
    use std::collections::BTreeSet;

    let (tech, pdk_digest) = load_tech("GF180MCUD");
    let pdk = tech.pdk().name.clone();

    let lower_pin = Rect::new(3915, 40, 4195, 4160);
    let upper_pin = Rect::new(3915, 4160, 4195, 8000);
    let combined_site_rect = Rect::new(3915, 4000, 4195, 4320);
    let combined_site_reg = Region::from_rects([combined_site_rect]).expect("combined region");

    let leaf_cell = Cell {
        name: "stacked_leaf".to_string(),
        body: Some(cell::Body::Geometry(Box::new(Geometry {
            shapes: vec![
                make_shape(
                    "m3",
                    "vss",
                    lower_pin.x0,
                    lower_pin.y0,
                    lower_pin.x1,
                    lower_pin.y1,
                    "",
                ),
                make_shape(
                    "m3",
                    "vss",
                    upper_pin.x0,
                    upper_pin.y0,
                    upper_pin.x1,
                    upper_pin.y1,
                    "",
                ),
            ],
            pins: vec![
                make_pin(
                    "m3",
                    "vss",
                    lower_pin.x0,
                    lower_pin.y0,
                    lower_pin.x1,
                    lower_pin.y1,
                    "",
                ),
                make_pin(
                    "m3",
                    "vss",
                    upper_pin.x0,
                    upper_pin.y0,
                    upper_pin.x1,
                    upper_pin.y1,
                    "",
                ),
            ],
            ..Default::default()
        }))),
        ..Default::default()
    };
    let leaf_lib = Library {
        top: "stacked_leaf".to_string(),
        pdk: pdk.clone(),
        cells: vec![leaf_cell],
        ..Default::default()
    };
    let leaf_bytes = leaf_lib.encode_to_vec();
    let leaf_tree = Tree::of(leaf_lib.clone(), leaf_bytes.clone()).expect("leaf tree");
    let leaf_raw_bindings: DrawingBindings = draw_rows::provenance::DrawingProvenance::default()
        .to_drawing_bindings("stacked_leaf", &pdk, leaf_tree.geometry(0));
    let leaf_iface = physical_interface::normalize(&PhysicalInterface {
        format_version: physical_interface::FORMAT_VERSION,
        semantics_version: physical_interface::SEMANTICS_VERSION,
        identity: MessageField::some(InterfaceIdentity {
            target_label: "@@//test:stacked_leaf".to_string(),
            pdk: pdk.clone(),
            pdk_rules_digest: pdk_digest.clone(),
            top_cell: "stacked_leaf".to_string(),
            cell_fingerprint: physical_interface::top_cell_fingerprint(&leaf_tree).unwrap(),
            ..Default::default()
        }),
        outline: MessageField::some(ProtoRect {
            x0: 3800,
            y0: 3800,
            x1: 4300,
            y1: 4600,
            ..Default::default()
        }),
        ports: vec![InterfacePort {
            name: "vss".to_string(),
            single_unnamed_site: true,
            sites: vec![Site {
                key: String::new(),
                layer: "m3".to_string(),
                region: MessageField::some(combined_site_reg.to_proto()),
                ..Default::default()
            }],
            ..Default::default()
        }],
        ..Default::default()
    })
    .expect("normalize leaf iface");
    let leaf_expected = expected_identity_of(&leaf_iface).expect("leaf expected");
    let leaf_bound =
        bind_authored_sites_to_drawing_bindings(&leaf_raw_bindings, &leaf_iface, &leaf_tree);
    validate_drawing_bindings(&leaf_bound, &leaf_tree).expect("leaf bound validates");
    let leaf_pts: BTreeSet<(i64, i64)> = leaf_bound
        .site_backings
        .iter()
        .find(|sb| sb.port == "vss" && sb.site_key.is_empty())
        .expect("leaf vss backing")
        .representative_points
        .iter()
        .map(|ep| (ep.x_nm, ep.y_nm))
        .collect();
    assert_eq!(
        leaf_pts,
        BTreeSet::from([(4055, 4080), (4055, 4240)]),
        "checked multi-pin leaf site must use per-pin clipped extraction points"
    );

    // Wrapper 1: translate leaf by (-475, 0) and pass both pins through.
    let tf_w1 = Transform::checked(-475, 0, 0, false).expect("tf_w1");
    let w1_lower = tf_w1.rect(&lower_pin);
    let w1_upper = tf_w1.rect(&upper_pin);
    let w1_site_reg = combined_site_reg.transform(&tf_w1).expect("w1 site region");
    let leaf_mod = Module {
        name: "stacked_leaf".to_string(),
        ports: vec![Port {
            name: "vss".to_string(),
            ..Default::default()
        }],
        ..Default::default()
    };
    let w1_mod = Module {
        name: "stacked_w1".to_string(),
        ports: vec![Port {
            name: "vss".to_string(),
            ..Default::default()
        }],
        body: Some(module::Body::Netlist(Box::new(Netlist {
            nets: vec!["vss".to_string()],
            instances: vec![Instance {
                name: "X1".to_string(),
                module: "stacked_leaf".to_string(),
                connections: vec![Connection {
                    port: "vss".to_string(),
                    net: "vss".to_string(),
                    ..Default::default()
                }],
                ..Default::default()
            }],
            ..Default::default()
        }))),
        ..Default::default()
    };
    let w1_pkg = Package {
        top: "stacked_w1".to_string(),
        modules: vec![w1_mod, leaf_mod],
        ..Default::default()
    };
    let w1_sb = SchematicBindings {
        module: "stacked_w1".to_string(),
        instances: vec![InstanceBinding {
            name: "X1".to_string(),
            child_field: "leaf".to_string(),
            ..Default::default()
        }],
        ..Default::default()
    };
    let mut w1_children = Children::new([Child::with_binding(
        leaf_lib,
        leaf_bytes,
        "@@//test:stacked_leaf's layout".to_string(),
        ChildBinding {
            field: "leaf".to_string(),
            target_label: "@@//test:stacked_leaf".to_string(),
            interface: Some(leaf_iface),
            expected: Some(leaf_expected),
        },
    )]);
    w1_children.set_pdk_rules_digest(pdk_digest.clone());
    let w1_placed = Placed {
        rows: MessageField::some(Rows {
            rows: vec![Row {
                name: "r".to_string(),
                contacts: vec![
                    Contact {
                        name: "r.X1.vss.0".to_string(),
                        shape: MessageField::some(make_shape(
                            "m3",
                            "vss",
                            w1_lower.x0,
                            w1_lower.y0,
                            w1_lower.x1,
                            w1_lower.y1,
                            "",
                        )),
                        kind: EnumValue::from(contact::Kind::TERMINAL),
                        device: "X1".to_string(),
                        terminal: "vss".to_string(),
                        ..Default::default()
                    },
                    Contact {
                        name: "r.X1.vss.1".to_string(),
                        shape: MessageField::some(make_shape(
                            "m3",
                            "vss",
                            w1_upper.x0,
                            w1_upper.y0,
                            w1_upper.x1,
                            w1_upper.y1,
                            "",
                        )),
                        kind: EnumValue::from(contact::Kind::TERMINAL),
                        device: "X1".to_string(),
                        terminal: "vss".to_string(),
                        ..Default::default()
                    },
                ],
                ..Default::default()
            }],
            pins: vec![
                RowPin {
                    name: "r.X1.vss.0".to_string(),
                    shape: MessageField::some(make_shape(
                        "m3",
                        "vss",
                        w1_lower.x0,
                        w1_lower.y0,
                        w1_lower.x1,
                        w1_lower.y1,
                        "",
                    )),
                    ..Default::default()
                },
                RowPin {
                    name: "r.X1.vss.1".to_string(),
                    shape: MessageField::some(make_shape(
                        "m3",
                        "vss",
                        w1_upper.x0,
                        w1_upper.y0,
                        w1_upper.x1,
                        w1_upper.y1,
                        "",
                    )),
                    ..Default::default()
                },
            ],
            ..Default::default()
        }),
        placed_rows: vec![PlacedRow {
            placements: vec![Placement {
                name: "X1".to_string(),
                cell: "stacked_leaf".to_string(),
                x: -475,
                y: 0,
                rotation: 0,
                mirror: false,
                ..Default::default()
            }],
            ..Default::default()
        }],
        ..Default::default()
    };
    let mut w1_drawing = Drawing {
        cell: Geometry {
            placements: vec![Placement {
                name: "X1".to_string(),
                cell: "stacked_leaf".to_string(),
                x: -475,
                y: 0,
                rotation: 0,
                mirror: false,
                ..Default::default()
            }],
            ..Default::default()
        },
        ..Default::default()
    };
    w1_drawing.rows.native = Some(draw_state::Native {
        rows: draw_rows::Object::Rows(Box::default()),
        placed: Some(w1_placed.encode_to_vec().into()),
    });
    let w1_expanded = Expanded {
        passed: vec![PassedPin {
            port: "vss".to_string(),
            contacts: vec!["r.X1.vss.0".to_string(), "r.X1.vss.1".to_string()],
            ..Default::default()
        }],
        ..Default::default()
    };
    let mut w1_inputs = make_inputs(tech, w1_pkg, Some(w1_sb), w1_children, vec![], None);
    let w1_said = draw_lowering::Said {
        block: "//test:stacked_w1",
        name: "stacked_w1.stk",
        path: std::ffi::OsStr::new("stacked_w1.stk"),
        script: false,
    };
    assert!(
        draw_lowering::applied::said(&mut w1_drawing, &w1_inputs, &w1_expanded, &w1_said).is_ok()
    );
    let (w1_checked, w1_fail) = draw_finishing::checked(&mut w1_drawing, &mut w1_inputs);
    assert!(w1_fail.is_none(), "{w1_fail:?}");
    assert!(w1_checked.refusal.is_none(), "{:?}", w1_checked.refusal);
    let (w1_tree, w1_raw_bindings) = extract_written_cells_and_bindings(&w1_checked);
    validate_drawing_bindings(&w1_raw_bindings, &w1_tree).expect("w1 raw validates");
    let w1_iface = physical_interface::normalize(&PhysicalInterface {
        format_version: physical_interface::FORMAT_VERSION,
        semantics_version: physical_interface::SEMANTICS_VERSION,
        identity: MessageField::some(InterfaceIdentity {
            target_label: "@@//test:stacked_w1".to_string(),
            pdk: pdk.clone(),
            pdk_rules_digest: pdk_digest,
            top_cell: "stacked_w1".to_string(),
            cell_fingerprint: physical_interface::top_cell_fingerprint(&w1_tree).unwrap(),
            ..Default::default()
        }),
        outline: MessageField::some(ProtoRect {
            x0: 3325,
            y0: 3800,
            x1: 3825,
            y1: 4600,
            ..Default::default()
        }),
        ports: vec![InterfacePort {
            name: "vss".to_string(),
            single_unnamed_site: true,
            sites: vec![Site {
                key: String::new(),
                layer: "m3".to_string(),
                region: MessageField::some(w1_site_reg.to_proto()),
                origins: vec![SiteOrigin {
                    instance: "X1".to_string(),
                    port: "vss".to_string(),
                    site_key: String::new(),
                    ..Default::default()
                }],
                ..Default::default()
            }],
            ..Default::default()
        }],
        ..Default::default()
    })
    .expect("normalize w1 iface");
    let w1_bound = bind_authored_sites_to_drawing_bindings(&w1_raw_bindings, &w1_iface, &w1_tree);
    validate_drawing_bindings(&w1_bound, &w1_tree).expect("w1 bound validates");
    let expected_w1_pts: BTreeSet<(i64, i64)> = BTreeSet::from([(3580, 4080), (3580, 4240)]);
    let w1_raw_pts: BTreeSet<(i64, i64)> = w1_raw_bindings
        .site_backings
        .iter()
        .filter(|sb| sb.port == "vss")
        .flat_map(|sb| sb.representative_points.iter().map(|ep| (ep.x_nm, ep.y_nm)))
        .collect();
    let w1_bound_pts: BTreeSet<(i64, i64)> = w1_bound
        .site_backings
        .iter()
        .find(|sb| sb.port == "vss" && sb.site_key.is_empty())
        .expect("w1 vss backing")
        .representative_points
        .iter()
        .map(|ep| (ep.x_nm, ep.y_nm))
        .collect();
    assert_eq!(w1_raw_pts, expected_w1_pts, "w1 raw extraction points");
    assert_eq!(w1_bound_pts, expected_w1_pts, "w1 bound extraction points");
}

#[test]
fn checked_pin_outside_declared_sites_omits_fictitious_unnamed_forwarded_copy() {
    use buffa::EnumValue;
    use cell_rust_proto::ledare::Library;
    use circuit_rust_proto::ledare::{Connection, Instance, Netlist, module};
    use physical_interface::drawing_bindings::bind_authored_sites_to_drawing_bindings;
    use physical_interface_rust_proto::ledare::{
        ContributionKind, InterfaceIdentity, InterfacePort, PhysicalInterface, Site, SiteOrigin,
    };

    let (tech0, pdk_digest) = load_tech("GF180MCUD");
    let pdk = tech0.pdk().name.clone();

    let lower_pin = Rect::new(3915, 3840, 4195, 4160);
    let upper_pin = Rect::new(3915, 4160, 4195, 4480);
    let upper_reg = Region::from_rects([upper_pin]).expect("upper region");

    let leaf_cell = Cell {
        name: "upper_only_leaf".to_string(),
        body: Some(cell::Body::Geometry(Box::new(Geometry {
            shapes: vec![
                make_shape(
                    "m3",
                    "vss",
                    lower_pin.x0,
                    lower_pin.y0,
                    lower_pin.x1,
                    lower_pin.y1,
                    "",
                ),
                make_shape(
                    "m3",
                    "vss",
                    upper_pin.x0,
                    upper_pin.y0,
                    upper_pin.x1,
                    upper_pin.y1,
                    "",
                ),
            ],
            pins: vec![
                make_pin(
                    "m3",
                    "vss",
                    lower_pin.x0,
                    lower_pin.y0,
                    lower_pin.x1,
                    lower_pin.y1,
                    "",
                ),
                make_pin(
                    "m3",
                    "vss",
                    upper_pin.x0,
                    upper_pin.y0,
                    upper_pin.x1,
                    upper_pin.y1,
                    "",
                ),
            ],
            ..Default::default()
        }))),
        ..Default::default()
    };
    let leaf_lib = Library {
        top: "upper_only_leaf".to_string(),
        pdk: pdk.clone(),
        cells: vec![leaf_cell],
        ..Default::default()
    };
    let leaf_bytes = leaf_lib.encode_to_vec();
    let leaf_tree = Tree::of(leaf_lib.clone(), leaf_bytes.clone()).expect("leaf tree");
    let leaf_iface = physical_interface::normalize(&PhysicalInterface {
        format_version: physical_interface::FORMAT_VERSION,
        semantics_version: physical_interface::SEMANTICS_VERSION,
        identity: MessageField::some(InterfaceIdentity {
            target_label: "@@//test:upper_only_leaf".to_string(),
            pdk: pdk.clone(),
            pdk_rules_digest: pdk_digest.clone(),
            top_cell: "upper_only_leaf".to_string(),
            cell_fingerprint: physical_interface::top_cell_fingerprint(&leaf_tree).unwrap(),
            ..Default::default()
        }),
        outline: MessageField::some(ProtoRect {
            x0: 3800,
            y0: 3800,
            x1: 4300,
            y1: 4600,
            ..Default::default()
        }),
        ports: vec![InterfacePort {
            name: "vss".to_string(),
            single_unnamed_site: false,
            sites: vec![Site {
                key: "upper".to_string(),
                layer: "m3".to_string(),
                region: MessageField::some(upper_reg.to_proto()),
                ..Default::default()
            }],
            ..Default::default()
        }],
        ..Default::default()
    })
    .expect("normalize upper_only leaf iface");
    let leaf_expected = expected_identity_of(&leaf_iface).expect("leaf expected");

    let tf = Transform::checked(-475, 0, 0, false).expect("tf");
    let w_lower = tf.rect(&lower_pin);
    let w_upper = tf.rect(&upper_pin);
    let w_upper_reg = upper_reg.transform(&tf).expect("w upper region");

    for (case_name, child_checked) in [
        ("checked_child_upper_only", true),
        ("unchecked_child_checked_parent_upper_only", false),
    ] {
        let (tech_case, _) = load_tech("GF180MCUD");
        let leaf_mod = Module {
            name: "upper_only_leaf".to_string(),
            ports: vec![Port {
                name: "vss".to_string(),
                ..Default::default()
            }],
            ..Default::default()
        };
        let w_mod = Module {
            name: "upper_only_w".to_string(),
            ports: vec![Port {
                name: "vss".to_string(),
                ..Default::default()
            }],
            body: Some(module::Body::Netlist(Box::new(Netlist {
                nets: vec!["vss".to_string()],
                instances: vec![Instance {
                    name: "X1".to_string(),
                    module: "upper_only_leaf".to_string(),
                    connections: vec![Connection {
                        port: "vss".to_string(),
                        net: "vss".to_string(),
                        ..Default::default()
                    }],
                    ..Default::default()
                }],
                ..Default::default()
            }))),
            ..Default::default()
        };
        let w_pkg = Package {
            top: "upper_only_w".to_string(),
            modules: vec![w_mod, leaf_mod],
            ..Default::default()
        };
        let w_sb = SchematicBindings {
            module: "upper_only_w".to_string(),
            instances: vec![InstanceBinding {
                name: "X1".to_string(),
                child_field: "leaf".to_string(),
                ..Default::default()
            }],
            ..Default::default()
        };
        let mut w_children = Children::new([Child::with_binding(
            leaf_lib.clone(),
            leaf_bytes.clone(),
            "@@//test:upper_only_leaf's layout".to_string(),
            ChildBinding {
                field: "leaf".to_string(),
                target_label: "@@//test:upper_only_leaf".to_string(),
                interface: if child_checked {
                    Some(leaf_iface.clone())
                } else {
                    None
                },
                expected: if child_checked {
                    Some(leaf_expected.clone())
                } else {
                    None
                },
            },
        )]);
        w_children.set_pdk_rules_digest(pdk_digest.clone());
        let w_placed = Placed {
            rows: MessageField::some(Rows {
                rows: vec![Row {
                    name: "r".to_string(),
                    contacts: vec![
                        Contact {
                            name: "r.X1.vss.0".to_string(),
                            shape: MessageField::some(make_shape(
                                "m3", "vss", w_lower.x0, w_lower.y0, w_lower.x1, w_lower.y1, "",
                            )),
                            kind: EnumValue::from(contact::Kind::TERMINAL),
                            device: "X1".to_string(),
                            terminal: "vss".to_string(),
                            ..Default::default()
                        },
                        Contact {
                            name: "r.X1.vss.1".to_string(),
                            shape: MessageField::some(make_shape(
                                "m3", "vss", w_upper.x0, w_upper.y0, w_upper.x1, w_upper.y1, "",
                            )),
                            kind: EnumValue::from(contact::Kind::TERMINAL),
                            device: "X1".to_string(),
                            terminal: "vss".to_string(),
                            ..Default::default()
                        },
                    ],
                    ..Default::default()
                }],
                pins: vec![
                    RowPin {
                        name: "r.X1.vss.0".to_string(),
                        shape: MessageField::some(make_shape(
                            "m3", "vss", w_lower.x0, w_lower.y0, w_lower.x1, w_lower.y1, "",
                        )),
                        ..Default::default()
                    },
                    RowPin {
                        name: "r.X1.vss.1".to_string(),
                        shape: MessageField::some(make_shape(
                            "m3", "vss", w_upper.x0, w_upper.y0, w_upper.x1, w_upper.y1, "",
                        )),
                        ..Default::default()
                    },
                ],
                ..Default::default()
            }),
            placed_rows: vec![PlacedRow {
                placements: vec![Placement {
                    name: "X1".to_string(),
                    cell: "upper_only_leaf".to_string(),
                    x: -475,
                    y: 0,
                    rotation: 0,
                    mirror: false,
                    ..Default::default()
                }],
                ..Default::default()
            }],
            ..Default::default()
        };
        let mut w_drawing = Drawing {
            cell: Geometry {
                placements: vec![Placement {
                    name: "X1".to_string(),
                    cell: "upper_only_leaf".to_string(),
                    x: -475,
                    y: 0,
                    rotation: 0,
                    mirror: false,
                    ..Default::default()
                }],
                ..Default::default()
            },
            ..Default::default()
        };
        w_drawing.rows.native = Some(draw_state::Native {
            rows: draw_rows::Object::Rows(Box::default()),
            placed: Some(w_placed.encode_to_vec().into()),
        });
        let w_expanded = Expanded {
            passed: vec![PassedPin {
                port: "vss".to_string(),
                contacts: vec!["r.X1.vss.0".to_string(), "r.X1.vss.1".to_string()],
                ..Default::default()
            }],
            ..Default::default()
        };
        let mut w_inputs = make_inputs(tech_case, w_pkg, Some(w_sb), w_children, vec![], None);
        let w_said = draw_lowering::Said {
            block: "//test:upper_only_w",
            name: "upper_only_w.stk",
            path: std::ffi::OsStr::new("upper_only_w.stk"),
            script: false,
        };
        assert!(
            draw_lowering::applied::said(&mut w_drawing, &w_inputs, &w_expanded, &w_said).is_ok()
        );
        let (w_checked, w_fail) = draw_finishing::checked(&mut w_drawing, &mut w_inputs);
        assert!(w_fail.is_none(), "{case_name}: {w_fail:?}");
        assert!(
            w_checked.refusal.is_none(),
            "{case_name}: {:?}",
            w_checked.refusal
        );
        let (w_tree, w_raw) = extract_written_cells_and_bindings(&w_checked);
        validate_drawing_bindings(&w_raw, &w_tree).expect("raw validates");

        // Both physical copied shapes stay recorded in run_contributions & layer_ownership.
        let fwd_contribs = w_raw
            .run_contributions
            .iter()
            .filter(|rc| rc.kind == EnumValue::from(ContributionKind::CONTRIBUTION_FORWARDED_COPY))
            .count();
        assert_eq!(
            fwd_contribs, 2,
            "{case_name}: both physical pin copies keep RunContribution"
        );
        let fwd_owners = w_raw
            .layer_ownership
            .iter()
            .filter(|lo| lo.owner_id == "X1.vss")
            .count();
        assert_eq!(
            fwd_owners, 2,
            "{case_name}: both physical pin copies keep LayerOwnership"
        );

        if child_checked {
            // Checked child exposes ONLY `upper`: raw forwarded_copies must not
            // fabricate an unnamed `child_site_key = ""` entry for the lower pin.
            assert_eq!(
                w_raw.forwarded_copies.len(),
                1,
                "{case_name}: raw forwarded_copies must exclude unattributed lower pin: {:?}",
                w_raw.forwarded_copies
            );
            assert_eq!(w_raw.forwarded_copies[0].child_site_key, "upper");
        }

        let parent_iface = physical_interface::normalize(&PhysicalInterface {
            format_version: physical_interface::FORMAT_VERSION,
            semantics_version: physical_interface::SEMANTICS_VERSION,
            identity: MessageField::some(InterfaceIdentity {
                target_label: "@@//test:upper_only_w".to_string(),
                pdk: pdk.clone(),
                pdk_rules_digest: pdk_digest.clone(),
                top_cell: "upper_only_w".to_string(),
                cell_fingerprint: physical_interface::top_cell_fingerprint(&w_tree).unwrap(),
                ..Default::default()
            }),
            outline: MessageField::some(ProtoRect {
                x0: 3325,
                y0: 3800,
                x1: 3825,
                y1: 4600,
                ..Default::default()
            }),
            ports: vec![InterfacePort {
                name: "vss".to_string(),
                single_unnamed_site: false,
                sites: vec![Site {
                    key: "upper".to_string(),
                    layer: "m3".to_string(),
                    region: MessageField::some(w_upper_reg.to_proto()),
                    origins: if child_checked {
                        vec![SiteOrigin {
                            instance: "X1".to_string(),
                            port: "vss".to_string(),
                            site_key: "upper".to_string(),
                            ..Default::default()
                        }]
                    } else {
                        vec![]
                    },
                    ..Default::default()
                }],
                ..Default::default()
            }],
            ..Default::default()
        })
        .expect("normalize parent iface");
        let w_bound = bind_authored_sites_to_drawing_bindings(&w_raw, &parent_iface, &w_tree);
        validate_drawing_bindings(&w_bound, &w_tree).expect("bound validates");
        assert_eq!(
            w_bound.forwarded_copies.len(),
            1,
            "{case_name}: bound forwarded_copies must retain only declared upper site: {:?}",
            w_bound.forwarded_copies
        );
        assert_eq!(w_bound.forwarded_copies[0].parent_site_key, "upper");
        if child_checked {
            assert_eq!(w_bound.forwarded_copies[0].child_site_key, "upper");
        }
    }
}

#[test]
fn private_subcell_flattening_preserves_unattributed_copied_pin_with_overlapping_via_pad() {
    use buffa::EnumValue;
    use cell_rust_proto::ledare::Library;
    use circuit_rust_proto::ledare::{Connection, Instance, Netlist, module};
    use draw_rows::provenance::RowShapeKind;
    use physical_interface::drawing_bindings::{
        bind_authored_sites_to_drawing_bindings, merge_drawing_bindings,
    };
    use physical_interface_rust_proto::ledare::{
        FlattenedSubcell, InterfaceIdentity, InterfacePort, PhysicalInterface, Site,
    };

    let (tech_inner, pdk_digest) = load_tech("GF180MCUD");
    let pdk = tech_inner.pdk().name.clone();

    // Checked child exposes ONLY an M1 `vss` site (`rail`); its physical M3
    // `vss` pin lies outside every declared site (connected to M1 via M2/vias
    // inside the leaf so net `vss` forms a single connected component).
    let m1_rail = Rect::new(3915, 40, 4195, 1000);
    let m3_pin = Rect::new(3915, 40, 4195, 3645);
    let m1_reg = Region::from_rects([m1_rail]).expect("m1 region");

    let leaf_lib = Library {
        top: "m1_only_leaf".to_string(),
        pdk: pdk.clone(),
        cells: vec![Cell {
            name: "m1_only_leaf".to_string(),
            body: Some(cell::Body::Geometry(Box::new(Geometry {
                shapes: vec![
                    make_shape(
                        "m1", "vss", m1_rail.x0, m1_rail.y0, m1_rail.x1, m1_rail.y1, "",
                    ),
                    make_shape("via1", "vss", 3955, 100, 4155, 300, ""),
                    make_shape(
                        "m2", "vss", m1_rail.x0, m1_rail.y0, m1_rail.x1, m1_rail.y1, "",
                    ),
                    make_shape("via2", "vss", 3955, 100, 4155, 300, ""),
                    make_shape("m3", "vss", m3_pin.x0, m3_pin.y0, m3_pin.x1, m3_pin.y1, ""),
                ],
                pins: vec![
                    make_pin(
                        "m1", "vss", m1_rail.x0, m1_rail.y0, m1_rail.x1, m1_rail.y1, "",
                    ),
                    make_pin("m3", "vss", m3_pin.x0, m3_pin.y0, m3_pin.x1, m3_pin.y1, ""),
                ],
                ..Default::default()
            }))),
            ..Default::default()
        }],
        ..Default::default()
    };
    let leaf_bytes = leaf_lib.encode_to_vec();
    let leaf_tree = Tree::of(leaf_lib.clone(), leaf_bytes.clone()).expect("leaf tree");
    let leaf_iface = physical_interface::normalize(&PhysicalInterface {
        format_version: FORMAT_VERSION,
        semantics_version: SEMANTICS_VERSION,
        identity: MessageField::some(InterfaceIdentity {
            target_label: "@@//test:m1_only_leaf".to_string(),
            pdk: pdk.clone(),
            pdk_rules_digest: pdk_digest.clone(),
            top_cell: "m1_only_leaf".to_string(),
            cell_fingerprint: physical_interface::top_cell_fingerprint(&leaf_tree).unwrap(),
            ..Default::default()
        }),
        outline: MessageField::some(ProtoRect {
            x0: 0,
            y0: 0,
            x1: 4200,
            y1: 3700,
            ..Default::default()
        }),
        ports: vec![InterfacePort {
            name: "vss".to_string(),
            single_unnamed_site: false,
            sites: vec![Site {
                key: "rail".to_string(),
                layer: "m1".to_string(),
                region: MessageField::some(m1_reg.to_proto()),
                ..Default::default()
            }],
            ..Default::default()
        }],
        ..Default::default()
    })
    .expect("normalize leaf iface");
    let leaf_expected = expected_identity_of(&leaf_iface).expect("leaf expected");

    // Private subcell `inner` places `X1`, copies its M3 pin (outside every
    // declared site on `m1_only_leaf`), AND draws an overlapping local M3 via
    // pad on that same pin.
    let inner_pkg = Package {
        top: "inner_sub".to_string(),
        modules: vec![
            Module {
                name: "inner_sub".to_string(),
                ports: vec![Port {
                    name: "vss".to_string(),
                    ..Default::default()
                }],
                body: Some(module::Body::Netlist(Box::new(Netlist {
                    nets: vec!["vss".to_string()],
                    instances: vec![Instance {
                        name: "X1".to_string(),
                        module: "m1_only_leaf".to_string(),
                        connections: vec![Connection {
                            port: "vss".to_string(),
                            net: "vss".to_string(),
                            ..Default::default()
                        }],
                        ..Default::default()
                    }],
                    ..Default::default()
                }))),
                ..Default::default()
            },
            Module {
                name: "m1_only_leaf".to_string(),
                ports: vec![Port {
                    name: "vss".to_string(),
                    ..Default::default()
                }],
                ..Default::default()
            },
        ],
        ..Default::default()
    };
    let inner_sb = SchematicBindings {
        module: "inner_sub".to_string(),
        instances: vec![InstanceBinding {
            name: "X1".to_string(),
            child_field: "leaf".to_string(),
            ..Default::default()
        }],
        ..Default::default()
    };
    let mut inner_children = Children::new([Child::with_binding(
        leaf_lib.clone(),
        leaf_bytes.clone(),
        "@@//test:m1_only_leaf's layout".to_string(),
        ChildBinding {
            field: "leaf".to_string(),
            target_label: "@@//test:m1_only_leaf".to_string(),
            interface: Some(leaf_iface.clone()),
            expected: Some(leaf_expected.clone()),
        },
    )]);
    inner_children.set_pdk_rules_digest(pdk_digest.clone());
    let inner_placed = Placed {
        rows: MessageField::some(Rows {
            rows: vec![Row {
                name: "r".to_string(),
                contacts: vec![Contact {
                    name: "r.X1.vss".to_string(),
                    shape: MessageField::some(make_shape(
                        "m3", "vss", m3_pin.x0, m3_pin.y0, m3_pin.x1, m3_pin.y1, "",
                    )),
                    kind: EnumValue::from(contact::Kind::TERMINAL),
                    device: "X1".to_string(),
                    terminal: "vss".to_string(),
                    ..Default::default()
                }],
                ..Default::default()
            }],
            pins: vec![RowPin {
                name: "r.X1.vss".to_string(),
                shape: MessageField::some(make_shape(
                    "m3", "vss", m3_pin.x0, m3_pin.y0, m3_pin.x1, m3_pin.y1, "",
                )),
                ..Default::default()
            }],
            ..Default::default()
        }),
        placed_rows: vec![PlacedRow {
            placements: vec![Placement {
                name: "X1".to_string(),
                cell: "m1_only_leaf".to_string(),
                ..Default::default()
            }],
            ..Default::default()
        }],
        ..Default::default()
    };
    let mut inner_drawing = Drawing {
        cell: Geometry {
            placements: vec![Placement {
                name: "X1".to_string(),
                cell: "m1_only_leaf".to_string(),
                ..Default::default()
            }],
            ..Default::default()
        },
        ..Default::default()
    };
    inner_drawing.rows.native = Some(draw_state::Native {
        rows: draw_rows::Object::Rows(Box::default()),
        placed: Some(inner_placed.encode_to_vec().into()),
    });
    let inner_expanded = Expanded {
        passed: vec![PassedPin {
            port: "vss".to_string(),
            contacts: vec!["r.X1.vss".to_string()],
            ..Default::default()
        }],
        ..Default::default()
    };
    let mut inner_inputs = make_inputs(
        tech_inner,
        inner_pkg,
        Some(inner_sb),
        inner_children,
        vec![],
        None,
    );
    let inner_said = draw_lowering::Said {
        block: "//test:inner_sub",
        name: "inner_sub.stk",
        path: std::ffi::OsStr::new("inner_sub.stk"),
        script: false,
    };
    assert!(
        draw_lowering::applied::said(
            &mut inner_drawing,
            &inner_inputs,
            &inner_expanded,
            &inner_said
        )
        .is_ok()
    );
    // Add an overlapping local M3 via pad on the same copied M3 pin.
    let via_pad_rect = Rect::new(3915, 1000, 4195, 1400);
    let pad_shape_idx = u32::try_from(inner_drawing.cell.shapes.len()).unwrap();
    inner_drawing.cell.shapes.push(make_shape(
        "m3",
        "vss",
        via_pad_rect.x0,
        via_pad_rect.y0,
        via_pad_rect.x1,
        via_pad_rect.y1,
        "",
    ));
    inner_drawing.provenance.record_row_shape(
        pad_shape_idx,
        "",
        "via_pad",
        "m3",
        "vss",
        &via_pad_rect,
        RowShapeKind::ViaPad,
        "via2_pad",
        true,
        true,
    );
    let (inner_checked, inner_fail) =
        draw_finishing::checked(&mut inner_drawing, &mut inner_inputs);
    assert!(inner_fail.is_none(), "{inner_fail:?}");
    assert!(
        inner_checked.refusal.is_none(),
        "{:?}",
        inner_checked.refusal
    );
    let (inner_tree, inner_bindings) = extract_written_cells_and_bindings(&inner_checked);
    validate_drawing_bindings(&inner_bindings, &inner_tree).expect("inner validates");
    assert!(
        inner_bindings.forwarded_copies.is_empty(),
        "inner must emit zero forwarded_copies for unattributed M3 pin: {:?}",
        inner_bindings.forwarded_copies
    );
    assert_eq!(
        inner_bindings.unattributed_copied_pins,
        vec![0],
        "inner must record copied M3 pin 0 in unattributed_copied_pins"
    );
    let inner_ep = &inner_bindings
        .site_backings
        .iter()
        .find(|sb| sb.port == "vss")
        .expect("inner vss backing")
        .representative_points[0];
    assert_eq!(
        (inner_ep.x_nm, inner_ep.y_nm),
        (4055, 1842),
        "inner unattributed odd-height M3 pin extraction point"
    );

    // Outer cell flattens `inner` rotated 180 degrees at (5000, 4000) and
    // forwards its odd-height M3 pin (`child_pin_index = Some(0)`). Merging
    // must propagate `unattributed_copied_pins`, emit zero fabricated
    // `inner.vss` `ForwardedCopy` entries despite the overlapping via pad, AND
    // preserve the exact transformed extraction point `(945, 2158)` (not the
    // 1 nm-shifted recomputed midpoint `(945, 2157)`).
    let tf = Transform::checked(5000, 4000, 180, false).unwrap();
    let moved_m3 = tf.rect(&m3_pin);
    let moved_pad = tf.rect(&via_pad_rect);
    let (tech_top, _) = load_tech("GF180MCUD");
    let top_pkg = Package {
        top: "top_wrap".to_string(),
        modules: vec![
            Module {
                name: "top_wrap".to_string(),
                ports: vec![Port {
                    name: "vss".to_string(),
                    ..Default::default()
                }],
                body: Some(module::Body::Netlist(Box::new(Netlist {
                    nets: vec!["vss".to_string()],
                    instances: vec![Instance {
                        name: "X1".to_string(),
                        module: "m1_only_leaf".to_string(),
                        connections: vec![Connection {
                            port: "vss".to_string(),
                            net: "vss".to_string(),
                            ..Default::default()
                        }],
                        ..Default::default()
                    }],
                    ..Default::default()
                }))),
                ..Default::default()
            },
            Module {
                name: "m1_only_leaf".to_string(),
                ports: vec![Port {
                    name: "vss".to_string(),
                    ..Default::default()
                }],
                ..Default::default()
            },
        ],
        ..Default::default()
    };
    let top_sb = SchematicBindings {
        module: "top_wrap".to_string(),
        instances: vec![InstanceBinding {
            name: "X1".to_string(),
            child_field: "leaf".to_string(),
            ..Default::default()
        }],
        ..Default::default()
    };
    let mut top_children = Children::new([Child::with_binding(
        leaf_lib,
        leaf_bytes,
        "@@//test:m1_only_leaf's layout".to_string(),
        ChildBinding {
            field: "leaf".to_string(),
            target_label: "@@//test:m1_only_leaf".to_string(),
            interface: Some(leaf_iface),
            expected: Some(leaf_expected),
        },
    )]);
    top_children.set_pdk_rules_digest(pdk_digest.clone());
    let mut top_inputs = make_inputs(tech_top, top_pkg, Some(top_sb), top_children, vec![], None);
    let mut top_drawing = Drawing {
        cell: Geometry {
            placements: vec![Placement {
                name: "X1".to_string(),
                cell: "m1_only_leaf".to_string(),
                x: tf.x,
                y: tf.y,
                rotation: tf.rotation,
                mirror: tf.mirror,
                ..Default::default()
            }],
            shapes: vec![
                make_shape(
                    "m3",
                    "vss",
                    moved_m3.x0,
                    moved_m3.y0,
                    moved_m3.x1,
                    moved_m3.y1,
                    "X1",
                ),
                make_shape(
                    "m3",
                    "vss",
                    moved_pad.x0,
                    moved_pad.y0,
                    moved_pad.x1,
                    moved_pad.y1,
                    "inner",
                ),
            ],
            pins: vec![make_pin(
                "m3",
                "vss",
                moved_m3.x0,
                moved_m3.y0,
                moved_m3.x1,
                moved_m3.y1,
                "X1",
            )],
            ..Default::default()
        },
        ..Default::default()
    };
    top_drawing
        .provenance
        .record_flattened_subcell(FlattenedSubcell {
            instance: "inner".to_string(),
            subcell_name: "inner_sub".to_string(),
            x: tf.x,
            y: tf.y,
            rotation: tf.rotation,
            mirror: tf.mirror,
            shape_offset: 0,
            shape_count: 2,
            block_instances: vec!["X1".to_string()],
            ..Default::default()
        });
    top_drawing.provenance.record_forwarded_copy(
        0,
        0,
        "X1",
        "inner",
        "vss",
        "vss",
        "m3",
        &moved_m3,
        &[draw_rows::provenance::ForwardedSite {
            child_site_key: String::new(),
            rect: moved_m3,
            region: Region::from_rects([moved_m3]).ok(),
            representative_points: Vec::new(),
            child_pin_index: Some(0),
        }],
    );
    let (top_checked, top_fail) = draw_finishing::checked(&mut top_drawing, &mut top_inputs);
    assert!(top_fail.is_none(), "{top_fail:?}");
    assert!(top_checked.refusal.is_none(), "{:?}", top_checked.refusal);
    let (top_tree, mut top_local) = extract_written_raw_cells_and_bindings(&top_checked);
    // `X1` originates inside the flattened `inner` subcell (carried in
    // `inner_bindings.instances` and merged below).
    top_local.instances.clear();
    let top_merged = merge_drawing_bindings(&top_local, top_tree.geometry(0), &|depth, name| {
        assert_eq!(depth, 0);
        assert_eq!(name, "inner_sub");
        Ok(inner_bindings.clone())
    })
    .expect("merge top");
    validate_drawing_bindings(&top_merged, &top_tree).expect("top merged validates");
    assert!(
        top_merged.forwarded_copies.is_empty(),
        "merged outer must not fabricate inner.vss forwarded_copies despite overlapping via pad: {:?}",
        top_merged.forwarded_copies
    );
    assert_eq!(
        top_merged.unattributed_copied_pins,
        vec![0],
        "merged outer must propagate unattributed_copied_pins for deeper flattening"
    );
    let merged_ep = &top_merged
        .site_backings
        .iter()
        .find(|sb| sb.port == "vss")
        .expect("top merged vss backing")
        .representative_points[0];
    assert_eq!(
        (merged_ep.x_nm, merged_ep.y_nm),
        (945, 2158),
        "merged outer must transform unattributed copied pin extraction point with 0 nm error"
    );

    // Binding the identical M3 rectangle as an authored site on `top_wrap`
    // must agree on `(945, 2158)`.
    let moved_m3_reg = Region::from_rects([moved_m3]).expect("moved m3 region");
    let top_iface = physical_interface::normalize(&PhysicalInterface {
        format_version: FORMAT_VERSION,
        semantics_version: SEMANTICS_VERSION,
        identity: MessageField::some(InterfaceIdentity {
            target_label: "@@//test:top_wrap".to_string(),
            pdk,
            pdk_rules_digest: pdk_digest,
            top_cell: "top_wrap".to_string(),
            cell_fingerprint: physical_interface::top_cell_fingerprint(&top_tree).unwrap(),
            ..Default::default()
        }),
        outline: MessageField::some(ProtoRect {
            x0: 0,
            y0: 0,
            x1: 5000,
            y1: 4000,
            ..Default::default()
        }),
        ports: vec![InterfacePort {
            name: "vss".to_string(),
            single_unnamed_site: true,
            sites: vec![Site {
                key: String::new(),
                layer: "m3".to_string(),
                region: MessageField::some(moved_m3_reg.to_proto()),
                ..Default::default()
            }],
            ..Default::default()
        }],
        ..Default::default()
    })
    .expect("normalize top iface");
    let top_bound = bind_authored_sites_to_drawing_bindings(&top_merged, &top_iface, &top_tree);
    validate_drawing_bindings(&top_bound, &top_tree).expect("top bound validates");
    let bound_ep = &top_bound
        .site_backings
        .iter()
        .find(|sb| sb.port == "vss")
        .expect("top bound vss backing")
        .representative_points[0];
    assert_eq!(
        (bound_ep.x_nm, bound_ep.y_nm),
        (945, 2158),
        "bound authored site must match merged extraction point with 0 nm discrepancy"
    );
}

#[test]
fn private_subcell_flattening_does_not_leak_boundary_representative_points_across_adjacent_sites() {
    use buffa::MessageField;
    use cell_rust_proto::ledare::Library;
    use physical_interface::drawing_bindings::merge_drawing_bindings;
    use physical_interface_rust_proto::ledare::{
        DrawingBindings, FlattenedSubcell, ForwardedCopy, InterfaceIdentity, SiteBacking, SitePoint,
    };

    // Two adjacent named sites sharing the horizontal boundary y = 2000 on one
    // forwarded pin: `south` = [3915, 4195] x [40, 2000] (midpoint (4055, 1020))
    // and `north` = [3915, 4195] x [2000, 2001] (1 nm tall, extraction point
    // (4055, 2000) lies on the shared boundary y = 2000).
    let full_pin = Rect::new(3915, 40, 4195, 3645);
    let south_rect = Rect::new(3915, 40, 4195, 2000);
    let north_rect = Rect::new(3915, 2000, 4195, 2001);
    let south_reg = Region::from_rects([south_rect]).unwrap();
    let north_reg = Region::from_rects([north_rect]).unwrap();
    let proto_r = |r: Rect| {
        MessageField::some(ProtoRect {
            x0: r.x0,
            y0: r.y0,
            x1: r.x1,
            y1: r.y1,
            ..Default::default()
        })
    };

    // Private `inner` holds both forwarded slices on pin 0 (`X1.vss` `south`
    // and `north`), each with exactly one extraction point.
    let inner_bindings = DrawingBindings {
        format_version: FORMAT_VERSION,
        identity: MessageField::some(InterfaceIdentity {
            top_cell: "inner_adj".to_string(),
            pdk: "gf180mcuD".to_string(),
            ..Default::default()
        }),
        forwarded_copies: vec![
            ForwardedCopy {
                scope: "X1".to_string(),
                instance: "X1".to_string(),
                child_port: "vss".to_string(),
                child_site_key: "north".to_string(),
                parent_port: "vss".to_string(),
                parent_site_key: String::new(),
                layer: "m3".to_string(),
                rect: proto_r(north_rect),
                region: MessageField::some(north_reg.to_proto()),
                pin_index: 0,
                ..Default::default()
            },
            ForwardedCopy {
                scope: "X1".to_string(),
                instance: "X1".to_string(),
                child_port: "vss".to_string(),
                child_site_key: "south".to_string(),
                parent_port: "vss".to_string(),
                parent_site_key: String::new(),
                layer: "m3".to_string(),
                rect: proto_r(south_rect),
                region: MessageField::some(south_reg.to_proto()),
                pin_index: 0,
                ..Default::default()
            },
        ],
        site_backings: vec![
            SiteBacking {
                port: "vss".to_string(),
                site_key: "north".to_string(),
                pin_indices: vec![0],
                pin_shape_ordinals: vec![0],
                layer: "m3".to_string(),
                region: MessageField::some(north_reg.to_proto()),
                representative_points: vec![SitePoint {
                    layer: "m3".to_string(),
                    x_nm: 4055,
                    y_nm: 2000,
                    ..Default::default()
                }],
                ..Default::default()
            },
            SiteBacking {
                port: "vss".to_string(),
                site_key: "south".to_string(),
                pin_indices: vec![0],
                pin_shape_ordinals: vec![0],
                layer: "m3".to_string(),
                region: MessageField::some(south_reg.to_proto()),
                representative_points: vec![SitePoint {
                    layer: "m3".to_string(),
                    x_nm: 4055,
                    y_nm: 1020,
                    ..Default::default()
                }],
                ..Default::default()
            },
        ],
        ..Default::default()
    };

    // Flatten `inner` both unmirrored and mirrored horizontally (matching
    // `paired_wrapped`'s (-3810, 160, 180, mirror=true) placement).
    let cases = [
        (
            "identity_shift",
            Transform::checked(0, 160, 0, false).unwrap(),
            (4055, 2160),
            (4055, 1180),
        ),
        (
            "mirrored",
            Transform::checked(-3810, 160, 180, true).unwrap(),
            (-7865, 2160),
            (-7865, 1180),
        ),
    ];

    for (case_name, tf, expected_north, expected_south) in cases {
        let moved_pin = tf.rect(&full_pin);
        let top_geom = Geometry {
            shapes: vec![make_shape(
                "m3",
                "vss",
                moved_pin.x0,
                moved_pin.y0,
                moved_pin.x1,
                moved_pin.y1,
                "X1",
            )],
            pins: vec![make_pin(
                "m3",
                "vss",
                moved_pin.x0,
                moved_pin.y0,
                moved_pin.x1,
                moved_pin.y1,
                "X1",
            )],
            ..Default::default()
        };
        let top_lib = Library {
            top: "top_adj".to_string(),
            pdk: "gf180mcuD".to_string(),
            cells: vec![Cell {
                name: "top_adj".to_string(),
                body: Some(cell::Body::Geometry(Box::new(top_geom.clone()))),
                ..Default::default()
            }],
            ..Default::default()
        };
        let top_bytes = top_lib.encode_to_vec();
        let top_tree = Tree::of(top_lib, top_bytes).expect("top tree");
        let top_local = DrawingBindings {
            format_version: FORMAT_VERSION,
            identity: MessageField::some(InterfaceIdentity {
                top_cell: "top_adj".to_string(),
                pdk: "gf180mcuD".to_string(),
                ..Default::default()
            }),
            forwarded_copies: vec![ForwardedCopy {
                scope: "X1".to_string(),
                instance: "inner".to_string(),
                child_port: "vss".to_string(),
                child_site_key: String::new(),
                parent_port: "vss".to_string(),
                parent_site_key: String::new(),
                layer: "m3".to_string(),
                rect: proto_r(moved_pin),
                region: MessageField::some(Region::from_rects([moved_pin]).unwrap().to_proto()),
                pin_index: 0,
                child_pin_index: Some(0),
                ..Default::default()
            }],
            flattened_subcells: vec![FlattenedSubcell {
                instance: "inner".to_string(),
                subcell_name: "inner_adj".to_string(),
                x: tf.x,
                y: tf.y,
                rotation: tf.rotation,
                mirror: tf.mirror,
                shape_offset: 0,
                shape_count: 1,
                block_instances: vec!["X1".to_string()],
                ..Default::default()
            }],
            ..Default::default()
        };

        let merged = merge_drawing_bindings(&top_local, &top_geom, &|depth, name| {
            assert_eq!(depth, 0);
            assert_eq!(name, "inner_adj");
            Ok(inner_bindings.clone())
        })
        .expect("merge adjacent sites");
        validate_drawing_bindings(&merged, &top_tree).expect("merged validates");

        let north_sb = merged
            .site_backings
            .iter()
            .find(|sb| sb.port == "vss" && sb.site_key == "north")
            .expect("north site backing");
        let south_sb = merged
            .site_backings
            .iter()
            .find(|sb| sb.port == "vss" && sb.site_key == "south")
            .expect("south site backing");

        let north_pts: Vec<(i64, i64)> = north_sb
            .representative_points
            .iter()
            .map(|ep| (ep.x_nm, ep.y_nm))
            .collect();
        let south_pts: Vec<(i64, i64)> = south_sb
            .representative_points
            .iter()
            .map(|ep| (ep.x_nm, ep.y_nm))
            .collect();

        assert_eq!(
            north_pts,
            vec![expected_north],
            "{case_name}: north must keep only its own extraction point"
        );
        assert_eq!(
            south_pts,
            vec![expected_south],
            "{case_name}: south must not absorb north's boundary extraction point"
        );
    }
}

#[test]
fn legacy_pass_through_copies_exact_canonical_slabs_of_checked_l_site_without_notch() {
    let (tech, pdk_digest) = load_tech("GF180MCUD");
    let leg = Rect::new(3915, 200, 4000, 3805);
    let foot = Rect::new(4000, 200, 4195, 600);
    let notch = Rect::new(4000, 600, 4195, 3805);
    let bbox = Rect::new(3915, 200, 4195, 3805);
    let l_region = Region::from_rects([leg, foot]).unwrap();
    assert_eq!(l_region.slabs().len(), 2);

    let child_lib = Library {
        top: "l_child".to_string(),
        pdk: "gf180mcuD".to_string(),
        cells: vec![Cell {
            name: "l_child".to_string(),
            body: Some(cell::Body::Geometry(Box::new(Geometry {
                shapes: vec![
                    make_shape("m3", "vss", leg.x0, leg.y0, leg.x1, leg.y1, ""),
                    make_shape("m3", "vss", foot.x0, foot.y0, foot.x1, foot.y1, ""),
                ],
                pins: vec![
                    Pin {
                        net: "vss".to_string(),
                        layer: "m3".to_string(),
                        rect: MessageField::some(ProtoRect {
                            x0: leg.x0,
                            y0: leg.y0,
                            x1: leg.x1,
                            y1: leg.y1,
                            ..Default::default()
                        }),
                        ..Default::default()
                    },
                    Pin {
                        net: "vss".to_string(),
                        layer: "m3".to_string(),
                        rect: MessageField::some(ProtoRect {
                            x0: foot.x0,
                            y0: foot.y0,
                            x1: foot.x1,
                            y1: foot.y1,
                            ..Default::default()
                        }),
                        ..Default::default()
                    },
                ],
                ..Default::default()
            }))),
            ..Default::default()
        }],
        ..Default::default()
    };
    let child_bytes = child_lib.encode_to_vec();
    let child_tree = Tree::read(child_bytes.clone()).unwrap();
    let child_fp = physical_interface::top_cell_fingerprint(&child_tree).unwrap();
    let iface = PhysicalInterface {
        format_version: FORMAT_VERSION,
        semantics_version: SEMANTICS_VERSION,
        identity: MessageField::some(InterfaceIdentity {
            target_label: "@@//pkg:l_child".to_string(),
            pdk: "gf180mcuD".to_string(),
            pdk_rules_digest: pdk_digest.clone(),
            circuit_digest: "c".to_string(),
            top_cell: "l_child".to_string(),
            cell_fingerprint: child_fp,
            declarations_digest: "d".to_string(),
            unchecked: false,
            ..Default::default()
        }),
        outline: MessageField::some(ProtoRect {
            x0: 0,
            y0: 0,
            x1: 4200,
            y1: 3900,
            ..Default::default()
        }),
        ports: vec![InterfacePort {
            name: "vss".to_string(),
            single_unnamed_site: true,
            sites: vec![Site {
                key: String::new(),
                layer: "m3".to_string(),
                region: MessageField::some(l_region.to_proto()),
                ..Default::default()
            }],
            ..Default::default()
        }],
        ..Default::default()
    };
    let expected = expected_identity_of(&iface).unwrap();
    let child = Child::with_binding(
        child_lib,
        child_bytes,
        "@@//pkg:l_child's layout".to_string(),
        ChildBinding {
            field: "sub".to_string(),
            target_label: "@@//pkg:l_child".to_string(),
            interface: Some(iface),
            expected: Some(expected),
        },
    );
    let parent_mod = Module {
        name: "top_legacy_l".to_string(),
        ports: vec![Port {
            name: "vss".to_string(),
            ..Default::default()
        }],
        body: Some(module::Body::Netlist(Box::new(Netlist {
            nets: vec!["vss".to_string()],
            instances: vec![Instance {
                name: "X1".to_string(),
                module: "l_child".to_string(),
                connections: vec![Connection {
                    port: "vss".to_string(),
                    net: "vss".to_string(),
                    ..Default::default()
                }],
                ..Default::default()
            }],
            ..Default::default()
        }))),
        ..Default::default()
    };
    let child_mod = Module {
        name: "l_child".to_string(),
        ports: vec![Port {
            name: "vss".to_string(),
            ..Default::default()
        }],
        ..Default::default()
    };
    let package = Package {
        top: "top_legacy_l".to_string(),
        modules: vec![parent_mod, child_mod],
        ..Default::default()
    };
    let sb = SchematicBindings {
        module: "top_legacy_l".to_string(),
        instances: vec![InstanceBinding {
            name: "X1".to_string(),
            child_field: "sub".to_string(),
            ..Default::default()
        }],
        ..Default::default()
    };
    let mut children = Children::new([child]);
    children.set_pdk_rules_digest(pdk_digest);
    let mut inputs = make_inputs(tech, package, Some(sb), children, vec![], None);

    // Checked contact carries tight bounding box in `shape`/`pins` plus exact L-shaped `site_region`.
    let placed_rows = Placed {
        rows: MessageField::some(Rows {
            rows: vec![Row {
                name: "cells".to_string(),
                contacts: vec![Contact {
                    name: "cells.X1.vss".to_string(),
                    shape: MessageField::some(make_shape(
                        "m3", "vss", bbox.x0, bbox.y0, bbox.x1, bbox.y1, "",
                    )),
                    kind: EnumValue::from(contact::Kind::TERMINAL),
                    device: "X1".to_string(),
                    terminal: "vss".to_string(),
                    checked_site: true,
                    site_region: MessageField::some(l_region.to_proto()),
                    ..Default::default()
                }],
                ..Default::default()
            }],
            pins: vec![RowPin {
                name: "cells.X1.vss".to_string(),
                shape: MessageField::some(make_shape(
                    "m3", "vss", bbox.x0, bbox.y0, bbox.x1, bbox.y1, "",
                )),
                ..Default::default()
            }],
            ..Default::default()
        }),
        placed_rows: vec![PlacedRow {
            placements: vec![Placement {
                name: "X1".to_string(),
                cell: "l_child".to_string(),
                ..Default::default()
            }],
            ..Default::default()
        }],
        ..Default::default()
    };
    let mut drawing = Drawing {
        cell: Geometry {
            placements: vec![Placement {
                name: "X1".to_string(),
                cell: "l_child".to_string(),
                ..Default::default()
            }],
            ..Default::default()
        },
        ..Default::default()
    };
    drawing.rows.native = Some(draw_state::Native {
        rows: draw_rows::Object::Rows(Box::default()),
        placed: Some(placed_rows.encode_to_vec().into()),
    });
    let expanded = Expanded {
        passed: vec![PassedPin {
            port: "vss".to_string(),
            contacts: vec!["cells.X1.vss".to_string()],
            ..Default::default()
        }],
        ..Default::default()
    };
    let said_ctx = draw_lowering::Said {
        block: "//pkg:top_legacy_l",
        name: "test.stk",
        path: std::ffi::OsStr::new("test.stk"),
        script: false,
    };
    assert!(
        draw_lowering::applied::said(&mut drawing, &inputs, &expanded, &said_ctx).is_ok(),
        "legacy pass_through on checked L site must succeed"
    );

    let copied_pin_rects: Vec<Rect> = drawing
        .cell
        .pins
        .iter()
        .map(|p| cell_tree::rect(p.rect.as_option()))
        .collect();
    assert_eq!(
        copied_pin_rects,
        vec![leg, foot],
        "legacy pass_through must emit exact L slabs, never the full bbox"
    );
    let copied_shape_rects: Vec<Rect> = drawing
        .cell
        .shapes
        .iter()
        .map(|s| cell_tree::rect(s.rect.as_option()))
        .collect();
    assert_eq!(copied_shape_rects, vec![leg, foot]);
    let notch_region = Region::from_rects([notch]).unwrap();
    for r in &copied_pin_rects {
        assert!(
            !notch_region.overlaps_interior_rect(r),
            "copied slab {r:?} must never overlap excluded notch"
        );
    }

    let (checked, failure) = draw_finishing::checked(&mut drawing, &mut inputs);
    assert!(failure.is_none(), "{failure:?}");
    assert!(checked.refusal.is_none(), "{:?}", checked.refusal);
    let (tree, bindings) = extract_written_cells_and_bindings(&checked);
    validate_drawing_bindings(&bindings, &tree).expect("bindings validate cleanly");
}

#[test]
fn copying_grouped_multi_pin_checked_child_site_preserves_backing_pins_and_scopes() {
    use expansion_rust_proto::ledare::stick::{
        AuthoredAccessLeaf, AuthoredChildSite, AuthoredInterface, AuthoredPort, AuthoredSite,
        authored_access_leaf,
    };

    let (tech, pdk_digest) = load_tech("GF180MCUD");
    // Child has two overlapping physical pins on `y`/`m3` (like a three-stop
    // column exported between outer stops) grouped into ONE rectangular site.
    let pin0 = Rect::new(400, 100, 700, 1400);
    let pin1 = Rect::new(400, 1100, 700, 2500);
    let site_region = Region::from_rects([pin0, pin1]).unwrap();
    let site_bbox = site_region.bounds().unwrap();
    assert!(
        site_region.is_rectangle(),
        "union of overlapping pins is one rectangle"
    );

    let child_lib = Library {
        top: "grouped_child".to_string(),
        pdk: "gf180mcuD".to_string(),
        cells: vec![Cell {
            name: "grouped_child".to_string(),
            body: Some(cell::Body::Geometry(Box::new(Geometry {
                shapes: vec![
                    make_shape("m3", "y", pin0.x0, pin0.y0, pin0.x1, pin0.y1, "inner_a"),
                    make_shape("m3", "y", pin1.x0, pin1.y0, pin1.x1, pin1.y1, "inner_b"),
                ],
                pins: vec![
                    Pin {
                        net: "y".to_string(),
                        layer: "m3".to_string(),
                        rect: MessageField::some(ProtoRect {
                            x0: pin0.x0,
                            y0: pin0.y0,
                            x1: pin0.x1,
                            y1: pin0.y1,
                            ..Default::default()
                        }),
                        scope: "inner_a".to_string(),
                        ..Default::default()
                    },
                    Pin {
                        net: "y".to_string(),
                        layer: "m3".to_string(),
                        rect: MessageField::some(ProtoRect {
                            x0: pin1.x0,
                            y0: pin1.y0,
                            x1: pin1.x1,
                            y1: pin1.y1,
                            ..Default::default()
                        }),
                        scope: "inner_b".to_string(),
                        ..Default::default()
                    },
                ],
                ..Default::default()
            }))),
            ..Default::default()
        }],
        ..Default::default()
    };
    let child_bytes = child_lib.encode_to_vec();
    let child_tree = Tree::read(child_bytes.clone()).unwrap();
    let child_fp = physical_interface::top_cell_fingerprint(&child_tree).unwrap();
    let iface = PhysicalInterface {
        format_version: FORMAT_VERSION,
        semantics_version: SEMANTICS_VERSION,
        identity: MessageField::some(InterfaceIdentity {
            target_label: "@@//pkg:grouped_child".to_string(),
            pdk: "gf180mcuD".to_string(),
            pdk_rules_digest: pdk_digest.clone(),
            circuit_digest: "c".to_string(),
            top_cell: "grouped_child".to_string(),
            cell_fingerprint: child_fp,
            declarations_digest: "d".to_string(),
            unchecked: false,
            ..Default::default()
        }),
        outline: MessageField::some(ProtoRect {
            x0: 0,
            y0: 0,
            x1: 1200,
            y1: 2800,
            ..Default::default()
        }),
        ports: vec![InterfacePort {
            name: "y".to_string(),
            single_unnamed_site: true,
            sites: vec![Site {
                key: String::new(),
                layer: "m3".to_string(),
                region: MessageField::some(site_region.to_proto()),
                ..Default::default()
            }],
            ..Default::default()
        }],
        ..Default::default()
    };
    let expected = expected_identity_of(&iface).unwrap();

    // Place child translated by (1000, 200) and verify BOTH authored ChildSite
    // copying and legacy pass_through preserve both physical pins and scopes.
    let tf = Transform::checked(1000, 200, 0, false).unwrap();
    let placed_region = site_region.transform(&tf).unwrap();
    let placed_bbox = placed_region.bounds().unwrap();
    let want_p0 = tf.checked_rect(&pin0).unwrap();
    let want_p1 = tf.checked_rect(&pin1).unwrap();

    for use_authored in [true, false] {
        let child = Child::with_binding(
            child_lib.clone(),
            child_bytes.clone(),
            "@@//pkg:grouped_child's layout".to_string(),
            ChildBinding {
                field: "sub".to_string(),
                target_label: "@@//pkg:grouped_child".to_string(),
                interface: Some(iface.clone()),
                expected: Some(expected.clone()),
            },
        );
        let parent_mod = Module {
            name: "top_grouped".to_string(),
            ports: vec![Port {
                name: "y".to_string(),
                ..Default::default()
            }],
            body: Some(module::Body::Netlist(Box::new(Netlist {
                nets: vec!["y".to_string()],
                instances: vec![Instance {
                    name: "X1".to_string(),
                    module: "grouped_child".to_string(),
                    connections: vec![Connection {
                        port: "y".to_string(),
                        net: "y".to_string(),
                        ..Default::default()
                    }],
                    ..Default::default()
                }],
                ..Default::default()
            }))),
            ..Default::default()
        };
        let child_mod = Module {
            name: "grouped_child".to_string(),
            ports: vec![Port {
                name: "y".to_string(),
                ..Default::default()
            }],
            ..Default::default()
        };
        let package = Package {
            top: "top_grouped".to_string(),
            modules: vec![parent_mod, child_mod],
            ..Default::default()
        };
        let sb = SchematicBindings {
            module: "top_grouped".to_string(),
            instances: vec![InstanceBinding {
                name: "X1".to_string(),
                child_field: "sub".to_string(),
                ..Default::default()
            }],
            ..Default::default()
        };
        let mut children = Children::new([child]);
        children.set_pdk_rules_digest(pdk_digest.clone());
        let mut inputs = make_inputs(tech.clone(), package, Some(sb), children, vec![], None);

        let placed_rows = Placed {
            rows: MessageField::some(Rows {
                rows: vec![Row {
                    name: "cells".to_string(),
                    contacts: vec![Contact {
                        name: "cells.X1.y".to_string(),
                        shape: MessageField::some(make_shape(
                            "m3",
                            "y",
                            placed_bbox.x0,
                            placed_bbox.y0,
                            placed_bbox.x1,
                            placed_bbox.y1,
                            "",
                        )),
                        kind: EnumValue::from(contact::Kind::TERMINAL),
                        device: "X1".to_string(),
                        terminal: "y".to_string(),
                        checked_site: true,
                        site_region: MessageField::some(placed_region.to_proto()),
                        ..Default::default()
                    }],
                    ..Default::default()
                }],
                pins: vec![RowPin {
                    name: "cells.X1.y".to_string(),
                    shape: MessageField::some(make_shape(
                        "m3",
                        "y",
                        placed_bbox.x0,
                        placed_bbox.y0,
                        placed_bbox.x1,
                        placed_bbox.y1,
                        "",
                    )),
                    ..Default::default()
                }],
                ..Default::default()
            }),
            placed_rows: vec![PlacedRow {
                placements: vec![Placement {
                    name: "X1".to_string(),
                    cell: "grouped_child".to_string(),
                    x: 1000,
                    y: 200,
                    ..Default::default()
                }],
                ..Default::default()
            }],
            ..Default::default()
        };
        let mut drawing = Drawing {
            cell: Geometry {
                placements: vec![Placement {
                    name: "X1".to_string(),
                    cell: "grouped_child".to_string(),
                    x: 1000,
                    y: 200,
                    ..Default::default()
                }],
                ..Default::default()
            },
            ..Default::default()
        };
        drawing.rows.native = Some(draw_state::Native {
            rows: draw_rows::Object::Rows(Box::default()),
            placed: Some(placed_rows.encode_to_vec().into()),
        });
        let expanded = if use_authored {
            Expanded {
                authored_interface: MessageField::some(AuthoredInterface {
                    explicit_interface: true,
                    ports: vec![AuthoredPort {
                        name: "y".to_string(),
                        sites: vec![AuthoredSite {
                            leaves: vec![AuthoredAccessLeaf {
                                label: "site(\"X1.y\")".to_string(),
                                kind: Some(authored_access_leaf::Kind::ChildSite(Box::new(
                                    AuthoredChildSite {
                                        contact: "cells.X1.y".to_string(),
                                        row: "cells".to_string(),
                                        instance: "X1".to_string(),
                                        child_port: "y".to_string(),
                                        ..Default::default()
                                    },
                                ))),
                                ..Default::default()
                            }],
                            ..Default::default()
                        }],
                        ..Default::default()
                    }],
                    ..Default::default()
                }),
                ..Default::default()
            }
        } else {
            Expanded {
                passed: vec![PassedPin {
                    port: "y".to_string(),
                    contacts: vec!["cells.X1.y".to_string()],
                    ..Default::default()
                }],
                ..Default::default()
            }
        };
        let said_ctx = draw_lowering::Said {
            block: "//pkg:top_grouped",
            name: "test.stk",
            path: std::ffi::OsStr::new("test.stk"),
            script: false,
        };
        assert!(
            draw_lowering::applied::said(&mut drawing, &inputs, &expanded, &said_ctx).is_ok(),
            "use_authored={use_authored}: copying grouped child site must succeed"
        );

        let copied_pins: Vec<(Rect, &str)> = drawing
            .cell
            .pins
            .iter()
            .map(|p| (cell_tree::rect(p.rect.as_option()), p.scope.as_str()))
            .collect();
        assert_eq!(
            copied_pins,
            vec![(want_p0, "X1/inner_a"), (want_p1, "X1/inner_b")],
            "use_authored={use_authored}: wrapper must preserve both individual child pin records \
             and scopes"
        );
        let copied_shapes: Vec<(Rect, &str)> = drawing
            .cell
            .shapes
            .iter()
            .map(|s| (cell_tree::rect(s.rect.as_option()), s.scope.as_str()))
            .collect();
        assert_eq!(
            copied_shapes,
            vec![(want_p0, "X1/inner_a"), (want_p1, "X1/inner_b")],
            "use_authored={use_authored}: wrapper must preserve both individual copied shapes"
        );

        let (checked, failure) = draw_finishing::checked(&mut drawing, &mut inputs);
        assert!(failure.is_none(), "{failure:?}");
        assert!(checked.refusal.is_none(), "{:?}", checked.refusal);
        let (tree, bindings) = extract_written_cells_and_bindings(&checked);
        validate_drawing_bindings(&bindings, &tree).expect("bindings validate cleanly");
        assert_eq!(
            bindings.forwarded_copies.len(),
            2,
            "use_authored={use_authored}: each preserved pin must record its own ForwardedCopy"
        );
        let copied_pin_indices: Vec<u32> = bindings
            .forwarded_copies
            .iter()
            .map(|f| f.pin_index)
            .collect();
        assert_eq!(copied_pin_indices, vec![0, 1]);
        assert_eq!(site_bbox, Rect::new(400, 100, 700, 2500));
    }
}

#[test]
fn private_cut_l_shaped_site_quarter_turn_and_mirror_turn_forward_cleanly() {
    use cell_rust_proto::ledare::{Cell, Placement, cell};
    use circuit_rust_proto::ledare::{Connection, Instance, Module, Package, Port, module};
    use expansion_rust_proto::ledare::stick::{
        AuthoredAccessLeaf, AuthoredChildSite, AuthoredInterface, AuthoredPort, AuthoredSite,
        Expanded, authored_access_leaf,
    };
    use part_rust_proto::ledare::stick::Part;
    use physical_interface::drawing_bindings::{
        bind_authored_sites_to_drawing_bindings, merge_drawing_bindings,
    };
    use physical_interface_rust_proto::ledare::{
        DrawingBindings, ForwardedCopy, InterfacePort, PhysicalInterface, PlacedInstanceBinding,
        Site, SiteBacking, SiteOrigin, SitePoint,
    };

    let (tech, _) = load_tech("GF180MCUD");
    let slab_a = Rect::new(400, 565, 550, 1770);
    let slab_b = Rect::new(550, 565, 680, 915);
    let l_region = Region::from_rects([slab_a, slab_b]).unwrap();

    // Private cut cell holding forwarded `X1.d` L-shaped slabs on `m3`.
    let cut_geom = Geometry {
        shapes: vec![
            make_shape("m3", "d", slab_a.x0, slab_a.y0, slab_a.x1, slab_a.y1, "X1"),
            make_shape("m3", "d", slab_b.x0, slab_b.y0, slab_b.x1, slab_b.y1, "X1"),
        ],
        pins: vec![
            make_pin("m3", "d", slab_a.x0, slab_a.y0, slab_a.x1, slab_a.y1, "X1"),
            make_pin("m3", "d", slab_b.x0, slab_b.y0, slab_b.x1, slab_b.y1, "X1"),
        ],
        placements: vec![Placement {
            name: "X1".into(),
            cell: "checked_leaf".into(),
            ..Default::default()
        }],
        ..Default::default()
    };
    let leaf_geom = Geometry {
        shapes: vec![make_shape("m3", "d", 400, 565, 680, 1770, "")],
        pins: vec![make_pin("m3", "d", 400, 565, 680, 1770, "")],
        ..Default::default()
    };
    let cut_lib = Library {
        cells: vec![
            Cell {
                name: "cut".into(),
                body: Some(cell::Body::Geometry(Box::new(cut_geom.clone()))),
                ..Default::default()
            },
            Cell {
                name: "checked_leaf".into(),
                body: Some(cell::Body::Geometry(Box::new(leaf_geom))),
                ..Default::default()
            },
        ],
        top: "cut".into(),
        pdk: "gf180mcuD".into(),
        ..Default::default()
    };
    let cut_bindings = DrawingBindings {
        instances: vec![PlacedInstanceBinding {
            instance: "X1".into(),
            scope: "X1".into(),
            child_top_cell: "checked_leaf".into(),
            ..Default::default()
        }],
        forwarded_copies: vec![
            ForwardedCopy {
                scope: "X1".into(),
                instance: "X1".into(),
                child_port: "d".into(),
                child_site_key: String::new(),
                parent_port: "d".into(),
                parent_site_key: String::new(),
                layer: "m3".into(),
                rect: MessageField::some(cell_rust_proto::ledare::Rect {
                    x0: slab_a.x0,
                    y0: slab_a.y0,
                    x1: slab_a.x1,
                    y1: slab_a.y1,
                    ..Default::default()
                }),
                region: MessageField::some(Region::from_rects([slab_a]).unwrap().to_proto()),
                pin_index: 0,
                ..Default::default()
            },
            ForwardedCopy {
                scope: "X1".into(),
                instance: "X1".into(),
                child_port: "d".into(),
                child_site_key: String::new(),
                parent_port: "d".into(),
                parent_site_key: String::new(),
                layer: "m3".into(),
                rect: MessageField::some(cell_rust_proto::ledare::Rect {
                    x0: slab_b.x0,
                    y0: slab_b.y0,
                    x1: slab_b.x1,
                    y1: slab_b.y1,
                    ..Default::default()
                }),
                region: MessageField::some(Region::from_rects([slab_b]).unwrap().to_proto()),
                pin_index: 1,
                ..Default::default()
            },
        ],
        site_backings: vec![SiteBacking {
            port: "d".into(),
            site_key: String::new(),
            pin_indices: vec![0, 1],
            pin_shape_ordinals: vec![0, 1],
            representative_points: vec![SitePoint {
                layer: "m3".into(),
                x_nm: 475,
                y_nm: 1167,
                ..Default::default()
            }],
            region: MessageField::some(l_region.to_proto()),
            layer: "m3".into(),
            ..Default::default()
        }],
        ..Default::default()
    };

    let expected_local_pts: Vec<(String, i64, i64)> = [slab_a, slab_b]
        .into_iter()
        .map(|r| {
            let pt = physical_interface::drawing_bindings::midpoint_site_point("m3", &r);
            (pt.layer, pt.x_nm, pt.y_nm)
        })
        .collect();

    for (label, tf) in [
        ("rot_0", Transform::checked(3000, 1000, 0, false).unwrap()),
        (
            "turn_90",
            Transform::checked(3000, 1000, 90, false).unwrap(),
        ),
        (
            "rot_180",
            Transform::checked(3000, 1000, 180, false).unwrap(),
        ),
        (
            "turn_270",
            Transform::checked(3000, 1000, 270, false).unwrap(),
        ),
        ("mirror_0", Transform::checked(3000, 1000, 0, true).unwrap()),
        (
            "mirror_and_turn_90",
            Transform::checked(3000, 1000, 90, true).unwrap(),
        ),
        (
            "mirror_and_rot_180",
            Transform::checked(3000, 1000, 180, true).unwrap(),
        ),
        (
            "mirror_and_turn_270",
            Transform::checked(3000, 1000, 270, true).unwrap(),
        ),
    ] {
        let placed_region = l_region.transform(&tf).unwrap();
        let placed_bbox = placed_region.bounds().unwrap();

        let parent_mod = Module {
            name: "top_turned".into(),
            ports: vec![Port {
                name: "d".into(),
                ..Default::default()
            }],
            body: Some(module::Body::Netlist(Box::new(
                circuit_rust_proto::ledare::Netlist {
                    nets: vec!["d".into()],
                    instances: vec![Instance {
                        name: "X1".into(),
                        module: "checked_leaf".into(),
                        connections: vec![Connection {
                            port: "d".into(),
                            net: "d".into(),
                            ..Default::default()
                        }],
                        ..Default::default()
                    }],
                    ..Default::default()
                },
            ))),
            ..Default::default()
        };
        let leaf_mod = Module {
            name: "checked_leaf".into(),
            ports: vec![Port {
                name: "d".into(),
                ..Default::default()
            }],
            ..Default::default()
        };
        let package = Package {
            top: "top_turned".into(),
            modules: vec![parent_mod, leaf_mod],
            ..Default::default()
        };
        let subcell = Subcell {
            part: MessageField::some(Part {
                name: "cut".into(),
                instances: vec!["X1".into()],
                ports: vec!["d".into()],
                ..Default::default()
            }),
            cells: MessageField::some(cut_lib.clone()),
            ..Default::default()
        };
        let mut inputs = make_inputs(
            tech.clone(),
            package,
            None,
            Children::new([]),
            vec![subcell.clone()],
            None,
        );

        let placed_rows = Placed {
            rows: MessageField::some(Rows {
                rows: vec![Row {
                    name: "r_cut".into(),
                    contacts: vec![Contact {
                        name: "r_cut.cut.d".into(),
                        shape: MessageField::some(make_shape(
                            "m3",
                            "d",
                            placed_bbox.x0,
                            placed_bbox.y0,
                            placed_bbox.x1,
                            placed_bbox.y1,
                            "X1",
                        )),
                        kind: EnumValue::from(contact::Kind::TERMINAL),
                        device: "cut".into(),
                        terminal: "d".into(),
                        scope: "X1".into(),
                        checked_site: true,
                        site_region: MessageField::some(placed_region.to_proto()),
                        ..Default::default()
                    }],
                    ..Default::default()
                }],
                pins: vec![RowPin {
                    name: "r_cut.cut.d".into(),
                    shape: MessageField::some(make_shape(
                        "m3",
                        "d",
                        placed_bbox.x0,
                        placed_bbox.y0,
                        placed_bbox.x1,
                        placed_bbox.y1,
                        "X1",
                    )),
                    ..Default::default()
                }],
                ..Default::default()
            }),
            placed_rows: vec![PlacedRow {
                placements: vec![Placement {
                    name: "cut".into(),
                    cell: "cut".into(),
                    x: tf.x,
                    y: tf.y,
                    rotation: tf.rotation,
                    mirror: tf.mirror,
                    ..Default::default()
                }],
                ..Default::default()
            }],
            ..Default::default()
        };
        let mut drawing = Drawing {
            cell: Geometry {
                placements: vec![Placement {
                    name: "cut".into(),
                    cell: "cut".into(),
                    x: tf.x,
                    y: tf.y,
                    rotation: tf.rotation,
                    mirror: tf.mirror,
                    ..Default::default()
                }],
                ..Default::default()
            },
            ..Default::default()
        };
        drawing.rows.subcells = vec![draw_state::Held::new(
            draw_rows::Object::Rows(Box::default()),
            subcell.encode_to_vec(),
        )];
        drawing.rows.native = Some(draw_state::Native {
            rows: draw_rows::Object::Rows(Box::default()),
            placed: Some(placed_rows.encode_to_vec().into()),
        });
        let expanded = Expanded {
            authored_interface: MessageField::some(AuthoredInterface {
                explicit_interface: true,
                ports: vec![AuthoredPort {
                    name: "d".into(),
                    sites: vec![AuthoredSite {
                        leaves: vec![AuthoredAccessLeaf {
                            label: "forward(\"X1.d\")".into(),
                            kind: Some(authored_access_leaf::Kind::ChildSite(Box::new(
                                AuthoredChildSite {
                                    contact: "r_cut.cut.d".into(),
                                    row: "r_cut".into(),
                                    instance: "cut".into(),
                                    child_port: "d".into(),
                                    ..Default::default()
                                },
                            ))),
                            ..Default::default()
                        }],
                        ..Default::default()
                    }],
                    ..Default::default()
                }],
                ..Default::default()
            }),
            ..Default::default()
        };
        let said_ctx = draw_lowering::Said {
            block: "//pkg:top_turned",
            name: "test.stk",
            path: std::ffi::OsStr::new("test.stk"),
            script: false,
        };
        assert!(
            draw_lowering::applied::said(&mut drawing, &inputs, &expanded, &said_ctx).is_ok(),
            "{label}: copying rotated L-shaped private site must succeed"
        );
        let (checked, failure) = draw_finishing::checked(&mut drawing, &mut inputs);
        assert!(failure.is_none(), "{label}: {failure:?}");
        assert!(checked.refusal.is_none(), "{label}: {:?}", checked.refusal);
        let (tree, local_bindings) = extract_written_raw_cells_and_bindings(&checked);
        let merged = merge_drawing_bindings(&local_bindings, tree.geometry(0), &|_, name| {
            assert_eq!(name, "cut");
            Ok(cut_bindings.clone())
        })
        .unwrap_or_else(|e| panic!("{label}: merge_drawing_bindings failed: {e}"));
        validate_drawing_bindings(&merged, &tree)
            .unwrap_or_else(|e| panic!("{label}: merged bindings failed validation: {e}"));

        let parent_iface = PhysicalInterface {
            format_version: physical_interface::FORMAT_VERSION,
            semantics_version: physical_interface::SEMANTICS_VERSION,
            outline: MessageField::some(cell_rust_proto::ledare::Rect {
                x0: -10_000,
                y0: -10_000,
                x1: 10_000,
                y1: 10_000,
                ..Default::default()
            }),
            ports: vec![InterfacePort {
                name: "d".into(),
                single_unnamed_site: true,
                sites: vec![Site {
                    key: String::new(),
                    layer: "m3".into(),
                    region: MessageField::some(placed_region.to_proto()),
                    origins: vec![SiteOrigin {
                        instance: "X1".into(),
                        port: "d".into(),
                        site_key: String::new(),
                        ..Default::default()
                    }],
                    ..Default::default()
                }],
                ..Default::default()
            }],
            ..Default::default()
        };
        let bound = bind_authored_sites_to_drawing_bindings(&merged, &parent_iface, &tree);
        validate_drawing_bindings(&bound, &tree)
            .unwrap_or_else(|e| panic!("{label}: bound bindings failed validation: {e}"));
        assert_eq!(
            bound.forwarded_copies.len(),
            2,
            "{label}: must emit one canonical ForwardedCopy per rotated slab: {:?}",
            bound.forwarded_copies
        );
        let mut expected_pts: Vec<(String, i64, i64)> = expected_local_pts
            .iter()
            .map(|(layer, x, y)| {
                let moved = transform_site_point(
                    &tf,
                    &SitePoint {
                        layer: layer.clone(),
                        x_nm: *x,
                        y_nm: *y,
                        ..Default::default()
                    },
                )
                .unwrap();
                (moved.layer, moved.x_nm, moved.y_nm)
            })
            .collect();
        expected_pts.sort();
        let mut actual_pts: Vec<(String, i64, i64)> = bound.site_backings[0]
            .representative_points
            .iter()
            .map(|pt| (pt.layer.clone(), pt.x_nm, pt.y_nm))
            .collect();
        actual_pts.sort();
        assert_eq!(
            actual_pts, expected_pts,
            "{label}: quarter-turned L-shaped forwarded site must preserve exact transformed \
             representative points"
        );
    }
}

#[test]
fn record_row_declaration_handles_records_row_names_and_device_names_across_flattening() {
    use std::collections::HashMap;
    use std::path::Path;

    use draw_rows::provenance::DrawingProvenance;
    use physical_interface::drawing_bindings::merge_flattened_subcell;
    use physical_interface_rust_proto::ledare::FlattenedSubcell;
    use placement_rust_proto::ledare::rows::{
        CapacitorUnits, Capacitors, DeclaredFrame, DeclaredRow, Diodes, Names, Resistors, Taps,
        Transistors, Value, declared_row, value,
    };

    let str_val = |s: &str| {
        MessageField::some(Value {
            value: Some(value::Value::Str(s.to_string())),
            ..Default::default()
        })
    };

    let decls = Declarations {
        frames: vec![DeclaredFrame {
            rows: vec![
                DeclaredRow {
                    row: Some(declared_row::Row::Transistors(Box::new(Transistors {
                        name: "pmos".to_string(),
                        left: vec!["MP1".to_string()],
                        right: MessageField::some(Names {
                            names: vec!["MP2".to_string()],
                            ..Default::default()
                        }),
                        source: Some("leaf.stk.star:15".to_string()),
                        ..Default::default()
                    }))),
                    ..Default::default()
                },
                DeclaredRow {
                    row: Some(declared_row::Row::Transistors(Box::new(Transistors {
                        name: "nmos".to_string(),
                        left: vec!["MN1".to_string()],
                        source: Some("leaf.stk.star:16".to_string()),
                        ..Default::default()
                    }))),
                    ..Default::default()
                },
                DeclaredRow {
                    row: Some(declared_row::Row::Taps(Box::new(Taps {
                        name: "vdd_tap".to_string(),
                        net: "vdd".to_string(),
                        source: Some("leaf.stk.star:17".to_string()),
                        ..Default::default()
                    }))),
                    ..Default::default()
                },
                DeclaredRow {
                    row: Some(declared_row::Row::Resistors(Box::new(Resistors {
                        name: str_val("res_row"),
                        left: vec!["R1".to_string()],
                        right: MessageField::some(Names {
                            names: vec!["R2".to_string()],
                            ..Default::default()
                        }),
                        source: Some("leaf.stk.star:18".to_string()),
                        ..Default::default()
                    }))),
                    ..Default::default()
                },
                DeclaredRow {
                    row: Some(declared_row::Row::Capacitors(Box::new(Capacitors {
                        name: str_val("cap_row"),
                        names: vec!["C1".to_string()],
                        source: Some("leaf.stk.star:19".to_string()),
                        ..Default::default()
                    }))),
                    ..Default::default()
                },
                DeclaredRow {
                    row: Some(declared_row::Row::Diodes(Box::new(Diodes {
                        name: str_val("diode_row"),
                        names: vec!["D1".to_string()],
                        source: Some("leaf.stk.star:20".to_string()),
                        ..Default::default()
                    }))),
                    ..Default::default()
                },
                DeclaredRow {
                    row: Some(declared_row::Row::CapacitorUnits(Box::new(
                        CapacitorUnits {
                            name: str_val("cu_row"),
                            places: vec!["CU1".to_string(), "-".to_string()],
                            right: MessageField::some(Names {
                                names: vec!["-".to_string(), "CU2".to_string()],
                                ..Default::default()
                            }),
                            source: Some("leaf.stk.star:21".to_string()),
                            ..Default::default()
                        },
                    ))),
                    ..Default::default()
                },
            ],
            ..Default::default()
        }],
        ..Default::default()
    };

    let mut sub_prov = DrawingProvenance::default();
    sub_prov.record_row_declaration_handles(&decls, Path::new("blocks/demo/leaf.stk.star"));
    let sub_db = sub_prov.to_drawing_bindings("receiver", "gf180mcuD", &Geometry::default());

    let expected: &[(&str, &str, u32)] = &[
        ("pmos", "row", 15),
        ("MP1", "device", 15),
        ("MP2", "device", 15),
        ("nmos", "row", 16),
        ("MN1", "device", 16),
        ("vdd_tap", "row", 17),
        ("res_row", "row", 18),
        ("R1", "device", 18),
        ("R2", "device", 18),
        ("cap_row", "row", 19),
        ("C1", "device", 19),
        ("diode_row", "row", 20),
        ("D1", "device", 20),
        ("cu_row", "row", 21),
        ("CU1", "device", 21),
        ("CU2", "device", 21),
    ];

    for &(handle, kind, line) in expected {
        let found = sub_db
            .source_handles
            .iter()
            .find(|sh| sh.scope.is_empty() && sh.kind == kind && sh.handle == handle)
            .unwrap_or_else(|| {
                panic!(
                    "missing {kind} source handle `{handle}` in {:?}",
                    sub_db.source_handles
                )
            });
        let loc = found.location.as_option().expect("location");
        assert_eq!(loc.file, "blocks/demo/leaf.stk.star");
        assert_eq!(
            loc.line, line,
            "{kind} handle `{handle}` must point to line {line}"
        );
    }

    // Merging the flattened subcell preserves both `row` and `device` handle
    // namespaces under the flattened scope `"receiver"`.
    let mut parent_db = DrawingBindings::default();
    let flat = FlattenedSubcell {
        instance: "receiver".to_string(),
        subcell_name: "receiver".to_string(),
        ..Default::default()
    };
    let mut rep_pts = HashMap::new();
    merge_flattened_subcell(&mut parent_db, &flat, &sub_db, &mut rep_pts)
        .expect("merge_flattened_subcell");

    for &(handle, kind, line) in expected {
        let found = parent_db
            .source_handles
            .iter()
            .find(|sh| sh.scope == "receiver" && sh.kind == kind && sh.handle == handle)
            .unwrap_or_else(|| {
                panic!(
                    "missing scoped {kind} source handle `receiver/{handle}` in {:?}",
                    parent_db.source_handles
                )
            });
        let loc = found.location.as_option().expect("location");
        assert_eq!(loc.file, "blocks/demo/leaf.stk.star");
        assert_eq!(
            loc.line, line,
            "scoped {kind} handle `receiver/{handle}` must preserve line {line}"
        );
    }
}

#[test]
fn record_row_declaration_handles_separates_colliding_row_and_device_namespaces() {
    use std::collections::HashMap;
    use std::path::Path;

    use draw_rows::provenance::DrawingProvenance;
    use physical_interface::drawing_bindings::merge_flattened_subcell;
    use physical_interface_rust_proto::ledare::FlattenedSubcell;
    use placement_rust_proto::ledare::rows::{
        DeclaredFrame, DeclaredRow, Transistors, declared_row,
    };

    // PMOS row `"pmos"` (line 15) holds schematic device `"MP"`, while NMOS row
    // is named `"MP"` (line 16) and holds schematic device `"MN"`.
    let decls = Declarations {
        frames: vec![DeclaredFrame {
            rows: vec![
                DeclaredRow {
                    row: Some(declared_row::Row::Transistors(Box::new(Transistors {
                        name: "pmos".to_string(),
                        left: vec!["MP".to_string()],
                        source: Some("leaf.stk.star:15".to_string()),
                        ..Default::default()
                    }))),
                    ..Default::default()
                },
                DeclaredRow {
                    row: Some(declared_row::Row::Transistors(Box::new(Transistors {
                        name: "MP".to_string(),
                        left: vec!["MN".to_string()],
                        source: Some("leaf.stk.star:16".to_string()),
                        ..Default::default()
                    }))),
                    ..Default::default()
                },
            ],
            ..Default::default()
        }],
        ..Default::default()
    };

    let mut sub_prov = DrawingProvenance::default();
    sub_prov.record_row_declaration_handles(&decls, Path::new("blocks/demo/leaf.stk.star"));
    let sub_db = sub_prov.to_drawing_bindings("receiver", "gf180mcuD", &Geometry::default());

    let expected: &[(&str, &str, u32)] = &[
        ("pmos", "row", 15),
        ("MP", "device", 15),
        ("MP", "row", 16),
        ("MN", "device", 16),
    ];
    for &(handle, kind, line) in expected {
        let found = sub_db
            .source_handles
            .iter()
            .find(|sh| sh.scope.is_empty() && sh.kind == kind && sh.handle == handle)
            .unwrap_or_else(|| {
                panic!(
                    "missing {kind} handle `{handle}` after collision in {:?}",
                    sub_db.source_handles
                )
            });
        assert_eq!(
            found.location.as_option().expect("location").line,
            line,
            "{kind} handle `{handle}` must point to line {line}"
        );
    }

    let mut parent_db = DrawingBindings::default();
    let flat = FlattenedSubcell {
        instance: "receiver".to_string(),
        subcell_name: "receiver".to_string(),
        ..Default::default()
    };
    let mut rep_pts = HashMap::new();
    merge_flattened_subcell(&mut parent_db, &flat, &sub_db, &mut rep_pts)
        .expect("merge_flattened_subcell");

    for &(handle, kind, line) in expected {
        let found = parent_db
            .source_handles
            .iter()
            .find(|sh| sh.scope == "receiver" && sh.kind == kind && sh.handle == handle)
            .unwrap_or_else(|| {
                panic!(
                    "missing scoped {kind} handle `receiver/{handle}` in {:?}",
                    parent_db.source_handles
                )
            });
        assert_eq!(
            found.location.as_option().expect("location").line,
            line,
            "scoped {kind} handle `receiver/{handle}` must preserve line {line}"
        );
    }
}

#[test]
fn record_row_declaration_handles_and_flattening_preserve_explicit_rows_name_and_fallback_flag() {
    use std::collections::HashMap;
    use std::path::Path;

    use draw_rows::provenance::DrawingProvenance;
    use physical_interface::drawing_bindings::merge_flattened_subcell;
    use physical_interface_rust_proto::ledare::FlattenedSubcell;
    use placement_rust_proto::ledare::rows::{
        CapacitorUnits, DeclaredFrame, DeclaredRow, Value, declared_row, value,
    };

    let str_val = |s: &str| {
        MessageField::some(Value {
            value: Some(value::Value::Str(s.to_string())),
            ..Default::default()
        })
    };

    let decls = Declarations {
        frames: vec![DeclaredFrame {
            rows: vec![
                DeclaredRow {
                    row: Some(declared_row::Row::CapacitorUnits(Box::new(
                        CapacitorUnits {
                            name: str_val("upper"),
                            places: vec!["C1".to_string()],
                            source: Some("units.stk.star:133".to_string()),
                            ..Default::default()
                        },
                    ))),
                    ..Default::default()
                },
                DeclaredRow {
                    row: Some(declared_row::Row::CapacitorUnits(Box::new(
                        CapacitorUnits {
                            name: str_val("rows"),
                            places: vec!["C1".to_string()],
                            source: Some("units.stk.star:139".to_string()),
                            ..Default::default()
                        },
                    ))),
                    ..Default::default()
                },
            ],
            ..Default::default()
        }],
        ..Default::default()
    };

    let mut sub_prov = DrawingProvenance::default();
    sub_prov.record_row_declaration_handles(&decls, Path::new("blocks/demo/units.stk.star"));
    sub_prov.record_terminal_piece(
        0,
        "",
        "rows",
        false,
        "cap_top_plate",
        "m4",
        "top",
        &Rect::new(0, 0, 200, 200),
        vec!["C1.a".to_string()],
        true,
    );
    sub_prov.record_terminal_piece(
        1,
        "",
        "rows",
        true,
        "tap",
        "tap",
        "vss",
        &Rect::new(0, -300, 200, -100),
        vec!["tap:rows:vss".to_string()],
        true,
    );
    let sub_db = sub_prov.to_drawing_bindings("bank", "gf180mcuD", &Geometry::default());

    assert!(sub_db.source_handles.iter().any(|sh| {
        sh.scope.is_empty()
            && sh.kind == "row"
            && sh.handle == "rows"
            && sh.location.as_option().map(|l| l.line) == Some(139)
    }));
    assert!(!sub_db.terminal_pieces[0].fallback_owner);
    assert!(sub_db.terminal_pieces[1].fallback_owner);

    let mut parent_db = DrawingBindings::default();
    let flat = FlattenedSubcell {
        instance: "bank".to_string(),
        subcell_name: "bank".to_string(),
        shape_count: 2,
        ..Default::default()
    };
    let mut rep_pts = HashMap::new();
    merge_flattened_subcell(&mut parent_db, &flat, &sub_db, &mut rep_pts)
        .expect("merge_flattened_subcell");

    assert!(parent_db.source_handles.iter().any(|sh| {
        sh.scope == "bank"
            && sh.kind == "row"
            && sh.handle == "rows"
            && sh.location.as_option().map(|l| l.line) == Some(139)
    }));
    assert_eq!(parent_db.terminal_pieces.len(), 2);
    assert_eq!(parent_db.terminal_pieces[0].owner, "rows");
    assert!(!parent_db.terminal_pieces[0].fallback_owner);
    assert_eq!(parent_db.terminal_pieces[1].owner, "rows");
    assert!(parent_db.terminal_pieces[1].fallback_owner);
}
