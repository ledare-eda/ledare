// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Unit tests of interfaces across private subcells: the whole-pin forwards
//! through them, their handles and landmarks, and the sites of their rows.

use buffa::{EnumValue, Message, MessageField};
use cell_rust_proto::ledare::{Library, Rect as ProtoRect, cell};
use cell_tree::Tree;
use child_cells::{Child, ChildBinding, Children};
use declarations_rust_proto::ledare::procedural::{InstanceBinding, SchematicBindings};
use expansion_rust_proto::ledare::stick::authored_access_leaf;
use physical_interface_rust_proto::ledare::{
    Axis, CanonicalRegion, ConnectForm, ConnectRequirement, DesignatedConductor, InterfaceIdentity,
    InterfacePort, Landmark, PhysicalInterface, RegionSlab, Requirement, RequirementOrigin, Site,
    YInterval, requirement, requirement_origin,
};

use super::testing::err_text;
use crate::run;
use crate::testing::{dac_inputs, program};

#[test]
fn procedural_forward_forward_group_private_subcells_and_handles() {
    use part_rust_proto::ledare::stick::Part;
    use physical_interface_rust_proto::ledare::WholeForwardRequirement;
    use placement_rust_proto::ledare::rows::Subcell;

    // Build a helper that clones `dac_inputs` with port group `"supply"` on `latch` (`vdd`, `vss`)
    // AND checked child interfaces for `XC`, `XP`, `XN`.
    let grouped_checked_inputs = |text: &str| -> crate::Inputs {
        let mut pkg = crate::testing::dac();
        for m in &mut pkg.modules {
            if m.name == "latch" {
                let mut supply_ports = Vec::new();
                let mut rest = Vec::new();
                for mut p in std::mem::take(&mut m.ports) {
                    if p.name == "vdd" || p.name == "vss" {
                        p.group = "supply".into();
                        supply_ports.push(p);
                    } else {
                        rest.push(p);
                    }
                }
                supply_ports.sort_by(|a, b| a.name.cmp(&b.name)); // vdd then vss
                m.ports.extend(supply_ports);
                m.ports.extend(rest);
            }
        }
        let base = crate::testing::dac_inputs_of(text, pkg);
        let latch_lib = base.cells()[0].clone();
        let half_lib = base.cells()[1].clone();
        let pdk_digest = physical_interface::sha256_hex(&base.tech().pdk().encode_to_vec());
        let build_child = |field: &str, target: &str, lib: &Library, multi_vdd: bool| -> Child {
            let bytes = lib.encode_to_vec();
            let tree = Tree::read(bytes.clone()).expect("tree");
            let fp = physical_interface::top_cell_fingerprint(&tree).expect("fp");
            let geom = lib
                .cells
                .iter()
                .find(|c| c.name == lib.top)
                .and_then(|c| match &c.body {
                    Some(cell::Body::Geometry(g)) => Some(g),
                    _ => None,
                })
                .expect("geom");
            let mut by_net: std::collections::BTreeMap<String, Vec<(&str, ProtoRect)>> =
                std::collections::BTreeMap::new();
            for p in &geom.pins {
                by_net
                    .entry(p.net.clone())
                    .or_default()
                    .push((p.layer.as_str(), p.rect.as_option().unwrap().clone()));
            }
            let rect_region = |x0: i64, y0: i64, x1: i64, y1: i64| CanonicalRegion {
                slabs: vec![RegionSlab {
                    x0,
                    x1,
                    y_intervals: vec![YInterval {
                        y0,
                        y1,
                        ..Default::default()
                    }],
                    ..Default::default()
                }],
                ..Default::default()
            };
            let mut x0 = i64::MAX;
            let mut y0 = i64::MAX;
            let mut x1 = i64::MIN;
            let mut y1 = i64::MIN;
            for r in geom
                .shapes
                .iter()
                .filter_map(|s| s.rect.as_option())
                .chain(geom.pins.iter().filter_map(|p| p.rect.as_option()))
            {
                x0 = x0.min(r.x0);
                y0 = y0.min(r.y0);
                x1 = x1.max(r.x1);
                y1 = y1.max(r.y1);
            }
            let mut ports = Vec::new();
            let mut requirements = Vec::new();
            for (net, pins) in by_net {
                if multi_vdd && net == "vdd" {
                    let (layer, r) = &pins[0];
                    let mid = (r.x0 + r.x1) / 2;
                    ports.push(InterfacePort {
                        name: net,
                        single_unnamed_site: false,
                        sites: vec![
                            Site {
                                key: "left".into(),
                                layer: (*layer).to_string(),
                                region: MessageField::some(rect_region(r.x0, r.y0, mid - 20, r.y1)),
                                straight_orientation: EnumValue::from(Axis::AXIS_HORIZONTAL),
                                ..Default::default()
                            },
                            Site {
                                key: "right".into(),
                                layer: (*layer).to_string(),
                                region: MessageField::some(rect_region(mid + 20, r.y0, r.x1, r.y1)),
                                straight_orientation: EnumValue::from(Axis::AXIS_HORIZONTAL),
                                ..Default::default()
                            },
                        ],
                        ..Default::default()
                    });
                    requirements.push(Requirement {
                        port: "vdd".into(),
                        origin: MessageField::some(RequirementOrigin {
                            source: Some(requirement_origin::Source::Own(Box::default())),
                            ..Default::default()
                        }),
                        kind: Some(requirement::Kind::Connect(Box::new(ConnectRequirement {
                            form: EnumValue::from(ConnectForm::CONNECT_FORM_ALL_OF),
                            site_keys: vec!["left".into(), "right".into()],
                            ..Default::default()
                        }))),
                        ..Default::default()
                    });
                } else {
                    let (layer, r) = &pins[0];
                    ports.push(InterfacePort {
                        name: net,
                        single_unnamed_site: true,
                        sites: vec![Site {
                            key: String::new(),
                            layer: (*layer).to_string(),
                            region: MessageField::some(rect_region(r.x0, r.y0, r.x1, r.y1)),
                            straight_orientation: EnumValue::from(Axis::AXIS_HORIZONTAL),
                            ..Default::default()
                        }],
                        ..Default::default()
                    });
                }
            }
            let iface = PhysicalInterface {
                format_version: physical_interface::FORMAT_VERSION,
                semantics_version: physical_interface::SEMANTICS_VERSION,
                identity: MessageField::some(InterfaceIdentity {
                    target_label: target.into(),
                    pdk: lib.pdk.clone(),
                    top_cell: lib.top.clone(),
                    pdk_rules_digest: pdk_digest.clone(),
                    cell_fingerprint: fp,
                    declarations_digest: format!("decl-{field}"),
                    unchecked: false,
                    ..Default::default()
                }),
                outline: MessageField::some(ProtoRect {
                    x0,
                    y0,
                    x1,
                    y1,
                    ..Default::default()
                }),
                landmarks: vec![Landmark {
                    name: "signal".into(),
                    axis: EnumValue::from(Axis::AXIS_HORIZONTAL),
                    coordinate_quarter_nm: (y0 + y1) * 2,
                    ..Default::default()
                }],
                ports,
                requirements,
                ..Default::default()
            };
            let expected = physical_interface::expected_identity_of(&iface).expect("expected");
            Child::with_binding(
                lib.clone(),
                bytes,
                format!("{target}'s layout"),
                ChildBinding {
                    field: field.into(),
                    target_label: target.into(),
                    interface: Some(iface),
                    expected: Some(expected),
                },
            )
        };
        let children = Children::new([
            build_child("comparator", "@@//test:latch", &latch_lib, true),
            build_child("half", "@@//test:half", &half_lib, false),
        ]);
        let bindings = SchematicBindings {
            instances: vec![
                InstanceBinding {
                    name: "XC".into(),
                    child_field: "comparator".into(),
                    ..Default::default()
                },
                InstanceBinding {
                    name: "XP".into(),
                    child_field: "half".into(),
                    ..Default::default()
                },
                InstanceBinding {
                    name: "XN".into(),
                    child_field: "half".into(),
                    ..Default::default()
                },
            ],
            ..Default::default()
        };
        base.with_bindings(bindings)
            .with_children(children)
            .without_port_pin_check()
    };

    // Valid `forward_group("XC", "supply")` + local wire tapping forwarded site.
    let fwd_ok = program(
        "comp = cells(\"comparator\", \"XC\")\n\
         arrays = cells(\"arrays\", \"XP | XN\", mirrored = [\"XP\"])\n\
         placed = place_rows([comp, arrays], gaps = [exact_gap(\"comparator\", \"arrays\", 0)])\n\
         # Local wire tapping XC.vdd does not break forward_group.\n\
         t_vdd = contacts(comp, \"vdd\", only_sites = [\"left\"])[0]\n\
         v_vdd = land(\"v_vdd\", t_vdd, top = \"m4\")\n\
         segment(\"s_vdd\", v_vdd, boundary(\"b_vdd\", layer = \"m4\", side = \"left\"), layer = \"m4\", direction = \"left\")\n\
         return interface(ports = [forward_group(\"XC\", \"supply\")])\n",
    );
    let out = run(&grouped_checked_inputs(&fwd_ok))
        .unwrap_or_else(|e| panic!("forward_group must succeed: {e:?}"));
    let authored = out
        .expanded
        .authored_interface
        .as_option()
        .expect("authored");
    let names: Vec<(&str, &str, &str)> = authored
        .ports
        .iter()
        .map(|p| {
            let wf = p.whole_forward.as_option().expect("whole_forward");
            (
                p.name.as_str(),
                wf.instance.as_str(),
                wf.child_port.as_str(),
            )
        })
        .collect();
    assert_eq!(names, vec![("vdd", "XC", "vdd"), ("vss", "XC", "vss")]);
    assert_eq!(authored.ports[0].sites.len(), 2);
    assert_eq!(authored.ports[0].sites[0].key, "left");
    assert_eq!(authored.ports[0].sites[1].key, "right");

    // `forward_group(..., without = ["vdd"])` + explicit `port("vdd", ...)` succeeds.
    let fwd_without = program(
        "comp = cells(\"comparator\", \"XC\")\n\
         arrays = cells(\"arrays\", \"XP | XN\", mirrored = [\"XP\"])\n\
         placed = place_rows([comp, arrays], gaps = [exact_gap(\"comparator\", \"arrays\", 0)])\n\
         return interface(ports = [\n\
         \x20\x20\x20\x20forward_group(\"XC\", \"supply\", without = [\"vdd\"]),\n\
         \x20\x20\x20\x20port(\"vdd\", contact_set(comp, \"vdd\", only_sites = [\"left\"])),\n\
         ])\n",
    );
    let out_wo = run(&grouped_checked_inputs(&fwd_without))
        .unwrap_or_else(|e| panic!("forward_group with without + contact_set must succeed: {e:?}"));
    let authored_wo = out_wo
        .expanded
        .authored_interface
        .as_option()
        .expect("authored");
    assert_eq!(authored_wo.ports.len(), 2);
    assert_eq!(authored_wo.ports[0].name, "vss");
    assert!(authored_wo.ports[0].whole_forward.is_set());
    assert_eq!(authored_wo.ports[1].name, "vdd");
    assert!(!authored_wo.ports[1].whole_forward.is_set());

    // Duplicate destination between `forward_group` and `port(...)` names BOTH sources in either order.
    for (label, list_str) in [
        (
            "group then port",
            "forward_group(\"XC\", \"supply\"), port(\"vdd\", placed.instance(\"XC\").port(\"vdd\").site(\"left\"))",
        ),
        (
            "port then group",
            "port(\"vdd\", placed.instance(\"XC\").port(\"vdd\").site(\"left\")), forward_group(\"XC\", \"supply\")",
        ),
    ] {
        let src = program(&format!(
            "comp = cells(\"comparator\", \"XC\")\n\
             arrays = cells(\"arrays\", \"XP | XN\", mirrored = [\"XP\"])\n\
             placed = place_rows([comp, arrays], gaps = [exact_gap(\"comparator\", \"arrays\", 0)])\n\
             return interface(ports = [{list_str}])\n"
        ));
        let err = err_text(&src, &grouped_checked_inputs(&src));
        assert!(
            err.contains("\"vdd\"")
                && err.contains("forward_group(\"XC\", \"supply\")")
                && err.contains("port(\"vdd\", ...)"),
            "{label}: expected both sources:\n{err}"
        );
    }

    // Attaching `connect(...)` to a forwarded port is rejected.
    let bad_conn = program(
        "comp = cells(\"comparator\", \"XC\")\n\
         arrays = cells(\"arrays\", \"XP | XN\", mirrored = [\"XP\"])\n\
         placed = place_rows([comp, arrays], gaps = [exact_gap(\"comparator\", \"arrays\", 0)])\n\
         return interface(\n\
         \x20\x20\x20\x20ports = [forward(\"XC.vdd\")],\n\
         \x20\x20\x20\x20requires_from_parent = [connect(\"vdd\", all_sites = True)],\n\
         )\n",
    );
    let err = err_text(&bad_conn, &grouped_checked_inputs(&bad_conn));
    assert!(
        err.contains("forwarded port") && err.contains("XC.vdd"),
        "{err}"
    );

    // 2. Private subcell handles: parameterless `placed.instance(sub)` and parameterized
    //    `m = subcell(slice, 1)` -> `placed.instance(m)`, string rejected for subcell,
    //    reaching through private subcell rejected for `placed.instance("XC")` and `landmark_of("XC", ...)`,
    //    `only` rejected on private row while `only_sites` succeeds, `midline(contact_set(...))` succeeds,
    //    whole-forward chain succeeds across private subcell and rejects broken chain!
    let base_for_sub = dac_inputs("def layout():\n    pass\n");
    let latch_lib = base_for_sub.cells()[0].clone();
    let half_lib = base_for_sub.cells()[1].clone();
    let sub_geom = latch_lib
        .cells
        .iter()
        .find(|c| c.name == latch_lib.top)
        .and_then(|c| match &c.body {
            Some(cell::Body::Geometry(g)) => Some(g),
            _ => None,
        })
        .expect("latch geom");
    let mut sx0 = i64::MAX;
    let mut sy0 = i64::MAX;
    let mut sx1 = i64::MIN;
    let mut sy1 = i64::MIN;
    let mut vdd_rect = None;
    let mut vss_rect = None;
    for p in &sub_geom.pins {
        let r = p.rect.as_option().unwrap();
        sx0 = sx0.min(r.x0);
        sy0 = sy0.min(r.y0);
        sx1 = sx1.max(r.x1);
        sy1 = sy1.max(r.y1);
        if p.net == "vdd" && vdd_rect.is_none() {
            vdd_rect = Some((p.layer.clone(), r.clone()));
        }
        if p.net == "vss" && vss_rect.is_none() {
            vss_rect = Some((p.layer.clone(), r.clone()));
        }
    }
    let (vdd_layer, vdd_r) = vdd_rect.expect("vdd pin");
    let (vss_layer, vss_r) = vss_rect.expect("vss pin");
    let mid_vdd = (vdd_r.x0 + vdd_r.x1) / 2;
    let rect_reg = |x0: i64, y0: i64, x1: i64, y1: i64| CanonicalRegion {
        slabs: vec![RegionSlab {
            x0,
            x1,
            y_intervals: vec![YInterval {
                y0,
                y1,
                ..Default::default()
            }],
            ..Default::default()
        }],
        ..Default::default()
    };
    let make_subcell_input = |name: &str, vdd_wf: bool| -> Subcell {
        let mut renamed_lib = latch_lib.clone();
        renamed_lib.top = name.to_string();
        for c in &mut renamed_lib.cells {
            if c.name == "latch" {
                c.name = name.to_string();
            }
        }
        let mut reqs = vec![Requirement {
            port: "vss".into(),
            kind: Some(requirement::Kind::WholeForward(Box::new(
                WholeForwardRequirement {
                    instance: "XC".into(),
                    child_port: "vss".into(),
                    site_keys: vec![String::new()],
                    ..Default::default()
                },
            ))),
            ..Default::default()
        }];
        if vdd_wf {
            reqs.push(Requirement {
                port: "vdd".into(),
                kind: Some(requirement::Kind::WholeForward(Box::new(
                    WholeForwardRequirement {
                        instance: "XC".into(),
                        child_port: "vdd".into(),
                        site_keys: vec!["left".into(), "right".into()],
                        ..Default::default()
                    },
                ))),
                ..Default::default()
            });
        }
        let iface = PhysicalInterface {
            format_version: physical_interface::FORMAT_VERSION,
            semantics_version: physical_interface::SEMANTICS_VERSION,
            outline: MessageField::some(ProtoRect {
                x0: sx0,
                y0: sy0,
                x1: sx1,
                y1: sy1,
                ..Default::default()
            }),
            landmarks: vec![Landmark {
                name: "sub_mid".into(),
                axis: EnumValue::from(Axis::AXIS_HORIZONTAL),
                coordinate_quarter_nm: (sy0 + sy1) * 2,
                ..Default::default()
            }],
            ports: vec![
                InterfacePort {
                    name: "vdd".into(),
                    single_unnamed_site: false,
                    sites: vec![
                        Site {
                            key: "left".into(),
                            layer: vdd_layer.clone(),
                            region: MessageField::some(rect_reg(
                                vdd_r.x0,
                                vdd_r.y0,
                                mid_vdd - 20,
                                vdd_r.y1,
                            )),
                            straight_orientation: EnumValue::from(Axis::AXIS_HORIZONTAL),
                            optional_site: false,
                            ..Default::default()
                        },
                        Site {
                            key: "right".into(),
                            layer: vdd_layer.clone(),
                            region: MessageField::some(rect_reg(
                                mid_vdd + 20,
                                vdd_r.y0,
                                vdd_r.x1,
                                vdd_r.y1,
                            )),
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
                        layer: vss_layer.clone(),
                        region: MessageField::some(rect_reg(
                            vss_r.x0, vss_r.y0, vss_r.x1, vss_r.y1,
                        )),
                        straight_orientation: EnumValue::from(Axis::AXIS_HORIZONTAL),
                        ..Default::default()
                    }],
                    ..Default::default()
                },
            ],
            requirements: reqs,
            ..Default::default()
        };
        Subcell {
            part: MessageField::some(Part {
                name: name.to_string(),
                instances: vec!["XC".into()],
                ports: vec!["vdd".into(), "vss".into()],
                ..Default::default()
            }),
            cells: MessageField::some(renamed_lib),
            interface: MessageField::some(iface),
            ..Default::default()
        }
    };

    let sub_inputs = |text: &str, subs: Vec<Subcell>| -> crate::Inputs {
        grouped_checked_inputs(text)
            .with_cells(vec![latch_lib.clone(), half_lib.clone()])
            .with_subcells(subs)
    };

    // Valid: parameterless `placed.instance(sub)`, `landmark_of(sub, "sub_mid")`,
    // `contacts(sub_row, "vdd", only_sites = ["left"])`, `midline(contact_set(sub_row, "vss"))`,
    // and whole-forward `forward("XC.vss")` through `sub`!
    let priv_ok = "\
def sub():
    comp = cells(\"c\", \"XC\")
    place_rows([comp])

def layout():
    sub_row = cells(\"sub_row\", sub)
    arrays = cells(\"arrays\", \"XP | XN\", mirrored = [\"XP\"])
    placed = place_rows([sub_row, arrays])
    s = placed.instance(sub)
    # Bulk contacts skips optional_site \"right\", leaving 1 contact.
    bulk = contacts(sub_row, \"vdd\")
    if len(bulk) != 1:
        fail(\"expected 1 default site, got \" + str(len(bulk)))
    only_r = contacts(sub_row, \"vdd\", only_sites = [\"right\"])
    if len(only_r) != 1:
        fail(\"expected 1 explicit optional site, got \" + str(len(only_r)))
    v_l = land(\"v_l\", bulk[0], top = \"m4\")
    v_r = land(\"v_r\", only_r[0], top = \"m4\")
    segment(\"s_lr\", v_l, v_r, layer = \"m4\", direction = \"right\")
    return interface(
        ports = [
            port(\"vdd\", s.port(\"vdd\").site(\"left\")),
            forward(\"XC.vss\"),
        ],
        landmarks = {
            \"l1\": landmark_of(sub, \"sub_mid\"),
            \"l2\": landmark_of(sub_row, \"sub_mid\"),
            \"l3\": midline(contact_set(sub_row, \"vss\")),
        },
    )
";
    let out = run(&sub_inputs(priv_ok, vec![make_subcell_input("sub", false)]))
        .unwrap_or_else(|e| panic!("private subcell handle test must succeed: {e:?}"));
    let authored = out
        .expanded
        .authored_interface
        .as_option()
        .expect("authored");
    let vss_p = authored
        .ports
        .iter()
        .find(|p| p.name == "vss")
        .expect("vss");
    let wf = vss_p.whole_forward.as_option().expect("vss whole_forward");
    assert_eq!(
        (wf.instance.as_str(), wf.child_port.as_str()),
        ("XC", "vss")
    );
    let Some(authored_access_leaf::Kind::ChildSite(vss_cs)) = &vss_p.sites[0].leaves[0].kind else {
        panic!("expected ChildSite");
    };
    assert_eq!(vss_cs.instance, "sub");
    assert_eq!(authored.landmarks.len(), 3);

    // Parameterized subcell: `m = subcell(slice, 1)` -> `placed.instance(m)` works,
    // while passing bare parameterized function `placed.instance(slice)` is rejected.
    let param_ok = "\
def slice(k):
    comp = cells(\"c\", \"XC\")
    place_rows([comp])

def layout():
    m = subcell(slice, 1)
    r = cells(\"r\", m)
    placed = place_rows([r])
    inst = placed.instance(m)
    return interface(ports = [port(\"vdd\", inst.port(\"vdd\").site(\"left\")), forward(\"XC.vss\")])
";
    let cut_name = crate::calls::Called::new(procedural_host::Calling {
        function: "slice".into(),
        positional: vec![procedural_host::Plain::Int(1)],
        named: Vec::new(),
    })
    .name;
    run(&sub_inputs(
        param_ok,
        vec![make_subcell_input(&cut_name, false)],
    ))
    .unwrap_or_else(|e| panic!("parameterized subcell handle must succeed: {e:?}"));

    let param_bare = param_ok.replace("placed.instance(m)", "placed.instance(slice)");
    let err = err_text(
        &param_bare,
        &sub_inputs(&param_bare, vec![make_subcell_input(&cut_name, false)]),
    );
    assert!(
        err.contains("takes parameters") && err.contains("subcell(slice"),
        "{err}"
    );

    // String reserved for direct schematic instances: `placed.instance("sub")` rejected.
    let str_for_sub = priv_ok.replace("placed.instance(sub)", "placed.instance(\"sub\")");
    let err = err_text(
        &str_for_sub,
        &sub_inputs(&str_for_sub, vec![make_subcell_input("sub", false)]),
    );
    assert!(
        err.contains("private subcell") && err.contains("strings are reserved"),
        "{err}"
    );

    // Reaching through private subcell via `placed.instance("XC")` rejected naming intervening row/subcell.
    let reach_inst = priv_ok.replace("placed.instance(sub)", "placed.instance(\"XC\")");
    let err = err_text(
        &reach_inst,
        &sub_inputs(&reach_inst, vec![make_subcell_input("sub", false)]),
    );
    assert!(
        err.contains("cannot reach through private subcell `sub`") && err.contains("`sub_row`"),
        "{err}"
    );

    // Reaching through private subcell via `landmark_of("XC", "signal")` rejected naming row/subcell/landmarks.
    let reach_lm = priv_ok.replace(
        "landmark_of(sub, \"sub_mid\")",
        "landmark_of(\"XC\", \"signal\")",
    );
    let err = err_text(
        &reach_lm,
        &sub_inputs(&reach_lm, vec![make_subcell_input("sub", false)]),
    );
    assert!(
        err.contains("cannot reach through private subcell `sub`")
            && err.contains("`sub_row`")
            && err.contains("\"sub_mid\""),
        "{err}"
    );

    // Broken whole-forward chain across explicit private `port("vdd", ...)` rejected with keys & suggestion.
    let broken_wf = priv_ok.replace(
        "port(\"vdd\", s.port(\"vdd\").site(\"left\")),",
        "forward(\"XC.vdd\"),",
    );
    let err = err_text(
        &broken_wf,
        &sub_inputs(&broken_wf, vec![make_subcell_input("sub", false)]),
    );
    assert!(
        err.contains("breaks the whole-forward chain")
            && err.contains("\"left\"")
            && err.contains("\"right\""),
        "{err}"
    );

    // `contacts(sub_row, "vdd", only = ["XC.vdd"])` rejected on private subcell row with site keys hint.
    let bad_contacts_only = priv_ok.replace(
        "only_r = contacts(sub_row, \"vdd\", only_sites = [\"right\"])",
        "only_r = contacts(sub_row, \"vdd\", only = [\"XC.vdd\"])",
    );
    let err = err_text(
        &bad_contacts_only,
        &sub_inputs(&bad_contacts_only, vec![make_subcell_input("sub", false)]),
    );
    assert!(
        err.contains("places private subcell")
            && err.contains("only_sites")
            && err.contains("\"left\""),
        "{err}"
    );

    // 3. Running a private subcell's own cut rejects `requires_from_parent` and validates `optional_sites`.
    let make_single_mos_inputs = |src: &str, part: Part| -> crate::Inputs {
        let mut pkg = crate::testing::package();
        for m in &mut pkg.modules {
            if m.name == pkg.top
                && let Some(circuit_rust_proto::ledare::module::Body::Netlist(nl)) = &mut m.body
            {
                nl.devices.retain(|d| d.name == "M3");
                nl.instances.clear();
                nl.intents.clear();
            }
        }
        crate::Inputs::new(
            crate::testing::NAME,
            src.to_string(),
            crate::testing::cells_parameters(),
            pkg,
            crate::testing::pdk(),
        )
        .expect("single-mos inputs")
        .of_subcell(part)
        .with_depth(1)
    };
    let priv_cut_src = "\
def sub():
    vdd_r = rail(\"vdd\", \"vdd\")
    pmos_r = row(\"pmos\", \"M3\", sd = \"up\")
    place_rows([vdd_r, pmos_r])
    b1 = boundary(\"b1\", layer = \"m3\", side = \"top\")
    b2 = boundary(\"b2\", layer = \"m3\", side = \"bottom\")
    s1 = segment(\"s1\", b1, b2, layer = \"m3\", direction = \"down\")
    return interface(
        ports = [port(\"vdd\", vdd_r), port(\"outn\", s1)],
        requires_from_parent = [connect(\"vdd\", all_sites = True)],
    )

def layout():
    s = cells(\"s\", sub)
    place_rows([s])
";
    let part = Part {
        name: "sub".into(),
        devices: vec!["M3".into()],
        ports: vec!["outn".into(), "vdd".into()],
        ..Default::default()
    };
    let priv_inp = make_single_mos_inputs(priv_cut_src, part.clone());
    let err = err_text(priv_cut_src, &priv_inp);
    assert!(err.contains("requires_from_parent"), "{err}");

    let priv_all_opt_src = "\
def sub():
    vdd_r = rail(\"vdd\", \"vdd\")
    pmos_r = row(\"pmos\", \"M3\", sd = \"up\")
    place_rows([vdd_r, pmos_r])
    b1 = boundary(\"b1\", layer = \"m3\", side = \"top\")
    b2 = boundary(\"b2\", layer = \"m3\", side = \"bottom\")
    s1 = segment(\"s1\", b1, b2, layer = \"m3\", direction = \"down\")
    return interface(
        ports = [
            port(\"vdd\", sites = {\"a\": vdd_r, \"b\": s1}, optional_sites = [\"a\", \"b\"]),
            port(\"outn\", s1),
        ],
    )

def layout():
    s = cells(\"s\", sub)
    place_rows([s])
";
    let priv_opt_inp = make_single_mos_inputs(priv_all_opt_src, part);
    let err = err_text(priv_all_opt_src, &priv_opt_inp);
    assert!(err.contains("every site as optional"), "{err}");
}

#[test]
fn mixed_row_preserves_direct_schematic_instance_lookup_alongside_private_subcells() {
    use part_rust_proto::ledare::stick::Part;
    use placement_rust_proto::ledare::rows::Subcell;

    // Build unchecked direct children (`XP`, `XN`) alongside a checked private subcell
    // `sub` owning `XC` (matching `sliced_row.stk.star`'s mixed row of subcells +
    // an unchecked direct schematic instance).
    let base_for_sub = dac_inputs("def layout():\n    pass\n");
    let latch_lib = base_for_sub.cells()[0].clone();
    let sub_geom = latch_lib
        .cells
        .iter()
        .find(|c| c.name == latch_lib.top)
        .and_then(|c| match &c.body {
            Some(cell::Body::Geometry(g)) => Some(g),
            _ => None,
        })
        .expect("latch geom");
    let mut sx0 = i64::MAX;
    let mut sy0 = i64::MAX;
    let mut sx1 = i64::MIN;
    let mut sy1 = i64::MIN;
    let mut vdd_pin = None;
    let mut vss_pin = None;
    for p in &sub_geom.pins {
        let r = p.rect.as_option().unwrap();
        sx0 = sx0.min(r.x0);
        sy0 = sy0.min(r.y0);
        sx1 = sx1.max(r.x1);
        sy1 = sy1.max(r.y1);
        if p.net == "vdd" && vdd_pin.is_none() {
            vdd_pin = Some((p.layer.clone(), r.clone()));
        }
        if p.net == "vss" && vss_pin.is_none() {
            vss_pin = Some((p.layer.clone(), r.clone()));
        }
    }
    let (vdd_layer, vdd_r) = vdd_pin.expect("vdd");
    let (vss_layer, vss_r) = vss_pin.expect("vss");
    let rect_reg = |x0: i64, y0: i64, x1: i64, y1: i64| CanonicalRegion {
        slabs: vec![RegionSlab {
            x0,
            x1,
            y_intervals: vec![YInterval {
                y0,
                y1,
                ..Default::default()
            }],
            ..Default::default()
        }],
        ..Default::default()
    };
    let mut renamed_lib = latch_lib.clone();
    renamed_lib.top = "sub".into();
    for c in &mut renamed_lib.cells {
        if c.name == "latch" {
            c.name = "sub".into();
        }
    }
    let sub_iface = PhysicalInterface {
        format_version: physical_interface::FORMAT_VERSION,
        semantics_version: physical_interface::SEMANTICS_VERSION,
        outline: MessageField::some(ProtoRect {
            x0: sx0,
            y0: sy0,
            x1: sx1,
            y1: sy1,
            ..Default::default()
        }),
        landmarks: vec![Landmark {
            name: "sub_mid".into(),
            axis: EnumValue::from(Axis::AXIS_HORIZONTAL),
            coordinate_quarter_nm: (sy0 + sy1) * 2,
            ..Default::default()
        }],
        ports: vec![
            InterfacePort {
                name: "vdd".into(),
                single_unnamed_site: true,
                sites: vec![Site {
                    key: String::new(),
                    layer: vdd_layer,
                    region: MessageField::some(rect_reg(vdd_r.x0, vdd_r.y0, vdd_r.x1, vdd_r.y1)),
                    straight_orientation: EnumValue::from(Axis::AXIS_HORIZONTAL),
                    ..Default::default()
                }],
                ..Default::default()
            },
            InterfacePort {
                name: "vss".into(),
                single_unnamed_site: true,
                sites: vec![Site {
                    key: String::new(),
                    layer: vss_layer,
                    region: MessageField::some(rect_reg(vss_r.x0, vss_r.y0, vss_r.x1, vss_r.y1)),
                    straight_orientation: EnumValue::from(Axis::AXIS_HORIZONTAL),
                    ..Default::default()
                }],
                ..Default::default()
            },
        ],
        ..Default::default()
    };
    let subcell = Subcell {
        part: MessageField::some(Part {
            name: "sub".into(),
            instances: vec!["XC".into()],
            ports: vec!["vdd".into(), "vss".into()],
            ..Default::default()
        }),
        cells: MessageField::some(renamed_lib),
        interface: MessageField::some(sub_iface),
        ..Default::default()
    };
    let make_inputs = |src: &str| {
        let mut pkg = crate::testing::dac();
        for m in &mut pkg.modules {
            if m.name == pkg.top
                && let Some(circuit_rust_proto::ledare::module::Body::Netlist(nl)) = &mut m.body
            {
                nl.intents.clear();
            }
        }
        crate::testing::dac_inputs_of(src, pkg).with_subcells(vec![subcell.clone()])
    };

    // 1. Direct unchecked schematic instance `"XP"` in a mixed row `[sub, "XP"]`
    //    is found via `placed.instance("XP")`, alongside `placed.instance(sub)`.
    let ok_src = "\
def sub():
    comp = cells(\"c\", \"XC\")
    place_rows([comp])

def layout():
    mixed = cells(\"mixed\", [sub, \"XP\"])
    other = cells(\"other\", \"XN\")
    placed = place_rows([mixed, other])
    xp = placed.instance(\"XP\")
    if xp.port(\"vss\").net != \"vss\":
        fail(\"expected XP.vss on vss\")
    s = placed.instance(sub)
    if s.port(\"vdd\").net != \"vdd\":
        fail(\"expected sub.vdd on vdd\")
";
    run(&make_inputs(ok_src))
        .unwrap_or_else(|e| panic!("mixed-row direct instance lookup must succeed: {e:?}"));

    // 2. String lookup for the private subcell in that mixed row is still rejected.
    let bad_sub_str = ok_src.replace("placed.instance(sub)", "placed.instance(\"sub\")");
    let err = err_text(&bad_sub_str, &make_inputs(&bad_sub_str));
    assert!(err.contains("private subcell"), "{err}");

    // 3. String lookup for inner instance `"XC"` owned by `sub` is still rejected.
    let bad_inner = ok_src.replace("placed.instance(\"XP\")", "placed.instance(\"XC\")");
    let err = err_text(&bad_inner, &make_inputs(&bad_inner));
    assert!(
        err.contains("cannot reach through private subcell"),
        "{err}"
    );

    // 4. `landmark_of(mixed, "sub_mid")` refuses a mixed row containing 2 cells.
    let bad_row_lm = "\
def sub():
    comp = cells(\"c\", \"XC\")
    place_rows([comp])

def layout():
    mixed = cells(\"mixed\", [sub, \"XP\"])
    other = cells(\"other\", \"XN\")
    place_rows([mixed, other])
    landmark_of(mixed, \"sub_mid\")
";
    let err = err_text(bad_row_lm, &make_inputs(bad_row_lm));
    assert!(err.contains("holds 2 cells"), "{err}");
}

#[test]
fn procedural_align_private_contact_set_honors_optional_sites_and_without_sites() {
    use part_rust_proto::ledare::stick::Part;
    use placement_rust_proto::ledare::rows::Subcell;

    let base_for_sub = dac_inputs("def layout():\n    pass\n");
    let latch_lib = base_for_sub.cells()[0].clone();
    let sub_geom = latch_lib
        .cells
        .iter()
        .find(|c| c.name == latch_lib.top)
        .and_then(|c| match &c.body {
            Some(cell::Body::Geometry(g)) => Some(g),
            _ => None,
        })
        .expect("latch geom");
    let mut sx0 = i64::MAX;
    let mut sy0 = i64::MAX;
    let mut sx1 = i64::MIN;
    let mut sy1 = i64::MIN;
    let mut vdd_pin = None;
    let mut vss_pin = None;
    for p in &sub_geom.pins {
        let r = p.rect.as_option().unwrap();
        sx0 = sx0.min(r.x0);
        sy0 = sy0.min(r.y0);
        sx1 = sx1.max(r.x1);
        sy1 = sy1.max(r.y1);
        if p.net == "vdd" && vdd_pin.is_none() {
            vdd_pin = Some((p.layer.clone(), r.clone()));
        }
        if p.net == "vss" && vss_pin.is_none() {
            vss_pin = Some((p.layer.clone(), r.clone()));
        }
    }
    let (vdd_layer, vdd_r) = vdd_pin.expect("vdd");
    let (vss_layer, vss_r) = vss_pin.expect("vss");
    let rect_reg = |x0: i64, y0: i64, x1: i64, y1: i64| CanonicalRegion {
        slabs: vec![RegionSlab {
            x0,
            x1,
            y_intervals: vec![YInterval {
                y0,
                y1,
                ..Default::default()
            }],
            ..Default::default()
        }],
        ..Default::default()
    };
    let w_vdd = (vdd_r.x1 - vdd_r.x0) / 3;
    let w_vss = (vss_r.x1 - vss_r.x0) / 3;
    let mut renamed_lib = latch_lib.clone();
    renamed_lib.top = "inner".into();
    for c in &mut renamed_lib.cells {
        if c.name == "latch" {
            c.name = "inner".into();
        }
    }
    let sub_iface = PhysicalInterface {
        format_version: physical_interface::FORMAT_VERSION,
        semantics_version: physical_interface::SEMANTICS_VERSION,
        outline: MessageField::some(ProtoRect {
            x0: sx0,
            y0: sy0,
            x1: sx1,
            y1: sy1,
            ..Default::default()
        }),
        ports: vec![
            InterfacePort {
                name: "vdd".into(),
                single_unnamed_site: false,
                sites: vec![
                    Site {
                        key: "bus".into(),
                        layer: vdd_layer.clone(),
                        region: MessageField::some(rect_reg(
                            vdd_r.x0 + w_vdd,
                            vdd_r.y0,
                            vdd_r.x0 + 2 * w_vdd,
                            vdd_r.y1,
                        )),
                        straight_orientation: EnumValue::from(Axis::AXIS_HORIZONTAL),
                        optional_site: false,
                        ..Default::default()
                    },
                    Site {
                        key: "left".into(),
                        layer: vdd_layer.clone(),
                        region: MessageField::some(rect_reg(
                            vdd_r.x0,
                            vdd_r.y0,
                            vdd_r.x0 + w_vdd - 10,
                            vdd_r.y1,
                        )),
                        straight_orientation: EnumValue::from(Axis::AXIS_VERTICAL),
                        optional_site: true,
                        ..Default::default()
                    },
                    Site {
                        key: "right".into(),
                        layer: vdd_layer,
                        region: MessageField::some(rect_reg(
                            vdd_r.x0 + 2 * w_vdd + 10,
                            vdd_r.y0,
                            vdd_r.x1,
                            vdd_r.y1,
                        )),
                        straight_orientation: EnumValue::from(Axis::AXIS_VERTICAL),
                        optional_site: true,
                        ..Default::default()
                    },
                ],
                ..Default::default()
            },
            InterfacePort {
                name: "vss".into(),
                single_unnamed_site: false,
                sites: vec![
                    Site {
                        key: "main".into(),
                        layer: vss_layer.clone(),
                        region: MessageField::some(rect_reg(
                            vss_r.x0,
                            vss_r.y0,
                            vss_r.x0 + w_vss - 10,
                            vss_r.y1,
                        )),
                        straight_orientation: EnumValue::from(Axis::AXIS_HORIZONTAL),
                        optional_site: false,
                        ..Default::default()
                    },
                    Site {
                        key: "aux".into(),
                        layer: vss_layer.clone(),
                        region: MessageField::some(rect_reg(
                            vss_r.x0 + w_vss,
                            vss_r.y0,
                            vss_r.x0 + 2 * w_vss - 10,
                            vss_r.y1,
                        )),
                        straight_orientation: EnumValue::from(Axis::AXIS_HORIZONTAL),
                        optional_site: false,
                        ..Default::default()
                    },
                    Site {
                        key: "probe".into(),
                        layer: vss_layer,
                        region: MessageField::some(rect_reg(
                            vss_r.x0 + 2 * w_vss,
                            vss_r.y0,
                            vss_r.x1,
                            vss_r.y1,
                        )),
                        straight_orientation: EnumValue::from(Axis::AXIS_HORIZONTAL),
                        optional_site: true,
                        ..Default::default()
                    },
                ],
                ..Default::default()
            },
        ],
        ..Default::default()
    };
    let subcell = Subcell {
        part: MessageField::some(Part {
            name: "inner".into(),
            instances: vec!["XC".into()],
            ports: vec!["vdd".into(), "vss".into()],
            ..Default::default()
        }),
        cells: MessageField::some(renamed_lib),
        interface: MessageField::some(sub_iface),
        ..Default::default()
    };
    let make_inputs = |src: &str| dac_inputs(src).with_subcells(vec![subcell.clone()]);

    let make_src = |cs_expr: &str| {
        format!(
            "\
def inner():
    c = cells(\"c\", \"XC\")
    place_rows([c])

def layout():
    r_sub = cells(\"r_sub\", inner)
    r_arr = cells(\"r_arr\", \"XP | XN\", mirrored = [\"XP\"])
    vss_r = rail(\"vss_r\", \"vss\")
    f0 = frame(\"f0\", [r_sub])
    f1 = frame(\"f1\", [r_arr, vss_r])
    place_rows([f0, f1], align = [midline({cs_expr}), midline(vss_r)])
"
        )
    };

    // 1. Unfiltered default `contact_set(r_sub, "vdd")` skips optional `left`/`right`.
    let default_src = make_src("contact_set(r_sub, \"vdd\")");
    run(&make_inputs(&default_src)).unwrap_or_else(|e| {
        panic!("unfiltered private contact_set align with optional siblings must succeed: {e:?}")
    });

    // 2. `without_sites = ["aux"]` leaves single site `main` and succeeds.
    let without_src = make_src("contact_set(r_sub, \"vss\", without_sites = [\"aux\"])");
    run(&make_inputs(&without_src)).unwrap_or_else(|e| {
        panic!("without_sites leaving one private site must align cleanly: {e:?}")
    });

    // 3. Unfiltered `contact_set(r_sub, "vss")` with 2 required sites fails cleanly.
    let multi_src = make_src("contact_set(r_sub, \"vss\")");
    let err = err_text(&multi_src, &make_inputs(&multi_src));
    assert!(
        err.contains("matched 2 sites") && err.contains("main") && err.contains("aux"),
        "{err}"
    );
}

#[test]
fn procedural_disjoint_private_site_meets_succeed_and_overlapping_site_meets_fail() {
    use cell_rust_proto::ledare::{Cell, Geometry, Pin, Shape};
    use circuit_rust_proto::ledare::port;
    use part_rust_proto::ledare::stick::Part;
    use placement_rust_proto::ledare::rows::Subcell;

    let pdk_name = "sky130A".to_string();
    let rect_msg = |x0: i64, y0: i64, x1: i64, y1: i64| ProtoRect {
        x0,
        y0,
        x1,
        y1,
        ..Default::default()
    };
    let rect_reg = |x0: i64, y0: i64, x1: i64, y1: i64| CanonicalRegion {
        slabs: vec![RegionSlab {
            x0,
            x1,
            y_intervals: vec![YInterval {
                y0,
                y1,
                ..Default::default()
            }],
            ..Default::default()
        }],
        ..Default::default()
    };
    let pos_r = (200, 0, 500, 1200);
    let mid_r = (1350, 0, 1650, 1200);
    let neg_r = (2500, 0, 2800, 1200);
    let make_sub = |name: &str, inst: &str, with_mid: bool| -> Subcell {
        let mut pin_rects = vec![("pos", pos_r), ("neg", neg_r)];
        if with_mid {
            pin_rects.insert(1, ("mid", mid_r));
        }
        let mut shapes = Vec::new();
        let mut pins = Vec::new();
        let mut sites = Vec::new();
        for (key, (x0, y0, x1, y1)) in pin_rects {
            shapes.push(Shape {
                layer: "m3".into(),
                net: "vss".into(),
                rect: MessageField::some(rect_msg(x0, y0, x1, y1)),
                ..Default::default()
            });
            pins.push(Pin {
                layer: "m3".into(),
                net: "vss".into(),
                rect: MessageField::some(rect_msg(x0, y0, x1, y1)),
                ..Default::default()
            });
            sites.push(Site {
                key: key.into(),
                layer: "m3".into(),
                region: MessageField::some(rect_reg(x0, y0, x1, y1)),
                designated: MessageField::some(DesignatedConductor {
                    orientation: EnumValue::from(Axis::AXIS_VERTICAL),
                    x0,
                    y0,
                    x1,
                    y1,
                    mating_ends: vec![
                        physical_interface_rust_proto::ledare::MatingEnd {
                            side: EnumValue::from(port::Edge::TOP),
                            continuable: false,
                            ..Default::default()
                        },
                        physical_interface_rust_proto::ledare::MatingEnd {
                            side: EnumValue::from(port::Edge::BOTTOM),
                            continuable: false,
                            ..Default::default()
                        },
                    ],
                    ..Default::default()
                }),
                ..Default::default()
            });
        }
        let lib = Library {
            pdk: pdk_name.clone(),
            top: name.into(),
            cells: vec![Cell {
                name: name.into(),
                body: Some(cell::Body::Geometry(Box::new(Geometry {
                    shapes,
                    pins,
                    abutting: vec![
                        EnumValue::from(port::Edge::TOP),
                        EnumValue::from(port::Edge::BOTTOM),
                    ],
                    ..Default::default()
                }))),
                ..Default::default()
            }],
            ..Default::default()
        };
        let iface = PhysicalInterface {
            format_version: physical_interface::FORMAT_VERSION,
            semantics_version: physical_interface::SEMANTICS_VERSION,
            outline: MessageField::some(rect_msg(200, 0, 2800, 1200)),
            ports: vec![InterfacePort {
                name: "vss".into(),
                single_unnamed_site: false,
                sites,
                ..Default::default()
            }],
            ..Default::default()
        };
        Subcell {
            part: MessageField::some(Part {
                name: name.into(),
                instances: vec![inst.into()],
                ports: vec!["vss".into()],
                ..Default::default()
            }),
            cells: MessageField::some(lib),
            interface: MessageField::some(iface),
            ..Default::default()
        }
    };

    let make_src = |meets_block: &str| {
        format!(
            "\
def sub_a():
    r = cells(\"ra\", \"XP\")
    place_rows([r])

def sub_b():
    r = cells(\"rb\", \"XN\")
    place_rows([r])

def layout():
    comp = cells(\"comp\", \"XC\")
    r_a = cells(\"r_a\", sub_a)
    r_b = cells(\"r_b\", sub_b)
{meets_block}    place_rows([comp, r_a, r_b], gaps = [exact_gap(\"r_a\", \"r_b\", 0)])
"
        )
    };
    let make_inputs = |src: &str, with_mid: bool| {
        let mut pkg = crate::testing::dac();
        for m in &mut pkg.modules {
            if m.name == pkg.top
                && let Some(circuit_rust_proto::ledare::module::Body::Netlist(nl)) = &mut m.body
            {
                nl.intents.clear();
            }
        }
        crate::testing::dac_inputs_of(src, pkg).with_subcells(vec![
            make_sub("sub_a", "XP", with_mid),
            make_sub("sub_b", "XN", with_mid),
        ])
    };

    // 1. Disjoint `only_sites = ["pos"]` and `only_sites = ["neg"]` succeed.
    let disjoint_only = make_src(
        "    meet(contact_set(r_a, \"vss\", only_sites = [\"pos\"]), contact_set(r_b, \"vss\", only_sites = [\"pos\"]))\n\
         \x20\x20\x20\x20meet(contact_set(r_a, \"vss\", only_sites = [\"neg\"]), contact_set(r_b, \"vss\", only_sites = [\"neg\"]))\n",
    );
    run(&make_inputs(&disjoint_only, false))
        .unwrap_or_else(|e| panic!("disjoint private-site meets must succeed: {e:?}"));

    // 2. Disjoint `only_sites = ["pos"]` and `without_sites = ["pos"]` succeed.
    let disjoint_without = make_src(
        "    meet(contact_set(r_a, \"vss\", only_sites = [\"pos\"]), contact_set(r_b, \"vss\", only_sites = [\"pos\"]))\n\
         \x20\x20\x20\x20meet(contact_set(r_a, \"vss\", without_sites = [\"pos\"]), contact_set(r_b, \"vss\", without_sites = [\"pos\"]))\n",
    );
    run(&make_inputs(&disjoint_without, false)).unwrap_or_else(|e| {
        panic!("disjoint only_sites/without_sites private meets must succeed: {e:?}")
    });

    // 3. Overlapping `only_sites = ["pos", "mid"]` and `only_sites = ["mid", "neg"]` fail on `mid`.
    let overlap_only = make_src(
        "    meet(contact_set(r_a, \"vss\", only_sites = [\"pos\", \"mid\"]), contact_set(r_b, \"vss\", only_sites = [\"pos\", \"mid\"]))\n\
         \x20\x20\x20\x20meet(contact_set(r_a, \"vss\", only_sites = [\"mid\", \"neg\"]), contact_set(r_b, \"vss\", only_sites = [\"mid\", \"neg\"]))\n",
    );
    let err = err_text(&overlap_only, &make_inputs(&overlap_only, true));
    assert!(
        err.contains("already participates in") && err.contains("mid"),
        "{err}"
    );

    // 4. Overlapping unfiltered default and `only_sites = ["pos"]` fail on `pos`.
    let overlap_default = make_src(
        "    meet(contact_set(r_a, \"vss\"), contact_set(r_b, \"vss\"))\n\
         \x20\x20\x20\x20meet(contact_set(r_a, \"vss\", only_sites = [\"pos\"]), contact_set(r_b, \"vss\", only_sites = [\"pos\"]))\n",
    );
    let err = err_text(&overlap_default, &make_inputs(&overlap_default, false));
    assert!(
        err.contains("already participates in") && err.contains("pos"),
        "{err}"
    );
}

#[test]
fn procedural_private_subcell_accepts_keyword_identifier_site_key() {
    use part_rust_proto::ledare::stick::Part;
    use physical_interface_rust_proto::ledare::WholeForwardRequirement;
    use placement_rust_proto::ledare::rows::Subcell;

    // A Stick-authored site key such as `"in"` (a Python keyword, valid identifier)
    // forwarded through a private subcell must be accessible via
    // `placed.instance(inner).port("vdd").site("in")`, `only_sites = ["in"]`,
    // `without_sites = ["in"]`, and `forward("XC.vdd")`.
    let base_for_sub = dac_inputs("def layout():\n    pass\n");
    let latch_lib = base_for_sub.cells()[0].clone();
    let sub_geom = latch_lib
        .cells
        .iter()
        .find(|c| c.name == latch_lib.top)
        .and_then(|c| match &c.body {
            Some(cell::Body::Geometry(g)) => Some(g),
            _ => None,
        })
        .expect("latch geom");
    let mut sx0 = i64::MAX;
    let mut sy0 = i64::MAX;
    let mut sx1 = i64::MIN;
    let mut sy1 = i64::MIN;
    let mut vdd_pin = None;
    let mut vss_pin = None;
    for p in &sub_geom.pins {
        let r = p.rect.as_option().unwrap();
        sx0 = sx0.min(r.x0);
        sy0 = sy0.min(r.y0);
        sx1 = sx1.max(r.x1);
        sy1 = sy1.max(r.y1);
        if p.net == "vdd" && vdd_pin.is_none() {
            vdd_pin = Some((p.layer.clone(), r.clone()));
        }
        if p.net == "vss" && vss_pin.is_none() {
            vss_pin = Some((p.layer.clone(), r.clone()));
        }
    }
    let (vdd_layer, vdd_r) = vdd_pin.expect("vdd");
    let (vss_layer, vss_r) = vss_pin.expect("vss");
    let mid_x = (vdd_r.x0 + vdd_r.x1) / 2;
    let rect_reg = |x0: i64, y0: i64, x1: i64, y1: i64| CanonicalRegion {
        slabs: vec![RegionSlab {
            x0,
            x1,
            y_intervals: vec![YInterval {
                y0,
                y1,
                ..Default::default()
            }],
            ..Default::default()
        }],
        ..Default::default()
    };
    let mut renamed = latch_lib.clone();
    renamed.top = "inner".into();
    for c in &mut renamed.cells {
        if c.name == "latch" {
            c.name = "inner".into();
        }
    }
    let sub_iface = PhysicalInterface {
        format_version: physical_interface::FORMAT_VERSION,
        semantics_version: physical_interface::SEMANTICS_VERSION,
        outline: MessageField::some(ProtoRect {
            x0: sx0,
            y0: sy0,
            x1: sx1,
            y1: sy1,
            ..Default::default()
        }),
        ports: vec![
            InterfacePort {
                name: "vdd".into(),
                single_unnamed_site: false,
                sites: vec![
                    Site {
                        key: "in".into(),
                        layer: vdd_layer.clone(),
                        region: MessageField::some(rect_reg(
                            vdd_r.x0,
                            vdd_r.y0,
                            mid_x - 20,
                            vdd_r.y1,
                        )),
                        straight_orientation: EnumValue::from(Axis::AXIS_HORIZONTAL),
                        optional_site: false,
                        ..Default::default()
                    },
                    Site {
                        key: "aux".into(),
                        layer: vdd_layer,
                        region: MessageField::some(rect_reg(
                            mid_x + 20,
                            vdd_r.y0,
                            vdd_r.x1,
                            vdd_r.y1,
                        )),
                        straight_orientation: EnumValue::from(Axis::AXIS_HORIZONTAL),
                        optional_site: false,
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
                    layer: vss_layer,
                    region: MessageField::some(rect_reg(vss_r.x0, vss_r.y0, vss_r.x1, vss_r.y1)),
                    straight_orientation: EnumValue::from(Axis::AXIS_HORIZONTAL),
                    ..Default::default()
                }],
                ..Default::default()
            },
        ],
        requirements: vec![Requirement {
            port: "vdd".into(),
            kind: Some(requirement::Kind::WholeForward(Box::new(
                WholeForwardRequirement {
                    instance: "XC".into(),
                    child_port: "vdd".into(),
                    site_keys: vec!["in".into(), "aux".into()],
                    ..Default::default()
                },
            ))),
            ..Default::default()
        }],
        ..Default::default()
    };
    let subcell = Subcell {
        part: MessageField::some(Part {
            name: "inner".into(),
            instances: vec!["XC".into()],
            ports: vec!["vdd".into(), "vss".into()],
            ..Default::default()
        }),
        cells: MessageField::some(renamed),
        interface: MessageField::some(sub_iface),
        ..Default::default()
    };
    let src = "\
def inner():
    c = cells(\"c\", \"XC\")
    place_rows([c])

def layout():
    sub_row = cells(\"sub_row\", inner)
    arrays = cells(\"arrays\", \"XP | XN\", mirrored = [\"XP\"])
    placed = place_rows([sub_row, arrays])
    s_in = placed.instance(inner).port(\"vdd\").site(\"in\")
    if s_in.site_key != \"in\":
        fail(\"expected keyword site key `in`\")
    [c_in] = contacts(sub_row, \"vdd\", only_sites = [\"in\"])
    [c_aux] = contacts(sub_row, \"vdd\", without_sites = [\"in\"])
    if c_in == c_aux:
        fail(\"expected distinct `in` and `aux` contacts\")
    v_in = land(\"v_in\", c_in, top = \"m4\")
    v_aux = land(\"v_aux\", c_aux, top = \"m4\")
    segment(\"s_vdd\", v_in, v_aux, layer = \"m4\", direction = \"right\")
    return interface(
        ports = [
            port(\"vdd\", sites = {\"in\": s_in, \"aux\": contact_set(sub_row, \"vdd\", without_sites = [\"in\"])}, optional_sites = [\"aux\"]),
            port(\"vss\", placed.instance(inner).port(\"vss\").site()),
        ],
        requires_from_parent = [
            connect(\"vdd\", all_of = [\"in\"]),
        ],
    )
";
    let inp = dac_inputs(src).with_subcells(vec![subcell]);
    let out = run(&inp).unwrap_or_else(|e| {
        panic!("keyword site key `in` through procedural private subcell must succeed: {e:?}")
    });
    let iface = out
        .expanded
        .authored_interface
        .as_option()
        .expect("authored_interface");
    assert_eq!(iface.ports[0].sites[0].key, "in");
    assert_eq!(iface.ports[0].sites[1].key, "aux");
}
