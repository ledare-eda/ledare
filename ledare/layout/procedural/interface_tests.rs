// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Unit tests for procedural layout `interface(...)`, single-use declaration
//! tracking, `statement(line_at(...))`, `run(piece)`, `union(...)`,
//! `placed.instance(...).port(...).site(...)` / `.sites`, `only_sites` /
//! `without_sites`, `place_rows(..., align = (...))` with `landmark_of`, and
//! explicit refusal of routing to nonrectangular sites.

use buffa::{EnumValue, Message, MessageField};
use cell_rust_proto::ledare::{Library, Rect as ProtoRect, cell};
use cell_tree::Tree;
use child_cells::{Child, ChildBinding, Children};
use declarations_rust_proto::ledare::procedural::{InstanceBinding, SchematicBindings};
use expansion_rust_proto::ledare::stick::{authored_access_leaf, authored_line};
use physical_interface_rust_proto::ledare::{
    Axis, CanonicalRegion, ConnectForm, ConnectRequirement, InterfaceIdentity, InterfacePort,
    Landmark, PhysicalInterface, RegionSlab, Requirement, RequirementOrigin, Site, YInterval,
    requirement, requirement_origin,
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
    let base = dac_inputs(text);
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
            if multi_vdd && net == "vdd" {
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
                name: "sig_mid".into(),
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

    // 5. Mixing legacy `export(...)` with returned `interface(...)` rejected.
    let mixed = program(&format!(
        "{dac_rows}\
         export(\"vss\", terminal(\"t\", source = \"vss.rail\"))\n\
         return interface(ports = [port(\"vdd\", xc.port(\"vdd\").site(\"left\")), port(\"vss\", rvss)])\n"
    ));
    let err = err_text(&mixed, &checked_dac_inputs(&mixed, false));
    assert!(err.contains("cannot mix legacy `export(...)`"), "{err}");
}

#[test]
fn placed_instance_selectors_union_run_filters_and_nonrectangular_refusal() {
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
    //    - Routing to it via `terminal(..., source = left_site)` is EXPLICITLY REFUSED!
    //    - Routing to it via `contacts(..., only_sites = ["left"])` is EXPLICITLY REFUSED!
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
         terminal(\"vdd_l\", source = left_site)\n",
    );
    let err = err_text(
        &route_nonrect_term,
        &checked_dac_inputs(&route_nonrect_term, true),
    );
    assert!(err.contains("nonrectangular"), "{err}");

    let route_nonrect_contacts = program(
        "comp = cells(\"comparator\", \"XC\")\n\
         arrays = cells(\"arrays\", \"XP | XN\", mirrored = [\"XP\"])\n\
         place_rows([comp, arrays], gaps = [exact_gap(\"comparator\", \"arrays\", 0)])\n\
         contacts(\"comparator\", \"vdd\", only_sites = [\"left\"])\n",
    );
    let err = err_text(
        &route_nonrect_contacts,
        &checked_dac_inputs(&route_nonrect_contacts, true),
    );
    assert!(err.contains("nonrectangular"), "{err}");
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
