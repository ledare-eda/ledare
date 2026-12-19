// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Integration tests for Declarative Shadow DOM fragments, standalone pages,
//! default IDs, Mask-only bare GDS mode, and hierarchical cell metadata.

use std::path::Path;

use buffa::{EnumValue, Message, MessageField};
use cell_rust_proto::ledare::{Rect, Shape};

#[test]
fn layout_viewport_sizing_is_scoped_to_the_default_browser_page() {
    let (expanded, rows) = layout_view_testing::minimal_expanded_and_rows();
    let expanded = expanded.encode_to_vec();
    let rows = rows.encode_to_vec();
    let inputs = layout_view::RawInputs {
        expanded: Some(&expanded),
        rows_initial: Some(&rows),
        ..Default::default()
    };
    let render = |fragment, height| {
        layout_view::render(
            &inputs,
            Path::new("tiny.stk"),
            fragment,
            &layout_view::html::Options { id: None, height },
        )
        .unwrap()
    };
    let fragment = render(true, None);
    assert!(fragment.contains(r#"style="display:block;height:640px""#));
    assert!(!fragment.contains("#t3-theme"));

    let page = render(false, None);
    let (head, body) = page.split_once("</head>").unwrap();
    assert!(head.contains(":root:not(:has(#t3-theme)) > body > .ledare-view"));
    assert!(body.contains(&fragment));

    let fixed = render(false, Some(480));
    assert!(fixed.contains(r#"style="display:block;height:480px" data-fixed-height="1""#));
    assert!(!fixed.contains("#t3-theme"));
}

#[test]
fn fragment_encapsulates_css_in_declarative_shadow_dom() {
    let (expanded, rows) = layout_view_testing::minimal_expanded_and_rows();
    let expanded_bytes = expanded.encode_to_vec();
    let rows_bytes = rows.encode_to_vec();
    let id = "rv-test-one";
    let frag = layout_view::render(
        &layout_view::RawInputs {
            title: "tiny</script>",
            pdk_name: "demo",
            expanded: Some(&expanded_bytes),
            rows_initial: Some(&rows_bytes),
            ..Default::default()
        },
        Path::new("tiny.stk"),
        true,
        &layout_view::html::Options {
            id: Some(id.to_owned()),
            height: Some(520),
        },
    )
    .expect("fragment renders");

    // Must escape `</script>` inside embedded JSON.
    assert!(frag.contains("tiny\\u003c/script>"));
    assert!(!frag.contains("tiny</script>"));

    // Fragment uses Declarative Shadow DOM with inline height and probe group on the host,
    // omitting `tabindex` on the host so sequential Tab reaches into its shadow tree.
    assert!(frag.starts_with(
        r#"<div id="rv-test-one" class="ledare-view layout-view" style="display:block;height:520px" data-fixed-height="1" data-probe-group="tiny&lt;/script&gt;@demo"><template shadowrootmode="open"><style>"#
    ));
    assert!(frag.contains(r#"</style><div class="shell">"#));
    let tpl_end = frag.rfind("</template>").expect("closing shadow template");
    assert_eq!(frag[..tpl_end].matches("<style>").count(), 1);
    assert_eq!(
        frag[tpl_end..].matches("<style>").count(),
        0,
        "no light-DOM style may leak outside shadow root"
    );
    assert!(
        !frag.contains("Alpine has already been initialized"),
        "fragments must never embed Alpine themselves"
    );
    assert_eq!(frag.matches(r#"<template class="chrome">"#).count(), 1);
    assert!(frag.contains(r#"x-data="$el.ledareLayoutChrome()""#));

    let start = frag.find("<style>").expect("style tag") + "<style>".len();
    let end = frag[start..].find("</style>").expect("closing style") + start;
    let css = &frag[start..end];

    // Mode segmented buttons and sidebar tabs must not let `:hover` override
    // `.active` while the cursor stays over the newly clicked button.
    assert!(css.contains(".bar > .seg > button:hover:not(:disabled):not(.active)"));
    assert!(css.contains(".tabs > button:hover:not(.active)"));
}

#[test]
fn mask_only_bare_gds_and_hierarchical_cell_metadata() {
    use cell_rust_proto::ledare::{
        Cell, Geometry, Library, Placement, RowGroup, TransistorRow, cell,
    };
    use circuit_rust_proto::ledare::{
        Connection, Device, Instance, Intent, MatchGroup, Module, Mosfet, Netlist, Package,
        Polarity, Port, SymmetryPair, device, intent, module, port,
    };

    let square_gds = include_bytes!("gds/testdata/square.gds");

    // 1. Bare GDS with zero cell/circuit metadata.
    let bare = layout_view::render_all(
        &layout_view::RawInputs {
            title: "square",
            gds: Some(square_gds),
            mask_only: true,
            ..Default::default()
        },
        Path::new("square.gds"),
        true,
        &layout_view::html::Options {
            id: Some("rv-bare-mask".to_owned()),
            height: Some(500),
        },
    )
    .expect("bare mask render succeeds");
    assert!(!bare.scene.has_logical);
    assert!(!bare.scene.has_proportional);
    assert!(bare.scene.devices.is_empty());
    assert!(bare.scene.nets.is_empty());
    assert!(bare.html.contains("\"hasLogical\":false"));
    assert!(bare.html.contains("\"initialMode\":\"mask\""));
    assert!(bare.html.contains("\"mask\":{"));
    assert!(bare.html.contains("\"topCell\":\"square\""));
    assert!(!bare.html.contains("\"instances\":"));
    assert!(!bare.html.contains("\"layerIndices\":"));
    assert_eq!(bare.scene.top_cell, "square");
    assert!(bare.scene.instances.is_empty());
    assert!(bare.summary.contains("Modes: Mask"));

    // 2. Mask-only with `cells.binpb` + `circuit.binpb`, including a MOSFET row
    //    and a 90°-rotated, X-mirrored child cell placement (`X1`).
    let child_geom = Geometry {
        shapes: vec![Shape {
            layer: "m1".to_owned(),
            net: "in_p".to_owned(),
            rect: MessageField::some(Rect {
                x0: 100,
                y0: 200,
                x1: 500,
                y1: 400,
                ..Default::default()
            }),
            ..Default::default()
        }],
        ..Default::default()
    };
    let top_geom = Geometry {
        shapes: vec![
            Shape {
                layer: "diff".to_owned(),
                net: "vss".to_owned(),
                rect: MessageField::some(Rect {
                    x0: 0,
                    y0: 0,
                    x1: 200,
                    y1: 600,
                    ..Default::default()
                }),
                ..Default::default()
            },
            Shape {
                layer: "diff".to_owned(),
                net: String::new(),
                rect: MessageField::some(Rect {
                    x0: 200,
                    y0: 0,
                    x1: 400,
                    y1: 600,
                    ..Default::default()
                }),
                ..Default::default()
            },
            Shape {
                layer: "diff".to_owned(),
                net: "out".to_owned(),
                rect: MessageField::some(Rect {
                    x0: 400,
                    y0: 0,
                    x1: 600,
                    y1: 600,
                    ..Default::default()
                }),
                ..Default::default()
            },
            Shape {
                layer: "poly".to_owned(),
                net: "inp".to_owned(),
                rect: MessageField::some(Rect {
                    x0: 200,
                    y0: -100,
                    x1: 400,
                    y1: 700,
                    ..Default::default()
                }),
                ..Default::default()
            },
            Shape {
                layer: "nwell".to_owned(),
                net: "vdd".to_owned(),
                rect: MessageField::some(Rect {
                    x0: -1000,
                    y0: -1000,
                    x1: 5000,
                    y1: 5000,
                    ..Default::default()
                }),
                ..Default::default()
            },
        ],
        transistor_rows: vec![TransistorRow {
            active: MessageField::some(Rect {
                x0: 0,
                y0: 0,
                x1: 600,
                y1: 600,
                ..Default::default()
            }),
            groups: vec![RowGroup {
                device: "M1".to_owned(),
                fingers: 1,
                ..Default::default()
            }],
            ..Default::default()
        }],
        placements: vec![Placement {
            name: "X1".to_owned(),
            cell: "sub".to_owned(),
            x: 2000,
            y: 1000,
            rotation: 90,
            mirror: true,
            ..Default::default()
        }],
        ..Default::default()
    };
    let library = Library {
        top: "top".to_owned(),
        cells: vec![
            Cell {
                name: "sub".to_owned(),
                body: Some(cell::Body::Geometry(Box::new(child_geom))),
                ..Default::default()
            },
            Cell {
                name: "top".to_owned(),
                body: Some(cell::Body::Geometry(Box::new(top_geom))),
                ..Default::default()
            },
        ],
        ..Default::default()
    };
    let circuit = Package {
        top: "top".to_owned(),
        modules: vec![
            Module {
                name: "sub".to_owned(),
                ports: vec![Port {
                    name: "in_p".to_owned(),
                    direction: EnumValue::from(port::Direction::INPUT),
                    role: EnumValue::from(port::Role::SIGNAL),
                    ..Default::default()
                }],
                ..Default::default()
            },
            Module {
                name: "top".to_owned(),
                ports: vec![
                    Port {
                        name: "vdd".to_owned(),
                        role: EnumValue::from(port::Role::SUPPLY),
                        ..Default::default()
                    },
                    Port {
                        name: "vss".to_owned(),
                        role: EnumValue::from(port::Role::GROUND),
                        ..Default::default()
                    },
                    Port {
                        name: "inp".to_owned(),
                        direction: EnumValue::from(port::Direction::INPUT),
                        role: EnumValue::from(port::Role::SIGNAL),
                        edge: EnumValue::from(port::Edge::LEFT),
                        ..Default::default()
                    },
                    Port {
                        name: "out".to_owned(),
                        direction: EnumValue::from(port::Direction::OUTPUT),
                        role: EnumValue::from(port::Role::SIGNAL),
                        edge: EnumValue::from(port::Edge::RIGHT),
                        ..Default::default()
                    },
                ],
                body: Some(module::Body::Netlist(Box::new(Netlist {
                    nets: vec![
                        "inp".to_owned(),
                        "out".to_owned(),
                        "vdd".to_owned(),
                        "vss".to_owned(),
                    ],
                    devices: vec![Device {
                        name: "M1".to_owned(),
                        kind: Some(device::Kind::Mosfet(Box::new(Mosfet {
                            d: "out".to_owned(),
                            g: "inp".to_owned(),
                            s: "vss".to_owned(),
                            b: "vss".to_owned(),
                            polarity: EnumValue::from(Polarity::NMOS),
                            finger_width_nm: 600,
                            length_nm: 200,
                            fingers: 1,
                            multiplier: 1,
                            ..Default::default()
                        }))),
                        ..Default::default()
                    }],
                    instances: vec![Instance {
                        name: "X1".to_owned(),
                        module: "sub".to_owned(),
                        connections: vec![Connection {
                            port: "in_p".to_owned(),
                            net: "inp".to_owned(),
                            ..Default::default()
                        }],
                        ..Default::default()
                    }],
                    intents: vec![
                        Intent {
                            kind: Some(intent::Kind::Match(Box::new(MatchGroup {
                                members: vec!["M1".to_owned()],
                                ..Default::default()
                            }))),
                            ..Default::default()
                        },
                        Intent {
                            kind: Some(intent::Kind::Symmetry(Box::new(SymmetryPair {
                                a: "M1".to_owned(),
                                b: "X1".to_owned(),
                                ..Default::default()
                            }))),
                            ..Default::default()
                        },
                    ],
                    ..Default::default()
                }))),
                ..Default::default()
            },
        ],
        ..Default::default()
    };

    let rich = layout_view::render_all(
        &layout_view::RawInputs {
            title: "hier_mask",
            pdk_name: "demo",
            gds: Some(square_gds),
            cells: Some(&library.encode_to_vec()),
            circuit: Some(&circuit.encode_to_vec()),
            mask_only: true,
            ..Default::default()
        },
        Path::new("hier_mask.gds"),
        true,
        &layout_view::html::Options {
            id: Some("rv-rich-mask".to_owned()),
            height: Some(500),
        },
    )
    .expect("rich mask render succeeds");

    let s = &rich.scene;
    assert!(!s.has_logical);
    assert_eq!(s.devices.len(), 2);
    let m1 = s.devices.iter().find(|d| d.name == "M1").expect("M1");
    assert_eq!(m1.kind, "NMOS");
    assert!(m1.matched);
    assert_eq!(m1.mate, "X1");
    assert_eq!(m1.p_box, [0.0, -100.0, 600.0, 700.0]);

    // Child placement `X1` transforms `(100,200)-(500,400)`:
    // mirror X -> `(100,-400)-(500,-200)`, rot 90 CCW -> `(200,100)-(400,500)`,
    // translate +(2000,1000) -> `(2200,1100)-(2400,1500)`.
    let x1 = s.devices.iter().find(|d| d.name == "X1").expect("X1");
    assert_eq!(x1.kind, "CELL");
    assert_eq!(x1.p_box, [2200.0, 1100.0, 2400.0, 1500.0]);

    // Net `inp` has both top-cell `poly` AND transformed child-cell `m1` polygons.
    let inp_ni = s
        .nets
        .iter()
        .position(|n| n.name == "inp")
        .expect("inp net");
    let m1_li = *s.palette.by_name.get("m1").expect("m1 layer");
    let poly_li = *s.palette.by_name.get("poly").expect("poly layer");
    assert!(
        s.mask_polys
            .iter()
            .any(|p| p.net == Some(inp_ni) && p.layer == poly_li),
        "top-cell poly shape attributed to net inp"
    );
    assert!(
        s.mask_polys
            .iter()
            .any(|p| p.net == Some(inp_ni) && p.layer == m1_li),
        "transformed child-cell m1 shape attributed to parent net inp"
    );

    // Giant `nwell` is excluded from net highlight polygons so `vdd` stays crisp.
    assert!(
        !s.palette.by_name.contains_key("nwell"),
        "nwell excluded from Mask net-highlight polygons"
    );

    // JSON carries `topCell`, Ledare `layerIndices`, and placed `instances` for
    // host-driven focus (`root._layoutView.focus`).
    assert_eq!(s.top_cell, "top");
    assert_eq!(s.instances.len(), 1);
    assert_eq!(s.instances[0].path, "X1");
    assert_eq!(s.instances[0].cell, "sub");
    assert_eq!(
        (
            s.instances[0].x,
            s.instances[0].y,
            s.instances[0].rotation,
            s.instances[0].mirror
        ),
        (2000, 1000, 90, true)
    );
    assert!(rich.html.contains("\"topCell\":\"top\""));
    assert!(
        rich.html.contains(&format!("\"m1\":[{m1_li}]")),
        "JSON exposes m1 layerIndices"
    );
    assert!(
        rich.html.contains(&format!("\"poly\":[{poly_li}]")),
        "JSON exposes poly layerIndices"
    );
    assert!(
        rich.html
            .contains("\"instances\":[[\"X1\",\"sub\",2000,1000,90,1]]"),
        "JSON exposes compact instance placement tuple"
    );
}

#[test]
fn mask_fragment_isolation_page_skeleton_default_ids_and_invalid_lyp() {
    use std::collections::BTreeSet;

    let hierarchy_gds = include_bytes!("gds/testdata/hierarchy.gds");
    let square_gds = include_bytes!("gds/testdata/square.gds");

    // 1. Single Mask-only fragment: self-contained, flat `#id` selectors, safe inline script.
    let frag = layout_view::render(
        &layout_view::RawInputs {
            title: "hierarchy.gds",
            gds: Some(hierarchy_gds),
            mask_only: true,
            ..Default::default()
        },
        Path::new("hierarchy.gds"),
        true,
        &layout_view::html::Options {
            id: Some("view-a".to_owned()),
            height: Some(600),
        },
    )
    .expect("mask fragment renders");
    assert!(
        frag.starts_with(
            r#"<div id="view-a" class="ledare-view layout-view" style="display:block;height:600px" data-fixed-height="1"><template shadowrootmode="open"><style>"#
        ),
        "{frag}"
    );
    let host_open_tag = &frag[..frag.find('>').expect("host opening tag")];
    assert!(
        !host_open_tag.contains("data-probe-group"),
        "bare GDS without circuit metadata must not emit a probe group: {host_open_tag}"
    );
    assert!(frag.ends_with("</script></div>"));
    let lower = frag.to_ascii_lowercase();
    for tag in ["<html", "<head", "<body", "<!doctype", "<link", " src="] {
        assert!(!lower.contains(tag), "{tag} in fragment");
    }
    assert_eq!(
        layout_view_testing::html_attributes(&frag, "id"),
        ["view-a"]
    );
    let tpl_end = frag.rfind("</template>").expect("closing shadow template");
    assert_eq!(frag[..tpl_end].matches("<style>").count(), 1);
    assert_eq!(frag[tpl_end..].matches("<style>").count(), 0);
    assert!(!frag.contains("Alpine has already been initialized"));
    assert!(frag.contains("direction: ltr;"));
    assert!(frag.contains("overscroll-behavior: auto;"));
    assert!(frag.contains("input:focus-visible + .swatch {"));
    assert!(frag.contains("style=\"display:block;height:600px\""));
    assert!(
        !layout_view::html::SCRIPT
            .to_ascii_lowercase()
            .contains("</script")
    );
    assert!(!layout_view::html::SCRIPT.contains("<!--"));
    assert_eq!(frag.matches(layout_view::html::SCRIPT).count(), 1);

    // 2. Full page wraps the fragment with its own light/dark page skeleton `<style>`.
    let sq_opts = layout_view::html::Options {
        id: Some("gds-view-square".to_owned()),
        height: Some(600),
    };
    let sq_frag = layout_view::render(
        &layout_view::RawInputs {
            title: "square.gds",
            gds: Some(square_gds),
            mask_only: true,
            ..Default::default()
        },
        Path::new("dir/square.gds"),
        true,
        &sq_opts,
    )
    .expect("square fragment");
    let sq_page = layout_view::render(
        &layout_view::RawInputs {
            title: "square.gds",
            gds: Some(square_gds),
            mask_only: true,
            ..Default::default()
        },
        Path::new("dir/square.gds"),
        false,
        &sq_opts,
    )
    .expect("square page");
    assert!(sq_page.starts_with("<!DOCTYPE html><html lang=\"en\">"));
    assert!(sq_page.contains("<title>square.gds</title>"));
    assert_eq!(sq_page.matches(&sq_frag).count(), 1);
    assert!(sq_page.ends_with("</body></html>"));
    assert_eq!(sq_page.matches("<style>").count(), 2);
    assert_eq!(
        sq_page
            .matches("Alpine has already been initialized")
            .count(),
        1
    );
    let at_frag = sq_page.find("id=\"gds-view-square\"").unwrap();
    let at_alpine = sq_page.find("Alpine has already been initialized").unwrap();
    assert!(
        at_frag < at_alpine,
        "standalone page must load Alpine after its fragment"
    );

    // 3. Default IDs distinguish same file at two heights and two files of one name,
    //    while identical inputs produce the exact same ID.
    let default_frag = |bytes: &[u8], path: &str, height: u32| {
        layout_view::render(
            &layout_view::RawInputs {
                title: path,
                gds: Some(bytes),
                mask_only: true,
                ..Default::default()
            },
            Path::new(path),
            true,
            &layout_view::html::Options {
                id: None,
                height: Some(height),
            },
        )
        .expect("default id fragment")
    };
    let tall = default_frag(square_gds, "square.gds", 300);
    let short = default_frag(square_gds, "square.gds", 200);
    let before = default_frag(square_gds, "before/cell.gds", 300);
    let after = default_frag(hierarchy_gds, "after/cell.gds", 300);
    let combined = layout_view::html::page(
        "all",
        &[&tall, &short, &before, &after]
            .map(String::as_str)
            .concat(),
        false,
    );
    let ids = layout_view_testing::html_attributes(&combined, "id");
    assert_eq!(ids.len(), 4);
    assert_eq!(ids.iter().collect::<BTreeSet<_>>().len(), 4, "{ids:?}");
    for (fragment, height) in [(&tall, 300), (&short, 200), (&before, 300), (&after, 300)] {
        let id = layout_view_testing::html_attributes(fragment, "id")[0];
        assert!(id.starts_with("gds-view-"), "{id}");
        assert!(fragment.contains(&format!("height:{height}px")), "{id}");
    }
    assert_eq!(
        layout_view_testing::html_attributes(&default_frag(square_gds, "square.gds", 300), "id"),
        layout_view_testing::html_attributes(&tall, "id")
    );

    // 4. Invalid `.lyp` XML is refused with a clear `layer properties:` error.
    let err = layout_view::render(
        &layout_view::RawInputs {
            title: "square.gds",
            gds: Some(square_gds),
            mask_only: true,
            layer_properties: Some("<svg/>"),
            ..Default::default()
        },
        Path::new("square.gds"),
        false,
        &sq_opts,
    )
    .unwrap_err();
    assert!(err.starts_with("layer properties: "), "{err}");

    // 5. Explicit `--probe-group` separates same-named blocks from different packages.
    let pkg_frag = |group: &str| {
        layout_view::render(
            &layout_view::RawInputs {
                title: "ota",
                pdk_name: "sky130A",
                probe_group: Some(group),
                gds: Some(square_gds),
                mask_only: true,
                ..Default::default()
            },
            Path::new("ota.gds"),
            true,
            &layout_view::html::Options {
                id: None,
                height: Some(600),
            },
        )
        .expect("package-qualified fragment renders")
    };
    let frag_a = pkg_frag("//a:ota@sky130A");
    let frag_b = pkg_frag("//b:ota@sky130A");
    assert!(frag_a.contains(r#"data-probe-group="//a:ota@sky130A""#));
    assert!(frag_b.contains(r#"data-probe-group="//b:ota@sky130A""#));
    assert_ne!(
        layout_view_testing::html_attributes(&frag_a, "id"),
        layout_view_testing::html_attributes(&frag_b, "id"),
    );
}

#[test]
fn mask_scene_emits_ports_and_groups_when_circuit_given_and_omits_without() {
    use cell_rust_proto::ledare::{Cell, Geometry, Library, Pin, cell};
    use circuit_rust_proto::ledare::{Module, Netlist, Package, Port, module, port};

    let square_gds = include_bytes!("gds/testdata/square.gds");

    // 1. Bare geometry-only GDS view omits `ports` and `portGroups` from JSON.
    let bare = layout_view::render_all(
        &layout_view::RawInputs {
            title: "bare",
            gds: Some(square_gds),
            mask_only: true,
            ..Default::default()
        },
        Path::new("square.gds"),
        false,
        &layout_view::html::Options {
            id: Some("bare-ports".to_owned()),
            height: Some(300),
        },
    )
    .expect("bare render succeeds");
    assert!(bare.scene.ports.is_empty());
    assert!(bare.scene.port_groups.is_empty());
    assert!(!bare.html.contains("\"ports\":"));
    assert!(!bare.html.contains("\"portGroups\":"));

    // 2. Circuit + finished cell emits ports, portGroups, split pins, and missing-pin ports.
    let top_geom = Geometry {
        pins: vec![
            Pin {
                layer: "m1".to_owned(),
                net: "a".to_owned(),
                rect: MessageField::some(Rect {
                    x0: 100,
                    y0: 100,
                    x1: 300,
                    y1: 300,
                    ..Default::default()
                }),
                ..Default::default()
            },
            Pin {
                layer: "m1".to_owned(),
                net: "a".to_owned(),
                rect: MessageField::some(Rect {
                    x0: 700,
                    y0: 100,
                    x1: 900,
                    y1: 300,
                    ..Default::default()
                }),
                ..Default::default()
            },
        ],
        ..Default::default()
    };
    let library = Library {
        top: "top".to_owned(),
        cells: vec![Cell {
            name: "top".to_owned(),
            body: Some(cell::Body::Geometry(Box::new(top_geom))),
            ..Default::default()
        }],
        ..Default::default()
    };
    let circuit = Package {
        top: "top".to_owned(),
        modules: vec![Module {
            name: "top".to_owned(),
            ports: vec![
                Port {
                    name: "a".to_owned(),
                    direction: EnumValue::from(port::Direction::INPUT),
                    role: EnumValue::from(port::Role::SIGNAL),
                    group: "inputs".to_owned(),
                    ..Default::default()
                },
                Port {
                    name: "b".to_owned(),
                    direction: EnumValue::from(port::Direction::INPUT),
                    role: EnumValue::from(port::Role::SIGNAL),
                    group: "inputs".to_owned(),
                    ..Default::default()
                },
                Port {
                    name: "out".to_owned(),
                    direction: EnumValue::from(port::Direction::OUTPUT),
                    role: EnumValue::from(port::Role::SIGNAL),
                    ..Default::default()
                },
            ],
            body: Some(module::Body::Netlist(Box::new(Netlist {
                nets: vec!["a".to_owned(), "b".to_owned(), "out".to_owned()],
                ..Default::default()
            }))),
            ..Default::default()
        }],
        ..Default::default()
    };
    let circuit_bytes = circuit.encode_to_vec();
    let cells_bytes = library.encode_to_vec();
    let with_circuit = layout_view::render_all(
        &layout_view::RawInputs {
            title: "grouped",
            pdk_name: "demo",
            gds: Some(square_gds),
            mask_only: true,
            circuit: Some(&circuit_bytes),
            cells: Some(&cells_bytes),
            ..Default::default()
        },
        Path::new("grouped.gds"),
        false,
        &layout_view::html::Options {
            id: Some("grouped-ports".to_owned()),
            height: Some(300),
        },
    )
    .expect("grouped render succeeds");
    assert_eq!(with_circuit.scene.ports.len(), 3);
    assert_eq!(with_circuit.scene.ports[0].name, "a");
    assert_eq!(with_circuit.scene.ports[0].pins.len(), 2);
    assert!(with_circuit.scene.ports[1].pins.is_empty());
    assert_eq!(with_circuit.scene.port_groups.len(), 1);
    assert_eq!(with_circuit.scene.port_groups[0].name, "inputs");
    assert_eq!(with_circuit.scene.port_groups[0].ports, vec![0, 1]);
    assert!(with_circuit.html.contains("\"ports\":["));
    assert!(
        with_circuit
            .html
            .contains("\"portGroups\":[{\"name\":\"inputs\",\"ports\":[0,1]}]")
    );
}
