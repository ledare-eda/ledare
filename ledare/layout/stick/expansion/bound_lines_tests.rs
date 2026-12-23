// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Tests of the lines that `line_at`, `midline` and landmarks name on what
//! the expansion makes (`Expanded.bound_lines` and the interface's
//! landmarks), straight and bent.

use std::sync::Arc;

use buffa::Message;
use cell_rust_proto::ledare::Library;
use circuit_rust_proto::ledare::Package;
use expansion_rust_proto::ledare::stick::Expanded;
use pdk_rust_proto::ledare::Pdk as PdkDescriptor;
use placed_rust_proto::ledare::rows::{Rows, object::Role};
use stick_frontend::{
    DescriptorPool, DynamicMessage, Facts, Pdk, PdkLayers, Schema, evaluate, read, resolve,
    switches,
};

use crate::expand::fixtures::{MESSAGE, closed, expanded, runfile};

#[test]
fn designated_conductor_strip_sets_stick_midline_bound_line() {
    use buffa::{EnumValue, MessageField};
    use cell_rust_proto::ledare::Rect as ProtoRect;
    use lowering_rust_proto::ledare::lowering::{bound_line, line_term};
    use physical_interface_rust_proto::ledare::{Axis, CanonicalRegion, RegionSlab, YInterval};

    let messages = |found: Vec<stick_frontend::Diagnostic>| -> Vec<String> {
        found.into_iter().map(|d| d.message).collect()
    };
    let diagram = r#"layout(
    interface = interface(
        exports = [
            expose(port("bias"), p_bias),
            expose(port("inn"), p_inn),
            expose(port("inp"), p_inp),
            expose(port("mid"), p_mid),
            expose(port("outn"), p_outn),
            expose(port("outp"), p_outp),
            expose(port("vdd"), p_vdd),
            expose(port("vss"), site(port("X3.vss"))),
        ],
    ),
    frames = [
        frame(
            columns = [
                left_end(plug_row),
                right_end(plug_row),
                p_bias := column(net("bias"), layer = "m3", to = ["top", "bottom"]),
                p_inn := column(net("inn"), layer = "m3", to = ["top", "bottom"]),
                p_inp := column(net("inp"), layer = "m3", to = ["top", "bottom"]),
                p_mid := column(net("mid"), layer = "m3", to = ["top", "bottom"]),
                p_outn := column(net("outn"), layer = "m3", to = ["top", "bottom"]),
                p_outp := column(net("outp"), layer = "m3", to = ["top", "bottom"]),
                p_vdd := column(net("vdd"), layer = "m3", to = ["top", "bottom"]),
            ],
            rows = [
                plug_row := cell(part("X3")),
            ],
        ),
    ],
    statements = [
        line_at(midline(site(port("X3.vss"))), x = 3955),
    ],
)
"#;
    let pool = Arc::new(DescriptorPool::decode(&runfile("EXPANSION_TEST_DESCRIPTORS")).unwrap());
    let pdk_pool = Arc::new(DescriptorPool::decode(&runfile("PDK_DESCRIPTORS")).unwrap());
    let layers = PdkLayers::decode(&pdk_pool, &runfile("GF180MCUD")).unwrap();
    let circuit = runfile("FIXTURE_CIRCUIT");
    let facts = Facts::decode(&circuit, &runfile("FIXTURE_IMAGES"), layers)
        .unwrap()
        .without_port_pin_check();
    let pdk = Pdk::new("gf180mcuD");
    let schema = Schema::new(&pool, MESSAGE, std::slice::from_ref(&pdk)).unwrap();
    let document = read(diagram, &schema).unwrap();
    let parameters = DynamicMessage::new_by_name(pool.clone(), MESSAGE).unwrap();
    let values = evaluate(&document, &parameters, pdk.clone()).unwrap();
    let switches = switches(&document, &parameters, pdk);
    let variant = resolve(&document, &switches, &values, &facts).unwrap();
    let declarations = crate::declarations(&variant, "test.stk", diagram).unwrap();
    let mut rows = stick_expansion_testing::placed(
        declarations,
        &Package::decode_from_slice(&circuit).unwrap(),
        &PdkDescriptor::decode_from_slice(&runfile("GF180MCUD")).unwrap(),
        &Library::decode_from_slice(&runfile("FIXTURE_CELLS")).unwrap(),
    )
    .unwrap();

    // Mark X3.vss as a checked L-shaped site (x = 3915..4195, bbox centre 4055 nm)
    // whose vertical designated strip spans x = 3915..4000 (midline 3957.5 nm = 15830 quarter-nm).
    let l_region = CanonicalRegion {
        slabs: vec![
            RegionSlab {
                x0: 3915,
                x1: 4000,
                y_intervals: vec![YInterval {
                    y0: 200,
                    y1: 3805,
                    ..Default::default()
                }],
                ..Default::default()
            },
            RegionSlab {
                x0: 4000,
                x1: 4195,
                y_intervals: vec![YInterval {
                    y0: 200,
                    y1: 600,
                    ..Default::default()
                }],
                ..Default::default()
            },
        ],
        ..Default::default()
    };
    let x3_contact = rows
        .rows
        .iter_mut()
        .flat_map(|r| r.contacts.iter_mut())
        .find(|c| c.device == "X3" && c.terminal == "vss")
        .expect("X3.vss contact");
    x3_contact.checked_site = true;
    x3_contact.site_region = MessageField::some(l_region);
    x3_contact.site_orientation = EnumValue::from(Axis::AXIS_VERTICAL);
    x3_contact.site_designated_rect = MessageField::some(ProtoRect {
        x0: 3915,
        y0: 200,
        x1: 4000,
        y1: 3805,
        ..Default::default()
    });
    if let Some(s) = x3_contact.shape.as_option_mut() {
        s.rect = MessageField::some(ProtoRect {
            x0: 3915,
            y0: 200,
            x1: 4195,
            y1: 3805,
            ..Default::default()
        });
    }

    let exp = crate::expand_freeing(&variant, &rows, &facts, &crate::Free::Nothing)
        .map_err(messages)
        .expect("designated L-shaped child site midline expands");
    assert_eq!(exp.bound_lines.len(), 1);
    let Some(bound_line::Source::Single(term)) = &exp.bound_lines[0].source else {
        panic!("expected Single bound_line");
    };
    let Some(line_term::Kind::Placed(pl)) = &term.kind else {
        panic!("expected PlacedLine");
    };
    assert_eq!(
        pl.local_quarter_nm, 15830,
        "Stick expansion must bind exact designated strip midline 3957.5 nm (15830 quarter-nm), \
         not bbox centre 4055 nm (16220 quarter-nm)"
    );

    // Clearing `site_designated_rect` leaves an undesignated L-shaped bend, which must be rejected.
    let x3_contact = rows
        .rows
        .iter_mut()
        .flat_map(|r| r.contacts.iter_mut())
        .find(|c| c.device == "X3" && c.terminal == "vss")
        .expect("X3.vss contact");
    x3_contact.site_designated_rect = MessageField::none();
    let errs = crate::expand_freeing(&variant, &rows, &facts, &crate::Free::Nothing)
        .map_err(messages)
        .expect_err("undesignated nonrectangular bend must be rejected by Stick midline");
    assert!(errs.join("\n").contains("undirected or bent"), "{errs:?}");
}

#[test]
fn straight_diode_strap_preserves_orientation_and_midline_while_bent_is_rejected() {
    use physical_interface_rust_proto::ledare::Axis;

    // 1. Single-piece straight diode strap on M3 (`d = outn, g = outn`):
    //    preserves AXIS_VERTICAL in port access and supports `midline(...)` with `x = 0`,
    //    rejecting `y = 0`.
    let straight_diagram = r#"layout(
    interface = interface(
        exports = [
            expose(port("outn"), d_strap),
            expose(port("bias"), p_bias),
            expose(port("inn"), p_inn),
            expose(port("inp"), p_inp),
            expose(port("mid"), p_mid),
            expose(port("outp"), p_outp),
            expose(port("vdd"), p_vdd),
            expose(port("vss"), p_vss),
        ],
    ),
    frames = [
        frame(
            columns = [
                left_end(vdd_r, load),
                right_end(vdd_r, load),
                p_bias := column(net("bias"), layer = "m3", to = ["top", "bottom"]),
                p_inn := column(net("inn"), layer = "m3", to = ["top", "bottom"]),
                p_inp := column(net("inp"), layer = "m3", to = ["top", "bottom"]),
                p_mid := column(net("mid"), layer = "m3", to = ["top", "bottom"]),
                p_outp := column(net("outp"), layer = "m3", to = ["top", "bottom"]),
                p_vdd := column(net("vdd"), layer = "m3", to = ["top", "bottom"]),
                p_vss := column(net("vss"), layer = "m3", to = ["top", "bottom"]),
            ],
            rows = [
                vdd_r := rail(net("vdd"), contacts(load)),
                load := row("M3", sd = "up"),
            ],
            straps = [
                d_strap := strap(net("outn"), contacts(load), gate(load)),
            ],
        ),
    ],
    statements = [
        line_at(midline(d_strap), x = 0),
    ],
)
"#;
    let exp =
        expanded(straight_diagram).unwrap_or_else(|e| panic!("straight diode strap failed: {e:?}"));
    let iface = exp
        .authored_interface
        .as_option()
        .expect("authored_interface");
    let outn_port = iface
        .ports
        .iter()
        .find(|p| p.name == "outn")
        .expect("outn port");
    let Some(expansion_rust_proto::ledare::stick::authored_access_leaf::Kind::Segments(segs)) =
        &outn_port.sites[0].leaves[0].kind
    else {
        panic!("expected AuthoredSegments");
    };
    assert_eq!(segs.segments.len(), 1);
    assert_eq!(
        segs.straight_orientation.as_known(),
        Some(Axis::AXIS_VERTICAL),
        "single-piece diode strap must preserve vertical orientation"
    );
    assert_eq!(exp.bound_lines.len(), 1);
    assert_eq!(
        iface.line_positions[0].axis.as_known(),
        Some(Axis::AXIS_VERTICAL)
    );

    let wrong_axis = straight_diagram.replace(
        "line_at(midline(d_strap), x = 0),",
        "line_at(midline(d_strap), y = 0),",
    );
    let errs_y = expanded(&wrong_axis).expect_err("vertical diode strap with y = 0 must fail");
    let errs_y_text = errs_y.join("\n");
    assert!(
        (errs_y_text.contains("vertical") || errs_y_text.contains("AXIS_VERTICAL"))
            && errs_y_text.contains("`x`"),
        "{errs_y:?}"
    );

    // 2. Multi-piece bent diode strap (`M3 M4`, drain on M3 plus bus to M4 gate):
    //    keeps AXIS_UNSPECIFIED in port access and is rejected by `midline(...)`.
    let bent_access = straight_diagram
        .replace(
            r#"load := row("M3", sd = "up"),"#,
            r#"load := row("M3 M4", sd = "up"),"#,
        )
        .replace("line_at(midline(d_strap), x = 0),", "");
    let exp_bent =
        expanded(&bent_access).unwrap_or_else(|e| panic!("bent diode strap access failed: {e:?}"));
    let bent_iface = exp_bent
        .authored_interface
        .as_option()
        .expect("authored_interface");
    let bent_outn = bent_iface
        .ports
        .iter()
        .find(|p| p.name == "outn")
        .expect("outn port");
    let Some(expansion_rust_proto::ledare::stick::authored_access_leaf::Kind::Segments(bent_segs)) =
        &bent_outn.sites[0].leaves[0].kind
    else {
        panic!("expected AuthoredSegments");
    };
    assert!(
        bent_segs.segments.len() > 1,
        "expected multi-piece bent diode strap"
    );
    assert_eq!(
        bent_segs.straight_orientation.as_known(),
        Some(Axis::AXIS_UNSPECIFIED),
        "bent diode strap must remain undirected"
    );
    let bent_midline = straight_diagram.replace(
        r#"load := row("M3", sd = "up"),"#,
        r#"load := row("M3 M4", sd = "up"),"#,
    );
    let errs_bent = expanded(&bent_midline).expect_err("bent diode strap midline must be rejected");
    assert!(
        errs_bent.join("\n").contains("single straight conductor"),
        "{errs_bent:?}"
    );
}

#[test]
fn axis_mirror_y_uses_subcell_twice_axis_y_instead_of_arbitrary_landmark() {
    use buffa::EnumValue;
    use lowering_rust_proto::ledare::lowering::{bound_line, mirror_source};
    use physical_interface_rust_proto::ledare::Axis;
    use placed_rust_proto::ledare::rows::{PlacedInstance, PlacedLandmark};

    let diagram = r#"def stage_sub():
    return layout(
        frames = [
            frame(
                columns = [
                    left_end(c1, c2),
                    right_end(c1, c2),
                    vss_col := column(net("vss"), to = ["top", "bottom"]),
                ],
                rows = [
                    c1 := capacitors("C1", contacts = "right"),
                    c2 := capacitors("C2", contacts = "right"),
                ],
                straps = [
                    s_outp := strap(net("outp"), contacts(c1), layer = "m5"),
                    s_outn := strap(net("outn"), contacts(c2), layer = "m5"),
                    strap(net("vss"), contacts(c1), vss_col, layer = "m5"),
                    strap(net("vss"), contacts(c2), vss_col, layer = "m5"),
                ],
                symmetry = [
                    mirror_y(nets = {net("outn"): net("outp")}),
                ],
            ),
        ],
        interface = interface(
            exports = [
                expose(net("vss"), vss_col),
                expose(net("outp"), s_outp),
                expose(net("outn"), s_outn),
            ],
        ),
    )

layout(
    interface = interface(
        exports = [
            expose(port("bias"), p_bias),
            expose(port("inn"), p_inn),
            expose(port("inp"), p_inp),
            expose(port("mid"), p_mid),
            expose(port("outn"), p_outn),
            expose(port("outp"), p_outp),
            expose(port("vdd"), p_vdd),
            expose(port("vss"), p_vss),
        ],
        landmarks = {
            "stage_axis": axis(my),
        },
    ),
    frames = [
        left := frame(
            columns = [
                left_end(stage),
                right_end(stage),
            ],
            rows = [
                stage := cell(stage_sub()),
            ],
            symmetry = [
                my := mirror_y(axis = stage),
            ],
        ),
        side := frame(
            columns = [
                left_end(r1),
                right_end(r1),
                p_bias := column(net("bias"), layer = "m3", to = ["top", "bottom"]),
                p_inn := column(net("inn"), layer = "m3", to = ["top", "bottom"]),
                p_inp := column(net("inp"), layer = "m3", to = ["top", "bottom"]),
                p_mid := column(net("mid"), layer = "m3", to = ["top", "bottom"]),
                p_outn := column(net("outn"), layer = "m3", to = ["top", "bottom"]),
                p_outp := column(net("outp"), layer = "m3", to = ["top", "bottom"]),
                p_vdd := column(net("vdd"), layer = "m3", to = ["top", "bottom"]),
                p_vss := column(net("vss"), layer = "m3", to = ["top", "bottom"]),
            ],
            rows = [
                r1 := row("M0", sd = "up"),
            ],
        ),
    ],
    align = "bottom",
    statements = [
        least_gap(left, side, 6000),
        line_at(axis(my), y = 13050),
    ],
)
"#;
    let messages = |found: Vec<stick_frontend::Diagnostic>| -> Vec<String> {
        found.into_iter().map(|d| d.message).collect()
    };
    let pool = Arc::new(DescriptorPool::decode(&runfile("EXPANSION_TEST_DESCRIPTORS")).unwrap());
    let pdk_pool = Arc::new(DescriptorPool::decode(&runfile("PDK_DESCRIPTORS")).unwrap());
    let layers = PdkLayers::decode(&pdk_pool, &runfile("GF180MCUD")).unwrap();
    let mut package = Package::decode_from_slice(&runfile("FIXTURE_CIRCUIT")).unwrap();
    for module in &mut package.modules {
        if module.name == package.top
            && let Some(circuit_rust_proto::ledare::module::Body::Netlist(netlist)) =
                &mut module.body
        {
            netlist
                .devices
                .retain(|d| matches!(d.name.as_str(), "C1" | "C2" | "M0"));
            netlist.instances.clear();
            netlist.intents.clear();
        }
    }
    let circuit = package.encode_to_vec();
    let facts = Facts::decode(&circuit, &runfile("FIXTURE_IMAGES"), layers)
        .unwrap()
        .without_port_pin_check();
    let pdk = Pdk::new("gf180mcuD");
    let schema = Schema::new(&pool, MESSAGE, std::slice::from_ref(&pdk)).unwrap();
    let document = read(diagram, &schema).unwrap();
    let parameters = DynamicMessage::new_by_name(pool.clone(), MESSAGE).unwrap();
    let values = evaluate(&document, &parameters, pdk.clone()).unwrap();
    let switches = switches(&document, &parameters, pdk);
    let variant = resolve(&document, &switches, &values, &facts).unwrap();

    // Synthesize placed rows with `stage` having `offset = 500`, `subcell_twice_axis_y = Some(27100)`
    // (placed y = 13550 nm -> local_quarter_nm = 2 * 27100 - 4 * 500 = 52200), PLUS an unrelated
    // horizontal landmark at a completely different height (`99999`) to prove it is ignored.
    let mut rows = Rows::default();
    rows.rows.push(placed_rust_proto::ledare::rows::Row {
        name: "stage".into(),
        frame: "left".into(),
        offset: 500,
        subcell_twice_axis_y: Some(27100),
        placed_instances: vec![PlacedInstance {
            instance: "stage_sub".into(),
            checked: true,
            landmarks: vec![PlacedLandmark {
                name: "unrelated_h".into(),
                axis: EnumValue::from(Axis::AXIS_HORIZONTAL),
                coordinate_quarter_nm: 99999,
                ..Default::default()
            }],
            ..Default::default()
        }],
        ..Default::default()
    });
    rows.rows.push(placed_rust_proto::ledare::rows::Row {
        name: "r1".into(),
        frame: "side".into(),
        offset: 0,
        ..Default::default()
    });
    for row_name in ["stage", "r1"] {
        rows.objects.push(placed_rust_proto::ledare::rows::Object {
            name: format!("row.{row_name}"),
            row: row_name.into(),
            role: EnumValue::from(Role::BOUND),
            rect: buffa::MessageField::some(cell_rust_proto::ledare::Rect {
                x0: 0,
                y0: 0,
                x1: 2000,
                y1: 2000,
                ..Default::default()
            }),
            ..Default::default()
        });
        rows.anchors.push(placed_rust_proto::ledare::rows::Anchor {
            name: format!("row.{row_name}"),
            row: row_name.into(),
            ..Default::default()
        });
    }

    let exp = crate::expand_freeing(&variant, &rows, &facts, &crate::Free::Nothing)
        .map_err(messages)
        .expect("mirror_y(axis = stage) must resolve via Row.subcell_twice_axis_y");
    assert_eq!(exp.bound_lines.len(), 1);
    let Some(bound_line::Source::Mirror(mirror)) = &exp.bound_lines[0].source else {
        panic!("expected Mirror bound_line");
    };
    assert_eq!(mirror.sources.len(), 1);
    let Some(mirror_source::Kind::Placed(pl)) = &mirror.sources[0].kind else {
        panic!("expected MirrorSource::Placed");
    };
    assert_eq!(pl.row, "stage");
    assert_eq!(pl.frame, "left");
    assert_eq!(
        pl.local_quarter_nm, 52200,
        "local_quarter_nm must come from subcell_twice_axis_y (2*27100 - 4*500), never unrelated_h"
    );

    // Clearing `subcell_twice_axis_y` while leaving `unrelated_h` landmark present must fail:
    // an arbitrary horizontal landmark must never supply `mirror_y(axis = stage)`.
    rows.rows[0].subcell_twice_axis_y = None;
    let errs = crate::expand_freeing(&variant, &rows, &facts, &crate::Free::Nothing)
        .map_err(messages)
        .expect_err("missing subcell_twice_axis_y must fail even when unrelated landmarks exist");
    assert!(
        errs.join("\n").contains("no checked axis source"),
        "{errs:?}"
    );
}

#[test]
fn multi_piece_straight_vertical_strap_supports_subruns_vertical_axis_and_midline() {
    use expansion_rust_proto::ledare::stick::{authored_access_leaf, authored_line};
    use physical_interface_rust_proto::ledare::Axis;

    // Three stacked cell rows XS, XV, XW joined vertically by one straight m3 strap `bridge`.
    let make_doc = |vss_expr: &str, with_midline: bool| {
        let landmarks = if with_midline {
            "        landmarks = {\"bridge_x\": midline(bridge)},\n"
        } else {
            ""
        };
        format!(
            r#"layout(
    interface = interface(
        exports = [
            expose(port("bias"), p_bias),
            expose(port("inn"), p_inn),
            expose(port("inp"), p_inp),
            expose(port("mid"), p_mid),
            expose(port("outn"), p_outn),
            expose(port("outp"), p_outp),
            expose(port("vdd"), p_vdd),
            expose(port("vss"), {vss_expr}),
        ],
{landmarks}    ),
    frames = [
        frame(
            columns = [
                left_end(r_s, r_v, r_w),
                right_end(r_s, r_v, r_w),
                p_bias := column(net("bias"), to = ["top", "bottom"]),
                p_inn := column(net("inn"), to = ["top", "bottom"]),
                p_inp := column(net("inp"), to = ["top", "bottom"]),
                p_mid := column(net("mid"), to = ["top", "bottom"]),
                p_outn := column(net("outn"), to = ["top", "bottom"]),
                p_outp := column(net("outp"), to = ["top", "bottom"]),
                p_vdd := column(net("vdd"), to = ["top", "bottom"]),
            ],
            rows = [
                r_s := cell(part("XS")),
                r_v := cell(part("XV")),
                r_w := cell(part("XW")),
            ],
            straps = [
                bridge := strap(net("vss"), contacts(r_s), contacts(r_v), contacts(r_w), layer = "m3"),
            ],
        ),
    ],
)
"#
        )
    };

    // 1. Whole straight multi-piece vertical strap keeps AXIS_VERTICAL and accepts `midline(bridge)`.
    let whole = expanded(&make_doc("bridge", true)).unwrap_or_else(|e| {
        panic!("whole multi-piece straight vertical strap must succeed: {e:?}")
    });
    let authored = whole.authored_interface.as_option().expect("authored");
    let vss_port = authored
        .ports
        .iter()
        .find(|p| p.name == "vss")
        .expect("vss port");
    let leaf = &vss_port.sites[0].leaves[0];
    let Some(authored_access_leaf::Kind::Segments(segs)) = &leaf.kind else {
        panic!("expected Segments leaf, got: {leaf:?}");
    };
    assert_eq!(segs.segments.len(), 2, "expected 2 chained vertical pieces");
    assert_eq!(
        segs.straight_orientation.as_known(),
        Some(Axis::AXIS_VERTICAL),
        "straight multi-piece vertical strap must keep AXIS_VERTICAL"
    );
    assert_eq!(authored.landmarks.len(), 1);
    assert_eq!(
        authored.landmarks[0]
            .line
            .as_option()
            .and_then(|l| l.axis.as_known()),
        Some(Axis::AXIS_VERTICAL),
        "midline(bridge) must resolve to AXIS_VERTICAL"
    );
    assert!(matches!(
        authored.landmarks[0]
            .line
            .as_option()
            .and_then(|l| l.kind.as_ref()),
        Some(authored_line::Kind::Single(_))
    ));
    let graph = whole.graph.as_option().expect("graph");
    let vss_exports: Vec<_> = graph.exports.iter().filter(|e| e.net == "vss").collect();
    assert_eq!(vss_exports.len(), 1);
    assert_eq!(vss_exports[0].parts.len(), 1);

    // 2. `between_joins(bridge, contact_set(r_s, net("vss")), contact_set(r_w, net("vss")))` selects
    //    both chained vertical pieces across the intermediate row `r_v`.
    let subrun = expanded(&make_doc(
        r#"between_joins(bridge, contact_set(r_s, net("vss")), contact_set(r_w, net("vss")))"#,
        false,
    ))
    .unwrap_or_else(|e| panic!("vertical strap multi-link between_joins must succeed: {e:?}"));
    let sub_authored = subrun.authored_interface.as_option().expect("authored");
    let sub_vss = sub_authored
        .ports
        .iter()
        .find(|p| p.name == "vss")
        .expect("vss port");
    let Some(authored_access_leaf::Kind::Segments(sub_segs)) = &sub_vss.sites[0].leaves[0].kind
    else {
        panic!("expected Segments leaf");
    };
    assert_eq!(sub_segs.segments.len(), 2);
    assert_eq!(
        sub_segs.straight_orientation.as_known(),
        Some(Axis::AXIS_VERTICAL)
    );
}

#[test]
fn local_line_at_refuses_row_handle_on_mixed_checked_and_legacy_row() {
    use buffa::EnumValue;
    use physical_interface_rust_proto::ledare::Axis;
    use placed_rust_proto::ledare::rows::{PlacedInstance, PlacedLandmark};

    let doc = r#"layout(
    frames = [
        frame(
            columns = [
                left_end(stages),
                right_end(stages),
            ],
            rows = [
                stages := cells("XS XU"),
            ],
        ),
    ],
    statements = [
        line_at(landmark_of(stages, "mid"), y = 340),
    ],
)
"#;
    let pool = Arc::new(DescriptorPool::decode(&runfile("EXPANSION_TEST_DESCRIPTORS")).unwrap());
    let pdk_pool = Arc::new(DescriptorPool::decode(&runfile("PDK_DESCRIPTORS")).unwrap());
    let layers = PdkLayers::decode(&pdk_pool, &runfile("GF180MCUD")).unwrap();
    let circuit = runfile("FIXTURE_CIRCUIT");
    let facts = Facts::decode(&circuit, &runfile("FIXTURE_IMAGES"), layers)
        .unwrap()
        .without_port_pin_check();
    let pdk = Pdk::new("gf180mcuD");
    let schema = Schema::new(&pool, MESSAGE, std::slice::from_ref(&pdk)).unwrap();
    let document = read(doc, &schema).unwrap();
    let parameters = DynamicMessage::new_by_name(pool.clone(), MESSAGE).unwrap();
    let values = evaluate(&document, &parameters, pdk.clone()).unwrap();
    let sw = switches(&document, &parameters, pdk);
    let variant = resolve(&document, &sw, &values, &facts).unwrap();
    let declarations = crate::declarations(&variant, "test.stk", doc).unwrap();
    let mut rows = stick_expansion_testing::placed(
        declarations,
        &Package::decode_from_slice(&circuit).unwrap(),
        &PdkDescriptor::decode_from_slice(&runfile("GF180MCUD")).unwrap(),
        &Library::decode_from_slice(&runfile("FIXTURE_CELLS")).unwrap(),
    )
    .unwrap();

    // Populate checked interface info for XS only (XU stays legacy, so
    // `row.placed_instances` has length 1 while the row places 2 instances).
    let row = rows
        .rows
        .iter_mut()
        .find(|r| r.name == "stages")
        .expect("stages row");
    row.placed_instances = vec![PlacedInstance {
        instance: "XS".into(),
        checked: true,
        landmarks: vec![PlacedLandmark {
            name: "mid".into(),
            axis: EnumValue::from(Axis::AXIS_HORIZONTAL),
            coordinate_quarter_nm: 340 * 4,
            ..Default::default()
        }],
        ..Default::default()
    }];

    let errs = crate::expand(&variant, &rows, &facts)
        .expect_err("mixed checked+legacy two-instance row must refuse row-handle landmark_of");
    assert!(
        errs.iter()
            .any(|d| d.message.contains("places more than one instance")),
        "expected multi-instance refusal, got: {errs:?}"
    );
}

#[test]
fn stick_expansion_reaches_segment_alias_canonicalization_and_designated_u_site_midline() {
    use buffa::{EnumValue, MessageField};
    use circuit_rust_proto::ledare::port;
    use lowering_rust_proto::ledare::lowering::{bound_line, line_term};
    use physical_interface_rust_proto::ledare::{
        Axis, CanonicalRegion, MatingEnd, RegionSlab, YInterval,
    };

    let expand_with_u_site = |text: &str| -> Result<Expanded, Vec<String>> {
        let messages = |ds: Vec<stick_frontend::Diagnostic>| -> Vec<String> {
            ds.into_iter().map(|d| d.message).collect()
        };
        let pool =
            Arc::new(DescriptorPool::decode(&runfile("EXPANSION_TEST_DESCRIPTORS")).unwrap());
        let pdk_pool = Arc::new(DescriptorPool::decode(&runfile("PDK_DESCRIPTORS")).unwrap());
        let layers = PdkLayers::decode(&pdk_pool, &runfile("GF180MCUD")).unwrap();
        let circuit = runfile("FIXTURE_CIRCUIT");
        let facts = Facts::decode(&circuit, &runfile("FIXTURE_IMAGES"), layers)
            .unwrap()
            .without_port_pin_check();
        let pdk = Pdk::new("gf180mcuD");
        let schema = Schema::new(&pool, MESSAGE, std::slice::from_ref(&pdk)).map_err(messages)?;
        let document = read(text, &schema).map_err(messages)?;
        let parameters = DynamicMessage::new_by_name(pool, MESSAGE).unwrap();
        let values = evaluate(&document, &parameters, pdk.clone()).map_err(messages)?;
        let switches = switches(&document, &parameters, pdk);
        let variant = resolve(&document, &switches, &values, &facts).map_err(messages)?;
        let declarations = crate::declarations(&variant, "test.stk", text).map_err(messages)?;
        let mut rows = stick_expansion_testing::placed(
            declarations,
            &Package::decode_from_slice(&circuit).unwrap(),
            &PdkDescriptor::decode_from_slice(&runfile("GF180MCUD")).unwrap(),
            &Library::decode_from_slice(&runfile("FIXTURE_CELLS")).unwrap(),
        )
        .map_err(|p| vec![p])?;
        // Turn `X1.a` into a checked nonrectangular U-shaped site whose designated strip
        // is the left arm `[x0, x0 + 200] x [y0, y1]` (while its full U bbox is wider).
        for r in &mut rows.rows {
            for c in &mut r.contacts {
                if c.device == "X1" && c.terminal == "a" {
                    let base = c
                        .shape
                        .as_option()
                        .and_then(|s| s.rect.as_option())
                        .cloned()
                        .unwrap_or_default();
                    let arm_x0 = base.x0;
                    let arm_x1 = base.x0 + 200;
                    let right_x0 = base.x0 + 600;
                    let right_x1 = base.x0 + 800;
                    let u_region = CanonicalRegion {
                        slabs: vec![
                            RegionSlab {
                                x0: arm_x0,
                                x1: arm_x1,
                                y_intervals: vec![YInterval {
                                    y0: base.y0,
                                    y1: base.y1,
                                    ..Default::default()
                                }],
                                ..Default::default()
                            },
                            RegionSlab {
                                x0: arm_x1,
                                x1: right_x0,
                                y_intervals: vec![YInterval {
                                    y0: base.y0,
                                    y1: base.y0 + 200,
                                    ..Default::default()
                                }],
                                ..Default::default()
                            },
                            RegionSlab {
                                x0: right_x0,
                                x1: right_x1,
                                y_intervals: vec![YInterval {
                                    y0: base.y0,
                                    y1: base.y1,
                                    ..Default::default()
                                }],
                                ..Default::default()
                            },
                        ],
                        ..Default::default()
                    };
                    c.checked_site = true;
                    c.site_orientation = EnumValue::from(Axis::AXIS_UNSPECIFIED);
                    c.site_region = MessageField::some(u_region);
                    c.site_designated_orientation = EnumValue::from(Axis::AXIS_VERTICAL);
                    c.site_designated_rect = MessageField::some(cell_rust_proto::ledare::Rect {
                        x0: arm_x0,
                        y0: base.y0,
                        x1: arm_x1,
                        y1: base.y1,
                        ..Default::default()
                    });
                    c.site_mating_ends = vec![MatingEnd {
                        side: EnumValue::from(port::Edge::TOP),
                        continuable: false,
                        ..Default::default()
                    }];
                }
            }
        }
        crate::expand_freeing(&variant, &rows, &facts, &crate::Free::Nothing).map_err(messages)
    };

    // 1. `midline(site(port("X1.a")))` on the nonrectangular U-shaped site resolves to the
    //    designated left arm's centre x (NOT the U's bounding box), and moving
    //    `line_at(landmark("u_arm"), ...)` vs `statements` emits identical `BoundLine`s.
    let u_text = r#"layout(
    interface = interface(
        exports = [
            expose(port("bias"), site(port("X1.a"))),
            expose(port("inn"), col_inn),
            expose(port("inp"), col_inp),
            expose(port("outn"), col_outn),
            expose(port("outp"), col_outp),
            expose(port("mid"), col_mid),
            expose(port("vdd"), w_vdd),
            expose(port("vss"), w_vss),
        ],
        landmarks = {
            "u_arm": midline(site(port("X1.a"))),
            "vdd_line": midline(w_vdd),
        },
        guarantees = [
            reaches(port("mid"), to = "top"),
            reaches(port("vdd"), to = ["left", "right"]),
            line_at(landmark("u_arm"), x = 0),
        ],
    ),
    frames = [
        frame(
            columns = [
                left_end(stages),
                col_inn := column(net("inn"), to = ["top", "bottom"]),
                col_inp := column(net("inp"), to = ["top", "bottom"]),
                col_outn := column(net("outn"), to = ["top", "bottom"]),
                col_outp := column(net("outp"), to = ["top", "bottom"]),
                col_mid := column(net("mid"), to = "top"),
                right_end(stages),
            ],
            rows = [
                stages := cells(
                    "X1 X2",
                    above = [
                        t_vdd := track(w_vdd := wire(net("vdd"), contacts(stages), layer = "m1", to = ["left", "right"])),
                        t_mid := track(wire(net("mid"), contacts(stages), col_mid, layer = "m4")),
                    ],
                    below = [
                        t_vss := track(w_vss := wire(net("vss"), contacts(stages), layer = "m1", to = ["left", "right"])),
                    ],
                ),
            ],
        ),
    ],
)
"#;
    let exp_g = expand_with_u_site(u_text)
        .unwrap_or_else(|e| panic!("U-site midline + reaches expansion must succeed: {e:?}"));
    closed(&exp_g);
    let authored_g = exp_g.authored_interface.as_option().expect("authored");
    assert_eq!(authored_g.reaches.len(), 2);
    assert_eq!(authored_g.reaches[0].port, "mid");
    assert_eq!(authored_g.reaches[0].to_edges, vec!["top"]);
    assert_eq!(authored_g.reaches[1].port, "vdd");
    assert_eq!(authored_g.reaches[1].to_edges, vec!["left", "right"]);
    assert_eq!(exp_g.bound_lines.len(), 1);

    let u_stmt = u_text
        .replace("line_at(landmark(\"u_arm\"), x = 0),", "")
        .replace(
            "    ],\n)",
            "    ],\n    statements = [line_at(landmark(\"u_arm\"), x = 0)],\n)",
        );
    let exp_s = expand_with_u_site(&u_stmt)
        .unwrap_or_else(|e| panic!("statement(line_at(landmark)) must succeed: {e:?}"));
    assert_eq!(
        exp_g.bound_lines, exp_s.bound_lines,
        "moving line_at(landmark) between guarantees and statements must emit identical BoundLine"
    );

    // 2. Straight-run segment alias canonicalization: `w_vdd` has multiple chained segments;
    //    its BoundLine must canonicalize to the deterministic minimum segment name in its run.
    let vdd_line_text = u_text.replace(
        "line_at(landmark(\"u_arm\"), x = 0),",
        "line_at(landmark(\"vdd_line\"), y = 0),",
    );
    let exp_vdd = expand_with_u_site(&vdd_line_text).expect("vdd line_at expands");
    let graph = exp_vdd.graph.as_option().expect("graph");
    let vdd_segs: Vec<&str> = graph
        .segments
        .iter()
        .filter(|s| s.name.starts_with("w_vdd"))
        .map(|s| s.name.as_str())
        .collect();
    assert!(
        vdd_segs.len() >= 2,
        "expected multi-segment vdd run: {vdd_segs:?}"
    );
    let expected_min = *vdd_segs.iter().min().unwrap();
    match &exp_vdd.bound_lines[0].source {
        Some(bound_line::Source::Single(term)) => match &term.kind {
            Some(line_term::Kind::Segment(seg)) => {
                assert_eq!(
                    seg, expected_min,
                    "BoundLine segment must canonicalize to min member of straight run"
                );
            }
            other => panic!("expected Segment LineTerm, got {other:?}"),
        },
        other => panic!("expected Single bound_line source, got {other:?}"),
    }
}
