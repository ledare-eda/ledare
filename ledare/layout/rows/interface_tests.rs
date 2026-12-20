// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Comprehensive unit tests for checked child site projection (all 8
//! orientations, 1 contact per site, straight-conductor orientation
//! preservation through 1000x400/1000/1200 square proportions), full pin and
//! site filter resolution, and exact quarter-nm `align_lines` frame alignment
//! (including `4 * grid` divisibility, off-axis rail alignment in a mirrored
//! frame, and refusal of transformed vertical lines).

use std::collections::{BTreeMap, BTreeSet};

use buffa::{EnumValue, MessageField};
use cell_rust_proto::ledare::{
    Cell, Geometry, Library, Pin as ProtoPin, Rect as ProtoRect, Shape as ProtoShape, cell,
};
use circuit_rust_proto::ledare::{Connection, Instance, Module, Port};
use geometry::{Rect, Transform};
use physical_interface::Region;
use physical_interface_rust_proto::ledare::{
    Axis, DesignatedConductor, InterfaceIdentity, InterfacePort, Landmark, PhysicalInterface, Site,
};
use tech::LeastRows;

use crate::checking::{Devices, Grounds};
use crate::declarations::{
    CellRow, FilterScope, Instances, PinFilter, PinRef, RowImage, SiteCandidate, Taps,
    resolve_pin_site_filter,
};
use crate::fixtures::tech;
use crate::instances::{self, Children};
use crate::native::{
    DeclaredAlignAnchor, DeclaredAlignLink, Frame, Given, Native, StatedGap, place_frames_linked,
};
use crate::text::Value;

fn rect_msg(x0: i64, y0: i64, x1: i64, y1: i64) -> ProtoRect {
    ProtoRect {
        x0,
        y0,
        x1,
        y1,
        ..Default::default()
    }
}

fn make_child_cell(
    cell_name: &str,
    pdk: &str,
    outline: Rect,
    raw_pins: &[(&str, &str, Rect)],
) -> Library {
    let mut shapes = Vec::new();
    let mut pins = Vec::new();
    // Add outline metal shape so bbox matches outline exactly.
    shapes.push(ProtoShape {
        layer: "m1".into(),
        net: "vss".into(),
        rect: MessageField::some(rect_msg(outline.x0, outline.y0, outline.x1, outline.y1)),
        ..Default::default()
    });
    for &(net, layer, r) in raw_pins {
        shapes.push(ProtoShape {
            layer: layer.into(),
            net: net.into(),
            rect: MessageField::some(rect_msg(r.x0, r.y0, r.x1, r.y1)),
            ..Default::default()
        });
        pins.push(ProtoPin {
            net: net.into(),
            layer: layer.into(),
            rect: MessageField::some(rect_msg(r.x0, r.y0, r.x1, r.y1)),
            ..Default::default()
        });
    }
    Library {
        pdk: pdk.into(),
        top: cell_name.into(),
        cells: vec![Cell {
            name: cell_name.into(),
            body: Some(cell::Body::Geometry(Box::new(Geometry {
                shapes,
                pins,
                ..Default::default()
            }))),
            ..Default::default()
        }],
        ..Default::default()
    }
}

fn make_checked_interface(
    cell_name: &str,
    pdk: &str,
    outline: Rect,
    ports: Vec<InterfacePort>,
    landmarks: Vec<Landmark>,
) -> PhysicalInterface {
    PhysicalInterface {
        format_version: physical_interface::FORMAT_VERSION,
        semantics_version: physical_interface::SEMANTICS_VERSION,
        identity: MessageField::some(InterfaceIdentity {
            target_label: format!("//pkg:{cell_name}"),
            top_cell: cell_name.into(),
            pdk: pdk.into(),
            unchecked: false,
            ..Default::default()
        }),
        outline: MessageField::some(rect_msg(outline.x0, outline.y0, outline.x1, outline.y1)),
        ports,
        landmarks,
        ..Default::default()
    }
}

fn rect_site(key: &str, layer: &str, r: Rect, orient: Axis, optional_site: bool) -> Site {
    let reg = Region::from_rects([r]).unwrap();
    Site {
        key: key.into(),
        layer: layer.into(),
        region: MessageField::some(reg.to_proto()),
        straight_orientation: EnumValue::from(orient),
        optional_site,
        ..Default::default()
    }
}

#[test]
fn checked_child_projects_one_contact_per_site_and_preserves_orientations_across_all_8_ways() {
    let t = tech("sky130A");
    // Test a 1,000 nm wide vertical column at lengths 400, 1,000 (square!), and 1,200 nm,
    // plus a port with 3 raw physical pins but only 2 public sites (including 1 optional),
    // and two landmarks (one horizontal, one vertical) across ALL 8 placement orientations!
    for col_len in [400_i64, 1000_i64, 1200_i64] {
        let outline = Rect::new(0, 0, 2000, 2000);
        let col_rect = Rect::new(200, 200, 1200, 200 + col_len); // width=1000, len=400|1000|1200
        let lib = make_child_cell(
            "leaf",
            "sky130A",
            outline,
            &[
                // 3 raw pins on `vss`, but checked interface publishes 2 sites (`a`, `probe`)
                ("vss", "m1", Rect::new(0, 0, 400, 200)),
                ("vss", "m1", Rect::new(600, 0, 1000, 200)),
                ("vss", "m1", Rect::new(1200, 0, 1600, 200)),
                ("col", "m2", col_rect),
            ],
        );
        let iface = make_checked_interface(
            "leaf",
            "sky130A",
            outline,
            vec![
                InterfacePort {
                    name: "vss".into(),
                    sites: vec![
                        rect_site(
                            "a",
                            "m1",
                            Rect::new(0, 0, 400, 200),
                            Axis::AXIS_HORIZONTAL,
                            false,
                        ),
                        rect_site(
                            "probe",
                            "m1",
                            Rect::new(1200, 0, 1600, 200),
                            Axis::AXIS_HORIZONTAL,
                            true,
                        ),
                    ],
                    ..Default::default()
                },
                InterfacePort {
                    name: "col".into(),
                    single_unnamed_site: true,
                    sites: vec![rect_site("", "m2", col_rect, Axis::AXIS_VERTICAL, false)],
                    ..Default::default()
                },
            ],
            vec![
                Landmark {
                    name: "h_lm".into(),
                    axis: EnumValue::from(Axis::AXIS_HORIZONTAL),
                    coordinate_quarter_nm: 1005, // 251.25 nm
                    ..Default::default()
                },
                Landmark {
                    name: "v_lm".into(),
                    axis: EnumValue::from(Axis::AXIS_VERTICAL),
                    coordinate_quarter_nm: 2800, // 700.00 nm
                    ..Default::default()
                },
            ],
        );

        let mut modules = BTreeMap::new();
        modules.insert(
            "leaf".into(),
            Module {
                name: "leaf".into(),
                ports: vec![
                    Port {
                        name: "vss".into(),
                        ..Default::default()
                    },
                    Port {
                        name: "col".into(),
                        ..Default::default()
                    },
                ],
                ..Default::default()
            },
        );
        let mut instances_map = BTreeMap::new();
        instances_map.insert(
            "X1".into(),
            Instance {
                name: "X1".into(),
                module: "leaf".into(),
                connections: vec![
                    Connection {
                        port: "vss".into(),
                        net: "vss".into(),
                        ..Default::default()
                    },
                    Connection {
                        port: "col".into(),
                        net: "sig".into(),
                        ..Default::default()
                    },
                ],
                ..Default::default()
            },
        );
        let mut cells_map = BTreeMap::new();
        cells_map.insert("leaf".into(), lib);
        let mut iface_map = BTreeMap::new();
        iface_map.insert("X1".into(), iface);

        for mirrored in [false, true] {
            for turn in [0_i64, 90, 180, 270] {
                let row = Instances {
                    left: vec!["X1".into()],
                    right: None,
                    name: "r0".into(),
                    mirrored: if mirrored {
                        vec!["X1".into()].into_iter().collect()
                    } else {
                        Default::default()
                    },
                    turned: if turn != 0 {
                        [("X1".into(), turn)].into_iter().collect()
                    } else {
                        Default::default()
                    },
                    source: None,
                };
                let children = Children {
                    instances: &instances_map,
                    cells: &cells_map,
                    differing: &BTreeSet::new(),
                    modules: &modules,
                    subcells: &BTreeMap::new(),
                    child_interfaces: Some(&iface_map),
                };
                let drawn = instances::drawn(&t, LeastRows::default(), &children, &row)
                    .unwrap_or_else(|e| {
                        panic!("len={col_len} mirrored={mirrored} turn={turn}: {e}")
                    });
                let placed = &drawn.cells[0];
                // Exactly 3 projected pins (2 for vss sites + 1 for col site), NOT 4 raw pins!
                assert_eq!(placed.pins.len(), 3, "1 contact per public site");
                let vss_pins: Vec<_> = placed.pins.iter().filter(|p| p.port == "vss").collect();
                assert_eq!(vss_pins.len(), 2);
                assert_eq!(vss_pins[0].site_key, "a");
                assert!(!vss_pins[0].optional_site);
                assert_eq!(vss_pins[1].site_key, "probe");
                assert!(vss_pins[1].optional_site);

                // Verify directed vertical column preserves orientation through all 8 transforms,
                // INCLUDING the 1000x1000 square proportion!
                let col_pin = placed
                    .pins
                    .iter()
                    .find(|p| p.port == "col")
                    .expect("col pin");
                let expected_col_axis = if turn == 90 || turn == 270 {
                    Axis::AXIS_HORIZONTAL
                } else {
                    Axis::AXIS_VERTICAL
                };
                assert_eq!(
                    col_pin.site_orientation, expected_col_axis,
                    "len={col_len} mirrored={mirrored} turn={turn}"
                );
                // Check transformed landmark axes and exact quarter-nm coordinates match `transform_line_quarter_nm`.
                let info = placed.interface_info.as_ref().expect("interface_info");
                assert_eq!(info.landmarks.len(), 2);
                let tf = Transform {
                    x: placed.transform.x,
                    y: placed.transform.y,
                    rotation: placed.transform.rotation,
                    mirror: placed.transform.mirror,
                };
                let (exp_h_axis, exp_h_q) =
                    physical_interface::transform_line_quarter_nm(Axis::AXIS_HORIZONTAL, 1005, &tf)
                        .unwrap();
                let (exp_v_axis, exp_v_q) =
                    physical_interface::transform_line_quarter_nm(Axis::AXIS_VERTICAL, 2800, &tf)
                        .unwrap();
                assert_eq!(info.landmarks[0].axis, exp_h_axis);
                assert_eq!(i128::from(info.landmarks[0].coordinate_quarter_nm), exp_h_q);
                assert_eq!(info.landmarks[1].axis, exp_v_axis);
                assert_eq!(i128::from(info.landmarks[1].coordinate_quarter_nm), exp_v_q);
            }
        }
    }
}

struct TestScope {
    device_row: bool,
    devices: BTreeMap<String, BTreeMap<String, Vec<String>>>,
}

impl FilterScope for TestScope {
    fn scope_name(&self) -> String {
        "row cells".into()
    }
    fn is_device_row(&self) -> bool {
        self.device_row
    }
    fn has_device(&self, device: &str) -> bool {
        self.devices.contains_key(device)
    }
    fn pin_nets(&self, device: &str, terminal: &str) -> Vec<&str> {
        self.devices
            .get(device)
            .and_then(|t| t.get(terminal))
            .map(|v| v.iter().map(String::as_str).collect())
            .unwrap_or_default()
    }
}

#[test]
fn pin_and_site_filter_resolution_covers_all_rules_and_edge_cases() {
    let candidates = vec![
        SiteCandidate {
            index: 0,
            device: "X1",
            terminal: "a",
            site_key: "left",
            optional_site: false,
            checked_site: true,
        },
        SiteCandidate {
            index: 1,
            device: "X1",
            terminal: "a",
            site_key: "right",
            optional_site: false,
            checked_site: true,
        },
        SiteCandidate {
            index: 2,
            device: "X1",
            terminal: "a",
            site_key: "probe",
            optional_site: true,
            checked_site: true,
        },
        SiteCandidate {
            index: 3,
            device: "X1",
            terminal: "b",
            site_key: "left",
            optional_site: false,
            checked_site: true,
        },
        SiteCandidate {
            index: 4,
            device: "X1",
            terminal: "b",
            site_key: "right",
            optional_site: false,
            checked_site: true,
        },
        SiteCandidate {
            index: 5,
            device: "X1",
            terminal: "b",
            site_key: "probe",
            optional_site: true,
            checked_site: true,
        },
        SiteCandidate {
            index: 6,
            device: "X2",
            terminal: "inp",
            site_key: "left",
            optional_site: false,
            checked_site: true,
        },
        SiteCandidate {
            index: 7,
            device: "X2",
            terminal: "inp",
            site_key: "right",
            optional_site: false,
            checked_site: true,
        },
        SiteCandidate {
            index: 8,
            device: "X2",
            terminal: "inp",
            site_key: "probe",
            optional_site: true,
            checked_site: true,
        },
    ];
    let mut devices = BTreeMap::new();
    devices.insert(
        "X1".into(),
        [
            ("a".into(), vec!["sig".into()]),
            ("b".into(), vec!["sig".into()]),
        ]
        .into(),
    );
    devices.insert("X2".into(), [("inp".into(), vec!["sig".into()])].into());
    let scope = TestScope {
        device_row: false,
        devices: devices.clone(),
    };

    // 1. Default excludes optional sites (`2`, `5`, `8`), preserves physical order.
    let def = resolve_pin_site_filter(&candidates, "sig", None, &scope, false).unwrap();
    assert_eq!(def, vec![0, 1, 3, 4, 6, 7]);

    // 2. `only_sites = ["left"]` expands on EVERY participating pin (both tied pins of X1 AND renamed X2.inp)!
    let only_left = resolve_pin_site_filter(
        &candidates,
        "sig",
        Some(&PinFilter::OnlySites(vec!["left".into()])),
        &scope,
        false,
    )
    .unwrap();
    assert_eq!(only_left, vec![0, 3, 6]);

    // 3. `without_sites = ["right"]` drops `"right"` from every participating pin, keeping `"left"`.
    let without_right = resolve_pin_site_filter(
        &candidates,
        "sig",
        Some(&PinFilter::WithoutSites(vec!["right".into()])),
        &scope,
        false,
    )
    .unwrap();
    assert_eq!(without_right, vec![0, 3, 6]);

    // 4. Bare pin + one of its OPTIONAL sites is ALLOWED in `only`.
    let bare_plus_opt = resolve_pin_site_filter(
        &candidates,
        "sig",
        Some(&PinFilter::Only(vec![
            PinRef::bare("X2", "inp"),
            PinRef::keyed("X2", "inp", "probe"),
        ])),
        &scope,
        false,
    )
    .unwrap();
    assert_eq!(bare_plus_opt, vec![6, 7, 8]);

    // 5. Bare pin + one of its ORDINARY sites is REJECTED as an overlap!
    let err = resolve_pin_site_filter(
        &candidates,
        "sig",
        Some(&PinFilter::Only(vec![
            PinRef::bare("X2", "inp"),
            PinRef::keyed("X2", "inp", "left"),
        ])),
        &scope,
        false,
    )
    .expect_err("bare pin + ordinary site must fail as overlap");
    assert!(
        err.contains("more than once") || err.contains("overlap") || err.contains("already"),
        "{err}"
    );

    // 6. Stale site key rejected EVEN IN `without`.
    let err = resolve_pin_site_filter(
        &candidates,
        "sig",
        Some(&PinFilter::Without(vec![PinRef::keyed(
            "X2", "inp", "stale",
        )])),
        &scope,
        false,
    )
    .expect_err("stale key in without must fail");
    assert!(err.contains("stale"), "{err}");

    // 7. Optional site rejected in `without` AND `without_sites`, explaining it is already excluded.
    let err = resolve_pin_site_filter(
        &candidates,
        "sig",
        Some(&PinFilter::Without(vec![PinRef::keyed(
            "X2", "inp", "probe",
        )])),
        &scope,
        false,
    )
    .expect_err("optional in without must fail");
    assert!(err.contains("optional"), "{err}");

    let err = resolve_pin_site_filter(
        &candidates,
        "sig",
        Some(&PinFilter::WithoutSites(vec!["probe".into()])),
        &scope,
        false,
    )
    .expect_err("optional in without_sites must fail");
    assert!(err.contains("optional"), "{err}");

    // 8. Empty filtered result rejected when `allow_empty_filtered == false`.
    let err = resolve_pin_site_filter(
        &candidates,
        "sig",
        Some(&PinFilter::WithoutSites(vec![
            "left".into(),
            "right".into(),
        ])),
        &scope,
        false,
    )
    .expect_err("empty filtered result must fail");
    assert!(err.contains("no contact") || err.contains("empty"), "{err}");

    // 9. Missing site key on ONE participating pin fails naming occurrence, port, and available names.
    let mut partial = candidates.clone();
    partial.retain(|c| !(c.device == "X2" && c.site_key == "right"));
    let err = resolve_pin_site_filter(
        &partial,
        "sig",
        Some(&PinFilter::OnlySites(vec!["right".into()])),
        &scope,
        false,
    )
    .expect_err("missing key on X2.inp must fail");
    assert!(
        err.contains("X2") && err.contains("inp") && err.contains("left"),
        "{err}"
    );

    // 10. `only_sites` on a device row rejected.
    let dev_scope = TestScope {
        device_row: true,
        devices,
    };
    let err = resolve_pin_site_filter(
        &candidates,
        "sig",
        Some(&PinFilter::OnlySites(vec!["left".into()])),
        &dev_scope,
        false,
    )
    .expect_err("only_sites on device row must fail");
    assert!(err.contains("device") || err.contains("site"), "{err}");
}

#[test]
fn align_lines_quarter_nm_divisibility_off_axis_rail_in_mirrored_frame_and_vertical_refusal() {
    let t = tech("sky130A"); // grid = 5 nm -> 4 * grid = 20 quarter-nm!
    assert_eq!(t.grid(), 5);
    let outline = Rect::new(0, 0, 2000, 2000);
    let lib_a = make_child_cell(
        "cell_a",
        "sky130A",
        outline,
        &[("vss", "m1", Rect::new(0, 0, 2000, 200))],
    );
    let lib_b = make_child_cell(
        "cell_b",
        "sky130A",
        outline,
        &[("vss", "m1", Rect::new(0, 0, 2000, 200))],
    );
    let empty_devices = Devices::default();
    let grounds: Grounds = ["vss".to_string()].into_iter().collect();
    let empty_res = BTreeMap::new();
    let empty_cap = BTreeMap::new();
    let empty_dio = BTreeMap::new();
    let empty_diff = BTreeSet::new();
    let empty_sub = BTreeMap::new();
    let empty_matched = BTreeSet::new();
    let empty_untaken = BTreeMap::new();
    let empty_uncontacted = crate::uncontacted::Circuit::default();
    let empty_units = BTreeMap::new();

    let make_given_and_run =
        |lm_a_qnm: i64, lm_b_qnm: i64, turn_b: i64| -> Result<crate::native::Placement, String> {
            let iface_a = make_checked_interface(
                "cell_a",
                "sky130A",
                outline,
                vec![InterfacePort {
                    name: "vss".into(),
                    single_unnamed_site: true,
                    sites: vec![rect_site(
                        "",
                        "m1",
                        Rect::new(0, 0, 2000, 200),
                        Axis::AXIS_HORIZONTAL,
                        false,
                    )],
                    ..Default::default()
                }],
                vec![Landmark {
                    name: "sig".into(),
                    axis: EnumValue::from(Axis::AXIS_HORIZONTAL),
                    coordinate_quarter_nm: lm_a_qnm,
                    ..Default::default()
                }],
            );
            let iface_b = make_checked_interface(
                "cell_b",
                "sky130A",
                outline,
                vec![InterfacePort {
                    name: "vss".into(),
                    single_unnamed_site: true,
                    sites: vec![rect_site(
                        "",
                        "m1",
                        Rect::new(0, 0, 2000, 200),
                        Axis::AXIS_HORIZONTAL,
                        false,
                    )],
                    ..Default::default()
                }],
                vec![Landmark {
                    name: "sig".into(),
                    axis: EnumValue::from(Axis::AXIS_HORIZONTAL),
                    coordinate_quarter_nm: lm_b_qnm,
                    ..Default::default()
                }],
            );
            let mut modules = BTreeMap::new();
            for n in ["cell_a", "cell_b"] {
                modules.insert(
                    n.into(),
                    Module {
                        name: n.into(),
                        ports: vec![Port {
                            name: "vss".into(),
                            ..Default::default()
                        }],
                        ..Default::default()
                    },
                );
            }
            let mut instances_map = BTreeMap::new();
            instances_map.insert(
                "XA".into(),
                Instance {
                    name: "XA".into(),
                    module: "cell_a".into(),
                    connections: vec![Connection {
                        port: "vss".into(),
                        net: "vss".into(),
                        ..Default::default()
                    }],
                    ..Default::default()
                },
            );
            instances_map.insert(
                "XB".into(),
                Instance {
                    name: "XB".into(),
                    module: "cell_b".into(),
                    connections: vec![Connection {
                        port: "vss".into(),
                        net: "vss".into(),
                        ..Default::default()
                    }],
                    ..Default::default()
                },
            );
            let mut cells_map = BTreeMap::new();
            cells_map.insert("cell_a".into(), lib_a.clone());
            cells_map.insert("cell_b".into(), lib_b.clone());
            let mut iface_map = BTreeMap::new();
            iface_map.insert("XA".into(), iface_a);
            iface_map.insert("XB".into(), iface_b);

            let given = Given {
                tech: &t,
                least: LeastRows::default(),
                devices: &empty_devices,
                grounds: &grounds,
                resistors: &empty_res,
                capacitors: &empty_cap,
                diodes: &empty_dio,
                children: Children {
                    instances: &instances_map,
                    cells: &cells_map,
                    differing: &empty_diff,
                    modules: &modules,
                    subcells: &empty_sub,
                    child_interfaces: Some(&iface_map),
                },
                matched: &empty_matched,
                current: &[],
                single: &[],
                single_at: &[],
                untaken: &empty_untaken,
                uncontacted: &empty_uncontacted,
                script: false,
                rows: (0, 0),
                fill_groups: &[],
                units: &empty_units,
            };
            let fa = Frame {
                name: "fa".into(),
                rows: vec![Native::Instances(Instances {
                    left: vec!["XA".into()],
                    right: None,
                    name: "ra".into(),
                    mirrored: Default::default(),
                    turned: Default::default(),
                    source: None,
                })],
                gaps: vec![],
                images: vec![],
            };
            let fb = Frame {
                name: "fb".into(),
                rows: vec![Native::Instances(Instances {
                    left: vec!["XB".into()],
                    right: None,
                    name: "rb".into(),
                    mirrored: Default::default(),
                    turned: if turn_b != 0 {
                        [("XB".into(), turn_b)].into_iter().collect()
                    } else {
                        Default::default()
                    },
                    source: None,
                })],
                gaps: vec![],
                images: vec![],
            };
            let links = vec![DeclaredAlignLink {
                frame: 1,
                reference: 0,
                anchor: DeclaredAlignAnchor::Landmark {
                    instance: "XB".into(),
                    landmark: "sig".into(),
                },
                ref_anchor: DeclaredAlignAnchor::Landmark {
                    instance: "XA".into(),
                    landmark: "sig".into(),
                },
            }];
            place_frames_linked(
                &given,
                &[Some(fa), Some(fb)],
                &[StatedGap::AtLeast(0)],
                &Value::None,
                &links,
                &[],
                None,
                None,
                &[],
                &[],
            )
            .map_err(|f| format!("{f:?}"))
        };

    // 1. 410 quarter-nm vs 390 quarter-nm on 5 nm grid (4 * 5 = 20): diff = 20 -> aligns with 5 nm shift!
    let ok = make_given_and_run(410, 390, 0).expect("410 and 390 must align with 5 nm shift");
    let xa_lm = ok.rows[0].placed_instances[0].landmarks[0].coordinate_quarter_nm;
    let xb_lm = ok.rows[1].placed_instances[0].landmarks[0].coordinate_quarter_nm;
    assert_eq!(xa_lm, xb_lm, "landmarks must align exactly");
    assert_eq!(ok.rows[1].offset - ok.rows[0].offset, 5, "exact 5 nm shift");

    // 2. 410 quarter-nm vs 400 quarter-nm on 5 nm grid: diff = 10 quarter-nm (2.5 nm) -> REFUSED with values and grid!
    let err = make_given_and_run(410, 400, 0).expect_err("410 and 400 must fail grid divisibility");
    assert!(
        err.contains("XA") && err.contains("XB") && err.contains("5"),
        "expected occurrences and grid in error: {err}"
    );

    // 3. Transformed vertical line (XB turned 90 deg) -> REFUSED in `align_lines`!
    let err = make_given_and_run(410, 390, 90).expect_err("vertical landmark must be refused");
    assert!(err.contains("vertical"), "{err}");

    // 4. Off-axis rail alignment in a mirrored (`images`) frame:
    //    Frame 0 has a top-to-bottom mirrored pair of NMOS rows (`n_top`, `n_bot`)
    //    plus an off-axis `top_r` tap rail above `n_top`; Frame 1 aligns its rail
    //    `r1` with frame 0's off-axis rail `top_r`, translating the frame cleanly
    //    while preserving mirror symmetry of `n_top` and `n_bot` about frame 0's own axis!
    let mos_devices = crate::fixtures::nmos(
        t.pdk(),
        &[("M1", "vss", "g1", "d1", 1), ("M2", "vss", "g2", "d2", 1)],
    );
    let iface_b = make_checked_interface(
        "cell_b",
        "sky130A",
        outline,
        vec![InterfacePort {
            name: "vss".into(),
            single_unnamed_site: true,
            sites: vec![rect_site(
                "",
                "m1",
                Rect::new(0, 0, 2000, 200),
                Axis::AXIS_HORIZONTAL,
                false,
            )],
            ..Default::default()
        }],
        vec![],
    );
    let mut modules = BTreeMap::new();
    modules.insert(
        "cell_b".into(),
        Module {
            name: "cell_b".into(),
            ports: vec![Port {
                name: "vss".into(),
                ..Default::default()
            }],
            ..Default::default()
        },
    );
    let mut instances_map = BTreeMap::new();
    instances_map.insert(
        "XB".into(),
        Instance {
            name: "XB".into(),
            module: "cell_b".into(),
            connections: vec![Connection {
                port: "vss".into(),
                net: "vss".into(),
                ..Default::default()
            }],
            ..Default::default()
        },
    );
    let mut cells_map = BTreeMap::new();
    cells_map.insert("cell_b".into(), lib_b);
    let mut iface_map = BTreeMap::new();
    iface_map.insert("XB".into(), iface_b);
    let given = Given {
        tech: &t,
        least: LeastRows::default(),
        devices: &mos_devices,
        grounds: &grounds,
        resistors: &empty_res,
        capacitors: &empty_cap,
        diodes: &empty_dio,
        children: Children {
            instances: &instances_map,
            cells: &cells_map,
            differing: &empty_diff,
            modules: &modules,
            subcells: &empty_sub,
            child_interfaces: Some(&iface_map),
        },
        matched: &empty_matched,
        current: &[],
        single: &[],
        single_at: &[],
        untaken: &empty_untaken,
        uncontacted: &empty_uncontacted,
        script: false,
        rows: (0, 0),
        fill_groups: &[],
        units: &empty_units,
    };
    let tap = |name: &str| {
        let mut t_row = Taps::on("vss");
        t_row.name = name.into();
        Native::Cell(CellRow::Taps(t_row))
    };
    let f0 = Frame {
        name: "f0".into(),
        rows: vec![
            tap("top_r"),
            Native::Cell(crate::fixtures::transistors(
                "M1",
                "n_top",
                crate::fixtures::sd("up"),
            )),
            Native::Cell(crate::fixtures::transistors(
                "M2",
                "n_bot",
                crate::fixtures::sd("down"),
            )),
        ],
        gaps: vec![StatedGap::Nm(200), StatedGap::Nm(200)],
        images: vec![RowImage {
            a: 1,
            b: 2,
            across: false,
        }],
    };
    let f1 = Frame {
        name: "f1".into(),
        rows: vec![
            tap("r1"),
            Native::Instances(Instances {
                left: vec!["XB".into()],
                right: None,
                name: "rb".into(),
                mirrored: Default::default(),
                turned: Default::default(),
                source: None,
            }),
        ],
        gaps: vec![StatedGap::Nm(200)],
        images: vec![],
    };
    let links = vec![DeclaredAlignLink {
        frame: 1,
        reference: 0,
        anchor: DeclaredAlignAnchor::Row("r1".into()),
        ref_anchor: DeclaredAlignAnchor::Row("top_r".into()),
    }];
    let placed = place_frames_linked(
        &given,
        &[Some(f0), Some(f1)],
        &[StatedGap::AtLeast(0)],
        &Value::None,
        &links,
        &[],
        None,
        None,
        &[],
        &[],
    )
    .unwrap_or_else(|e| panic!("off-axis rail in mirrored frame must succeed: {e:?}"));
    let rail_mid = |name: &str| -> i64 {
        let row = placed.rows.iter().find(|r| r.name == name).unwrap();
        let rect = row.rail.as_ref().unwrap().shape.rect;
        rect.y0 + rect.y1
    };
    // Verify `r1` aligned with `top_r` AND `n_top`/`n_bot` remain exact
    // top-to-bottom mirror images about `f0`'s own axis!
    assert_eq!(rail_mid("r1"), rail_mid("top_r"));
    let row_top = placed.rows.iter().find(|r| r.name == "n_top").unwrap();
    let row_bot = placed.rows.iter().find(|r| r.name == "n_bot").unwrap();
    assert_eq!(
        row_top.active.height(),
        row_bot.active.height(),
        "mirrored transistor rows keep equal active height"
    );
    assert_eq!(
        row_top.envelope.height(),
        row_bot.envelope.height(),
        "mirrored transistor rows keep equal envelope height"
    );
    let orig_gap = row_top.active.y0 - row_bot.active.y1;
    // Also place `f0` as frame 1 (so the mirrored frame itself is translated!)
    // aligning its off-axis rail `top_r` to `f1`'s rail `r1`: the whole frame
    // translates while preserving exact mirror symmetry about `f0`'s own axis.
    let f0_second = Frame {
        name: "f0".into(),
        rows: vec![
            tap("top_r"),
            Native::Cell(crate::fixtures::transistors(
                "M1",
                "n_top",
                crate::fixtures::sd("up"),
            )),
            Native::Cell(crate::fixtures::transistors(
                "M2",
                "n_bot",
                crate::fixtures::sd("down"),
            )),
        ],
        gaps: vec![StatedGap::Nm(200), StatedGap::Nm(200)],
        images: vec![RowImage {
            a: 1,
            b: 2,
            across: false,
        }],
    };
    let f1_first = Frame {
        name: "f1".into(),
        rows: vec![
            tap("r1"),
            Native::Instances(Instances {
                left: vec!["XB".into()],
                right: None,
                name: "rb".into(),
                mirrored: Default::default(),
                turned: Default::default(),
                source: None,
            }),
        ],
        gaps: vec![StatedGap::Nm(200)],
        images: vec![],
    };
    let placed_moved = place_frames_linked(
        &given,
        &[Some(f1_first), Some(f0_second)],
        &[StatedGap::AtLeast(0)],
        &Value::None,
        &[DeclaredAlignLink {
            frame: 1,
            reference: 0,
            anchor: DeclaredAlignAnchor::Row("top_r".into()),
            ref_anchor: DeclaredAlignAnchor::Row("r1".into()),
        }],
        &[],
        None,
        None,
        &[],
        &[],
    )
    .unwrap_or_else(|e| panic!("translating mirrored frame via off-axis rail must succeed: {e:?}"));
    let moved_rail_mid = |name: &str| -> i64 {
        let row = placed_moved.rows.iter().find(|r| r.name == name).unwrap();
        let rect = row.rail.as_ref().unwrap().shape.rect;
        rect.y0 + rect.y1
    };
    assert_eq!(moved_rail_mid("top_r"), moved_rail_mid("r1"));
    let m_top = placed_moved
        .rows
        .iter()
        .find(|r| r.name == "n_top")
        .unwrap();
    let m_bot = placed_moved
        .rows
        .iter()
        .find(|r| r.name == "n_bot")
        .unwrap();
    assert_eq!(m_top.active.y0 - m_bot.active.y1, orig_gap);
    assert_eq!(m_top.active.height(), m_bot.active.height());
}

#[test]
fn designated_conductor_strip_transforms_across_all_orientations_and_preserves_midline() {
    let t = tech("gf180mcuD");
    // L-shaped site: vertical designated strip x = 3915..4000, y = 200..3805
    // (centre 3957.5 nm = 15830 quarter-nm) inside L-shape bounding box
    // x = 3915..4195, y = 200..3805 (bbox centre 4055 nm = 16220 quarter-nm).
    let l_region = Region::from_rects([
        Rect::new(3915, 200, 4000, 3805),
        Rect::new(4000, 200, 4195, 600),
    ])
    .unwrap();
    assert!(!l_region.is_rectangle());
    let strip_local = Rect::new(3915, 200, 4000, 3805);
    let strip_mid_local_qnm: i64 = 2 * (3915 + 4000); // 15830 quarter-nm (3957.5 nm)
    assert_eq!(strip_mid_local_qnm, 15830);

    let geom = Geometry {
        shapes: vec![
            ProtoShape {
                layer: "m3".into(),
                net: "vss".into(),
                rect: MessageField::some(rect_msg(3915, 200, 4000, 3805)),
                ..Default::default()
            },
            ProtoShape {
                layer: "m3".into(),
                net: "vss".into(),
                rect: MessageField::some(rect_msg(4000, 200, 4195, 600)),
                ..Default::default()
            },
        ],
        pins: vec![ProtoPin {
            net: "vss".into(),
            layer: "m3".into(),
            rect: MessageField::some(rect_msg(3915, 200, 4195, 3805)),
            ..Default::default()
        }],
        ..Default::default()
    };
    let lib = Library {
        top: "leaf_l".into(),
        pdk: "gf180mcuD".into(),
        cells: vec![Cell {
            name: "leaf_l".into(),
            body: Some(cell::Body::Geometry(Box::new(geom))),
            ..Default::default()
        }],
        ..Default::default()
    };
    let iface = PhysicalInterface {
        format_version: physical_interface::FORMAT_VERSION,
        semantics_version: physical_interface::SEMANTICS_VERSION,
        identity: MessageField::some(InterfaceIdentity {
            target_label: "@@//test:leaf_l".into(),
            pdk: "gf180mcuD".into(),
            top_cell: "leaf_l".into(),
            unchecked: false,
            ..Default::default()
        }),
        outline: MessageField::some(rect_msg(0, 0, 4200, 4000)),
        ports: vec![InterfacePort {
            name: "vss".into(),
            single_unnamed_site: true,
            sites: vec![Site {
                key: String::new(),
                layer: "m3".into(),
                region: MessageField::some(l_region.to_proto()),
                straight_orientation: EnumValue::from(Axis::AXIS_UNSPECIFIED),
                designated: MessageField::some(DesignatedConductor {
                    orientation: EnumValue::from(Axis::AXIS_VERTICAL),
                    x0: strip_local.x0,
                    y0: strip_local.y0,
                    x1: strip_local.x1,
                    y1: strip_local.y1,
                    ..Default::default()
                }),
                ..Default::default()
            }],
            ..Default::default()
        }],
        ..Default::default()
    };

    let mut modules = BTreeMap::new();
    modules.insert(
        "leaf_l".into(),
        Module {
            name: "leaf_l".into(),
            ports: vec![Port {
                name: "vss".into(),
                ..Default::default()
            }],
            ..Default::default()
        },
    );
    let mut instances_map = BTreeMap::new();
    instances_map.insert(
        "X1".into(),
        Instance {
            name: "X1".into(),
            module: "leaf_l".into(),
            connections: vec![Connection {
                port: "vss".into(),
                net: "vss".into(),
                ..Default::default()
            }],
            ..Default::default()
        },
    );
    let mut cells_map = BTreeMap::new();
    cells_map.insert("leaf_l".into(), lib);
    let mut iface_map = BTreeMap::new();
    iface_map.insert("X1".into(), iface);

    for mirrored in [false, true] {
        for turn in [0_i64, 90, 180, 270] {
            let row = Instances {
                left: vec!["X1".into()],
                right: None,
                name: "r0".into(),
                mirrored: if mirrored {
                    vec!["X1".into()].into_iter().collect()
                } else {
                    Default::default()
                },
                turned: if turn != 0 {
                    [("X1".into(), turn)].into_iter().collect()
                } else {
                    Default::default()
                },
                source: None,
            };
            let children = Children {
                instances: &instances_map,
                cells: &cells_map,
                differing: &BTreeSet::new(),
                modules: &modules,
                subcells: &BTreeMap::new(),
                child_interfaces: Some(&iface_map),
            };
            let drawn = instances::drawn(&t, LeastRows::default(), &children, &row)
                .unwrap_or_else(|e| panic!("mirrored={mirrored} turn={turn}: {e}"));
            let placed = &drawn.cells[0];
            let tf = Transform {
                x: placed.transform.x,
                y: placed.transform.y,
                rotation: placed.transform.rotation,
                mirror: placed.transform.mirror,
            };
            let vss_pin = placed
                .pins
                .iter()
                .find(|p| p.port == "vss")
                .expect("vss pin");
            let expected_strip = tf.rect(&strip_local);
            let (expected_axis, expected_q) = physical_interface::transform_line_quarter_nm(
                Axis::AXIS_VERTICAL,
                strip_mid_local_qnm,
                &tf,
            )
            .unwrap();
            assert_eq!(
                vss_pin.site_orientation, expected_axis,
                "mirrored={mirrored} turn={turn}"
            );
            assert_eq!(
                vss_pin.site_designated_rect,
                Some(expected_strip),
                "mirrored={mirrored} turn={turn}"
            );
            let strip = physical_interface::placed_site_strip_rect(
                vss_pin.site_orientation,
                vss_pin.site_designated_rect,
                vss_pin.site_region.as_ref(),
            )
            .expect("designated strip resolves");
            assert_eq!(strip, expected_strip);
            let actual_q =
                physical_interface::rect_midline_quarter_nm(strip, vss_pin.site_orientation)
                    .expect("strip midline");
            assert_eq!(actual_q, expected_q, "mirrored={mirrored} turn={turn}");
            let bbox_q = physical_interface::rect_midline_quarter_nm(
                vss_pin.shape.rect,
                vss_pin.site_orientation,
            )
            .expect("bbox midline");
            assert_ne!(
                actual_q, bbox_q,
                "designated strip midline must differ from L-shape bbox centre"
            );
        }
    }
}

#[test]
fn subcell_twice_axis_y_propagated_and_transformed_across_orientations() {
    let t = tech("sky130A");
    let make_lib = |twice_axis_y: Option<i64>| Library {
        pdk: "sky130A".into(),
        top: "sub_unit".into(),
        cells: vec![Cell {
            name: "sub_unit".into(),
            body: Some(cell::Body::Geometry(Box::new(Geometry {
                shapes: vec![ProtoShape {
                    layer: "m1".into(),
                    net: "vss".into(),
                    rect: MessageField::some(rect_msg(0, 0, 2000, 2400)),
                    ..Default::default()
                }],
                pins: vec![ProtoPin {
                    layer: "m1".into(),
                    net: "vss".into(),
                    rect: MessageField::some(rect_msg(0, 0, 2000, 200)),
                    ..Default::default()
                }],
                twice_axis_y,
                ..Default::default()
            }))),
            ..Default::default()
        }],
        ..Default::default()
    };

    let mut modules = BTreeMap::new();
    modules.insert(
        "sub_unit".into(),
        Module {
            name: "sub_unit".into(),
            ports: vec![Port {
                name: "vss".into(),
                ..Default::default()
            }],
            ..Default::default()
        },
    );
    let mut instances_map = BTreeMap::new();
    instances_map.insert(
        "S1".into(),
        Instance {
            name: "S1".into(),
            module: "sub_unit".into(),
            connections: vec![Connection {
                port: "vss".into(),
                net: "vss".into(),
                ..Default::default()
            }],
            ..Default::default()
        },
    );
    let mut subcells_map = BTreeMap::new();
    subcells_map.insert(
        "S1".into(),
        instances::Subcell {
            ports: ["vss".into()].into_iter().collect(),
            axis: false,
            paired: false,
            member: false,
            interface: None,
        },
    );
    let empty_subcells = BTreeMap::new();

    let run_case = |twice_axis_y: Option<i64>, turn: i64, is_subcell: bool| -> Option<i64> {
        let mut cells_map = BTreeMap::new();
        cells_map.insert("sub_unit".into(), make_lib(twice_axis_y));
        let row = Instances {
            left: vec!["S1".into()],
            right: None,
            name: "stage".into(),
            mirrored: Default::default(),
            turned: if turn != 0 {
                [("S1".into(), turn)].into_iter().collect()
            } else {
                Default::default()
            },
            source: None,
        };
        let children = Children {
            instances: &instances_map,
            cells: &cells_map,
            differing: &BTreeSet::new(),
            modules: &modules,
            subcells: if is_subcell {
                &subcells_map
            } else {
                &empty_subcells
            },
            child_interfaces: None,
        };
        let drawn = instances::drawn(&t, LeastRows::default(), &children, &row).expect("drawn");
        drawn.cells[0].subcell_twice_axis_y
    };

    // Upright subcell (height 2400 nm, own twice_axis_y = 2800 -> local y = 1400 nm):
    assert_eq!(run_case(Some(2800), 0, true), Some(2800));
    // Turned 180 deg (height 2400 nm -> placed y = 2400 - 1400 = 1000 nm -> twice = 2000):
    assert_eq!(run_case(Some(2800), 180, true), Some(2000));
    // Turned 90 deg lays axis across -> None:
    assert_eq!(run_case(Some(2800), 90, true), None);
    // Subcell with no recorded twice_axis_y -> None:
    assert_eq!(run_case(None, 0, true), None);
    // Regular schematic instance (not a private subcell) -> None:
    assert_eq!(run_case(Some(2800), 0, false), None);
}

#[test]
fn midline_pair_across_rows_accepts_pinned_gaps_and_rejects_free_or_auto_gaps() {
    let t = tech("gf180mcuD");
    let mos_devices = crate::fixtures::nmos(
        t.pdk(),
        &[("M1", "vss", "g1", "d1", 1), ("M2", "vss", "g2", "d2", 1)],
    );
    let grounds: Grounds = ["vss".to_string()].into_iter().collect();
    let empty_modules = BTreeMap::new();
    let empty_instances = BTreeMap::new();
    let empty_cells = BTreeMap::new();
    let empty_differing = BTreeSet::new();
    let empty_subcells = BTreeMap::new();
    let empty_res = BTreeMap::new();
    let empty_cap = BTreeMap::new();
    let empty_dio = BTreeMap::new();
    let empty_matched = BTreeSet::new();
    let empty_untaken = BTreeMap::new();
    let empty_uncontacted = crate::uncontacted::Circuit::default();
    let empty_units = BTreeMap::new();
    let given = Given {
        tech: &t,
        least: LeastRows::default(),
        devices: &mos_devices,
        grounds: &grounds,
        resistors: &empty_res,
        capacitors: &empty_cap,
        diodes: &empty_dio,
        children: Children {
            instances: &empty_instances,
            cells: &empty_cells,
            differing: &empty_differing,
            modules: &empty_modules,
            subcells: &empty_subcells,
            child_interfaces: None,
        },
        matched: &empty_matched,
        current: &[],
        single: &[],
        single_at: &[],
        untaken: &empty_untaken,
        uncontacted: &empty_uncontacted,
        script: false,
        rows: (0, 0),
        fill_groups: &[],
        units: &empty_units,
    };
    let tap = |name: &str, net: &str| {
        let mut r = Taps::on(net);
        r.name = name.into();
        Native::Cell(CellRow::Taps(r))
    };
    let run_with_gaps = |gaps: Vec<StatedGap>| {
        let f0 = Frame {
            name: "f0".into(),
            rows: vec![
                tap("vdd", "vss"),
                Native::Cell(crate::fixtures::transistors(
                    "M1",
                    "pmos",
                    crate::fixtures::sd("up"),
                )),
                tap("vss", "vss"),
            ],
            gaps,
            images: vec![],
        };
        let f1 = Frame {
            name: "f1".into(),
            rows: vec![
                Native::Cell(crate::fixtures::transistors(
                    "M2",
                    "nmos",
                    crate::fixtures::sd("down"),
                )),
                tap("s", "vss"),
            ],
            gaps: vec![],
            images: vec![],
        };
        let links = vec![DeclaredAlignLink {
            frame: 1,
            reference: 0,
            anchor: DeclaredAlignAnchor::Row("s".into()),
            ref_anchor: DeclaredAlignAnchor::MidlinePair(
                Box::new(DeclaredAlignAnchor::Row("vdd".into())),
                Box::new(DeclaredAlignAnchor::Row("vss".into())),
            ),
        }];
        place_frames_linked(
            &given,
            &[Some(f0), Some(f1)],
            &[StatedGap::AtLeast(0)],
            &Value::None,
            &links,
            &[],
            None,
            None,
            &[],
            &[],
        )
    };

    // All pinned gaps succeed and place `s` at the exact midpoint of `vdd` and `vss`.
    let placed = run_with_gaps(vec![StatedGap::Nm(2000), StatedGap::Nm(2000)])
        .unwrap_or_else(|e| panic!("all pinned gaps must succeed: {e:?}"));
    let mid_twice = |name: &str| -> i64 {
        let r = placed.rows.iter().find(|r| r.name == name).unwrap();
        let rect = r.rail.as_ref().unwrap().shape.rect;
        rect.y0 + rect.y1
    };
    assert_eq!(mid_twice("vdd") + mid_twice("vss"), 2 * mid_twice("s"));

    // Empty gaps, `AtLeast`, or non-pinned `"auto"` gaps between the two rows are refused.
    for (label, gaps) in [
        ("empty gaps", vec![]),
        (
            "at-least gap",
            vec![StatedGap::Nm(2000), StatedGap::AtLeast(2000)],
        ),
        (
            "auto gap",
            vec![
                StatedGap::Nm(2000),
                StatedGap::Other(Value::Str("auto".into())),
            ],
        ),
    ] {
        let err = run_with_gaps(gaps).expect_err(&format!("{label} must fail"));
        let msg = format!("{err:?}");
        assert!(
            msg.contains("depends on a free gap")
                || msg.contains("free gap")
                || msg.contains("auto"),
            "{label}: unexpected error: {msg}"
        );
    }
}

#[test]
fn private_subcell_interface_projects_is_subcell_whole_forward_origins_and_landmarks() {
    use physical_interface_rust_proto::ledare::{
        Requirement, SiteOrigin, WholeForwardRequirement, requirement,
    };

    let t = tech("gf180mcuD");
    let outline = Rect::new(0, 0, 4000, 3000);
    let lib = make_child_cell(
        "sub_cell",
        "gf180mcuD",
        outline,
        &[
            ("vdd", "m3", Rect::new(100, 200, 900, 500)),
            ("vss", "m3", Rect::new(100, 1000, 900, 1400)),
        ],
    );
    let vss_reg = Region::from_rects([
        Rect::new(100, 1000, 400, 1400),
        Rect::new(400, 1000, 900, 1150),
    ])
    .unwrap();
    let sub_iface = PhysicalInterface {
        format_version: physical_interface::FORMAT_VERSION,
        semantics_version: physical_interface::SEMANTICS_VERSION,
        outline: MessageField::some(rect_msg(0, 0, 4000, 3000)),
        ports: vec![
            InterfacePort {
                name: "vdd".into(),
                single_unnamed_site: false,
                sites: vec![
                    Site {
                        key: "main".into(),
                        layer: "m3".into(),
                        region: MessageField::some(
                            Region::from_rects([Rect::new(100, 200, 500, 500)])
                                .unwrap()
                                .to_proto(),
                        ),
                        straight_orientation: EnumValue::from(Axis::AXIS_HORIZONTAL),
                        optional_site: false,
                        ..Default::default()
                    },
                    Site {
                        key: "aux".into(),
                        layer: "m3".into(),
                        region: MessageField::some(
                            Region::from_rects([Rect::new(600, 200, 900, 500)])
                                .unwrap()
                                .to_proto(),
                        ),
                        straight_orientation: EnumValue::from(Axis::AXIS_HORIZONTAL),
                        optional_site: true,
                        ..Default::default()
                    },
                ],
                ..Default::default()
            },
            InterfacePort {
                name: "vss".into(),
                single_unnamed_site: true,
                sites: vec![Site {
                    key: String::new(),
                    layer: "m3".into(),
                    region: MessageField::some(vss_reg.to_proto()),
                    straight_orientation: EnumValue::from(Axis::AXIS_UNSPECIFIED),
                    designated: MessageField::some(DesignatedConductor {
                        orientation: EnumValue::from(Axis::AXIS_VERTICAL),
                        x0: 100,
                        y0: 1000,
                        x1: 400,
                        y1: 1400,
                        ..Default::default()
                    }),
                    origins: vec![SiteOrigin {
                        instance: "XD".into(),
                        port: "vss".into(),
                        site_key: String::new(),
                        ..Default::default()
                    }],
                    ..Default::default()
                }],
                ..Default::default()
            },
        ],
        landmarks: vec![Landmark {
            name: "mid".into(),
            axis: EnumValue::from(Axis::AXIS_HORIZONTAL),
            coordinate_quarter_nm: 6000,
            ..Default::default()
        }],
        requirements: vec![Requirement {
            port: "vss".into(),
            kind: Some(requirement::Kind::WholeForward(Box::new(
                WholeForwardRequirement {
                    instance: "XD".into(),
                    child_port: "vss".into(),
                    site_keys: vec![String::new()],
                    ..Default::default()
                },
            ))),
            ..Default::default()
        }],
        ..Default::default()
    };

    let mut cells_map = BTreeMap::new();
    cells_map.insert("sub_cell".into(), lib);
    let mut subcells_map = BTreeMap::new();
    subcells_map.insert(
        "sub_cell".into(),
        instances::Subcell {
            ports: ["vdd".into(), "vss".into()].into_iter().collect(),
            axis: false,
            paired: false,
            member: false,
            interface: Some(sub_iface),
        },
    );
    let mos_devices = crate::fixtures::nmos(t.pdk(), &[("M1", "vss", "g1", "d1", 1)]);
    let grounds: Grounds = ["vss".to_string()].into_iter().collect();
    let empty_res = BTreeMap::new();
    let empty_cap = BTreeMap::new();
    let empty_dio = BTreeMap::new();
    let empty_diff = BTreeSet::new();
    let mut sub_mods = BTreeMap::new();
    sub_mods.insert(
        "sub_cell".into(),
        Module {
            name: "sub_cell".into(),
            ports: vec![
                Port {
                    name: "vdd".into(),
                    ..Default::default()
                },
                Port {
                    name: "vss".into(),
                    ..Default::default()
                },
            ],
            ..Default::default()
        },
    );
    let mut sub_insts = BTreeMap::new();
    sub_insts.insert(
        "sub_cell".into(),
        Instance {
            name: "sub_cell".into(),
            module: "sub_cell".into(),
            connections: vec![
                Connection {
                    port: "vdd".into(),
                    net: "vdd".into(),
                    ..Default::default()
                },
                Connection {
                    port: "vss".into(),
                    net: "vss".into(),
                    ..Default::default()
                },
            ],
            ..Default::default()
        },
    );
    let empty_matched = BTreeSet::new();
    let empty_untaken = BTreeMap::new();
    let empty_uncontacted = crate::uncontacted::Circuit::default();
    let empty_units = BTreeMap::new();
    let given = Given {
        tech: &t,
        least: LeastRows::default(),
        devices: &mos_devices,
        grounds: &grounds,
        resistors: &empty_res,
        capacitors: &empty_cap,
        diodes: &empty_dio,
        children: Children {
            instances: &sub_insts,
            cells: &cells_map,
            differing: &empty_diff,
            modules: &sub_mods,
            subcells: &subcells_map,
            child_interfaces: None,
        },
        matched: &empty_matched,
        current: &[],
        single: &[],
        single_at: &[],
        untaken: &empty_untaken,
        uncontacted: &empty_uncontacted,
        script: false,
        rows: (0, 0),
        fill_groups: &[],
        units: &empty_units,
    };
    let frame = Frame {
        name: "f0".into(),
        rows: vec![Native::Instances(Instances {
            left: vec!["sub_cell".into()],
            right: None,
            name: "s_row".into(),
            mirrored: Default::default(),
            turned: Default::default(),
            source: None,
        })],
        gaps: vec![],
        images: vec![],
    };
    let mut tap_vss = Taps::on("vss");
    tap_vss.name = "t_vss".into();
    let frame_side = Frame {
        name: "f1".into(),
        rows: vec![
            Native::Cell(crate::fixtures::transistors(
                "M1",
                "n_dummy",
                crate::fixtures::sd("up"),
            )),
            Native::Cell(CellRow::Taps(tap_vss)),
        ],
        gaps: vec![StatedGap::Nm(200)],
        images: vec![],
    };
    let placed = place_frames_linked(
        &given,
        &[Some(frame), Some(frame_side)],
        &[StatedGap::AtLeast(0)],
        &Value::Str("bottom".into()),
        &[],
        &[],
        None,
        None,
        &[],
        &[],
    )
    .expect("private subcell row placement must succeed");
    let row = &placed.rows[0];
    assert_eq!(row.placed_instances.len(), 1);
    let pi = &row.placed_instances[0];
    assert_eq!(pi.instance, "sub_cell");
    assert!(pi.is_subcell);
    assert_eq!(pi.landmarks.len(), 1);
    assert_eq!(pi.landmarks[0].name, "mid");
    assert_eq!(pi.ports.len(), 2);

    let vdd_port = pi.ports.iter().find(|p| p.name == "vdd").expect("vdd port");
    assert!(!vdd_port.single_unnamed_site);
    assert!(vdd_port.whole_forward.is_none());
    assert_eq!(vdd_port.site_keys, vec!["main", "aux"]);

    let vss_port = pi.ports.iter().find(|p| p.name == "vss").expect("vss port");
    assert!(vss_port.single_unnamed_site);
    let wf = vss_port
        .whole_forward
        .as_ref()
        .expect("whole_forward on vss");
    assert_eq!(wf.instance, "XD");
    assert_eq!(wf.child_port, "vss");

    let vss_pin = row
        .contacts
        .iter()
        .find(|p| p.device == "sub_cell" && p.terminal == "vss")
        .expect("vss contact");
    assert_eq!(vss_pin.site_designated_orientation, Axis::AXIS_VERTICAL);
    assert_eq!(vss_pin.site_origins.len(), 1);
    assert_eq!(vss_pin.site_origins[0].instance, "XD");
    assert_eq!(vss_pin.site_origins[0].port, "vss");

    let vdd_main = row
        .contacts
        .iter()
        .find(|p| p.device == "sub_cell" && p.terminal == "vdd" && p.site_key == "main")
        .expect("vdd main");
    let vdd_aux = row
        .contacts
        .iter()
        .find(|p| p.device == "sub_cell" && p.terminal == "vdd" && p.site_key == "aux")
        .expect("vdd aux");
    assert!(!vdd_main.optional_site);
    assert!(vdd_aux.optional_site);
    assert!(
        vdd_main.site_origins.is_empty(),
        "private native site must not fabricate subcell SiteOrigin"
    );
}

#[test]
fn checked_continuable_strips_and_ends_transform_across_all_8_orientations_both_axes() {
    use circuit_rust_proto::ledare::port;
    use physical_interface_rust_proto::ledare::MatingEnd;

    let t = tech("sky130A");
    let outline = Rect::new(0, 0, 2000, 2000);
    // Horizontal one-ended strip on right edge (m1, width 400, depth 1000) and
    // vertical two-ended strip spanning bottom..top (m2, width 400, depth 2000).
    let h_strip = Rect::new(1000, 200, 2000, 600);
    let v_strip = Rect::new(600, 0, 1000, 2000);
    let lib = make_child_cell(
        "leaf_cont",
        "sky130A",
        outline,
        &[("h", "m1", h_strip), ("v", "m2", v_strip)],
    );
    let mut h_site = rect_site("", "m1", h_strip, Axis::AXIS_HORIZONTAL, false);
    h_site.designated = MessageField::some(DesignatedConductor {
        x0: h_strip.x0,
        y0: h_strip.y0,
        x1: h_strip.x1,
        y1: h_strip.y1,
        orientation: EnumValue::from(Axis::AXIS_HORIZONTAL),
        mating_ends: vec![MatingEnd {
            side: EnumValue::from(port::Edge::RIGHT),
            continuable: true,
            ..Default::default()
        }],
        ..Default::default()
    });
    let mut v_site = rect_site("", "m2", v_strip, Axis::AXIS_VERTICAL, false);
    v_site.designated = MessageField::some(DesignatedConductor {
        x0: v_strip.x0,
        y0: v_strip.y0,
        x1: v_strip.x1,
        y1: v_strip.y1,
        orientation: EnumValue::from(Axis::AXIS_VERTICAL),
        mating_ends: vec![
            MatingEnd {
                side: EnumValue::from(port::Edge::BOTTOM),
                continuable: true,
                ..Default::default()
            },
            MatingEnd {
                side: EnumValue::from(port::Edge::TOP),
                continuable: true,
                ..Default::default()
            },
        ],
        ..Default::default()
    });
    let iface = make_checked_interface(
        "leaf_cont",
        "sky130A",
        outline,
        vec![
            InterfacePort {
                name: "h".into(),
                single_unnamed_site: true,
                sites: vec![h_site],
                ..Default::default()
            },
            InterfacePort {
                name: "v".into(),
                single_unnamed_site: true,
                sites: vec![v_site],
                ..Default::default()
            },
        ],
        vec![],
    );
    let mut modules = BTreeMap::new();
    modules.insert(
        "leaf_cont".into(),
        Module {
            name: "leaf_cont".into(),
            ports: vec![
                Port {
                    name: "h".into(),
                    ..Default::default()
                },
                Port {
                    name: "v".into(),
                    ..Default::default()
                },
            ],
            ..Default::default()
        },
    );
    let mut instances_map = BTreeMap::new();
    instances_map.insert(
        "X1".into(),
        Instance {
            name: "X1".into(),
            module: "leaf_cont".into(),
            connections: vec![
                Connection {
                    port: "h".into(),
                    net: "h".into(),
                    ..Default::default()
                },
                Connection {
                    port: "v".into(),
                    net: "v".into(),
                    ..Default::default()
                },
            ],
            ..Default::default()
        },
    );
    let mut cells_map = BTreeMap::new();
    cells_map.insert("leaf_cont".into(), lib);
    let mut iface_map = BTreeMap::new();
    iface_map.insert("X1".into(), iface);

    let transform_edge = |edge: port::Edge, tf: &Transform| -> port::Edge {
        let (dx, dy) = match edge {
            port::Edge::RIGHT => (1_i64, 0_i64),
            port::Edge::LEFT => (-1, 0),
            port::Edge::TOP => (0, 1),
            port::Edge::BOTTOM => (0, -1),
            port::Edge::EDGE_UNSPECIFIED => unreachable!(),
        };
        let (x0, y0) = tf.point(0, 0);
        let (x1, y1) = tf.point(dx, dy);
        match (x1 - x0, y1 - y0) {
            (1, 0) => port::Edge::RIGHT,
            (-1, 0) => port::Edge::LEFT,
            (0, 1) => port::Edge::TOP,
            (0, -1) => port::Edge::BOTTOM,
            other => panic!("unexpected transformed unit normal {other:?}"),
        }
    };

    for mirrored in [false, true] {
        for turn in [0_i64, 90, 180, 270] {
            let row = Instances {
                left: vec!["X1".into()],
                right: None,
                name: "r0".into(),
                mirrored: if mirrored {
                    vec!["X1".into()].into_iter().collect()
                } else {
                    Default::default()
                },
                turned: if turn != 0 {
                    [("X1".into(), turn)].into_iter().collect()
                } else {
                    Default::default()
                },
                source: None,
            };
            let children = Children {
                instances: &instances_map,
                cells: &cells_map,
                differing: &BTreeSet::new(),
                modules: &modules,
                subcells: &BTreeMap::new(),
                child_interfaces: Some(&iface_map),
            };
            let drawn = instances::drawn(&t, LeastRows::default(), &children, &row)
                .unwrap_or_else(|e| panic!("mirrored={mirrored} turn={turn}: {e}"));
            let placed = &drawn.cells[0];
            let tf = Transform {
                x: placed.transform.x,
                y: placed.transform.y,
                rotation: placed.transform.rotation,
                mirror: placed.transform.mirror,
            };

            let h_pin = placed.pins.iter().find(|p| p.port == "h").expect("h pin");
            assert!(
                !h_pin.rail && !h_pin.upright,
                "checked continuable pin must not auto-classify as legacy rail"
            );
            assert_eq!(h_pin.site_designated_rect, Some(tf.rect(&h_strip)));
            assert_eq!(
                h_pin.site_designated_orientation,
                if turn == 90 || turn == 270 {
                    Axis::AXIS_VERTICAL
                } else {
                    Axis::AXIS_HORIZONTAL
                }
            );
            assert_eq!(h_pin.site_mating_ends.len(), 1);
            assert_eq!(
                h_pin.site_mating_ends[0].side.as_known(),
                Some(transform_edge(port::Edge::RIGHT, &tf)),
                "mirrored={mirrored} turn={turn}"
            );
            assert!(h_pin.site_mating_ends[0].continuable);

            let v_pin = placed.pins.iter().find(|p| p.port == "v").expect("v pin");
            assert!(
                !v_pin.rail && !v_pin.upright,
                "checked continuable vertical pin must not auto-classify as legacy rail"
            );
            assert_eq!(v_pin.site_designated_rect, Some(tf.rect(&v_strip)));
            assert_eq!(
                v_pin.site_designated_orientation,
                if turn == 90 || turn == 270 {
                    Axis::AXIS_HORIZONTAL
                } else {
                    Axis::AXIS_VERTICAL
                }
            );
            let v_sides: BTreeSet<i32> = v_pin
                .site_mating_ends
                .iter()
                .map(|e| {
                    assert!(e.continuable);
                    e.side.to_i32()
                })
                .collect();
            let exp_v_sides: BTreeSet<i32> = [
                transform_edge(port::Edge::BOTTOM, &tf) as i32,
                transform_edge(port::Edge::TOP, &tf) as i32,
            ]
            .into_iter()
            .collect();
            assert_eq!(v_sides, exp_v_sides, "mirrored={mirrored} turn={turn}");
        }
    }
}

#[test]
fn checked_facing_end_meet_u_arm_alignment_mixed_side_refusal_min_width_and_non_abutting_spacing() {
    use circuit_rust_proto::ledare::port;
    use physical_interface_rust_proto::ledare::{
        AbutmentGuarantee, Guarantee, MatingEnd, guarantee,
    };

    use crate::declarations::{Half, Meet, PinFilter, Pins, Source};

    for pdk_name in ["gf180mcuD", "sky130A"] {
        let t = tech(pdk_name);
        let min_w = t.width("m3").expect("m3 min width");
        let strip_w = (min_w + 100) / 10 * 10; // generous legal width >= min_w

        // Upper child `up_cell` [0..4000] x [0..2000]:
        // - Port `sig`: single site with `reaches("sig", to = "bottom")` along vertical strip
        //   x = [1000, 1000 + strip_w], y = [0, 2000] (centre x = 1000 + strip_w/2).
        // - Port `mix`: two sites: `"bot"` reaches bottom, `"top"` reaches top only!
        let up_outline = Rect::new(0, 0, 5000, 2000);
        let up_sig_strip = Rect::new(1000, 0, 1000 + strip_w, 2000);
        let up_mix_bot = Rect::new(3400, 0, 3400 + strip_w, 1200);
        let up_mix_top = Rect::new(4200, 800, 4200 + strip_w, 2000);

        let make_geom_lib = |name: &str,
                             outline: Rect,
                             shapes_spec: &[(&str, &str, Rect)],
                             abutting: &[port::Edge]|
         -> Library {
            let mut shapes = vec![ProtoShape {
                layer: "m1".into(),
                net: "vss".into(),
                rect: MessageField::some(rect_msg(
                    outline.x0 + 600,
                    outline.y0 + 600,
                    outline.x1 - 600,
                    outline.y1 - 600,
                )),
                ..Default::default()
            }];
            let mut pins = Vec::new();
            for &(net, layer, r) in shapes_spec {
                shapes.push(ProtoShape {
                    layer: layer.into(),
                    net: net.into(),
                    rect: MessageField::some(rect_msg(r.x0, r.y0, r.x1, r.y1)),
                    ..Default::default()
                });
                pins.push(ProtoPin {
                    net: net.into(),
                    layer: layer.into(),
                    rect: MessageField::some(rect_msg(r.x0, r.y0, r.x1, r.y1)),
                    ..Default::default()
                });
            }
            // Add outline bounding frame on non-conflicting marker layer? No, keep outline via
            // explicit shapes touching corners on m1 inset or use explicit outline in interface.
            // Keep shapes inside outline with corners on vss where abutting is false, or inset m1.
            Library {
                pdk: pdk_name.into(),
                top: name.into(),
                cells: vec![Cell {
                    name: name.into(),
                    body: Some(cell::Body::Geometry(Box::new(Geometry {
                        shapes,
                        pins,
                        abutting: abutting.iter().map(|&e| EnumValue::from(e)).collect(),
                        ..Default::default()
                    }))),
                    ..Default::default()
                }],
                ..Default::default()
            }
        };

        let make_site =
            |key: &str, layer: &str, region: Region, strip: Rect, ends: &[port::Edge]| -> Site {
                Site {
                    key: key.into(),
                    layer: layer.into(),
                    region: MessageField::some(region.to_proto()),
                    designated: MessageField::some(DesignatedConductor {
                        orientation: EnumValue::from(Axis::AXIS_VERTICAL),
                        x0: strip.x0,
                        y0: strip.y0,
                        x1: strip.x1,
                        y1: strip.y1,
                        mating_ends: ends
                            .iter()
                            .map(|&side| MatingEnd {
                                side: EnumValue::from(side),
                                continuable: false,
                                ..Default::default()
                            })
                            .collect(),
                        ..Default::default()
                    }),
                    ..Default::default()
                }
            };

        // Lower child `lo_cell` [0..4000] x [0..2000]:
        // - Port `sig`: NONRECTANGULAR U-shaped site spanning x = [400..2600] (bbox centre 1500
        //   is in EMPTY SPACE!), with `reaches("sig", to = ["top", "bottom"], along = left_arm)`
        //   where `left_arm` is x = [400, 400 + strip_w], y = [0, 2000]!
        //   (Two-ended site: contributes ONCE on its facing `top` side!)
        // - Port `mix`: single site reaching `top` at x = [1600, 1600 + strip_w].
        let lo_outline = Rect::new(0, 0, 5000, 2000);
        let u_left_arm = Rect::new(400, 0, 400 + strip_w, 2000);
        let u_bridge = Rect::new(400 + strip_w, 400, 1600, 400 + strip_w);
        let u_right_arm = Rect::new(1600, 0, 1600 + strip_w, 1600);
        let u_region = Region::from_rects([u_left_arm, u_bridge, u_right_arm]).unwrap();
        assert!(!u_region.is_rectangle());
        let lo_mix_top = Rect::new(2800, 0, 2800 + strip_w, 2000);

        let up_lib = make_geom_lib(
            "up_cell",
            up_outline,
            &[
                ("sig", "m3", up_sig_strip),
                ("mix", "m3", up_mix_bot),
                ("mix", "m3", up_mix_top),
            ],
            &[port::Edge::BOTTOM],
        );
        let lo_lib_abut = make_geom_lib(
            "lo_cell",
            lo_outline,
            &[
                ("sig", "m3", u_left_arm),
                ("sig", "m3", u_bridge),
                ("sig", "m3", u_right_arm),
                ("mix", "m3", lo_mix_top),
            ],
            &[port::Edge::TOP],
        );

        let mut up_iface = make_checked_interface(
            "up_cell",
            pdk_name,
            up_outline,
            vec![
                InterfacePort {
                    name: "sig".into(),
                    single_unnamed_site: true,
                    sites: vec![make_site(
                        "",
                        "m3",
                        Region::from_rects([up_sig_strip]).unwrap(),
                        up_sig_strip,
                        &[port::Edge::BOTTOM],
                    )],
                    ..Default::default()
                },
                InterfacePort {
                    name: "mix".into(),
                    sites: vec![
                        make_site(
                            "bot",
                            "m3",
                            Region::from_rects([up_mix_bot]).unwrap(),
                            up_mix_bot,
                            &[port::Edge::BOTTOM],
                        ),
                        make_site(
                            "top",
                            "m3",
                            Region::from_rects([up_mix_top]).unwrap(),
                            up_mix_top,
                            &[port::Edge::TOP],
                        ),
                    ],
                    ..Default::default()
                },
            ],
            vec![],
        );
        up_iface.guarantees.push(Guarantee {
            kind: Some(guarantee::Kind::Abutment(Box::new(AbutmentGuarantee {
                edges: vec![EnumValue::from(port::Edge::BOTTOM)],
                ..Default::default()
            }))),
            ..Default::default()
        });

        let mut lo_iface = make_checked_interface(
            "lo_cell",
            pdk_name,
            lo_outline,
            vec![
                InterfacePort {
                    name: "sig".into(),
                    single_unnamed_site: true,
                    sites: vec![make_site(
                        "",
                        "m3",
                        u_region.clone(),
                        u_left_arm,
                        &[port::Edge::TOP, port::Edge::BOTTOM],
                    )],
                    ..Default::default()
                },
                InterfacePort {
                    name: "mix".into(),
                    single_unnamed_site: true,
                    sites: vec![make_site(
                        "",
                        "m3",
                        Region::from_rects([lo_mix_top]).unwrap(),
                        lo_mix_top,
                        &[port::Edge::TOP],
                    )],
                    ..Default::default()
                },
            ],
            vec![],
        );
        lo_iface.guarantees.push(Guarantee {
            kind: Some(guarantee::Kind::Abutment(Box::new(AbutmentGuarantee {
                edges: vec![EnumValue::from(port::Edge::TOP)],
                ..Default::default()
            }))),
            ..Default::default()
        });

        let make_modules_and_instances = || {
            let mut modules = BTreeMap::new();
            for name in ["up_cell", "lo_cell"] {
                modules.insert(
                    name.into(),
                    Module {
                        name: name.into(),
                        ports: vec![
                            Port {
                                name: "sig".into(),
                                ..Default::default()
                            },
                            Port {
                                name: "mix".into(),
                                ..Default::default()
                            },
                        ],
                        ..Default::default()
                    },
                );
            }
            let mut instances_map = BTreeMap::new();
            instances_map.insert(
                "XU".into(),
                Instance {
                    name: "XU".into(),
                    module: "up_cell".into(),
                    connections: vec![
                        Connection {
                            port: "sig".into(),
                            net: "sig".into(),
                            ..Default::default()
                        },
                        Connection {
                            port: "mix".into(),
                            net: "mix".into(),
                            ..Default::default()
                        },
                    ],
                    ..Default::default()
                },
            );
            instances_map.insert(
                "XL".into(),
                Instance {
                    name: "XL".into(),
                    module: "lo_cell".into(),
                    connections: vec![
                        Connection {
                            port: "sig".into(),
                            net: "sig".into(),
                            ..Default::default()
                        },
                        Connection {
                            port: "mix".into(),
                            net: "mix".into(),
                            ..Default::default()
                        },
                    ],
                    ..Default::default()
                },
            );
            (modules, instances_map)
        };
        let (modules, instances_map) = make_modules_and_instances();

        let empty_dev = Devices::default();
        let grounds = Grounds::default();
        let empty_res = Default::default();
        let empty_cap = Default::default();
        let empty_dio = Default::default();
        let empty_diff = BTreeSet::new();
        let empty_sub = BTreeMap::new();
        let empty_matched = Default::default();
        let empty_untaken = Default::default();
        let empty_uncontacted = Default::default();
        let empty_units = Default::default();

        let run_meet = |cells_map: &BTreeMap<String, Library>,
                        iface_map: &BTreeMap<String, PhysicalInterface>,
                        meets: &[Meet]| {
            let given = Given {
                tech: &t,
                least: LeastRows::default(),
                devices: &empty_dev,
                grounds: &grounds,
                resistors: &empty_res,
                capacitors: &empty_cap,
                diodes: &empty_dio,
                children: Children {
                    instances: &instances_map,
                    cells: cells_map,
                    differing: &empty_diff,
                    modules: &modules,
                    subcells: &empty_sub,
                    child_interfaces: Some(iface_map),
                },
                matched: &empty_matched,
                current: &[],
                single: &[],
                single_at: &[],
                untaken: &empty_untaken,
                uncontacted: &empty_uncontacted,
                script: false,
                rows: (0, 0),
                fill_groups: &[],
                units: &empty_units,
            };
            let rows = vec![
                Native::Instances(Instances {
                    left: vec!["XU".into()],
                    right: None,
                    name: "upper".into(),
                    mirrored: Default::default(),
                    turned: Default::default(),
                    source: None,
                }),
                Native::Instances(Instances {
                    left: vec!["XL".into()],
                    right: None,
                    name: "lower".into(),
                    mirrored: Default::default(),
                    turned: Default::default(),
                    source: None,
                }),
            ];
            crate::native::place(
                &given,
                &rows,
                &[StatedGap::Nm(0)],
                None,
                &[],
                meets,
                &[],
                &[],
            )
        };

        let mut cells_map = BTreeMap::new();
        cells_map.insert("up_cell".into(), up_lib.clone());
        cells_map.insert("lo_cell".into(), lo_lib_abut.clone());
        let mut iface_map = BTreeMap::new();
        iface_map.insert("XU".into(), up_iface.clone());
        iface_map.insert("XL".into(), lo_iface.clone());

        let sig_meet = Meet {
            a: Pins {
                row: "upper".into(),
                half: Half::Whole,
                net: "sig".into(),
                filter: None,
            },
            b: Pins {
                row: "lower".into(),
                half: Half::Whole,
                net: "sig".into(),
                filter: None,
            },
            source: Source::default(),
        };

        // 1. U-shaped site aligns by its designated `left_arm` centre x (NOT its U bbox centre!).
        let placed = run_meet(&cells_map, &iface_map, std::slice::from_ref(&sig_meet))
            .unwrap_or_else(|e| panic!("{pdk_name}: U-arm meet must succeed: {e:?}"));
        let up_c = placed.rows[0]
            .contacts
            .iter()
            .find(|c| c.terminal == "sig")
            .unwrap();
        let lo_c = placed.rows[1]
            .contacts
            .iter()
            .find(|c| c.terminal == "sig")
            .unwrap();
        let up_des = up_c.site_designated_rect.expect("up designated");
        let lo_des = lo_c.site_designated_rect.expect("lo designated");
        assert_eq!(
            up_des.x0 + up_des.x1,
            lo_des.x0 + lo_des.x1,
            "{pdk_name}: U-shaped site must align left_arm centreline exactly to upper strip"
        );
        assert_eq!(
            up_des.y0, lo_des.y1,
            "{pdk_name}: abutting offered ends must meet at zero vertical gap"
        );

        // 2. Mixed-side bulk selection on `mix` MUST fail (NEVER silently filter `"top"`!),
        //    naming instance `XU`, port `mix`, site `"top"`, and missing `"bottom"` side!
        let mix_bulk = Meet {
            a: Pins {
                row: "upper".into(),
                half: Half::Whole,
                net: "mix".into(),
                filter: None,
            },
            b: Pins {
                row: "lower".into(),
                half: Half::Whole,
                net: "mix".into(),
                filter: None,
            },
            source: Source::default(),
        };
        let err = run_meet(&cells_map, &iface_map, &[mix_bulk])
            .expect_err("mixed-side bulk meet must fail");
        let msg = format!("{err:?}");
        assert!(
            msg.contains("XU.mix") && msg.contains("top") && msg.contains("bottom"),
            "{pdk_name}: unexpected mixed-side error: {msg}"
        );

        // Narrowing with `only_sites = ["bot"]` passes cleanly!
        let mix_narrowed = Meet {
            a: Pins {
                row: "upper".into(),
                half: Half::Whole,
                net: "mix".into(),
                filter: Some(PinFilter::OnlySites(vec!["bot".into()])),
            },
            b: Pins {
                row: "lower".into(),
                half: Half::Whole,
                net: "mix".into(),
                filter: None,
            },
            source: Source::default(),
        };
        run_meet(&cells_map, &iface_map, &[sig_meet.clone(), mix_narrowed])
            .unwrap_or_else(|e| panic!("{pdk_name}: only_sites narrowed meet must pass: {e:?}"));

        // 3. Duplicate site participation across two meets (even whole-row vs identical) fails!
        let err = run_meet(
            &cells_map,
            &iface_map,
            &[sig_meet.clone(), sig_meet.clone()],
        )
        .expect_err("duplicate site across two meets must fail");
        let msg = format!("{err:?}");
        assert!(msg.contains("more than one `meet`"), "{pdk_name}: {msg}");

        // 4. Non-abutting DAC-style spacing path: lower cell does NOT declare `abut("top")`,
        //    so spacer uses actual shape spacing allowing the joined metal to touch!
        let lo_mix_recessed = Rect::new(2800, 0, 2800 + strip_w, 1200);
        let mut lo_no_abut_iface = lo_iface.clone();
        lo_no_abut_iface.guarantees.clear();
        lo_no_abut_iface.ports[1].sites[0] = make_site(
            "",
            "m3",
            Region::from_rects([lo_mix_recessed]).unwrap(),
            lo_mix_recessed,
            &[],
        );
        let lo_lib_no_abut = make_geom_lib(
            "lo_cell",
            lo_outline,
            &[
                ("sig", "m3", u_left_arm),
                ("sig", "m3", u_bridge),
                ("sig", "m3", u_right_arm),
                ("mix", "m3", lo_mix_recessed),
            ],
            &[],
        );
        let mut cells_dac = cells_map.clone();
        cells_dac.insert("lo_cell".into(), lo_lib_no_abut);
        let mut ifaces_dac = iface_map.clone();
        ifaces_dac.insert("XL".into(), lo_no_abut_iface.clone());
        run_meet(&cells_dac, &ifaces_dac, std::slice::from_ref(&sig_meet)).unwrap_or_else(|e| {
            panic!("{pdk_name}: clear non-abutting DAC-style meet must pass: {e:?}")
        });

        // Adding a conflicting other-net m3 shape right at the seam on the non-abutting lower
        // cell fails shape spacing!
        let mut lo_lib_blocked = make_geom_lib(
            "lo_cell",
            lo_outline,
            &[
                ("sig", "m3", u_left_arm),
                ("sig", "m3", u_bridge),
                ("sig", "m3", u_right_arm),
                ("mix", "m3", lo_mix_recessed),
            ],
            &[],
        );
        if let Some(cell::Body::Geometry(g)) = &mut lo_lib_blocked.cells[0].body {
            g.shapes.push(ProtoShape {
                layer: "m3".into(),
                net: "other".into(),
                rect: MessageField::some(rect_msg(
                    400 + strip_w + 50,
                    1950,
                    400 + strip_w + 400,
                    2000,
                )),
                ..Default::default()
            });
        }
        cells_dac.insert("lo_cell".into(), lo_lib_blocked);
        assert!(
            run_meet(&cells_dac, &ifaces_dac, std::slice::from_ref(&sig_meet)).is_err(),
            "{pdk_name}: non-abutting shape conflict at seam must be refused"
        );

        // 5. Offered-end shared span < `layer.min_width_nm` on the seam fails EVEN WHEN
        //    extra net metal bridges the seam!
        let short_w = min_w - 40;
        let short_arm = Rect::new(400, 0, 400 + short_w, 2000);
        let extra_bridge_bar = Rect::new(200, 1700, 1200, 2000); // wide extra metal on `sig`!
        let lo_lib_short = make_geom_lib(
            "lo_cell",
            lo_outline,
            &[
                ("sig", "m3", short_arm),
                ("sig", "m3", extra_bridge_bar),
                ("mix", "m3", lo_mix_recessed),
            ],
            &[port::Edge::TOP],
        );
        let mut lo_iface_short = lo_iface.clone();
        lo_iface_short.ports[0].sites[0] = make_site(
            "",
            "m3",
            Region::from_rects([short_arm, extra_bridge_bar]).unwrap(),
            short_arm,
            &[port::Edge::TOP],
        );
        lo_iface_short.ports[1].sites[0] = make_site(
            "",
            "m3",
            Region::from_rects([lo_mix_recessed]).unwrap(),
            lo_mix_recessed,
            &[],
        );
        let mut cells_short = cells_map.clone();
        cells_short.insert("lo_cell".into(), lo_lib_short);
        let mut ifaces_short = iface_map.clone();
        ifaces_short.insert("XL".into(), lo_iface_short);
        let err = run_meet(&cells_short, &ifaces_short, &[sig_meet]).expect_err(
            "short offered-end span < min_width_nm must fail even with extra net metal",
        );
        let msg = format!("{err:?}");
        assert!(
            msg.contains("XU.sig")
                && msg.contains("XL.sig")
                && msg.contains("m3")
                && msg.contains(&format!("{short_w} nm")),
            "{pdk_name}: unexpected short-span diagnostic: {msg}"
        );
    }
}
