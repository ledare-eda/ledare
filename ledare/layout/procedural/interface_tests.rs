// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Unit tests for procedural layout `interface(...)`, single-use declaration
//! tracking, `statement(line_at(...))`, `run(piece)`, `union(...)`,
//! `placed.instance(...).port(...).site(...)` / `.sites`, `only_sites` /
//! `without_sites`, `place_rows(..., align = (...))` with `landmark_of`, and
//! routing to nonrectangular sites.

use buffa::{EnumValue, Message, MessageField};
use cell_rust_proto::ledare::{Library, Rect as ProtoRect, cell};
use cell_tree::Tree;
use child_cells::{Child, ChildBinding, Children};
use declarations_rust_proto::ledare::procedural::{InstanceBinding, SchematicBindings};
use expansion_rust_proto::ledare::stick::{authored_access_leaf, authored_line};
use physical_interface_rust_proto::ledare::{
    Axis, CanonicalRegion, ConnectForm, ConnectRequirement, DesignatedConductor, InterfaceIdentity,
    InterfacePort, Landmark, PhysicalInterface, RegionSlab, Requirement, RequirementOrigin, Site,
    YInterval, requirement, requirement_origin,
};

use crate::run;
use crate::testing::{dac_inputs, program};

fn err_text(text: &str, inp: &crate::Inputs) -> String {
    match run(inp) {
        Ok(_) => panic!("expected script to fail:\n{text}"),
        Err(diags) => diags
            .iter()
            .map(|d| d.render(crate::testing::NAME, text))
            .collect::<Vec<_>>()
            .join("\n"),
    }
}

fn checked_dac_inputs(text: &str, nonrect_vdd: bool) -> crate::Inputs {
    checked_dac_inputs_full(text, nonrect_vdd, false, false)
}

fn checked_dac_inputs_with_options(
    text: &str,
    nonrect_vdd: bool,
    designate_nonrect_strip: bool,
) -> crate::Inputs {
    checked_dac_inputs_full(text, nonrect_vdd, designate_nonrect_strip, false)
}

fn checked_dac_inputs_full(
    text: &str,
    nonrect_vdd: bool,
    designate_nonrect_strip: bool,
    sole_named_vdd: bool,
) -> crate::Inputs {
    checked_dac_inputs_with_key(
        text,
        nonrect_vdd,
        designate_nonrect_strip,
        sole_named_vdd.then_some("bus"),
        "sig_mid",
    )
}

fn checked_dac_inputs_with_key(
    text: &str,
    nonrect_vdd: bool,
    designate_nonrect_strip: bool,
    sole_named_vdd_key: Option<&str>,
    landmark_name: &str,
) -> crate::Inputs {
    checked_dac_inputs_on_full(
        dac_inputs(text),
        nonrect_vdd,
        designate_nonrect_strip,
        sole_named_vdd_key,
        landmark_name,
    )
}

fn checked_dac_inputs_on(
    base: crate::Inputs,
    nonrect_vdd: bool,
    designate_nonrect_strip: bool,
) -> crate::Inputs {
    checked_dac_inputs_on_full(base, nonrect_vdd, designate_nonrect_strip, None, "sig_mid")
}

fn checked_dac_inputs_on_full(
    base: crate::Inputs,
    nonrect_vdd: bool,
    designate_nonrect_strip: bool,
    sole_named_vdd_key: Option<&str>,
    landmark_name: &str,
) -> crate::Inputs {
    let sole_named_vdd = sole_named_vdd_key.is_some();
    let latch_lib = base.cells()[0].clone();
    let half_lib = base.cells()[1].clone();
    let pdk_digest = physical_interface::sha256_hex(&base.tech().pdk().encode_to_vec());

    let build_checked = |field: &str,
                         target: &str,
                         lib: &Library,
                         multi_vdd: bool,
                         nonrect: bool,
                         landmark_y_qnm: i64|
     -> Child {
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
            .expect("top geom");
        let mut by_net: std::collections::BTreeMap<String, Vec<(&str, ProtoRect)>> =
            std::collections::BTreeMap::new();
        for p in &geom.pins {
            let r = p.rect.as_option().unwrap();
            by_net
                .entry(p.net.clone())
                .or_default()
                .push((p.layer.as_str(), r.clone()));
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
        for rect in geom
            .shapes
            .iter()
            .filter_map(|s| s.rect.as_option())
            .chain(geom.pins.iter().filter_map(|p| p.rect.as_option()))
        {
            x0 = x0.min(rect.x0);
            y0 = y0.min(rect.y0);
            x1 = x1.max(rect.x1);
            y1 = y1.max(rect.y1);
        }
        let outline = ProtoRect {
            x0,
            y0,
            x1,
            y1,
            ..Default::default()
        };

        let mut ports = Vec::new();
        let mut requirements = Vec::new();
        for (net, pins) in by_net {
            if multi_vdd && sole_named_vdd && net == "vdd" {
                let (layer, r) = &pins[0];
                let reg = rect_region(r.x0, r.y0, r.x1, r.y1);
                ports.push(InterfacePort {
                    name: net,
                    single_unnamed_site: false,
                    sites: vec![Site {
                        key: sole_named_vdd_key.unwrap_or("bus").into(),
                        layer: (*layer).into(),
                        region: MessageField::some(reg),
                        straight_orientation: EnumValue::from(Axis::AXIS_HORIZONTAL),
                        ..Default::default()
                    }],
                    ..Default::default()
                });
            } else if multi_vdd && net == "vdd" {
                let (layer, r) = &pins[0];
                let mid_x = (r.x0 + r.x1) / 2;
                let left_reg = rect_region(r.x0, r.y0, mid_x - 20, r.y1);
                let right_reg = rect_region(mid_x + 20, r.y0, r.x1, r.y1);
                let probe_reg = rect_region(mid_x - 10, r.y0, mid_x + 10, r.y1);
                let l_site_reg = if nonrect {
                    // Explicit L-shaped nonrectangular region (2 slabs of different y spans).
                    CanonicalRegion {
                        slabs: vec![
                            RegionSlab {
                                x0: r.x0,
                                x1: r.x0 + 60,
                                y_intervals: vec![YInterval {
                                    y0: r.y0,
                                    y1: r.y1,
                                    ..Default::default()
                                }],
                                ..Default::default()
                            },
                            RegionSlab {
                                x0: r.x0 + 60,
                                x1: mid_x - 20,
                                y_intervals: vec![YInterval {
                                    y0: r.y0,
                                    y1: r.y0 + 60,
                                    ..Default::default()
                                }],
                                ..Default::default()
                            },
                        ],
                        ..Default::default()
                    }
                } else {
                    left_reg
                };
                let left_designated = if nonrect && designate_nonrect_strip {
                    let slab0 = &l_site_reg.slabs[0];
                    let yint = &slab0.y_intervals[0];
                    MessageField::some(DesignatedConductor {
                        orientation: EnumValue::from(Axis::AXIS_VERTICAL),
                        x0: slab0.x0,
                        y0: yint.y0,
                        x1: slab0.x1,
                        y1: yint.y1,
                        mating_ends: vec![physical_interface_rust_proto::ledare::MatingEnd {
                            side: EnumValue::from(circuit_rust_proto::ledare::port::Edge::TOP),
                            continuable: true,
                            ..Default::default()
                        }],
                        ..Default::default()
                    })
                } else {
                    MessageField::none()
                };
                ports.push(InterfacePort {
                    name: net.clone(),
                    single_unnamed_site: false,
                    sites: vec![
                        Site {
                            key: "left".into(),
                            layer: (*layer).into(),
                            region: MessageField::some(l_site_reg),
                            straight_orientation: EnumValue::from(if nonrect {
                                Axis::AXIS_UNSPECIFIED
                            } else {
                                Axis::AXIS_HORIZONTAL
                            }),
                            designated: left_designated,
                            optional_site: false,
                            ..Default::default()
                        },
                        Site {
                            key: "right".into(),
                            layer: (*layer).into(),
                            region: MessageField::some(right_reg),
                            straight_orientation: EnumValue::from(Axis::AXIS_HORIZONTAL),
                            optional_site: false,
                            ..Default::default()
                        },
                        Site {
                            key: "probe".into(),
                            layer: (*layer).into(),
                            region: MessageField::some(probe_reg),
                            straight_orientation: EnumValue::from(Axis::AXIS_HORIZONTAL),
                            optional_site: true,
                            ..Default::default()
                        },
                    ],
                    ..Default::default()
                });
                requirements.push(Requirement {
                    port: net.clone(),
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
                let reg = rect_region(r.x0, r.y0, r.x1, r.y1);
                ports.push(InterfacePort {
                    name: net,
                    single_unnamed_site: true,
                    sites: vec![Site {
                        key: String::new(),
                        layer: (*layer).into(),
                        region: MessageField::some(reg),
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
                top_cell: lib.top.clone(),
                pdk: lib.pdk.clone(),
                pdk_rules_digest: pdk_digest.clone(),
                cell_fingerprint: fp,
                declarations_digest: format!("decl-{field}"),
                unchecked: false,
                ..Default::default()
            }),
            outline: MessageField::some(outline),
            landmarks: vec![Landmark {
                name: landmark_name.into(),
                axis: EnumValue::from(Axis::AXIS_HORIZONTAL),
                coordinate_quarter_nm: landmark_y_qnm,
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

    let bindings = SchematicBindings {
        module: "dac".into(),
        instances: vec![
            InstanceBinding {
                name: "XC".into(),
                child_field: "comparator".into(),
                ..Default::default()
            },
            InstanceBinding {
                name: "XP".into(),
                child_field: "half_primary".into(),
                ..Default::default()
            },
            InstanceBinding {
                name: "XN".into(),
                child_field: "half_primary".into(),
                ..Default::default()
            },
        ],
        ..Default::default()
    };
    base.with_bindings(bindings).with_children(Children::new([
        build_checked(
            "comparator",
            "//pkg:latch",
            &latch_lib,
            true,
            nonrect_vdd,
            1600,
        ),
        build_checked("half_primary", "//pkg:half", &half_lib, false, false, 800),
    ]))
}

#[test]
fn single_use_declaration_tracking_and_statement_rules() {
    let dac_rows = "comp = cells(\"comparator\", \"XC\")\n\
        arrays = cells(\"arrays\", \"XP | XN\", mirrored = [\"XP\"])\n\
        rvss = rail(\"vss\", \"vss\")\n\
        placed = place_rows([comp, arrays, rvss], gaps = [exact_gap(\"comparator\", \"arrays\", 0)])\n\
        xc = placed.instance(\"XC\")\n";

    // 1. Unused `port(...)` diagnosed at construction line.
    let unused_port = program(&format!(
        "{dac_rows}\
         dangling = port(\"vdd\", xc.port(\"vdd\").site(\"left\"))\n\
         return interface(ports = [port(\"vdd\", xc.port(\"vdd\").site(\"right\")), port(\"vss\", rvss)])\n"
    ));
    let err = err_text(&unused_port, &checked_dac_inputs(&unused_port, false));
    assert!(err.contains("unused `port` declaration"), "{err}");

    // 2. Duplicate consumption of `port(...)` diagnosed at both consumer spans.
    let dup_port = program(&format!(
        "{dac_rows}\
         p1 = port(\"vdd\", xc.port(\"vdd\").site(\"left\"))\n\
         return interface(ports = [p1, p1])\n"
    ));
    let err = err_text(&dup_port, &checked_dac_inputs(&dup_port, false));
    assert!(err.contains("duplicate use of `port` declaration"), "{err}");

    // 3. Helper-returned declaration + unevaluated branch + shared line value all succeed!
    let helper_ok = "def make_port(name, src):\n\
         \x20\x20\x20\x20return port(name, src)\n\
         \n\
         def layout():\n\
         \x20\x20\x20\x20comp = cells(\"comparator\", \"XC\")\n\
         \x20\x20\x20\x20arrays = cells(\"arrays\", \"XP | XN\", mirrored = [\"XP\"])\n\
         \x20\x20\x20\x20rvss = rail(\"vss\", \"vss\")\n\
         \x20\x20\x20\x20placed = place_rows([comp, arrays, rvss], gaps = [exact_gap(\"comparator\", \"arrays\", 0)])\n\
         \x20\x20\x20\x20xc = placed.instance(\"XC\")\n\
         \x20\x20\x20\x20if False:\n\
         \x20\x20\x20\x20\x20\x20\x20\x20port(\"vss\", rvss)\n\
         \x20\x20\x20\x20m = midline(rvss)\n\
         \x20\x20\x20\x20statement(line_at(m, y = 0))\n\
         \x20\x20\x20\x20return interface(\n\
         \x20\x20\x20\x20\x20\x20\x20\x20ports = [\n\
         \x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20make_port(\"vdd\", xc.port(\"vdd\").site(\"left\")),\n\
         \x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20make_port(\"vss\", rvss),\n\
         \x20\x20\x20\x20\x20\x20\x20\x20],\n\
         \x20\x20\x20\x20\x20\x20\x20\x20landmarks = {\"vss_y\": m, \"mid_y\": midline(xc.port(\"vdd\").site(\"left\"), rvss)},\n\
         \x20\x20\x20\x20\x20\x20\x20\x20guarantees = [abut(\"left\", \"right\"), line_at(landmark(\"vss_y\"), y = 0)],\n\
         \x20\x20\x20\x20)\n";
    let out = run(&checked_dac_inputs(helper_ok, false))
        .unwrap_or_else(|e| panic!("helper_ok failed: {e:?}"));
    let authored = out
        .expanded
        .authored_interface
        .as_option()
        .expect("authored");
    assert!(authored.explicit_interface);
    assert_eq!(authored.landmarks.len(), 2);
    assert_eq!(authored.abut_edges, vec!["left", "right"]);
    assert_eq!(authored.line_positions.len(), 2);

    // 4. `statement(abut(...))` rejected at call site (`statement` accepts ONLY `line_at`).
    let bad_stmt = program(&format!(
        "{dac_rows}\
         statement(abut(\"left\"))\n\
         return interface(ports = [port(\"vss\", rvss)])\n"
    ));
    let err = err_text(&bad_stmt, &checked_dac_inputs(&bad_stmt, false));
    assert!(
        err.contains("statement") && err.contains("line_at"),
        "{err}"
    );

    // 5. Retired imperative `export(...)` and standalone `abut(...)` are rejected.
    let retired_export = program(&format!(
        "{dac_rows}\
         export(\"vss\", terminal(\"t\", source = \"vss.rail\"))\n\
         return interface(ports = [port(\"vdd\", xc.port(\"vdd\").site(\"left\")), port(\"vss\", rvss)])\n"
    ));
    let err = err_text(&retired_export, &checked_dac_inputs(&retired_export, false));
    assert!(err.contains("export"), "{err}");

    let standalone_abut = program(&format!(
        "{dac_rows}\
         abut(\"left\")\n"
    ));
    let err = err_text(
        &standalone_abut,
        &checked_dac_inputs(&standalone_abut, false),
    );
    assert!(
        err.contains("unused `abut` declaration") && err.contains("interface(guarantees = [...])"),
        "{err}"
    );
}

#[test]
fn placed_instance_selectors_union_run_filters_and_nonrectangular_routing() {
    // 1. Valid: `placed.instance("XC").port("vdd").site("left")`, `.sites` order
    //    (including optional), `union(...)`, `run(seg)`, `only_sites`/`without_sites`.
    let script = program(
        "comp = cells(\"comparator\", \"XC\")\n\
         arrays = cells(\"arrays\", \"XP | XN\", mirrored = [\"XP\"])\n\
         placed = place_rows([comp, arrays], gaps = [exact_gap(\"comparator\", \"arrays\", 0)])\n\
         xc = placed.instance(\"XC\")\n\
         vdd_port = xc.port(\"vdd\")\n\
         if len(vdd_port.sites) != 3:\n\
         \x20\x20\x20\x20fail(\"expected 3 sites including optional\")\n\
         left_site = vdd_port.site(\"left\")\n\
         right_site = vdd_port.site(\"right\")\n\
         probe_site = vdd_port.site(\"probe\")\n\
         if not probe_site.optional:\n\
         \x20\x20\x20\x20fail(\"expected probe to be optional\")\n\
         # Route to `right` via `only_sites` and `terminal(source = site)`:\n\
         [r_term] = contacts(\"comparator\", \"vdd\", only_sites = [\"right\"])\n\
         r_via = land(\"v_r\", r_term, top = \"m3\")\n\
         t_left = terminal(\"vdd_l\", source = left_site)\n\
         l_via = land(\"v_l\", t_left, top = \"m3\")\n\
         seg = segment(\"s_vdd\", l_via, r_via, layer = \"m3\", direction = \"right\")\n\
         return interface(\n\
         \x20\x20\x20\x20ports = [\n\
         \x20\x20\x20\x20\x20\x20\x20\x20port(\"vdd\", sites = {\"main\": union(run(seg), right_site), \"probe\": probe_site}, optional_sites = [\"probe\"]),\n\
         \x20\x20\x20\x20\x20\x20\x20\x20port(\"vss\", xc.port(\"vss\").site()),\n\
         \x20\x20\x20\x20],\n\
         \x20\x20\x20\x20landmarks = {\"xc_sig\": landmark_of(\"XC\", \"sig_mid\")},\n\
         \x20\x20\x20\x20requires_from_parent = [connect(\"vdd\", all_of = [\"main\"])],\n\
         )\n",
    );
    let out = run(&checked_dac_inputs(&script, false)).unwrap_or_else(|e| panic!("failed: {e:?}"));
    let authored = out
        .expanded
        .authored_interface
        .as_option()
        .expect("authored");
    assert!(authored.explicit_interface);
    let vdd = authored
        .ports
        .iter()
        .find(|p| p.name == "vdd")
        .expect("vdd");
    assert_eq!(vdd.sites.len(), 2);
    assert_eq!(vdd.sites[0].key, "main");
    assert_eq!(vdd.sites[0].leaves.len(), 2);
    assert!(matches!(
        vdd.sites[0].leaves[0].kind,
        Some(authored_access_leaf::Kind::Segments(_))
    ));
    assert!(matches!(
        vdd.sites[0].leaves[1].kind,
        Some(authored_access_leaf::Kind::ChildSite(_))
    ));
    assert_eq!(vdd.sites[1].key, "probe");
    assert!(vdd.sites[1].optional_site);
    assert_eq!(authored.landmarks.len(), 1);
    assert!(matches!(
        authored.landmarks[0]
            .line
            .as_option()
            .and_then(|l| l.kind.as_ref()),
        Some(authored_line::Kind::Single(_))
    ));

    // 2. Nonrectangular child site (`left` is L-shaped):
    //    - Copying into `interface(ports = [...])` SUCCEEDS,
    //    - Routing to it via `terminal(..., source = left_site)` SUCCEEDS,
    //    - Routing to it via `contacts(..., only_sites = ["left"])` SUCCEEDS.
    let copy_nonrect = program(
        "comp = cells(\"comparator\", \"XC\")\n\
         arrays = cells(\"arrays\", \"XP | XN\", mirrored = [\"XP\"])\n\
         placed = place_rows([comp, arrays], gaps = [exact_gap(\"comparator\", \"arrays\", 0)])\n\
         xc = placed.instance(\"XC\")\n\
         return interface(\n\
         \x20\x20\x20\x20ports = [\n\
         \x20\x20\x20\x20\x20\x20\x20\x20port(\"vdd\", xc.port(\"vdd\").site(\"left\")),\n\
         \x20\x20\x20\x20\x20\x20\x20\x20port(\"vss\", xc.port(\"vss\").site()),\n\
         \x20\x20\x20\x20],\n\
         )\n",
    );
    run(&checked_dac_inputs(&copy_nonrect, true))
        .expect("copying nonrectangular site into interface must succeed");

    let route_nonrect_term = program(
        "comp = cells(\"comparator\", \"XC\")\n\
         arrays = cells(\"arrays\", \"XP | XN\", mirrored = [\"XP\"])\n\
         placed = place_rows([comp, arrays], gaps = [exact_gap(\"comparator\", \"arrays\", 0)])\n\
         left_site = placed.instance(\"XC\").port(\"vdd\").site(\"left\")\n\
         t = terminal(\"vdd_l\", source = left_site)\n\
         via(\"v_vdd_l\", bottom = \"m3\", top = \"m4\", at = t)\n",
    );
    run(&checked_dac_inputs(&route_nonrect_term, true))
        .expect("routing to nonrectangular site via terminal() must succeed");

    let route_nonrect_contacts = program(
        "comp = cells(\"comparator\", \"XC\")\n\
         arrays = cells(\"arrays\", \"XP | XN\", mirrored = [\"XP\"])\n\
         place_rows([comp, arrays], gaps = [exact_gap(\"comparator\", \"arrays\", 0)])\n\
         cs = contacts(\"comparator\", \"vdd\", only_sites = [\"left\"])\n\
         via(\"v_vdd_c\", bottom = \"m3\", top = \"m4\", at = cs[0])\n",
    );
    run(&checked_dac_inputs(&route_nonrect_contacts, true))
        .expect("routing to nonrectangular site via contacts() must succeed");
}

#[test]
fn place_rows_alignment_tuple_accepts_landmark_of_and_rejects_local_landmark() {
    // 1. Aligning two frames with `(landmark_of("XC", "sig_mid"), landmark_of("XP", "sig_mid"))` succeeds!
    let align_ok = program(
        "comp = cells(\"comparator\", \"XC\")\n\
         arr = cells(\"arrays\", \"XP | XN\", mirrored = [\"XP\"])\n\
         placed = place_rows(\n\
         \x20\x20\x20\x20[frame(\"f_c\", [comp]), frame(\"f_a\", [arr])],\n\
         \x20\x20\x20\x20align = (landmark_of(\"XC\", \"sig_mid\"), landmark_of(\"XP\", \"sig_mid\")),\n\
         )\n\
         xc = placed.instance(\"XC\")\n\
         return interface(\n\
         \x20\x20\x20\x20ports = [\n\
         \x20\x20\x20\x20\x20\x20\x20\x20port(\"vdd\", xc.port(\"vdd\").site(\"right\")),\n\
         \x20\x20\x20\x20\x20\x20\x20\x20port(\"vss\", xc.port(\"vss\").site()),\n\
         \x20\x20\x20\x20],\n\
         )\n",
    );
    let out = run(&checked_dac_inputs(&align_ok, false))
        .unwrap_or_else(|e| panic!("align failed: {e:?}"));
    // Verify XC's and XP's transformed `sig_mid` landmarks now have the exact same y in quarter-nm!
    let mut xc_y = None;
    let mut xp_y = None;
    for r in &out.rows.rows {
        for pi in &r.placed_instances {
            for lm in &pi.landmarks {
                if lm.name == "sig_mid" {
                    if pi.instance == "XC" {
                        xc_y = Some(lm.coordinate_quarter_nm);
                    } else if pi.instance == "XP" {
                        xp_y = Some(lm.coordinate_quarter_nm);
                    }
                }
            }
        }
    }
    assert!(xc_y.is_some() && xc_y == xp_y, "XC={xc_y:?} vs XP={xp_y:?}");

    // 2. Passing local `landmark("mid")` inside `place_rows(..., align = ...)` is rejected!
    let bad_local_lm = program(
        "comp = cells(\"comparator\", \"XC\")\n\
         arr = cells(\"arrays\", \"XP | XN\", mirrored = [\"XP\"])\n\
         place_rows(\n\
         \x20\x20\x20\x20[frame(\"f_c\", [comp]), frame(\"f_a\", [arr])],\n\
         \x20\x20\x20\x20align = (landmark(\"mid\"), landmark_of(\"XP\", \"sig_mid\")),\n\
         )\n",
    );
    let err = err_text(&bad_local_lm, &checked_dac_inputs(&bad_local_lm, false));
    assert!(err.contains("landmark"), "{err}");
}

#[test]
fn designated_conductor_strip_sets_procedural_midline_bound_line() {
    use lowering_rust_proto::ledare::lowering::{bound_line, line_term};

    let with_designated = |text: &str| checked_dac_inputs_with_options(text, true, true);

    for (label, row_stmt, coord_kw) in [
        ("identity", "cells(\"comparator\", \"XC\")", "x"),
        (
            "mirrored",
            "cells(\"comparator\", \"XC\", mirrored = [\"XC\"])",
            "x",
        ),
        (
            "rot90",
            "cells(\"comparator\", \"XC\", turned = {\"XC\": 90})",
            "y",
        ),
    ] {
        let src = program(&format!(
            "comp = {row_stmt}\n\
             arrays = cells(\"arrays\", \"XP | XN\", mirrored = [\"XP\"])\n\
             placed = place_rows([comp, arrays], gaps = [exact_gap(\"comparator\", \"arrays\", 0)])\n\
             xc = placed.instance(\"XC\")\n\
             left_site = xc.port(\"vdd\").site(\"left\")\n\
             statement(line_at(midline(left_site), {coord_kw} = 0))\n\
             return interface(\n\
             \x20\x20\x20\x20ports = [\n\
             \x20\x20\x20\x20\x20\x20\x20\x20port(\"vdd\", left_site),\n\
             \x20\x20\x20\x20\x20\x20\x20\x20port(\"vss\", xc.port(\"vss\").site()),\n\
             \x20\x20\x20\x20],\n\
             )\n"
        ));
        let out = run(&with_designated(&src)).unwrap_or_else(|e| panic!("{label} failed: {e:?}"));
        let row = out
            .rows
            .rows
            .iter()
            .find(|r| r.name == "comparator")
            .expect("comparator row");
        let contact = row
            .contacts
            .iter()
            .find(|c| c.device == "XC" && c.terminal == "vdd" && c.site_key == "left")
            .expect("XC.vdd left contact");
        let des_rect = contact
            .site_designated_rect
            .as_option()
            .expect("site_designated_rect set");
        let bbox_rect = contact
            .shape
            .as_option()
            .and_then(|s| s.rect.as_option())
            .expect("bbox rect");
        let expected_q = if coord_kw == "x" {
            2 * (des_rect.x0 + des_rect.x1)
        } else {
            2 * (des_rect.y0 + des_rect.y1) - 4 * row.offset
        };
        let bbox_q = if coord_kw == "x" {
            2 * (bbox_rect.x0 + bbox_rect.x1)
        } else {
            2 * (bbox_rect.y0 + bbox_rect.y1) - 4 * row.offset
        };
        assert_ne!(
            expected_q, bbox_q,
            "{label}: strip midline must differ from L-shape bbox centre"
        );
        assert_eq!(out.expanded.bound_lines.len(), 1);
        let Some(bound_line::Source::Single(term)) = &out.expanded.bound_lines[0].source else {
            panic!("{label}: expected Single bound_line");
        };
        let Some(line_term::Kind::Placed(pl)) = &term.kind else {
            panic!("{label}: expected PlacedLine term");
        };
        assert_eq!(
            pl.local_quarter_nm, expected_q,
            "{label}: BoundLine must use designated strip midline, not bbox"
        );
    }

    // Without DesignatedConductor, the same non-rectangular L-shaped site is rejected by midline().
    let undesignated_src = program(
        "comp = cells(\"comparator\", \"XC\")\n\
         arrays = cells(\"arrays\", \"XP | XN\", mirrored = [\"XP\"])\n\
         placed = place_rows([comp, arrays], gaps = [exact_gap(\"comparator\", \"arrays\", 0)])\n\
         xc = placed.instance(\"XC\")\n\
         statement(line_at(midline(xc.port(\"vdd\").site(\"left\")), x = 0))\n",
    );
    let err = err_text(
        &undesignated_src,
        &checked_dac_inputs(&undesignated_src, true),
    );
    assert!(err.contains("undirected or bent"), "{err}");
}

#[test]
fn only_and_without_reject_unkeyed_site_ref_and_accept_bare_pin_and_keyed_site() {
    // 1. Unkeyed `site("XC.vdd")` inside `only` or `without` on `contacts(...)`
    //    or `contact_set(...)` must be rejected with a clear diagnostic explaining
    //    to use the bare pin string `"XC.vdd"` or keyed `site("XC.vdd", "key")`.
    for (label, call_expr) in [
        (
            "contacts only",
            "contacts(\"comparator\", \"vdd\", only = [site(\"XC.vdd\")])",
        ),
        (
            "contacts without",
            "contacts(\"comparator\", \"vdd\", without = [site(\"XC.vdd\")])",
        ),
        (
            "contact_set only",
            "contact_set(\"comparator\", \"vdd\", only = [site(\"XC.vdd\")])",
        ),
        (
            "contact_set without",
            "contact_set(\"comparator\", \"vdd\", without = [site(\"XC.vdd\")])",
        ),
    ] {
        let src = program(&format!(
            "comp = cells(\"comparator\", \"XC\")\n\
             arrays = cells(\"arrays\", \"XP | XN\", mirrored = [\"XP\"])\n\
             place_rows([comp, arrays], gaps = [exact_gap(\"comparator\", \"arrays\", 0)])\n\
             {call_expr}\n"
        ));
        let err = err_text(&src, &checked_dac_inputs(&src, false));
        assert!(
            err.contains("without a site key")
                && err.contains("\"XC.vdd\"")
                && err.contains("site(\"XC.vdd\", \"key\")"),
            "{label}: unexpected diagnostic: {err}"
        );
    }

    // 2. Bare pin string `"XC.vdd"` selects default non-optional sites (`left`, `right`),
    //    and keyed `site("XC.vdd", "left")` selects only `left`.
    let valid_src = program(
        "comp = cells(\"comparator\", \"XC\")\n\
         arrays = cells(\"arrays\", \"XP | XN\", mirrored = [\"XP\"])\n\
         place_rows([comp, arrays], gaps = [exact_gap(\"comparator\", \"arrays\", 0)])\n\
         defaults = contacts(\"comparator\", \"vdd\", only = [\"XC.vdd\"])\n\
         if len(defaults) != 2:\n\
         \x20\x20\x20\x20fail(\"expected 2 default sites, got \" + str(len(defaults)))\n\
         v0 = land(\"v0\", defaults[0], top = \"m4\")\n\
         v1 = land(\"v1\", defaults[1], top = \"m4\")\n\
         s = segment(\"s\", v0, v1, layer = \"m4\", direction = \"right\")\n\
         return interface(ports = [port(\"vdd\", s)])\n",
    );
    run(&checked_dac_inputs(&valid_src, false))
        .unwrap_or_else(|e| panic!("valid bare pin filter must succeed: {e:?}"));

    let valid_keyed_src = program(
        "comp = cells(\"comparator\", \"XC\")\n\
         arrays = cells(\"arrays\", \"XP | XN\", mirrored = [\"XP\"])\n\
         place_rows([comp, arrays], gaps = [exact_gap(\"comparator\", \"arrays\", 0)])\n\
         left_only = contacts(\"comparator\", \"vdd\", only = [site(\"XC.vdd\", \"left\")])\n\
         if len(left_only) != 1:\n\
         \x20\x20\x20\x20fail(\"expected 1 keyed site, got \" + str(len(left_only)))\n\
         return interface(ports = [port(\"vdd\", left_only[0])])\n",
    );
    run(&checked_dac_inputs(&valid_keyed_src, false))
        .unwrap_or_else(|e| panic!("valid keyed site filter must succeed: {e:?}"));
}

#[test]
fn rail_export_avoids_colliding_segment_name() {
    // Naming an unrelated M3 segment `vdd.rail.pin` must not hijack `port("vdd", vdd_rail)`:
    // the physical export must allocate a fresh M1 rail-pin terminal node on `vdd.rail`.
    let src = "def layout():\n\
        \x20\x20\x20\x20vdd_rail = rail(\"vdd\", \"vdd\")\n\
        \x20\x20\x20\x20pmos_row = row(\"pmos\", \"M3\", sd = \"up\")\n\
        \x20\x20\x20\x20place_rows([vdd_rail, pmos_row])\n\
        \x20\x20\x20\x20b_top = boundary(\"b_top\", layer = \"m3\", side = \"top\")\n\
        \x20\x20\x20\x20b_bot = boundary(\"b_bot\", layer = \"m3\", side = \"bottom\")\n\
        \x20\x20\x20\x20segment(\"vdd.rail.pin\", b_bot, b_top, layer = \"m3\", direction = \"up\")\n\
        \x20\x20\x20\x20return interface(\n\
        \x20\x20\x20\x20\x20\x20\x20\x20ports = [\n\
        \x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20\x20port(\"vdd\", vdd_rail),\n\
        \x20\x20\x20\x20\x20\x20\x20\x20],\n\
        \x20\x20\x20\x20)\n";
    let expanded = run(&crate::testing::inputs(src))
        .unwrap_or_else(|e| panic!("rail export with colliding segment name must succeed: {e:?}"));
    let graph = expanded.expanded.graph.as_option().expect("graph");
    let vdd_exp = graph
        .exports
        .iter()
        .find(|e| e.net == "vdd")
        .expect("vdd export");
    assert_ne!(
        vdd_exp.segment, "vdd.rail.pin",
        "rail export must not reuse the unrelated M3 segment named `vdd.rail.pin`"
    );
    let pin_node = graph.nodes.iter().find_map(|n| match &n.kind {
        Some(graph_rust_proto::ledare::routing::node::Kind::Pin(p))
            if p.name == vdd_exp.segment =>
        {
            Some(p)
        }
        _ => None,
    });
    let pin_node = pin_node.expect("exported rail pin must be a Pin node in graph.nodes");
    assert_eq!(pin_node.source, "vdd.rail");
}

#[test]
fn rail_export_includes_continuation_segments_in_export_parts() {
    let src = "def layout():\n\
        \x20\x20\x20\x20vdd_rail = rail(\"vdd\", \"vdd\")\n\
        \x20\x20\x20\x20pmos_row = row(\"pmos\", \"M3\", sd = \"up\")\n\
        \x20\x20\x20\x20place_rows([vdd_rail, pmos_row])\n\
        \x20\x20\x20\x20vdd_via = via(\"vdd_via\", bottom = \"m1\", top = \"m3\")\n\
        \x20\x20\x20\x20segment(\"vdd_ext_l\", terminal(\"vdd_el\", source = \"vdd.rail\"), vdd_via, layer = \"m1\", direction = \"left\", continues = True)\n\
        \x20\x20\x20\x20segment(\"vdd_to_l\", vdd_via, boundary(\"vdd_bl\", layer = \"m1\", side = \"left\"), layer = \"m1\", direction = \"left\", continues = True)\n\
        \x20\x20\x20\x20segment(\"vdd_to_r\", terminal(\"vdd_er\", source = \"vdd.rail\"), boundary(\"vdd_br\", layer = \"m1\", side = \"right\"), layer = \"m1\", direction = \"right\", continues = True)\n\
        \x20\x20\x20\x20return interface(ports = [port(\"vdd\", vdd_rail)])\n";
    let out = run(&crate::testing::inputs(src))
        .unwrap_or_else(|e| panic!("rail export with extensions must succeed: {e:?}"));
    let graph = out.expanded.graph.as_option().expect("graph");
    let vdd_exports: Vec<_> = graph.exports.iter().filter(|e| e.net == "vdd").collect();
    assert_eq!(vdd_exports.len(), 1, "must emit one combined rail export");
    let mut members = vec![vdd_exports[0].segment.as_str()];
    members.extend(vdd_exports[0].parts.iter().map(String::as_str));
    for expected in ["vdd_ext_l", "vdd_to_l", "vdd_to_r"] {
        assert!(
            members.contains(&expected),
            "combined rail export must include continuation `{expected}`: {members:?}"
        );
    }
    assert!(
        members.iter().any(|m| {
            graph.nodes.iter().any(|n| {
                matches!(
                    &n.kind,
                    Some(graph_rust_proto::ledare::routing::node::Kind::Pin(p))
                        if p.name == *m && p.source == "vdd.rail"
                )
            })
        }),
        "combined rail export must include a Pin node for vdd.rail: {members:?}"
    );
}

#[test]
fn duplicate_and_overlapping_union_operands_are_rejected() {
    let make_src = |extra_decl: &str, iface_body: &str| {
        format!(
            "def layout():\n\
             \x20\x20\x20\x20vdd_rail = rail(\"vdd\", \"vdd\")\n\
             \x20\x20\x20\x20pmos_row = row(\"pmos\", \"M3\", sd = \"up\")\n\
             \x20\x20\x20\x20place_rows([vdd_rail, pmos_row])\n\
             \x20\x20\x20\x20j_bot = boundary(\"j_bot\", layer = \"m3\", side = \"bottom\")\n\
             \x20\x20\x20\x20j_mid = junction(\"j_mid\", layer = \"m3\")\n\
             \x20\x20\x20\x20j_top = boundary(\"j_top\", layer = \"m3\", side = \"top\")\n\
             \x20\x20\x20\x20y_mid = segment(\"y_mid\", j_bot, j_mid, layer = \"m3\", direction = \"up\")\n\
             \x20\x20\x20\x20y_top = segment(\"y_top\", j_mid, j_top, layer = \"m3\", direction = \"up\")\n\
             \x20\x20\x20\x20vdd_ext = segment(\"vdd_ext\", terminal(\"vdd_el\", source = \"vdd.rail\"), boundary(\"vdd_bl\", layer = \"m1\", side = \"left\"), layer = \"m1\", direction = \"left\", continues = True)\n\
             {extra_decl}\
             \x20\x20\x20\x20return interface({iface_body})\n"
        )
    };

    // Disjoint segments in union succeed with 2 exports.
    let ok = make_src("", "ports = [port(\"vdd\", union(y_mid, y_top))]");
    let out = run(&crate::testing::inputs(&ok))
        .unwrap_or_else(|e| panic!("disjoint union must succeed: {e:?}"));
    let graph = out.expanded.graph.as_option().expect("graph");
    assert_eq!(graph.exports.len(), 2);

    // Repeated segment, run+member, member+run, rail+extension, rail+terminal, and overlapping sites fail.
    for (label, extra_decl, iface_body) in [
        (
            "repeated segment",
            "",
            "ports = [port(\"vdd\", union(y_mid, y_top, y_mid))]",
        ),
        (
            "run then member",
            "",
            "ports = [port(\"vdd\", union(run(y_top), y_mid))]",
        ),
        (
            "member then run",
            "",
            "ports = [port(\"vdd\", union(y_mid, run(y_top)))]",
        ),
        (
            "rail then extension",
            "",
            "ports = [port(\"vdd\", union(vdd_rail, vdd_ext))]",
        ),
        (
            "extension then rail",
            "",
            "ports = [port(\"vdd\", union(vdd_ext, vdd_rail))]",
        ),
        (
            "rail then terminal",
            "    vdd_t = terminal(\"vdd_t\", source = \"vdd.rail\")\n",
            "ports = [port(\"vdd\", union(vdd_rail, vdd_t))]",
        ),
        (
            "overlapping named sites",
            "",
            "ports = [port(\"vdd\", sites = {\"a\": y_mid, \"b\": run(y_top)})], requires_from_parent = [connect(\"vdd\", all_sites = True)]",
        ),
    ] {
        let src = make_src(extra_decl, iface_body);
        let err = err_text(&src, &crate::testing::inputs(&src));
        assert!(
            err.contains("overlaps earlier") || err.contains("more than once"),
            "{label}: expected duplicate-source error, got:\n{err}"
        );
    }

    // Repeated child site in union is also rejected.
    let dup_site = program(
        "comp = cells(\"comparator\", \"XC\")\n\
         arrays = cells(\"arrays\", \"XP | XN\", mirrored = [\"XP\"])\n\
         placed = place_rows([comp, arrays], gaps = [exact_gap(\"comparator\", \"arrays\", 0)])\n\
         xc = placed.instance(\"XC\")\n\
         return interface(ports = [port(\"vdd\", union(xc.port(\"vdd\").site(\"left\"), xc.port(\"vdd\").site(\"left\")))])\n",
    );
    let err = err_text(&dup_site, &checked_dac_inputs(&dup_site, false));
    assert!(
        err.contains("more than once"),
        "duplicate child site must fail:\n{err}"
    );

    // Chained `continues` segment with implicit width followed by a segment with
    // explicit `min_width` matching the rail height belong to the same lowered
    // straight run, so exporting both `run(near)` and `run(far)` must fail.
    let rail_height = out
        .rows
        .rows
        .iter()
        .find(|r| r.name == "vdd")
        .and_then(|r| r.rail.as_option())
        .and_then(|rc| rc.shape.as_option())
        .and_then(|s| s.rect.as_option())
        .map(|r| r.y1 - r.y0)
        .expect("vdd rail height");
    for (label, far_continues) in [
        ("both continues, far explicit rail height", true),
        (
            "near continues implicit, far non-continues explicit rail height",
            false,
        ),
    ] {
        let far_flag = if far_continues {
            ", continues = True"
        } else {
            ""
        };
        let src = format!(
            "def layout():\n\
             \x20\x20\x20\x20vdd_rail = rail(\"vdd\", \"vdd\")\n\
             \x20\x20\x20\x20pmos_row = row(\"pmos\", \"M3\", sd = \"up\")\n\
             \x20\x20\x20\x20place_rows([vdd_rail, pmos_row])\n\
             \x20\x20\x20\x20j_l = junction(\"j_l\", layer = \"m1\")\n\
             \x20\x20\x20\x20vdd_ext_l = segment(\"vdd_ext_l\", terminal(\"vdd_el\", source = \"vdd.rail\"), j_l, layer = \"m1\", direction = \"left\", continues = True)\n\
             \x20\x20\x20\x20vdd_to_l = segment(\"vdd_to_l\", j_l, boundary(\"vdd_bl\", layer = \"m1\", side = \"left\"), layer = \"m1\", direction = \"left\", min_width = {rail_height}{far_flag})\n\
             \x20\x20\x20\x20return interface(ports = [port(\"vdd\", union(run(vdd_ext_l), run(vdd_to_l)))])\n"
        );
        let err = err_text(&src, &crate::testing::inputs(&src));
        assert!(
            err.contains("overlaps earlier") || err.contains("more than once"),
            "{label}: expected overlapping-run rejection, got:\n{err}"
        );
    }
}

#[test]
fn place_rows_align_allows_midline_across_exact_gaps_and_rejects_free_gaps() {
    let make_src = |gaps_arg: &str| {
        format!(
            "def layout():\n\
             \x20\x20\x20\x20vdd_rail = rail(\"vdd\", \"vdd\")\n\
             \x20\x20\x20\x20pmos_row = row(\"pmos\", \"M3\", sd = \"up\")\n\
             \x20\x20\x20\x20vss_rail = rail(\"vss\", \"vss\")\n\
             \x20\x20\x20\x20nmos_row = row(\"nmos\", \"M1\", sd = \"down\")\n\
             \x20\x20\x20\x20s = rail(\"s\", \"vss\")\n\
             \x20\x20\x20\x20place_rows([\n\
             \x20\x20\x20\x20\x20\x20\x20\x20frame(\"first\", [vdd_rail, pmos_row, vss_rail]{gaps_arg}),\n\
             \x20\x20\x20\x20\x20\x20\x20\x20frame(\"second\", [nmos_row, s]),\n\
             \x20\x20\x20\x20], align = (midline(vdd_rail, vss_rail), midline(s)))\n"
        )
    };

    // Exact gaps between vdd_rail and vss_rail fix their midpoint and align cleanly.
    let pinned_src = make_src(
        ", gaps = [exact_gap(\"vdd\", \"pmos\", 2000), exact_gap(\"pmos\", \"vss\", 2000)]",
    );
    let out = run(&crate::testing::inputs(&pinned_src))
        .unwrap_or_else(|e| panic!("midline across exact_gaps must succeed: {e:?}"));
    let rail_mid_twice = |name: &str| -> i64 {
        let r = out.rows.rows.iter().find(|r| r.name == name).unwrap();
        let rect = r
            .rail
            .as_option()
            .unwrap()
            .shape
            .as_option()
            .unwrap()
            .rect
            .as_option()
            .unwrap();
        rect.y0 + rect.y1
    };
    assert_eq!(
        rail_mid_twice("vdd") + rail_mid_twice("vss"),
        2 * rail_mid_twice("s"),
        "aligned second-frame rail must sit at exact midpoint of vdd and vss rails"
    );

    // Free gaps (omitted or least_gap) between vdd_rail and vss_rail are refused.
    for (label, gaps_arg) in [
        ("default free gaps", ""),
        (
            "one least_gap",
            ", gaps = [exact_gap(\"vdd\", \"pmos\", 2000), least_gap(\"pmos\", \"vss\", 2000)]",
        ),
    ] {
        let src = make_src(gaps_arg);
        let err = err_text(&src, &crate::testing::inputs(&src));
        assert!(
            err.contains("depends on a free gap"),
            "{label}: expected free-gap refusal, got:\n{err}"
        );
    }
}

#[test]
fn placed_port_site_rejects_empty_key_on_ambiguous_and_single_unnamed_ports() {
    // 1. Checked single-unnamed port (`XC.outn` or similar) rejects `.site("")`.
    let checked_src = program(
        "comp = cells(\"comparator\", \"XC\")\n\
         arrays = cells(\"arrays\", \"XP | XN\", mirrored = [\"XP\"])\n\
         placed = place_rows([comp, arrays], gaps = [exact_gap(\"comparator\", \"arrays\", 0)])\n\
         placed.instance(\"XC\").port(\"vdd\").site(\"\")\n",
    );
    let err = err_text(&checked_src, &checked_dac_inputs(&checked_src, false));
    assert!(
        err.contains("non-empty identifier"),
        "checked port `.site(\"\")` must be rejected:\n{err}"
    );

    // 2. Legacy (unchecked) multi-pin port rejects `.site("")` instead of returning the first pin.
    let legacy_src = program(
        "comp = cells(\"comparator\", \"XC\")\n\
         arrays = cells(\"arrays\", \"XP | XN\", mirrored = [\"XP\"])\n\
         placed = place_rows([comp, arrays], gaps = [exact_gap(\"comparator\", \"arrays\", 0)])\n\
         placed.instance(\"XC\").port(\"vss\").site(\"\")\n",
    );
    let err = err_text(&legacy_src, &dac_inputs(&legacy_src));
    assert!(
        err.contains("non-empty identifier"),
        "legacy port `.site(\"\")` must be rejected:\n{err}"
    );
}

#[test]
fn placed_port_site_without_key_rejects_sole_named_site() {
    let make_inputs = |src: &str| checked_dac_inputs_full(src, false, false, true);
    let omitted = program(
        "comp = cells(\"comparator\", \"XC\")\n\
         arrays = cells(\"arrays\", \"XP | XN\", mirrored = [\"XP\"])\n\
         placed = place_rows([comp, arrays], gaps = [exact_gap(\"comparator\", \"arrays\", 0)])\n\
         placed.instance(\"XC\").port(\"vdd\").site()\n",
    );
    let err = err_text(&omitted, &make_inputs(&omitted));
    assert!(
        err.contains("expects an unnamed site") && err.contains("\"bus\""),
        "omitted key on sole named site must be rejected:\n{err}"
    );
    let explicit = program(
        "comp = cells(\"comparator\", \"XC\")\n\
         arrays = cells(\"arrays\", \"XP | XN\", mirrored = [\"XP\"])\n\
         placed = place_rows([comp, arrays], gaps = [exact_gap(\"comparator\", \"arrays\", 0)])\n\
         s = placed.instance(\"XC\").port(\"vdd\").site(\"bus\")\n\
         if s.site_key != \"bus\": fail(\"expected bus\")\n",
    );
    run(&make_inputs(&explicit))
        .unwrap_or_else(|e| panic!("explicit `.site(\"bus\")` must succeed: {e:?}"));
}

#[test]
fn whole_run_aliases_canonicalize_to_same_bound_line_segment() {
    use lowering_rust_proto::ledare::lowering::{bound_line, line_term};

    // Two consecutive segments (`y_mid` and `y_top`) in one vertical straight
    // run referenced via `midline(run(y_top))` in a guarantee and
    // `midline(run(y_mid))` in a local statement must emit the exact same
    // canonical segment name in `Expanded.bound_lines` so lowering rejects the
    // duplicate position.
    for (desc, guar_expr, stmt_expr) in [
        (
            "run(y_top) vs run(y_mid)",
            "midline(run(y_top))",
            "midline(run(y_mid))",
        ),
        ("y_top vs y_mid", "midline(y_top)", "midline(y_mid)"),
        (
            "run(y_top) vs y_mid",
            "midline(run(y_top))",
            "midline(y_mid)",
        ),
    ] {
        let src = format!(
            "def layout():\n\
             \x20\x20\x20\x20vdd_rail = rail(\"vdd\", \"vdd\")\n\
             \x20\x20\x20\x20pmos_row = row(\"pmos\", \"M3\", sd = \"up\")\n\
             \x20\x20\x20\x20place_rows([vdd_rail, pmos_row])\n\
             \x20\x20\x20\x20v1 = via(\"v1\", bottom = \"m2\", top = \"m3\")\n\
             \x20\x20\x20\x20v2 = via(\"v2\", bottom = \"m2\", top = \"m3\")\n\
             \x20\x20\x20\x20y_mid = segment(\"y_mid\", v1, v2, layer = \"m3\", direction = \"up\")\n\
             \x20\x20\x20\x20y_top = segment(\"y_top\", v2, boundary(\"y_top_b\", layer = \"m3\", side = \"top\"), layer = \"m3\", direction = \"up\")\n\
             \x20\x20\x20\x20statement(line_at({stmt_expr}, x = 0))\n\
             \x20\x20\x20\x20return interface(\n\
             \x20\x20\x20\x20\x20\x20\x20\x20ports = [port(\"vdd\", vdd_rail)],\n\
             \x20\x20\x20\x20\x20\x20\x20\x20landmarks = {{\"y_col\": {guar_expr}}},\n\
             \x20\x20\x20\x20\x20\x20\x20\x20guarantees = [line_at(landmark(\"y_col\"), x = 0)],\n\
             \x20\x20\x20\x20)\n"
        );
        let out = run(&crate::testing::inputs(&src))
            .unwrap_or_else(|e| panic!("{desc}: script evaluation should succeed: {e:?}"));
        assert_eq!(out.expanded.bound_lines.len(), 2, "{desc}");
        let segs: Vec<&str> = out
            .expanded
            .bound_lines
            .iter()
            .map(|bl| match &bl.source {
                Some(bound_line::Source::Single(t)) => match &t.kind {
                    Some(line_term::Kind::Segment(s)) => s.as_str(),
                    other => panic!("{desc}: expected Segment term, got {other:?}"),
                },
                other => panic!("{desc}: expected Single bound line, got {other:?}"),
            })
            .collect();
        assert_eq!(
            segs[0], segs[1],
            "{desc}: whole-run aliases must canonicalize to the same segment name"
        );
        assert_eq!(segs[0], "y_mid", "{desc}");
    }
}

#[test]
fn keyword_identifier_keys_accepted_across_procedural_interface_and_filters() {
    // Keyword identifiers such as `"in"` are valid identifier keys in Stick and
    // must likewise be accepted across Procedural `sites`, `landmarks`,
    // `landmark(...)`, `.site(...)`, `landmark_of(...)`, `site(...)`, and
    // `only_sites`/`without_sites`.
    let src = program(
        "comp = cells(\"comparator\", \"XC\")\n\
         arrays = cells(\"arrays\", \"XP | XN\", mirrored = [\"XP\"])\n\
         placed = place_rows([comp, arrays], gaps = [exact_gap(\"comparator\", \"arrays\", 0)])\n\
         xc = placed.instance(\"XC\")\n\
         in_site = xc.port(\"vdd\").site(\"in\")\n\
         if in_site.site_key != \"in\": fail(\"expected site key `in`\")\n\
         [c1] = contacts(\"comparator\", \"vdd\", only_sites = [\"in\"])\n\
         [c2] = contacts(\"comparator\", \"vdd\", only = [site(\"XC.vdd\", \"in\")])\n\
         if c1 != c2: fail(\"expected identical `in` terminal\")\n\
         v_in = via(\"v_in\", bottom = \"m2\", top = \"m3\", at = c1)\n\
         seg_in = segment(\"seg_in\", v_in, boundary(\"b_in\", layer = \"m3\", side = \"top\"), layer = \"m3\", direction = \"up\")\n\
         contact_set(\"comparator\", \"vdd\", only_sites = [\"in\"])\n\
         contact_set(\"comparator\", \"vdd\", only = [site(\"XC.vdd\", \"in\")])\n\
         return interface(\n\
             ports = [\n\
                 port(\"vdd\", sites = {\"in\": run(seg_in)}),\n\
                 port(\"vss\", xc.port(\"vss\").site()),\n\
             ],\n\
             landmarks = {\"in\": landmark_of(\"XC\", \"in\")},\n\
             guarantees = [line_at(landmark(\"in\"), y = 0)],\n\
         )\n",
    );
    let inp = checked_dac_inputs_with_key(&src, false, false, Some("in"), "in");
    let out = run(&inp).unwrap_or_else(|e| {
        panic!("keyword identifier key \"in\" must be accepted in procedural layouts: {e:?}")
    });
    let iface = out
        .expanded
        .authored_interface
        .as_option()
        .expect("authored_interface");
    assert_eq!(iface.ports[0].sites[0].key, "in");
    assert_eq!(iface.landmarks[0].name, "in");
    assert_eq!(iface.line_positions[0].guaranteed_landmark, "in");
}

#[test]
fn procedural_correspondence_and_image_reject_unequal_checked_site_dimensions() {
    // `XP` and `XN` are identical mirrored DAC halves, while `XC` (comparator)
    // has distinct checked site geometry on the same layer: pairing `XC.vss`
    // with `XP.vss` under `half_turn` must be rejected by BOTH `correspondence`
    // and `image`, while pairing `XP.vss` with `XN.vss` succeeds.
    let bad_corr = program(
        "comp = cells(\"comparator\", \"XC\")\n\
         arrays = cells(\"arrays\", \"XP | XN\", mirrored = [\"XP\"])\n\
         placed = place_rows([comp, arrays], gaps = [exact_gap(\"comparator\", \"arrays\", 0)])\n\
         a = terminal(\"ta\", source = placed.instance(\"XC\").port(\"vss\").site())\n\
         b = terminal(\"tb\", source = placed.instance(\"XP\").port(\"vss\").site())\n\
         correspondence(\"rot\", [(a, b)], kind = \"half_turn\", about = (a, b))\n",
    );
    let err = err_text(&bad_corr, &checked_dac_inputs(&bad_corr, false));
    assert!(
        err.contains("aren't each other's images"),
        "correspondence(half_turn) must reject unequal checked site dimensions:\n{err}"
    );

    let ok_corr = program(
        "comp = cells(\"comparator\", \"XC\")\n\
         arrays = cells(\"arrays\", \"XP | XN\", mirrored = [\"XP\"])\n\
         placed = place_rows([comp, arrays], gaps = [exact_gap(\"comparator\", \"arrays\", 0)])\n\
         a = terminal(\"ta\", source = placed.instance(\"XP\").port(\"vss\").site())\n\
         b = terminal(\"tb\", source = placed.instance(\"XN\").port(\"vss\").site())\n\
         va = via(\"va\", bottom = \"m1\", top = \"m2\", at = a)\n\
         vb = via(\"vb\", bottom = \"m1\", top = \"m2\", at = b)\n\
         correspondence(\"rot\", [(a, b), (va, vb)], kind = \"half_turn\", about = (a, b))\n",
    );
    run(&checked_dac_inputs(&ok_corr, false)).unwrap_or_else(|e| {
        panic!("equal checked site dimensions must pass correspondence: {e:?}")
    });

    let bad_img = program(
        "comp = cells(\"comparator\", \"XC\")\n\
         arrays = cells(\"arrays\", \"XP | XN\", mirrored = [\"XP\"])\n\
         placed = place_rows([comp, arrays], gaps = [exact_gap(\"comparator\", \"arrays\", 0)])\n\
         a = terminal(\"ta\", source = placed.instance(\"XC\").port(\"vss\").site())\n\
         b = terminal(\"tb\", source = placed.instance(\"XP\").port(\"vss\").site())\n\
         va = via(\"va\", bottom = \"m1\", top = \"m2\", at = a)\n\
         image(\"rot\", [a, va], kind = \"half_turn\", attach = {a: b}, about = (a, b))\n",
    );
    let err = err_text(&bad_img, &checked_dac_inputs(&bad_img, false));
    assert!(
        err.contains("aren't each other's images"),
        "image(half_turn) must reject unequal checked site dimensions:\n{err}"
    );

    let ok_img = program(
        "comp = cells(\"comparator\", \"XC\")\n\
         arrays = cells(\"arrays\", \"XP | XN\", mirrored = [\"XP\"])\n\
         placed = place_rows([comp, arrays], gaps = [exact_gap(\"comparator\", \"arrays\", 0)])\n\
         a = terminal(\"ta\", source = placed.instance(\"XP\").port(\"vss\").site())\n\
         b = terminal(\"tb\", source = placed.instance(\"XN\").port(\"vss\").site())\n\
         va = via(\"va\", bottom = \"m1\", top = \"m2\", at = a)\n\
         image(\"rot\", [a, va], kind = \"half_turn\", attach = {a: b}, about = (a, b))\n",
    );
    run(&checked_dac_inputs(&ok_img, false))
        .unwrap_or_else(|e| panic!("equal checked site dimensions must pass image: {e:?}"));
}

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

#[test]
fn procedural_continuable_and_terminal_continues_semantics_and_diagnostics() {
    let dac_rows = "comp = cells(\"comparator\", \"XC\")\n\
        arrays = cells(\"arrays\", \"XP | XN\", mirrored = [\"XP\"])\n\
        rvss = rail(\"vss\", \"vss\")\n\
        placed = place_rows([comp, arrays, rvss], gaps = [exact_gap(\"comparator\", \"arrays\", 0)])\n\
        xc = placed.instance(\"XC\")\n";

    // `statement(continuable(...))` is refused cleanly.
    let bad_stmt = program(&format!(
        "{dac_rows}\
         statement(continuable(\"vdd\"))\n"
    ));
    let err = err_text(&bad_stmt, &checked_dac_inputs(&bad_stmt, false));
    assert!(
        err.contains("`statement` accepts only `line_at(...)`"),
        "{err}"
    );

    // `continuable(..., along = union(...))` is refused cleanly.
    let bad_union = program(&format!(
        "{dac_rows}\
         b1 = boundary(\"b1\", layer = \"m2\", side = \"left\")\n\
         b2 = boundary(\"b2\", layer = \"m2\", side = \"right\")\n\
         s1 = segment(\"s1\", b1, b2, layer = \"m2\", direction = \"right\")\n\
         b3 = boundary(\"b3\", layer = \"m2\", side = \"left\")\n\
         b4 = boundary(\"b4\", layer = \"m2\", side = \"right\")\n\
         s2 = segment(\"s2\", b3, b4, layer = \"m2\", direction = \"right\")\n\
         return interface(\n\
             ports = [port(\"vdd\", union(s1, s2)), port(\"vss\", rvss)],\n\
             guarantees = [continuable(\"vdd\", along = union(s1, s2))],\n\
         )\n"
    ));
    let err = err_text(&bad_union, &checked_dac_inputs(&bad_union, false));
    assert!(err.contains("cannot be a `union(...)`"), "{err}");

    // Checked DAC inputs with L-shaped continuable `vdd` site `"left"` on `XC` plus
    // tap rail `rvss` extended via `terminal(..., source = "vss.rail", continues = True)`:
    // - `terminal(..., source = s_left, continues = True)` succeeds on the L site
    // - `terminal(..., source = "vss.rail", continues = True)` collects `extra_segments` on `rvss`
    // - `terminal(..., source = s_left, continues = False)` still refuses the non-rectangular L site
    let cont_l_src = program(&format!(
        "{dac_rows}\
         s_left = xc.port(\"vdd\").site(\"left\")\n\
         t_top = terminal(\"vdd_top\", source = s_left, continues = True)\n\
         north = boundary(\"north\", layer = \"m1\", side = \"top\")\n\
         ext = segment(\"ext\", t_top, north, layer = \"m1\", direction = \"up\")\n\
         t_vss = terminal(\"vss_r\", source = \"vss.rail\", continues = True)\n\
         east = boundary(\"east\", layer = \"m1\", side = \"right\")\n\
         vss_ext = segment(\"vss_ext\", t_vss, east, layer = \"m1\", direction = \"right\")\n\
         return interface(\n\
             ports = [\n\
                 port(\"vdd\", union(s_left, ext)),\n\
                 port(\"vss\", rvss),\n\
             ],\n\
             guarantees = [\n\
                 continuable(\"vdd\", along = s_left, to = \"top\"),\n\
                 continuable(\"vss\", to = \"right\"),\n\
             ],\n\
         )\n"
    ));
    let out = run(&checked_dac_inputs_with_options(&cont_l_src, true, true)).unwrap_or_else(|e| {
        panic!("terminal(..., continues = True) on L site & tap rail must succeed: {e:?}")
    });
    let graph = out.expanded.graph.as_option().expect("graph");
    assert!(
        graph.nodes.iter().any(|n| matches!(
            &n.kind,
            Some(graph_rust_proto::ledare::routing::node::Kind::Pin(p))
                if p.name == "vdd_top" && p.continues
        )),
        "expected Pin `vdd_top` with continues = true"
    );
    assert!(
        graph.nodes.iter().any(|n| matches!(
            &n.kind,
            Some(graph_rust_proto::ledare::routing::node::Kind::Pin(p))
                if p.name == "vss_r" && p.continues
        )),
        "expected Pin `vss_r` with continues = true"
    );
    let authored = out
        .expanded
        .authored_interface
        .as_option()
        .expect("authored");
    let vss_port = authored
        .ports
        .iter()
        .find(|p| p.name == "vss")
        .expect("vss");
    match &vss_port.sites[0].leaves[0].kind {
        Some(authored_access_leaf::Kind::Rail(r)) => {
            assert!(
                r.extra_segments.iter().any(|s| s == "vss_ext"),
                "expected tap rail `rvss` to collect continued extension `vss_ext`: {:?}",
                r.extra_segments
            );
        }
        other => panic!("expected Rail leaf for vss, got {other:?}"),
    }
    assert_eq!(authored.continuables.len(), 2);
    assert_eq!(authored.continuables[0].port, "vdd");
    assert_eq!(authored.continuables[0].to_edge, "top");
    assert_eq!(authored.continuables[1].port, "vss");
    assert_eq!(authored.continuables[1].to_edge, "right");

    // Ordinary landing (`continues = False`) on the non-rectangular L site now succeeds
    // and emits a Pin with `continues = false`.
    let ord_l_src = cont_l_src.replace(
        "source = s_left, continues = True",
        "source = s_left, continues = False",
    );
    let ord_out =
        run(&checked_dac_inputs_with_options(&ord_l_src, true, true)).unwrap_or_else(|e| {
            panic!("ordinary landing on nonrectangular L site must succeed: {e:?}")
        });
    let ord_graph = ord_out.expanded.graph.as_option().expect("graph");
    assert!(
        ord_graph.nodes.iter().any(|n| matches!(
            &n.kind,
            Some(graph_rust_proto::ledare::routing::node::Kind::Pin(p))
                if p.name == "vdd_top" && !p.continues
        )),
        "expected Pin `vdd_top` with continues = false"
    );

    // `continues = True` on a site WITHOUT a continuable offer (`XC.vss`) must fail!
    let no_offer_src = program(&format!(
        "{dac_rows}\
         s_vss = xc.port(\"vss\").site()\n\
         terminal(\"xc_vss_r\", source = s_vss, continues = True)\n"
    ));
    let err = err_text(
        &no_offer_src,
        &checked_dac_inputs_with_options(&no_offer_src, true, true),
    );
    assert!(
        err.contains("does not offer a `continuable` strip"),
        "{err}"
    );

    // Duplicate active `continuable` on the same site must fail!
    let dup_cont_src = cont_l_src.replace(
        "continuable(\"vdd\", along = s_left, to = \"top\"),",
        "continuable(\"vdd\", along = s_left, to = \"top\"), continuable(\"vdd\", along = ext, to = \"bottom\"),",
    );
    let err = err_text(
        &dup_cont_src,
        &checked_dac_inputs_with_options(&dup_cont_src, true, true),
    );
    assert!(err.contains("duplicate active `continuable`"), "{err}");
}

#[test]
fn tap_rail_via_aliased_continuation_tail_tracks_extra_segments_and_contributes() {
    let src = program(
        "comp = cells(\"comparator\", \"XC\")\n\
         arrays = cells(\"arrays\", \"XP | XN\", mirrored = [\"XP\"])\n\
         rvss = rail(\"vss\", \"vss\")\n\
         placed = place_rows([comp, arrays, rvss], gaps = [exact_gap(\"comparator\", \"arrays\", 0)])\n\
         xc = placed.instance(\"XC\")\n\
         t_vss = terminal(\"vss_l\", source = \"vss.rail\", continues = True)\n\
         j = junction(\"vss_j\", layer = \"m1\")\n\
         lift = via(\"vss_lift\", bottom = \"m1\", top = \"m2\", at = j)\n\
         head = segment(\"vss_head\", t_vss, j, layer = \"m1\", direction = \"left\")\n\
         tail = segment(\"vss_tail\", lift, boundary(\"west\", layer = \"m1\", side = \"left\"), layer = \"m1\", direction = \"left\")\n\
         return interface(\n\
             ports = [\n\
                 port(\"vdd\", xc.port(\"vdd\").site(\"right\")),\n\
                 port(\"vss\", rvss),\n\
             ],\n\
             guarantees = [\n\
                 continuable(\"vss\", to = \"left\", along = tail),\n\
             ],\n\
         )\n",
    );
    let out = run(&checked_dac_inputs_with_options(&src, false, false))
        .unwrap_or_else(|e| panic!("via-aliased tap-rail continuation tail must succeed: {e:?}"));
    let authored = out
        .expanded
        .authored_interface
        .as_option()
        .expect("authored");
    let vss_port = authored
        .ports
        .iter()
        .find(|p| p.name == "vss")
        .expect("vss");
    match &vss_port.sites[0].leaves[0].kind {
        Some(authored_access_leaf::Kind::Rail(r)) => {
            assert_eq!(
                r.extra_segments,
                vec!["vss_head".to_string(), "vss_tail".to_string()],
                "rail extra_segments must include both head and via-aliased tail"
            );
        }
        other => panic!("expected Rail leaf, got {other:?}"),
    }
    let graph = out.expanded.graph.as_option().expect("graph");
    let vss_exp = graph
        .exports
        .iter()
        .find(|e| e.net == "vss")
        .expect("vss export");
    let mut members = vec![vss_exp.segment.as_str()];
    members.extend(vss_exp.parts.iter().map(String::as_str));
    assert!(
        members.contains(&"vss_head") && members.contains(&"vss_tail"),
        "vss rail export members must include both vss_head and vss_tail: {members:?}"
    );
}

#[test]
fn procedural_run_separates_uncontinued_segment_from_continued_bridge_at_ordinary_terminal() {
    let make_src = |extra_width: &str| {
        program(&format!(
            "comp = cells(\"comparator\", \"XC\")\n\
             arrays = cells(\"arrays\", \"XP | XN\", mirrored = [\"XP\"])\n\
             placed = place_rows([comp, arrays], gaps = [exact_gap(\"comparator\", \"arrays\", 0)])\n\
             xc = placed.instance(\"XC\")\n\
             s_left = xc.port(\"vdd\").site(\"left\")\n\
             s_right = xc.port(\"vdd\").site(\"right\")\n\
             t_cont = terminal(\"t_cont\", source = s_left, continues = True)\n\
             t_ord = terminal(\"t_ord\", source = s_right)\n\
             bridge = segment(\"vdd_bridge\", t_cont, t_ord, layer = \"m1\", direction = \"up\")\n\
             tail = segment(\"vdd_up\", t_ord, boundary(\"north\", layer = \"m1\", side = \"top\"), layer = \"m1\", direction = \"up\"{extra_width})\n\
             return interface(\n\
                 ports = [\n\
                     port(\"vdd\", union(s_left, s_right, tail, run(bridge))),\n\
                     port(\"vss\", xc.port(\"vss\").site()),\n\
                 ],\n\
             )\n"
        ))
    };

    // Without redundant `min_width` on `bridge`, continuation width propagation
    // separates `bridge` (strip width 60 nm) from uncontinued `tail` (width 0),
    // so `union(..., tail, run(bridge))` does NOT falsely report a duplicate.
    let ok_src = make_src("");
    let out = run(&checked_dac_inputs_with_options(&ok_src, true, true)).unwrap_or_else(|e| {
        panic!(
            "uncontinued segment and continued run meeting at ordinary terminal must succeed: {e:?}"
        )
    });
    let graph = out.expanded.graph.as_option().expect("graph");
    assert!(
        graph
            .exports
            .iter()
            .any(|e| e.net == "vdd" && e.segment == "vdd_up" && !e.run)
            && graph
                .exports
                .iter()
                .any(|e| e.net == "vdd" && e.segment == "vdd_bridge" && e.run),
        "expected distinct exports for vdd_up and run(vdd_bridge): {:?}",
        graph.exports
    );

    // When `tail` explicitly matches the continued strip's 60 nm width, both
    // segments genuinely belong to one straight run, so duplicate detection
    // still rejects `union(..., tail, run(bridge))`.
    let dup_src = make_src(", min_width = 60");
    let err = err_text(
        &dup_src,
        &checked_dac_inputs_with_options(&dup_src, true, true),
    );
    assert!(
        err.contains("overlaps earlier") || err.contains("more than once"),
        "same-width segments in one run must still reject overlap:\n{err}"
    );
}

#[test]
fn procedural_reaches_reaches_group_abut_segment_alias_and_line_at_parity() {
    use lowering_rust_proto::ledare::lowering::{bound_line, line_term};

    let dac_rows = "comp = cells(\"comparator\", \"XC\")\n\
        arrays = cells(\"arrays\", \"XP | XN\", mirrored = [\"XP\"])\n\
        rvss = rail(\"vss\", \"vss\")\n\
        placed = place_rows([comp, arrays, rvss], gaps = [exact_gap(\"comparator\", \"arrays\", 0)])\n\
        xc = placed.instance(\"XC\")\n";

    // 1. `statement(abut(...))`, `statement(reaches(...))`, `statement(reaches_group(...))`,
    //    and standalone `abut(...)` with returned `interface(...)` are all refused.
    for bad_call in [
        "statement(abut(\"top\"))",
        "statement(reaches(\"vdd\", to = \"top\"))",
        "statement(reaches_group(\"sig\", to = \"top\"))",
    ] {
        let src = program(&format!("{dac_rows}{bad_call}\n"));
        let err = err_text(&src, &checked_dac_inputs(&src, false));
        assert!(
            err.contains("`statement` accepts only `line_at(...)`"),
            "{bad_call}: {err}"
        );
    }

    let standalone_abut = program(&format!(
        "{dac_rows}\
         abut(\"top\")\n\
         return interface(\n\
             ports = [port(\"vdd\", xc.port(\"vdd\").site(\"left\")), port(\"vss\", rvss)],\n\
         )\n"
    ));
    let err = err_text(
        &standalone_abut,
        &checked_dac_inputs(&standalone_abut, false),
    );
    assert!(
        err.contains("unused `abut`") && err.contains("guarantees"),
        "{err}"
    );

    // 2. Valid `reaches` (str, list, tuple `to`), `reaches_group` on grouped
    //    ports in declaration order, `line_at` `None`/`0`, and moving
    //    `line_at(landmark(...), ...)` between `statement(...)` and `guarantees`.
    let make_grouped_inputs = |src: &str| {
        let mut pkg = crate::testing::dac();
        for m in &mut pkg.modules {
            if m.name == pkg.top {
                for p in &mut m.ports {
                    if p.name == "vdd" || p.name == "vss" {
                        p.group = "supplies".into();
                    }
                }
            }
        }
        let base = crate::testing::dac_inputs_of(src, pkg);
        checked_dac_inputs_on(base, true, true)
    };

    let valid_src = program(&format!(
        "{dac_rows}\
         s_left = xc.port(\"vdd\").site(\"left\")\n\
         b1 = boundary(\"b1\", layer = \"m2\", side = \"left\")\n\
         j1 = junction(\"j1\", layer = \"m2\")\n\
         b2 = boundary(\"b2\", layer = \"m2\", side = \"right\")\n\
         seg_b = segment(\"seg_b\", b1, j1, layer = \"m2\", direction = \"right\")\n\
         seg_a = segment(\"seg_a\", j1, b2, layer = \"m2\", direction = \"right\")\n\
         return interface(\n\
             ports = [\n\
                 port(\"vdd\", union(seg_b, seg_a)),\n\
                 port(\"vss\", rvss),\n\
             ],\n\
             landmarks = {{\n\
                 \"l_arm\": midline(s_left),\n\
                 \"vdd_y\": midline(seg_b),\n\
             }},\n\
             guarantees = [\n\
                 abut(\"left\", \"right\"),\n\
                 reaches_group(\"supplies\", to = (\"left\", \"right\")),\n\
                 line_at(landmark(\"l_arm\"), x = None),\n\
                 line_at(landmark(\"vdd_y\"), y = 0),\n\
             ],\n\
         )\n"
    ));
    let out = run(&make_grouped_inputs(&valid_src))
        .unwrap_or_else(|e| panic!("valid procedural reaches/reaches_group must succeed: {e:?}"));
    let authored = out
        .expanded
        .authored_interface
        .as_option()
        .expect("authored");
    assert_eq!(authored.reaches.len(), 2);
    assert_eq!(authored.reaches[0].port, "vdd");
    assert_eq!(authored.reaches[0].to_edges, vec!["left", "right"]);
    assert_eq!(authored.reaches[1].port, "vss");
    assert_eq!(authored.reaches[1].to_edges, vec!["left", "right"]);
    // Landmark `l_arm` stays published even though its `line_at` was `x = None`.
    assert!(authored.landmarks.iter().any(|l| l.name == "l_arm"));
    // Straight-run segment alias canonicalization: `seg_b` chained with `seg_a` canonicalizes to `seg_a`!
    assert_eq!(out.expanded.bound_lines.len(), 1);
    match &out.expanded.bound_lines[0].source {
        Some(bound_line::Source::Single(term)) => match &term.kind {
            Some(line_term::Kind::Segment(seg)) => {
                assert_eq!(
                    seg, "seg_a",
                    "BoundLine for seg_b must canonicalize to deterministic min segment `seg_a`"
                );
            }
            other => panic!("expected Segment LineTerm, got {other:?}"),
        },
        other => panic!("expected Single bound_line source, got {other:?}"),
    }

    // Moving `line_at(landmark("vdd_y"), y = 0)` from `guarantees` to `statement(...)`
    // emits the exact same `BoundLine`!
    let moved_src = valid_src
        .replace("line_at(landmark(\"vdd_y\"), y = 0),\n", "")
        .replace(
            "    return interface(",
            "    statement(line_at(landmark(\"vdd_y\"), y = 0))\n    return interface(",
        );
    let out_moved = run(&make_grouped_inputs(&moved_src))
        .unwrap_or_else(|e| panic!("moved statement(line_at(landmark)) must succeed: {e:?}"));
    assert_eq!(out.expanded.bound_lines, out_moved.expanded.bound_lines);

    // 2b. `when` is reserved for declarative Stick and refused on all four procedural
    //     guarantee/position constructors; every evaluated declaration (including
    //     `line_at(..., x = None)`) must be consumed exactly once.
    for (label, call_line) in [
        ("reaches", "reaches(\"vdd\", to = \"left\", when = False)"),
        (
            "reaches_true",
            "reaches(\"vdd\", to = \"left\", when = True)",
        ),
        (
            "reaches_group",
            "reaches_group(\"supplies\", to = \"left\", when = False)",
        ),
        ("continuable", "continuable(\"vdd\", when = False)"),
        (
            "line_at",
            "line_at(landmark(\"l_arm\"), x = 0, when = False)",
        ),
    ] {
        let with_when = valid_src.replace(
            "    return interface(",
            &format!("    {call_line}\n    return interface("),
        );
        let err = err_text(&with_when, &make_grouped_inputs(&with_when));
        assert!(
            err.contains("when"),
            "{label}: expected unknown `when` keyword refusal, got: {err}"
        );
    }

    let unused_none_line_at = valid_src.replace(
        "    return interface(",
        "    line_at(landmark(\"l_arm\"), x = None)\n    return interface(",
    );
    let err = err_text(
        &unused_none_line_at,
        &make_grouped_inputs(&unused_none_line_at),
    );
    assert!(
        err.contains("unused `line_at`"),
        "standalone `line_at(..., x = None)` must fail single-use tracking: {err}"
    );

    let duplicate_none_line_at = valid_src
        .replace(
            "    return interface(",
            "    unconstrained = line_at(landmark(\"l_arm\"), x = None)\n    \
             statement(unconstrained)\n    \
             return interface(",
        )
        .replace("line_at(landmark(\"l_arm\"), x = None),", "unconstrained,");
    let err = err_text(
        &duplicate_none_line_at,
        &make_grouped_inputs(&duplicate_none_line_at),
    );
    assert!(
        err.contains("duplicate use of `line_at`"),
        "duplicate use of `line_at(..., x = None)` must fail single-use tracking: {err}"
    );

    // 3. Duplicate explicit `reaches` vs `reaches_group` fails naming BOTH declarations!
    let dup_reaches = valid_src.replace(
        "reaches_group(\"supplies\", to = (\"left\", \"right\")),",
        "reaches_group(\"supplies\", to = (\"left\", \"right\")),\n\
         reaches(\"vdd\", to = \"left\"),",
    );
    let err = err_text(&dup_reaches, &make_grouped_inputs(&dup_reaches));
    assert!(
        err.contains("reaches_group(\"supplies\")") && err.contains("reaches(\"vdd\")"),
        "{err}"
    );

    // 4. `reaches_group` on multi-site member fails naming group AND member!
    let multi_member = valid_src
        .replace(
            "port(\"vdd\", union(seg_b, seg_a)),",
            "port(\"vdd\", sites = {\"a\": seg_b, \"b\": seg_a}),",
        )
        .replace(
            "guarantees = [",
            "requires_from_parent = [connect(\"vdd\", all_sites = True)],\n        guarantees = [",
        );
    let err = err_text(&multi_member, &make_grouped_inputs(&multi_member));
    assert!(
        err.contains("reaches_group(\"supplies\")") && err.contains("\"vdd\""),
        "{err}"
    );

    // 5. `reaches_group` in private subcell is refused!
    let priv_sub = "\
def sub():
    comp = cells(\"comparator\", \"XC\")
    arrays = cells(\"arrays\", \"XP | XN\", mirrored = [\"XP\"])
    rvss = rail(\"vss\", \"vss\")
    placed = place_rows([comp, arrays, rvss], gaps = [exact_gap(\"comparator\", \"arrays\", 0)])
    xc = placed.instance(\"XC\")
    return interface(
        ports = [port(\"vdd\", xc.port(\"vdd\").site(\"left\")), port(\"vss\", rvss)],
        guarantees = [reaches_group(\"supplies\", to = \"left\")],
    )

def layout():
    sub_r = cells(\"sub_r\", subcell(sub))
    place_rows([sub_r])
";
    let plan = crate::plan(&make_grouped_inputs(priv_sub)).expect("subcell plan");
    let (_, sub_part) = plan
        .subcells
        .iter()
        .find(|(_, p)| p.name == "sub")
        .expect("planned subcell part");
    let err = err_text(
        priv_sub,
        &make_grouped_inputs(priv_sub).of_subcell(sub_part.clone()),
    );
    assert!(err.contains("private subcell"), "{err}");

    // Private subcell allows both `statement(line_at(...))` and
    // `guarantees = [line_at(landmark(...), ...)]`.
    for (label, sub_src) in [
        (
            "local statement(line_at(...))",
            priv_sub.replace(
                "    return interface(\n        ports = [port(\"vdd\", xc.port(\"vdd\").site(\"left\")), port(\"vss\", rvss)],\n        guarantees = [reaches_group(\"supplies\", to = \"left\")],\n    )",
                "    statement(line_at(midline(rvss), y = 0))\n    return interface(\n        ports = [\n            port(\"vdd\", xc.port(\"vdd\").site(\"left\")),\n            port(\"vss\", rvss),\n            port(\"topp\", xc.port(\"inp\").site()),\n            port(\"topn\", xc.port(\"inn\").site()),\n        ],\n    )",
            ),
        ),
        (
            "guaranteed line_at(landmark(...))",
            priv_sub.replace(
                "    return interface(\n        ports = [port(\"vdd\", xc.port(\"vdd\").site(\"left\")), port(\"vss\", rvss)],\n        guarantees = [reaches_group(\"supplies\", to = \"left\")],\n    )",
                "    return interface(\n        ports = [\n            port(\"vdd\", xc.port(\"vdd\").site(\"left\")),\n            port(\"vss\", rvss),\n            port(\"topp\", xc.port(\"inp\").site()),\n            port(\"topn\", xc.port(\"inn\").site()),\n        ],\n        landmarks = {\"vss_y\": midline(rvss)},\n        guarantees = [line_at(landmark(\"vss_y\"), y = 0)],\n    )",
            ),
        ),
    ] {
        let p = crate::plan(&make_grouped_inputs(&sub_src)).expect(label);
        let (_, part) = p
            .subcells
            .iter()
            .find(|(_, pt)| pt.name == "sub")
            .expect("planned subcell part");
        let run = crate::run(&make_grouped_inputs(&sub_src).of_subcell(part.clone()))
            .unwrap_or_else(|e| panic!("{label} must pass in private subcell: {e:?}"));
        assert_eq!(
            run.expanded.bound_lines.len(),
            1,
            "{label}: expected 1 BoundLine in private subcell"
        );
    }
}

#[test]
fn nonrectangular_u_shape_symmetry_accepts_split_crossbar_and_rejects_missing_leg() {
    let build_u_inputs = |src: &str,
                          right_missing_leg: bool,
                          right_split_crossbar: bool|
     -> crate::Inputs {
        let base = dac_inputs(src);
        let latch_lib = base.cells()[0].clone();
        let half_lib = base.cells()[1].clone();
        let pdk_digest = physical_interface::sha256_hex(&base.tech().pdk().encode_to_vec());

        let build_child = |field: &str, target: &str, lib: &Library, custom_vdd: bool| -> Child {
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
                .expect("top geom");
            let mut by_net: std::collections::BTreeMap<String, Vec<(&str, ProtoRect)>> =
                std::collections::BTreeMap::new();
            for p in &geom.pins {
                let r = p.rect.as_option().unwrap();
                by_net
                    .entry(p.net.clone())
                    .or_default()
                    .push((p.layer.as_str(), r.clone()));
            }
            let mut x0 = i64::MAX;
            let mut y0 = i64::MAX;
            let mut x1 = i64::MIN;
            let mut y1 = i64::MIN;
            for rect in geom
                .shapes
                .iter()
                .filter_map(|s| s.rect.as_option())
                .chain(geom.pins.iter().filter_map(|p| p.rect.as_option()))
            {
                x0 = x0.min(rect.x0);
                y0 = y0.min(rect.y0);
                x1 = x1.max(rect.x1);
                y1 = y1.max(rect.y1);
            }
            let outline = ProtoRect {
                x0,
                y0,
                x1,
                y1,
                ..Default::default()
            };
            let mut ports = Vec::new();
            let mut requirements = Vec::new();
            for (net, pins) in by_net {
                let (layer, r) = &pins[0];
                if custom_vdd && net == "vdd" {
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
                    let mid_x = ((r.x0 + r.x1) / 2 / 10) * 10;
                    let w = 300;
                    let t = 50;
                    let y_lo = r.y0;
                    let y_hi = (r.y0 + 200).min(r.y1);
                    let lx0 = mid_x - 400;
                    let lx1 = lx0 + w;
                    let rx0 = mid_x + 100;
                    let rx1 = rx0 + w;
                    let left_u = CanonicalRegion {
                        slabs: vec![
                            RegionSlab {
                                x0: lx0,
                                x1: lx0 + t,
                                y_intervals: vec![YInterval {
                                    y0: y_lo,
                                    y1: y_hi,
                                    ..Default::default()
                                }],
                                ..Default::default()
                            },
                            RegionSlab {
                                x0: lx0 + t,
                                x1: lx1 - t,
                                y_intervals: vec![YInterval {
                                    y0: y_hi - t,
                                    y1: y_hi,
                                    ..Default::default()
                                }],
                                ..Default::default()
                            },
                            RegionSlab {
                                x0: lx1 - t,
                                x1: lx1,
                                y_intervals: vec![YInterval {
                                    y0: y_lo,
                                    y1: y_hi,
                                    ..Default::default()
                                }],
                                ..Default::default()
                            },
                        ],
                        ..Default::default()
                    };
                    let right_reg = if right_missing_leg {
                        CanonicalRegion {
                            slabs: vec![
                                RegionSlab {
                                    x0: rx0,
                                    x1: rx0 + t,
                                    y_intervals: vec![YInterval {
                                        y0: y_lo,
                                        y1: y_hi,
                                        ..Default::default()
                                    }],
                                    ..Default::default()
                                },
                                RegionSlab {
                                    x0: rx0 + t,
                                    x1: rx1,
                                    y_intervals: vec![YInterval {
                                        y0: y_hi - t,
                                        y1: y_hi,
                                        ..Default::default()
                                    }],
                                    ..Default::default()
                                },
                            ],
                            ..Default::default()
                        }
                    } else if right_split_crossbar {
                        CanonicalRegion {
                            slabs: vec![
                                RegionSlab {
                                    x0: rx0,
                                    x1: rx0 + t,
                                    y_intervals: vec![YInterval {
                                        y0: y_lo,
                                        y1: y_hi,
                                        ..Default::default()
                                    }],
                                    ..Default::default()
                                },
                                RegionSlab {
                                    x0: rx0 + t,
                                    x1: rx0 + w / 2,
                                    y_intervals: vec![YInterval {
                                        y0: y_hi - t,
                                        y1: y_hi,
                                        ..Default::default()
                                    }],
                                    ..Default::default()
                                },
                                RegionSlab {
                                    x0: rx0 + w / 2,
                                    x1: rx1 - t,
                                    y_intervals: vec![YInterval {
                                        y0: y_hi - t,
                                        y1: y_hi,
                                        ..Default::default()
                                    }],
                                    ..Default::default()
                                },
                                RegionSlab {
                                    x0: rx1 - t,
                                    x1: rx1,
                                    y_intervals: vec![YInterval {
                                        y0: y_lo,
                                        y1: y_hi,
                                        ..Default::default()
                                    }],
                                    ..Default::default()
                                },
                            ],
                            ..Default::default()
                        }
                    } else {
                        left_u.clone()
                    };
                    ports.push(InterfacePort {
                        name: net,
                        single_unnamed_site: false,
                        sites: vec![
                            Site {
                                key: "left".into(),
                                layer: (*layer).into(),
                                region: MessageField::some(left_u),
                                straight_orientation: EnumValue::from(Axis::AXIS_UNSPECIFIED),
                                ..Default::default()
                            },
                            Site {
                                key: "right".into(),
                                layer: (*layer).into(),
                                region: MessageField::some(right_reg),
                                straight_orientation: EnumValue::from(Axis::AXIS_UNSPECIFIED),
                                ..Default::default()
                            },
                        ],
                        ..Default::default()
                    });
                } else {
                    let reg = CanonicalRegion {
                        slabs: vec![RegionSlab {
                            x0: r.x0,
                            x1: r.x1,
                            y_intervals: vec![YInterval {
                                y0: r.y0,
                                y1: r.y1,
                                ..Default::default()
                            }],
                            ..Default::default()
                        }],
                        ..Default::default()
                    };
                    ports.push(InterfacePort {
                        name: net,
                        single_unnamed_site: true,
                        sites: vec![Site {
                            key: String::new(),
                            layer: (*layer).into(),
                            region: MessageField::some(reg),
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
                    top_cell: lib.top.clone(),
                    pdk: lib.pdk.clone(),
                    pdk_rules_digest: pdk_digest.clone(),
                    cell_fingerprint: fp,
                    declarations_digest: format!("decl-{field}"),
                    unchecked: false,
                    ..Default::default()
                }),
                outline: MessageField::some(outline),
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

        let bindings = SchematicBindings {
            module: "dac".into(),
            instances: vec![
                InstanceBinding {
                    name: "XC".into(),
                    child_field: "comparator".into(),
                    ..Default::default()
                },
                InstanceBinding {
                    name: "XP".into(),
                    child_field: "half_primary".into(),
                    ..Default::default()
                },
                InstanceBinding {
                    name: "XN".into(),
                    child_field: "half_primary".into(),
                    ..Default::default()
                },
            ],
            ..Default::default()
        };
        base.with_bindings(bindings).with_children(Children::new([
            build_child("comparator", "//pkg:latch", &latch_lib, true),
            build_child("half_primary", "//pkg:half", &half_lib, false),
        ]))
    };

    // 1. `correspondence(...)`: split-crossbar U-shape passes; missing-leg L-shape fails.
    let corr_src = program(
        "comp = cells(\"comparator\", \"XC\")\n\
         arrays = cells(\"arrays\", \"XP | XN\", mirrored = [\"XP\"])\n\
         placed = place_rows([comp, arrays], gaps = [exact_gap(\"comparator\", \"arrays\", 0)])\n\
         tl = terminal(\"tl\", source = placed.instance(\"XC\").port(\"vdd\").site(\"left\"))\n\
         tr = terminal(\"tr\", source = placed.instance(\"XC\").port(\"vdd\").site(\"right\"))\n\
         vl = via(\"vl\", bottom = \"m1\", top = \"m2\", at = tl)\n\
         vr = via(\"vr\", bottom = \"m1\", top = \"m2\", at = tr)\n\
         correspondence(\"u_sym\", [(tl, tr), (vl, vr)], kind = \"mirror_x\", about = (tl, tr))\n",
    );
    run(&build_u_inputs(&corr_src, false, true))
        .unwrap_or_else(|e| panic!("split-crossbar U symmetry must pass: {e:?}"));
    let corr_err = err_text(&corr_src, &build_u_inputs(&corr_src, true, false));
    assert!(
        corr_err.contains("aren't each other's images") || corr_err.contains("exact"),
        "missing-leg L-shape with identical bbox must be rejected by correspondence:\n{corr_err}"
    );

    // 2. `image(...)`: split-crossbar U-shape passes; missing-leg L-shape fails.
    let img_src = program(
        "comp = cells(\"comparator\", \"XC\")\n\
         arrays = cells(\"arrays\", \"XP | XN\", mirrored = [\"XP\"])\n\
         placed = place_rows([comp, arrays], gaps = [exact_gap(\"comparator\", \"arrays\", 0)])\n\
         tl = terminal(\"tl\", source = placed.instance(\"XC\").port(\"vdd\").site(\"left\"))\n\
         tr = terminal(\"tr\", source = placed.instance(\"XC\").port(\"vdd\").site(\"right\"))\n\
         vl = via(\"vl\", bottom = \"m1\", top = \"m2\", at = tl)\n\
         image(\"u_img\", [vl], kind = \"mirror_x\", attach = {tl: tr}, about = (tl, tr))\n",
    );
    run(&build_u_inputs(&img_src, false, true))
        .unwrap_or_else(|e| panic!("split-crossbar U image must pass: {e:?}"));
    let img_err = err_text(&img_src, &build_u_inputs(&img_src, true, false));
    assert!(
        img_err.contains("aren't each other's images") && img_err.contains("checked access sites"),
        "missing-leg L-shape with identical bbox must be rejected by image:\n{img_err}"
    );
}
